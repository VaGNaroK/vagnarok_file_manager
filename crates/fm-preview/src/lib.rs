//! Pipeline de geração de thumbnails SIMD, SVG (`resvg`), cache LRU + persistente (`redb`) e QuickLook.

pub mod audio;
pub mod disk_cache;
pub mod icons;
pub mod pdf;
pub mod thumbs;
pub mod video;

pub use audio::{
    AudioPlaybackSnapshot, AudioPreviewPlayer, AudioProbeMeta, AudioSourceInput,
    MAX_AUDIO_MEMORY_BYTES, audio_format_label, format_audio_time, is_audio_extension,
};
pub use video::{
    VideoPlaybackSnapshot, VideoPreviewError, VideoPreviewPlayer, VideoProbeMeta,
    compute_scaled_video_dims, detect_ffmpeg_tools, is_video_extension, video_format_label,
};

pub use disk_cache::DiskThumbnailCache;
pub use icons::{DEFAULT_ICON_CACHE_CAPACITY, SystemIconCache, rasterize_system_icon};
pub use pdf::{
    MAX_PDF_PREVIEW_BYTES, PdfPreviewError, PdfRenderedPage, is_pdf_extension,
    read_pdf_bytes_bounded, render_pdf_page_from_bytes,
};
pub use thumbs::{
    DEFAULT_THUMBNAIL_CACHE_CAPACITY, QuickLookImageDecoded, ThumbnailCache, ThumbnailRgba,
    decode_quicklook_image, decode_quicklook_image_from_bytes, decode_thumbnail_from_bytes,
    generate_or_load_thumbnail, generate_thumbnail, is_image_extension,
};

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use tokio_util::sync::CancellationToken;

/// Limite padrão de leitura/edição para prévia textual no QuickLook (512 KiB).
pub const MAX_TEXT_PREVIEW_BYTES: usize = 512 * 1024;

/// Resultado detalhado da leitura textual para prévia/edição no QuickLook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPreviewData {
    pub content: String,
    pub truncated: bool,
    pub lossy_utf8: bool,
}

/// Chave única para cache de miniaturas baseada em identidade temporal do arquivo.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ThumbnailKey {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub modified_nanos: u128,
}

/// Abre arquivo para leitura compartilhada sem bloquear locks no Windows.
pub(crate) fn open_shared_read(path: &Path) -> Option<File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ (1) | FILE_SHARE_WRITE (2) | FILE_SHARE_DELETE (4)
        opts.share_mode(0x7);
    }
    opts.open(path).ok()
}

/// Decodifica bytes lidos de um arquivo textual detectando binários (byte NUL),
/// truncamento acima de `max_bytes` e substituições UTF-8 inválidas.
#[must_use]
pub fn decode_text_preview_bytes(bytes: &[u8], max_bytes: usize) -> Option<TextPreviewData> {
    let truncated = bytes.len() > max_bytes;
    let slice = if truncated {
        &bytes[..max_bytes]
    } else {
        bytes
    };
    if slice.contains(&0) {
        return None;
    }
    match std::str::from_utf8(slice) {
        Ok(valid) => Some(TextPreviewData {
            content: valid.to_owned(),
            truncated,
            lossy_utf8: false,
        }),
        Err(_) => Some(TextPreviewData {
            content: String::from_utf8_lossy(slice).into_owned(),
            truncated,
            lossy_utf8: true,
        }),
    }
}

/// Retorna `true` se o nome/extensão indica um arquivo provavelmente textual (para navegação `‹`/`›` no QuickLook).
#[must_use]
pub fn is_likely_text_file(name: &str, ext: Option<&str>) -> bool {
    if is_image_extension(ext)
        || is_pdf_extension(ext)
        || is_audio_extension(ext)
        || is_video_extension(ext)
    {
        return false;
    }
    if let Some(ext) = ext {
        let lower = ext.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "txt"
                | "md"
                | "markdown"
                | "rs"
                | "toml"
                | "json"
                | "jsonc"
                | "yaml"
                | "yml"
                | "xml"
                | "html"
                | "htm"
                | "css"
                | "scss"
                | "sass"
                | "less"
                | "js"
                | "mjs"
                | "cjs"
                | "ts"
                | "tsx"
                | "jsx"
                | "py"
                | "pyi"
                | "sh"
                | "bash"
                | "zsh"
                | "fish"
                | "ps1"
                | "bat"
                | "cmd"
                | "c"
                | "h"
                | "cc"
                | "cpp"
                | "cxx"
                | "hpp"
                | "hh"
                | "cs"
                | "java"
                | "kt"
                | "kts"
                | "go"
                | "rb"
                | "php"
                | "lua"
                | "zig"
                | "swift"
                | "dart"
                | "sql"
                | "ini"
                | "cfg"
                | "conf"
                | "env"
                | "properties"
                | "gitignore"
                | "gitattributes"
                | "dockerignore"
                | "editorconfig"
                | "csv"
                | "tsv"
                | "log"
                | "diff"
                | "patch"
                | "ftl"
                | "po"
                | "tex"
                | "rst"
                | "adoc"
                | "nix"
                | "vue"
                | "svelte"
                | "astro"
                | "graphql"
                | "proto"
                | "cmake"
                | "mk"
                | "iss"
                | "manifest"
                | "desktop"
                | "service"
                | "timer"
                | "socket"
                | "lock"
                | "sum"
                | "mod"
                | "r"
                | "jl"
                | "ex"
                | "exs"
                | "erl"
                | "hs"
                | "ml"
                | "mli"
                | "clj"
                | "scala"
                | "groovy"
                | "gradle"
                | "sbt"
                | "tf"
                | "tfvars"
                | "hcl"
                | "v"
                | "sv"
                | "vhd"
                | "asm"
                | "s"
                | "nasm"
                | "awk"
                | "sed"
                | "pl"
                | "pm"
                | "tcl"
                | "vim"
                | "el"
                | "lisp"
                | "scm"
                | "rkt"
                | "fs"
                | "fsx"
                | "vb"
                | "pas"
                | "d"
                | "nim"
                | "cr"
                | "sol"
                | "wgsl"
                | "glsl"
                | "hlsl"
                | "metal"
                | "srt"
                | "vtt"
                | "ass"
                | "nfo"
                | "list"
                | "sources"
                | "rules"
                | "spec"
                | "metainfo"
        ) {
            return true;
        }
        return false;
    }

    let lower_name = name.to_ascii_lowercase();
    matches!(
        lower_name.as_str(),
        "readme"
            | "license"
            | "licence"
            | "copying"
            | "authors"
            | "changelog"
            | "contributing"
            | "makefile"
            | "gnumakefile"
            | "dockerfile"
            | "containerfile"
            | "justfile"
            | "rakefile"
            | "gemfile"
            | "procfile"
            | "vagrantfile"
            | "pkgbuild"
            | "brewfile"
            | ".bashrc"
            | ".zshrc"
            | ".profile"
            | ".bash_profile"
            | ".env"
            | ".gitignore"
            | ".gitattributes"
            | ".editorconfig"
            | ".dockerignore"
            | "hosts"
            | "fstab"
    )
}

