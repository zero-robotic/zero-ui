use super::{
    kurbo::{Affine, Rect, Shape},
    lower_path,
};
use crate::{DamageConfig, DamageStats};
use std::sync::Arc;
use zui_render::paint::{Command, Scene};
use zui_render::renderer::{Frame, FrameDamage, RenderError};

pub use zui_render::renderer::DamageRect;

fn rect(r: DamageRect) -> Rect {
    Rect::new(
        r.x as f64,
        r.y as f64,
        (r.x + r.width) as f64,
        (r.y + r.height) as f64,
    )
}

struct Draw {
    index: usize,
    end: usize,
    filtered: bool,
    clips: Arc<[usize]>,
    bounds: Rect,
    raw_bounds: Rect,
}

const BLOCK_SIZE: usize = 32;

struct Snapshot {
    scene: Scene,
    frame: Frame,
    draws: Vec<Draw>,
    blocks: Vec<Rect>,
    bytes: usize,
}

pub struct DamagePlan {
    pub regions: Vec<DamageRect>,
    snapshot: Option<Arc<Snapshot>>,
}

impl DamagePlan {
    #[cfg(feature = "cpu")]
    pub fn full(frame: Frame) -> Self {
        Self {
            regions: vec![DamageRect::full(frame)],
            snapshot: None,
        }
    }
    /// Visit whole layer ranges in paint order. Gaps between draws contain
    /// top-level clip commands, which must always remain balanced.
    pub(super) fn visit(
        &self,
        scene: &Scene,
        region: DamageRect,
        mut replay: impl FnMut(&[Command]) -> Result<(), RenderError>,
    ) -> Result<(), RenderError> {
        let commands = scene.commands();
        let Some(snapshot) = &self.snapshot else {
            return replay(commands);
        };
        let area = rect(region);
        let mut cursor = 0;
        for (draws, bounds) in snapshot.draws.chunks(BLOCK_SIZE).zip(&snapshot.blocks) {
            if intersect(*bounds, area).area() == 0. {
                cursor = draws.last().unwrap().end;
                continue;
            }
            for draw in draws {
                if cursor < draw.index {
                    replay(&commands[cursor..draw.index])?;
                }
                if intersect(draw.bounds, area).area() > 0. {
                    replay(&commands[draw.index..draw.end])?;
                }
                cursor = draw.end;
            }
        }
        replay(&commands[cursor..])
    }
}

pub struct DamageTracker {
    previous: Option<Arc<Snapshot>>,
    target_frame: Option<Frame>,
    config: DamageConfig,
    stats: DamageStats,
}

