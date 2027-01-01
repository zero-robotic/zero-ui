use crate::paint::{
    Brush, FillRule, GlyphRun, ImageResource, Layer, Painter, Path, RenderError, RenderLimits,
    StrokeStyle,
};
use crate::types::{Affine, Color};
use alloc::{collections::BTreeSet, sync::Arc, vec::Vec};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageSampling {
    Nearest,
    #[default]
    Bilinear,
}

/// Replay in order. Clip and layer scopes must be properly nested.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Native image pixels occupy [0, width] × [0, height] before transform.
    Image {
        image: ImageResource,
        sampling: ImageSampling,
        transform: Affine,
    },
    Glyphs {
        run: GlyphRun,
        color: Color,
        transform: Affine,
    },
    Fill {
        path: Path,
        brush: Brush,
        rule: FillRule,
        transform: Affine,
    },
    Stroke {
        path: Path,
        brush: Brush,
        style: StrokeStyle,
        transform: Affine,
    },
    PushClip {
        path: Path,
        transform: Affine,
    },
    PopClip,
    PushLayer {
        layer: Layer,
        transform: Affine,
    },
    PopLayer,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub(super) commands: Arc<Vec<Command>>,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }
    /// Build a scene from portable commands. Renderers still validate all limits.
    pub fn from_commands(commands: Vec<Command>) -> Self {
        Self {
            commands: Arc::new(commands),
        }
    }
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }
    pub fn same_commands(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.commands, &other.commands) || self.commands == other.commands
    }
    pub fn clear(&mut self) {
        if let Some(commands) = Arc::get_mut(&mut self.commands) {
            commands.clear();
        } else {
            *self = Self::new();
        }
    }
    pub fn storage_bytes(&self) -> usize {
        self.commands.iter().fold(
            self.commands
                .capacity()
                .saturating_mul(core::mem::size_of::<Command>()),
            |bytes, command| {
                bytes.saturating_add(match command {
                    Command::Fill { path, brush, .. } => {
                        path.storage_bytes().saturating_add(brush.storage_bytes())
                    }
                    Command::Stroke {
                        path, brush, style, ..
                    } => path
                        .storage_bytes()
                        .saturating_add(brush.storage_bytes())
                        .saturating_add(
                            style
                                .dash
                                .as_ref()
                                .map_or(0, |d| size_of_val(d.intervals.as_ref())),
                        ),
                    Command::PushClip { path, .. } => path.storage_bytes(),
                    Command::Glyphs { run, .. } => run
                        .glyphs
                        .capacity()
                        .saturating_mul(core::mem::size_of::<crate::paint::Glyph>())
                        .saturating_add(run.normalized_coords.capacity().saturating_mul(2)),
                    _ => 0,
                })
            },
        )
    }
    pub fn painter(&mut self) -> Painter<'_> {
        Painter {
            scene: self,
            transform: Affine::IDENTITY,
        }
    }

    /// Validate before backend submission, including aggregate complexity limits.
    pub fn validate(&self, limits: RenderLimits) -> Result<(), RenderError> {
        self.validate_at_scale(limits, 1.)
    }

    /// Validate including the physical extent of filters at the target scale.
    pub fn validate_at_scale(&self, limits: RenderLimits, scale: f64) -> Result<(), RenderError> {
        if !scale.is_finite() || scale <= 0. {
            return Err(RenderError::InvalidTarget);
        }
        #[derive(PartialEq)]
        enum Scope {
            Clip,
            Layer,
        }
        if self.commands.len() > limits.max_commands {
            return Err(RenderError::SceneTooComplex);
        }
        let mut scopes = Vec::new();
        let mut elements = 0_usize;
        let mut glyphs = 0_usize;
        let mut font_bytes = 0_usize;
        let mut fonts = BTreeSet::new();
        let mut images = BTreeSet::new();
        let mut image_bytes = 0usize;
        for command in self.commands.iter() {
            let (path, transform) = match command {
                Command::Image {
                    image, transform, ..
                } => {
                    if !transform.is_finite() {
                        return Err(RenderError::InvalidGeometry);
                    }
                    if images.insert(image.id()) {
                        image_bytes = image_bytes
                            .checked_add(image.bytes().len())
                            .ok_or(RenderError::SceneTooComplex)?;
                    }
                    if images.len() > limits.max_images || image_bytes > limits.max_image_bytes {
                        return Err(RenderError::SceneTooComplex);
                    }
                    continue;
                }
                Command::Glyphs { run, transform, .. } => {
                    glyphs = glyphs
                        .checked_add(run.glyphs.len())
                        .ok_or(RenderError::SceneTooComplex)?;
                    if fonts.insert(run.font.source().id()) {
                        font_bytes = font_bytes
                            .checked_add(run.font.source().budget_bytes())
                            .ok_or(RenderError::SceneTooComplex)?;
                    }
                    if glyphs > limits.max_glyphs || font_bytes > limits.max_font_bytes {
                        return Err(RenderError::SceneTooComplex);
                    }
                    if !transform.is_finite()
                        || !run.synthesis.skew.is_finite()
                        || run.synthesis.skew.abs() > 4.0
                        || !run.synthesis.embolden.is_finite()
                        || run.synthesis.embolden < 0.0
                        || run.synthesis.embolden > run.font_size
                        || !run.font_size.is_finite()
                        || run.font_size <= 0.0
                        || run
                            .glyphs
                            .iter()
                            .any(|glyph| !glyph.x.is_finite() || !glyph.y.is_finite())
                        || run
                            .normalized_coords
                            .iter()
                            .any(|coord| !(-16384..=16384).contains(coord))
                    {
                        return Err(RenderError::InvalidGeometry);
                    }
                    continue;
                }
                Command::Fill {
                    path,
                    transform,
                    brush,
                    ..
                } => {
                    brush.validate()?;
                    (path, transform)
                }
                Command::Stroke {
                    path,
                    transform,
                    style,
                    brush,
                } => {
                    brush.validate()?;
                    style.validate()?;
                    if let Some(dash) = &style.dash {
                        elements = elements
                            .checked_add(dash.segments(path))
                            .ok_or(RenderError::SceneTooComplex)?;
                    }
                    (path, transform)
                }
                Command::PushClip { path, transform } => {
                    scopes.push(Scope::Clip);
                    if scopes.len() > limits.max_scope_depth {
                        return Err(RenderError::SceneTooComplex);
                    }
                    (path, transform)
                }
                Command::PushLayer { layer, transform } => {
                    layer.validate(*transform, scale, limits.max_filter_extent)?;
                    if !transform.is_finite() {
                        return Err(RenderError::InvalidGeometry);
                    }
                    scopes.push(Scope::Layer);
                    if scopes.len() > limits.max_scope_depth {
                        return Err(RenderError::SceneTooComplex);
                    }
                    continue;
                }
                Command::PopClip | Command::PopLayer => {
                    if !matches!(
                        (scopes.pop(), command),
                        (Some(Scope::Layer), Command::PopLayer)
                            | (Some(Scope::Clip), Command::PopClip)
                    ) {
                        return Err(RenderError::UnbalancedScope);
                    }
                    continue;
                }
            };
            elements = elements
                .checked_add(path.elements().len())
                .ok_or(RenderError::SceneTooComplex)?;
            if elements > limits.max_path_elements {
                return Err(RenderError::SceneTooComplex);
            }
            if !path.is_valid() || !transform.is_finite() {
                return Err(RenderError::InvalidGeometry);
            }
        }
        if !scopes.is_empty() {
            return Err(RenderError::UnbalancedScope);
        }
        Ok(())
    }
}

