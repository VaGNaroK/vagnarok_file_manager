//! Provedor somente leitura para navegação virtual dentro de `.zip`, `.tar`, `.tar.gz`, `.tgz`,
//! `.tar.xz`, `.txz`, `.tar.bz2`, `.tbz2`, `.tbz`, `.tar.zst`, `.tzst`, `.7z` e `.rar`.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bzip2::read::MultiBzDecoder;
use compact_str::CompactString;
use flate2::read::MultiGzDecoder;
use fm_core::{
    DirectorySnapshot, EntryKind, FileEntry, FsError, PermissionsMeta, compute_entry_id,
};
use lzma_rust2::XzReader;
use ruzstd::decoding::errors::{FrameDecoderError, ReadFrameHeaderError};
use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};
use sevenz_rust2::{ArchiveReader as SevenZReader, Password as SevenZPassword};
use tar::Archive;
use tokio_util::sync::CancellationToken;
use zip::ZipArchive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    Tar,
    TarGz,
    TarXz,
    TarBz2,
    TarZst,
    SevenZ,
    #[cfg(feature = "rar-extract")]
    Rar,
}

impl ArchiveKind {
    pub fn fs_label(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
            Self::TarXz => "tar.xz",
            Self::TarBz2 => "tar.bz2",
            Self::TarZst => "tar.zst",
            Self::SevenZ => "7z",
            #[cfg(feature = "rar-extract")]
            Self::Rar => "rar",
        }
    }
}

/// Detecta pelo nome se o arquivo é um contêiner suportado (`zip`, `tar`, `tar.gz`, `tgz`,
/// `tar.xz`, `txz`, `tar.bz2`, `tbz2`, `tbz`, `tar.zst`, `tzst`, `tar.zstd`, `7z`, `rar`)
/// ou volume dividido sequencial (`.7z.001`, `.zip.001`, `.tar.001`, `.tar.gz.001`, `.tar.xz.001`,
/// `.tar.bz2.001`, `.tar.zst.001`, etc.).
pub fn detect_archive_kind(path: &Path) -> Option<ArchiveKind> {
    if let Some((base_path, _)) = split_volume_base_and_width(path) {
        return detect_single_archive_kind(&base_path).filter(|k| {
            matches!(
                k,
                ArchiveKind::Zip
                    | ArchiveKind::Tar
                    | ArchiveKind::TarGz
                    | ArchiveKind::TarXz
                    | ArchiveKind::TarBz2
                    | ArchiveKind::TarZst
                    | ArchiveKind::SevenZ
            )
        });
    }
    detect_single_archive_kind(path)
}

fn detect_single_archive_kind(path: &Path) -> Option<ArchiveKind> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Some(ArchiveKind::TarGz)
    } else if name.ends_with(".tar.xz") || name.ends_with(".txz") {
        Some(ArchiveKind::TarXz)
    } else if name.ends_with(".tar.bz2") || name.ends_with(".tbz2") || name.ends_with(".tbz") {
        Some(ArchiveKind::TarBz2)
    } else if name.ends_with(".tar.zst") || name.ends_with(".tar.zstd") || name.ends_with(".tzst") {
        Some(ArchiveKind::TarZst)
    } else if name.ends_with(".zip") {
        Some(ArchiveKind::Zip)
    } else if name.ends_with(".tar") {
        Some(ArchiveKind::Tar)
    } else if name.ends_with(".7z") {
        Some(ArchiveKind::SevenZ)
    } else {
        #[cfg(feature = "rar-extract")]
        if name.ends_with(".rar") {
            return Some(ArchiveKind::Rar);
        }
        None
    }
}

/// Se `path` termina em sufixo numérico de volume dividido (ex.: `.001`, `.002`),
/// retorna `(caminho_base_sem_numero, largura_minima_digitos)`.
pub(crate) fn split_volume_base_and_width(path: &Path) -> Option<(PathBuf, usize)> {
    let ext = path.extension()?.to_str()?;
    if ext.len() < 3 || !ext.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let base = path.with_extension("");
    let kind = detect_single_archive_kind(&base)?;
    match kind {
        ArchiveKind::Zip
        | ArchiveKind::Tar
        | ArchiveKind::TarGz
        | ArchiveKind::TarXz
        | ArchiveKind::TarBz2
        | ArchiveKind::TarZst
        | ArchiveKind::SevenZ => Some((base, ext.len().max(3))),
        #[cfg(feature = "rar-extract")]
        ArchiveKind::Rar => None,
    }
}

/// Anexa sufixo numérico de volume (`.001`, `.002`, ...) preservando bytes originais de `OsString`.
pub(crate) fn append_volume_ext(base: &Path, index_1based: usize, width: usize) -> PathBuf {
    let mut os = base.as_os_str().to_os_string();
    os.push(format!(".{index_1based:0width$}"));
    PathBuf::from(os)
}