impl DamageTracker {
    pub fn new(config: DamageConfig) -> Self {
        Self {
            previous: None,
            target_frame: None,
            config,
            stats: Default::default(),
        }
    }
    pub fn invalidate(&mut self) {
        self.previous = None;
        self.target_frame = None;
        self.stats = Default::default();
    }
    pub fn stats(&self) -> DamageStats {
        self.stats
    }
    pub fn plan(
        &self,
        scene: &Scene,
        frame: Frame,
        damage: &FrameDamage,
    ) -> Result<DamagePlan, RenderError> {
        if let FrameDamage::Regions(rects) = damage {
            if self.target_frame != Some(frame) || rects.len() > self.config.max_regions {
                return Err(RenderError::InvalidTarget);
            }
            if rects.iter().any(|r| !r.fits(frame)) {
                return Err(RenderError::InvalidTarget);
            }
            // A partial command stream is never a valid full-frame diff base.
            return Ok(DamagePlan {
                regions: rects.clone(),
                snapshot: None,
            });
        }
        let full = DamageRect::full(frame);
        if let Some(previous) = &self.previous
            && previous.frame == frame
            && previous.scene.same_commands(scene)
        {
            return Ok(DamagePlan {
                regions: Vec::new(),
                snapshot: Some(previous.clone()),
            });
        }
        let snapshot = Snapshot::new(
            scene,
            frame,
            self.config.max_scene_bytes,
            self.previous.as_deref(),
        )?
        .map(Arc::new);
        let mut regions = Vec::new();
        if let (Some(old), Some(new)) = (&self.previous, &snapshot)
            && old.frame == frame
            && self.config.max_regions > 0
        {
            let equal = |before: &Draw, after: &Draw| {
                old.scene.commands()[before.index..before.end]
                    == new.scene.commands()[after.index..after.end]
                    && before.clips.len() == after.clips.len()
                    && before
                        .clips
                        .iter()
                        .zip(after.clips.iter())
                        .all(|(left, right)| {
                            old.scene.commands()[*left] == new.scene.commands()[*right]
                        })
            };
            if old.draws.len() == new.draws.len() {
                for (before, after) in old.draws.iter().zip(&new.draws) {
                    if !equal(before, after) {
                        add(&mut regions, before.bounds, full, self.config.max_regions);
                        add(&mut regions, after.bounds, full, self.config.max_regions);
                    }
                }
            } else {
                let prefix = old
                    .draws
                    .iter()
                    .zip(&new.draws)
                    .take_while(|(a, b)| equal(a, b))
                    .count();
                let suffix = old.draws[prefix..]
                    .iter()
                    .rev()
                    .zip(new.draws[prefix..].iter().rev())
                    .take_while(|(a, b)| equal(a, b))
                    .count();
                for draw in old.draws[prefix..old.draws.len() - suffix]
                    .iter()
                    .chain(&new.draws[prefix..new.draws.len() - suffix])
                {
                    add(&mut regions, draw.bounds, full, self.config.max_regions);
                }
            }
            // A dirty background can cross an unchanged filter. Replay all its
            // inputs together, including filters touched by tile alignment.
            // Bound the work even for long chains of overlapping shadows.
            for pass in 0..8 {
                let mut expanded = false;
                for group in new.draws.iter().filter(|d| d.filtered) {
                    if regions.iter().any(|region| {
                        let area = intersect(group.raw_bounds, rect(*region));
                        area.area() > 0. && area != group.raw_bounds
                    }) {
                        add(
                            &mut regions,
                            group.raw_bounds,
                            full,
                            self.config.max_regions,
                        );
                        expanded = true;
                    }
                }
                if !expanded {
                    break;
                }
                if pass == 7 {
                    regions = vec![full];
                }
            }
            if regions.iter().map(|region| region.pixels()).sum::<u64>() * 5 > full.pixels() * 3 {
                regions = vec![full];
            }
        } else {
            regions.push(full);
        }
        Ok(DamagePlan { regions, snapshot })
    }
    pub fn commit(&mut self, plan: DamagePlan, frame: Frame, pixel_bytes: usize) {
        self.stats = DamageStats {
            regions: plan.regions.len(),
            rasterized_pixels: plan.regions.iter().map(|region| region.pixels()).sum(),
            total_pixels: DamageRect::full(frame).pixels(),
            reused_frame: plan.regions.is_empty(),
            retained_bytes: plan
                .snapshot
                .as_ref()
                .map_or(0, |snapshot| snapshot.bytes)
                .saturating_add(pixel_bytes),
        };
        self.target_frame = Some(frame);
        self.previous = plan.snapshot;
    }
}

impl Snapshot {
    fn new(
        scene: &Scene,
        frame: Frame,
        budget: usize,
        previous: Option<&Self>,
    ) -> Result<Option<Self>, RenderError> {
        let mut bytes = scene.storage_bytes();
        if budget == 0 || bytes > budget {
            return Ok(None);
        }
        let full = rect(DamageRect::full(frame));
        let scale = Affine::scale(frame.scale);
        let mut clip_bounds = vec![full];
        let mut clips = Vec::new();
        let mut shared_clips: Arc<[usize]> = Arc::from([]);
        let mut draws = Vec::new();
        let mut commands = scene.commands().iter().enumerate();
        while let Some((index, command)) = commands.next() {
            let draw = match command {
                Command::PushClip { path, transform } => {
                    let bounds = (scale * Affine::new(transform.0))
                        .transform_rect_bbox(lower_path(path).bounding_box())
                        .inflate(2.0, 2.0);
                    clip_bounds.push(intersect(*clip_bounds.last().unwrap(), bounds));
                    clips.push(index);
                    None
                }
                Command::PopClip => {
                    clip_bounds.pop();
                    clips.pop();
                    None
                }
                // Compare the whole isolated group, including its delimiters.
                Command::PushLayer { layer, transform } => Some(group_bounds(
                    &mut commands,
                    frame,
                    layer.filter_extent(*transform, frame.scale)?,
                )?),
                Command::PopLayer => return Err(RenderError::UnbalancedScope),
                _ => {
                    let reused = previous.filter(|old| old.frame == frame).and_then(|old| {
                        let draw = old.draws.get(draws.len())?;
                        same_geometry(&old.scene.commands()[draw.index], command)
                            .then_some(draw.raw_bounds)
                    });
                    let bounds = match reused {
                        Some(bounds) => bounds,
                        None => command_bounds(command, frame)?,
                    };
                    Some((index + 1, bounds, false))
                }
            };
            if let Some((end, raw_bounds, filtered)) = draw {
                draws.push(Draw {
                    index,
                    end,
                    filtered,
                    clips: shared_clips.clone(),
                    bounds: intersect(raw_bounds, *clip_bounds.last().unwrap()),
                    raw_bounds,
                });
                bytes = bytes.saturating_add(core::mem::size_of::<Draw>() * 2);
            } else {
                shared_clips = clips.clone().into();
                bytes = bytes.saturating_add(clips.len() * core::mem::size_of::<usize>());
            }
            if bytes > budget {
                return Ok(None);
            }
        }
        let count = draws.len().div_ceil(BLOCK_SIZE);
        bytes = bytes.saturating_add(count * size_of::<Rect>());
        if bytes > budget {
            return Ok(None);
        }
        // A block spanning a clip transition must be visited even if all
        // its draws miss. Other blocks can be skipped in one bounds test.
        let mut blocks = Vec::with_capacity(count);
        let mut cursor = 0;
        for chunk in draws.chunks(BLOCK_SIZE) {
            let mut bounds = chunk[0].bounds;
            for draw in chunk {
                bounds = if cursor == draw.index {
                    bounds.union(draw.bounds)
                } else {
                    full
                };
                cursor = draw.end;
            }
            blocks.push(bounds);
        }
        Ok(Some(Self {
            scene: scene.clone(),
            frame,
            draws,
            blocks,
            bytes,
        }))
    }
}

