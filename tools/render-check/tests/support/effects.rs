use std::f64::consts::FRAC_PI_2;
use zui_render::{
    paint::*,
    renderer::*,
    types::{Color, Extent, Point, Rect},
};

pub fn sample() -> Scene {
    let mut scene = Scene::new();
    let mut p = scene.painter();
    let stops = [(0., Color::BLACK), (1., Color::WHITE)];
    p.fill_rect(
        Rect::new(0., 0., 32., 32.),
        Brush::Linear {
            start: Point::ZERO,
            end: Point::new(32., 0.),
            stops: stops.into(),
        },
    );
    p.fill_rect(
        Rect::new(32., 0., 32., 32.),
        Brush::Radial {
            center: Point::new(48., 16.),
            radius: 16.,
            stops: stops.into(),
        },
    );
    let mut rings = Path::rectangle(Rect::new(64., 0., 32., 32.));
    rings.move_to(Point::new(72., 8.));
    rings.line_to(Point::new(88., 8.));
    rings.line_to(Point::new(88., 24.));
    rings.line_to(Point::new(72., 24.));
    rings.close();
    p.fill_with_rule(rings, Color::WHITE, FillRule::EvenOdd);
    let center = Point::new(112., 16.);
    p.fill(
        Path::sector(center, 14., 0., FRAC_PI_2).unwrap(),
        Color::WHITE,
    );
    p.stroke(
        Path::arc(center, 12., 0., -FRAC_PI_2).unwrap(),
        Color::WHITE,
        StrokeStyle {
            cap: LineCap::Round,
            ..StrokeStyle::new(4.)
        },
    );
    let mut line = Path::new();
    line.move_to(Point::new(4., 40.));
    line.line_to(Point::new(60., 40.));
    p.stroke(
        line,
        Color::WHITE,
        StrokeStyle {
            cap: LineCap::Square,
            join: LineJoin::Bevel,
            dash: Some(DashPattern {
                intervals: [8., 8.].into(),
                offset: 0.,
            }),
            ..StrokeStyle::new(4.)
        },
    );
    p.with_layer(
        Layer {
            opacity: 0.5,
            ..Default::default()
        },
        |p| {
            p.fill_rect(Rect::new(0., 48., 24., 16.), Color::WHITE);
            p.fill_rect(Rect::new(8., 48., 24., 16.), Color::WHITE);
        },
    );
    p.fill_rect(Rect::new(32., 48., 32., 16.), Color::rgb(200, 100, 0));
    p.with_layer(
        Layer {
            blend: BlendMode::Multiply,
            ..Default::default()
        },
        |p| {
            p.fill_rect(Rect::new(32., 48., 32., 16.), Color::rgb(128, 255, 255));
        },
    );
    p.with_layer(
        Layer {
            filter: Filter::GaussianBlur { sigma: 3. },
            ..Default::default()
        },
        |p| {
            p.fill_rect(Rect::new(72., 40., 16., 16.), Color::WHITE);
        },
    );
    p.with_layer(
        Layer {
            filter: Filter::DropShadow {
                dx: 12.,
                dy: 0.,
                sigma: 1.,
                color: Color::rgb(255, 0, 0),
            },
            ..Default::default()
        },
        |p| {
            p.fill_rect(Rect::new(96., 40., 10., 16.), Color::WHITE);
        },
    );
    scene
}