/// Spare command and path capacity relative to the last validated full
/// submission. A patch can release capacity and later reuse it without
/// revalidating unrelated nodes. Reset on every full submission.
#[derive(Default)]
pub struct RegionalBudget {
    commands: usize,
    elements: usize,
}

impl RegionalBudget {
    /// Changes to scope nesting, resources or dashed paths need full validation.
    /// On failure the caller must submit a full scene and reset the budget.
    pub fn replace(&mut self, old: &Scene, new: &Scene) -> bool {
        use Command::*;
        fn plain(cmd: &Command) -> Option<usize> {
            match cmd {
                Fill { path, .. } => Some(path.elements().len()),
                Stroke { path, style, .. } if style.dash.is_none() => Some(path.elements().len()),
                _ => None,
            }
        }
        let old = old.commands();
        let new = new.commands();
        let common = old.len().min(new.len());
        for (before, after) in old.iter().zip(new) {
            match (before, after) {
                (Glyphs { run: a, .. }, Glyphs { run: b, .. }) if a == b => (),
                (Image { image: a, .. }, Image { image: b, .. }) if a == b => (),
                (PushClip { path: a, .. }, PushClip { path: b, .. })
                    if b.elements().len() <= a.elements().len() =>
                {
                    continue;
                }
                _ => match (plain(before), plain(after)) {
                    (Some(a), Some(b)) => {
                        let Some(left) = (self.elements + a).checked_sub(b) else {
                            return false;
                        };
                        self.elements = left;
                    }
                    _ if before == after => continue,
                    _ => return false,
                },
            }
        }
        for cmd in &old[common..] {
            let Some(count) = plain(cmd) else {
                return false;
            };
            self.commands += 1;
            self.elements += count;
        }
        for cmd in &new[common..] {
            let Some(count) = plain(cmd) else {
                return false;
            };
            if self.commands == 0 || self.elements < count {
                return false;
            }
            self.commands -= 1;
            self.elements -= count;
        }
        true
    }
}
