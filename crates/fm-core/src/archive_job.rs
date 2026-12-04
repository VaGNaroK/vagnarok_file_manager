//! Tipos puros e regras de sanitização para extração e compactação em segundo plano.

use std::path::{Component, Path, PathBuf};

use compact_str::CompactString;

use crate::domain::JobState;

/// Formatos suportados para criação de pacotes na janela "Compactar como...".
///
/// `.rar` e `.tar.zst` são suportados na abertura/extração (somente leitura na engine pura Rust).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArchiveFormat {
    #[default]
    SevenZ,
    Zip,
    Tar,
    TarGz,
    TarXz,
    TarBz2,
}

impl ArchiveFormat {
    pub const ALL: [Self; 6] = [
        Self::SevenZ,
        Self::Zip,
        Self::Tar,
        Self::TarGz,
        Self::TarXz,
        Self::TarBz2,
    ];

    /// Extensão padrão do arquivo resultante (sem o ponto inicial).
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::SevenZ => "7z",
            Self::Zip => "zip",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
            Self::TarXz => "tar.xz",
            Self::TarBz2 => "tar.bz2",
        }
    }

    /// Indica se o formato aceita níveis de compressão configuráveis (`.tar` apenas armazena).
    #[must_use]
    pub const fn supports_compression_level(self) -> bool {
        !matches!(self, Self::Tar)
    }
}

/// Nível de compressão selecionado em dropdown (com `Maximum` obrigatoriamente por último).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompressionLevel {
    Store,
    Minimum,
    #[default]
    Normal,
    Maximum,
}

impl CompressionLevel {
    /// Ordem oficial exibida no dropdown da interface gráfica.
    pub const ALL: [Self; 4] = [Self::Store, Self::Minimum, Self::Normal, Self::Maximum];
}

/// Tamanho mínimo permitido para divisão de volumes na interface (1 MiB).
pub const MIN_SPLIT_VOLUME_BYTES: u64 = 1024 * 1024;
/// Tamanho máximo permitido para divisão personalizada (1 TiB).
pub const MAX_SPLIT_VOLUME_BYTES: u64 = 1024 * 1024 * 1024 * 1024;

/// Unidade usada no campo de tamanho personalizado de divisão em volumes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplitSizeUnit {
    #[default]
    Mb,
    Gb,
}

impl SplitSizeUnit {
    pub const ALL: [Self; 2] = [Self::Mb, Self::Gb];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Mb => "MB",
            Self::Gb => "GB",
        }
    }

    #[must_use]
    pub const fn bytes_per_unit(self) -> u64 {
        match self {
            Self::Mb => 1024 * 1024,
            Self::Gb => 1024 * 1024 * 1024,
        }
    }
}

/// Opções de divisão em volumes (`.001`, `.002`, ...) na janela "Compactar como...".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplitVolumePreset {
    #[default]
    None,
    Mb100,
    Mb700,
    Gb1_5,
    Gb1_9,
    Gb4Fat32,
    Custom,
}

impl SplitVolumePreset {
    pub const ALL: [Self; 7] = [
        Self::None,
        Self::Mb100,
        Self::Mb700,
        Self::Gb1_5,
        Self::Gb1_9,
        Self::Gb4Fat32,
        Self::Custom,
    ];

    /// Retorna o tamanho fixo em bytes para presets pré-definidos (`None` para `None` e `Custom`).
    #[must_use]
    pub const fn fixed_bytes(self) -> Option<u64> {
        const MIB: u64 = 1024 * 1024;
        match self {
            Self::None | Self::Custom => None,
            Self::Mb100 => Some(100 * MIB),
            Self::Mb700 => Some(700 * MIB),
            Self::Gb1_5 => Some(1536 * MIB),
            Self::Gb1_9 => Some(1945 * MIB),
            Self::Gb4Fat32 => Some(4095 * MIB),
        }
    }
}

