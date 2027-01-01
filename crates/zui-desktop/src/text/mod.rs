//! Parley implementation of ZUI's portable text service.
mod geometry;
mod paragraphs;
mod rich;
pub use paragraphs::ParagraphCacheStats;
mod source_cache;
pub use source_cache::{SystemFontCacheLimits, SystemFontCacheStats};
#[cfg(feature = "system-fonts")]
mod system_fonts;
use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontFamilyName, Layout, LayoutContext,
    LineHeight, PositionedLayoutItem, StyleProperty,
};
use std::{collections::BTreeMap, sync::Arc};
use zui_core::api::text::{
    InteractiveTextLayout, TextAlign, TextError, TextLayout, TextLine, TextRequest, TextService,
    TextWidth,
};
use zui_render::paint::{FontResource, FontSource, Glyph, GlyphRun, WeakFontResource};
use zui_render::types::Size;

/// Behavior after the registered family fallback chain cannot cover a glyph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MissingGlyphPolicy {
    /// Keep the original text and render the selected font's glyph zero (.notdef).
    /// Its visible shape depends on the font; no replacement text is inserted.
    #[default]
    FontPlaceholder,
    /// Fail layout, useful for font coverage validation and strict exports.
    Reject,
}

#[derive(Clone, Copy, Debug)]
pub struct TextLimits {
    /// Hard limit for explicitly registered font sources. Shared OS sources are external.
    pub max_font_bytes: usize,
    /// Registered face count and maximum distinct faces in one exported layout.
    pub max_font_faces: usize,
    pub max_text_bytes: usize,
    pub max_glyphs: usize,
    pub max_font_size: f32,
}
impl Default for TextLimits {
    fn default() -> Self {
        Self {
            max_font_bytes: 64 * 1024 * 1024,
            max_font_faces: 64,
            max_text_bytes: 1024 * 1024,
            max_glyphs: 100_000,
            max_font_size: 512.0,
        }
    }
}

