//! kuru-media: Self-contained PDF, image decoding, and Win32 decommit slab utilities.
//!
//! Exclusively wraps hayro pure-Rust PDF rasterization (zero JavaScript overhead),
//! fast zune-image decoding, and a Win32 MEM_RESERVE/MEM_COMMIT/MEM_DECOMMIT buffer.

pub mod decommit_slab;
pub mod image;
pub mod pdf;

pub use decommit_slab::DecommitBuffer;
pub use image::{decode_image, DecodedImage};
pub use pdf::{PdfDocument, PdfPageBitmap};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum MediaError {
    #[error("PDF processing error: {0}")]
    Pdf(String),

    #[error("Image decoding error: {0}")]
    Image(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_media_integration() {
        assert!(decode_image(&[]).is_err());
    }
}
