//! Vagnarok Telegram Drive — backend 100% Rust puro (MTProto 2.0 via `grammers`).
//!
//! Implementa autenticação direta (QR Code e Telefone/2FA), persistência cifrada de sessão sem SQLite/C,
//! canal privado exclusivo `Vagnarok Drive`, catálogo virtual comprimido (`vagnarok_drive_v1`),
//! cache local em `redb`, deduplicação `SHA-256`, upload multi-segmento com checkpoints resumíveis,
//! downloader concorrente em pipeline (3 workers) com step-down adaptativo em `FLOOD_WAIT`,
//! proxy SOCKS5 opcional, criptografia Zero-Knowledge (`VGE1`: Argon2id + XChaCha20-Poly1305 em 512 KiB)
//! e backups automáticos de pastas locais com watcher `notify` e retenção de versões (Linux e Windows).

pub mod auth;
pub mod backup;
pub mod cache;
pub mod catalog;
pub mod channel;
pub mod crypto;
pub mod error;
pub mod service;
pub mod session_store;
pub mod thumbnails;
pub mod transfer;
pub mod types;

pub use auth::AuthOutcome;
pub use backup::{
    BackupFolderConfig, BackupManifest, BackupManifestEntry, BackupRunProgress, BackupRunSummary,
    BackupVersion, DEFAULT_MAX_BACKUP_VERSIONS,
};
pub use catalog::{CATALOG_PREFIX, VAGNAROK_DRIVE_CHANNEL_TITLE};
pub use crypto::{
    CloudE2eeConfig, E2EE_BLOCK_SIZE, E2EE_HEADER_BYTES, E2eeMasterKey, E2eeSeekPlan,
    compute_e2ee_seek_plan, encrypted_wire_size,
};
pub use error::TelegramError;
pub use service::{BootstrapResult, TelegramDriveService, UploadOutcome};
pub use session_store::TelegramStoragePaths;
pub use transfer::ProgressCallback;
pub use types::{
    CloudCatalog, CloudEncryptionMeta, CloudEntry, CloudEntryKind, CloudSegment, QrLoginPayload,
    SAFE_FREE_SEGMENT_BYTES, SAFE_PREMIUM_SEGMENT_BYTES, SegmentSlice, TelegramAccountInfo,
    TelegramCredentials, TelegramProxyConfig, TelegramSection, TelegramSizeFilter,
    TelegramSortField, TelegramSyncStatus, TelegramTimeFilter, TelegramTransferProgress,
    TelegramTypeFilter, UploadCheckpoint, classify_entry_type, filter_and_sort_entries,
    find_dedupe_candidate, has_dedupe_size_candidate, infer_mime_from_name, join_cloud_path,
    normalize_cloud_folder_path, parent_cloud_path, plan_upload_segments,
    sanitize_download_filename,
};