pub struct ParleyText {
    fonts: FontContext,
    context: LayoutContext<usize>,
    resources: BTreeMap<(u64, u32), FontResource>,
    system_resources: BTreeMap<(u64, u32), WeakFontResource>,
    system_sources: source_cache::SystemFontCache,
    system_fonts: bool,
    symbol_families: Vec<String>,
    font_bytes: usize,
    epoch: u64,
    limits: TextLimits,
    missing_glyph_policy: MissingGlyphPolicy,
    paragraph_cache: paragraphs::ParagraphCache,
}
impl Default for ParleyText {
    fn default() -> Self {
        Self::new(TextLimits::default())
    }
}
impl ParleyText {
    /// Adjust the soft OS-source retention budget. Active layouts remain valid.
    pub fn set_system_font_cache_limits(&mut self, limits: SystemFontCacheLimits) {
        self.system_sources.set_limits(limits);
        self.fonts.source_cache.prune(0, false);
    }
    pub fn system_font_cache_stats(&self) -> SystemFontCacheStats {
        self.system_sources.stats()
    }
    /// Release warm cache ownership, without invalidating live text or scenes.
    pub fn clear_system_font_cache(&mut self) {
        self.clear_paragraph_cache();
        self.system_sources.clear();
        self.fonts.source_cache.prune(0, false);
    }
    pub fn new(limits: TextLimits) -> Self {
        Self::new_with_policy(limits, MissingGlyphPolicy::default())
    }
    /// Policy is fixed for the service lifetime, so cached layouts remain valid.
    pub fn new_with_policy(limits: TextLimits, missing_glyph_policy: MissingGlyphPolicy) -> Self {
        Self::with_font_source(limits, missing_glyph_policy, false)
    }
    fn with_font_source(
        limits: TextLimits,
        missing_glyph_policy: MissingGlyphPolicy,
        system_fonts: bool,
    ) -> Self {
        let mut fonts = FontContext {
            collection: parley::fontique::Collection::new(parley::fontique::CollectionOptions {
                shared: false,
                system_fonts,
            }),
            source_cache: parley::fontique::SourceCache::new_shared(),
        };
        // Script-based OS fallback may miss Common-script symbols (for example,
        // Helvetica lacks U+25B8 and CoreText's script sample does not select Apple
        // Symbols). Keep installed symbol families as a final explicit fallback.
        // Resolve metadata only; shaping loads font data lazily. Isolated services
        // must never consult or load system fonts.
        let symbol_families = if system_fonts {
            [
                "Apple Symbols",
                "Segoe UI Symbol",
                "Noto Sans Symbols 2",
                "Noto Sans Symbols",
                "Arial Unicode MS",
                "DejaVu Sans",
            ]
            .into_iter()
            .filter(|name| fonts.collection.family_id(name).is_some())
            .map(str::to_owned)
            .collect()
        } else {
            Vec::new()
        };
        Self {
            fonts,
            context: LayoutContext::new(),
            resources: BTreeMap::new(),
            system_resources: BTreeMap::new(),
            system_sources: Default::default(),
            system_fonts,
            symbol_families,
            font_bytes: 0,
            epoch: u64::from(system_fonts),
            limits,
            missing_glyph_policy,
            paragraph_cache: Default::default(),
        }
    }
    /// Registers caller-owned bytes, never discovers or reads operating-system fonts.
    /// Registration is staged in a cloned collection so invalid data/budgets do not
    /// partially change the active font set or its epoch.
    pub fn register_font(&mut self, bytes: Arc<[u8]>) -> Result<Vec<String>, TextError> {
        let total = self
            .font_bytes
            .checked_add(bytes.len())
            .ok_or(TextError::BudgetExceeded)?;
        if total > self.limits.max_font_bytes {
            return Err(TextError::BudgetExceeded);
        }
        let epoch = self.epoch.checked_add(1).ok_or(TextError::BudgetExceeded)?;
        let blob = parley::fontique::Blob::new(Arc::new(bytes.clone()));
        let blob_id = blob.id();
        let mut collection = self.fonts.collection.clone();
        let registered = collection.register_fonts(blob, None);
        let faces: usize = registered.iter().map(|(_, fonts)| fonts.len()).sum();
        if faces == 0 {
            return Err(TextError::InvalidFont);
        }
        if faces
            > self
                .limits
                .max_font_faces
                .saturating_sub(self.resources.len())
        {
            return Err(TextError::BudgetExceeded);
        }
        let source = FontSource::new(bytes.clone()).map_err(|_| TextError::InvalidFont)?;
        let mut resources = Vec::new();
        let mut names = Vec::new();
        for (family, fonts) in registered {
            let name = collection
                .family_name(family)
                .ok_or(TextError::InvalidFont)?
                .to_owned();
            if !names.contains(&name) {
                names.push(name);
            }
            for font in fonts {
                let resource = FontResource::from_source(source.clone(), font.index())
                    .map_err(|_| TextError::InvalidFont)?;
                resources.push(((blob_id, font.index()), resource));
            }
        }
        self.fonts.collection = collection;
        self.resources.extend(resources);
        self.font_bytes = total;
        self.epoch = epoch;
        Ok(names)
    }
}

impl ParleyText {
    fn shape(&mut self, request: &TextRequest<'_>) -> Result<Layout<usize>, TextError> {
        self.shape_spans(request, &[])
    }
    fn shape_spans(
        &mut self,
        request: &TextRequest<'_>,
        spans: &[zui_core::api::text::StyleSpan],
    ) -> Result<Layout<usize>, TextError> {
        self.shape_paragraph(request, spans, &Default::default(), &[])
    }
    fn shape_paragraph(
        &mut self,
        request: &TextRequest<'_>,
        spans: &[zui_core::api::text::StyleSpan],
        paragraph: &zui_core::api::text::ParagraphStyle,
        objects: &[zui_core::api::text::InlineObject],
    ) -> Result<Layout<usize>, TextError> {
        self.shape_paragraph_with_fallback(request, spans, paragraph, objects, &[])
    }

