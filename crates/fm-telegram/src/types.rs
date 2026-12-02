use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Credenciais da API do Telegram fornecidas pelo próprio usuário (`my.telegram.org`).
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct TelegramCredentials {
    pub api_id: i32,
    pub api_hash: String,
}

impl fmt::Debug for TelegramCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TelegramCredentials")
            .field("api_id", &self.api_id)
            .field("api_hash", &"***")
            .finish()
    }
}

impl TelegramCredentials {
    /// Valida formato básico do `api_id` e `api_hash` informados pelo usuário.
    pub fn validate(&self) -> Result<(), String> {
        if self.api_id <= 0 {
            return Err("API ID deve ser um número inteiro positivo".to_owned());
        }
        let hash = self.api_hash.trim();
        if hash.len() < 16 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(
                "API Hash deve conter caracteres hexadecimais válidos (32 chars)".to_owned(),
            );
        }
        Ok(())
    }
}

/// Resumo público da conta Telegram autenticada.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TelegramAccountInfo {
    pub user_id: i64,
    pub first_name: String,
    pub last_name: Option<String>,
    pub username: Option<String>,
    pub phone: Option<String>,
    #[serde(default)]
    pub is_premium: bool,
}

/// Configuração opcional de proxy SOCKS5 em Rust puro (`socks5://host:port`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TelegramProxyConfig {
    pub enabled: bool,
    pub socks5_url: String,
}

impl TelegramProxyConfig {
    pub fn effective_url(&self) -> Option<&str> {
        if !self.enabled {
            return None;
        }
        let trimmed = self.socks5_url.trim();
        (!trimmed.is_empty()).then_some(trimmed)
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        let u = self.socks5_url.trim();
        if !u.starts_with("socks5://") || u.len() <= "socks5://".len() {
            return Err("Proxy deve usar formato socks5://host:porta".to_owned());
        }
        Ok(())
    }
}

/// Fatia determinística para upload multi-segmento (>1,9 GiB free / >3,8 GiB Premium).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentSlice {
    pub index: usize,
    pub offset: u64,
    pub len: u64,
}

/// Limite seguro por segmento em contas gratuitas (1.900 MiB).
pub const SAFE_FREE_SEGMENT_BYTES: u64 = 1_900 * 1024 * 1024;
/// Limite seguro por segmento em contas Telegram Premium (3.800 MiB).
pub const SAFE_PREMIUM_SEGMENT_BYTES: u64 = 3_800 * 1024 * 1024;

/// Divide um arquivo em segmentos determinísticos de no máximo `max_segment_bytes`.
pub fn plan_upload_segments(total_bytes: u64, max_segment_bytes: u64) -> Vec<SegmentSlice> {
    let cap = max_segment_bytes.max(1024 * 1024);
    if total_bytes == 0 {
        return vec![SegmentSlice {
            index: 0,
            offset: 0,
            len: 0,
        }];
    }
    let mut slices = Vec::new();
    let mut offset = 0u64;
    let mut index = 0usize;
    while offset < total_bytes {
        let len = (total_bytes - offset).min(cap);
        slices.push(SegmentSlice { index, offset, len });
        offset = offset.saturating_add(len);
        index += 1;
    }
    slices
}

/// Estado persistido em `redb` para retomar uploads multi-segmento interrompidos.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UploadCheckpoint {
    pub fingerprint: String,
    pub dest_folder: String,
    pub file_name: String,
    pub total_bytes: u64,
    pub segment_size: u64,
    pub sha256: Option<String>,
    pub completed_segments: Vec<CloudSegment>,
    pub updated_at: i64,
}

/// Verifica rapidamente se há candidato de deduplicação por tamanho exato no catálogo.
pub fn has_dedupe_size_candidate(entries: &[CloudEntry], size_bytes: u64) -> bool {
    size_bytes > 0
        && entries
            .iter()
            .any(|e| !e.is_folder() && !e.trashed && e.message_id > 0 && e.size_bytes == size_bytes)
}

/// Encontra uma entrada ativa no catálogo com mesmo tamanho e mesmo `SHA-256` para clonar sem reenviar bytes.
pub fn find_dedupe_candidate<'a>(
    entries: &'a [CloudEntry],
    size_bytes: u64,
    sha256: &str,
) -> Option<&'a CloudEntry> {
    entries.iter().find(|e| {
        !e.is_folder()
            && !e.trashed
            && e.message_id > 0
            && e.size_bytes == size_bytes
            && e.sha256
                .as_deref()
                .is_some_and(|h| h.eq_ignore_ascii_case(sha256))
    })
}

