//! Bounded decoding of all bitmap representations exposed by Skrifa.
use crate::GlyphIssueKind as Issue;
use skrifa::bitmap::{BitmapData, BitmapGlyph};
use zui_render::paint::{ImageLimits, ImageResource};
use zui_render::types::{Color, Extent};

pub(super) fn decode(
    bitmap: &BitmapGlyph<'_>,
    color: Color,
    remaining: usize,
    max_dimension: u32,
) -> Result<ImageResource, Issue> {
    if !bitmap.ppem_x.is_finite()
        || !bitmap.ppem_y.is_finite()
        || bitmap.ppem_x <= 0.0
        || bitmap.ppem_y <= 0.0
    {
        return Err(Issue::InvalidBitmap);
    }
    let limits = ImageLimits {
        max_dimension: max_dimension.min(ImageLimits::default().max_dimension),
        max_bytes: remaining.min(ImageLimits::default().max_bytes),
    };
    match &bitmap.data {
        BitmapData::Png(bytes) => {
            let options = zui_image::DecodeLimits {
                image: limits,
                ..Default::default()
            };
            zui_image::decode_png(bytes, options).map_err(|error| match error {
                zui_image::DecodeError::EncodedTooLarge
                | zui_image::DecodeError::DecoderLimit
                | zui_image::DecodeError::Image(zui_render::paint::ImageError::TooLarge) => {
                    Issue::ImageBudget
                }
                _ => Issue::InvalidBitmap,
            })
        }
        BitmapData::Bgra(bytes) => {
            let extent = checked_extent(bitmap, limits)?;
            if Some(bytes.len()) != extent.rgba_len() {
                return Err(Issue::InvalidBitmap);
            }
            let mut rgba = bytes.to_vec();
            for pixel in rgba.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            ImageResource::from_premultiplied_rgba8(extent, rgba.into(), limits)
                .map_err(|_| Issue::InvalidBitmap)
        }
        BitmapData::Mask(mask) => {
            let extent = checked_extent(bitmap, limits)?;
            if !matches!(mask.bpp, 1 | 2 | 4 | 8) {
                return Err(Issue::InvalidBitmap);
            }
            let mut alpha = vec![0; extent.rgba_len().unwrap() / 4];
            mask.decode_to_slice(extent.width, extent.height, &mut alpha)
                .map_err(|_| Issue::InvalidBitmap)?;
            let mut rgba = Vec::with_capacity(alpha.len() * 4);
            for a in alpha {
                rgba.extend_from_slice(&[
                    color.r,
                    color.g,
                    color.b,
                    ((u16::from(a) * u16::from(color.a) + 127) / 255) as u8,
                ]);
            }
            ImageResource::from_rgba8(extent, rgba, limits).map_err(|_| Issue::InvalidBitmap)
        }
    }
}
fn checked_extent(bitmap: &BitmapGlyph<'_>, limits: ImageLimits) -> Result<Extent, Issue> {
    let extent = Extent::new(bitmap.width, bitmap.height);
    if extent.width == 0 || extent.height == 0 {
        return Err(Issue::InvalidBitmap);
    }
    if extent.width > limits.max_dimension
        || extent.height > limits.max_dimension
        || extent.rgba_len().is_none_or(|len| len > limits.max_bytes)
    {
        return Err(Issue::ImageBudget);
    }
    Ok(extent)
}
#[cfg(test)]
mod tests {
    use super::*;
    use skrifa::bitmap::{MaskData, Origin};
    fn bitmap(data: BitmapData<'_>) -> BitmapGlyph<'_> {
        BitmapGlyph {
            data,
            bearing_x: 0.,
            bearing_y: 0.,
            inner_bearing_x: 0.,
            inner_bearing_y: 0.,
            ppem_x: 16.,
            ppem_y: 16.,
            advance: None,
            width: 2,
            height: 1,
            placement_origin: Origin::TopLeft,
        }
    }
    #[test]
    fn bgra_and_masks_use_premultiplied_rgba_and_enforce_limits() {
        let bgra = bitmap(BitmapData::Bgra(&[0, 0, 128, 128, 0, 255, 0, 255]));
        assert_eq!(
            decode(&bgra, Color::WHITE, 8, 16384).unwrap().bytes(),
            &[128, 0, 0, 128, 0, 255, 0, 255]
        );
        assert_eq!(
            decode(&bgra, Color::WHITE, 7, 16384).unwrap_err(),
            Issue::ImageBudget
        );
        for bpp in [1, 2, 4, 8] {
            let packed = bitmap(BitmapData::Mask(MaskData {
                bpp,
                is_packed: true,
                data: &[255, 255],
            }));
            assert_eq!(
                decode(&packed, Color::rgba(255, 0, 0, 128), 8, 16384)
                    .unwrap()
                    .bytes(),
                &[128, 0, 0, 128, 128, 0, 0, 128]
            );
        }
        let bad = bitmap(BitmapData::Bgra(&[255, 0, 0, 0, 0, 0, 0, 0]));
        assert_eq!(
            decode(&bad, Color::WHITE, 8, 16384).unwrap_err(),
            Issue::InvalidBitmap
        );
    }
}