/// Retorna `true` quando `path` aponta para um arquivo compactado suportado existente em disco.
pub fn is_archive_file(path: &Path) -> bool {
    detect_archive_kind(path).is_some() && path.is_file()
}

/// Retorna `true` apenas quando `path` aponta para um item virtual **dentro** de um arquivo
/// compactado (`inner_path` não vazio), e `false` para o próprio arquivo `.zip`/`.7z`/`.rar` em disco.
pub fn is_inside_archive_path(path: &Path) -> bool {
    split_archive_path(path).is_some_and(|(_, inner, _)| !inner.is_empty())
}

/// Divide um caminho possivelmente virtual em `(caminho_arquivo_compactado, prefixo_interno_posix, tipo)`.
pub fn split_archive_path(path: &Path) -> Option<(PathBuf, String, ArchiveKind)> {
    for ancestor in path.ancestors() {
        let Some(kind) = detect_archive_kind(ancestor) else {
            continue;
        };
        if !ancestor.is_file() {
            continue;
        }
        let rel = path.strip_prefix(ancestor).ok()?;
        let inner = normalize_rel_path(rel);
        return Some((ancestor.to_path_buf(), inner, kind));
    }
    None
}

fn normalize_rel_path(rel: &Path) -> String {
    let parts: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(p) => Some(p.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    parts.join("/")
}

fn normalize_archive_entry_name(raw: &str) -> (String, bool) {
    let is_dir_hint = raw.ends_with('/');
    let trimmed = raw
        .trim_matches('/')
        .trim_start_matches("./")
        .replace('\\', "/");
    let clean: Vec<&str> = trimmed
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect();
    (clean.join("/"), is_dir_hint)
}

#[derive(Debug, Clone)]
struct RawArchiveItem {
    is_dir: bool,
    size_bytes: u64,
    modified_at: Option<SystemTime>,
    mode: Option<u32>,
}

/// Lista os filhos diretos de `inner_prefix` dentro do arquivo compactado em `archive_path`.
pub fn list_archive_dir(
    archive_path: &Path,
    inner_prefix: &str,
    kind: ArchiveKind,
    request_id: u64,
    cancel: &CancellationToken,
) -> Result<DirectorySnapshot, FsError> {
    if cancel.is_cancelled() {
        return Err(FsError::Cancelled);
    }

    let mut children: BTreeMap<String, RawArchiveItem> = BTreeMap::new();
    let prefix_with_slash = if inner_prefix.is_empty() {
        String::new()
    } else {
        format!("{inner_prefix}/")
    };

    let mut feed_entry =
        |raw_name: &str, is_dir: bool, size: u64, mtime: Option<SystemTime>, mode: Option<u32>| {
            let (norm, dir_hint) = normalize_archive_entry_name(raw_name);
            if norm.is_empty() {
                return;
            }
            let rest = if prefix_with_slash.is_empty() {
                norm.as_str()
            } else if let Some(stripped) = norm.strip_prefix(&prefix_with_slash) {
                stripped
            } else {
                return;
            };
            if rest.is_empty() {
                return;
            }

            let mut split = rest.splitn(2, '/');
            let child_name = split.next().unwrap_or_default();
            if child_name.is_empty() || child_name == ".." {
                return;
            }
            let has_nested = split.next().is_some();
            let entry_is_dir = has_nested || is_dir || dir_hint;

            children
                .entry(child_name.to_owned())
                .and_modify(|existing| {
                    if entry_is_dir {
                        existing.is_dir = true;
                        existing.size_bytes = 0;
                    } else if !existing.is_dir {
                        existing.size_bytes = size;
                        existing.modified_at = existing.modified_at.or(mtime);
                    }
                })
                .or_insert(RawArchiveItem {
                    is_dir: entry_is_dir,
                    size_bytes: if entry_is_dir { 0 } else { size },
                    modified_at: mtime,
                    mode,
                });
        };

    match kind {
        ArchiveKind::Zip => {
            let reader = open_archive_reader(archive_path)?;
            let archive = ZipArchive::new(reader).map_err(|e| FsError::Io {
                path: archive_path.to_path_buf(),
                message: format!("arquivo ZIP inválido: {e}"),
            })?;
            for idx in 0..archive.len() {
                if idx.is_multiple_of(256) && cancel.is_cancelled() {
                    return Err(FsError::Cancelled);
                }
                let Ok(entry) = archive.by_index_data(idx) else {
                    continue;
                };
                let is_dir = entry.is_dir();
                let size = entry.size();
                let mode = entry.unix_mode();
                let mtime = entry.last_modified().and_then(zip_datetime_to_system_time);
                let Ok(name_cow) = entry.name() else {
                    continue;
                };
                feed_entry(&name_cow, is_dir, size, mtime, mode);
            }
        }
        ArchiveKind::Tar => {
            let reader = open_archive_reader(archive_path)?;
            let mut archive = Archive::new(reader);
            scan_tar_entries(&mut archive, archive_path, cancel, &mut feed_entry)?;
        }
        ArchiveKind::TarGz => {
            let reader = open_archive_reader(archive_path)?;
            let gz = MultiGzDecoder::new(reader);
            let mut archive = Archive::new(gz);
            scan_tar_entries(&mut archive, archive_path, cancel, &mut feed_entry)?;
        }
        ArchiveKind::TarXz => {
            let reader = open_archive_reader(archive_path)?;
            let xz = XzReader::new(reader, true);
            let mut archive = Archive::new(xz);
            scan_tar_entries(&mut archive, archive_path, cancel, &mut feed_entry)?;
        }
        ArchiveKind::TarBz2 => {
            let reader = open_archive_reader(archive_path)?;
            let bz2 = MultiBzDecoder::new(reader);
            let mut archive = Archive::new(bz2);
            scan_tar_entries(&mut archive, archive_path, cancel, &mut feed_entry)?;
        }
        ArchiveKind::TarZst => {
            let reader = open_archive_reader(archive_path)?;
            let zst = MultiZstdReader::new(reader);
            let mut archive = Archive::new(zst);
            scan_tar_entries(&mut archive, archive_path, cancel, &mut feed_entry)?;
        }
        ArchiveKind::SevenZ => {
            let reader = open_archive_reader(archive_path)?;
            let archive =
                SevenZReader::new(reader, SevenZPassword::empty()).map_err(|e| FsError::Io {
                    path: archive_path.to_path_buf(),
                    message: format!("arquivo 7z inválido ou protegido: {e}"),
                })?;
            for (idx, entry) in archive.archive().files.iter().enumerate() {
                if idx.is_multiple_of(256) && cancel.is_cancelled() {
                    return Err(FsError::Cancelled);
                }
                feed_entry(entry.name(), entry.is_directory, entry.size, None, None);
            }
        }
        #[cfg(feature = "rar-extract")]
        ArchiveKind::Rar => {
            let file = open_shared_archive(archive_path)?;
            let archive = unrar_rs::RarArchive::open(file).map_err(|e| FsError::Io {
                path: archive_path.to_path_buf(),
                message: format!("arquivo RAR inválido ou protegido: {e}"),
            })?;
            for (idx, member) in archive.entries().enumerate() {
                if idx.is_multiple_of(256) && cancel.is_cancelled() {
                    return Err(FsError::Cancelled);
                }
                let size = member.unpacked_size.unwrap_or(0);
                feed_entry(
                    &member.raw_name,
                    member.is_directory,
                    size,
                    member.mtime,
                    None,
                );
            }
        }
    }

    let virtual_dir_path = if inner_prefix.is_empty() {
        archive_path.to_path_buf()
    } else {
        let mut p = archive_path.to_path_buf();
        for seg in inner_prefix.split('/').filter(|s| !s.is_empty()) {
            p.push(seg);
        }
        p
    };

    let entries = children
        .into_iter()
        .map(|(name_str, meta)| {
            let entry_path = virtual_dir_path.join(&name_str);
            let name = CompactString::from(name_str.as_str());
            let is_hidden = name.starts_with('.');
            let kind_entry = if meta.is_dir {
                EntryKind::Directory
            } else {
                EntryKind::File
            };
            let extension = if meta.is_dir {
                None
            } else {
                entry_path
                    .extension()
                    .map(|e| CompactString::from(e.to_string_lossy().as_ref()))
                    .filter(|s| !s.is_empty())
            };
            let mime_badge = extension.as_ref().map(|e| e.to_ascii_uppercase());
            let permissions = PermissionsMeta::PosixMode(meta.mode.unwrap_or(if meta.is_dir {
                0o755
            } else {
                0o644
            }));
            FileEntry {
                id: compute_entry_id(&entry_path),
                name,
                path: entry_path,
                extension,
                kind: kind_entry,
                size_bytes: meta.size_bytes,
                modified_at: meta.modified_at,
                created_at: None,
                is_hidden,
                is_vault: false,
                permissions,
                child_count: None,
                mime_badge,
            }
        })
        .collect();

    Ok(DirectorySnapshot {
        request_id,
        path: virtual_dir_path,
        entries,
        fs_type: Some(CompactString::from(kind.fs_label())),
    })
}

/// Lê no máximo `max_bytes` de um arquivo específico dentro do arquivo compactado.
pub fn read_archive_bytes(
    archive_path: &Path,
    inner_path: &str,
    kind: ArchiveKind,
    max_bytes: usize,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, FsError> {
    if cancel.is_cancelled() {
        return Err(FsError::Cancelled);
    }
    if inner_path.is_empty() {
        return Err(FsError::NotFound(archive_path.to_path_buf()));
    }

    match kind {
        ArchiveKind::Zip => {
            let reader = open_archive_reader(archive_path)?;
            let mut archive = ZipArchive::new(reader).map_err(|e| FsError::Io {
                path: archive_path.to_path_buf(),
                message: e.to_string(),
            })?;
            for idx in 0..archive.len() {
                if idx.is_multiple_of(128) && cancel.is_cancelled() {
                    return Err(FsError::Cancelled);
                }
                let Ok(entry) = archive.by_index(idx) else {
                    continue;
                };
                if entry.is_dir() {
                    continue;
                }
                let Ok(name_cow) = entry.name() else {
                    continue;
                };
                let (norm, _) = normalize_archive_entry_name(&name_cow);
                if norm == inner_path {
                    let mut out = Vec::with_capacity(max_bytes.min(64 * 1024));
                    entry
                        .take(max_bytes as u64)
                        .read_to_end(&mut out)
                        .map_err(|e| crate::map_io_err(archive_path, e))?;
                    return Ok(out);
                }
            }
            Err(FsError::NotFound(archive_path.join(inner_path)))
        }
        ArchiveKind::Tar => {
            let reader = open_archive_reader(archive_path)?;
            let mut archive = Archive::new(reader);
            read_tar_entry_bytes(&mut archive, archive_path, inner_path, max_bytes, cancel)
        }
        ArchiveKind::TarGz => {
            let reader = open_archive_reader(archive_path)?;
            let gz = MultiGzDecoder::new(reader);
            let mut archive = Archive::new(gz);
            read_tar_entry_bytes(&mut archive, archive_path, inner_path, max_bytes, cancel)
        }
        ArchiveKind::TarXz => {
            let reader = open_archive_reader(archive_path)?;
            let xz = XzReader::new(reader, true);
            let mut archive = Archive::new(xz);
            read_tar_entry_bytes(&mut archive, archive_path, inner_path, max_bytes, cancel)
        }
        ArchiveKind::TarBz2 => {
            let reader = open_archive_reader(archive_path)?;
            let bz2 = MultiBzDecoder::new(reader);
            let mut archive = Archive::new(bz2);
            read_tar_entry_bytes(&mut archive, archive_path, inner_path, max_bytes, cancel)
        }
        ArchiveKind::TarZst => {
            let reader = open_archive_reader(archive_path)?;
            let zst = MultiZstdReader::new(reader);
            let mut archive = Archive::new(zst);
            read_tar_entry_bytes(&mut archive, archive_path, inner_path, max_bytes, cancel)
        }
        ArchiveKind::SevenZ => {
            let reader = open_archive_reader(archive_path)?;
            let mut reader =
                SevenZReader::new(reader, SevenZPassword::empty()).map_err(|e| FsError::Io {
                    path: archive_path.to_path_buf(),
                    message: format!("arquivo 7z inválido ou protegido: {e}"),
                })?;
            let mut found: Option<Vec<u8>> = None;
            reader
                .for_each_entries(|entry, r| {
                    if cancel.is_cancelled() {
                        return Ok(false);
                    }
                    if !entry.is_directory {
                        let (norm, _) = normalize_archive_entry_name(entry.name());
                        if norm == inner_path {
                            let mut out = Vec::with_capacity(max_bytes.min(64 * 1024));
                            r.take(max_bytes as u64).read_to_end(&mut out)?;
                            found = Some(out);
                            return Ok(false);
                        }
                    }
                    Ok(true)
                })
                .map_err(|e| FsError::Io {
                    path: archive_path.to_path_buf(),
                    message: e.to_string(),
                })?;
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            found.ok_or_else(|| FsError::NotFound(archive_path.join(inner_path)))
        }
        #[cfg(feature = "rar-extract")]
        ArchiveKind::Rar => {
            let file = open_shared_archive(archive_path)?;
            let mut archive = unrar_rs::RarArchive::open(file).map_err(|e| FsError::Io {
                path: archive_path.to_path_buf(),
                message: format!("arquivo RAR inválido ou protegido: {e}"),
            })?;
            let target_idx = archive.entries().enumerate().find_map(|(idx, m)| {
                if m.is_directory {
                    return None;
                }
                let (norm, _) = normalize_archive_entry_name(&m.raw_name);
                (norm == inner_path).then_some(idx)
            });
            let Some(idx) = target_idx else {
                return Err(FsError::NotFound(archive_path.join(inner_path)));
            };
            let mut sink = BoundedPreviewWriter {
                buf: Vec::with_capacity(max_bytes.min(64 * 1024)),
                max_bytes,
                cancel,
            };
            let res = archive
                .by_index(idx)
                .map_err(|e| FsError::Io {
                    path: archive_path.to_path_buf(),
                    message: e.to_string(),
                })?
                .copy_to(&mut sink);
            if cancel.is_cancelled() {
                return Err(FsError::Cancelled);
            }
            match res {
                Ok(_) => Ok(sink.buf),
                Err(_) if sink.buf.len() >= max_bytes => Ok(sink.buf),
                Err(e) => Err(FsError::Io {
                    path: archive_path.to_path_buf(),
                    message: e.to_string(),
                }),
            }
        }
    }
}

#[cfg(feature = "rar-extract")]
struct BoundedPreviewWriter<'a> {
    buf: Vec<u8>,
    max_bytes: usize,
    cancel: &'a CancellationToken,
}

#[cfg(feature = "rar-extract")]
impl std::io::Write for BoundedPreviewWriter<'_> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "cancelled",
            ));
        }
        let remaining = self.max_bytes.saturating_sub(self.buf.len());
        if remaining == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "limit_reached",
            ));
        }
        let take = remaining.min(data.len());
        self.buf.extend_from_slice(&data[..take]);
        if self.buf.len() >= self.max_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "limit_reached",
            ));
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