pub fn frame(scale: u32) -> Frame {
    Frame {
        extent: Extent::new(128 * scale, 64 * scale),
        scale: scale.into(),
        background: Color::TRANSPARENT,
    }
}
// Composite constant colors so checks are independent of edge antialiasing.
fn check_composition(renderer: &mut dyn OffscreenRenderer) {
    let mut scene = Scene::new();
    let mut p = scene.painter();
    let modes = [
        (BlendMode::Normal, 192u8),
        (BlendMode::Multiply, 48),
        (BlendMode::Screen, 208),
        (BlendMode::Overlay, 96),
        (BlendMode::Darken, 64),
        (BlendMode::Lighten, 192),
        (BlendMode::Difference, 128),
    ];
    p.fill_rect(Rect::new(0., 0., 128., 24.), Color::rgb(64, 64, 64));
    for (i, (blend, _)) in modes.iter().enumerate() {
        let x = i as f64 * 16.;
        p.with_clip(Path::rectangle(Rect::new(x, 0., 12., 24.)), |p| {
            p.with_layer(
                Layer {
                    blend: *blend,
                    ..Default::default()
                },
                |p| {
                    p.fill_rect(Rect::new(x, 0., 16., 24.), Color::rgb(192, 192, 192));
                },
            );
        });
    }
    for (x, join) in [
        (16., LineJoin::Miter),
        (56., LineJoin::Round),
        (96., LineJoin::Bevel),
    ] {
        let mut path = Path::new();
        path.move_to(Point::new(x - 14., 46.));
        path.line_to(Point::new(x, 46.));
        path.line_to(Point::new(x, 60.));
        p.stroke(
            path,
            Color::WHITE,
            StrokeStyle {
                join,
                ..StrokeStyle::new(20.)
            },
        );
    }
    let b = renderer.render(&scene, frame(1)).unwrap();
    let red = |x: usize, y: usize| b.pixels()[y * b.stride() + 4 * x];
    for (i, (mode, expected)) in modes.iter().enumerate() {
        let actual = red(i * 16 + 5, 10);
        assert!(
            actual.abs_diff(*expected) <= 3,
            "{mode:?}: {actual} != {expected}"
        );
        assert_eq!(red(i * 16 + 14, 10), 64);
    }
    // At (+8.5,-8.5) only the miter contains the corner. At (+6.5,-6.5) the round join does too.
    assert_eq!([red(24, 37), red(64, 37), red(104, 37)], [255, 0, 0]);
    assert!(red(62, 39) > 220 && red(102, 39) == 0);
}

fn check_filter_transforms(renderer: &mut dyn OffscreenRenderer) {
    use zui_render::types::Affine;
    let frame = Frame {
        extent: Extent::new(128, 128),
        ..frame(1)
    };
    for transform in [
        Affine::scale(4., 1.),
        Affine([0., 4., -1., 0., 12., 7.]),
        Affine([2., 0., 3., 2., 0., 0.]),
    ] {
        // All three matrices have mean singular value 2.5. Keep the
        // source square fixed to isolate the layer's filter transform.
        let mut scene = Scene::new();
        scene.painter().with_transform(transform, |p| {
            p.with_layer(
                Layer {
                    filter: Filter::GaussianBlur { sigma: 3. },
                    ..Default::default()
                },
                |p| {
                    p.with_transform(transform.inverse().unwrap(), |p| {
                        p.fill_rect(Rect::new(40., 40., 48., 48.), Color::WHITE);
                    });
                },
            );
        });
        let pixels = renderer.render(&scene, frame).unwrap();
        let alpha = |x: usize, y: usize| pixels.pixels()[y * pixels.stride() + x * 4 + 3];
        let (left, top) = (alpha(31, 64), alpha(64, 31));
        assert!(
            (20..=46).contains(&left) && left.abs_diff(top) <= 5,
            "{transform:?}: {left}, {top}"
        );
    }
    let mut scene = Scene::new();
    scene
        .painter()
        .with_transform(Affine([0., 2., -1., 0., 60., 20.]), |p| {
            p.with_layer(
                Layer {
                    filter: Filter::DropShadow {
                        dx: 20.,
                        dy: 8.,
                        sigma: 1.,
                        color: Color::BLACK,
                    },
                    ..Default::default()
                },
                |p| {
                    p.fill_rect(Rect::new(0., 0., 10., 20.), Color::WHITE);
                },
            );
        });
    let pixels = renderer.render(&scene, frame).unwrap();
    // The source center (50,30) moves by (-8,40), without translating twice.
    assert!(pixels.pixels()[70 * pixels.stride() + 42 * 4 + 3] > 240);
}

pub fn check(renderer: &mut dyn OffscreenRenderer) {
    check_filter_transforms(renderer);
    let mut invalid = frame(1);
    invalid.scale = f64::NAN;
    assert!(matches!(
        renderer.render(&Scene::new(), invalid),
        Err(RenderError::InvalidTarget)
    ));
    let mut scene = Scene::new();
    scene.painter().with_layer(
        Layer {
            opacity: 1.5,
            ..Default::default()
        },
        |_| {},
    );
    assert!(matches!(
        renderer.render(&scene, frame(1)),
        Err(RenderError::InvalidGeometry)
    ));
    check_composition(renderer);
    #[cfg(feature = "skia")]
    compare_frames(renderer);
    let scene = sample();
    for scale in [1, 2] {
        let buffer = renderer.render(&scene, frame(scale)).unwrap();
        let pixel = |x: u32, y: u32| {
            let i = (y * scale) as usize * buffer.stride() + (x * scale) as usize * 4;
            &buffer.pixels()[i..i + 4]
        };
        let alpha = |x, y| pixel(x, y)[3];
        assert!(pixel(2, 10)[0] < 35 && pixel(29, 10)[0] > 215);
        assert!(pixel(48, 16)[0] < 30 && pixel(62, 16)[0] > 205);
        assert_eq!((alpha(68, 12), alpha(80, 12)), (255, 0));
        assert_eq!(
            (alpha(117, 21), alpha(107, 21), alpha(120, 7)),
            (255, 0, 255)
        );
        assert_eq!(
            (alpha(3, 40), alpha(8, 40), alpha(16, 40), alpha(23, 40)),
            (255, 255, 0, 255)
        );
        assert!((125..=130).contains(&alpha(4, 52)));
        assert_eq!(alpha(4, 52), alpha(16, 52));
        assert!(
            pixel(48, 52)[0].abs_diff(100) < 4,
            "multiply {:?}",
            pixel(48, 52)
        );
        assert!(
            (1..125).contains(&alpha(70, 48)) && alpha(80, 48) > 235,
            "blur {} {}",
            alpha(70, 48),
            alpha(80, 48)
        );
        assert!(
            pixel(113, 48)[0] > 225 && pixel(113, 48)[1] < 5,
            "shadow {:?}",
            pixel(113, 48)
        );
    }
}

