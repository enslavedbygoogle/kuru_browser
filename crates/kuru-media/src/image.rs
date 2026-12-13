use std::io::Cursor;
use crate::MediaError;
use zune_core::colorspace::ColorSpace;
use zune_image::image::Image;

/// Fast decoded image buffer representation.
#[derive(Debug, Clone)]
pub struct DecodedImage {
    pub width: usize,
    pub height: usize,
    pub rgba_bytes: Vec<u8>,
}

/// Decode raw image bytes (PNG, JPEG, WebP, QOI, BMP) using zune-image.
pub fn decode_image(data: &[u8]) -> Result<DecodedImage, MediaError> {
    if data.is_empty() {
        return Err(MediaError::Image("Empty image payload".into()));
    }

    let cursor = Cursor::new(data);
    let mut img = Image::read(cursor, Default::default())
        .map_err(|e| MediaError::Image(format!("Image decode failed: {e:?}")))?;

    let (width, height) = img.dimensions();
    let _ = img.convert_color(ColorSpace::RGBA);
    let frames = img.flatten_to_u8();
    let rgba_bytes = frames.into_iter().next()
        .ok_or_else(|| MediaError::Image("No frame data extracted".into()))?;

    Ok(DecodedImage {
        width,
        height,
        rgba_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_image_error() {
        assert!(decode_image(&[]).is_err());
    }
}