type TarEntryVisitor<'a> = &'a mut dyn FnMut(&str, bool, u64, Option<SystemTime>, Option<u32>);

fn scan_tar_entries<R: Read>(
    archive: &mut Archive<R>,
    archive_path: &Path,
    cancel: &CancellationToken,
    feed: TarEntryVisitor<'_>,
) -> Result<(), FsError> {
    let entries = archive.entries().map_err(|e| FsError::Io {
        path: archive_path.to_path_buf(),
        message: format!("arquivo TAR inválido: {e}"),
    })?;
    let mut visited = HashSet::new();
    for (idx, item) in entries.enumerate() {
        if idx.is_multiple_of(256) && cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        let Ok(entry) = item else {
            continue;
        };
        let Ok(path_cow) = entry.path() else {
            continue;
        };
        let path_str = path_cow.to_string_lossy().into_owned();
        if !visited.insert(path_str.clone()) {
            continue;
        }
        let header = entry.header();
        let is_dir = header.entry_type().is_dir();
        let size = header.size().unwrap_or(0);
        let mtime = header
            .mtime()
            .ok()
            .and_then(|s| UNIX_EPOCH.checked_add(Duration::from_secs(s)));
        let mode = header.mode().ok();
        feed(&path_str, is_dir, size, mtime, mode);
    }
    Ok(())
}

