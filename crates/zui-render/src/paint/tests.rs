use super::*;
use crate::types::{Affine, Color, Point, Rect};
use alloc::vec;
use core::f64::consts::{FRAC_PI_2, TAU};

#[test]
fn signed_arcs_full_turns_and_sectors() {
    let arc = Path::arc(Point::ZERO, 2., 0., -FRAC_PI_2).unwrap();
    let [PathElement::MoveTo(first), PathElement::CubicTo(_, _, end)] = arc.elements() else {
        panic!("quarter arc")
    };
    assert_eq!(*first, Point::new(2., 0.));
    assert!(end.x.abs() < 1e-12 && (end.y + 2.).abs() < 1e-12);
    let sector = Path::sector(Point::ZERO, 2., 0., FRAC_PI_2).unwrap();
    assert!(matches!(
        sector.elements(),
        [
            PathElement::MoveTo(Point::ZERO),
            PathElement::LineTo(_),
            PathElement::CubicTo(..),
            PathElement::Close
        ]
    ));
    let full = Path::sector(Point::ZERO, 2., 1., TAU).unwrap();
    assert_eq!(full.elements().len(), 6);
    assert!(
        Path::arc(Point::ZERO, 1., 0., 0.)
            .unwrap()
            .elements()
            .is_empty()
    );
    for sweep in [f64::NAN, TAU + 0.1] {
        assert!(Path::arc(Point::ZERO, 1., 0., sweep).is_err());
    }
}

#[test]
fn scopes_must_nest_and_respect_combined_depth() {
    let mut scene = Scene::new();
    scene
        .painter()
        .with_clip(Path::new(), |p| p.with_layer(Layer::default(), |_| {}));
    scene.validate(Default::default()).unwrap();
    assert!(matches!(
        scene.validate(RenderLimits {
            max_scope_depth: 1,
            ..Default::default()
        }),
        Err(RenderError::SceneTooComplex)
    ));
    let mut commands = scene.commands().to_vec();
    commands.swap(2, 3);
    assert!(matches!(
        Scene::from_commands(commands).validate(Default::default()),
        Err(RenderError::UnbalancedScope)
    ));
    assert!(matches!(
        Scene::from_commands(vec![Command::PopLayer]).validate(Default::default()),
        Err(RenderError::UnbalancedScope)
    ));
}

#[test]
fn validate_styles_and_bound_generated_work() {
    let mut scene = Scene::new();
    let bounds = Rect::new(0., 0., 100., 100.);
    scene.painter().fill_rect(
        bounds,
        Brush::Radial {
            center: Point::ZERO,
            radius: 10.,
            stops: [(0.5, Color::BLACK), (0.5, Color::WHITE)].into(),
        },
    );
    assert!(matches!(
        scene.validate(Default::default()),
        Err(RenderError::InvalidGeometry)
    ));
    for interval in [0., -1., f32::NAN, 1e-12] {
        scene.clear();
        scene.painter().stroke(
            Path::rectangle(bounds),
            Color::BLACK,
            StrokeStyle {
                dash: Some(DashPattern {
                    intervals: [interval, interval].into(),
                    offset: 0.,
                }),
                ..StrokeStyle::new(1.)
            },
        );
        assert!(scene.validate(Default::default()).is_err());
    }
    for layer in [
        Layer {
            opacity: 1.1,
            ..Default::default()
        },
        Layer {
            filter: Filter::GaussianBlur { sigma: -1. },
            ..Default::default()
        },
    ] {
        scene.clear();
        scene.painter().with_layer(layer, |_| {});
        assert!(matches!(
            scene.validate(Default::default()),
            Err(RenderError::InvalidGeometry)
        ));
    }
    scene.clear();
    scene.painter().with_transform(Affine::scale(2., 2.), |p| {
        p.with_layer(
            Layer {
                filter: Filter::GaussianBlur { sigma: 2. },
                ..Default::default()
            },
            |_| {},
        )
    });
    let limits = RenderLimits {
        max_filter_extent: 12,
        ..Default::default()
    };
    scene.validate(limits).unwrap();
    assert!(matches!(
        scene.validate_at_scale(limits, 2.),
        Err(RenderError::SceneTooComplex)
    ));
}

#[test]
fn regional_updates_can_only_reuse_released_capacity() {
    let empty = Scene::new();
    let mut one = Scene::new();
    one.painter()
        .fill_rect(Rect::new(0., 0., 10., 10.), Color::BLACK);
    let mut budget = RegionalBudget::default();
    assert!(budget.replace(&one, &empty));
    assert!(budget.replace(&empty, &one));
    assert!(!budget.replace(&empty, &one));
}