impl TelegramAccountInfo {
    pub fn display_name(&self) -> String {
        match &self.last_name {
            Some(last) if !last.trim().is_empty() => format!("{} {}", self.first_name, last.trim()),
            _ => self.first_name.clone(),
        }
    }

    pub fn initials(&self) -> String {
        let mut out = String::new();
        if let Some(c) = self.first_name.trim().chars().next() {
            out.extend(c.to_uppercase());
        }
        if let Some(last) = self.last_name.as_deref()
            && let Some(c) = last.trim().chars().next()
        {
            out.extend(c.to_uppercase());
        }
        if out.is_empty() { "TG".to_owned() } else { out }
    }
}

/// Seções laterais do Vagnarok Telegram Drive (mapeadas para `telegram://...`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TelegramSection {
    #[default]
    MyDrive,
    Recent,
    Starred,
    Archived,
    Trash,
    Backups,
}

impl TelegramSection {
    /// Converte um caminho virtual `telegram://...` em `(section, subpasta)`.
    pub fn parse_virtual_path(path: &Path) -> Option<(Self, String)> {
        let raw = path.to_string_lossy();
        let rest = raw.strip_prefix(fm_core::VIRTUAL_TELEGRAM_SCHEME)?;
        let rest = rest.trim_start_matches('/');
        if rest.is_empty() || rest == "drive" || rest.starts_with("drive/") {
            let sub = rest
                .strip_prefix("drive")
                .unwrap_or("")
                .trim_start_matches('/');
            return Some((Self::MyDrive, normalize_cloud_folder_path(sub)));
        }
        if rest == "recent" || rest.starts_with("recent/") {
            return Some((Self::Recent, "/".to_owned()));
        }
        if rest == "starred" || rest.starts_with("starred/") {
            return Some((Self::Starred, "/".to_owned()));
        }
        if rest == "archived" || rest.starts_with("archived/") {
            return Some((Self::Archived, "/".to_owned()));
        }
        if rest == "trash" || rest.starts_with("trash/") {
            return Some((Self::Trash, "/".to_owned()));
        }
        if rest == "backups" || rest.starts_with("backups/") {
            return Some((Self::Backups, "/".to_owned()));
        }
        Some((Self::MyDrive, "/".to_owned()))
    }

    /// Formata o caminho virtual correspondente para navegação em aba.
    pub fn to_virtual_path(self, folder_path: &str) -> String {
        match self {
            Self::MyDrive => {
                let norm = normalize_cloud_folder_path(folder_path);
                if norm == "/" {
                    format!("{}drive/", fm_core::VIRTUAL_TELEGRAM_SCHEME)
                } else {
                    format!("{}drive{}", fm_core::VIRTUAL_TELEGRAM_SCHEME, norm)
                }
            }
            Self::Recent => format!("{}recent", fm_core::VIRTUAL_TELEGRAM_SCHEME),
            Self::Starred => format!("{}starred", fm_core::VIRTUAL_TELEGRAM_SCHEME),
            Self::Archived => format!("{}archived", fm_core::VIRTUAL_TELEGRAM_SCHEME),
            Self::Trash => format!("{}trash", fm_core::VIRTUAL_TELEGRAM_SCHEME),
            Self::Backups => format!("{}backups", fm_core::VIRTUAL_TELEGRAM_SCHEME),
        }
    }
}

/// Chip de filtro por categoria de mídia/documento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TelegramTypeFilter {
    #[default]
    All,
    Documents,
    Images,
    Videos,
    Audio,
}

/// Chip de filtro por data de envio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TelegramTimeFilter {
    #[default]
    AnyTime,
    Today,
    Last7Days,
    Last30Days,
    LastYear,
}

/// Chip de filtro por faixa de tamanho.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TelegramSizeFilter {
    #[default]
    AnySize,
    Under10Mb,
    Between10And100Mb,
    Over100Mb,
}

/// Critério de ordenação na view do Telegram Drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TelegramSortField {
    #[default]
    Name,
    UploadedAt,
    Size,
    Type,
}

/// Tipo lógico de entrada no catálogo virtual do `Vagnarok Drive`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloudEntryKind {
    File,
    Folder,
}