fn read_tar_entry_bytes<R: Read>(
    archive: &mut Archive<R>,
    archive_path: &Path,
    target_inner: &str,
    max_bytes: usize,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, FsError> {
    let entries = archive
        .entries()
        .map_err(|e| crate::map_io_err(archive_path, e))?;
    for (idx, item) in entries.enumerate() {
        if idx.is_multiple_of(128) && cancel.is_cancelled() {
            return Err(FsError::Cancelled);
        }
        let Ok(entry) = item else {
            continue;
        };
        if entry.header().entry_type().is_dir() {
            continue;
        }
        let Ok(path_cow) = entry.path() else {
            continue;
        };
        let (norm, _) = normalize_archive_entry_name(&path_cow.to_string_lossy());
        if norm == target_inner {
            let mut out = Vec::with_capacity(max_bytes.min(64 * 1024));
            entry
                .take(max_bytes as u64)
                .read_to_end(&mut out)
                .map_err(|e| crate::map_io_err(archive_path, e))?;
            return Ok(out);
        }
    }
    Err(FsError::NotFound(archive_path.join(target_inner)))
}

/// Decodificador Zstandard puro em Rust com suporte a múltiplos frames consecutivos e frames ignoráveis.
pub(crate) struct MultiZstdReader<R: Read> {
    source: BufReader<R>,
    decoder: FrameDecoder,
    started: bool,
}

impl<R: Read> MultiZstdReader<R> {
    pub(crate) fn new(source: R) -> Self {
        Self {
            source: BufReader::new(source),
            decoder: FrameDecoder::new(),
            started: false,
        }
    }

    fn init_next_frame(&mut self) -> io::Result<bool> {
        loop {
            if self.source.fill_buf()?.is_empty() {
                return Ok(false);
            }
            match self.decoder.reset(&mut self.source) {
                Ok(()) => {
                    self.started = true;
                    return Ok(true);
                }
                Err(FrameDecoderError::ReadFrameHeaderError(ReadFrameHeaderError::SkipFrame {
                    length,
                    ..
                })) => {
                    let mut limited = (&mut self.source).take(u64::from(length));
                    let skipped = io::copy(&mut limited, &mut io::sink())?;
                    if skipped < u64::from(length) {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "frame ignorável Zstd truncado",
                        ));
                    }
                }
                Err(err) => return Err(io::Error::other(err)),
            }
        }
    }
}