/// The scene is validated. Inner clips may shrink the result but cannot
/// enlarge it. Accumulate nested outsets without recursing on user input.
fn group_bounds<'a>(
    commands: &mut impl Iterator<Item = (usize, &'a Command)>,
    frame: Frame,
    outset: f64,
) -> Result<(usize, Rect, bool), RenderError> {
    let full = rect(DamageRect::full(frame));
    let mut stack = Vec::new();
    let mut padding = outset;
    let mut filtered = outset > 0.;
    let mut bounds: Option<Rect> = None;
    for (index, command) in commands {
        match command {
            Command::PushLayer { layer, transform } => {
                stack.push(padding);
                padding += layer.filter_extent(*transform, frame.scale)?;
                filtered |= padding > 0.;
            }
            Command::PopLayer => match stack.pop() {
                Some(outer) => padding = outer,
                None => return Ok((index + 1, bounds.unwrap_or(Rect::ZERO), filtered)),
            },
            Command::PushClip { .. } | Command::PopClip => {}
            _ => {
                // A shadow can enter the viewport even when its source is outside.
                let area = command_bounds(command, frame)?.inflate(padding, padding);
                let area = intersect(area, full);
                if area.area() > 0. {
                    bounds = Some(bounds.map_or(area, |old| old.union(area)));
                }
            }
        }
    }
    Err(RenderError::UnbalancedScope)
}

fn same_geometry(before: &Command, after: &Command) -> bool {
    match (before, after) {
        (
            Command::Glyphs {
                run: left,
                transform: left_transform,
                ..
            },
            Command::Glyphs {
                run: right,
                transform: right_transform,
                ..
            },
        ) => left == right && left_transform == right_transform,
        (
            Command::Fill {
                path: left,
                transform: left_transform,
                ..
            },
            Command::Fill {
                path: right,
                transform: right_transform,
                ..
            },
        ) => left == right && left_transform == right_transform,
        (
            Command::Stroke {
                path: left,
                transform: left_transform,
                style: left_width,
                ..
            },
            Command::Stroke {
                path: right,
                transform: right_transform,
                style: right_width,
                ..
            },
        ) => left == right && left_transform == right_transform && left_width == right_width,
        _ => before == after,
    }
}