/// Segmento de arquivo multi-parte (reservado já no Schema v1 para a Fase 2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudSegment {
    pub message_id: i32,
    pub size_bytes: u64,
}

/// Metadado de criptografia cliente E2EE (reservado já no Schema v1 para a Fase 3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudEncryptionMeta {
    pub version: u8,
    pub salt_b64: String,
    pub plain_size: u64,
}

/// Item indexado no canal privado `Vagnarok Drive`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudEntry {
    pub id: String,
    pub name: String,
    /// Caminho da pasta pai normalizado com `/` (ex.: `"/"` ou `"/Documentos"`).
    pub folder_path: String,
    pub kind: CloudEntryKind,
    pub size_bytes: u64,
    pub mime: String,
    /// ID da mensagem no canal privado (`0` para pastas virtuais).
    pub message_id: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub segments: Vec<CloudSegment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enc: Option<CloudEncryptionMeta>,
    /// Timestamp Unix em segundos.
    pub uploaded_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_opened_at: Option<i64>,
    #[serde(default)]
    pub starred: bool,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub trashed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trashed_at: Option<i64>,
}

impl CloudEntry {
    pub fn is_folder(&self) -> bool {
        self.kind == CloudEntryKind::Folder
    }

    /// Caminho virtual completo deste item (ex.: `"/Documentos/foto.png"`).
    pub fn full_cloud_path(&self) -> String {
        join_cloud_path(&self.folder_path, &self.name)
    }
}

use crate::crypto::CloudE2eeConfig;

/// Snapshot completo do catálogo virtual do `Vagnarok Drive`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudCatalog {
    pub version: u32,
    pub revision: u64,
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e2ee: Option<CloudE2eeConfig>,
    pub entries: Vec<CloudEntry>,
}

impl Default for CloudCatalog {
    fn default() -> Self {
        Self {
            version: 1,
            revision: 0,
            updated_at: chrono::Utc::now().timestamp(),
            e2ee: None,
            entries: Vec::new(),
        }
    }
}

impl CloudCatalog {
    /// Soma total de bytes ocupados por arquivos (excluindo pastas virtuais).
    pub fn total_used_bytes(&self) -> u64 {
        self.entries
            .iter()
            .filter(|e| !e.is_folder())
            .map(|e| e.size_bytes)
            .sum()
    }

    /// Contagem de itens ativos no Meu Drive (não arquivados e não na lixeira).
    pub fn active_drive_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| !e.trashed && !e.archived)
            .count()
    }

    /// Contagem de itens na Lixeira.
    pub fn trashed_count(&self) -> usize {
        self.entries.iter().filter(|e| e.trashed).count()
    }

    /// Contagem de itens com estrela (ativos).
    pub fn starred_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.starred && !e.trashed)
            .count()
    }

    /// Contagem de itens arquivados (não na lixeira).
    pub fn archived_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.archived && !e.trashed)
            .count()
    }
}

/// Payload pronto para renderizar QR Code nativamente no Iced (sem WebView).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrLoginPayload {
    pub url: String,
    pub width: usize,
    /// `true` = módulo escuro, `false` = módulo claro (`width * width`).
    pub modules: Vec<bool>,
    pub expires_at: i64,
}

/// Estado de sincronização do catálogo remoto.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TelegramSyncStatus {
    #[default]
    Idle,
    Connecting,
    Syncing,
    Saving,
    FloodWait {
        seconds: u32,
    },
    Error(String),
}

/// Progresso de transferência ativa (upload ou download).
#[derive(Debug, Clone, PartialEq)]
pub struct TelegramTransferProgress {
    pub id: u64,
    pub name: String,
    pub is_upload: bool,
    pub transferred_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: f64,
    pub segment_index: usize,
    pub segment_total: usize,
    pub flood_wait_secs: Option<u32>,
}