/// Interpreta o tamanho personalizado de volume (aceita `,` ou `.` como separador decimal).
///
/// Retorna `None` quando o texto for vazio, inválido ou inferior a `1 MB`.
#[must_use]
pub fn parse_custom_split_bytes(raw: &str, unit: SplitSizeUnit) -> Option<u64> {
    let normalized = raw.trim().replace(',', ".");
    if normalized.is_empty() {
        return None;
    }
    let val: f64 = normalized.parse().ok()?;
    if !val.is_finite() || val <= 0.0 {
        return None;
    }
    let bytes_f = (val * unit.bytes_per_unit() as f64).round();
    if !bytes_f.is_finite() || bytes_f < MIN_SPLIT_VOLUME_BYTES as f64 {
        return None;
    }
    if bytes_f > MAX_SPLIT_VOLUME_BYTES as f64 {
        return None;
    }
    Some(bytes_f as u64)
}

/// Modo de destino ao extrair um arquivo compactado via menu de contexto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtractTargetMode {
    Here,
    Subfolder,
}

/// Natureza da tarefa de empacotamento/extração em segundo plano.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveJobKind {
    Compress {
        format: ArchiveFormat,
        level: CompressionLevel,
        split_volume_bytes: Option<u64>,
    },
    Extract {
        mode: ExtractTargetMode,
    },
}

/// Progresso contínuo emitido pelos workers de compactação/extração para o rodapé e janela modal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveJobProgress {
    pub job_id: u64,
    pub kind: ArchiveJobKind,
    pub title: CompactString,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub items_done: usize,
    pub items_total: usize,
    pub current_item: CompactString,
    pub dest_dir: PathBuf,
    pub output_path: PathBuf,
    pub state: JobState,
}

/// Sugere um nome base limpo (sem extensão) para o pacote resultante a partir dos itens selecionados.
#[must_use]
pub fn suggest_archive_base_name(sources: &[PathBuf], dest_dir: &Path) -> String {
    if sources.len() == 1
        && let Some(only) = sources.first()
        && let Some(name) = only.file_name()
    {
        let raw = name.to_string_lossy();
        if only.is_dir() {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        } else if let Some((stem, ext)) = raw.rsplit_once('.')
            && !stem.is_empty()
            && !ext.is_empty()
        {
            return stem.to_owned();
        } else if !raw.trim().is_empty() {
            return raw.trim().to_owned();
        }
    }

    if let Some(parent_name) = dest_dir.file_name() {
        let trimmed = parent_name.to_string_lossy().trim().to_owned();
        if !trimmed.is_empty() {
            return trimmed;
        }
    }

    "archive".to_owned()
}

/// Remove a extensão conhecida do arquivo compactado (incluindo sufixos de volumes `.001` e `.partN` em `.rar`).
#[must_use]
pub fn strip_known_archive_suffix(file_name: &str) -> String {
    let trimmed = file_name.trim();
    let without_split = strip_numeric_split_suffix(trimmed);
    let lower = without_split.to_ascii_lowercase();

    let stripped = if lower.ends_with(".tar.gz") {
        &without_split[..without_split.len() - ".tar.gz".len()]
    } else if lower.ends_with(".tar.xz") {
        &without_split[..without_split.len() - ".tar.xz".len()]
    } else if lower.ends_with(".tar.bz2") {
        &without_split[..without_split.len() - ".tar.bz2".len()]
    } else if lower.ends_with(".tar.zst") {
        &without_split[..without_split.len() - ".tar.zst".len()]
    } else if lower.ends_with(".tar.zstd") {
        &without_split[..without_split.len() - ".tar.zstd".len()]
    } else if lower.ends_with(".tgz") {
        &without_split[..without_split.len() - ".tgz".len()]
    } else if lower.ends_with(".txz") {
        &without_split[..without_split.len() - ".txz".len()]
    } else if lower.ends_with(".tbz2") {
        &without_split[..without_split.len() - ".tbz2".len()]
    } else if lower.ends_with(".tbz") {
        &without_split[..without_split.len() - ".tbz".len()]
    } else if lower.ends_with(".tzst") {
        &without_split[..without_split.len() - ".tzst".len()]
    } else if lower.ends_with(".zip") {
        &without_split[..without_split.len() - ".zip".len()]
    } else if lower.ends_with(".tar") {
        &without_split[..without_split.len() - ".tar".len()]
    } else if lower.ends_with(".7z") {
        &without_split[..without_split.len() - ".7z".len()]
    } else if lower.ends_with(".rar") {
        let without_rar = &without_split[..without_split.len() - ".rar".len()];
        strip_rar_part_suffix(without_rar)
    } else if let Some((stem, _)) = trimmed.rsplit_once('.')
        && !stem.is_empty()
    {
        stem
    } else {
        trimmed
    };

    let clean = stripped.trim().trim_end_matches(['.', ' ']);
    if clean.is_empty() || clean == "." || clean == ".." {
        "extracted".to_owned()
    } else {
        clean.to_owned()
    }
}