impl<R: Read> Read for MultiZstdReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if (!self.started || (self.decoder.is_finished() && self.decoder.can_collect() == 0))
                && !self.init_next_frame()?
            {
                return Ok(0);
            }
            while self.decoder.can_collect() == 0 && !self.decoder.is_finished() {
                self.decoder
                    .decode_blocks(&mut self.source, BlockDecodingStrategy::UptoBlocks(1))
                    .map_err(io::Error::other)?;
            }
            let n = self.decoder.read(buf)?;
            if n > 0 {
                return Ok(n);
            }
        }
    }
}

pub(crate) fn open_shared_archive(path: &Path) -> Result<File, FsError> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(0x7);
    }
    opts.open(path).map_err(|e| crate::map_io_err(path, e))
}

#[derive(Debug, Clone)]
struct SplitPart {
    path: PathBuf,
    start: u64,
    len: u64,
}

/// Leitor transparente `Read + Seek` para volumes divididos sequenciais (`.001`, `.002`, ...),
/// mantendo apenas 1 descritor de arquivo aberto por vez e respeitando `FILE_SHARE_*` no Windows.
pub(crate) struct SplitVolumeReader {
    parts: Vec<SplitPart>,
    total_len: u64,
    pos: u64,
    active: Option<(usize, File, u64)>,
}