/// Lê no máximo `max_bytes` de um arquivo de forma assíncrona e cancelável,
/// informando também se houve truncamento ou substituição UTF-8.
pub async fn read_text_preview_detailed(
    path: &Path,
    max_bytes: usize,
    cancel: CancellationToken,
) -> Option<TextPreviewData> {
    if cancel.is_cancelled() {
        return None;
    }

    let target = path.to_path_buf();
    tokio::task::spawn_blocking(move || {
        if cancel.is_cancelled() {
            return None;
        }
        let file = open_shared_read(&target)?;
        let limit = (max_bytes as u64).saturating_add(1);
        let mut reader = file.take(limit);
        let mut buf = Vec::with_capacity(max_bytes.min(16 * 1024));
        reader.read_to_end(&mut buf).ok()?;

        if cancel.is_cancelled() {
            return None;
        }
        decode_text_preview_bytes(&buf, max_bytes)
    })
    .await
    .ok()?
}

/// Lê no máximo `max_bytes` de um arquivo de forma assíncrona e cancelável para prévia textual.
///
/// Retorna `None` quando o arquivo parece binário (contém byte NUL) ou quando ocorre erro/cancelamento.
pub async fn read_text_preview(
    path: &Path,
    max_bytes: usize,
    cancel: CancellationToken,
) -> Option<String> {
    read_text_preview_detailed(path, max_bytes, cancel)
        .await
        .map(|d| d.content)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test tokio runtime")
            .block_on(fut)
    }

    #[test]
    fn skips_binary_files_with_nul_bytes() {
        block_on(async {
            let path =
                std::env::temp_dir().join(format!("fm_preview_bin_{}.bin", std::process::id()));
            std::fs::write(&path, b"\x00\x01\x02hello").expect("write test bin");
            let res = read_text_preview(&path, 1024, CancellationToken::new()).await;
            let _ = std::fs::remove_file(&path);
            assert!(res.is_none());
        });
    }

    #[test]
    fn reads_bounded_text_preview() {
        block_on(async {
            let path =
                std::env::temp_dir().join(format!("fm_preview_txt_{}.rs", std::process::id()));
            std::fs::write(&path, b"fn main() { println!(\"hi\"); }").expect("write test rs");
            let res = read_text_preview(&path, 16, CancellationToken::new()).await;
            let _ = std::fs::remove_file(&path);
            assert_eq!(res.as_deref(), Some("fn main() { prin"));
        });
    }

    #[test]
    fn detects_truncation_and_non_utf8_in_detailed_preview() {
        let truncated = decode_text_preview_bytes(b"abcdef", 4).expect("valid utf8 truncated");
        assert_eq!(truncated.content, "abcd");
        assert!(truncated.truncated);
        assert!(!truncated.lossy_utf8);

        let lossy = decode_text_preview_bytes(b"ola \xff mundo", 64).expect("lossy text");
        assert!(!lossy.truncated);
        assert!(lossy.lossy_utf8);

        assert!(decode_text_preview_bytes(b"bin\0data", 64).is_none());
    }

    #[test]
    fn classifies_likely_text_files() {
        assert!(is_likely_text_file("notes.txt", Some("txt")));
        assert!(is_likely_text_file("main.rs", Some("rs")));
        assert!(is_likely_text_file("Makefile", None));
        assert!(is_likely_text_file(".gitignore", None));
        assert!(!is_likely_text_file("photo.png", Some("png")));
        assert!(!is_likely_text_file("doc.pdf", Some("pdf")));
        assert!(!is_likely_text_file("song.mp3", Some("mp3")));
        assert!(!is_likely_text_file("app.exe", Some("exe")));
    }
}
