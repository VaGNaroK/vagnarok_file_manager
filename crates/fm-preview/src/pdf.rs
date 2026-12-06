//! Renderização 100% Rust de páginas PDF para o QuickLook e prévia do Inspetor via `hayro`.

use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use tokio_util::sync::CancellationToken;

use crate::{ThumbnailRgba, open_shared_read};

/// Limite máximo de tamanho (64 MiB) para leitura em memória de PDFs no QuickLook.
pub const MAX_PDF_PREVIEW_BYTES: usize = 64 * 1024 * 1024;
/// Limite absoluto de dimensão de saída (pixels) por lado para impedir alocação excessiva de RAM.
const MAX_RENDER_SIDE_PX: f32 = 3072.0;

/// Erros tratados na leitura e rasterização de PDF no QuickLook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfPreviewError {
    Cancelled,
    TooLarge,
    PasswordProtected,
    EmptyDocument,
    InvalidPdf,
    Io,
}

/// Página PDF rasterizada em RGBA8 pronta para exibição no Iced.
#[derive(Debug, Clone)]
pub struct PdfRenderedPage {
    pub page_index: usize,
    pub total_pages: usize,
    pub rgba: ThumbnailRgba,
}

/// Retorna `true` quando a extensão corresponde a um documento PDF.
#[must_use]
pub fn is_pdf_extension(ext: Option<&str>) -> bool {
    ext.is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// Lê os bytes de um arquivo PDF em disco respeitando compartilhamento permissivo no Windows,
/// cancelamento e teto de tamanho (`MAX_PDF_PREVIEW_BYTES`).
pub fn read_pdf_bytes_bounded(
    path: &Path,
    cancel: &CancellationToken,
) -> Result<Arc<Vec<u8>>, PdfPreviewError> {
    if cancel.is_cancelled() {
        return Err(PdfPreviewError::Cancelled);
    }
    let file = open_shared_read(path).ok_or(PdfPreviewError::Io)?;
    if let Ok(meta) = file.metadata()
        && meta.len() > MAX_PDF_PREVIEW_BYTES as u64
    {
        return Err(PdfPreviewError::TooLarge);
    }

    let mut reader = file.take((MAX_PDF_PREVIEW_BYTES + 1) as u64);
    let mut buf = Vec::new();
    reader
        .read_to_end(&mut buf)
        .map_err(|_| PdfPreviewError::Io)?;
    if cancel.is_cancelled() {
        return Err(PdfPreviewError::Cancelled);
    }
    if buf.len() > MAX_PDF_PREVIEW_BYTES {
        return Err(PdfPreviewError::TooLarge);
    }
    Ok(Arc::new(buf))
}

/// Rasteriza a página `page_index` (0-based, limitada ao intervalo válido do documento)
/// em um buffer RGBA8 cabendo dentro de `max_px` no lado maior.
///
/// Toda a execução do parser/rasterizador fica isolada em `catch_unwind` para que PDFs
/// malformados jamais derrubem o processo principal.
pub fn render_pdf_page_from_bytes(
    bytes: Arc<Vec<u8>>,
    page_index: usize,
    max_px: u32,
    cancel: &CancellationToken,
) -> Result<PdfRenderedPage, PdfPreviewError> {
    if cancel.is_cancelled() {
        return Err(PdfPreviewError::Cancelled);
    }
    if bytes.is_empty() {
        return Err(PdfPreviewError::InvalidPdf);
    }

    let clamped_max_px = (max_px.max(64) as f32).min(MAX_RENDER_SIDE_PX);
    let cancel_ref = cancel;

    let rendered = catch_unwind(AssertUnwindSafe(move || {
        let pdf = Pdf::new(bytes).map_err(|err| match err {
            LoadPdfError::Decryption(_) => PdfPreviewError::PasswordProtected,
            LoadPdfError::Invalid => PdfPreviewError::InvalidPdf,
        })?;
        if cancel_ref.is_cancelled() {
            return Err(PdfPreviewError::Cancelled);
        }

        let pages = pdf.pages();
        let total_pages = pages.len();
        if total_pages == 0 {
            return Err(PdfPreviewError::EmptyDocument);
        }
        let target_index = page_index.min(total_pages - 1);
        let page = &pages[target_index];
        let (pt_w, pt_h) = page.render_dimensions();
        if !pt_w.is_finite() || !pt_h.is_finite() || pt_w <= 0.0 || pt_h <= 0.0 {
            return Err(PdfPreviewError::InvalidPdf);
        }

        let max_side = pt_w.max(pt_h);
        let mut scale = (clamped_max_px / max_side).clamp(0.25, 4.0);
        if (pt_w * scale) > MAX_RENDER_SIDE_PX || (pt_h * scale) > MAX_RENDER_SIDE_PX {
            scale = (MAX_RENDER_SIDE_PX / max_side).max(0.1);
        }
        if (pt_w * scale) < 1.0 || (pt_h * scale) < 1.0 {
            return Err(PdfPreviewError::InvalidPdf);
        }

        let cache = RenderCache::new();
        let interpreter_settings = InterpreterSettings::default();
        let render_settings = RenderSettings::default();
        let pixmap_settings = PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        };

        let pixmap = render(
            page,
            &cache,
            &interpreter_settings,
            &render_settings,
            &pixmap_settings,
        );
        if cancel_ref.is_cancelled() {
            return Err(PdfPreviewError::Cancelled);
        }

        let width = u32::from(pixmap.width());
        let height = u32::from(pixmap.height());
        if width == 0 || height == 0 {
            return Err(PdfPreviewError::InvalidPdf);
        }

        let mut pixels = pixmap.data_as_u8_slice().to_vec();
        unpremultiply_rgba_in_place(&mut pixels);

        Ok(PdfRenderedPage {
            page_index: target_index,
            total_pages,
            rgba: ThumbnailRgba {
                width,
                height,
                pixels,
            },
        })
    }));

    match rendered {
        Ok(res) => res,
        Err(_) => Err(PdfPreviewError::InvalidPdf),
    }
}