impl SplitVolumeReader {
    fn new(parts: Vec<SplitPart>) -> Self {
        let total_len = parts
            .last()
            .map(|p| p.start.saturating_add(p.len))
            .unwrap_or(0);
        Self {
            parts,
            total_len,
            pos: 0,
            active: None,
        }
    }

    fn open_part_at(&mut self, part_idx: usize, rel_offset: u64) -> io::Result<&mut File> {
        let need_reopen = !matches!(self.active, Some((cur_idx, _, _)) if cur_idx == part_idx);
        if need_reopen {
            self.active = None;
            let path = &self.parts[part_idx].path;
            let mut opts = std::fs::OpenOptions::new();
            opts.read(true);
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::fs::OpenOptionsExt;
                opts.share_mode(0x7);
            }
            let file = opts.open(path)?;
            self.active = Some((part_idx, file, 0));
        }

        let Some((_, file, cur_off)) = self.active.as_mut() else {
            return Err(io::Error::other("volume ativo indisponível"));
        };
        if *cur_off != rel_offset {
            file.seek(SeekFrom::Start(rel_offset))?;
            *cur_off = rel_offset;
        }
        Ok(file)
    }
}

impl Read for SplitVolumeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.pos >= self.total_len {
            return Ok(0);
        }
        let part_idx = self
            .parts
            .partition_point(|p| p.start.saturating_add(p.len) <= self.pos);
        if part_idx >= self.parts.len() {
            return Ok(0);
        }
        let part_start = self.parts[part_idx].start;
        let part_len = self.parts[part_idx].len;
        let rel_offset = self.pos - part_start;
        let max_read = (part_len - rel_offset).min(buf.len() as u64) as usize;
        if max_read == 0 {
            return Ok(0);
        }

        let file = self.open_part_at(part_idx, rel_offset)?;
        let n = file.read(&mut buf[..max_read])?;
        if let Some((_, _, ref mut cur_off)) = self.active {
            *cur_off = cur_off.saturating_add(n as u64);
        }
        self.pos = self.pos.saturating_add(n as u64);
        Ok(n)
    }
}

impl Seek for SplitVolumeReader {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        let target: i128 = match style {
            SeekFrom::Start(off) => i128::from(off),
            SeekFrom::Current(delta) => i128::from(self.pos) + i128::from(delta),
            SeekFrom::End(delta) => i128::from(self.total_len) + i128::from(delta),
        };
        if target < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek antes do início do arquivo dividido",
            ));
        }
        self.pos = u64::try_from(target).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "offset de seek excede limite de 64 bits",
            )
        })?;
        Ok(self.pos)
    }
}

/// Fonte de leitura unificada para arquivos compactados simples ou divididos em volumes.
pub(crate) enum ArchiveSourceReader {
    Single(File),
    Split(SplitVolumeReader),
}

