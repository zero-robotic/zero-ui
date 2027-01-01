use crate::contract::{RenderError, RenderLimits};
use crate::types::{Color, Extent};
use alloc::{vec, vec::Vec};

/// Physical target plus logical-to-physical scale. No windowing types required.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub extent: Extent,
    pub scale: f64,
    pub background: Color,
}

impl Frame {
    pub fn validate(self, limits: RenderLimits) -> Result<(), RenderError> {
        if self.extent.width == 0
            || self.extent.height == 0
            || !self.scale.is_finite()
            || self.scale <= 0.0
        {
            return Err(RenderError::InvalidTarget);
        }
        let pixels = u64::from(self.extent.width) * u64::from(self.extent.height);
        if pixels > limits.max_pixels || self.extent.rgba_len().is_none() {
            return Err(RenderError::TargetTooLarge);
        }
        Ok(())
    }
}

/// Tightly packed, premultiplied RGBA8 in sRGB encoding.
pub struct PixelBuffer {
    extent: Extent,
    pixels: Vec<u8>,
}

impl PixelBuffer {
    pub fn new(extent: Extent, limits: RenderLimits) -> Result<Self, RenderError> {
        Frame {
            extent,
            scale: 1.0,
            background: Color::TRANSPARENT,
        }
        .validate(limits)?;
        let len = extent.rgba_len().ok_or(RenderError::TargetTooLarge)?;
        Ok(Self {
            extent,
            pixels: vec![0; len],
        })
    }
    pub fn extent(&self) -> Extent {
        self.extent
    }
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }
    pub fn stride(&self) -> usize {
        self.extent.width as usize * 4
    }
}
