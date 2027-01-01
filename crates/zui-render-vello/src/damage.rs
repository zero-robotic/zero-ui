#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageConfig {
    pub max_regions: usize,
    pub max_scene_bytes: usize,
    pub max_pixel_bytes: usize,
}

#[cfg(any(feature = "gpu", feature = "cpu"))]
impl DamageConfig {
    pub(crate) fn supports_updates(self, extent: zui_render::types::Extent) -> bool {
        self.max_regions >= zui_render::renderer::FrameDamage::MAX_REGIONS
            && self.max_scene_bytes != 0
            && extent
                .rgba_len()
                .is_some_and(|bytes| bytes <= self.max_pixel_bytes / 2)
    }
}

impl Default for DamageConfig {
    fn default() -> Self {
        Self {
            max_regions: 24,
            max_scene_bytes: 16 * 1024 * 1024,
            max_pixel_bytes: 128 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DamageStats {
    pub regions: usize,
    pub rasterized_pixels: u64,
    pub total_pixels: u64,
    pub reused_frame: bool,
    pub retained_bytes: usize,
}