impl Read for ArchiveSourceReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Single(f) => f.read(buf),
            Self::Split(s) => s.read(buf),
        }
    }
}

impl Seek for ArchiveSourceReader {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        match self {
            Self::Single(f) => f.seek(style),
            Self::Split(s) => s.seek(style),
        }
    }
}

fn discover_split_volume_parts(path: &Path) -> Result<Option<Vec<SplitPart>>, FsError> {
    let Some((base, width)) = split_volume_base_and_width(path) else {
        return Ok(None);
    };
    let first = append_volume_ext(&base, 1, width);
    if !first.is_file() {
        return Err(FsError::Io {
            path: path.to_path_buf(),
            message: format!("primeiro volume (.{:0width$}) não encontrado", 1),
        });
    }

    let mut parts = Vec::new();
    let mut offset = 0u64;
    for idx in 1usize..=99_999 {
        let vol_path = append_volume_ext(&base, idx, width);
        if !vol_path.is_file() {
            break;
        }
        let meta = std::fs::metadata(&vol_path).map_err(|e| crate::map_io_err(&vol_path, e))?;
        let len = meta.len();
        parts.push(SplitPart {
            path: vol_path,
            start: offset,
            len,
        });
        offset = offset.saturating_add(len);
    }
    Ok(Some(parts))
}

/// Abre um arquivo compactado único ou conjunto multi-volume (`.001`, `.002`, ...) como `BufReader<Read + Seek>`.
pub(crate) fn open_archive_reader(path: &Path) -> Result<BufReader<ArchiveSourceReader>, FsError> {
    if let Some(parts) = discover_split_volume_parts(path)? {
        return Ok(BufReader::with_capacity(
            64 * 1024,
            ArchiveSourceReader::Split(SplitVolumeReader::new(parts)),
        ));
    }
    let file = open_shared_archive(path)?;
    Ok(BufReader::with_capacity(
        64 * 1024,
        ArchiveSourceReader::Single(file),
    ))
}

fn zip_datetime_to_system_time(dt: zip::DateTime) -> Option<SystemTime> {
    let year = i64::from(dt.year());
    let month = i64::from(dt.month());
    let day = i64::from(dt.day());
    if !(1970..=2100).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if days < 0 {
        return None;
    }
    let secs = (days as u64) * 86_400
        + u64::from(dt.hour()) * 3_600
        + u64::from(dt.minute()) * 60
        + u64::from(dt.second());
    UNIX_EPOCH.checked_add(Duration::from_secs(secs))
}