impl TelegramTransferProgress {
    pub fn fraction(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.transferred_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// Normaliza qualquer caminho virtual do Drive para formato POSIX absoluto (`"/"` ou `"/A/B"`).
pub fn normalize_cloud_folder_path(raw: &str) -> String {
    let normalized_slashes = raw.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in normalized_slashes.split('/') {
        let trimmed = part.trim();
        if trimmed.is_empty() || trimmed == "." {
            continue;
        }
        if trimmed == ".." {
            parts.pop();
        } else {
            parts.push(trimmed);
        }
    }
    if parts.is_empty() {
        "/".to_owned()
    } else {
        format!("/{}", parts.join("/"))
    }
}

/// Une um caminho pai normalizado e um nome de segmento.
pub fn join_cloud_path(parent: &str, name: &str) -> String {
    let norm = normalize_cloud_folder_path(parent);
    let clean = name.trim().trim_matches('/').replace('\\', "_");
    if norm == "/" {
        format!("/{clean}")
    } else {
        format!("{norm}/{clean}")
    }
}

/// Retorna a pasta pai de um caminho virtual (`"/A/B"` -> `Some("/A")`, `"/"` -> `None`).
pub fn parent_cloud_path(path: &str) -> Option<String> {
    let norm = normalize_cloud_folder_path(path);
    if norm == "/" {
        return None;
    }
    let idx = norm.rfind('/')?;
    if idx == 0 {
        Some("/".to_owned())
    } else {
        Some(norm[..idx].to_owned())
    }
}

/// Sanitiza nomes de arquivo vindos da nuvem para impedir path traversal ao salvar no SO (Linux/Windows).
pub fn sanitize_download_filename(name: &str) -> String {
    let base = name
        .replace(['/', '\\', '\0'], "_")
        .replace("..", "_")
        .trim()
        .trim_matches('.')
        .to_owned();
    let cleaned: String = base
        .chars()
        .map(|c| match c {
            ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    if cleaned.is_empty() || cleaned.chars().all(|c| c == '_') {
        "arquivo_telegram".to_owned()
    } else {
        cleaned
    }
}

/// Infere tipo MIME básico a partir da extensão do arquivo.
pub fn infer_mime_from_name(name: &str) -> String {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "mp4" | "m4v" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "ogg" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "pdf" => "application/pdf",
        "txt" | "log" | "rs" | "toml" | "json" | "yaml" | "yml" | "md" => "text/plain",
        "doc" | "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" | "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" | "pptx" => {
            "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        }
        "odt" => "application/vnd.oasis.opendocument.text",
        "zip" => "application/zip",
        "tar" | "gz" | "tgz" => "application/gzip",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        _ => "application/octet-stream",
    }
    .to_owned()
}

/// Classifica uma entrada nos filtros de categoria da barra de chips.
pub fn classify_entry_type(entry: &CloudEntry) -> TelegramTypeFilter {
    if entry.is_folder() {
        return TelegramTypeFilter::All;
    }
    let mime = entry.mime.to_ascii_lowercase();
    if mime.starts_with("image/") {
        return TelegramTypeFilter::Images;
    }
    if mime.starts_with("video/") {
        return TelegramTypeFilter::Videos;
    }
    if mime.starts_with("audio/") {
        return TelegramTypeFilter::Audio;
    }
    if mime.starts_with("text/")
        || mime == "application/pdf"
        || mime.contains("document")
        || mime.contains("spreadsheet")
        || mime.contains("presentation")
        || mime.contains("opendocument")
        || mime == "application/rtf"
    {
        return TelegramTypeFilter::Documents;
    }
    let ext = Path::new(&entry.name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" | "ico" | "avif" => {
            TelegramTypeFilter::Images
        }
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" => TelegramTypeFilter::Videos,
        "mp3" | "ogg" | "opus" | "flac" | "wav" | "m4a" | "aac" => TelegramTypeFilter::Audio,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
        | "txt" | "md" | "rtf" | "csv" | "json" | "toml" | "rs" | "py" | "js" | "ts" => {
            TelegramTypeFilter::Documents
        }
        _ => TelegramTypeFilter::All,
    }
}

/// Filtra e ordena entradas do catálogo conforme a seção ativa, subpasta, busca e chips.
#[allow(clippy::too_many_arguments)]
pub fn filter_and_sort_entries(
    entries: &[CloudEntry],
    section: TelegramSection,
    current_folder: &str,
    query: &str,
    type_filter: TelegramTypeFilter,
    time_filter: TelegramTimeFilter,
    size_filter: TelegramSizeFilter,
    sort_field: TelegramSortField,
    sort_ascending: bool,
    now_unix: i64,
) -> Vec<CloudEntry> {
    let norm_folder = normalize_cloud_folder_path(current_folder);
    let q = query.trim().to_ascii_lowercase();
    let has_search_or_chip = !q.is_empty()
        || type_filter != TelegramTypeFilter::All
        || time_filter != TelegramTimeFilter::AnyTime
        || size_filter != TelegramSizeFilter::AnySize;

    let mut out: Vec<CloudEntry> = entries
        .iter()
        .filter(|e| {
            // Filtro por seção
            let in_section = match section {
                TelegramSection::MyDrive => {
                    if e.trashed || e.archived {
                        false
                    } else if has_search_or_chip {
                        // Com busca ou chip ativo no Meu Drive, pesquisa na subárvore atual.
                        if norm_folder == "/" {
                            true
                        } else {
                            let prefix = format!("{norm_folder}/");
                            e.folder_path == norm_folder || e.folder_path.starts_with(&prefix)
                        }
                    } else {
                        e.folder_path == norm_folder
                    }
                }
                TelegramSection::Recent => !e.trashed && !e.is_folder(),
                TelegramSection::Starred => !e.trashed && e.starred,
                TelegramSection::Archived => !e.trashed && e.archived,
                TelegramSection::Trash => e.trashed,
                TelegramSection::Backups => false,
            };
            if !in_section {
                return false;
            }

            // Filtro de busca textual
            if !q.is_empty()
                && !e.name.to_ascii_lowercase().contains(&q)
                && !e.folder_path.to_ascii_lowercase().contains(&q)
            {
                return false;
            }

            // Filtro por categoria
            if type_filter != TelegramTypeFilter::All && classify_entry_type(e) != type_filter {
                return false;
            }

            // Filtro por data
            let age_secs = now_unix.saturating_sub(e.uploaded_at);
            let time_ok = match time_filter {
                TelegramTimeFilter::AnyTime => true,
                TelegramTimeFilter::Today => age_secs <= 86_400,
                TelegramTimeFilter::Last7Days => age_secs <= 7 * 86_400,
                TelegramTimeFilter::Last30Days => age_secs <= 30 * 86_400,
                TelegramTimeFilter::LastYear => age_secs <= 365 * 86_400,
            };
            if !time_ok {
                return false;
            }

            // Filtro por tamanho
            const MB10: u64 = 10 * 1024 * 1024;
            const MB100: u64 = 100 * 1024 * 1024;
            match size_filter {
                TelegramSizeFilter::AnySize => true,
                TelegramSizeFilter::Under10Mb => !e.is_folder() && e.size_bytes < MB10,
                TelegramSizeFilter::Between10And100Mb => {
                    !e.is_folder() && (MB10..=MB100).contains(&e.size_bytes)
                }
                TelegramSizeFilter::Over100Mb => !e.is_folder() && e.size_bytes > MB100,
            }
        })
        .cloned()
        .collect();

    if section == TelegramSection::Recent && sort_field == TelegramSortField::Name && sort_ascending
    {
        // Na seção Recentes, por padrão mostra os mais recentemente abertos/enviados primeiro.
        out.sort_by(|a, b| {
            let ta = a.last_opened_at.unwrap_or(a.uploaded_at);
            let tb = b.last_opened_at.unwrap_or(b.uploaded_at);
            tb.cmp(&ta).then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
        });
        return out;
    }

    out.sort_by(|a, b| {
        // Pastas sempre primeiro (padrão de gerenciador de arquivos).
        let folder_ord = b.is_folder().cmp(&a.is_folder());
        if folder_ord != std::cmp::Ordering::Equal {
            return folder_ord;
        }
        let ord = match sort_field {
            TelegramSortField::Name => a
                .name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase()),
            TelegramSortField::UploadedAt => a.uploaded_at.cmp(&b.uploaded_at),
            TelegramSortField::Size => a.size_bytes.cmp(&b.size_bytes),
            TelegramSortField::Type => a.mime.cmp(&b.mime),
        };
        let ord = if sort_ascending { ord } else { ord.reverse() };
        ord.then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });

    out
}

/// Gera um ID único compacto para novas entradas no catálogo.
pub fn generate_entry_id() -> String {
    let mut bytes = [0u8; 12];
    rand::RngCore::fill_bytes(&mut rand::rng(), &mut bytes);
    let mut out = String::with_capacity(24);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_cloud_paths_and_virtual_urls() {
        assert_eq!(normalize_cloud_folder_path(""), "/");
        assert_eq!(normalize_cloud_folder_path("///"), "/");
        assert_eq!(
            normalize_cloud_folder_path("Docs\\Fotos/../Work"),
            "/Docs/Work"
        );
        assert_eq!(parent_cloud_path("/Docs/Work"), Some("/Docs".to_owned()));
        assert_eq!(parent_cloud_path("/Docs"), Some("/".to_owned()));
        assert_eq!(parent_cloud_path("/"), None);

        let parsed = TelegramSection::parse_virtual_path(Path::new("telegram://drive/Docs/2026"));
        assert_eq!(
            parsed,
            Some((TelegramSection::MyDrive, "/Docs/2026".to_owned()))
        );
        assert_eq!(
            TelegramSection::parse_virtual_path(Path::new("telegram://starred")),
            Some((TelegramSection::Starred, "/".to_owned()))
        );
    }

    #[test]
    fn sanitizes_malicious_download_filenames() {
        assert_eq!(
            sanitize_download_filename("../../etc/passwd"),
            "____etc_passwd"
        );
        assert_eq!(
            sanitize_download_filename("a:b*c?d<e>f|g.txt"),
            "a_b_c_d_e_f_g.txt"
        );
        assert_eq!(sanitize_download_filename("..."), "arquivo_telegram");
    }

    #[test]
    fn filters_entries_by_section_chips_and_search() {
        let now = 1_750_000_000;
        let entries = vec![
            CloudEntry {
                id: "1".into(),
                name: "MARIO.png".into(),
                folder_path: "/".into(),
                kind: CloudEntryKind::File,
                size_bytes: 276 * 1024,
                mime: "image/png".into(),
                message_id: 10,
                segments: vec![],
                sha256: None,
                enc: None,
                uploaded_at: now - 100,
                last_opened_at: None,
                starred: true,
                archived: false,
                trashed: false,
                trashed_at: None,
            },
            CloudEntry {
                id: "2".into(),
                name: "aula.mp4".into(),
                folder_path: "/".into(),
                kind: CloudEntryKind::File,
                size_bytes: 443 * 1024 * 1024,
                mime: "video/mp4".into(),
                message_id: 11,
                segments: vec![],
                sha256: None,
                enc: None,
                uploaded_at: now - 20 * 86_400,
                last_opened_at: None,
                starred: false,
                archived: false,
                trashed: false,
                trashed_at: None,
            },
        ];

        let imgs = filter_and_sort_entries(
            &entries,
            TelegramSection::MyDrive,
            "/",
            "",
            TelegramTypeFilter::Images,
            TelegramTimeFilter::Today,
            TelegramSizeFilter::Under10Mb,
            TelegramSortField::Name,
            true,
            now,
        );
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0].name, "MARIO.png");

        let large_vids = filter_and_sort_entries(
            &entries,
            TelegramSection::MyDrive,
            "/",
            "aula",
            TelegramTypeFilter::Videos,
            TelegramTimeFilter::Last30Days,
            TelegramSizeFilter::Over100Mb,
            TelegramSortField::Size,
            false,
            now,
        );
        assert_eq!(large_vids.len(), 1);
        assert_eq!(large_vids[0].name, "aula.mp4");
    }

    #[test]
    fn dedupe_and_proxy_validation_work() {
        let mut entry = CloudEntry {
            id: "1".into(),
            name: "video.mp4".into(),
            folder_path: "/".into(),
            kind: CloudEntryKind::File,
            size_bytes: 1024,
            mime: "video/mp4".into(),
            message_id: 77,
            segments: vec![],
            sha256: Some("deadbeef".into()),
            enc: None,
            uploaded_at: 1,
            last_opened_at: None,
            starred: false,
            archived: false,
            trashed: false,
            trashed_at: None,
        };
        assert!(has_dedupe_size_candidate(&[entry.clone()], 1024));
        assert!(find_dedupe_candidate(&[entry.clone()], 1024, "DEADBEEF").is_some());
        entry.trashed = true;
        assert!(find_dedupe_candidate(&[entry], 1024, "deadbeef").is_none());

        let bad_proxy = TelegramProxyConfig {
            enabled: true,
            socks5_url: "http://127.0.0.1:8080".into(),
        };
        assert!(bad_proxy.validate().is_err());
        let good_proxy = TelegramProxyConfig {
            enabled: true,
            socks5_url: "socks5://127.0.0.1:1080".into(),
        };
        assert!(good_proxy.validate().is_ok());
    }
}