    fn shape_paragraph_with_fallback(
        &mut self,
        request: &TextRequest<'_>,
        spans: &[zui_core::api::text::StyleSpan],
        paragraph: &zui_core::api::text::ParagraphStyle,
        objects: &[zui_core::api::text::InlineObject],
        missing: &[std::ops::Range<usize>],
    ) -> Result<Layout<usize>, TextError> {
        self.fonts.source_cache.prune(0, false);
        let style = request.style;
        if !style.font_size.is_finite()
            || style.font_size <= 0.0
            || style.font_size > self.limits.max_font_size
            || !style.line_height.is_finite()
            || style.line_height <= 0.0
            || style.families.is_empty()
        {
            return Err(TextError::InvalidStyle);
        }
        if request.text.len() > self.limits.max_text_bytes {
            return Err(TextError::BudgetExceeded);
        }
        if let TextWidth::AtMost(width) = request.width
            && (!width.is_finite() || width < 0.0)
        {
            return Err(TextError::InvalidWidth);
        }
        if !self.system_fonts && self.resources.is_empty() {
            return Err(TextError::NoFonts);
        }
        for family in &style.families {
            if self.fonts.collection.family_id(family).is_none() {
                return Err(TextError::UnknownFamily(family.clone()));
            }
        }
        let families = font_stack(&style.families, &[]);
        for span in spans {
            span.style.validate()?;
            if span
                .style
                .font_size
                .is_some_and(|size| size > self.limits.max_font_size)
            {
                return Err(TextError::InvalidStyle);
            }
            for family in span.style.families.iter().flatten() {
                if self.fonts.collection.family_id(family).is_none() {
                    return Err(TextError::UnknownFamily(family.clone()));
                }
            }
        }
        let mut builder = self
            .context
            .ranged_builder(&mut self.fonts, request.text, 1.0, true);
        builder.push_default(StyleProperty::FontFamily(FontFamily::List(
            families.as_slice().into(),
        )));
        builder.push_default(StyleProperty::FontSize(style.font_size));
        builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
            style.line_height,
        )));
        for (index, span) in spans.iter().enumerate() {
            let range = span.range.clone();
            let s = &span.style;
            builder.push(StyleProperty::Brush(index + 1), range.clone());
            if let Some(size) = s.font_size {
                builder.push(StyleProperty::FontSize(size), range.clone());
            }
            if let Some(weight) = s.weight {
                builder.push(
                    StyleProperty::FontWeight(parley::FontWeight::new(f32::from(weight))),
                    range.clone(),
                );
            }
            if let Some(italic) = s.italic {
                builder.push(
                    StyleProperty::FontStyle(if italic {
                        parley::FontStyle::Italic
                    } else {
                        parley::FontStyle::Normal
                    }),
                    range.clone(),
                );
            }
            if let Some(families) = &s.families {
                let names = font_stack(families, &[]);
                builder.push(
                    StyleProperty::FontFamily(FontFamily::List(names.as_slice().into())),
                    range.clone(),
                );
            }
            if let Some(value) = s.underline {
                builder.push(StyleProperty::Underline(value), range.clone());
            }
            if let Some(value) = s.strikethrough {
                builder.push(StyleProperty::Strikethrough(value), range);
            }
        }
        // Only retry clusters left unresolved by the normal family + script chain.
        // Broad Unicode fonts must not replace successful CJK/emoji OS fallback.
        for range in missing {
            let preferred = spans
                .iter()
                .rev()
                .find_map(|span| {
                    span.range
                        .contains(&range.start)
                        .then_some(span.style.families.as_ref())
                        .flatten()
                })
                .unwrap_or(&style.families);
            let names = font_stack(preferred, &self.symbol_families);
            builder.push(
                StyleProperty::FontFamily(FontFamily::List(names.as_slice().into())),
                range.clone(),
            );
        }
        for (id, object) in objects.iter().enumerate() {
            builder.push_inline_box(parley::InlineBox {
                id: id as u64,
                kind: parley::InlineBoxKind::InFlow,
                index: object.byte_index,
                width: object.size.width as f32,
                height: object.size.height as f32,
                baseline: Some(object.baseline),
                vertical_align: parley::VerticalAlign::BASELINE,
            });
        }
        let mut layout: Layout<usize> = builder.build(request.text);
        layout.set_text_indent(
            paragraph.indent,
            parley::IndentOptions {
                hanging: paragraph.hanging,
                each_line: false,
            },
        );
        let width = match request.width {
            TextWidth::Unbounded => None,
            TextWidth::AtMost(width) => Some(width),
            TextWidth::MinContent => Some(layout.calculate_content_widths().min),
        };
        layout.break_all_lines(width);
        layout.align(
            match style.align {
                TextAlign::Start => Alignment::Start,
                TextAlign::Center => Alignment::Center,
                TextAlign::End => Alignment::End,
            },
            AlignmentOptions::default(),
        );
        let size = Size::new(layout.full_width() as f64, layout.height() as f64);
        if !size.is_valid() {
            return Err(TextError::InvalidStyle);
        }
        if missing.is_empty() && !self.symbol_families.is_empty() {
            let mut unresolved = Vec::new();
            for line in layout.lines() {
                for item in line.items() {
                    if let PositionedLayoutItem::GlyphRun(run) = item {
                        for cluster in run.run().clusters() {
                            if cluster.glyphs().any(|glyph| glyph.id == 0) {
                                unresolved.push(cluster.text_range());
                            }
                        }
                    }
                }
            }
            if !unresolved.is_empty() {
                return self.shape_paragraph_with_fallback(
                    request,
                    spans,
                    paragraph,
                    objects,
                    &unresolved,
                );
            }
        }
        Ok(layout)
    }
    fn export(&mut self, layout: &Layout<usize>) -> Result<TextLayout, TextError> {
        let size = Size::new(layout.full_width() as f64, layout.height() as f64);
        let mut runs = Vec::new();
        let mut lines = Vec::new();
        let mut glyph_count = 0_usize;
        // Stage newly used system faces. Failed exports do not publish new
        // resource identities. The lookup cache never owns system font data.
        let mut pending_resources = BTreeMap::new();
        self.system_resources
            .retain(|_, resource| resource.upgrade().is_some());
        for line in layout.lines() {
            lines.push(TextLine {
                text_range: line.text_range(),
                baseline: line.metrics().baseline,
                height: line.metrics().line_height,
            });
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(positioned) = item else {
                    continue;
                };
                let run = positioned.run();
                let font = run.font();
                let key = (font.data.id(), font.index);
                let resource = if let Some(resource) = self
                    .resources
                    .get(&key)
                    .or_else(|| pending_resources.get(&key))
                {
                    resource.clone()
                } else if let Some(resource) = self
                    .system_resources
                    .get(&key)
                    .and_then(WeakFontResource::upgrade)
                {
                    resource
                } else {
                    if !self.system_fonts {
                        return Err(TextError::InvalidFont);
                    }
                    // Keep the OS blob and collection index intact. Fontique and
                    // rendering now share the same backing data, including bitmap
                    // and color tables; exporting one glyph never copies a font.
                    let source = self.system_sources.get(font.data.id()).or_else(|| {
                        pending_resources
                            .range((font.data.id(), 0)..=(font.data.id(), u32::MAX))
                            .next()
                            .map(|(_, resource)| resource.source().clone())
                    });
                    let source = match source {
                        Some(source) => source,
                        None => FontSource::external(Arc::new(font.data.clone()))
                            .map_err(|_| TextError::InvalidFont)?,
                    };
                    let resource = FontResource::from_source(source, font.index)
                        .map_err(|_| TextError::InvalidFont)?;
                    pending_resources.insert(key, resource.clone());
                    resource
                };
                let mut glyphs = Vec::new();
                for glyph in positioned.positioned_glyphs() {
                    if glyph.id == 0 && self.missing_glyph_policy == MissingGlyphPolicy::Reject {
                        return Err(TextError::MissingGlyph);
                    }
                    if !glyph.x.is_finite() || !glyph.y.is_finite() {
                        return Err(TextError::InvalidStyle);
                    }
                    glyph_count += 1;
                    if glyph_count > self.limits.max_glyphs {
                        return Err(TextError::BudgetExceeded);
                    }
                    glyphs.push(Glyph {
                        id: glyph.id,
                        x: glyph.x,
                        y: glyph.y,
                    });
                }
                runs.push(GlyphRun {
                    synthesis: zui_render::paint::FontSynthesis {
                        skew: -run.synthesis().skew().unwrap_or(0.0).to_radians().tan(),
                        embolden: if run.synthesis().embolden() {
                            run.font_size() / 48.0
                        } else {
                            0.0
                        },
                    },
                    font: resource,
                    font_size: run.font_size(),
                    glyphs,
                    normalized_coords: run
                        .normalized_coords()
                        .iter()
                        .map(|coord| coord.to_bits())
                        .collect(),
                });
            }
        }
        let faces: std::collections::BTreeSet<_> = runs.iter().map(|run| run.font.id()).collect();
        if faces.len() > self.limits.max_font_faces {
            return Err(TextError::BudgetExceeded);
        }
        // Only successful exports enter the warm cache. Source identities are
        // shared across faces and updated on each successful use for LRU order.
        for line in layout.lines() {
            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(positioned) = item {
                    let font = positioned.run().font();
                    let key = (font.data.id(), font.index);
                    if let Some(resource) = pending_resources.get(&key) {
                        self.system_sources
                            .remember(font.data.id(), resource.source());
                    } else if let Some(resource) = self
                        .system_resources
                        .get(&key)
                        .and_then(WeakFontResource::upgrade)
                    {
                        self.system_sources
                            .remember(font.data.id(), resource.source());
                    }
                }
            }
        }
        self.system_sources.trim();
        self.system_resources.extend(
            pending_resources
                .into_iter()
                .map(|(key, resource)| (key, resource.downgrade())),
        );
        // Lazy materialization does not change font selection or the epoch.
        Ok(TextLayout {
            size,
            first_baseline: layout.first_baseline(),
            lines,
            runs,
            font_epoch: self.epoch,
        })
    }
}