// Algoritmo civil-from-days / days-from-civil de Howard Hinnant (sem dependências externas).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn lists_zip_archive_hierarchy_and_reads_file_bytes() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("vagnarok_zip_test_{nanos}"));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let zip_path = dir.join("bundle.zip");

        {
            let file = File::create(&zip_path).expect("create zip");
            let mut writer = zip::ZipWriter::new(file);
            let opts = SimpleFileOptions::default();
            writer.start_file("README.md", opts).expect("start file");
            writer.write_all(b"# Hello Archive").expect("write readme");
            writer
                .start_file("src/main.rs", opts)
                .expect("start nested");
            writer.write_all(b"fn main() {}").expect("write main.rs");
            writer.finish().expect("finish zip");
        }

        let cancel = CancellationToken::new();
        let root_snap =
            list_archive_dir(&zip_path, "", ArchiveKind::Zip, 1, &cancel).expect("list root");
        assert_eq!(root_snap.fs_type.as_deref(), Some("zip"));
        assert_eq!(root_snap.entries.len(), 2);
        assert!(
            root_snap
                .entries
                .iter()
                .any(|e| e.name == "README.md" && !e.kind.is_dir_like())
        );
        assert!(
            root_snap
                .entries
                .iter()
                .any(|e| e.name == "src" && e.kind.is_dir_like())
        );

        let src_virtual = zip_path.join("src");
        let (detected_arch, inner_prefix, kind) =
            split_archive_path(&src_virtual).expect("split nested");
        assert_eq!(detected_arch, zip_path);
        assert_eq!(inner_prefix, "src");
        assert_eq!(kind, ArchiveKind::Zip);

        let src_snap =
            list_archive_dir(&zip_path, &inner_prefix, kind, 2, &cancel).expect("list src");
        assert_eq!(src_snap.entries.len(), 1);
        assert_eq!(src_snap.entries[0].name, "main.rs");

        let bytes = read_archive_bytes(&zip_path, "src/main.rs", kind, 1024, &cancel)
            .expect("read zipped bytes");
        assert_eq!(bytes, b"fn main() {}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_tar_gz_archive_and_reads_bytes() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("vagnarok_tgz_test_{nanos}"));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let tgz_path = dir.join("pack.tar.gz");

        {
            let file = File::create(&tgz_path).expect("create tgz");
            let gz = GzEncoder::new(file, Compression::default());
            let mut tar_builder = tar::Builder::new(gz);
            let payload = b"cargo = 1";
            let mut header = tar::Header::new_gnu();
            header.set_size(payload.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            tar_builder
                .append_data(&mut header, "cfg/settings.toml", &payload[..])
                .expect("append entry");
            let gz = tar_builder.into_inner().expect("finish tar");
            gz.finish().expect("finish gz");
        }

        let cancel = CancellationToken::new();
        let snap =
            list_archive_dir(&tgz_path, "", ArchiveKind::TarGz, 1, &cancel).expect("list tgz root");
        assert_eq!(snap.entries.len(), 1);
        assert!(snap.entries[0].kind.is_dir_like());
        assert_eq!(snap.entries[0].name, "cfg");

        let bytes = read_archive_bytes(
            &tgz_path,
            "cfg/settings.toml",
            ArchiveKind::TarGz,
            1024,
            &cancel,
        )
        .expect("read tgz file");
        assert_eq!(bytes, b"cargo = 1");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_and_reads_tar_xz_tar_bz2_and_multiframe_tar_zst() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("vagnarok_tar_codecs_test_{nanos}"));
        std::fs::create_dir_all(&dir).expect("mkdir");

        // Constrói um payload tar em memória com diretório, arquivo e symlink
        let mut raw_tar = Vec::new();
        {
            let mut tar_builder = tar::Builder::new(&mut raw_tar);
            let payload = b"koreader-readme-payload";
            let mut header = tar::Header::new_gnu();
            header.set_size(payload.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            tar_builder
                .append_data(&mut header, "share/README.md", &payload[..])
                .expect("append readme");
            tar_builder.finish().expect("finish tar");
        }

        // 1. .tar.xz
        let txz_path = dir.join("koreader.tar.xz");
        {
            let file = File::create(&txz_path).expect("create txz");
            let mut xz = lzma_rust2::XzWriter::new(file, lzma_rust2::XzOptions::with_preset(1))
                .expect("xz writer");
            std::io::Write::write_all(&mut xz, &raw_tar).expect("write xz");
            xz.finish().expect("finish xz");
        }
        assert_eq!(detect_archive_kind(&txz_path), Some(ArchiveKind::TarXz));

        // 2. .tar.bz2
        let tbz2_path = dir.join("backup.tar.bz2");
        {
            let file = File::create(&tbz2_path).expect("create tbz2");
            let mut bz2 = bzip2::write::BzEncoder::new(file, bzip2::Compression::fast());
            std::io::Write::write_all(&mut bz2, &raw_tar).expect("write bz2");
            bz2.finish().expect("finish bz2");
        }
        assert_eq!(detect_archive_kind(&tbz2_path), Some(ArchiveKind::TarBz2));

        // 3. .tar.zst com dois frames consecutivos (testa MultiZstdReader)
        let tzst_path = dir.join("archpkg.tar.zst");
        {
            let mid = raw_tar.len() / 2;
            let mut compressed = ruzstd::encoding::compress_to_vec(
                &raw_tar[..mid],
                ruzstd::encoding::CompressionLevel::Fastest,
            );
            compressed.extend_from_slice(&ruzstd::encoding::compress_to_vec(
                &raw_tar[mid..],
                ruzstd::encoding::CompressionLevel::Fastest,
            ));
            std::fs::write(&tzst_path, compressed).expect("write tzst");
        }
        assert_eq!(detect_archive_kind(&tzst_path), Some(ArchiveKind::TarZst));

        let cancel = CancellationToken::new();
        for (path, kind) in [
            (&txz_path, ArchiveKind::TarXz),
            (&tbz2_path, ArchiveKind::TarBz2),
            (&tzst_path, ArchiveKind::TarZst),
        ] {
            let root_snap = list_archive_dir(path, "", kind, 1, &cancel).expect("list root");
            assert_eq!(root_snap.entries.len(), 1);
            assert!(root_snap.entries[0].kind.is_dir_like());
            assert_eq!(root_snap.entries[0].name, "share");

            let sub_snap = list_archive_dir(path, "share", kind, 2, &cancel).expect("list share");
            assert_eq!(sub_snap.entries.len(), 1);
            assert_eq!(sub_snap.entries[0].name, "README.md");

            let bytes = read_archive_bytes(path, "share/README.md", kind, 1024, &cancel)
                .expect("read README");
            assert_eq!(bytes, b"koreader-readme-payload");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