fn command_bounds(command: &Command, frame: Frame) -> Result<Rect, RenderError> {
    let full = rect(DamageRect::full(frame));
    let (bounds, transform, padding) = match command {
        Command::Fill {
            path, transform, ..
        } => (lower_path(path).bounding_box(), transform, 0.0),
        Command::Stroke {
            path,
            transform,
            style,
            ..
        } => (
            lower_path(path).bounding_box(),
            transform,
            style.width * f64::from(style.miter_limit.max(2.)),
        ),
        Command::Image {
            image, transform, ..
        } => (
            Rect::new(
                0.0,
                0.0,
                image.extent().width as f64,
                image.extent().height as f64,
            ),
            transform,
            0.0,
        ),
        Command::Glyphs { run, transform, .. } => {
            use skrifa::{
                GlyphId, MetadataProvider,
                instance::{LocationRef, Size},
            };
            let font = skrifa::FontRef::from_index(run.font.bytes(), run.font.index())
                .map_err(|_| RenderError::InvalidFont)?;
            let coords: Vec<_> = run
                .normalized_coords
                .iter()
                .map(|value| skrifa::instance::NormalizedCoord::from_bits(*value))
                .collect();
            let metrics = font.glyph_metrics(Size::new(run.font_size), LocationRef::new(&coords));
            let mut bounds: Option<Rect> = None;
            for glyph in &run.glyphs {
                let area = if let Some(color) = font.color_glyphs().get(GlyphId::new(glyph.id)) {
                    let Some(area) = super::color_bounds::bounds(
                        &font,
                        &color,
                        LocationRef::new(&coords),
                        run.font_size,
                    ) else {
                        return Ok(full);
                    };
                    area
                } else if let Some(area) = metrics.bounds(GlyphId::new(glyph.id)) {
                    area
                } else {
                    let outlines = font.outline_glyphs();
                    let Some(outline) = outlines.get(GlyphId::new(glyph.id)) else {
                        return Ok(full);
                    };
                    let mut pen = skrifa::outline::pen::ControlBoundsPen::default();
                    if outline
                        .draw(
                            skrifa::outline::DrawSettings::unhinted(
                                Size::new(run.font_size),
                                LocationRef::new(&coords),
                            ),
                            &mut pen,
                        )
                        .is_err()
                    {
                        return Ok(full);
                    }
                    let Some(area) = pen.bounding_box() else {
                        continue;
                    };
                    area
                };
                let local = Rect::new(
                    f64::from(area.x_min),
                    -f64::from(area.y_max),
                    f64::from(area.x_max),
                    -f64::from(area.y_min),
                )
                .inflate(
                    f64::from(run.synthesis.embolden) * 4.0,
                    f64::from(run.synthesis.embolden) * 4.0,
                );
                let area = (Affine::translate((f64::from(glyph.x), f64::from(glyph.y)))
                    * super::glyph_transform(run))
                .transform_rect_bbox(local);
                bounds = Some(bounds.map_or(area, |old| old.union(area)));
            }
            (bounds.unwrap_or(Rect::ZERO), transform, 2.0)
        }
        _ => return Ok(full),
    };
    let bounds = (Affine::scale(frame.scale) * Affine::new(transform.0))
        .transform_rect_bbox(bounds.inflate(padding, padding))
        .inflate(2.0, 2.0);
    Ok(if bounds.is_finite() { bounds } else { full })
}

pub fn intersect(left: Rect, right: Rect) -> Rect {
    let result = left.intersect(right);
    if result.width() <= 0.0 || result.height() <= 0.0 {
        Rect::ZERO
    } else {
        result
    }
}

fn add(regions: &mut Vec<DamageRect>, bounds: Rect, full: DamageRect, limit: usize) {
    if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
        return;
    }
    let mut area = DamageRect {
        x: bounds.x0.floor().max(0.0) as u32,
        y: bounds.y0.floor().max(0.0) as u32,
        width: 0,
        height: 0,
    };
    area.width = (bounds.x1.ceil() as u32)
        .min(full.width)
        .saturating_sub(area.x);
    area.height = (bounds.y1.ceil() as u32)
        .min(full.height)
        .saturating_sub(area.y);
    let right = (area.x + area.width).next_multiple_of(64).min(full.width);
    let bottom = (area.y + area.height).next_multiple_of(32).min(full.height);
    area.x = area.x / 64 * 64;
    area.y = area.y / 32 * 32;
    area.width = right - area.x;
    area.height = bottom - area.y;
    let mut index = 0;
    while index < regions.len() {
        let old = regions[index];
        if area.x <= old.x + old.width
            && old.x <= area.x + area.width
            && area.y <= old.y + old.height
            && old.y <= area.y + area.height
        {
            let right = (area.x + area.width).max(old.x + old.width);
            let bottom = (area.y + area.height).max(old.y + old.height);
            area.x = area.x.min(old.x);
            area.y = area.y.min(old.y);
            area.width = right - area.x;
            area.height = bottom - area.y;
            regions.swap_remove(index);
            index = 0;
        } else {
            index += 1;
        }
    }
    regions.push(area);
    if regions.len() > limit {
        *regions = vec![full];
    }
}