fn unpremultiply_rgba_in_place(pixels: &mut [u8]) {
    let (chunks, _) = pixels.as_chunks_mut::<4>();
    for px in chunks {
        let a = px[3];
        if a > 0 && a < 255 {
            let alpha = u16::from(a);
            px[0] = ((u16::from(px[0]) * 255 + alpha / 2) / alpha).min(255) as u8;
            px[1] = ((u16::from(px[1]) * 255 + alpha / 2) / alpha).min(255) as u8;
            px[2] = ((u16::from(px[2]) * 255 + alpha / 2) / alpha).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Constrói um PDF 1.4 sintético válido com 2 páginas para testes determinísticos sem fixtures externas.
    fn build_two_page_sample_pdf() -> Vec<u8> {
        let objects: [&str; 5] = [
            "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n",
            "2 0 obj\n<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>\nendobj\n",
            "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents 5 0 R >>\nendobj\n",
            "4 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >>\nendobj\n",
            "5 0 obj\n<< /Length 27 >>\nstream\n0 0 1 rg 10 10 80 80 re f\nendstream\nendobj\n",
        ];

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        let mut offsets = Vec::with_capacity(objects.len());
        for obj in objects {
            offsets.push(pdf.len());
            pdf.extend_from_slice(obj.as_bytes());
        }
        let xref_offset = pdf.len();
        pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for off in offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
                objects.len() + 1,
                xref_offset
            )
            .as_bytes(),
        );
        pdf
    }

    #[test]
    fn recognizes_pdf_extension_case_insensitively() {
        assert!(is_pdf_extension(Some("pdf")));
        assert!(is_pdf_extension(Some("PDF")));
        assert!(!is_pdf_extension(Some("png")));
        assert!(!is_pdf_extension(None));
    }

    #[test]
    fn renders_two_page_pdf_and_clamps_out_of_range_index() {
        let bytes = Arc::new(build_two_page_sample_pdf());
        let cancel = CancellationToken::new();

        let p0 =
            render_pdf_page_from_bytes(Arc::clone(&bytes), 0, 300, &cancel).expect("render page 0");
        assert_eq!(p0.page_index, 0);
        assert_eq!(p0.total_pages, 2);
        assert_eq!(p0.rgba.width, 200);
        assert_eq!(p0.rgba.height, 300);
        assert_eq!(
            p0.rgba.pixels.len(),
            (p0.rgba.width * p0.rgba.height * 4) as usize
        );

        // Página 2 (índice 1) tem MediaBox paisagem 300x200; índice 99 deve ser clampado para 1.
        let p1 = render_pdf_page_from_bytes(bytes, 99, 300, &cancel).expect("render page 1");
        assert_eq!(p1.page_index, 1);
        assert_eq!(p1.total_pages, 2);
        assert_eq!(p1.rgba.width, 300);
        assert_eq!(p1.rgba.height, 200);
    }

    #[test]
    fn rejects_corrupted_pdf_cleanly() {
        let bytes = Arc::new(b"not a valid pdf payload".to_vec());
        let err = render_pdf_page_from_bytes(bytes, 0, 300, &CancellationToken::new())
            .expect_err("corrupted pdf must fail cleanly");
        assert_eq!(err, PdfPreviewError::InvalidPdf);
    }
}