impl TextService for ParleyText {
    fn layout_rich(
        &mut self,
        request: zui_core::api::text::RichTextRequest<'_>,
    ) -> Result<zui_core::api::text::RichTextLayout, TextError> {
        self.rich_paragraphs(request)
    }

    fn font_epoch(&self) -> u64 {
        self.epoch
    }
    fn layout(&mut self, request: TextRequest<'_>) -> Result<TextLayout, TextError> {
        let shaped = self.shape(&request);
        self.fonts.source_cache.prune(0, false);
        let shaped = shaped?;
        self.export(&shaped)
    }
    fn layout_interactive(
        &mut self,
        request: TextRequest<'_>,
    ) -> Result<InteractiveTextLayout, TextError> {
        let shaped = self.shape(&request);
        self.fonts.source_cache.prune(0, false);
        let shaped = shaped?;
        let result = self.export(&shaped);
        let layout = result?;
        let geometry = Arc::new(geometry::ParleyGeometry::new(shaped, request.text));
        Ok(InteractiveTextLayout { layout, geometry })
    }
}

// Share fallback order between default styles and rich-text family overrides.
fn font_stack<'a>(preferred: &'a [String], symbols: &'a [String]) -> Vec<FontFamilyName<'a>> {
    preferred
        .iter()
        .chain(symbols.iter().filter(|name| !preferred.contains(name)))
        .map(|name| FontFamilyName::Named(name.as_str().into()))
        .collect()
}