fn strip_numeric_split_suffix(name: &str) -> &str {
    if let Some((base, ext)) = name.rsplit_once('.')
        && ext.len() >= 3
        && ext.bytes().all(|b| b.is_ascii_digit())
    {
        let base_lower = base.to_ascii_lowercase();
        if base_lower.ends_with(".7z")
            || base_lower.ends_with(".zip")
            || base_lower.ends_with(".tar")
            || base_lower.ends_with(".tar.gz")
            || base_lower.ends_with(".tgz")
            || base_lower.ends_with(".tar.xz")
            || base_lower.ends_with(".txz")
            || base_lower.ends_with(".tar.bz2")
            || base_lower.ends_with(".tbz2")
            || base_lower.ends_with(".tbz")
            || base_lower.ends_with(".tar.zst")
            || base_lower.ends_with(".tar.zstd")
            || base_lower.ends_with(".tzst")
        {
            return base;
        }
    }
    name
}

fn strip_rar_part_suffix(base: &str) -> &str {
    let lower = base.to_ascii_lowercase();
    if let Some(idx) = lower.rfind(".part") {
        let digits = &lower[idx + ".part".len()..];
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return &base[..idx];
        }
    }
    base
}

/// Sanitiza um caminho relativo vindo de dentro de um arquivo compactado (proteção anti Zip-Slip).
///
/// Rejeita caminhos absolutos, prefixos de drive Windows (`C:\`), componentes `..`, bytes NUL
/// e qualquer segmento vazio/inválido.
#[must_use]
pub fn sanitize_archive_rel_path(raw: &str) -> Option<PathBuf> {
    if raw.is_empty() || raw.contains('\0') {
        return None;
    }

    let normalized = raw.replace('\\', "/");
    let trimmed = normalized.trim_start_matches('/');
    if normalized.starts_with('/') || looks_like_windows_drive_prefix(trimmed) {
        return None;
    }

    let mut clean = PathBuf::new();
    for segment in trimmed.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return None;
        }
        let sub_path = Path::new(segment);
        let mut comps = sub_path.components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(part)), None) => clean.push(part),
            _ => return None,
        }
    }

    if clean.as_os_str().is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn looks_like_windows_drive_prefix(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compression_level_places_maximum_last() {
        assert_eq!(
            CompressionLevel::ALL,
            [
                CompressionLevel::Store,
                CompressionLevel::Minimum,
                CompressionLevel::Normal,
                CompressionLevel::Maximum,
            ]
        );
        assert!(ArchiveFormat::SevenZ.supports_compression_level());
        assert!(!ArchiveFormat::Tar.supports_compression_level());
    }

    #[test]
    fn sanitizes_archive_paths_and_blocks_zip_slip() {
        assert_eq!(
            sanitize_archive_rel_path("./docs/readme.txt"),
            Some(PathBuf::from("docs/readme.txt"))
        );
        assert_eq!(
            sanitize_archive_rel_path(r"pasta\sub\item.bin"),
            Some(PathBuf::from("pasta/sub/item.bin"))
        );
        assert_eq!(sanitize_archive_rel_path("../../etc/passwd"), None);
        assert_eq!(sanitize_archive_rel_path("/etc/shadow"), None);
        assert_eq!(sanitize_archive_rel_path(r"C:\Windows\win.ini"), None);
        assert_eq!(sanitize_archive_rel_path("a/../b.txt"), None);
        assert_eq!(sanitize_archive_rel_path("a\0b.txt"), None);
    }

    #[test]
    fn strips_archive_and_multipart_rar_suffixes() {
        assert_eq!(strip_known_archive_suffix("backup.tar.gz"), "backup");
        assert_eq!(
            strip_known_archive_suffix("koreader-linux-x86_64-v2026.07.1.tar.xz"),
            "koreader-linux-x86_64-v2026.07.1"
        );
        assert_eq!(strip_known_archive_suffix("pkg.txz"), "pkg");
        assert_eq!(strip_known_archive_suffix("logs.tar.bz2"), "logs");
        assert_eq!(strip_known_archive_suffix("logs.tbz2"), "logs");
        assert_eq!(strip_known_archive_suffix("arch-pkg.tar.zst"), "arch-pkg");
        assert_eq!(strip_known_archive_suffix("arch-pkg.tzst"), "arch-pkg");
        assert_eq!(strip_known_archive_suffix("backup.tar.xz.001"), "backup");
        assert_eq!(strip_known_archive_suffix("backup.tar.bz2.001"), "backup");
        assert_eq!(strip_known_archive_suffix("backup.tar.zst.001"), "backup");
        assert_eq!(strip_known_archive_suffix("pacote.7z"), "pacote");
        assert_eq!(strip_known_archive_suffix("pacote.7z.001"), "pacote");
        assert_eq!(strip_known_archive_suffix("backup.tar.gz.001"), "backup");
        assert_eq!(strip_known_archive_suffix("dados.zip.002"), "dados");
        assert_eq!(
            strip_known_archive_suffix("Jogo_Setup.part01.rar"),
            "Jogo_Setup"
        );
        assert_eq!(strip_known_archive_suffix("arquivo.rar"), "arquivo");
    }

    #[test]
    fn parses_custom_split_volume_sizes_with_comma_and_dot() {
        assert_eq!(
            parse_custom_split_bytes("1,5", SplitSizeUnit::Gb),
            Some(1536 * 1024 * 1024)
        );
        assert_eq!(
            parse_custom_split_bytes("1.5", SplitSizeUnit::Gb),
            Some(1536 * 1024 * 1024)
        );
        assert_eq!(
            parse_custom_split_bytes("500", SplitSizeUnit::Mb),
            Some(500 * 1024 * 1024)
        );
        assert_eq!(parse_custom_split_bytes("0", SplitSizeUnit::Gb), None);
        assert_eq!(parse_custom_split_bytes("0.5", SplitSizeUnit::Mb), None);
        assert_eq!(parse_custom_split_bytes("abc", SplitSizeUnit::Mb), None);
        assert_eq!(
            SplitVolumePreset::Gb1_5.fixed_bytes(),
            Some(1536 * 1024 * 1024)
        );
    }

    #[test]
    fn suggests_base_name_for_single_and_multi_selection() {
        let dest = PathBuf::from("/home/user/Projetos");
        assert_eq!(
            suggest_archive_base_name(&[PathBuf::from("/home/user/Projetos/relatorio.pdf")], &dest),
            "relatorio"
        );
        assert_eq!(
            suggest_archive_base_name(
                &[
                    PathBuf::from("/home/user/Projetos/a.txt"),
                    PathBuf::from("/home/user/Projetos/b.txt"),
                ],
                &dest
            ),
            "Projetos"
        );
    }
}
