use std::io::Cursor;
use std::path::Path;

use fast_image_resize::Resizer;
use fast_image_resize::images::Image;
use grammers_client::Client;
use grammers_client::media::{Downloadable, Media};
use image::ImageEncoder;
use image::codecs::jpeg::JpegEncoder;

use crate::channel::DriveChannelRef;
use crate::error::TelegramError;

const MAX_THUMB_DIM: u32 = 320;
const MAX_LOCAL_IMAGE_BYTES: u64 = 40 * 1024 * 1024;

/// Gera uma miniatura JPEG (`<= 320px`) de uma imagem local para anexar ao documento no Telegram.
/// Executa de forma síncrona e deve ser chamada em `tokio::task::spawn_blocking`.
pub fn generate_upload_thumbnail_blocking(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_LOCAL_IMAGE_BYTES {
        return None;
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
    ) {
        return None;
    }

    let dyn_img = image::open(path).ok()?;
    let (w, h) = (dyn_img.width(), dyn_img.height());
    if w == 0 || h == 0 {
        return None;
    }

    let (dst_w, dst_h) = fit_dimensions(w, h, MAX_THUMB_DIM);
    let rgb = if dst_w == w && dst_h == h {
        dyn_img.to_rgb8()
    } else {
        let src_rgb = dyn_img.to_rgb8();
        let src_view =
            Image::from_vec_u8(w, h, src_rgb.into_raw(), fast_image_resize::PixelType::U8x3)
                .ok()?;
        let mut dst = Image::new(dst_w, dst_h, fast_image_resize::PixelType::U8x3);
        let mut resizer = Resizer::new();
        resizer.resize(&src_view, &mut dst, None).ok()?;
        image::RgbImage::from_raw(dst_w, dst_h, dst.into_vec())?
    };

    let mut out = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut out, 82);
    encoder
        .write_image(rgb.as_raw(), dst_w, dst_h, image::ExtendedColorType::Rgb8)
        .ok()?;
    Some(out)
}

fn fit_dimensions(w: u32, h: u32, max_dim: u32) -> (u32, u32) {
    if w <= max_dim && h <= max_dim {
        return (w.max(1), h.max(1));
    }
    let scale = (max_dim as f64 / w as f64).min(max_dim as f64 / h as f64);
    (
        ((w as f64 * scale).round() as u32).max(1),
        ((h as f64 * scale).round() as u32).max(1),
    )
}

/// Baixa a miniatura associada a uma mensagem do canal `Vagnarok Drive` (se houver).
pub async fn fetch_remote_thumbnail(
    client: &Client,
    channel: DriveChannelRef,
    message_id: i32,
) -> Result<Option<Vec<u8>>, TelegramError> {
    if message_id <= 0 {
        return Ok(None);
    }
    let msgs = client
        .get_messages_by_id(channel.peer_ref(), &[message_id])
        .await
        .map_err(TelegramError::from_invocation)?;
    let Some(Some(msg)) = msgs.into_iter().next() else {
        return Ok(None);
    };
    let Some(media) = msg.media() else {
        return Ok(None);
    };

    let thumbs = match &media {
        Media::Document(doc) => doc.thumbs(),
        Media::Photo(photo) => photo.thumbs(),
        _ => Vec::new(),
    };
    let Some(best) = thumbs.into_iter().max_by_key(|t| t.size()) else {
        return Ok(None);
    };

    if let Some(embedded) = best.to_data()
        && is_valid_raster_image(&embedded)
    {
        return Ok(Some(embedded));
    }

    let mut iter = client.iter_download(&best);
    let mut bytes = Vec::new();
    while let Some(chunk) = iter.next().await.map_err(TelegramError::from_invocation)? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > 2 * 1024 * 1024 {
            break;
        }
    }

    if is_valid_raster_image(&bytes) {
        Ok(Some(bytes))
    } else {
        Ok(None)
    }
}

/// Valida assinatura de magic bytes de imagem raster (JPEG/PNG/WEBP/GIF) antes de gravar em cache.
pub fn is_valid_raster_image(bytes: &[u8]) -> bool {
    if bytes.len() < 8 {
        return false;
    }
    // JPEG
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return true;
    }
    // PNG
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return true;
    }
    // GIF
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return true;
    }
    // WEBP
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return true;
    }
    // Fallback via parser de formato da crate `image`
    image::guess_format(Cursor::new(bytes).into_inner()).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_dimensions_proportionally() {
        assert_eq!(fit_dimensions(1920, 1080, 320), (320, 180));
        assert_eq!(fit_dimensions(100, 200, 320), (100, 200));
        assert_eq!(fit_dimensions(600, 1200, 320), (160, 320));
    }

    #[test]
    fn validates_raster_magic_bytes() {
        assert!(is_valid_raster_image(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0]));
        assert!(is_valid_raster_image(&[
            0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A
        ]));
        assert!(!is_valid_raster_image(b"not an image at all"));
    }
}
