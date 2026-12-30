//! Domínio puro, contratos VFS, estado de abas/seleção e internacionalização do Vagnarok File Manager.
//!
//! Este crate não depende de `iced` nem de APIs específicas de sistema operacional.

pub mod archive_job;
pub mod bulk_rename;
pub mod disk_analyzer;
pub mod domain;
pub mod duplicates;
pub mod i18n;
pub mod layout;
pub mod locks;
pub mod notes;
pub mod state;
pub mod vault;
pub mod version;
pub mod vfs;

pub use archive_job::{
    ArchiveFormat, ArchiveJobKind, ArchiveJobProgress, CompressionLevel, ExtractTargetMode,
    MAX_SPLIT_VOLUME_BYTES, MIN_SPLIT_VOLUME_BYTES, SplitSizeUnit, SplitVolumePreset,
    parse_custom_split_bytes, sanitize_archive_rel_path, strip_known_archive_suffix,
    suggest_archive_base_name,
};

pub use disk_analyzer::{
    DiskCategory, DiskMinSizeFilter, DiskScanDirNode, DiskScanEvent, DiskScanFileEntry,
    DiskScanProgress, DiskScanResult,
};

pub use duplicates::{
    DuplicateConfirmLevel, DuplicateFileItem, DuplicateGroup, DuplicateMinSizePreset,
    DuplicateScanEvent, DuplicateScanOptions, DuplicateScanProgress, DuplicateScanStage,
    KeepStrategy, apply_keep_strategy, format_short_hash,
};

pub use bulk_rename::{
    BulkRenameEvaluation, BulkRenameExecutionPlan, BulkRenameInput, BulkRenameMediaTags,
    BulkRenameNameError, BulkRenamePreviewRow, BulkRenameRowStatus, BulkRenameRules,
    BulkRenameSort, BulkRenameTargetPolicy, ExtensionMode, InsertPosition, MatchScope,
    MediaComposeMode, MediaTagKind, NumberPosition, RenameStep, TextCaseMode, build_execution_plan,
    evaluate_bulk_rename,
};

pub use domain::{
    ClipboardTransfer, ConflictPolicy, CopyMode, DeletePhase, DeleteProgress, DirectorySnapshot,
    DirectoryTelemetry, DriveInfo, DriveKind, EntryExtraInfo, EntryId, EntryKind, FileEntry,
    FolderSummary, JobProgress, JobState, LocalTimestampKind, LocaleFormatSpec, NtfsPermissionBits,
    NtfsPermissionKind, NtfsPrincipalAcl, NtfsSecurityInfo, OpenWithApp, OpenWithAssociation,
    OpenWithCatalog, PermissionsMeta, RecursiveSize, SelectedFileTelemetry, SortDirection,
    SortField, SortSpec, SystemIconBucket, SystemIconKey, SystemIconPayload, SystemPlaceKind,
    UserPlaces, VIRTUAL_P2P_CODE_PATH, VIRTUAL_P2P_HISTORY_PATH, VIRTUAL_P2P_LAN_PATH,
    VIRTUAL_P2P_SCHEME, VIRTUAL_P2P_SESSION_PATH, VIRTUAL_RECENT_PATH, VIRTUAL_TELEGRAM_DRIVE_PATH,
    VIRTUAL_TELEGRAM_SCHEME, VIRTUAL_TRASH_PATH, ViewMode, VolumeSpace, compute_entry_id,
    drive_needs_disambiguation, drive_short_device_name, format_bytes, format_grouped_u64,
    is_mountable_disk_image, is_posix_executable, is_virtual_p2p_path, is_virtual_readonly_dir,
    is_virtual_recent_path, is_virtual_telegram_path, is_virtual_trash_path, local_timestamp_kind,
    open_with_type_key, parse_posix_octal_mode, sort_drives_for_display, suggest_shortcut_name,
    toggle_posix_executable_mode,
};
pub use i18n::Strings;
pub use layout::{
    ActionBarPosition, LayoutPanelId, SidePosition, TabBarPosition, ToolbarItemId, ToolbarZone,
    UiLayoutConfig,
};
pub use locks::{
    FileLockHolder, FileLockReport, LockBlockedOperation, LockHolderKind, is_in_use_error_message,
};
pub use notes::{
    AnnotationTag, FileAnnotation, NOTES_SIDECAR_DIR, NotesStorageMode, TagColor,
    sidecar_dir_for_parent, sidecar_path_for_entry,
};
pub use state::{
    AccentColorPreset, AppConfig, DIR_FILTER_SENTINEL, DarkStylePreset, IconThemeMode, Language,
    ListDensity, MAX_RECENT_FILES, SelectionModifiers, SelectionState, StartupLocation,
    SurfaceTintPreset, TabId, TabState, ThemePreset, UiFontPreset, WindowDecorationsMode,
    display_entry_name, format_extension_filter_badge, matches_extension_filter,
    normalize_extension_filter_input,
};
pub use vault::{
    VAULT_BLOBS_DIRNAME, VAULT_CHUNK_SIZE, VAULT_DEFAULT_SUFFIX, VAULT_INDEX_FILENAME,
    VAULT_KEY_BACKUP_EXT, VAULT_KEY_BACKUP_FORMAT, VAULT_META_FILENAME, VaultAutoLock, VaultId,
    VaultKeyBackup, VaultPublicHeader, decode_recovery_code, encode_recovery_code,
    evaluate_password_strength, hex_decode, hex_encode, is_inside_vault_path,
    is_recoverable_vault_dir, is_vault_internal_storage_name, is_vault_root_dir,
    resolve_vault_subpath,
};
pub use version::{
    GITHUB_OWNER, GITHUB_RELEASES_API_URL, GITHUB_RELEASES_FALLBACK_URL,
    GITHUB_RELEASES_PAGE_PREFIX, GITHUB_REPO, ReleaseCandidate, SemVer, UPDATE_CHECK_COOLDOWN_SECS,
    UpdateInfo, is_trusted_release_url, select_newer_stable_release, should_auto_check_updates,
};
pub use vfs::{FsError, VfsProvider};
