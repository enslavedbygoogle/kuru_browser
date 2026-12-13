use crate::MediaError;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::{render, PixmapSettings, RenderCache, RenderSettings};

/// Rendered raster bitmap of a single PDF page.
#[derive(Debug, Clone)]
pub struct PdfPageBitmap {
    pub width: u32,
    pub height: u32,
    pub rgba_bytes: Vec<u8>,
}

/// Pure-Rust PDF document reader and rasterizer powered by hayro.
/// Executes ZERO JavaScript and isolates PDF parsing from the web engine.
pub struct PdfDocument {
    pdf: Pdf,
}

impl PdfDocument {
    /// Load and validate a PDF document from raw byte data.
    pub fn load(data: &[u8]) -> Result<Self, MediaError> {
        let pdf = Pdf::new(data.to_vec())
            .map_err(|e| MediaError::Pdf(format!("Failed to parse PDF document: {e:?}")))?;
        Ok(Self { pdf })
    }

    /// Total number of pages in the document.
    pub fn page_count(&self) -> usize {
        self.pdf.pages().len()
    }

    /// Render a page by 0-based index.
    pub fn render_page(&self, page_index: usize) -> Result<PdfPageBitmap, MediaError> {
        let pages = self.pdf.pages();
        let page = pages.get(page_index)
            .ok_or_else(|| MediaError::Pdf(format!("Page index {page_index} out of bounds (total {})", pages.len())))?;

        let cache = RenderCache::default();
        let interpreter_settings = InterpreterSettings::default();
        let render_settings = RenderSettings::default();
        let pixmap_settings = PixmapSettings::default();

        let pixmap = render(
            page,
            &cache,
            &interpreter_settings,
            &render_settings,
            &pixmap_settings,
        );

        let width = pixmap.width() as u32;
        let height = pixmap.height() as u32;

        let mut rgba_bytes = Vec::with_capacity((width * height * 4) as usize);
        for pixel in pixmap.data() {
            rgba_bytes.push(pixel.r);
            rgba_bytes.push(pixel.g);
            rgba_bytes.push(pixel.b);
            rgba_bytes.push(pixel.a);
        }

        Ok(PdfPageBitmap {
            width,
            height,
            rgba_bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_pdf_fails_gracefully() {
        let invalid_data = b"not a valid pdf";
        let res = PdfDocument::load(invalid_data);
        assert!(res.is_err());
    }
}
