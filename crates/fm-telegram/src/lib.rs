//! Vagnarok Telegram Drive — backend 100% Rust puro (MTProto 2.0 via `grammers`).
//!
//! Implementa autenticação com credenciais fornecidas pelo usuário (`api_id`/`api_hash`),
//! persistência cifrada de sessão sem SQLite/C, canal privado exclusivo `Vagnarok Drive`,
//! catálogo virtual comprimido (`vagnarok_drive_v1`), cache local em `redb` e pipeline
//! assíncrono de upload/download com suporte multiplataforma (Linux e Windows).

pub mod auth;
pub mod cache;
pub mod catalog;
pub mod channel;
pub mod error;
pub mod service;
pub mod session_store;
pub mod thumbnails;
pub mod transfer;
pub mod types;

pub use auth::AuthOutcome;
pub use catalog::{CATALOG_PREFIX, VAGNAROK_DRIVE_CHANNEL_TITLE};
pub use error::TelegramError;
pub use service::{BootstrapResult, TelegramDriveService};
pub use session_store::TelegramStoragePaths;
pub use transfer::ProgressCallback;
pub use types::{
    CloudCatalog, CloudEncryptionMeta, CloudEntry, CloudEntryKind, CloudSegment, QrLoginPayload,
    TelegramAccountInfo, TelegramCredentials, TelegramSection, TelegramSizeFilter,
    TelegramSortField, TelegramSyncStatus, TelegramTimeFilter, TelegramTransferProgress,
    TelegramTypeFilter, classify_entry_type, filter_and_sort_entries, infer_mime_from_name,
    join_cloud_path, normalize_cloud_folder_path, parent_cloud_path, sanitize_download_filename,
};