#[cfg(feature = "skia")]
fn compare_frames(renderer: &mut dyn OffscreenRenderer) {
    use zui_render::types::Affine;
    let mut reference = zui_render_skia::SkiaRenderer::new(Default::default());
    let mut scene = sample();
    let image = ImageResource::from_rgba8(
        Extent::new(2, 1),
        vec![255, 0, 0, 255, 0, 255, 0, 128],
        Default::default(),
    )
    .unwrap();
    let font = FontResource::new(
        include_bytes!("../../../../assets/fonts/NotoSansSC.ttf")
            .as_slice()
            .into(),
        0,
    )
    .unwrap();
    scene
        .painter()
        .with_transform(Affine::translate(4., 68.), |p| {
            p.with_clip(Path::rectangle(Rect::new(2., 0., 119., 24.)), |p| {
                p.with_layer(
                    Layer {
                        opacity: 0.8,
                        ..Default::default()
                    },
                    |p| {
                        for (x, sampling) in
                            [(0., ImageSampling::Nearest), (40., ImageSampling::Bilinear)]
                        {
                            p.with_transform(
                                Affine::translate(x, 0.).compose(Affine::scale(16., 28.)),
                                |p| {
                                    p.image(image.clone(), sampling);
                                },
                            );
                        }
                        p.glyphs(
                            GlyphRun {
                                font,
                                font_size: 22.,
                                normalized_coords: vec![],
                                synthesis: Default::default(),
                                glyphs: vec![
                                    Glyph {
                                        id: 20,
                                        x: 84.,
                                        y: 21.,
                                    },
                                    Glyph {
                                        id: 21,
                                        x: 100.,
                                        y: 21.,
                                    },
                                ],
                            },
                            Color::WHITE,
                        );
                    },
                );
            });
        });
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        let frame = Frame {
            extent: Extent::new((128. * scale) as u32, (96. * scale) as u32),
            scale,
            ..frame(1)
        };
        let expected = reference.render(&scene, frame).unwrap();
        let actual = renderer.render(&scene, frame).unwrap();
        assert_eq!(actual.extent(), frame.extent);
        let mut sum = 0u64;
        let mut outliers = 0;
        for (a, b) in actual.pixels().iter().zip(expected.pixels()) {
            let delta = a.abs_diff(*b);
            sum += u64::from(delta);
            outliers += usize::from(delta > 32);
        }
        let n = actual.pixels().len();
        assert!(
            sum <= 3 * n as u64 && outliers * 100 <= 2 * n,
            "{scale}x: mean channel difference {}, large differences {outliers}/{n}",
            sum as f64 / n as f64
        );
        let pixel = |x: f64, y: f64| {
            let i = (y * scale) as usize * actual.stride() + (x * scale) as usize * 4;
            &actual.pixels()[i..i + 4]
        };
        assert!(pixel(74., 80.)[0] < 3 && pixel(74., 80.)[1] >= 98);
        assert_eq!(pixel(5., 80.)[3], 0);
        assert!(pixel(10., 80.)[0] >= 200 && pixel(31., 80.)[1] >= 98);
        assert!(pixel(59., 80.)[0] > 50 && pixel(59., 80.)[1] > 25);
        assert!(
            (88..120)
                .flat_map(|x| (69..91).map(move |y| (x, y)))
                .filter(|&(x, y)| pixel(x as f64, y as f64)[3] > 80)
                .count()
                > 40
        );
    }
}
