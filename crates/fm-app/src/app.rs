use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use compact_str::CompactString;
use fm_core::{
    AccentColorPreset, AnnotationTag, AppConfig, ClipboardTransfer, ConflictPolicy, CopyMode,
    DarkStylePreset, DeletePhase, DeleteProgress, DirectorySnapshot, DriveInfo, EntryExtraInfo,
    EntryId, FileAnnotation, FileEntry, FileLockReport, FolderSummary, FsError, IconThemeMode,
    JobProgress, JobState, Language, LayoutPanelId, ListDensity, LockBlockedOperation,
    NotesStorageMode, OpenWithAssociation, OpenWithCatalog, PermissionsMeta, RecursiveSize,
    SelectedFileTelemetry, SelectionModifiers, SidePosition, SortDirection, SortField, Strings,
    SurfaceTintPreset, SystemIconBucket, SystemIconKey, SystemPlaceKind, TabId, TabState, TagColor,
    ThemePreset, UiFontPreset, UiLayoutConfig, UpdateInfo, UserPlaces, VaultAutoLock, VfsProvider,
    ViewMode, VolumeSpace, WindowDecorationsMode, should_auto_check_updates,
};
use fm_fs::{LocalFs, UnlockedVaultSummary};
use fm_index::{
    AdvancedSearchQuery, DateFilter, FileTypeFilter, QuickJumpDirHit, SearchHit, SizeFilter,
};
use fm_preview::{DiskThumbnailCache, ThumbnailKey, ThumbnailRgba, rasterize_system_icon};
use fm_telemetry::{CachedFileTelemetry, DiskMetadataCache, NotesStore};
use fm_theme::{Spacing, ThemePalette};
use iced::futures::SinkExt;
use iced::keyboard;
use iced::keyboard::key::Named;
use iced::mouse;
use iced::widget::operation::{AbsoluteOffset, RelativeOffset};
use iced::widget::{Id, column, container, image, operation, row, stack, text_editor};
use iced::{
    Element, Event, Length, Point, Size, Subscription, Task, clipboard, event, stream, system,
    window,
};
use tokio_util::sync::CancellationToken;

use crate::archive_jobs::{
    ArchiveJobRuntime, ArchivePasswordModalState, ArchiveUiMsg, CompressModalState,
};
pub use crate::bulk_rename::{
    BulkRenameExtensionKind, BulkRenameInsertKind, BulkRenameModalState, BulkRenameMsg,
    effective_bulk_rename_modal_rect,
};
use crate::disk_analyzer::{DiskAnalyzerMsg, DiskAnalyzerState};
use crate::duplicate_finder::{DuplicateFinderMsg, DuplicateFinderState};
use crate::p2p_share::{P2pSection, P2pShareMsg, P2pShareState};
use crate::telegram_drive::{TelegramDriveMsg, TelegramDriveState, TelegramPhase};
use crate::updater::UpdateCheckState;
use crate::views;
use crate::views::vault_modal::{
    VaultModalKind, VaultModalMsg, VaultModalState, vault_unlock_input_id,
};

pub fn search_input_id() -> Id {
    Id::new("fm_search_input")
}

pub fn telegram_search_input_id() -> Id {
    Id::new("fm_telegram_search_input")
}

pub fn action_toolbar_scroll_id() -> Id {
    Id::new("fm_action_toolbar_scroll")
}

pub fn breadcrumb_scroll_id() -> Id {
    Id::new("fm_breadcrumb_scroll")
}

pub fn quicklook_pdf_scroll_id() -> Id {
    Id::new("fm_quicklook_pdf_scroll")
}

pub fn quicklook_image_scroll_id() -> Id {
    Id::new("fm_quicklook_image_scroll")
}

pub fn deep_search_input_id() -> Id {
    Id::new("fm_deep_search_input")
}

pub fn deep_search_content_input_id() -> Id {
    Id::new("fm_deep_search_content_input")
}

pub fn command_palette_input_id() -> Id {
    Id::new("fm_command_palette_input")
}

pub fn quick_jump_input_id() -> Id {
    Id::new("fm_quick_jump_input")
}

pub fn note_tag_input_id() -> Id {
    Id::new("fm_note_tag_input")
}

pub fn dialog_input_id() -> Id {
    Id::new("fm_dialog_input")
}

pub fn path_input_id() -> Id {
    Id::new("fm_path_input")
}

pub fn filter_ext_input_id() -> Id {
    Id::new("fm_filter_ext_input")
}

pub fn archive_password_input_id() -> Id {
    Id::new("fm_archive_password_input")
}

pub fn properties_name_input_id(window_id: window::Id) -> Id {
    Id::from(format!("fm_properties_name_input_{window_id:?}"))
}

/// Alvo de um campo de texto que suporta menu de contexto (Recortar/Copiar/Colar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextInputTarget {
    DialogInput,
    PropertiesName(window::Id),
    SearchBar,
    DeepSearchInput,
    DeepSearchContentInput,
    CommandPaletteInput,
    QuickJumpInput,
    NoteTagInput,
    PathDraft,
    VaultUnlockInput(PathBuf),
    VaultModalName,
    VaultModalCurrentPw,
    VaultModalPw,
    VaultModalConfirmPw,
}

/// Estado do menu de contexto aberto sobre um `text_input`.
#[derive(Debug, Clone)]
pub struct TextInputMenuState {
    pub window_id: window::Id,
    pub target: TextInputTarget,
    pub position: Point,
    pub selection: Option<(usize, usize)>,
    pub cursor_index: usize,
}

#[derive(Debug, Clone)]
pub enum ContextMenuKind {
    Entry {
        index: usize,
        path: PathBuf,
        is_dir: bool,
        is_vault: bool,
        is_shortcut: bool,
        posix_mode: Option<u32>,
    },
    SidebarPlace {
        path: PathBuf,
        is_favorite: bool,
    },
    Drive {
        label: String,
        mount_path: PathBuf,
        device_path: Option<PathBuf>,
        is_mounted: bool,
        can_unmount: bool,
        is_ejectable: bool,
        is_disk_image: bool,
    },
    Background,
    TelegramEntry {
        entry_id: String,
    },
    TelegramBackground,
    NewMenu,
    FilterMenu,
    LanguageMenu,
    PreferencesMenu,
    ViewPopover,
    SortPopover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreferencesTab {
    #[default]
    General,
    Appearance,
    About,
}

#[derive(Debug, Clone)]
pub struct ContextMenuState {
    pub kind: ContextMenuKind,
    pub position: Point,
    pub send_to_open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PropertiesTab {
    #[default]
    General,
    Security,
    History,
    Metadata,
    Permissions,
    OpenWith,
}

#[derive(Debug, Clone)]
pub struct ExecPickerState {
    pub current_dir: PathBuf,
    pub entries: Vec<FileEntry>,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiPropertiesSummary {
    pub paths: Vec<PathBuf>,
    pub dir_count: usize,
    pub file_count: usize,
    pub common_parent: PathBuf,
}

#[derive(Debug, Clone)]
pub struct PropertiesWindowState {
    pub request_id: u64,
    pub entry: FileEntry,
    pub locked_vault_root: Option<PathBuf>,
    pub multi: Option<MultiPropertiesSummary>,
    pub telemetry: Option<SelectedFileTelemetry>,
    pub recursive_size: Option<RecursiveSize>,
    pub volume_space: Option<VolumeSpace>,
    pub size_loading: bool,
    pub extra: Option<EntryExtraInfo>,
    pub active_tab: PropertiesTab,
    pub draft_name: String,
    pub readonly_draft: bool,
    pub initial_readonly: bool,
    pub hidden_draft: bool,
    pub initial_hidden: bool,
    pub posix_mode_draft: Option<u32>,
    pub initial_posix_mode: Option<u32>,
    pub posix_octal_draft: String,
    pub posix_recursive_draft: bool,
    pub ntfs_acl_loading: bool,
    pub ntfs_acl_initial: Option<fm_core::NtfsSecurityInfo>,
    pub ntfs_acl_draft: Option<fm_core::NtfsSecurityInfo>,
    pub ntfs_selected_sid: Option<String>,
    pub ntfs_edit_mode: bool,
    pub ntfs_add_input: Option<String>,
    pub applying: bool,
    pub open_with_loading: bool,
    pub open_with_catalog: Option<OpenWithCatalog>,
    pub open_with_selected_id: Option<String>,
    pub open_with_custom_command: String,
    pub exec_picker: Option<ExecPickerState>,
    pub modal_size: (f32, f32),
    pub modal_offset: Option<(f32, f32)>,
    pub cancel: Option<CancellationToken>,
}

impl PropertiesWindowState {
    pub fn is_multi(&self) -> bool {
        self.multi.is_some()
    }

    pub fn is_locked_vault(&self) -> bool {
        self.locked_vault_root.is_some()
    }

    pub fn is_editable(&self) -> bool {
        !self.is_multi() && !self.is_archive() && !self.is_locked_vault() && !self.applying
    }

    pub fn supports_open_with(&self) -> bool {
        !self.is_multi()
            && !self.entry.kind.is_dir_like()
            && !self.is_archive()
            && !self.is_locked_vault()
            && !fm_core::is_virtual_trash_path(&self.entry.path)
    }

    pub fn is_archive(&self) -> bool {
        fm_fs::archive::is_inside_archive_path(&self.entry.path)
    }

    pub fn is_dirty(&self) -> bool {
        if self.is_multi() || self.is_archive() || self.is_locked_vault() {
            return false;
        }
        let trimmed = self.draft_name.trim();
        let name_changed = !trimmed.is_empty() && trimmed != self.entry.name.as_str();
        name_changed
            || self.readonly_draft != self.initial_readonly
            || self.hidden_draft != self.initial_hidden
            || self.posix_mode_draft != self.initial_posix_mode
            || (self.entry.kind.is_dir_like() && self.posix_recursive_draft)
            || self.ntfs_acl_draft != self.ntfs_acl_initial
    }

    pub fn revert_drafts(&mut self) {
        self.draft_name = self.entry.name.to_string();
        self.readonly_draft = self.initial_readonly;
        self.hidden_draft = self.initial_hidden;
        self.posix_mode_draft = self.initial_posix_mode;
        self.posix_octal_draft = self
            .initial_posix_mode
            .map(|m| format!("{:04o}", m & 0o7777))
            .unwrap_or_default();
        self.posix_recursive_draft = false;
        self.ntfs_acl_draft = self.ntfs_acl_initial.clone();
        self.ntfs_edit_mode = false;
        self.ntfs_add_input = None;
        if let Some(acl) = &self.ntfs_acl_draft
            && self
                .ntfs_selected_sid
                .as_deref()
                .is_none_or(|sid| !acl.principals.iter().any(|p| p.sid == sid))
        {
            self.ntfs_selected_sid = acl.principals.first().map(|p| p.sid.clone());
        }
    }
}

/// Operação pendente que exige verificação prévia de bloqueio por outro programa/serviço.
#[derive(Debug, Clone)]
pub enum PendingLockCheckedOp {
    Delete {
        paths: Vec<PathBuf>,
        permanent: bool,
        in_vault: bool,
    },
    Rename {
        src: PathBuf,
        dst: PathBuf,
    },
    Move {
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
        policy: ConflictPolicy,
    },
}

impl PendingLockCheckedOp {
    #[must_use]
    pub fn kind(&self) -> LockBlockedOperation {
        match self {
            Self::Delete { permanent, .. } => LockBlockedOperation::Delete {
                permanent: *permanent,
            },
            Self::Rename { .. } => LockBlockedOperation::Rename,
            Self::Move { .. } => LockBlockedOperation::Move,
        }
    }

    #[must_use]
    pub fn target_paths(&self) -> Vec<PathBuf> {
        match self {
            Self::Delete { paths, .. } => paths.clone(),
            Self::Rename { src, .. } => vec![src.clone()],
            Self::Move { sources, .. } => sources.clone(),
        }
    }

    #[must_use]
    pub fn without_locked(&self, report: &FileLockReport) -> Option<Self> {
        match self {
            Self::Delete {
                paths,
                permanent,
                in_vault,
            } => {
                let remaining = report.unlocked_paths(paths);
                if remaining.is_empty() {
                    None
                } else {
                    Some(Self::Delete {
                        paths: remaining,
                        permanent: *permanent,
                        in_vault: *in_vault,
                    })
                }
            }
            Self::Move {
                sources,
                dest_dir,
                policy,
            } => {
                let remaining = report.unlocked_paths(sources);
                if remaining.is_empty() {
                    None
                } else {
                    Some(Self::Move {
                        sources: remaining,
                        dest_dir: dest_dir.clone(),
                        policy: *policy,
                    })
                }
            }
            Self::Rename { .. } => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ActiveDialog {
    CreateItem {
        is_dir: bool,
        name: String,
        error: Option<String>,
    },
    Rename {
        src: PathBuf,
        name: String,
        error: Option<String>,
    },
    ConfirmDelete {
        paths: Vec<PathBuf>,
        permanent: bool,
        in_vault: bool,
    },
    ConfirmEmptyTrash,
    Conflict {
        mode: CopyMode,
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
        conflicts: usize,
    },
    FileInUse {
        op: PendingLockCheckedOp,
        report: FileLockReport,
        rechecking: bool,
    },
}

pub const MAX_UNDO_HISTORY: usize = 32;

/// Ação reversível registrada na pilha de Desfazer (`Ctrl+Z`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoAction {
    Trash { paths: Vec<PathBuf> },
    Rename { from: PathBuf, to: PathBuf },
    BulkRename { pairs: Vec<(PathBuf, PathBuf)> },
}

/// Identifica o painel esquerdo ou direito no modo de tela dividida (Dual Pane).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitPane {
    Left,
    Right,
}

/// Estado do painel secundário (direito) no modo de tela dividida.
#[derive(Debug, Clone)]
pub struct SplitViewState {
    pub right_tab: TabState,
    pub active_pane: SplitPane,
    /// Proporção de largura do painel esquerdo (`0.25..=0.75`).
    pub ratio: f32,
    pub divider_hovered: bool,
    pub resizing: Option<(f32, f32)>,
    pub right_scroll_y: f32,
    pub right_viewport_height: f32,
    pub right_viewport_width: Option<f32>,
}

/// Estado de arraste interno (drag & drop entre painéis ou sobre subpastas).
#[derive(Debug, Clone)]
pub struct InternalEntryDrag {
    pub paths: Vec<PathBuf>,
    pub primary_label: String,
}

pub fn canvas_scroll_id() -> Id {
    Id::new("fm_canvas_scroll")
}

pub fn secondary_canvas_scroll_id() -> Id {
    Id::new("fm_canvas_scroll_secondary")
}

pub fn pane_scroll_id(pane: SplitPane) -> Id {
    match pane {
        SplitPane::Left => canvas_scroll_id(),
        SplitPane::Right => secondary_canvas_scroll_id(),
    }
}

pub fn entry_mtime_nanos(modified_at: Option<std::time::SystemTime>) -> u128 {
    modified_at
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn thumbnail_key_for_entry(entry: &FileEntry) -> ThumbnailKey {
    ThumbnailKey {
        path: entry.path.clone(),
        size_bytes: entry.size_bytes,
        modified_nanos: entry_mtime_nanos(entry.modified_at),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTarget {
    Home,
    Recent,
    TelegramDrive,
    P2pShare,
    Desktop,
    Documents,
    Downloads,
    Music,
    Pictures,
    Videos,
    PublicDir,
    Templates,
    Trash,
}

impl SidebarTarget {
    pub fn resolve_path(self, places: &UserPlaces) -> Option<PathBuf> {
        match self {
            Self::Home => Some(places.home.clone()),
            Self::Recent => Some(PathBuf::from(fm_core::VIRTUAL_RECENT_PATH)),
            Self::TelegramDrive => Some(PathBuf::from(fm_core::VIRTUAL_TELEGRAM_DRIVE_PATH)),
            Self::P2pShare => Some(PathBuf::from(fm_core::VIRTUAL_P2P_LAN_PATH)),
            Self::Desktop => places.desktop.clone(),
            Self::Documents => places.documents.clone(),
            Self::Downloads => places.downloads.clone(),
            Self::Music => places.music.clone(),
            Self::Pictures => places.pictures.clone(),
            Self::Videos => places.videos.clone(),
            Self::PublicDir => places.public_dir.clone(),
            Self::Templates => places.templates.clone(),
            Self::Trash => places.trash.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    TabNew,
    TabSelect(TabId),
    TabNext(bool),
    TabStripScrolled(mouse::ScrollDelta),
    TabStripScrollReset,
    ActionToolbarScrolled(mouse::ScrollDelta),
    BreadcrumbScrolled(mouse::ScrollDelta),
    TabClose(TabId),
    OpenInNewTab(PathBuf),
    OpenManyInNewTabs(Vec<PathBuf>),
    NavigateTo(PathBuf),
    NavigateBack,
    NavigateForward,
    NavigateUp,
    RefreshActiveTab,
    SelectSidebar(SidebarTarget),
    ToggleSidebarHomeExpanded,
    HomeSubdirsLoaded(Vec<PathBuf>),
    SelectDrive(PathBuf),
    RefreshDrives,
    MountAndOpenDrive(PathBuf),
    DriveMounted {
        device_path: PathBuf,
        result: Result<PathBuf, FsError>,
    },
    MountDiskImage(PathBuf),
    DiskImageMounted {
        image_path: PathBuf,
        result: Result<PathBuf, FsError>,
    },
    SetAsWallpaper(PathBuf),
    WallpaperApplied(Result<(), FsError>),
    UnmountDrive {
        device_path: Option<PathBuf>,
        mount_path: Option<PathBuf>,
        label: String,
    },
    DriveUnmounted {
        mount_path: Option<PathBuf>,
        label: String,
        result: Result<(), FsError>,
    },
    EjectDrive {
        device_path: Option<PathBuf>,
        mount_path: Option<PathBuf>,
        label: String,
    },
    DriveEjected {
        mount_path: Option<PathBuf>,
        label: String,
        result: Result<(), FsError>,
    },
    OpenDriveContextMenu {
        label: String,
        mount_path: PathBuf,
        device_path: Option<PathBuf>,
        is_mounted: bool,
        can_unmount: bool,
        is_ejectable: bool,
        is_disk_image: bool,
    },
    SelectEntry {
        pane: SplitPane,
        index: usize,
        modifiers: SelectionModifiers,
    },
    ClearSelection(SplitPane),
    MarqueeSelect {
        pane: SplitPane,
        rect: views::virtualized::ContentRect,
        anchor_x: f32,
        anchor_y: f32,
        current_x: f32,
        cursor_local_y: f32,
        viewport_width: f32,
        additive: bool,
        is_initial: bool,
        auto_scroll_delta: f32,
    },
    MarqueeAutoScrollTick,
    MarqueeFinished(SplitPane),
    SelectAll,
    ActivateEntry(usize),
    SetViewMode(ViewMode),
    ToggleSplitView,
    CloseSplitPane(SplitPane),
    FocusSplitPane(SplitPane),
    SplitNavigateBack(SplitPane),
    SplitNavigateForward(SplitPane),
    SplitNavigateUp(SplitPane),
    StartSplitResize,
    SplitDividerHovered(bool),
    ResetSplitRatio,
    StartEntryDrag {
        pane: SplitPane,
        index: usize,
    },
    PanePointerEnter(SplitPane),
    PanePointerExit(SplitPane),
    DragHoverFolderEnter {
        pane: SplitPane,
        path: PathBuf,
    },
    DragHoverFolderExit(PathBuf),
    DragHoverSidebarEnter(PathBuf),
    DragHoverSidebarExit(PathBuf),
    DragHoverTabEnter(TabId, PathBuf),
    DragHoverTabExit(TabId),
    SortByField {
        pane: SplitPane,
        field: SortField,
    },
    SetSortField(SortField),
    SetSortDirection(SortDirection),
    ToggleSortPopover,
    ToggleHidden,
    FilterChanged(String),
    FilterSearchSubmit,
    TogglePathEdit,
    PathDraftChanged(String),
    PathAutocompleteLoaded {
        base_draft: String,
        parent: PathBuf,
        prefix: String,
        dir_names: Vec<String>,
    },
    CommitPathDraft,
    ToggleTheme,
    SetTheme(ThemePreset),
    UseSystemTheme,
    SetDarkStyle(DarkStylePreset),
    SetAccentColor(AccentColorPreset),
    SetSurfaceTint(SurfaceTintPreset),
    SetUiFont(UiFontPreset),
    SetUiScale(f32),
    SetListDensity(ListDensity),
    SetIconThemeMode(IconThemeMode),
    CanvasWallpaperDraftChanged(String),
    ApplyCanvasWallpaper(Option<PathBuf>),
    ClearCanvasWallpaper,
    UseSelectedImageAsWallpaper,
    CanvasWallpaperLoaded(Option<PathBuf>, Option<image::Handle>),
    SetCanvasWallpaperScrim(f32),
    ResetLayout,
    ResetAppearance,
    EnterLayoutEditMode,
    ConfirmLayoutEdit,
    CancelLayoutEdit,
    ResetLayoutEditDraft,
    LayoutToggleFooter,
    LayoutDragStart(views::layout_editor::LayoutDragState),
    LayoutDropTargetEnter(views::layout_editor::LayoutDropTarget),
    LayoutDropTargetExit(views::layout_editor::LayoutDropTarget),
    ToggleViewPopover,
    SetGridCardWidthSlider(f32),
    ToggleShowFileExtensions,
    SystemThemeDetected(iced::theme::Mode),
    OpenLanguageMenu,
    SetLanguage(Language),
    UseSystemLanguage,
    ToggleSidebar,
    ToggleInspector,
    ToggleHeroCard,
    ToggleQuickLook,
    CloseQuickLook,
    MinimizeQuickLook,
    RestoreQuickLook,
    StartDragQuickLook,
    StartResizeQuickLook,
    QuickLookAudioLoaded {
        request_id: u64,
        path: PathBuf,
        result: Result<Arc<fm_preview::AudioPreviewPlayer>, String>,
    },
    QuickLookAudioTogglePlayPause,
    QuickLookAudioSeek(f32),
    QuickLookAudioPrevTrack,
    QuickLookAudioNextTrack,
    QuickLookAudioTick,
    QuickLookVideoLoaded {
        request_id: u64,
        path: PathBuf,
        result: Result<Arc<fm_preview::VideoPreviewPlayer>, fm_preview::VideoPreviewError>,
    },
    QuickLookVideoTogglePlayPause,
    QuickLookVideoToggleMute,
    QuickLookVideoSeek(f32),
    QuickLookVideoPrevClip,
    QuickLookVideoNextClip,
    QuickLookVideoTick,
    CanvasScrolled {
        pane: SplitPane,
        offset_y: f32,
        viewport_height: f32,
        viewport_width: f32,
    },
    DrivesLoaded(Result<Vec<DriveInfo>, FsError>),
    DirectoryLoaded {
        tab_id: TabId,
        request_id: u64,
        result: Result<DirectorySnapshot, FsError>,
        volume_space: Option<VolumeSpace>,
    },
    TextPreviewLoaded {
        request_id: u64,
        path: PathBuf,
        data: Option<fm_preview::TextPreviewData>,
        read_only_file: bool,
    },
    QuickLookTextSave,
    QuickLookTextSaved {
        request_id: u64,
        path: PathBuf,
        saved_editor_text: String,
        result: Result<(), String>,
    },
    QuickLookTextDiscard,
    QuickLookTextStep(isize),
    QuickLookTextConfirmPending {
        save: bool,
    },
    QuickLookTextCancelPending,
    QuickLookImageLoaded {
        request_id: u64,
        path: PathBuf,
        decoded: Option<fm_preview::QuickLookImageDecoded>,
    },
    QuickLookImageZoom(f32),
    QuickLookImageWheelZoom(mouse::ScrollDelta),
    QuickLookImagePan {
        dx: f32,
        dy: f32,
    },
    QuickLookImageStep(isize),
    QuickLookImageJump(usize),
    QuickLookPdfLoaded {
        request_id: u64,
        path: PathBuf,
        bytes: Option<Arc<Vec<u8>>>,
        result: Result<fm_preview::PdfRenderedPage, fm_preview::PdfPreviewError>,
    },
    QuickLookPdfStepPage(isize),
    QuickLookPdfZoom(f32),
    QuickLookPdfWheelZoom(mouse::ScrollDelta),
    QuickLookPdfPan {
        dx: f32,
        dy: f32,
    },
    QuickLookOpenExternal,
    QuickLookEditorAction(text_editor::Action),
    DirectoryChangedOnDisk {
        watched_root: PathBuf,
        has_visible_change: bool,
    },
    GitBranchReady {
        tab_id: TabId,
        request_id: u64,
        branch: Option<CompactString>,
    },
    ChildCountsReady {
        tab_id: TabId,
        request_id: u64,
        counts: Vec<(PathBuf, u32)>,
    },
    FolderSizeReady {
        tab_id: TabId,
        request_id: u64,
        size: Option<RecursiveSize>,
    },
    MimeDetected {
        request_id: u64,
        path: PathBuf,
        mime: Option<CompactString>,
    },
    Sha256Computed {
        request_id: u64,
        path: PathBuf,
        sha: Option<(CompactString, CompactString)>,
    },
    GitStatusDetected {
        request_id: u64,
        path: PathBuf,
        status: Option<CompactString>,
    },
    DiskCacheReady(Option<Arc<DiskThumbnailCache>>),
    OpenCreateVaultModal,
    OpenEncryptFolderVaultModal(PathBuf),
    OpenChangeVaultPasswordModal(PathBuf),
    OpenExportVaultKeyModal(PathBuf),
    OpenRecoverVaultKeyModal(PathBuf),
    VaultModal(VaultModalMsg),
    VaultKeyExported(Result<fm_core::VaultKeyBackup, FsError>),
    VaultKeyFileSaved(Result<PathBuf, FsError>),
    VaultKeyFileLoaded(Result<fm_core::VaultKeyBackup, FsError>),
    VaultModalFinished {
        vault_root: PathBuf,
        result: Result<(), FsError>,
    },
    VaultUnlockDraftChanged {
        vault_root: PathBuf,
        value: String,
    },
    VaultUnlockToggleShowPw,
    VaultUnlockSelectAutoLock(VaultAutoLock),
    VaultUnlockSubmit(PathBuf),
    VaultUnlockFinished {
        vault_root: PathBuf,
        result: Result<(), FsError>,
    },
    LockVault(PathBuf),
    LockAllVaults,
    VaultAutoLockTick,
    OpenTerminal,
    TerminalOpened(Result<(), FsError>),
    OpenAsRoot(PathBuf),
    OpenAsRootFinished(Result<(), FsError>),
    ToggleBreadcrumbMenu(PathBuf),
    CloseBreadcrumbMenu,
    BreadcrumbMenuLoaded {
        path: PathBuf,
        folders: Vec<FileEntry>,
    },
    ResolveConflict(ConflictPolicy),
    OpenDeepSearch,
    OpenDeepSearchIn(PathBuf),
    MinimizeDeepSearch,
    RestoreDeepSearch,
    CloseDeepSearch,
    OpenCommandPalette,
    CloseCommandPalette,
    CommandPaletteQueryChanged(String),
    CommandPaletteMoveSelection(isize),
    CommandPaletteExecuteSelected,
    CommandPaletteExecute(&'static str),
    FocusQuickFilter,
    ClearTabFilters,
    OpenQuickJump,
    CloseQuickJump,
    QuickJumpQueryChanged(String),
    QuickJumpMoveSelection(isize),
    QuickJumpResults {
        request_id: u64,
        items: Vec<QuickJumpDirHit>,
    },
    QuickJumpOpenSelected {
        new_tab: bool,
    },
    QuickJumpOpenPath {
        path: PathBuf,
        new_tab: bool,
    },
    DirectoryNotesLoaded {
        notes: HashMap<PathBuf, FileAnnotation>,
    },
    NoteEditorAction(text_editor::Action),
    NoteTagDraftChanged(String),
    NoteTagSelectColor(TagColor),
    NoteAddTag,
    NoteRemoveTag(usize),
    NoteSaveDebounced {
        path: PathBuf,
        seq: u64,
    },
    NoteSaved {
        path: PathBuf,
        seq: u64,
    },
    ToggleNotesStorageMode,
    OpenNoteEditorForPath(PathBuf),
    DeepSearchQueryChanged(String),
    DeepSearchContentQueryChanged(String),
    DeepSearchToggleNameRegex,
    DeepSearchToggleContentCase,
    DeepSearchToggleContentRegex,
    DeepSearchToggleIncludeHidden,
    DeepSearchSetSizeFilter(SizeFilter),
    DeepSearchSetDateFilter(DateFilter),
    DeepSearchSetTypeFilter(FileTypeFilter),
    DeepSearchSpinnerTick,
    DeepSearchResults {
        request_id: u64,
        results: Vec<SearchHit>,
    },
    OpenSearchHit(PathBuf),
    ThumbnailReady {
        key: ThumbnailKey,
        rgba: Option<Arc<ThumbnailRgba>>,
    },
    OpenCreateDialog(bool),
    OpenRenameDialog,
    RequestDelete(bool),
    CloseDialog,
    DialogSetCreateIsDir(bool),
    DialogInputChanged(String),
    SubmitDialog,
    CopySelected,
    CutSelected,
    PasteClipboard,
    SystemClipboardPasteRead(Option<String>),
    SystemClipboardPathsResolved {
        mode: CopyMode,
        paths: Vec<PathBuf>,
    },
    CancelTransfer,
    TransferProgress(JobProgress),
    DeleteJobProgress(DeleteProgress),
    DeleteAnimTick,
    CancelActiveDelete,
    DismissDeviceSyncNotice(u64),
    DismissStatusNotice,
    FileOpFinished {
        result: Result<(), FsError>,
        select_after: Option<PathBuf>,
    },
    RenameOpFinished {
        from: PathBuf,
        to: PathBuf,
        result: Result<(), FsError>,
    },
    FileLockCheckFinished {
        op: PendingLockCheckedOp,
        report: FileLockReport,
        force_modal_on_empty: bool,
    },
    RetryLockedOp,
    SkipLockedOp,
    UndoLastAction,
    UndoTrashFinished {
        paths: Vec<PathBuf>,
        result: Result<usize, FsError>,
    },
    UndoRenameFinished {
        restored_path: PathBuf,
        result: Result<(), FsError>,
    },
    ToggleFavoriteActive,
    RemoveFavorite(PathBuf),
    OpenSidebarContextMenu {
        path: PathBuf,
        is_favorite: bool,
    },
    OpenPreferences,
    OpenAbout,
    SelectPreferencesTab(PreferencesTab),
    OpenPreferencesContextMenu,
    ClosePreferences,
    SetDefaultViewMode(ViewMode),
    ToggleGridGroupFolders,
    ToggleGridCenterItems,
    SetGridCenterItems(bool),
    ToggleSystemIcons,
    SystemIconReady {
        generation: u64,
        key: SystemIconKey,
        bucket: SystemIconBucket,
        rgba: Option<Arc<ThumbnailRgba>>,
        cancelled: bool,
    },
    ToggleDirsFirst,
    ToggleWindowDecorations,
    RequestEmptyTrash,
    RestoreFromTrash,
    TrashActionFinished {
        notice: String,
        clear_trash_undo: bool,
        result: Result<(), FsError>,
    },
    ConfigSaved(Option<String>),
    OpenDefaultFinished(Result<(), FsError>),
    OpenProperties(PathBuf),
    OpenWithDialog(PathBuf),
    PropertiesEntryStatLoaded {
        result: Result<FileEntry, FsError>,
        tab: PropertiesTab,
    },
    PropertiesFolderSizeReady {
        window_id: window::Id,
        request_id: u64,
        size: Option<RecursiveSize>,
    },
    PropertiesVolumeSpaceReady {
        window_id: window::Id,
        request_id: u64,
        space: Option<VolumeSpace>,
    },
    PropertiesExtraInfoReady {
        window_id: window::Id,
        path: PathBuf,
        extra: EntryExtraInfo,
    },
    PropertiesTelemetryReady {
        window_id: window::Id,
        path: PathBuf,
        mime: Option<CompactString>,
        sha: Option<(CompactString, CompactString)>,
        git_status: Option<CompactString>,
    },
    PropertiesSelectTab(window::Id, PropertiesTab),
    PropertiesNameChanged(window::Id, String),
    PropertiesToggleReadonly(window::Id),
    PropertiesToggleHidden(window::Id),
    PropertiesTogglePosixBit(window::Id, u32),
    PropertiesSetPosixMode(window::Id, u32),
    PropertiesPosixOctalChanged(window::Id, String),
    PropertiesTogglePosixRecursive(window::Id),
    PropertiesToggleExecutable(window::Id),
    PropertiesCancel(window::Id),
    PropertiesNtfsAclLoaded {
        window_id: window::Id,
        path: PathBuf,
        result: Result<Option<fm_core::NtfsSecurityInfo>, FsError>,
    },
    PropertiesNtfsSelectPrincipal(window::Id, String),
    PropertiesNtfsToggleEditMode(window::Id),
    PropertiesNtfsToggleBit {
        window_id: window::Id,
        is_allow: bool,
        kind: fm_core::NtfsPermissionKind,
    },
    PropertiesNtfsToggleInheritance(window::Id),
    PropertiesNtfsOpenAddPrincipal(window::Id),
    PropertiesNtfsAddInputChanged(window::Id, String),
    PropertiesNtfsSubmitAddPrincipal(window::Id),
    PropertiesNtfsAccountResolved {
        window_id: window::Id,
        result: Result<fm_core::NtfsPrincipalAcl, FsError>,
    },
    PropertiesNtfsRemovePrincipal(window::Id),
    ToggleEntryExecutable {
        path: PathBuf,
        next_mode: u32,
    },
    EntryExecutableToggled {
        path: PathBuf,
        result: Result<FileEntry, FsError>,
    },
    PropertiesApply {
        window_id: window::Id,
        close_after: bool,
    },
    PropertiesApplied {
        window_id: window::Id,
        original_path: PathBuf,
        close_after: bool,
        result: Result<(FileEntry, EntryExtraInfo), FsError>,
    },
    PropertiesOpenDefault(PathBuf),
    PropertiesOpenWithLoaded {
        window_id: window::Id,
        path: PathBuf,
        result: Result<OpenWithCatalog, FsError>,
    },
    OpenWithIconsBatchLoaded(Vec<(String, Option<image::Handle>)>),
    OpenWithSelectApp(window::Id, String),
    OpenWithCustomCommandChanged(window::Id, String),
    OpenWithAddCustom(window::Id),
    OpenWithSetDefault(window::Id),
    OpenWithResetDefault(window::Id),
    OpenWithSystemSyncFinished(Result<(), FsError>),
    OpenWithOpenNow(window::Id),
    OpenWithToggleExecPicker(window::Id),
    OpenWithExecPickerNavigate(window::Id, PathBuf),
    OpenWithExecPickerLoaded {
        window_id: window::Id,
        dir: PathBuf,
        result: Result<DirectorySnapshot, FsError>,
    },
    OpenWithExecPickerPick(window::Id, PathBuf),
    OpenWithExecPickerClose(window::Id),
    FocusPropertiesWindow(window::Id),
    DragPropertiesWindow(window::Id),
    ClosePropertiesWindow(window::Id),
    OpenBulkRenameDialog,
    BulkRename(BulkRenameMsg),
    UndoLastBulkRename,
    UndoBulkRenameFinished(Result<usize, FsError>),
    Archive(ArchiveUiMsg),
    DuplicateFinder(DuplicateFinderMsg),
    DiskAnalyzer(DiskAnalyzerMsg),
    Telegram(TelegramDriveMsg),
    P2p(P2pShareMsg),
    SendSelectionToP2p,
    OpenNewMenu,
    OpenFilterMenu,
    SetExtensionFilter(Option<CompactString>),
    FilterExtDraftChanged(String),
    SubmitFilterExtDraft,
    OpenEntryContextMenu {
        pane: SplitPane,
        index: usize,
    },
    OpenCanvasContextMenu(SplitPane),
    OpenTelegramEntryContextMenu(String),
    OpenTelegramBackgroundContextMenu,
    CloseContextMenu,
    OpenTextInputContextMenu {
        window_id: window::Id,
        target: TextInputTarget,
        position: Point,
        selection: Option<(usize, usize)>,
        cursor_index: usize,
    },
    CloseTextInputContextMenu,
    TextInputContextCut,
    TextInputContextCopy,
    TextInputContextPaste,
    TextInputContextPasteRead {
        target: TextInputTarget,
        selection: Option<(usize, usize)>,
        cursor_index: usize,
        text: Option<String>,
    },
    TextInputContextSelectAll,
    ContextMenuSetSendToOpen(bool),
    CreateShortcutInDir {
        dest_dir: Option<PathBuf>,
        fallback_target: PathBuf,
    },
    ShortcutsCreated {
        dest_dir: PathBuf,
        result: Result<Vec<PathBuf>, FsError>,
    },
    CopyPath(PathBuf),
    CopyText(String, String),
    StartColumnResize(usize),
    StartSidebarResize,
    StartInspectorResize,
    StartPropertiesResize(window::Id),
    SidebarDividerHovered(bool),
    ResetSidebarWidth,
    InspectorDividerHovered(bool),
    ResetInspectorWidth,
    StartContextMenuResize {
        initial_width: f32,
        from_left_edge: bool,
    },
    ContextMenuDividerHovered(bool),
    ResetContextMenuWidth,
    EndColumnResize(window::Id),
    StepGridCardWidth(f32),
    ResetGridCardWidth,
    CtrlWheelZoom(mouse::ScrollDelta),
    FlushZoomConfig(u64),
    CursorMoved {
        window_id: window::Id,
        position: Point,
    },
    WindowResized {
        window_id: window::Id,
        size: Size,
    },
    MonitorSizeReady(Option<Size>),
    WindowClosed(window::Id),
    FileDropped {
        window_id: window::Id,
        path: PathBuf,
    },
    FlushDroppedFiles(u64),
    WindowMinimize,
    WindowToggleMaximize,
    WindowDrag,
    WindowDragResize(window::Direction),
    WindowShowSystemMenu,
    WindowClose,
    ModifiersChanged(keyboard::Modifiers),
    WindowUnfocused(window::Id),
    GlobalKeyPressed {
        window_id: window::Id,
        key: keyboard::Key,
        modifiers: keyboard::Modifiers,
    },
    MetaCacheReady(Option<Arc<DiskMetadataCache>>),
    CheckForUpdates {
        manual: bool,
    },
    UpdateCheckFinished {
        manual: bool,
        result: Result<Option<UpdateInfo>, String>,
    },
    OpenUpdateReleasePage(String),
    DismissUpdateSession,
    DismissUpdateVersion(String),
    ToggleAutoCheckUpdates,
    ToggleStartupLocation,
    ToggleRecentFiles,
    ClearRecentFiles,
    RemoveFromRecent(PathBuf),
    OpenEntryParentLocation(PathBuf),
    OpenShortcutTargetLocation(PathBuf),
    ShortcutTargetResolved(Result<PathBuf, FsError>),
}

#[derive(Debug, Clone, Copy)]
pub struct MarqueeAutoScrollState {
    pub pane: SplitPane,
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub current_x: f32,
    pub cursor_local_y: f32,
    pub viewport_width: f32,
    pub additive: bool,
    pub delta_y: f32,
}

/// Motivo pelo qual um arquivo de texto aberto no QuickLook permanece somente leitura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickLookTextReadOnly {
    Vault,
    Archive,
    Virtual,
    Truncated,
    NonUtf8,
    ReadOnlyFile,
}

/// Ação adiada enquanto o usuário decide se salva ou descarta alterações no QuickLook de texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickLookPendingAction {
    Close,
    Step(isize),
    OpenExternal,
}

/// Estado transitório de edição/navegação de texto no QuickLook (`Space`).
#[derive(Debug, Clone)]
pub struct QuickLookTextState {
    pub path: PathBuf,
    pub title: String,
    pub original_editor_text: String,
    pub had_crlf: bool,
    pub had_trailing_newline: bool,
    pub dirty: bool,
    pub saving: bool,
    pub saved_feedback: bool,
    pub loading: bool,
    pub is_binary: bool,
    pub read_only_reason: Option<QuickLookTextReadOnly>,
    pub save_error: Option<String>,
    pub pending_action: Option<QuickLookPendingAction>,
    pub playlist: Vec<(PathBuf, String)>,
    pub current_index: usize,
}

/// Estado transitório de visualização de imagem com zoom, mãozinha e carrossel no QuickLook (`Space`).
#[derive(Debug, Clone)]
pub struct QuickLookImageState {
    pub path: PathBuf,
    pub title: String,
    pub natural_width: u32,
    pub natural_height: u32,
    pub aspect: f32,
    pub zoom_scale: f32,
    pub loading: bool,
    pub error: bool,
    pub playlist: Vec<(PathBuf, String)>,
    pub current_index: usize,
}

/// Estado ativo de uma operação de exclusão (`Shift+Delete`, Lixeira ou Esvaziar Lixeira)
/// exibido no banner do canvas e na pill do rodapé enquanto o worker trabalha em background.
#[derive(Debug, Clone)]
pub struct ActiveDeleteState {
    pub progress: DeleteProgress,
    pub targets: Vec<PathBuf>,
    pub permanent: bool,
    pub in_vault: bool,
    pub started_at: Instant,
    pub anim_phase: f32,
    pub cancelling: bool,
}

impl ActiveDeleteState {
    /// Evita piscar o banner em exclusões instantâneas (< 150 ms) de arquivos individuais.
    #[must_use]
    pub fn should_display(&self) -> bool {
        self.started_at.elapsed() >= Duration::from_millis(150) || self.progress.items_done > 1
    }

    /// Tempo decorrido formatado de forma curta (`3s`, `1m 12s`).
    #[must_use]
    pub fn elapsed_label(&self) -> String {
        let secs = self.started_at.elapsed().as_secs();
        if secs < 60 {
            format!("{secs}s")
        } else {
            format!("{}m {:02}s", secs / 60, secs % 60)
        }
    }
}

/// Estado transitório de visualização de documento PDF no QuickLook / Inspetor.
#[derive(Debug, Clone)]
pub struct QuickLookPdfState {
    pub path: PathBuf,
    pub bytes: Option<Arc<Vec<u8>>>,
    pub current_page: usize,
    pub rendered_page: Option<usize>,
    pub total_pages: usize,
    pub zoom_scale: f32,
    pub page_aspect: f32,
    pub loading: bool,
    pub error: Option<fm_preview::PdfPreviewError>,
}

/// Dimensões mínimas para redimensionamento de qualquer janela QuickLook flutuante.
pub const QUICKLOOK_MIN_W: f32 = 380.0;
pub const QUICKLOOK_MIN_H: f32 = 260.0;

/// Estado transitório do player de vídeo no QuickLook (`Space`), compartilhando a UI do player de áudio.
#[derive(Debug)]
pub struct QuickLookVideoState {
    pub path: PathBuf,
    pub title: String,
    pub playlist: Vec<(PathBuf, String)>,
    pub current_index: usize,
    pub player: Option<Arc<fm_preview::VideoPreviewPlayer>>,
    pub frame_handle: Option<image::Handle>,
    pub last_frame_seq: u64,
    pub position_secs: f32,
    pub duration_secs: f32,
    pub is_playing: bool,
    pub is_muted: bool,
    pub width: u32,
    pub height: u32,
    pub format_label: &'static str,
    pub loading: bool,
    pub error: Option<fm_preview::VideoPreviewError>,
}

/// Estado transitório do mini player de áudio no QuickLook (`Space`).
#[derive(Debug)]
pub struct QuickLookAudioState {
    pub path: PathBuf,
    pub title: String,
    pub playlist: Vec<(PathBuf, String)>,
    pub current_index: usize,
    pub player: Option<Arc<fm_preview::AudioPreviewPlayer>>,
    pub position_secs: f32,
    pub duration_secs: f32,
    pub is_playing: bool,
    pub sample_rate: u32,
    pub channels: u16,
    pub format_label: &'static str,
    pub loading: bool,
    pub error: Option<String>,
}

pub struct App {
    pub vfs: Arc<LocalFs>,
    pub places: UserPlaces,
    pub config: AppConfig,
    pub notes_store: Arc<NotesStore>,
    pub directory_notes: HashMap<PathBuf, FileAnnotation>,
    pub note_editor_content: text_editor::Content,
    pub note_editor_path: Option<PathBuf>,
    pub note_tag_draft: String,
    pub note_tag_color: TagColor,
    pub note_save_seq: u64,
    pub note_saving: bool,
    pub tabs: Vec<TabState>,
    pub active_tab: TabId,
    pub next_tab_id: u64,
    pub next_request_id: u64,
    pub tab_cancels: HashMap<TabId, CancellationToken>,
    pub preview_cancel: Option<CancellationToken>,
    pub preview_request_id: u64,
    pub selection_telemetry_cancel: Option<CancellationToken>,
    pub selection_telemetry_request_id: u64,
    pub table_col_weights: [f32; 5],
    pub resizing_col: Option<(usize, f32, [f32; 5])>,
    pub resizing_sidebar: Option<(f32, f32)>,
    pub sidebar_divider_hovered: bool,
    pub resizing_inspector: Option<(f32, f32)>,
    pub inspector_divider_hovered: bool,
    pub resizing_context_menu: Option<(f32, f32, bool)>,
    pub context_menu_divider_hovered: bool,
    pub properties_z_order: Vec<window::Id>,
    pub resizing_properties_modal: Option<(window::Id, Point, f32, f32, f32, f32)>,
    pub dragging_properties_modal: Option<(window::Id, Point, f32, f32)>,
    pub deep_search_open: bool,
    pub deep_search_minimized: bool,
    pub deep_search_root_override: Option<PathBuf>,
    pub deep_search_query: String,
    pub deep_search_name_regex: bool,
    pub deep_search_content_query: String,
    pub deep_search_content_case_sensitive: bool,
    pub deep_search_content_regex: bool,
    pub deep_search_size_filter: SizeFilter,
    pub deep_search_date_filter: DateFilter,
    pub deep_search_type_filter: FileTypeFilter,
    pub deep_search_include_hidden: bool,
    pub deep_search_loading: bool,
    pub deep_search_spinner_phase: f32,
    pub deep_search_results: Vec<SearchHit>,
    pub deep_search_request_id: u64,
    pub deep_search_cancel: Option<CancellationToken>,
    pub command_palette_open: bool,
    pub command_palette_query: String,
    pub command_palette_selected: usize,
    pub command_palette_recent: Vec<&'static str>,
    pub quick_jump_open: bool,
    pub quick_jump_query: String,
    pub quick_jump_selected: usize,
    pub quick_jump_items: Vec<crate::quick_jump::QuickJumpItem>,
    pub quick_jump_request_id: u64,
    pub quick_jump_cancel: Option<CancellationToken>,
    pub quick_jump_recent: Vec<PathBuf>,
    pub active_dialog: Option<ActiveDialog>,
    pub bulk_rename_modal: Option<BulkRenameModalState>,
    pub last_bulk_rename_undo: Option<Vec<(PathBuf, PathBuf)>>,
    pub undo_stack: Vec<UndoAction>,
    pub compress_modal: Option<CompressModalState>,
    pub archive_password_modal: Option<ArchivePasswordModalState>,
    pub tab_locked_vaults: HashMap<TabId, PathBuf>,
    pub vault_modal: Option<VaultModalState>,
    pub vault_unlock_drafts: HashMap<PathBuf, String>,
    pub vault_unlock_show_pw: bool,
    pub vault_unlock_autolock: VaultAutoLock,
    pub vault_unlock_error: Option<PathBuf>,
    pub vault_unlocked_summaries: Vec<UnlockedVaultSummary>,
    pub vault_ram_thumb_keys: HashSet<ThumbnailKey>,
    pub archive_jobs: BTreeMap<u64, ArchiveJobRuntime>,
    pub duplicate_finder: Option<DuplicateFinderState>,
    pub disk_analyzer: Option<DiskAnalyzerState>,
    pub telegram_drive: TelegramDriveState,
    pub p2p_share: P2pShareState,
    pub prefs_open: bool,
    pub prefs_tab: PreferencesTab,
    pub clipboard: Option<ClipboardTransfer>,
    pub next_job_id: u64,
    pub active_transfer: Option<JobProgress>,
    pub active_transfer_dest: Option<PathBuf>,
    pub active_transfer_expected_paths: Vec<PathBuf>,
    pub transfer_cancel: Option<CancellationToken>,
    pub active_delete: Option<ActiveDeleteState>,
    pub delete_cancel: Option<CancellationToken>,
    pub device_sync_notice: Option<CompactString>,
    pub device_sync_seq: u64,
    pub pending_select_path: Option<PathBuf>,
    pub pending_select_paths: Vec<PathBuf>,
    pub pending_tab_select_paths: HashMap<TabId, Vec<PathBuf>>,
    pub pending_tab_scroll_to_focus: HashSet<TabId>,
    pub marquee_base_selection: HashSet<EntryId>,
    pub marquee_auto_scroll: Option<MarqueeAutoScrollState>,
    pub metadata_cache: Option<Arc<DiskMetadataCache>>,
    pub disk_thumbnail_cache: Option<Arc<DiskThumbnailCache>>,
    pub gpu_thumbnails: HashMap<ThumbnailKey, image::Handle>,
    pub gpu_thumbnails_order: VecDeque<ThumbnailKey>,
    pub in_flight_thumbs: HashSet<PathBuf>,
    pub gpu_system_icons: HashMap<(SystemIconKey, SystemIconBucket), image::Handle>,
    pub system_icon_misses: HashSet<(SystemIconKey, SystemIconBucket)>,
    pub in_flight_system_icons: HashSet<(SystemIconKey, SystemIconBucket)>,
    pub system_icon_generation: u64,
    pub open_with_icons: HashMap<String, image::Handle>,
    pub open_with_icons_in_flight: HashSet<String>,
    pub breadcrumb_menu: Option<(PathBuf, Vec<FileEntry>)>,
    pub breadcrumb_menu_cancel: Option<CancellationToken>,
    pub quicklook_editor: text_editor::Content,
    pub quicklook_extension: String,
    pub quicklook_image: Option<(PathBuf, image::Handle)>,
    pub quicklook_image_view: Option<QuickLookImageState>,
    pub quicklook_text: Option<QuickLookTextState>,
    pub quicklook_pdf: Option<QuickLookPdfState>,
    pub quicklook_audio: Option<QuickLookAudioState>,
    pub quicklook_video: Option<QuickLookVideoState>,
    pub quicklook_minimized: bool,
    pub quicklook_modal_size: Option<(f32, f32)>,
    pub quicklook_modal_offset: Option<(f32, f32)>,
    pub dragging_quicklook_modal: Option<(Point, f32, f32)>,
    pub resizing_quicklook_modal: Option<(Point, f32, f32, f32, f32)>,
    pub drives: Vec<DriveInfo>,
    pub home_subdirs: Vec<PathBuf>,
    pub sidebar_home_expanded: bool,
    pub is_elevated: bool,
    pub active_sidebar: Option<SidebarTarget>,
    pub path_editing: bool,
    pub path_draft: String,
    pub quicklook_open: bool,
    pub current_modifiers: keyboard::Modifiers,
    pub cursor_position: Point,
    pub window_size: Size,
    pub context_menu: Option<ContextMenuState>,
    pub text_input_menu: Option<TextInputMenuState>,
    pub filter_ext_draft: String,
    pub pending_dropped_paths: Vec<PathBuf>,
    pub drop_batch_id: u64,
    pub canvas_scroll_y: f32,
    pub canvas_viewport_height: f32,
    pub canvas_viewport_width: Option<f32>,
    pub main_window_id: window::Id,
    pub properties_windows: HashMap<window::Id, PropertiesWindowState>,
    pub next_properties_request_id: u64,
    pub status_notice: Option<String>,
    pub last_entry_click: Option<(TabId, PathBuf, Instant)>,
    pub last_watcher_reload: Option<(PathBuf, Instant)>,
    pub grid_zoom_dirty: bool,
    pub zoom_save_seq: u64,
    pub tab_scroll_accum: f32,
    pub split_view: Option<SplitViewState>,
    pub entry_drag: Option<InternalEntryDrag>,
    pub drag_hover_pane: Option<SplitPane>,
    pub drag_hover_folder: Option<(SplitPane, PathBuf)>,
    pub drag_hover_sidebar: Option<PathBuf>,
    pub drag_hover_tab: Option<(TabId, PathBuf)>,
    pub suppress_click_until: Option<Instant>,
    pub update_state: UpdateCheckState,
    pub update_banner_dismissed_session: bool,
    pub update_check_cancel: Option<CancellationToken>,
    pub lock_check_cancel: Option<CancellationToken>,
    pub canvas_wallpaper_handle: Option<image::Handle>,
    pub canvas_wallpaper_draft: String,
    pub layout_edit_draft: Option<UiLayoutConfig>,
    pub layout_drag: Option<views::layout_editor::LayoutDragState>,
    pub layout_drop_target: Option<views::layout_editor::LayoutDropTarget>,
}

impl App {
    pub fn boot() -> (Self, Task<Message>) {
        let vfs = Arc::new(LocalFs::new());
        let places = fm_fs::user_places();
        let mut config = fm_fs::load_config();
        if !config.language_customized {
            config.language = Language::detect_system();
        }
        vfs.sync_recent_files(config.show_recent_files, config.recent_files.clone());

        let cli_initial = std::env::args_os()
            .nth(1)
            .and_then(|arg| resolve_cli_initial_dir(&arg));
        let session_plan = resolve_startup_session(cli_initial, &config, &places.home);

        let mut tabs = Vec::with_capacity(session_plan.tabs.len());
        let mut tab_cancels = HashMap::new();
        let mut startup_loads = Vec::with_capacity(session_plan.tabs.len() + 1);
        let mut next_tab_num = 1u64;
        let mut next_req_num = 1u64;

        for path in session_plan.tabs {
            let tid = TabId(next_tab_num);
            let rid = next_req_num;
            next_tab_num += 1;
            next_req_num += 1;

            let mut t = TabState::new(tid, path.clone());
            t.view_mode = config.default_view_mode;
            t.sort.dirs_first = config.dirs_first;
            t.is_loading = true;
            t.active_request_id = rid;

            let cancel = CancellationToken::new();
            tab_cancels.insert(tid, cancel.clone());
            startup_loads.push(spawn_list_task(Arc::clone(&vfs), tid, path, rid, cancel));
            tabs.push(t);
        }

        let active_idx = session_plan.active_idx.min(tabs.len().saturating_sub(1));
        let active_tab = tabs.get(active_idx).map(|t| t.id).unwrap_or(TabId(1));
        let starts_at_home = tabs
            .get(active_idx)
            .is_some_and(|t| t.current_path == places.home);

        let split_view = session_plan.split_right_dir.map(|right_path| {
            let tid = TabId(next_tab_num);
            let rid = next_req_num;
            next_tab_num += 1;
            next_req_num += 1;

            let mut right_tab = TabState::new(tid, right_path.clone());
            right_tab.view_mode = config.default_view_mode;
            right_tab.sort.dirs_first = config.dirs_first;
            right_tab.is_loading = true;
            right_tab.active_request_id = rid;

            let cancel = CancellationToken::new();
            tab_cancels.insert(tid, cancel.clone());
            startup_loads.push(spawn_list_task(
                Arc::clone(&vfs),
                tid,
                right_path,
                rid,
                cancel,
            ));

            SplitViewState {
                right_tab,
                active_pane: SplitPane::Left,
                ratio: 0.5,
                divider_hovered: false,
                resizing: None,
                right_scroll_y: 0.0,
                right_viewport_height: 600.0,
                right_viewport_width: None,
            }
        });

        let initial_size = Size::new(1120.0, 660.0);
        let (main_window_id, open_main_task) = window::open(window::Settings {
            size: initial_size,
            min_size: Some(Size::new(760.0, 500.0)),
            position: window::Position::Centered,
            decorations: config.window_decorations == WindowDecorationsMode::NativeWm,
            icon: load_app_window_icon(),
            #[cfg(target_os = "linux")]
            platform_specific: window::settings::PlatformSpecific {
                application_id: LINUX_APP_ID.to_owned(),
                override_redirect: false,
            },
            ..window::Settings::default()
        });

        let initial_wallpaper_draft = config
            .canvas_wallpaper_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut app = Self {
            vfs: Arc::clone(&vfs),
            places,
            config,
            notes_store: Arc::new(NotesStore::open_default()),
            directory_notes: HashMap::new(),
            note_editor_content: text_editor::Content::new(),
            note_editor_path: None,
            note_tag_draft: String::new(),
            note_tag_color: TagColor::Blue,
            note_save_seq: 0,
            note_saving: false,
            tabs,
            active_tab,
            next_tab_id: next_tab_num,
            next_request_id: next_req_num,
            tab_cancels,
            preview_cancel: None,
            preview_request_id: 0,
            selection_telemetry_cancel: None,
            selection_telemetry_request_id: 0,
            table_col_weights: [48.0, 11.0, 9.0, 17.0, 15.0],
            resizing_col: None,
            resizing_sidebar: None,
            sidebar_divider_hovered: false,
            resizing_inspector: None,
            inspector_divider_hovered: false,
            resizing_context_menu: None,
            context_menu_divider_hovered: false,
            properties_z_order: Vec::new(),
            resizing_properties_modal: None,
            dragging_properties_modal: None,
            deep_search_open: false,
            deep_search_minimized: false,
            deep_search_root_override: None,
            deep_search_query: String::new(),
            deep_search_name_regex: false,
            deep_search_content_query: String::new(),
            deep_search_content_case_sensitive: false,
            deep_search_content_regex: false,
            deep_search_size_filter: SizeFilter::Any,
            deep_search_date_filter: DateFilter::Any,
            deep_search_type_filter: FileTypeFilter::Any,
            deep_search_include_hidden: false,
            deep_search_loading: false,
            deep_search_spinner_phase: 0.0,
            deep_search_results: Vec::new(),
            deep_search_request_id: 0,
            deep_search_cancel: None,
            command_palette_open: false,
            command_palette_query: String::new(),
            command_palette_selected: 0,
            command_palette_recent: Vec::new(),
            quick_jump_open: false,
            quick_jump_query: String::new(),
            quick_jump_selected: 0,
            quick_jump_items: Vec::new(),
            quick_jump_request_id: 0,
            quick_jump_cancel: None,
            quick_jump_recent: Vec::new(),
            active_dialog: None,
            bulk_rename_modal: None,
            last_bulk_rename_undo: None,
            undo_stack: Vec::new(),
            compress_modal: None,
            archive_password_modal: None,
            tab_locked_vaults: HashMap::new(),
            vault_modal: None,
            vault_unlock_drafts: HashMap::new(),
            vault_unlock_show_pw: false,
            vault_unlock_autolock: VaultAutoLock::Minutes5,
            vault_unlock_error: None,
            vault_unlocked_summaries: Vec::new(),
            vault_ram_thumb_keys: HashSet::new(),
            archive_jobs: BTreeMap::new(),
            duplicate_finder: None,
            disk_analyzer: None,
            telegram_drive: TelegramDriveState::default(),
            p2p_share: P2pShareState::default(),
            prefs_open: false,
            prefs_tab: PreferencesTab::General,
            clipboard: None,
            next_job_id: 1,
            active_transfer: None,
            active_transfer_dest: None,
            active_transfer_expected_paths: Vec::new(),
            transfer_cancel: None,
            active_delete: None,
            delete_cancel: None,
            device_sync_notice: None,
            device_sync_seq: 0,
            pending_select_path: None,
            pending_select_paths: Vec::new(),
            pending_tab_select_paths: HashMap::new(),
            pending_tab_scroll_to_focus: HashSet::new(),
            marquee_base_selection: HashSet::new(),
            marquee_auto_scroll: None,
            metadata_cache: None,
            disk_thumbnail_cache: None,
            gpu_thumbnails: HashMap::new(),
            gpu_thumbnails_order: VecDeque::new(),
            in_flight_thumbs: HashSet::new(),
            gpu_system_icons: HashMap::new(),
            system_icon_misses: HashSet::new(),
            in_flight_system_icons: HashSet::new(),
            system_icon_generation: 0,
            open_with_icons: HashMap::new(),
            open_with_icons_in_flight: HashSet::new(),
            breadcrumb_menu: None,
            breadcrumb_menu_cancel: None,
            quicklook_editor: text_editor::Content::new(),
            quicklook_extension: String::new(),
            quicklook_image: None,
            quicklook_image_view: None,
            quicklook_text: None,
            quicklook_pdf: None,
            quicklook_audio: None,
            quicklook_video: None,
            quicklook_minimized: false,
            quicklook_modal_size: None,
            quicklook_modal_offset: None,
            dragging_quicklook_modal: None,
            resizing_quicklook_modal: None,
            drives: Vec::new(),
            home_subdirs: Vec::new(),
            sidebar_home_expanded: false,
            is_elevated: fm_fs::is_elevated_session(),
            active_sidebar: starts_at_home.then_some(SidebarTarget::Home),
            path_editing: false,
            path_draft: String::new(),
            quicklook_open: false,
            current_modifiers: keyboard::Modifiers::empty(),
            cursor_position: Point::new(240.0, 140.0),
            window_size: initial_size,
            context_menu: None,
            text_input_menu: None,
            filter_ext_draft: String::new(),
            pending_dropped_paths: Vec::new(),
            drop_batch_id: 0,
            canvas_scroll_y: 0.0,
            canvas_viewport_height: 700.0,
            canvas_viewport_width: None,
            main_window_id,
            properties_windows: HashMap::new(),
            next_properties_request_id: 0,
            status_notice: None,
            last_entry_click: None,
            last_watcher_reload: None,
            grid_zoom_dirty: false,
            zoom_save_seq: 0,
            tab_scroll_accum: 0.0,
            split_view,
            entry_drag: None,
            drag_hover_pane: None,
            drag_hover_folder: None,
            drag_hover_sidebar: None,
            drag_hover_tab: None,
            suppress_click_until: None,
            update_state: UpdateCheckState::Idle,
            update_banner_dismissed_session: false,
            update_check_cancel: None,
            lock_check_cancel: None,
            canvas_wallpaper_handle: None,
            canvas_wallpaper_draft: initial_wallpaper_draft,
            layout_edit_draft: None,
            layout_drag: None,
            layout_drop_target: None,
        };

        let p2p_default_dir = app
            .places
            .downloads
            .clone()
            .unwrap_or_else(|| app.places.home.clone());
        app.p2p_share.init_from_config(&app.config, p2p_default_dir);

        let wallpaper_task = app
            .config
            .canvas_wallpaper_path
            .clone()
            .map(load_canvas_wallpaper_task)
            .unwrap_or_else(Task::none);

        let auto_theme_task = if !app.config.theme_customized {
            system::theme().map(Message::SystemThemeDetected)
        } else {
            Task::none()
        };

        let drives_task = {
            let vfs = Arc::clone(&vfs);
            Task::perform(
                async move { vfs.list_drives().await },
                Message::DrivesLoaded,
            )
        };
        let home_subdirs_task = Task::perform(
            fm_fs::list_home_subdirs(app.places.home.clone()),
            Message::HomeSubdirsLoaded,
        );
        let disk_cache_task = Task::perform(
            async {
                tokio::task::spawn_blocking(DiskThumbnailCache::open_default)
                    .await
                    .ok()
                    .flatten()
                    .map(Arc::new)
            },
            Message::DiskCacheReady,
        );
        let meta_cache_task = Task::perform(
            async {
                tokio::task::spawn_blocking(DiskMetadataCache::open_default)
                    .await
                    .ok()
                    .flatten()
                    .map(Arc::new)
            },
            Message::MetaCacheReady,
        );
        let vibrancy_task = apply_window_vibrancy(main_window_id, app.config.theme);
        let load1 = Task::batch(startup_loads);
        let sys_icons_task = app.queue_visible_system_icons();

        let monitor_fit_task = open_main_task
            .then(window::monitor_size)
            .map(Message::MonitorSizeReady);

        let auto_update_task = if should_auto_check_updates(
            app.config.check_updates_on_startup,
            app.config.last_update_check_unix,
            now_unix_secs(),
        ) {
            Task::perform(
                async {
                    tokio::time::sleep(Duration::from_millis(2500)).await;
                },
                |()| Message::CheckForUpdates { manual: false },
            )
        } else {
            Task::none()
        };

        (
            app,
            Task::batch([
                monitor_fit_task,
                auto_theme_task,
                drives_task,
                home_subdirs_task,
                disk_cache_task,
                meta_cache_task,
                vibrancy_task,
                load1,
                sys_icons_task,
                auto_update_task,
                wallpaper_task,
            ]),
        )
    }

    pub fn title(&self, window_id: window::Id) -> String {
        if let Some(props) = self.properties_windows.get(&window_id) {
            if let Some(multi) = &props.multi {
                return format!(
                    "{}{}",
                    self.strings().properties_header_prefix,
                    self.strings().format_items_count(multi.paths.len())
                );
            }
            return format!(
                "{}{}",
                self.strings().properties_header_prefix,
                views::sanitize_single_line(props.entry.name.as_str())
            );
        }
        let tab_title = self
            .current_tab()
            .map(|t| t.title.as_str())
            .unwrap_or("Vagnarok");
        format!("Vagnarok File Manager — {tab_title}")
    }

    pub fn iced_theme(&self, _window_id: window::Id) -> iced::Theme {
        self.palette().to_iced_theme()
    }

    pub fn scale_factor(&self, _window_id: window::Id) -> f32 {
        self.config.ui_scale.clamp(0.85, 1.35)
    }

    pub fn palette(&self) -> ThemePalette {
        ThemePalette::resolve(
            self.config.theme,
            self.config.dark_style,
            self.config.accent_color,
            self.config.surface_tint,
        )
    }

    pub fn strings(&self) -> Strings {
        Strings::for_language(self.config.language)
    }

    pub fn is_layout_editing(&self) -> bool {
        self.layout_edit_draft.is_some()
    }

    pub fn active_layout(&self) -> &UiLayoutConfig {
        self.layout_edit_draft
            .as_ref()
            .unwrap_or(&self.config.ui_layout)
    }

    pub fn active_pane(&self) -> SplitPane {
        self.split_view
            .as_ref()
            .map(|s| s.active_pane)
            .unwrap_or(SplitPane::Left)
    }

    pub fn active_tab_id(&self) -> TabId {
        match &self.split_view {
            Some(split) if split.active_pane == SplitPane::Right => split.right_tab.id,
            _ => self.active_tab,
        }
    }

    pub fn left_tab(&self) -> Option<&TabState> {
        self.tabs.iter().find(|t| t.id == self.active_tab)
    }

    pub fn pane_tab(&self, pane: SplitPane) -> Option<&TabState> {
        match pane {
            SplitPane::Left => self.left_tab(),
            SplitPane::Right => self.split_view.as_ref().map(|s| &s.right_tab),
        }
    }

    pub fn pane_tab_mut(&mut self, pane: SplitPane) -> Option<&mut TabState> {
        match pane {
            SplitPane::Left => {
                let active = self.active_tab;
                self.tabs.iter_mut().find(|t| t.id == active)
            }
            SplitPane::Right => self.split_view.as_mut().map(|s| &mut s.right_tab),
        }
    }

    pub fn pane_scroll_metrics(&self, pane: SplitPane) -> (f32, f32, Option<f32>) {
        match pane {
            SplitPane::Left => (
                self.canvas_scroll_y,
                self.canvas_viewport_height,
                self.canvas_viewport_width,
            ),
            SplitPane::Right => self
                .split_view
                .as_ref()
                .map(|s| {
                    (
                        s.right_scroll_y,
                        s.right_viewport_height,
                        s.right_viewport_width,
                    )
                })
                .unwrap_or((0.0, self.canvas_viewport_height, None)),
        }
    }

    fn set_active_scroll_y(&mut self, y: f32) {
        match self.active_pane() {
            SplitPane::Left => self.canvas_scroll_y = y,
            SplitPane::Right => {
                if let Some(split) = &mut self.split_view {
                    split.right_scroll_y = y;
                }
            }
        }
    }

    fn active_canvas_scroll_id(&self) -> Id {
        pane_scroll_id(self.active_pane())
    }

    fn find_tab_mut(&mut self, id: TabId) -> Option<&mut TabState> {
        find_tab_mut_parts(&mut self.tabs, &mut self.split_view, id)
    }

    fn focus_split_pane(&mut self, pane: SplitPane) {
        if let Some(split) = &mut self.split_view
            && split.active_pane != pane
        {
            split.active_pane = pane;
            self.path_editing = false;
            self.breadcrumb_menu = None;
            self.last_entry_click = None;
        }
    }

    fn close_split_pane(&mut self, pane: SplitPane) -> Task<Message> {
        self.context_menu = None;
        self.entry_drag = None;
        self.drag_hover_pane = None;
        self.drag_hover_folder = None;
        self.drag_hover_sidebar = None;
        self.drag_hover_tab = None;
        self.path_editing = false;
        self.breadcrumb_menu = None;
        self.last_entry_click = None;

        let Some((cancelled_tab_id, promoted_scroll_y)) = close_split_pane_state(
            pane,
            &mut self.tabs,
            &mut self.active_tab,
            &mut self.split_view,
            &mut self.canvas_scroll_y,
        ) else {
            return Task::none();
        };

        if let Some(cancel) = self.tab_cancels.remove(&cancelled_tab_id) {
            cancel.cancel();
        }
        self.canvas_viewport_width = None;
        if promoted_scroll_y.is_some() {
            self.active_sidebar = None;
        }
        self.record_active_last_visited_dir();

        let mut tasks = Vec::new();
        if let Some(y) = promoted_scroll_y {
            tasks.push(operation::scroll_to(
                canvas_scroll_id(),
                AbsoluteOffset { x: 0.0, y },
            ));
            let selected = self
                .current_tab()
                .and_then(|t| t.selection.single_selected(&t.visible_entries))
                .cloned();
            if selected.is_some() {
                tasks.push(self.dispatch_selection_side_effects(selected.as_ref()));
            } else {
                tasks.push(self.queue_visible_thumbnails());
            }
        } else {
            tasks.push(self.queue_visible_thumbnails());
        }
        Task::batch(tasks)
    }

    pub fn current_tab(&self) -> Option<&TabState> {
        self.pane_tab(self.active_pane())
    }

    /// Retorna informações da nova versão estável disponível quando não ignorada pelo usuário.
    pub fn visible_update(&self) -> Option<&UpdateInfo> {
        let UpdateCheckState::Available(info) = &self.update_state else {
            return None;
        };
        if self.config.dismissed_update_tag.as_deref() == Some(info.tag_name.as_str()) {
            return None;
        }
        Some(info)
    }

    pub fn is_current_tab_trash(&self) -> bool {
        self.current_tab().is_some_and(|tab| {
            fm_core::is_virtual_trash_path(&tab.current_path)
                || self
                    .places
                    .trash
                    .as_ref()
                    .is_some_and(|tr| tab.current_path.starts_with(tr))
        })
    }

    pub fn is_current_tab_recent(&self) -> bool {
        self.current_tab()
            .is_some_and(|tab| fm_core::is_virtual_recent_path(&tab.current_path))
    }

    pub fn is_current_tab_vault(&self) -> bool {
        self.current_tab().is_some_and(|tab| {
            tab.fs_type.as_deref() == Some("VagnarokVault")
                || self.active_vault_root_for_path(&tab.current_path).is_some()
        })
    }

    /// Retorna `true` apenas para itens **internos** de um cofre desbloqueado (excluindo a própria pasta raiz do cofre).
    pub fn is_path_inside_unlocked_vault(&self, path: &std::path::Path) -> bool {
        is_path_strictly_inside_vault_roots(path, &self.vault_unlocked_summaries)
    }

    pub fn current_tab_mut(&mut self) -> Option<&mut TabState> {
        self.pane_tab_mut(self.active_pane())
    }

    pub fn text_input_value(&self, target: &TextInputTarget) -> String {
        match target {
            TextInputTarget::DialogInput => match &self.active_dialog {
                Some(ActiveDialog::CreateItem { name, .. })
                | Some(ActiveDialog::Rename { name, .. }) => name.clone(),
                _ => String::new(),
            },
            TextInputTarget::PropertiesName(win_id) => self
                .properties_windows
                .get(win_id)
                .map(|p| p.draft_name.clone())
                .unwrap_or_default(),
            TextInputTarget::SearchBar => self
                .current_tab()
                .map(|t| t.filter_query.clone())
                .unwrap_or_default(),
            TextInputTarget::DeepSearchInput => self.deep_search_query.clone(),
            TextInputTarget::DeepSearchContentInput => self.deep_search_content_query.clone(),
            TextInputTarget::CommandPaletteInput => self.command_palette_query.clone(),
            TextInputTarget::QuickJumpInput => self.quick_jump_query.clone(),
            TextInputTarget::NoteTagInput => self.note_tag_draft.clone(),
            TextInputTarget::PathDraft => self.path_draft.clone(),
            TextInputTarget::VaultUnlockInput(root) => self
                .vault_unlock_drafts
                .get(root)
                .cloned()
                .unwrap_or_default(),
            TextInputTarget::VaultModalName => self
                .vault_modal
                .as_ref()
                .map(|m| m.vault_name.clone())
                .unwrap_or_default(),
            TextInputTarget::VaultModalCurrentPw => self
                .vault_modal
                .as_ref()
                .map(|m| m.current_password.clone())
                .unwrap_or_default(),
            TextInputTarget::VaultModalPw => self
                .vault_modal
                .as_ref()
                .map(|m| m.password.clone())
                .unwrap_or_default(),
            TextInputTarget::VaultModalConfirmPw => self
                .vault_modal
                .as_ref()
                .map(|m| m.confirm_password.clone())
                .unwrap_or_default(),
        }
    }

    fn set_text_input_value(&mut self, target: &TextInputTarget, val: String) -> Task<Message> {
        match target {
            TextInputTarget::DialogInput => self.update(Message::DialogInputChanged(val)),
            TextInputTarget::PropertiesName(win_id) => {
                self.update(Message::PropertiesNameChanged(*win_id, val))
            }
            TextInputTarget::SearchBar => self.update(Message::FilterChanged(val)),
            TextInputTarget::DeepSearchInput => self.update(Message::DeepSearchQueryChanged(val)),
            TextInputTarget::DeepSearchContentInput => {
                self.update(Message::DeepSearchContentQueryChanged(val))
            }
            TextInputTarget::CommandPaletteInput => {
                self.update(Message::CommandPaletteQueryChanged(val))
            }
            TextInputTarget::QuickJumpInput => self.update(Message::QuickJumpQueryChanged(val)),
            TextInputTarget::NoteTagInput => self.update(Message::NoteTagDraftChanged(val)),
            TextInputTarget::PathDraft => self.update(Message::PathDraftChanged(val)),
            TextInputTarget::VaultUnlockInput(root) => {
                self.update(Message::VaultUnlockDraftChanged {
                    vault_root: root.clone(),
                    value: val,
                })
            }
            TextInputTarget::VaultModalName => {
                self.update(Message::VaultModal(VaultModalMsg::NameChanged(val)))
            }
            TextInputTarget::VaultModalCurrentPw => self.update(Message::VaultModal(
                VaultModalMsg::CurrentPasswordChanged(val),
            )),
            TextInputTarget::VaultModalPw => {
                self.update(Message::VaultModal(VaultModalMsg::PasswordChanged(val)))
            }
            TextInputTarget::VaultModalConfirmPw => self.update(Message::VaultModal(
                VaultModalMsg::ConfirmPasswordChanged(val),
            )),
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::TabNew => {
                self.context_menu = None;
                let path = self
                    .current_tab()
                    .map(|t| t.current_path.clone())
                    .unwrap_or_else(|| self.places.home.clone());
                self.open_tab_at(path)
            }
            Message::OpenInNewTab(path) => {
                self.context_menu = None;
                self.open_tab_at(path)
            }
            Message::OpenManyInNewTabs(paths) => {
                self.context_menu = None;
                self.open_tabs_at(paths)
            }
            Message::TabNext(reverse) => {
                self.context_menu = None;
                if self.tabs.len() <= 1 {
                    return Task::none();
                }
                if let Some(pos) = self.tabs.iter().position(|t| t.id == self.active_tab) {
                    let next = if reverse {
                        if pos == 0 {
                            self.tabs.len() - 1
                        } else {
                            pos - 1
                        }
                    } else {
                        (pos + 1) % self.tabs.len()
                    };
                    let id = self.tabs[next].id;
                    return self.update(Message::TabSelect(id));
                }
                Task::none()
            }
            Message::TabStripScrolled(delta) => {
                if self.tabs.len() <= 1 || self.active_dialog.is_some() || self.prefs_open {
                    self.tab_scroll_accum = 0.0;
                    return Task::none();
                }
                if let Some(reverse) =
                    resolve_tab_scroll_direction(delta, &mut self.tab_scroll_accum)
                {
                    return self.update(Message::TabNext(reverse));
                }
                Task::none()
            }
            Message::TabStripScrollReset => {
                self.tab_scroll_accum = 0.0;
                Task::none()
            }
            Message::ActionToolbarScrolled(delta) => {
                if self.active_dialog.is_some() || self.prefs_open {
                    return Task::none();
                }
                let dx = resolve_horizontal_scroll_delta(delta);
                if dx.abs() < f32::EPSILON {
                    return Task::none();
                }
                operation::scroll_by(action_toolbar_scroll_id(), AbsoluteOffset { x: dx, y: 0.0 })
            }
            Message::BreadcrumbScrolled(delta) => {
                if self.active_dialog.is_some() || self.prefs_open {
                    return Task::none();
                }
                let dx = resolve_horizontal_scroll_delta(delta);
                if dx.abs() < f32::EPSILON {
                    return Task::none();
                }
                operation::scroll_by(breadcrumb_scroll_id(), AbsoluteOffset { x: dx, y: 0.0 })
            }
            Message::TabSelect(id) => {
                self.context_menu = None;
                if let Some(tg_path) = self
                    .tabs
                    .iter()
                    .find(|t| t.id == id)
                    .map(|t| t.current_path.clone())
                {
                    self.active_tab = id;
                    self.focus_split_pane(SplitPane::Left);
                    self.path_editing = false;
                    if fm_core::is_virtual_telegram_path(&tg_path) {
                        self.canvas_scroll_y = 0.0;
                        return self.activate_telegram_tab(id, &tg_path);
                    }
                    if fm_core::is_virtual_p2p_path(&tg_path) {
                        self.canvas_scroll_y = 0.0;
                        return self.activate_p2p_tab(id, &tg_path);
                    }
                    let scroll_task = if self.pending_tab_scroll_to_focus.remove(&id)
                        && let Some(idx) = self
                            .tabs
                            .iter()
                            .find(|t| t.id == id)
                            .and_then(|t| t.selection.focused)
                    {
                        self.scroll_pane_entry_into_view(SplitPane::Left, idx, true)
                    } else {
                        self.canvas_scroll_y = 0.0;
                        operation::snap_to(canvas_scroll_id(), RelativeOffset::START)
                    };
                    let thumb_task = self.queue_visible_thumbnails();
                    return Task::batch([scroll_task, thumb_task]);
                }
                Task::none()
            }
            Message::TabClose(id) => {
                self.context_menu = None;
                if self.tabs.len() <= 1 {
                    return Task::none();
                }
                if let Some(cancel) = self.tab_cancels.remove(&id) {
                    cancel.cancel();
                }
                if let Some(pos) = self.tabs.iter().position(|t| t.id == id) {
                    self.tabs.remove(pos);
                    if self.active_tab == id {
                        let fallback = pos.saturating_sub(1).min(self.tabs.len() - 1);
                        self.active_tab = self.tabs[fallback].id;
                        self.canvas_scroll_y = 0.0;
                    }
                }
                self.maybe_shutdown_idle_p2p();
                Task::none()
            }
            Message::NavigateTo(path) => {
                if self.entry_drag.is_some()
                    || self
                        .suppress_click_until
                        .is_some_and(|until| Instant::now() < until)
                {
                    return Task::none();
                }
                self.context_menu = None;
                self.navigate_active_tab(path)
            }
            Message::NavigateBack => {
                let req = self.alloc_request_id();
                let mut target_path = None;
                let active = self.active_tab_id();
                if let Some(tab) = self.current_tab_mut()
                    && let Some(prev) = tab.history_back.pop()
                {
                    let cur = std::mem::replace(&mut tab.current_path, prev.clone());
                    tab.history_forward.push(cur);
                    prepare_tab_for_load(tab, req);
                    target_path = Some(prev);
                }
                if let Some(path) = target_path {
                    self.finish_navigation_tasks(active, path, req)
                } else {
                    Task::none()
                }
            }
            Message::NavigateForward => {
                let req = self.alloc_request_id();
                let mut target_path = None;
                let active = self.active_tab_id();
                if let Some(tab) = self.current_tab_mut()
                    && let Some(next) = tab.history_forward.pop()
                {
                    let cur = std::mem::replace(&mut tab.current_path, next.clone());
                    tab.history_back.push(cur);
                    prepare_tab_for_load(tab, req);
                    target_path = Some(next);
                }
                if let Some(path) = target_path {
                    self.finish_navigation_tasks(active, path, req)
                } else {
                    Task::none()
                }
            }
            Message::NavigateUp => {
                let parent = self
                    .current_tab()
                    .filter(|t| !fm_core::is_virtual_readonly_dir(&t.current_path))
                    .and_then(|t| t.current_path.parent().map(PathBuf::from));
                if let Some(p) = parent {
                    self.navigate_active_tab(p)
                } else {
                    Task::none()
                }
            }
            Message::RefreshActiveTab => {
                let active = self.active_tab_id();
                let current_path = self.current_tab().map(|t| t.current_path.clone());
                if let Some(path) = current_path {
                    if fm_core::is_virtual_telegram_path(&path) {
                        if self.telegram_drive.phase == TelegramPhase::Ready {
                            let download_dir = self
                                .places
                                .downloads
                                .clone()
                                .unwrap_or_else(|| self.places.home.clone());
                            return self
                                .telegram_drive
                                .update(TelegramDriveMsg::RefreshCatalog, download_dir)
                                .map(Message::Telegram);
                        }
                        return self.activate_telegram_tab(active, &path);
                    }
                    let req = self.alloc_request_id();
                    if let Some(tab) = self.current_tab_mut() {
                        prepare_tab_for_in_place_reload(tab, req);
                    }
                    let cancel = self.reset_tab_cancel(active);
                    spawn_list_task(Arc::clone(&self.vfs), active, path, req, cancel)
                } else {
                    Task::none()
                }
            }
            Message::SelectSidebar(target) => {
                if self.entry_drag.is_some()
                    || self
                        .suppress_click_until
                        .is_some_and(|until| Instant::now() < until)
                {
                    return Task::none();
                }
                if let Some(path) = target.resolve_path(&self.places) {
                    self.active_sidebar = Some(target);
                    self.navigate_active_tab(path)
                } else {
                    Task::none()
                }
            }
            Message::ToggleSidebarHomeExpanded => {
                self.sidebar_home_expanded = !self.sidebar_home_expanded;
                if self.sidebar_home_expanded {
                    let subdirs_task = Task::perform(
                        fm_fs::list_home_subdirs(self.places.home.clone()),
                        Message::HomeSubdirsLoaded,
                    );
                    Task::batch([subdirs_task, self.queue_visible_system_icons()])
                } else {
                    Task::none()
                }
            }
            Message::HomeSubdirsLoaded(dirs) => {
                self.home_subdirs = dirs;
                Task::none()
            }
            Message::SelectDrive(path) => {
                if self.entry_drag.is_some()
                    || self
                        .suppress_click_until
                        .is_some_and(|until| Instant::now() < until)
                {
                    return Task::none();
                }
                self.active_sidebar = None;
                self.navigate_active_tab(path)
            }
            Message::RefreshDrives => {
                let vfs = Arc::clone(&self.vfs);
                Task::perform(
                    async move { vfs.list_drives().await },
                    Message::DrivesLoaded,
                )
            }
            Message::MountAndOpenDrive(device_path) => {
                self.context_menu = None;
                let dev_for_cb = device_path.clone();
                Task::perform(fm_fs::mount_drive(device_path), move |result| {
                    Message::DriveMounted {
                        device_path: dev_for_cb,
                        result,
                    }
                })
            }
            Message::DriveMounted {
                device_path,
                result,
            } => {
                let refresh_task = self.update(Message::RefreshDrives);
                match result {
                    Ok(mount_path) => {
                        self.status_notice = Some(format!(
                            "{}: {}",
                            self.strings().mount_drive,
                            mount_path.to_string_lossy()
                        ));
                        let nav_task = self.navigate_active_tab(mount_path);
                        Task::batch([refresh_task, nav_task])
                    }
                    Err(err) => {
                        let _ = device_path;
                        self.status_notice = Some(err.to_string());
                        refresh_task
                    }
                }
            }
            Message::MountDiskImage(image_path) => {
                self.context_menu = None;
                let img_for_cb = image_path.clone();
                Task::perform(fm_fs::mount_disk_image(image_path), move |result| {
                    Message::DiskImageMounted {
                        image_path: img_for_cb,
                        result,
                    }
                })
            }
            Message::SetAsWallpaper(image_path) => {
                self.context_menu = None;
                Task::perform(
                    fm_fs::set_desktop_wallpaper(image_path),
                    Message::WallpaperApplied,
                )
            }
            Message::WallpaperApplied(result) => {
                match result {
                    Ok(()) => {
                        self.status_notice = Some(self.strings().wallpaper_applied.to_owned());
                    }
                    Err(err) => {
                        self.status_notice = Some(format_fs_error_for_ui(&err, self.strings()));
                    }
                }
                Task::none()
            }
            Message::DiskImageMounted { image_path, result } => {
                let refresh_task = self.update(Message::RefreshDrives);
                match result {
                    Ok(mount_path) => {
                        self.status_notice = Some(format!(
                            "{}: {}",
                            self.strings().image_mounted,
                            mount_path.to_string_lossy()
                        ));
                        let tab_task = self.open_tab_at(mount_path);
                        Task::batch([refresh_task, tab_task])
                    }
                    Err(err) => {
                        let _ = image_path;
                        self.status_notice = Some(err.to_string());
                        refresh_task
                    }
                }
            }
            Message::UnmountDrive {
                device_path,
                mount_path,
                label,
            } => {
                self.context_menu = None;
                let (had_open_tab, release_task) = if let Some(mp) = mount_path.as_deref() {
                    self.release_tabs_under_mount(mp)
                } else {
                    (false, Task::none())
                };
                let mp_for_cb = mount_path.clone();
                let label_for_cb = label.clone();
                let unmount_task = Task::perform(
                    async move {
                        if had_open_tab {
                            tokio::time::sleep(Duration::from_millis(120)).await;
                        }
                        fm_fs::unmount_drive(device_path, mount_path).await
                    },
                    move |result| Message::DriveUnmounted {
                        mount_path: mp_for_cb,
                        label: label_for_cb,
                        result,
                    },
                );
                Task::batch([release_task, unmount_task])
            }
            Message::DriveUnmounted {
                mount_path,
                label,
                result,
            } => {
                let refresh_task = self.update(Message::RefreshDrives);
                match result {
                    Ok(()) => {
                        self.status_notice =
                            Some(format!("{}: {label}", self.strings().unmount_drive));
                        let nav_task = if let Some(mp) = mount_path.as_deref() {
                            self.release_tabs_under_mount(mp).1
                        } else {
                            Task::none()
                        };
                        Task::batch([refresh_task, nav_task])
                    }
                    Err(err) => {
                        self.status_notice = Some(err.to_string());
                        refresh_task
                    }
                }
            }
            Message::EjectDrive {
                device_path,
                mount_path,
                label,
            } => {
                self.context_menu = None;
                let (had_open_tab, release_task) = if let Some(mp) = mount_path.as_deref() {
                    self.release_tabs_under_mount(mp)
                } else {
                    (false, Task::none())
                };
                let mp_for_cb = mount_path.clone();
                let label_for_cb = label.clone();
                let eject_task = Task::perform(
                    async move {
                        if had_open_tab {
                            tokio::time::sleep(Duration::from_millis(120)).await;
                        }
                        fm_fs::eject_drive(device_path, mount_path).await
                    },
                    move |result| Message::DriveEjected {
                        mount_path: mp_for_cb,
                        label: label_for_cb,
                        result,
                    },
                );
                Task::batch([release_task, eject_task])
            }
            Message::DriveEjected {
                mount_path,
                label,
                result,
            } => {
                let refresh_task = self.update(Message::RefreshDrives);
                match result {
                    Ok(()) => {
                        self.status_notice =
                            Some(format!("{}: {label}", self.strings().drive_ejected));
                        let nav_task = if let Some(mp) = mount_path.as_deref() {
                            self.release_tabs_under_mount(mp).1
                        } else {
                            Task::none()
                        };
                        Task::batch([refresh_task, nav_task])
                    }
                    Err(err) => {
                        self.status_notice = Some(err.to_string());
                        refresh_task
                    }
                }
            }
            Message::OpenDriveContextMenu {
                label,
                mount_path,
                device_path,
                is_mounted,
                can_unmount,
                is_ejectable,
                is_disk_image,
            } => {
                self.breadcrumb_menu = None;
                self.context_menu = Some(ContextMenuState {
                    kind: ContextMenuKind::Drive {
                        label,
                        mount_path,
                        device_path,
                        is_mounted,
                        can_unmount,
                        is_ejectable,
                        is_disk_image,
                    },
                    position: self.cursor_position,
                    send_to_open: false,
                });
                Task::none()
            }
            Message::SelectEntry {
                pane,
                index,
                modifiers,
            } => {
                if self.entry_drag.is_some()
                    || self
                        .suppress_click_until
                        .is_some_and(|until| Instant::now() < until)
                {
                    return Task::none();
                }
                self.context_menu = None;
                self.focus_split_pane(pane);
                let active_id = self.active_tab_id();
                let clicked_entry = self
                    .current_tab()
                    .and_then(|t| t.visible_entries.get(index))
                    .map(|e| (active_id, e.path.clone()));
                if !modifiers.ctrl
                    && !modifiers.shift
                    && let Some((tab_id, path)) = clicked_entry.as_ref()
                    && let Some((prev_tab, prev_path, prev_at)) = &self.last_entry_click
                    && prev_tab == tab_id
                    && prev_path == path
                    && prev_at.elapsed() <= Duration::from_millis(450)
                {
                    self.last_entry_click = None;
                    return self.update(Message::ActivateEntry(index));
                }
                self.last_entry_click =
                    clicked_entry.map(|(tab_id, path)| (tab_id, path, Instant::now()));

                let visual_order = if modifiers.shift {
                    self.current_tab_visual_order()
                } else {
                    Vec::new()
                };
                let mut single_entry = None;
                if let Some(tab) = self.current_tab_mut() {
                    if modifiers.shift {
                        tab.selection.select_range_in_order(
                            index,
                            &visual_order,
                            modifiers.ctrl,
                            &tab.visible_entries,
                        );
                    } else {
                        tab.selection
                            .apply_click(index, modifiers, &tab.visible_entries);
                    }
                    single_entry = tab.selection.single_selected(&tab.visible_entries).cloned();
                    tab.selected_telemetry = single_entry.as_ref().map(basic_file_telemetry);
                }
                self.dispatch_selection_side_effects(single_entry.as_ref())
            }
            Message::ClearSelection(pane) => {
                self.context_menu = None;
                self.focus_split_pane(pane);
                self.last_entry_click = None;
                self.marquee_base_selection.clear();
                self.marquee_auto_scroll = None;
                if let Some(tab) = self.current_tab_mut() {
                    tab.selection.clear();
                    tab.selected_telemetry = None;
                }
                Task::none()
            }
            Message::MarqueeSelect {
                pane,
                rect,
                anchor_x,
                anchor_y,
                current_x,
                cursor_local_y,
                viewport_width,
                additive,
                is_initial,
                auto_scroll_delta,
            } => {
                self.context_menu = None;
                self.focus_split_pane(pane);
                self.last_entry_click = None;
                if is_initial {
                    self.marquee_base_selection = if additive {
                        self.current_tab()
                            .map(|t| t.selection.selected_ids.clone())
                            .unwrap_or_default()
                    } else {
                        HashSet::new()
                    };
                }
                self.marquee_auto_scroll =
                    (auto_scroll_delta.abs() > 0.0).then_some(MarqueeAutoScrollState {
                        pane,
                        anchor_x,
                        anchor_y,
                        current_x,
                        cursor_local_y,
                        viewport_width,
                        additive,
                        delta_y: auto_scroll_delta,
                    });
                self.apply_marquee_rect(rect, viewport_width, additive);
                Task::none()
            }
            Message::MarqueeAutoScrollTick => {
                let Some(state) = self.marquee_auto_scroll else {
                    return Task::none();
                };
                let (cur_scroll_y, _, _) = self.pane_scroll_metrics(state.pane);
                let new_scroll_y = (cur_scroll_y + state.delta_y).max(0.0);
                operation::scroll_to(
                    pane_scroll_id(state.pane),
                    AbsoluteOffset {
                        x: 0.0,
                        y: new_scroll_y,
                    },
                )
            }
            Message::MarqueeFinished(pane) => {
                self.focus_split_pane(pane);
                self.marquee_base_selection.clear();
                self.marquee_auto_scroll = None;
                let single = self
                    .current_tab()
                    .and_then(|t| t.selection.single_selected(&t.visible_entries).cloned());
                self.dispatch_selection_side_effects(single.as_ref())
            }
            Message::SelectAll => {
                self.context_menu = None;
                if self
                    .current_tab()
                    .is_some_and(|t| fm_core::is_virtual_telegram_path(&t.current_path))
                {
                    return self.update(Message::Telegram(TelegramDriveMsg::SelectAll));
                }
                let mut single_entry = None;
                if let Some(tab) = self.current_tab_mut() {
                    tab.selection.select_all(&tab.visible_entries);
                    single_entry = tab.selection.single_selected(&tab.visible_entries).cloned();
                    tab.selected_telemetry = single_entry.as_ref().map(basic_file_telemetry);
                }
                self.dispatch_selection_side_effects(single_entry.as_ref())
            }
            Message::ActivateEntry(index) => {
                self.context_menu = None;
                let target = self
                    .current_tab()
                    .and_then(|t| t.visible_entries.get(index).cloned());
                if let Some(entry) = target {
                    if entry.kind.is_dir_like() || fm_fs::is_archive_file(&entry.path) {
                        self.active_sidebar = None;
                        return self.navigate_active_tab(entry.path);
                    }
                    if fm_fs::archive::is_inside_archive_path(&entry.path) {
                        return self.update(Message::ToggleQuickLook);
                    }
                    let path = entry.path;
                    return self.open_file_respecting_preference(path);
                }
                Task::none()
            }
            Message::SetViewMode(mode) => {
                let mut is_telegram_tab = false;
                if let Some(tab) = self.current_tab_mut() {
                    tab.view_mode = mode;
                    is_telegram_tab = fm_core::is_virtual_telegram_path(&tab.current_path);
                }
                if is_telegram_tab {
                    self.telegram_drive.grid_mode = matches!(mode, ViewMode::Grid);
                    self.telegram_drive.scroll_y = 0.0;
                    return Task::none();
                }
                self.set_active_scroll_y(0.0);
                let scroll_id = self.active_canvas_scroll_id();
                let thumb_task = self.queue_visible_thumbnails();
                Task::batch([
                    operation::snap_to(scroll_id, RelativeOffset::START),
                    thumb_task,
                ])
            }
            Message::ToggleSplitView => {
                if self.split_view.is_some() {
                    return self.close_split_pane(SplitPane::Right);
                }
                self.context_menu = None;
                self.entry_drag = None;
                self.drag_hover_pane = None;
                self.drag_hover_folder = None;
                self.drag_hover_sidebar = None;
                self.drag_hover_tab = None;

                let (initial_path, view_mode, sort, show_hidden) = self
                    .left_tab()
                    .map(|t| (t.current_path.clone(), t.view_mode, t.sort, t.show_hidden))
                    .unwrap_or_else(|| {
                        (
                            self.places.home.clone(),
                            self.config.default_view_mode,
                            fm_core::SortSpec {
                                dirs_first: self.config.dirs_first,
                                ..fm_core::SortSpec::default()
                            },
                            false,
                        )
                    });
                let right_id = TabId(self.next_tab_id);
                self.next_tab_id += 1;
                let req = self.alloc_request_id();
                let is_telegram = fm_core::is_virtual_telegram_path(&initial_path);
                let mut right_tab = TabState::new(right_id, initial_path.clone());
                right_tab.title = display_tab_title(&initial_path);
                right_tab.view_mode = view_mode;
                right_tab.sort = sort;
                right_tab.show_hidden = show_hidden;
                right_tab.active_request_id = req;
                right_tab.is_loading = !is_telegram;
                self.canvas_viewport_width = None;
                self.split_view = Some(SplitViewState {
                    right_tab,
                    active_pane: SplitPane::Left,
                    ratio: 0.5,
                    divider_hovered: false,
                    resizing: None,
                    right_scroll_y: 0.0,
                    right_viewport_height: self.canvas_viewport_height,
                    right_viewport_width: None,
                });
                let cancel = self.reset_tab_cancel(right_id);
                if is_telegram {
                    return self.activate_telegram_tab(right_id, &initial_path);
                }
                Task::batch([
                    spawn_list_task(Arc::clone(&self.vfs), right_id, initial_path, req, cancel),
                    operation::snap_to(secondary_canvas_scroll_id(), RelativeOffset::START),
                ])
            }
            Message::CloseSplitPane(pane) => self.close_split_pane(pane),
            Message::FocusSplitPane(pane) => {
                self.context_menu = None;
                self.focus_split_pane(pane);
                Task::none()
            }
            Message::SplitNavigateBack(pane) => {
                self.focus_split_pane(pane);
                self.update(Message::NavigateBack)
            }
            Message::SplitNavigateForward(pane) => {
                self.focus_split_pane(pane);
                self.update(Message::NavigateForward)
            }
            Message::SplitNavigateUp(pane) => {
                self.focus_split_pane(pane);
                self.update(Message::NavigateUp)
            }
            Message::StartSplitResize => {
                if let Some(split) = &mut self.split_view {
                    split.resizing = Some((self.cursor_position.x, split.ratio));
                }
                Task::none()
            }
            Message::SplitDividerHovered(hovered) => {
                if let Some(split) = &mut self.split_view {
                    split.divider_hovered = hovered;
                }
                Task::none()
            }
            Message::ResetSplitRatio => {
                if let Some(split) = &mut self.split_view {
                    split.ratio = 0.5;
                    split.resizing = None;
                    split.right_viewport_width = None;
                }
                self.canvas_viewport_width = None;
                Task::none()
            }
            Message::StartEntryDrag { pane, index } => {
                self.context_menu = None;
                let ctrl_held = self.current_modifiers.control();
                let drag_info = self.pane_tab_mut(pane).and_then(|tab| {
                    let entry = tab.visible_entries.get(index)?;
                    if fm_core::is_virtual_trash_path(&entry.path) {
                        return None;
                    }
                    if !tab.selection.selected_ids.contains(&entry.id) {
                        if ctrl_held && !tab.selection.selected_ids.is_empty() {
                            tab.selection.selected_ids.insert(entry.id);
                            tab.selection.focused = Some(index);
                        } else {
                            tab.selection.select_single(index, &tab.visible_entries);
                        }
                    }
                    let (paths, primary_label) = collect_drag_paths(
                        index,
                        &tab.visible_entries,
                        &tab.selection.selected_ids,
                    )?;
                    Some(InternalEntryDrag {
                        paths,
                        primary_label,
                    })
                });
                if let Some(drag) = drag_info {
                    self.focus_split_pane(pane);
                    self.entry_drag = Some(drag);
                    self.drag_hover_pane = Some(pane);
                    self.drag_hover_folder = None;
                    self.drag_hover_sidebar = None;
                    self.drag_hover_tab = None;
                }
                Task::none()
            }
            Message::PanePointerEnter(pane) => {
                if self.entry_drag.is_some() {
                    self.drag_hover_pane = Some(pane);
                    self.drag_hover_sidebar = None;
                    self.drag_hover_tab = None;
                }
                Task::none()
            }
            Message::PanePointerExit(pane) => {
                if self.drag_hover_pane == Some(pane) {
                    self.drag_hover_pane = None;
                }
                if self
                    .drag_hover_folder
                    .as_ref()
                    .is_some_and(|(p, _)| *p == pane)
                {
                    self.drag_hover_folder = None;
                }
                Task::none()
            }
            Message::DragHoverFolderEnter { pane, path } => {
                if self.entry_drag.is_some() {
                    self.drag_hover_pane = Some(pane);
                    self.drag_hover_folder = Some((pane, path));
                    self.drag_hover_sidebar = None;
                    self.drag_hover_tab = None;
                }
                Task::none()
            }
            Message::DragHoverFolderExit(path) => {
                if self
                    .drag_hover_folder
                    .as_ref()
                    .is_some_and(|(_, p)| p == &path)
                {
                    self.drag_hover_folder = None;
                }
                Task::none()
            }
            Message::DragHoverSidebarEnter(path) => {
                if self.entry_drag.is_some() {
                    self.drag_hover_sidebar = Some(path);
                    self.drag_hover_tab = None;
                    self.drag_hover_pane = None;
                    self.drag_hover_folder = None;
                }
                Task::none()
            }
            Message::DragHoverSidebarExit(path) => {
                if self.drag_hover_sidebar.as_ref() == Some(&path) {
                    self.drag_hover_sidebar = None;
                }
                Task::none()
            }
            Message::DragHoverTabEnter(tab_id, path) => {
                if self.entry_drag.is_some() && self.tabs.len() >= 2 && tab_id != self.active_tab {
                    self.drag_hover_tab = Some((tab_id, path));
                    self.drag_hover_sidebar = None;
                    self.drag_hover_pane = None;
                    self.drag_hover_folder = None;
                }
                Task::none()
            }
            Message::DragHoverTabExit(tab_id) => {
                if self
                    .drag_hover_tab
                    .as_ref()
                    .is_some_and(|(id, _)| *id == tab_id)
                {
                    self.drag_hover_tab = None;
                }
                Task::none()
            }
            Message::SortByField { pane, field } => {
                self.focus_split_pane(pane);
                if let Some(tab) = self.current_tab_mut() {
                    if tab.sort.field == field {
                        tab.sort.direction = tab.sort.direction.toggled();
                    } else {
                        tab.sort.field = field;
                        tab.sort.direction = SortDirection::Ascending;
                    }
                    apply_tab_filter(tab);
                }
                self.queue_visible_thumbnails()
            }
            Message::SetSortField(field) => {
                if let Some(tab) = self.current_tab_mut() {
                    tab.sort.field = field;
                    apply_tab_filter(tab);
                }
                self.queue_visible_thumbnails()
            }
            Message::SetSortDirection(direction) => {
                if let Some(tab) = self.current_tab_mut() {
                    tab.sort.direction = direction;
                    apply_tab_filter(tab);
                }
                self.queue_visible_thumbnails()
            }
            Message::ToggleSortPopover => {
                self.breadcrumb_menu = None;
                let is_open = matches!(
                    self.context_menu.as_ref().map(|m| &m.kind),
                    Some(ContextMenuKind::SortPopover)
                );
                if is_open {
                    self.context_menu = None;
                } else {
                    let popover_w = 330.0_f32;
                    let max_x = (self.window_size.width - popover_w - 12.0).max(12.0);
                    let anchor_x = (self.cursor_position.x - popover_w * 0.5).clamp(12.0, max_x);
                    let anchor_y = (self.cursor_position.y + 18.0)
                        .max(Spacing::TITLEBAR_HEIGHT + Spacing::NAVBAR_HEIGHT + 44.0);
                    self.context_menu = Some(ContextMenuState {
                        kind: ContextMenuKind::SortPopover,
                        position: iced::Point::new(anchor_x, anchor_y),
                        send_to_open: false,
                    });
                }
                Task::none()
            }
            Message::ToggleHidden => {
                if let Some(tab) = self.current_tab_mut() {
                    tab.show_hidden = !tab.show_hidden;
                    apply_tab_filter(tab);
                }
                self.queue_visible_thumbnails()
            }
            Message::FilterChanged(query) => {
                let notes = std::mem::take(&mut self.directory_notes);
                if let Some(tab) = self.current_tab_mut() {
                    tab.filter_query = query;
                    apply_tab_filter_with_notes(tab, &notes);
                }
                self.directory_notes = notes;
                self.set_active_scroll_y(0.0);
                self.queue_visible_thumbnails()
            }
            Message::FilterSearchSubmit => {
                if let Some(target_idx) = self.current_tab().and_then(|t| {
                    t.selection.focused.or_else(|| {
                        (t.selection.selected_ids.len() == 1)
                            .then(|| {
                                t.visible_entries
                                    .iter()
                                    .position(|e| t.selection.selected_ids.contains(&e.id))
                            })
                            .flatten()
                    })
                }) {
                    return self.update(Message::ActivateEntry(target_idx));
                }
                self.update(Message::OpenDeepSearch)
            }
            Message::TogglePathEdit => {
                self.path_editing = !self.path_editing;
                if self.path_editing {
                    self.path_draft = self
                        .current_tab()
                        .map(|t| t.current_path.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    return operation::focus(path_input_id())
                        .chain(operation::select_all(path_input_id()));
                }
                Task::none()
            }
            Message::PathDraftChanged(value) => {
                self.path_draft = value;
                Task::none()
            }
            Message::PathAutocompleteLoaded {
                base_draft,
                parent,
                prefix,
                dir_names,
            } => {
                if self.path_editing && self.path_draft == base_draft {
                    return self.apply_path_completion(&parent, &prefix, &dir_names);
                }
                Task::none()
            }
            Message::CommitPathDraft => {
                let raw = self.path_draft.trim().to_owned();
                self.path_editing = false;
                if !raw.is_empty() {
                    self.active_sidebar = None;
                    return self.navigate_active_tab(PathBuf::from(raw));
                }
                Task::none()
            }
            Message::ToggleTheme => {
                self.config.theme_customized = true;
                self.config.theme = self.config.theme.toggled();
                let persist = self.persist_config_task();
                let vibrancy = apply_window_vibrancy(self.main_window_id, self.config.theme);
                Task::batch([persist, vibrancy])
            }
            Message::SetTheme(theme) => {
                self.config.theme_customized = true;
                self.config.theme = theme;
                let persist = self.persist_config_task();
                let vibrancy = apply_window_vibrancy(self.main_window_id, self.config.theme);
                Task::batch([persist, vibrancy])
            }
            Message::ToggleViewPopover => {
                self.breadcrumb_menu = None;
                let is_open = matches!(
                    self.context_menu.as_ref().map(|m| &m.kind),
                    Some(ContextMenuKind::ViewPopover)
                );
                if is_open {
                    self.context_menu = None;
                } else {
                    let popover_w = 330.0_f32;
                    let max_x = (self.window_size.width - popover_w - 12.0).max(12.0);
                    let anchor_x = (self.cursor_position.x - popover_w + 22.0).clamp(12.0, max_x);
                    self.context_menu = Some(ContextMenuState {
                        kind: ContextMenuKind::ViewPopover,
                        position: iced::Point::new(
                            anchor_x,
                            Spacing::TITLEBAR_HEIGHT + Spacing::NAVBAR_HEIGHT + 4.0,
                        ),
                        send_to_open: false,
                    });
                }
                Task::none()
            }
            Message::SetGridCardWidthSlider(raw_width) => {
                let is_detail = self
                    .current_tab()
                    .is_some_and(|t| t.view_mode == ViewMode::DetailTable);
                if is_detail {
                    let next = views::virtualized::clamp_detail_icon_size(raw_width);
                    if (next - self.config.detail_icon_size).abs() < 0.5 {
                        return Task::none();
                    }
                    self.config.detail_icon_size = next;
                } else {
                    let next = views::virtualized::clamp_grid_card_width(raw_width);
                    if (next - self.config.grid_card_width).abs() < 0.5 {
                        return Task::none();
                    }
                    self.config.grid_card_width = next;
                }
                self.grid_zoom_dirty = true;
                self.zoom_save_seq = self.zoom_save_seq.wrapping_add(1);
                let seq = self.zoom_save_seq;
                let thumbs = self.queue_visible_thumbnails();
                let save_debounce = Task::perform(
                    async move {
                        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                        seq
                    },
                    Message::FlushZoomConfig,
                );
                Task::batch([thumbs, save_debounce])
            }
            Message::ToggleShowFileExtensions => {
                self.config.show_file_extensions = !self.config.show_file_extensions;
                self.persist_config_task()
            }
            Message::UseSystemTheme => {
                self.config.theme_customized = false;
                let detect = system::theme().map(Message::SystemThemeDetected);
                let persist = self.persist_config_task();
                Task::batch([detect, persist])
            }
            Message::SetDarkStyle(style) => {
                self.config.dark_style = style;
                self.persist_config_task()
            }
            Message::SetAccentColor(accent) => {
                self.config.accent_color = accent;
                self.persist_config_task()
            }
            Message::SetSurfaceTint(tint) => {
                self.config.surface_tint = tint;
                self.persist_config_task()
            }
            Message::SetUiFont(font) => {
                self.config.ui_font = font;
                self.persist_config_task()
            }
            Message::SetUiScale(scale) => {
                self.config.ui_scale = scale.clamp(0.85, 1.35);
                self.canvas_viewport_width = None;
                if let Some(split) = &mut self.split_view {
                    split.right_viewport_width = None;
                }
                self.persist_config_task()
            }
            Message::SetListDensity(density) => {
                self.config.list_density = density;
                self.persist_config_task()
            }
            Message::SetIconThemeMode(mode) => {
                if self.config.icon_theme_mode == mode {
                    return Task::none();
                }
                self.update(Message::ToggleSystemIcons)
            }
            Message::CanvasWallpaperDraftChanged(draft) => {
                self.canvas_wallpaper_draft = draft;
                Task::none()
            }
            Message::ApplyCanvasWallpaper(target) => {
                let path = target.or_else(|| {
                    let trimmed = self.canvas_wallpaper_draft.trim();
                    (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
                });
                match path {
                    Some(p) => {
                        self.canvas_wallpaper_draft = p.to_string_lossy().into_owned();
                        self.config.canvas_wallpaper_path = Some(p.clone());
                        Task::batch([self.persist_config_task(), load_canvas_wallpaper_task(p)])
                    }
                    None => {
                        self.canvas_wallpaper_draft.clear();
                        self.config.canvas_wallpaper_path = None;
                        self.canvas_wallpaper_handle = None;
                        self.persist_config_task()
                    }
                }
            }
            Message::ClearCanvasWallpaper => {
                self.canvas_wallpaper_draft.clear();
                self.config.canvas_wallpaper_path = None;
                self.canvas_wallpaper_handle = None;
                self.persist_config_task()
            }
            Message::UseSelectedImageAsWallpaper => {
                let selected_img = self
                    .current_tab()
                    .and_then(|t| t.selection.single_selected(&t.visible_entries))
                    .filter(|e| {
                        !e.kind.is_dir_like()
                            && fm_preview::is_image_extension(e.extension.as_deref())
                    })
                    .map(|e| e.path.clone());
                if let Some(path) = selected_img {
                    self.canvas_wallpaper_draft = path.to_string_lossy().into_owned();
                    self.config.canvas_wallpaper_path = Some(path.clone());
                    return Task::batch([
                        self.persist_config_task(),
                        load_canvas_wallpaper_task(path),
                    ]);
                }
                Task::none()
            }
            Message::CanvasWallpaperLoaded(path, handle) => {
                if self.config.canvas_wallpaper_path == path {
                    self.canvas_wallpaper_handle = handle;
                }
                Task::none()
            }
            Message::SetCanvasWallpaperScrim(alpha) => {
                self.config.canvas_wallpaper_scrim = alpha.clamp(0.55, 0.96);
                self.persist_config_task()
            }
            Message::ResetLayout => {
                self.config.reset_layout();
                self.canvas_viewport_width = None;
                if let Some(split) = &mut self.split_view {
                    split.right_viewport_width = None;
                }
                Task::batch([self.persist_config_task(), self.queue_visible_thumbnails()])
            }
            Message::ResetAppearance => {
                self.config.reset_appearance();
                self.canvas_wallpaper_handle = None;
                self.canvas_wallpaper_draft.clear();
                self.canvas_viewport_width = None;
                if let Some(split) = &mut self.split_view {
                    split.right_viewport_width = None;
                }
                let detect = system::theme().map(Message::SystemThemeDetected);
                let persist = self.persist_config_task();
                let vibrancy = apply_window_vibrancy(self.main_window_id, self.config.theme);
                let thumbs = self.queue_visible_thumbnails();
                Task::batch([detect, persist, vibrancy, thumbs])
            }
            Message::EnterLayoutEditMode => {
                self.prefs_open = false;
                self.context_menu = None;
                self.breadcrumb_menu = None;
                self.layout_drag = None;
                self.layout_drop_target = None;
                self.layout_edit_draft = Some(self.config.ui_layout.clone().sanitized());
                Task::none()
            }
            Message::ConfirmLayoutEdit => {
                self.layout_drag = None;
                self.layout_drop_target = None;
                if let Some(draft) = self.layout_edit_draft.take() {
                    self.config.ui_layout = draft.sanitized();
                    self.canvas_viewport_width = None;
                    if let Some(split) = &mut self.split_view {
                        split.right_viewport_width = None;
                    }
                    return self.persist_config_task();
                }
                Task::none()
            }
            Message::CancelLayoutEdit => {
                self.layout_edit_draft = None;
                self.layout_drag = None;
                self.layout_drop_target = None;
                self.canvas_viewport_width = None;
                if let Some(split) = &mut self.split_view {
                    split.right_viewport_width = None;
                }
                Task::none()
            }
            Message::ResetLayoutEditDraft => {
                self.layout_drag = None;
                self.layout_drop_target = None;
                if self.layout_edit_draft.is_some() {
                    self.layout_edit_draft = Some(UiLayoutConfig::default());
                }
                Task::none()
            }
            Message::LayoutToggleFooter => {
                if let Some(draft) = &mut self.layout_edit_draft {
                    draft.show_footer = !draft.show_footer;
                }
                Task::none()
            }
            Message::LayoutDragStart(drag) => {
                if self.layout_edit_draft.is_some() {
                    self.layout_drag = Some(drag);
                    self.layout_drop_target = None;
                }
                Task::none()
            }
            Message::LayoutDropTargetEnter(target) => {
                if self.layout_drag.is_some() {
                    self.layout_drop_target = Some(target);
                }
                Task::none()
            }
            Message::LayoutDropTargetExit(target) => {
                if self.layout_drop_target.as_ref() == Some(&target) {
                    self.layout_drop_target = None;
                }
                Task::none()
            }
            Message::SystemThemeDetected(mode) => {
                if !self.config.theme_customized {
                    self.config.theme = match mode {
                        iced::theme::Mode::Light => ThemePreset::AetherLight,
                        iced::theme::Mode::Dark | iced::theme::Mode::None => {
                            ThemePreset::ObsidianFlow
                        }
                    };
                    return apply_window_vibrancy(self.main_window_id, self.config.theme);
                }
                Task::none()
            }
            Message::OpenLanguageMenu => {
                self.breadcrumb_menu = None;
                let is_open = matches!(
                    self.context_menu.as_ref().map(|m| &m.kind),
                    Some(ContextMenuKind::LanguageMenu)
                );
                if is_open {
                    self.context_menu = None;
                } else {
                    self.context_menu = Some(ContextMenuState {
                        kind: ContextMenuKind::LanguageMenu,
                        position: self.cursor_position,
                        send_to_open: false,
                    });
                }
                Task::none()
            }
            Message::SetLanguage(lang) => {
                self.context_menu = None;
                self.config.language = lang;
                self.config.language_customized = true;
                self.persist_config_task()
            }
            Message::UseSystemLanguage => {
                self.context_menu = None;
                self.config.language_customized = false;
                self.config.language = Language::detect_system();
                self.persist_config_task()
            }
            Message::ToggleSidebar => {
                self.config.sidebar_collapsed = !self.config.sidebar_collapsed;
                self.canvas_viewport_width = None;
                self.persist_config_task()
            }
            Message::ToggleInspector => {
                self.config.show_inspector = !self.config.show_inspector;
                self.canvas_viewport_width = None;
                let persist = self.persist_config_task();
                if self.config.show_inspector {
                    let single = self
                        .current_tab()
                        .and_then(|t| t.selection.single_selected(&t.visible_entries))
                        .cloned();
                    let side = self.dispatch_selection_side_effects(single.as_ref());
                    return Task::batch([persist, side]);
                }
                persist
            }
            Message::ToggleHeroCard => {
                self.config.show_hero_card = !self.config.show_hero_card;
                self.persist_config_task()
            }
            Message::ToggleQuickLook => {
                self.context_menu = None;
                let single = self
                    .current_tab()
                    .and_then(|t| t.selection.single_selected(&t.visible_entries))
                    .cloned();
                if self.quicklook_open && !self.quicklook_minimized {
                    return self.update(Message::CloseQuickLook);
                }
                if self.quicklook_open && self.quicklook_minimized {
                    let same_or_none = single.as_ref().is_none_or(|e| {
                        self.active_quicklook_path()
                            .is_some_and(|p| p == e.path.as_path())
                    });
                    if same_or_none {
                        return self.update(Message::RestoreQuickLook);
                    }
                    // Se o minimizado for texto com edições não salvas, restaura para confirmação segura.
                    if self.quicklook_text.as_ref().is_some_and(|t| t.dirty) {
                        self.quicklook_minimized = false;
                        if let Some(t) = &mut self.quicklook_text {
                            t.pending_action = Some(QuickLookPendingAction::Close);
                        }
                        return Task::none();
                    }
                    if let Some(entry) = single {
                        self.force_close_quicklook();
                        self.quicklook_open = true;
                        self.quicklook_minimized = false;
                        return self.maybe_load_preview(Some(&entry));
                    }
                    return self.update(Message::RestoreQuickLook);
                }
                if let Some(entry) = single {
                    self.quicklook_open = true;
                    self.quicklook_minimized = false;
                    self.quicklook_modal_size = None;
                    self.quicklook_modal_offset = None;
                    return self.maybe_load_preview(Some(&entry));
                }
                Task::none()
            }
            Message::CloseQuickLook => {
                if let Some(ql_text) = &mut self.quicklook_text
                    && ql_text.dirty
                {
                    self.quicklook_minimized = false;
                    ql_text.pending_action = Some(QuickLookPendingAction::Close);
                    return Task::none();
                }
                self.force_close_quicklook();
                Task::none()
            }
            Message::MinimizeQuickLook => {
                if self.quicklook_open {
                    self.quicklook_minimized = true;
                    self.dragging_quicklook_modal = None;
                    self.resizing_quicklook_modal = None;
                    if let Some(video) = &self.quicklook_video
                        && let Some(player) = &video.player
                    {
                        player.set_minimized(true);
                    }
                }
                Task::none()
            }
            Message::RestoreQuickLook => {
                if self.quicklook_open {
                    self.quicklook_minimized = false;
                    if let Some(video) = &self.quicklook_video
                        && let Some(player) = &video.player
                    {
                        player.set_minimized(false);
                    }
                }
                Task::none()
            }
            Message::StartDragQuickLook => {
                if self.quicklook_open && !self.quicklook_minimized {
                    let (x, y, _, _) = self.effective_quicklook_rect();
                    self.dragging_quicklook_modal = Some((self.cursor_position, x, y));
                }
                Task::none()
            }
            Message::StartResizeQuickLook => {
                if self.quicklook_open && !self.quicklook_minimized {
                    let (x, y, w, h) = self.effective_quicklook_rect();
                    self.resizing_quicklook_modal = Some((self.cursor_position, x, y, w, h));
                }
                Task::none()
            }
            Message::QuickLookVideoLoaded {
                request_id,
                path,
                result,
            } => {
                if request_id != self.preview_request_id || !self.quicklook_open {
                    if let Ok(player) = result {
                        player.stop();
                    }
                    return Task::none();
                }
                let Some(video) = &mut self.quicklook_video else {
                    if let Ok(player) = result {
                        player.stop();
                    }
                    return Task::none();
                };
                if video.path != path {
                    if let Ok(player) = result {
                        player.stop();
                    }
                    return Task::none();
                }
                video.loading = false;
                match result {
                    Ok(player) => {
                        let meta = player.meta();
                        video.duration_secs = meta.duration_secs;
                        video.width = meta.width;
                        video.height = meta.height;
                        video.format_label = meta.format_label;
                        video.is_playing = true;
                        video.is_muted = false;
                        video.position_secs = 0.0;
                        video.error = None;
                        player.set_minimized(self.quicklook_minimized);
                        video.player = Some(player);
                    }
                    Err(err) => {
                        video.is_playing = false;
                        video.error = Some(err);
                    }
                }
                Task::none()
            }
            Message::QuickLookVideoTogglePlayPause => {
                if let Some(video) = &mut self.quicklook_video
                    && let Some(player) = &video.player
                {
                    player.toggle_play_pause();
                    video.is_playing = !video.is_playing;
                }
                Task::none()
            }
            Message::QuickLookVideoToggleMute => {
                if let Some(video) = &mut self.quicklook_video
                    && let Some(player) = &video.player
                {
                    player.toggle_mute();
                    video.is_muted = !video.is_muted;
                }
                Task::none()
            }
            Message::QuickLookVideoSeek(target_secs) => {
                if let Some(video) = &mut self.quicklook_video
                    && let Some(player) = &video.player
                {
                    let clamped = target_secs.clamp(0.0, video.duration_secs.max(0.0));
                    video.position_secs = clamped;
                    player.seek(clamped);
                }
                Task::none()
            }
            Message::QuickLookVideoPrevClip => {
                let restart_only = self
                    .quicklook_video
                    .as_ref()
                    .is_some_and(|v| v.position_secs > 3.0 && v.player.is_some());
                if restart_only {
                    return self.update(Message::QuickLookVideoSeek(0.0));
                }
                let next_idx = self
                    .quicklook_video
                    .as_ref()
                    .and_then(|v| carousel_step_index(v.current_index, v.playlist.len(), -1));
                if let Some(idx) = next_idx {
                    return self.switch_quicklook_video_clip(idx);
                }
                Task::none()
            }
            Message::QuickLookVideoNextClip => {
                let next_idx = self
                    .quicklook_video
                    .as_ref()
                    .and_then(|v| carousel_step_index(v.current_index, v.playlist.len(), 1));
                if let Some(idx) = next_idx {
                    return self.switch_quicklook_video_clip(idx);
                }
                Task::none()
            }
            Message::QuickLookVideoTick => {
                let mut auto_advance = false;
                if let Some(video) = &mut self.quicklook_video
                    && let Some(player) = &video.player
                {
                    let snap = player.snapshot(video.last_frame_seq);
                    video.position_secs = snap.position_secs;
                    if snap.duration_secs > 0.0 {
                        video.duration_secs = snap.duration_secs;
                    }
                    video.is_playing = snap.is_playing;
                    video.is_muted = snap.is_muted;
                    if let Some((seq, rgba)) = snap.frame {
                        video.last_frame_seq = seq;
                        video.frame_handle = Some(image::Handle::from_rgba(
                            rgba.width,
                            rgba.height,
                            rgba.pixels.clone(),
                        ));
                    }
                    if snap.finished {
                        if video.current_index + 1 < video.playlist.len() {
                            auto_advance = true;
                        } else {
                            video.is_playing = false;
                        }
                    }
                }
                if auto_advance {
                    return self.update(Message::QuickLookVideoNextClip);
                }
                Task::none()
            }
            Message::QuickLookAudioLoaded {
                request_id,
                path,
                result,
            } => {
                if request_id != self.preview_request_id || !self.quicklook_open {
                    if let Ok(player) = result {
                        player.stop();
                    }
                    return Task::none();
                }
                let Some(audio) = &mut self.quicklook_audio else {
                    if let Ok(player) = result {
                        player.stop();
                    }
                    return Task::none();
                };
                if audio.path != path {
                    if let Ok(player) = result {
                        player.stop();
                    }
                    return Task::none();
                }
                audio.loading = false;
                match result {
                    Ok(player) => {
                        let meta = player.meta();
                        audio.duration_secs = meta.duration.map(|d| d.as_secs_f32()).unwrap_or(0.0);
                        audio.sample_rate = meta.sample_rate;
                        audio.channels = meta.channels;
                        audio.format_label = meta.format_label;
                        audio.is_playing = true;
                        audio.position_secs = 0.0;
                        audio.error = None;
                        audio.player = Some(player);
                    }
                    Err(err) => {
                        audio.is_playing = false;
                        audio.error = Some(err);
                    }
                }
                Task::none()
            }
            Message::QuickLookAudioTogglePlayPause => {
                if let Some(audio) = &mut self.quicklook_audio
                    && let Some(player) = &audio.player
                {
                    player.toggle_play_pause();
                    audio.is_playing = !audio.is_playing;
                }
                Task::none()
            }
            Message::QuickLookAudioSeek(target_secs) => {
                if let Some(audio) = &mut self.quicklook_audio
                    && let Some(player) = &audio.player
                {
                    let clamped = target_secs.clamp(0.0, audio.duration_secs.max(0.0));
                    audio.position_secs = clamped;
                    player.seek(Duration::from_secs_f32(clamped));
                }
                Task::none()
            }
            Message::QuickLookAudioPrevTrack => {
                let restart_only = self
                    .quicklook_audio
                    .as_ref()
                    .is_some_and(|a| a.position_secs > 3.0 && a.player.is_some());
                if restart_only {
                    return self.update(Message::QuickLookAudioSeek(0.0));
                }
                let next_idx = self
                    .quicklook_audio
                    .as_ref()
                    .filter(|a| a.current_index > 0)
                    .map(|a| a.current_index - 1);
                if let Some(idx) = next_idx {
                    return self.switch_quicklook_audio_track(idx);
                }
                Task::none()
            }
            Message::QuickLookAudioNextTrack => {
                let next_idx = self
                    .quicklook_audio
                    .as_ref()
                    .filter(|a| a.current_index + 1 < a.playlist.len())
                    .map(|a| a.current_index + 1);
                if let Some(idx) = next_idx {
                    return self.switch_quicklook_audio_track(idx);
                }
                Task::none()
            }
            Message::QuickLookAudioTick => {
                let mut auto_advance = false;
                if let Some(audio) = &mut self.quicklook_audio
                    && let Some(player) = &audio.player
                {
                    let snap = player.snapshot();
                    audio.position_secs = snap.position.as_secs_f32();
                    if let Some(dur) = snap.duration {
                        audio.duration_secs = dur.as_secs_f32();
                    }
                    audio.is_playing = snap.is_playing;
                    if snap.finished && audio.current_index + 1 < audio.playlist.len() {
                        auto_advance = true;
                    }
                }
                if auto_advance {
                    return self.update(Message::QuickLookAudioNextTrack);
                }
                Task::none()
            }
            Message::CanvasScrolled {
                pane,
                offset_y,
                viewport_height,
                viewport_width,
            } => {
                match pane {
                    SplitPane::Left => {
                        self.canvas_scroll_y = offset_y;
                        if viewport_height > 0.0 {
                            self.canvas_viewport_height = viewport_height;
                        }
                        if viewport_width > 0.0 {
                            self.canvas_viewport_width = Some(viewport_width);
                        }
                    }
                    SplitPane::Right => {
                        if let Some(split) = &mut self.split_view {
                            split.right_scroll_y = offset_y;
                            if viewport_height > 0.0 {
                                split.right_viewport_height = viewport_height;
                            }
                            if viewport_width > 0.0 {
                                split.right_viewport_width = Some(viewport_width);
                            }
                        }
                    }
                }
                if let Some(m) = self.marquee_auto_scroll
                    && m.pane == pane
                {
                    let current_y = (m.cursor_local_y + offset_y).max(0.0);
                    let rect = views::virtualized::ContentRect::from_points(
                        m.anchor_x,
                        m.anchor_y,
                        m.current_x,
                        current_y,
                    );
                    self.apply_marquee_rect(rect, m.viewport_width, m.additive);
                }
                self.queue_visible_thumbnails()
            }
            Message::DrivesLoaded(res) => {
                if let Ok(drives) = res {
                    self.drives = drives;
                }
                self.queue_visible_system_icons()
            }
            Message::DirectoryLoaded {
                tab_id,
                request_id,
                result,
                volume_space,
            } => {
                let mut tasks = Vec::new();
                let mut pending_selected_entry = None;
                let mut scroll_to_pane_idx: Option<(SplitPane, usize)> = None;
                let active_id = self.active_tab_id();
                let loaded_pane: Option<SplitPane> = if tab_id == self.active_tab {
                    Some(SplitPane::Left)
                } else if self
                    .split_view
                    .as_ref()
                    .is_some_and(|s| s.right_tab.id == tab_id)
                {
                    Some(SplitPane::Right)
                } else {
                    None
                };
                let is_visible_pane = loaded_pane.is_some();

                let mut sync_vaults = false;
                if let Some(tab) = find_tab_mut_parts(&mut self.tabs, &mut self.split_view, tab_id)
                {
                    // Descarta respostas obsoletas de navegações canceladas.
                    if tab.active_request_id != request_id {
                        return Task::none();
                    }
                    tab.is_loading = false;
                    tab.telemetry.volume_space = volume_space;

                    match result {
                        Ok(snapshot) => {
                            self.tab_locked_vaults.remove(&tab_id);
                            sync_vaults = true;
                            tab.last_error = None;
                            tab.fs_type = snapshot.fs_type;
                            let prev_counts: HashMap<PathBuf, u32> = tab
                                .raw_entries
                                .iter()
                                .filter_map(|e| e.child_count.map(|c| (e.path.clone(), c)))
                                .collect();
                            let mut entries = snapshot.entries;
                            if !prev_counts.is_empty() {
                                for entry in &mut entries {
                                    if let Some(&count) = prev_counts.get(&entry.path) {
                                        entry.child_count = Some(count);
                                    }
                                }
                            }
                            tab.raw_entries = entries;
                            apply_tab_filter(tab);
                            tab.title = display_tab_title(&tab.current_path);

                            let tab_pending_batch = self
                                .pending_tab_select_paths
                                .remove(&tab_id)
                                .unwrap_or_default();
                            if !tab_pending_batch.is_empty() {
                                let matched_indices = match_transferred_entries(
                                    &tab.visible_entries,
                                    &tab_pending_batch,
                                );
                                if !matched_indices.is_empty() {
                                    tab.selection.selected_ids.clear();
                                    for &idx in &matched_indices {
                                        tab.selection
                                            .selected_ids
                                            .insert(tab.visible_entries[idx].id);
                                    }
                                    let first_idx = matched_indices[0];
                                    tab.selection.anchor = Some(first_idx);
                                    tab.selection.focused = Some(first_idx);
                                    let single = (matched_indices.len() == 1)
                                        .then(|| tab.visible_entries[first_idx].clone());
                                    tab.selected_telemetry =
                                        single.as_ref().map(basic_file_telemetry);
                                    if tab_id == active_id {
                                        pending_selected_entry = single;
                                    }
                                    if let Some(pane) = loaded_pane {
                                        scroll_to_pane_idx = Some((pane, first_idx));
                                    } else {
                                        self.pending_tab_scroll_to_focus.insert(tab_id);
                                    }
                                }
                            } else if tab_id == active_id {
                                let pending_batch = std::mem::take(&mut self.pending_select_paths);
                                if !pending_batch.is_empty() {
                                    let target_set: HashSet<&PathBuf> =
                                        pending_batch.iter().collect();
                                    tab.selection.selected_ids.clear();
                                    let mut first_idx = None;
                                    for (idx, entry) in tab.visible_entries.iter().enumerate() {
                                        if target_set.contains(&entry.path) {
                                            tab.selection.selected_ids.insert(entry.id);
                                            if first_idx.is_none() {
                                                first_idx = Some(idx);
                                            }
                                        }
                                    }
                                    tab.selection.anchor = first_idx;
                                    tab.selection.focused = first_idx;
                                    if let Some(idx) = first_idx {
                                        let single = (tab.selection.selected_ids.len() == 1)
                                            .then(|| tab.visible_entries[idx].clone());
                                        tab.selected_telemetry =
                                            single.as_ref().map(basic_file_telemetry);
                                        pending_selected_entry = single;
                                        if let Some(pane) = loaded_pane {
                                            scroll_to_pane_idx = Some((pane, idx));
                                        }
                                    }
                                    self.pending_select_path = None;
                                } else if let Some(target_path) = self.pending_select_path.take()
                                    && let Some(idx) = tab
                                        .visible_entries
                                        .iter()
                                        .position(|e| e.path == target_path)
                                {
                                    tab.selection.select_single(idx, &tab.visible_entries);
                                    let single = tab
                                        .selection
                                        .single_selected(&tab.visible_entries)
                                        .cloned();
                                    tab.selected_telemetry =
                                        single.as_ref().map(basic_file_telemetry);
                                    pending_selected_entry = single;
                                    if let Some(pane) = loaded_pane {
                                        scroll_to_pane_idx = Some((pane, idx));
                                    }
                                }
                            }

                            let cancel = self.tab_cancels.get(&tab_id).cloned().unwrap_or_default();
                            let dir_path = tab.current_path.clone();
                            tasks.push(Task::perform(
                                {
                                    let cancel = cancel.clone();
                                    let dir_path = dir_path.clone();
                                    async move {
                                        let branch =
                                            fm_telemetry::detect_git_branch(&dir_path, cancel)
                                                .await;
                                        (tab_id, request_id, branch)
                                    }
                                },
                                |(tab_id, request_id, branch)| Message::GitBranchReady {
                                    tab_id,
                                    request_id,
                                    branch,
                                },
                            ));

                            let is_inside_vault = tab.fs_type.as_deref() == Some("VagnarokVault");
                            if fm_fs::archive::split_archive_path(&dir_path).is_none()
                                && !fm_core::is_virtual_readonly_dir(&dir_path)
                                && !is_inside_vault
                            {
                                let meta_cache = self.metadata_cache.clone();
                                let cancel_size = cancel.clone();
                                let size_dir = dir_path.clone();
                                tasks.push(Task::perform(
                                    async move {
                                        let size = fm_telemetry::compute_folder_size_cached(
                                            size_dir,
                                            meta_cache,
                                            cancel_size,
                                        )
                                        .await;
                                        (tab_id, request_id, size)
                                    },
                                    |(tab_id, request_id, size)| Message::FolderSizeReady {
                                        tab_id,
                                        request_id,
                                        size,
                                    },
                                ));
                            }

                            let child_dirs: Vec<PathBuf> = if is_inside_vault {
                                Vec::new()
                            } else {
                                tab.visible_entries
                                    .iter()
                                    .filter(|e| e.kind.is_dir_like() && !e.is_vault)
                                    .take(256)
                                    .map(|e| e.path.clone())
                                    .collect()
                            };
                            if !is_inside_vault {
                                let note_paths: Vec<PathBuf> =
                                    tab.raw_entries.iter().map(|e| e.path.clone()).collect();
                                let notes_store = Arc::clone(&self.notes_store);
                                let notes_mode = self.config.notes_storage_mode;
                                let notes_dir = dir_path.clone();
                                tasks.push(Task::perform(
                                    async move {
                                        tokio::task::spawn_blocking(move || {
                                            notes_store.load_directory_notes(
                                                &notes_dir,
                                                &note_paths,
                                                notes_mode,
                                            )
                                        })
                                        .await
                                        .unwrap_or_default()
                                    },
                                    |notes| Message::DirectoryNotesLoaded { notes },
                                ));
                            }
                            if !child_dirs.is_empty() {
                                let meta_cache = self.metadata_cache.clone();
                                tasks.push(Task::perform(
                                    async move {
                                        let counts = fm_telemetry::count_direct_children_cached(
                                            child_dirs, meta_cache, cancel,
                                        )
                                        .await;
                                        (tab_id, request_id, counts)
                                    },
                                    |(tab_id, request_id, counts)| Message::ChildCountsReady {
                                        tab_id,
                                        request_id,
                                        counts,
                                    },
                                ));
                            }
                        }
                        Err(FsError::Cancelled) => {}
                        Err(FsError::VaultLocked(vault_root)) => {
                            sync_vaults = true;
                            self.tab_locked_vaults.insert(tab_id, vault_root);
                            tab.raw_entries.clear();
                            tab.visible_entries.clear();
                            tab.selection.clear();
                            tab.last_error = None;
                            tab.selected_telemetry = None;
                        }
                        Err(err) => {
                            self.tab_locked_vaults.remove(&tab_id);
                            tab.raw_entries.clear();
                            tab.visible_entries.clear();
                            tab.selection.clear();
                            tab.last_error = Some(err.to_string());
                        }
                    }
                }
                if sync_vaults {
                    self.sync_unlocked_vaults_cache();
                }

                if let Some((pane, idx)) = scroll_to_pane_idx {
                    tasks.push(self.scroll_pane_entry_into_view(pane, idx, true));
                }

                if pending_selected_entry.is_some() {
                    tasks.push(
                        self.dispatch_selection_side_effects(pending_selected_entry.as_ref()),
                    );
                } else if is_visible_pane {
                    tasks.push(self.queue_visible_thumbnails());
                }

                Task::batch(tasks)
            }
            Message::TextPreviewLoaded {
                request_id,
                path,
                data,
                read_only_file,
            } => {
                if request_id != self.preview_request_id {
                    return Task::none();
                }
                let snippet = data.as_ref().map(|d| d.content.clone());
                if let Some(preview) = &data {
                    self.quicklook_editor = text_editor::Content::with_text(&preview.content);
                    self.quicklook_extension = path
                        .extension()
                        .map(|e| e.to_string_lossy().to_ascii_lowercase())
                        .unwrap_or_else(|| "txt".to_owned());
                    let original_editor_text = self.quicklook_editor.text();
                    let had_crlf = preview.content.contains("\r\n");
                    let had_trailing_newline = preview.content.ends_with('\n');
                    let is_in_vault = self.active_vault_root_for_path(&path).is_some()
                        || fm_core::is_inside_vault_path(&path);
                    let is_in_archive = fm_fs::archive::is_inside_archive_path(&path);
                    let is_virtual = fm_core::is_virtual_readonly_dir(&path);
                    let read_only_reason = if is_in_vault {
                        Some(QuickLookTextReadOnly::Vault)
                    } else if is_in_archive {
                        Some(QuickLookTextReadOnly::Archive)
                    } else if is_virtual {
                        Some(QuickLookTextReadOnly::Virtual)
                    } else if preview.truncated {
                        Some(QuickLookTextReadOnly::Truncated)
                    } else if preview.lossy_utf8 {
                        Some(QuickLookTextReadOnly::NonUtf8)
                    } else if read_only_file {
                        Some(QuickLookTextReadOnly::ReadOnlyFile)
                    } else {
                        None
                    };
                    if let Some(ql_text) = &mut self.quicklook_text
                        && ql_text.path == path
                    {
                        ql_text.original_editor_text = original_editor_text;
                        ql_text.had_crlf = had_crlf;
                        ql_text.had_trailing_newline = had_trailing_newline;
                        ql_text.dirty = false;
                        ql_text.saving = false;
                        ql_text.saved_feedback = false;
                        ql_text.loading = false;
                        ql_text.is_binary = false;
                        ql_text.read_only_reason = read_only_reason;
                        ql_text.save_error = None;
                        ql_text.pending_action = None;
                    }
                } else {
                    self.quicklook_editor = text_editor::Content::new();
                    self.quicklook_extension.clear();
                    if let Some(ql_text) = &mut self.quicklook_text
                        && ql_text.path == path
                    {
                        ql_text.original_editor_text.clear();
                        ql_text.dirty = false;
                        ql_text.saving = false;
                        ql_text.saved_feedback = false;
                        ql_text.loading = false;
                        ql_text.is_binary = true;
                        ql_text.save_error = None;
                        ql_text.pending_action = None;
                    }
                }
                if let Some(tab) = self.current_tab_mut()
                    && let Some(selected) = tab.selection.single_selected(&tab.visible_entries)
                    && selected.path == path
                {
                    let mut tel = tab
                        .selected_telemetry
                        .clone()
                        .unwrap_or_else(|| basic_file_telemetry(selected));
                    tel.preview_snippet = snippet;
                    tab.selected_telemetry = Some(tel);
                }
                Task::none()
            }
            Message::QuickLookTextSave => {
                let Some(ql_text) = &mut self.quicklook_text else {
                    return Task::none();
                };
                if ql_text.loading
                    || ql_text.saving
                    || ql_text.is_binary
                    || ql_text.read_only_reason.is_some()
                    || !ql_text.dirty
                {
                    return Task::none();
                }
                let editor_text = self.quicklook_editor.text();
                let payload = normalize_editor_text_for_save(
                    &editor_text,
                    ql_text.had_trailing_newline,
                    ql_text.had_crlf,
                );
                ql_text.saving = true;
                ql_text.save_error = None;
                ql_text.saved_feedback = false;
                let path = ql_text.path.clone();
                let req_id = self.preview_request_id;
                let vfs = Arc::clone(&self.vfs);
                Task::perform(
                    async move {
                        let res = vfs
                            .write_bytes(&path, payload.into_bytes())
                            .await
                            .map_err(|e| e.to_string());
                        (req_id, path, editor_text, res)
                    },
                    |(request_id, path, saved_editor_text, result)| Message::QuickLookTextSaved {
                        request_id,
                        path,
                        saved_editor_text,
                        result,
                    },
                )
            }
            Message::QuickLookTextSaved {
                request_id,
                path,
                saved_editor_text,
                result,
            } => {
                if request_id != self.preview_request_id {
                    return Task::none();
                }
                let mut follow_up: Option<QuickLookPendingAction> = None;
                if let Some(ql_text) = &mut self.quicklook_text
                    && ql_text.path == path
                {
                    ql_text.saving = false;
                    match result {
                        Ok(()) => {
                            ql_text.original_editor_text = saved_editor_text.clone();
                            ql_text.dirty =
                                self.quicklook_editor.text() != ql_text.original_editor_text;
                            ql_text.save_error = None;
                            ql_text.saved_feedback = !ql_text.dirty;
                            if !ql_text.dirty {
                                follow_up = ql_text.pending_action.take();
                            }
                            if let Some(tab) = self.current_tab_mut()
                                && let Some(selected) =
                                    tab.selection.single_selected(&tab.visible_entries)
                                && selected.path == path
                                && let Some(tel) = &mut tab.selected_telemetry
                            {
                                tel.preview_snippet = Some(saved_editor_text);
                            }
                        }
                        Err(err) => {
                            ql_text.save_error = Some(err);
                            ql_text.saved_feedback = false;
                            ql_text.pending_action = None;
                        }
                    }
                }
                if let Some(action) = follow_up {
                    return self.execute_quicklook_pending_action(action);
                }
                Task::none()
            }
            Message::QuickLookTextDiscard => {
                if let Some(ql_text) = &mut self.quicklook_text {
                    if ql_text.saving {
                        return Task::none();
                    }
                    let restored = normalize_editor_text_for_save(
                        &ql_text.original_editor_text,
                        ql_text.had_trailing_newline,
                        false,
                    );
                    self.quicklook_editor = text_editor::Content::with_text(&restored);
                    ql_text.original_editor_text = self.quicklook_editor.text();
                    ql_text.dirty = false;
                    ql_text.save_error = None;
                    ql_text.saved_feedback = false;
                    ql_text.pending_action = None;
                }
                Task::none()
            }
            Message::QuickLookTextStep(delta) => {
                let Some(ql_text) = &mut self.quicklook_text else {
                    return Task::none();
                };
                if ql_text.saving || ql_text.playlist.len() <= 1 {
                    return Task::none();
                }
                if ql_text.dirty {
                    ql_text.pending_action = Some(QuickLookPendingAction::Step(delta));
                    return Task::none();
                }
                let Some(next_idx) =
                    carousel_step_index(ql_text.current_index, ql_text.playlist.len(), delta)
                else {
                    return Task::none();
                };
                self.switch_quicklook_text_index(next_idx)
            }
            Message::QuickLookTextConfirmPending { save } => {
                if save {
                    return self.update(Message::QuickLookTextSave);
                }
                let pending = self.quicklook_text.as_mut().and_then(|t| {
                    t.dirty = false;
                    t.save_error = None;
                    t.pending_action.take()
                });
                if let Some(action) = pending {
                    return self.execute_quicklook_pending_action(action);
                }
                Task::none()
            }
            Message::QuickLookTextCancelPending => {
                if let Some(ql_text) = &mut self.quicklook_text {
                    ql_text.pending_action = None;
                }
                Task::none()
            }
            Message::QuickLookImageLoaded {
                request_id,
                path,
                decoded,
            } => {
                if request_id != self.preview_request_id {
                    return Task::none();
                }
                self.quicklook_image = decoded.as_ref().map(|d| {
                    (
                        path.clone(),
                        image::Handle::from_rgba(
                            d.rgba.width,
                            d.rgba.height,
                            d.rgba.pixels.clone(),
                        ),
                    )
                });
                if let Some(img_view) = &mut self.quicklook_image_view
                    && img_view.path == path
                {
                    img_view.loading = false;
                    if let Some(d) = decoded {
                        img_view.natural_width = d.natural_width;
                        img_view.natural_height = d.natural_height;
                        img_view.aspect = if d.natural_height > 0 {
                            (d.natural_width as f32 / d.natural_height as f32).clamp(0.1, 10.0)
                        } else {
                            1.0
                        };
                        img_view.error = false;
                    } else {
                        img_view.error = true;
                    }
                }
                Task::none()
            }
            Message::QuickLookImageZoom(delta) => {
                let Some(img_view) = &mut self.quicklook_image_view else {
                    return Task::none();
                };
                if img_view.loading || img_view.error {
                    return Task::none();
                }
                let next_zoom = if delta == 0.0 {
                    1.0
                } else {
                    (img_view.zoom_scale + delta).clamp(0.5, 4.0)
                };
                if (next_zoom - img_view.zoom_scale).abs() < 0.005 {
                    return Task::none();
                }
                img_view.zoom_scale = next_zoom;
                if (next_zoom - 1.0).abs() < 0.005 {
                    return operation::snap_to(quicklook_image_scroll_id(), RelativeOffset::START);
                }
                Task::none()
            }
            Message::QuickLookImageWheelZoom(delta) => {
                let zoom_delta = pdf_wheel_zoom_delta(delta);
                if zoom_delta.abs() <= f32::EPSILON {
                    return Task::none();
                }
                self.update(Message::QuickLookImageZoom(zoom_delta))
            }
            Message::QuickLookImagePan { dx, dy } => {
                if !self.quicklook_open || self.quicklook_image_view.is_none() {
                    return Task::none();
                }
                operation::scroll_by(quicklook_image_scroll_id(), AbsoluteOffset { x: dx, y: dy })
            }
            Message::QuickLookImageStep(delta) => {
                let next_idx = self.quicklook_image_view.as_ref().and_then(|img| {
                    carousel_step_index(img.current_index, img.playlist.len(), delta)
                });
                if let Some(idx) = next_idx {
                    return self.switch_quicklook_image_index(idx);
                }
                Task::none()
            }
            Message::QuickLookImageJump(target_idx) => {
                let valid = self.quicklook_image_view.as_ref().is_some_and(|img| {
                    target_idx < img.playlist.len() && target_idx != img.current_index
                });
                if valid {
                    return self.switch_quicklook_image_index(target_idx);
                }
                Task::none()
            }
            Message::QuickLookPdfLoaded {
                request_id,
                path,
                bytes,
                result,
            } => {
                if request_id != self.preview_request_id {
                    return Task::none();
                }
                match result {
                    Ok(rendered) => {
                        let page_aspect = if rendered.rgba.height > 0 {
                            (rendered.rgba.width as f32 / rendered.rgba.height as f32)
                                .clamp(0.25, 4.0)
                        } else {
                            0.707
                        };
                        let handle = image::Handle::from_rgba(
                            rendered.rgba.width,
                            rendered.rgba.height,
                            rendered.rgba.pixels,
                        );
                        self.quicklook_image = Some((path.clone(), handle));
                        let prev_same_path = self.quicklook_pdf.as_ref().filter(|p| p.path == path);
                        let prev_zoom = prev_same_path.map(|p| p.zoom_scale).unwrap_or(1.0);
                        let prev_rendered_page = prev_same_path.and_then(|p| p.rendered_page);
                        let page_changed = prev_rendered_page != Some(rendered.page_index);
                        let kept_bytes = if self.quicklook_open { bytes } else { None };
                        self.quicklook_pdf = Some(QuickLookPdfState {
                            path,
                            bytes: kept_bytes,
                            current_page: rendered.page_index,
                            rendered_page: Some(rendered.page_index),
                            total_pages: rendered.total_pages,
                            zoom_scale: prev_zoom,
                            page_aspect,
                            loading: false,
                            error: None,
                        });
                        if self.quicklook_open && page_changed {
                            return operation::snap_to(
                                quicklook_pdf_scroll_id(),
                                RelativeOffset::START,
                            );
                        }
                    }
                    Err(fm_preview::PdfPreviewError::Cancelled) => {}
                    Err(err) => {
                        self.quicklook_image = None;
                        self.quicklook_pdf = Some(QuickLookPdfState {
                            path,
                            bytes: None,
                            current_page: 0,
                            rendered_page: None,
                            total_pages: 0,
                            zoom_scale: 1.0,
                            page_aspect: 0.707,
                            loading: false,
                            error: Some(err),
                        });
                    }
                }
                Task::none()
            }
            Message::QuickLookPdfStepPage(delta) => {
                let Some(pdf) = self.quicklook_pdf.as_ref() else {
                    return Task::none();
                };
                if pdf.total_pages <= 1 {
                    return Task::none();
                }
                let next_page = (pdf.current_page as isize + delta)
                    .clamp(0, (pdf.total_pages - 1) as isize)
                    as usize;
                if next_page == pdf.current_page && !pdf.loading {
                    return Task::none();
                }
                let zoom = pdf.zoom_scale;
                Task::batch([
                    self.render_quicklook_pdf_page(next_page, zoom),
                    operation::snap_to(quicklook_pdf_scroll_id(), RelativeOffset::START),
                ])
            }
            Message::QuickLookPdfZoom(delta) => {
                let Some(pdf) = self.quicklook_pdf.as_ref() else {
                    return Task::none();
                };
                if pdf.total_pages == 0 {
                    return Task::none();
                }
                let next_zoom = if delta == 0.0 {
                    1.0
                } else {
                    (pdf.zoom_scale + delta).clamp(0.5, 2.5)
                };
                if (next_zoom - pdf.zoom_scale).abs() < 0.005 {
                    return Task::none();
                }
                let page = pdf.current_page;
                self.render_quicklook_pdf_page(page, next_zoom)
            }
            Message::QuickLookPdfWheelZoom(delta) => {
                let zoom_delta = pdf_wheel_zoom_delta(delta);
                if zoom_delta.abs() <= f32::EPSILON {
                    return Task::none();
                }
                self.update(Message::QuickLookPdfZoom(zoom_delta))
            }
            Message::QuickLookPdfPan { dx, dy } => {
                if !self.quicklook_open || self.quicklook_pdf.is_none() {
                    return Task::none();
                }
                operation::scroll_by(quicklook_pdf_scroll_id(), AbsoluteOffset { x: dx, y: dy })
            }
            Message::QuickLookOpenExternal => {
                if let Some(ql_text) = &mut self.quicklook_text
                    && ql_text.dirty
                {
                    ql_text.pending_action = Some(QuickLookPendingAction::OpenExternal);
                    return Task::none();
                }
                self.open_quicklook_external_now()
            }
            Message::QuickLookEditorAction(action) => {
                let is_edit = matches!(action, text_editor::Action::Edit(_));
                if !is_edit {
                    self.quicklook_editor.perform(action);
                    return Task::none();
                }
                let can_edit = self.quicklook_open
                    && self.quicklook_text.as_ref().is_some_and(|t| {
                        !t.loading && !t.saving && !t.is_binary && t.read_only_reason.is_none()
                    });
                if can_edit {
                    self.quicklook_editor.perform(action);
                    let current = self.quicklook_editor.text();
                    if let Some(ql_text) = &mut self.quicklook_text {
                        ql_text.dirty = current != ql_text.original_editor_text;
                        if ql_text.dirty {
                            ql_text.saved_feedback = false;
                            ql_text.save_error = None;
                        }
                        ql_text.pending_action = None;
                    }
                }
                Task::none()
            }
            Message::DirectoryChangedOnDisk {
                watched_root,
                has_visible_change,
            } => {
                // Evita tempestade de re-listagens, cálculo recursivo de tamanho e commits redb
                // enquanto uma transferência ou exclusão está modificando ativamente o disco.
                if self.active_transfer.is_some() || self.active_delete.is_some() {
                    return Task::none();
                }
                let Some(tab) = self.current_tab() else {
                    return Task::none();
                };
                if tab.current_path != watched_root || tab.is_loading {
                    return Task::none();
                }
                if !has_visible_change && !tab.show_hidden {
                    return Task::none();
                }
                let now = Instant::now();
                if let Some((prev_path, prev_at)) = &self.last_watcher_reload
                    && prev_path == &watched_root
                    && now.duration_since(*prev_at) < Duration::from_millis(600)
                {
                    return Task::none();
                }
                self.last_watcher_reload = Some((watched_root.clone(), now));
                let req = self.alloc_request_id();
                let active = self.active_tab_id();
                if let Some(tab) = self.current_tab_mut() {
                    tab.active_request_id = req;
                }
                let cancel = self.reset_tab_cancel(active);
                spawn_list_task(Arc::clone(&self.vfs), active, watched_root, req, cancel)
            }
            Message::GitBranchReady {
                tab_id,
                request_id,
                branch,
            } => {
                if let Some(tab) = self.find_tab_mut(tab_id)
                    && tab.active_request_id == request_id
                {
                    tab.telemetry.git_branch = branch;
                }
                Task::none()
            }
            Message::ChildCountsReady {
                tab_id,
                request_id,
                counts,
            } => {
                if let Some(tab) = self.find_tab_mut(tab_id)
                    && tab.active_request_id == request_id
                {
                    tab.apply_child_counts(&counts);
                }
                Task::none()
            }
            Message::FolderSizeReady {
                tab_id,
                request_id,
                size,
            } => {
                if let Some(tab) = self.find_tab_mut(tab_id)
                    && tab.active_request_id == request_id
                {
                    tab.telemetry.recursive_size = size;
                }
                Task::none()
            }
            Message::MimeDetected {
                request_id,
                path,
                mime,
            } => {
                if request_id != self.selection_telemetry_request_id {
                    return Task::none();
                }
                let mut persist_entry: Option<(FileEntry, SelectedFileTelemetry)> = None;
                if let Some(tab) = self.current_tab_mut()
                    && let Some(selected) = tab.selection.single_selected(&tab.visible_entries)
                    && selected.path == path
                {
                    let mut tel = tab
                        .selected_telemetry
                        .clone()
                        .unwrap_or_else(|| basic_file_telemetry(selected));
                    if mime.is_some() {
                        tel.mime_type = mime.clone();
                    }
                    persist_entry = Some((selected.clone(), tel.clone()));
                    tab.selected_telemetry = Some(tel);
                }
                for props in self.properties_windows.values_mut() {
                    if props.entry.path == path && mime.is_some() {
                        let mut tel = props
                            .telemetry
                            .take()
                            .unwrap_or_else(|| basic_file_telemetry(&props.entry));
                        tel.mime_type = mime.clone();
                        props.telemetry = Some(tel);
                    }
                }
                if let Some((entry, tel)) = persist_entry {
                    self.persist_file_telemetry(&entry, &tel);
                }
                Task::none()
            }
            Message::Sha256Computed {
                request_id,
                path,
                sha,
            } => {
                if request_id != self.selection_telemetry_request_id {
                    return Task::none();
                }
                let mut persist_entry: Option<(FileEntry, SelectedFileTelemetry)> = None;
                if let Some(tab) = self.current_tab_mut()
                    && let Some(selected) = tab.selection.single_selected(&tab.visible_entries)
                    && selected.path == path
                {
                    let mut tel = tab
                        .selected_telemetry
                        .clone()
                        .unwrap_or_else(|| basic_file_telemetry(selected));
                    if let Some((ref prefix, ref full)) = sha {
                        tel.sha256_prefix = Some(prefix.clone());
                        tel.sha256_full = Some(full.clone());
                    }
                    persist_entry = Some((selected.clone(), tel.clone()));
                    tab.selected_telemetry = Some(tel);
                }
                for props in self.properties_windows.values_mut() {
                    if props.entry.path == path
                        && let Some((ref prefix, ref full)) = sha
                    {
                        let mut tel = props
                            .telemetry
                            .take()
                            .unwrap_or_else(|| basic_file_telemetry(&props.entry));
                        tel.sha256_prefix = Some(prefix.clone());
                        tel.sha256_full = Some(full.clone());
                        props.telemetry = Some(tel);
                    }
                }
                if let Some((entry, tel)) = persist_entry {
                    self.persist_file_telemetry(&entry, &tel);
                }
                Task::none()
            }
            Message::GitStatusDetected {
                request_id,
                path,
                status,
            } => {
                if request_id != self.selection_telemetry_request_id {
                    return Task::none();
                }
                if let Some(tab) = self.current_tab_mut()
                    && let Some(selected) = tab.selection.single_selected(&tab.visible_entries)
                    && selected.path == path
                {
                    let mut tel = tab
                        .selected_telemetry
                        .clone()
                        .unwrap_or_else(|| basic_file_telemetry(selected));
                    tel.git_status = status.clone();
                    tab.selected_telemetry = Some(tel);
                }
                for props in self.properties_windows.values_mut() {
                    if props.entry.path == path {
                        let mut tel = props
                            .telemetry
                            .take()
                            .unwrap_or_else(|| basic_file_telemetry(&props.entry));
                        tel.git_status = status.clone();
                        props.telemetry = Some(tel);
                    }
                }
                Task::none()
            }
            Message::DiskCacheReady(cache) => {
                self.disk_thumbnail_cache = cache;
                self.queue_visible_thumbnails()
            }
            Message::OpenCreateVaultModal => {
                self.context_menu = None;
                let parent_dir = self
                    .current_tab()
                    .map(|t| t.current_path.clone())
                    .unwrap_or_else(|| self.places.home.clone());
                self.vault_modal = Some(VaultModalState::new_create(parent_dir));
                Task::none()
            }
            Message::OpenEncryptFolderVaultModal(source_dir) => {
                self.context_menu = None;
                self.vault_modal = Some(VaultModalState::new_encrypt_folder(source_dir));
                Task::none()
            }
            Message::OpenChangeVaultPasswordModal(vault_root) => {
                self.context_menu = None;
                self.vault_modal = Some(VaultModalState::new_change_password(vault_root));
                Task::none()
            }
            Message::OpenExportVaultKeyModal(vault_root) => {
                self.context_menu = None;
                let fallback_dir = self
                    .places
                    .documents
                    .clone()
                    .unwrap_or_else(|| self.places.home.clone());
                self.vault_modal = Some(VaultModalState::new_export_key(vault_root, &fallback_dir));
                Task::none()
            }
            Message::OpenRecoverVaultKeyModal(vault_root) => {
                self.context_menu = None;
                let fallback_dir = self
                    .places
                    .documents
                    .clone()
                    .unwrap_or_else(|| self.places.home.clone());
                self.vault_modal =
                    Some(VaultModalState::new_recover_key(vault_root, &fallback_dir));
                Task::none()
            }
            Message::VaultKeyExported(result) => {
                let strings = self.strings();
                if let Some(m) = self.vault_modal.as_mut() {
                    m.busy = false;
                    match result {
                        Ok(backup) => {
                            m.exported_backup = Some(backup);
                            m.current_password.clear();
                            m.error_message = None;
                        }
                        Err(err) => {
                            m.error_message = Some(format_fs_error_for_ui(&err, strings));
                        }
                    }
                }
                Task::none()
            }
            Message::VaultKeyFileSaved(result) => {
                let strings = self.strings();
                let saved_msg = strings.vault_backup_key_saved.to_owned();
                if let Some(m) = self.vault_modal.as_mut() {
                    m.busy = false;
                    match result {
                        Ok(saved_path) => {
                            m.error_message = None;
                            m.info_message =
                                Some(format!("{saved_msg}: {}", saved_path.to_string_lossy()));
                        }
                        Err(err) => {
                            m.info_message = None;
                            m.error_message = Some(format_fs_error_for_ui(&err, strings));
                        }
                    }
                }
                Task::none()
            }
            Message::VaultKeyFileLoaded(result) => {
                let strings = self.strings();
                if let Some(m) = self.vault_modal.as_mut() {
                    m.busy = false;
                    match result {
                        Ok(backup) => {
                            m.recovery_code_input = backup.recovery_code;
                            m.error_message = None;
                            m.info_message = Some(format!(
                                "{} (ID: {})",
                                backup.vault_name_hint, backup.key_fingerprint
                            ));
                        }
                        Err(err) => {
                            m.info_message = None;
                            m.error_message = Some(format_fs_error_for_ui(&err, strings));
                        }
                    }
                }
                Task::none()
            }
            Message::VaultModal(msg) => self.handle_vault_modal_msg(msg),
            Message::VaultModalFinished { vault_root, result } => {
                if let Some(m) = self.vault_modal.as_mut() {
                    m.busy = false;
                }
                match result {
                    Ok(()) => {
                        let was_recover = self
                            .vault_modal
                            .as_ref()
                            .is_some_and(|m| matches!(m.kind, VaultModalKind::RecoverKey { .. }));
                        let was_create_or_encrypt = self.vault_modal.as_ref().is_some_and(|m| {
                            matches!(
                                m.kind,
                                VaultModalKind::CreateNew { .. }
                                    | VaultModalKind::EncryptFolder { .. }
                            )
                        });
                        self.vault_modal = None;
                        self.sync_unlocked_vaults_cache();
                        if was_recover {
                            self.vault_unlock_error = None;
                            self.tab_locked_vaults.retain(|_, r| r != &vault_root);
                            return self.refresh_visible_panes();
                        }
                        if was_create_or_encrypt {
                            self.pending_select_path = Some(vault_root);
                        }
                        self.refresh_visible_panes()
                    }
                    Err(err) => {
                        if let Some(m) = self.vault_modal.as_mut() {
                            m.error_message = Some(err.to_string());
                        }
                        Task::none()
                    }
                }
            }
            Message::VaultUnlockDraftChanged { vault_root, value } => {
                self.vault_unlock_drafts.insert(vault_root, value);
                self.vault_unlock_error = None;
                Task::none()
            }
            Message::VaultUnlockToggleShowPw => {
                self.vault_unlock_show_pw = !self.vault_unlock_show_pw;
                Task::none()
            }
            Message::VaultUnlockSelectAutoLock(policy) => {
                self.vault_unlock_autolock = policy;
                Task::none()
            }
            Message::VaultUnlockSubmit(vault_root) => {
                let passphrase = self
                    .vault_unlock_drafts
                    .get(&vault_root)
                    .cloned()
                    .unwrap_or_default();
                let auto_lock = self.vault_unlock_autolock;
                let vaults = self.vfs.vaults();
                let root = vault_root.clone();
                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || {
                            vaults.unlock_vault(&root, &passphrase, Some(auto_lock))
                        })
                        .await
                        .unwrap_or_else(|e| {
                            Err(FsError::Io {
                                path: vault_root.clone(),
                                message: e.to_string(),
                            })
                        });
                        (vault_root, res)
                    },
                    |(vault_root, result)| Message::VaultUnlockFinished { vault_root, result },
                )
            }
            Message::VaultUnlockFinished { vault_root, result } => match result {
                Ok(()) => {
                    if let Some(mut pw) = self.vault_unlock_drafts.remove(&vault_root) {
                        pw.clear();
                    }
                    self.vault_unlock_error = None;
                    self.tab_locked_vaults.retain(|_, r| r != &vault_root);
                    self.sync_unlocked_vaults_cache();
                    let props_task = self.refresh_properties_for_unlocked_vault(&vault_root);
                    Task::batch([self.refresh_visible_panes(), props_task])
                }
                Err(_) => {
                    self.vault_unlock_error = Some(vault_root);
                    operation::focus(vault_unlock_input_id())
                }
            },
            Message::LockVault(vault_root) => {
                self.context_menu = None;
                self.lock_and_purge_vault(&vault_root);
                self.refresh_visible_panes()
            }
            Message::LockAllVaults => {
                self.context_menu = None;
                let roots: Vec<PathBuf> = self
                    .vault_unlocked_summaries
                    .iter()
                    .map(|s| s.root.clone())
                    .collect();
                for root in roots {
                    self.lock_and_purge_vault(&root);
                }
                self.refresh_visible_panes()
            }
            Message::VaultAutoLockTick => {
                let expired = self.vfs.vaults().expire_idle_vaults();
                let mut tasks = Vec::new();
                for root in &expired {
                    self.purge_vault_ram_caches(root);
                    self.purge_properties_for_locked_vault(root);
                    self.mark_vault_tabs_locked(root);
                }
                self.sync_unlocked_vaults_cache();
                if !expired.is_empty() {
                    tasks.push(self.refresh_visible_panes());
                }
                Task::batch(tasks)
            }
            Message::OpenTerminal => {
                self.context_menu = None;
                let Some(path) = self.current_tab().map(|t| t.current_path.clone()) else {
                    return Task::none();
                };
                let vfs = Arc::clone(&self.vfs);
                Task::perform(
                    async move { vfs.open_terminal(&path).await },
                    Message::TerminalOpened,
                )
            }
            Message::TerminalOpened(res) => {
                if let Err(err) = res {
                    self.status_notice = Some(err.to_string());
                }
                Task::none()
            }
            Message::OpenAsRoot(path) => {
                self.context_menu = None;
                Task::perform(fm_fs::open_as_root(path), Message::OpenAsRootFinished)
            }
            Message::OpenAsRootFinished(res) => {
                if let Err(err) = res {
                    self.status_notice = Some(err.to_string());
                }
                Task::none()
            }
            Message::ToggleBreadcrumbMenu(path) => {
                if let Some(cancel) = self.breadcrumb_menu_cancel.take() {
                    cancel.cancel();
                }
                if self
                    .breadcrumb_menu
                    .as_ref()
                    .is_some_and(|(cur, _)| cur == &path)
                {
                    self.breadcrumb_menu = None;
                    return Task::none();
                }
                let cancel = CancellationToken::new();
                self.breadcrumb_menu_cancel = Some(cancel.clone());
                self.breadcrumb_menu = Some((path.clone(), Vec::new()));
                let show_hidden = self.current_tab().is_some_and(|t| t.show_hidden);
                let sort = self.current_tab().map(|t| t.sort).unwrap_or_default();
                let vfs = Arc::clone(&self.vfs);
                Task::perform(
                    async move {
                        let Ok(snap) = vfs.list_dir(&path, 0, cancel).await else {
                            return (path, Vec::new());
                        };
                        let mut folders: Vec<FileEntry> = snap
                            .entries
                            .into_iter()
                            .filter(|e| e.kind.is_dir_like() && (show_hidden || !e.is_hidden))
                            .collect();
                        folders.sort_by(|a, b| sort.compare(a, b));
                        (path, folders)
                    },
                    |(path, folders)| Message::BreadcrumbMenuLoaded { path, folders },
                )
            }
            Message::CloseBreadcrumbMenu => {
                if let Some(cancel) = self.breadcrumb_menu_cancel.take() {
                    cancel.cancel();
                }
                self.breadcrumb_menu = None;
                Task::none()
            }
            Message::BreadcrumbMenuLoaded { path, folders } => {
                if self
                    .breadcrumb_menu
                    .as_ref()
                    .is_some_and(|(cur, _)| cur == &path)
                {
                    self.breadcrumb_menu = Some((path, folders));
                }
                Task::none()
            }
            Message::ResolveConflict(policy) => {
                let Some(ActiveDialog::Conflict {
                    mode,
                    sources,
                    dest_dir,
                    ..
                }) = self.active_dialog.take()
                else {
                    return Task::none();
                };
                self.clipboard = None;
                self.dispatch_transfer(mode, sources, dest_dir, policy)
            }
            Message::OpenDeepSearch => {
                self.deep_search_open = true;
                self.deep_search_minimized = false;
                self.deep_search_root_override = None;
                if let Some(q) = self.current_tab().map(|t| t.filter_query.clone())
                    && !q.trim().is_empty()
                {
                    self.deep_search_query = q;
                }
                let search_task = self.spawn_deep_search_task();
                Task::batch([operation::focus(deep_search_input_id()), search_task])
            }
            Message::OpenDeepSearchIn(dir) => {
                self.context_menu = None;
                self.deep_search_open = true;
                self.deep_search_minimized = false;
                self.deep_search_root_override = Some(dir);
                let search_task = self.spawn_deep_search_task();
                Task::batch([
                    operation::focus(deep_search_content_input_id()),
                    search_task,
                ])
            }
            Message::MinimizeDeepSearch => {
                self.deep_search_minimized = true;
                Task::none()
            }
            Message::RestoreDeepSearch => {
                self.deep_search_open = true;
                self.deep_search_minimized = false;
                let target_id = if self.deep_search_content_query.trim().is_empty() {
                    deep_search_input_id()
                } else {
                    deep_search_content_input_id()
                };
                operation::focus(target_id)
            }
            Message::CloseDeepSearch => {
                self.deep_search_open = false;
                self.deep_search_minimized = false;
                self.deep_search_root_override = None;
                self.deep_search_loading = false;
                if let Some(cancel) = self.deep_search_cancel.take() {
                    cancel.cancel();
                }
                Task::none()
            }
            Message::OpenCommandPalette => {
                self.context_menu = None;
                self.command_palette_open = true;
                self.command_palette_query.clear();
                self.command_palette_selected = 0;
                operation::focus(command_palette_input_id())
            }
            Message::CloseCommandPalette => {
                self.command_palette_open = false;
                Task::none()
            }
            Message::CommandPaletteQueryChanged(query) => {
                self.command_palette_query = query;
                self.command_palette_selected = 0;
                Task::none()
            }
            Message::CommandPaletteMoveSelection(delta) => {
                let strings = self.strings();
                let entries = crate::command_palette::filter_commands(
                    crate::command_palette::build_catalog(self, strings),
                    &self.command_palette_query,
                    &self.command_palette_recent,
                );
                self.command_palette_selected = crate::command_palette::move_selection(
                    self.command_palette_selected,
                    delta,
                    entries.len(),
                );
                Task::none()
            }
            Message::CommandPaletteExecuteSelected => {
                let strings = self.strings();
                let entries = crate::command_palette::filter_commands(
                    crate::command_palette::build_catalog(self, strings),
                    &self.command_palette_query,
                    &self.command_palette_recent,
                );
                if let Some(entry) = entries.get(self.command_palette_selected).cloned()
                    && entry.enabled
                {
                    self.command_palette_open = false;
                    self.command_palette_recent.retain(|&id| id != entry.id);
                    self.command_palette_recent.insert(0, entry.id);
                    self.command_palette_recent.truncate(8);
                    return self.update(entry.message);
                }
                Task::none()
            }
            Message::CommandPaletteExecute(target_id) => {
                let strings = self.strings();
                let catalog = crate::command_palette::build_catalog(self, strings);
                if let Some(entry) = catalog.into_iter().find(|e| e.id == target_id && e.enabled) {
                    self.command_palette_open = false;
                    self.command_palette_recent.retain(|&id| id != entry.id);
                    self.command_palette_recent.insert(0, entry.id);
                    self.command_palette_recent.truncate(8);
                    return self.update(entry.message);
                }
                Task::none()
            }
            Message::FocusQuickFilter => operation::focus(search_input_id()),
            Message::ClearTabFilters => {
                if let Some(tab) = self.current_tab_mut() {
                    tab.filter_query.clear();
                    tab.extension_filter = None;
                    apply_tab_filter(tab);
                }
                Task::none()
            }
            Message::OpenQuickJump => {
                self.context_menu = None;
                self.quick_jump_open = true;
                self.quick_jump_query.clear();
                self.quick_jump_selected = 0;
                let task = self.spawn_quick_jump_task();
                Task::batch([operation::focus(quick_jump_input_id()), task])
            }
            Message::CloseQuickJump => {
                self.quick_jump_open = false;
                if let Some(cancel) = self.quick_jump_cancel.take() {
                    cancel.cancel();
                }
                Task::none()
            }
            Message::QuickJumpQueryChanged(query) => {
                self.quick_jump_query = query;
                self.quick_jump_selected = 0;
                self.spawn_quick_jump_task()
            }
            Message::QuickJumpMoveSelection(delta) => {
                self.quick_jump_selected = crate::command_palette::move_selection(
                    self.quick_jump_selected,
                    delta,
                    self.quick_jump_items.len(),
                );
                Task::none()
            }
            Message::QuickJumpResults { request_id, items } => {
                if request_id == self.quick_jump_request_id && self.quick_jump_open {
                    let mem = crate::quick_jump::collect_memory_candidates(self);
                    self.quick_jump_items = crate::quick_jump::rank_quick_jump_items(
                        &mem,
                        &items,
                        &self.quick_jump_query,
                        50,
                    );
                    if !self.quick_jump_items.is_empty() {
                        self.quick_jump_selected = self
                            .quick_jump_selected
                            .min(self.quick_jump_items.len() - 1);
                    } else {
                        self.quick_jump_selected = 0;
                    }
                }
                Task::none()
            }
            Message::QuickJumpOpenSelected { new_tab } => {
                if let Some(item) = self.quick_jump_items.get(self.quick_jump_selected).cloned() {
                    return self.update(Message::QuickJumpOpenPath {
                        path: item.path,
                        new_tab,
                    });
                }
                Task::none()
            }
            Message::QuickJumpOpenPath { path, new_tab } => {
                self.quick_jump_open = false;
                if let Some(cancel) = self.quick_jump_cancel.take() {
                    cancel.cancel();
                }
                self.quick_jump_recent.retain(|p| p != &path);
                self.quick_jump_recent.insert(0, path.clone());
                self.quick_jump_recent.truncate(12);
                if new_tab {
                    self.update(Message::OpenInNewTab(path))
                } else {
                    self.pending_select_path = None;
                    self.navigate_active_tab(path)
                }
            }
            Message::DirectoryNotesLoaded { notes } => {
                for (path, ann) in notes {
                    self.directory_notes.insert(path, ann);
                }
                if let Some(selected) = self
                    .current_tab()
                    .and_then(|t| t.selection.single_selected(&t.visible_entries).cloned())
                {
                    if self.note_editor_path.as_ref() == Some(&selected.path) && !self.note_saving {
                        let text = self
                            .directory_notes
                            .get(&selected.path)
                            .map(|a| a.description.as_str())
                            .unwrap_or("");
                        if self.note_editor_content.text() != text {
                            self.note_editor_content = text_editor::Content::with_text(text);
                        }
                    } else {
                        self.sync_note_editor_to_entry(Some(&selected));
                    }
                }
                Task::none()
            }
            Message::NoteEditorAction(action) => {
                let is_edit = action.is_edit();
                self.note_editor_content.perform(action);
                if is_edit && let Some(path) = self.note_editor_path.clone() {
                    let text = self.note_editor_content.text();
                    let entry = self.directory_notes.entry(path.clone()).or_default();
                    entry.description = text;
                    return self.schedule_note_save(path);
                }
                Task::none()
            }
            Message::NoteTagDraftChanged(draft) => {
                self.note_tag_draft = draft;
                Task::none()
            }
            Message::NoteTagSelectColor(color) => {
                self.note_tag_color = color;
                Task::none()
            }
            Message::NoteAddTag => {
                let title = self.note_tag_draft.trim().to_owned();
                if title.is_empty() {
                    return Task::none();
                }
                let Some(path) = self.note_editor_path.clone() else {
                    return Task::none();
                };
                let entry = self.directory_notes.entry(path.clone()).or_default();
                if !entry
                    .tags
                    .iter()
                    .any(|t| t.title.eq_ignore_ascii_case(&title))
                {
                    entry.tags.push(AnnotationTag {
                        title: CompactString::from(title),
                        color: self.note_tag_color,
                    });
                }
                self.note_tag_draft.clear();
                self.schedule_note_save(path)
            }
            Message::NoteRemoveTag(idx) => {
                let Some(path) = self.note_editor_path.clone() else {
                    return Task::none();
                };
                if let Some(entry) = self.directory_notes.get_mut(&path)
                    && idx < entry.tags.len()
                {
                    entry.tags.remove(idx);
                    return self.schedule_note_save(path);
                }
                Task::none()
            }
            Message::NoteSaveDebounced { path, seq } => {
                if self.note_editor_path.as_ref() == Some(&path) && seq != self.note_save_seq {
                    return Task::none();
                }
                let ann = self.directory_notes.get(&path).cloned().unwrap_or_default();
                if ann.is_empty() {
                    self.directory_notes.remove(&path);
                }
                let store = Arc::clone(&self.notes_store);
                let mode = self.config.notes_storage_mode;
                let saved_path = path.clone();
                Task::perform(
                    async move {
                        let _ = tokio::task::spawn_blocking(move || {
                            store.save_annotation(&path, &ann, mode)
                        })
                        .await;
                        (saved_path, seq)
                    },
                    |(path, seq)| Message::NoteSaved { path, seq },
                )
            }
            Message::NoteSaved { path, seq } => {
                if seq == self.note_save_seq && self.note_editor_path.as_ref() == Some(&path) {
                    self.note_saving = false;
                }
                Task::none()
            }
            Message::ToggleNotesStorageMode => {
                self.config.notes_storage_mode = match self.config.notes_storage_mode {
                    NotesStorageMode::Sidecar => NotesStorageMode::LocalDb,
                    NotesStorageMode::LocalDb => NotesStorageMode::Sidecar,
                };
                let mut tasks = vec![self.persist_config_task()];
                if let Some(path) = self.note_editor_path.clone()
                    && self.directory_notes.contains_key(&path)
                {
                    tasks.push(self.schedule_note_save(path));
                }
                Task::batch(tasks)
            }
            Message::OpenNoteEditorForPath(path) => {
                self.context_menu = None;
                self.config.show_inspector = true;
                if let Some(tab) = self.current_tab_mut()
                    && let Some(idx) = tab.visible_entries.iter().position(|e| e.path == path)
                {
                    tab.selection.select_single(idx, &tab.visible_entries);
                }
                let selected = self
                    .current_tab()
                    .and_then(|t| t.selection.single_selected(&t.visible_entries).cloned());
                Task::batch([
                    self.dispatch_selection_side_effects(selected.as_ref()),
                    self.persist_config_task(),
                    operation::focus(note_tag_input_id()),
                ])
            }
            Message::DeepSearchQueryChanged(query) => {
                self.deep_search_query = query;
                self.spawn_deep_search_task()
            }
            Message::DeepSearchContentQueryChanged(query) => {
                self.deep_search_content_query = query;
                self.spawn_deep_search_task()
            }
            Message::DeepSearchToggleNameRegex => {
                self.deep_search_name_regex = !self.deep_search_name_regex;
                self.spawn_deep_search_task()
            }
            Message::DeepSearchToggleContentCase => {
                self.deep_search_content_case_sensitive = !self.deep_search_content_case_sensitive;
                self.spawn_deep_search_task()
            }
            Message::DeepSearchToggleContentRegex => {
                self.deep_search_content_regex = !self.deep_search_content_regex;
                self.spawn_deep_search_task()
            }
            Message::DeepSearchToggleIncludeHidden => {
                self.deep_search_include_hidden = !self.deep_search_include_hidden;
                self.spawn_deep_search_task()
            }
            Message::DeepSearchSetSizeFilter(filter) => {
                self.deep_search_size_filter = filter;
                self.spawn_deep_search_task()
            }
            Message::DeepSearchSetDateFilter(filter) => {
                self.deep_search_date_filter = filter;
                self.spawn_deep_search_task()
            }
            Message::DeepSearchSetTypeFilter(filter) => {
                self.deep_search_type_filter = filter;
                self.spawn_deep_search_task()
            }
            Message::DeepSearchSpinnerTick => {
                if self.deep_search_open && self.deep_search_loading {
                    self.deep_search_spinner_phase =
                        (self.deep_search_spinner_phase + 0.16) % std::f32::consts::TAU;
                }
                Task::none()
            }
            Message::DeepSearchResults {
                request_id,
                results,
            } => {
                if request_id == self.deep_search_request_id {
                    self.deep_search_loading = false;
                    self.deep_search_results = results;
                }
                Task::none()
            }
            Message::OpenSearchHit(hit_path) => {
                self.deep_search_open = false;
                self.deep_search_loading = false;
                if let Some(cancel) = self.deep_search_cancel.take() {
                    cancel.cancel();
                }
                if hit_path.is_dir() {
                    self.pending_select_path = None;
                    return self.navigate_active_tab(hit_path);
                }
                if let Some(parent) = hit_path.parent().map(PathBuf::from) {
                    self.pending_select_path = Some(hit_path);
                    return self.navigate_active_tab(parent);
                }
                Task::none()
            }
            Message::ThumbnailReady { key, rgba } => {
                self.in_flight_thumbs.remove(&key.path);
                if let Some(thumb) = rgba {
                    const MAX_GPU_THUMBNAILS: usize = 512;
                    if !self.gpu_thumbnails.contains_key(&key) {
                        while self.gpu_thumbnails.len() >= MAX_GPU_THUMBNAILS {
                            if let Some(oldest) = self.gpu_thumbnails_order.pop_front() {
                                self.gpu_thumbnails.remove(&oldest);
                            } else {
                                self.gpu_thumbnails.clear();
                                break;
                            }
                        }
                        self.gpu_thumbnails_order.push_back(key.clone());
                    }
                    self.gpu_thumbnails.insert(key, rgba_arc_to_handle(thumb));
                }
                if self.in_flight_thumbs.is_empty() {
                    return self.queue_visible_thumbnails();
                }
                Task::none()
            }
            Message::SystemIconReady {
                generation,
                key,
                bucket,
                rgba,
                cancelled,
            } => {
                self.in_flight_system_icons.remove(&(key.clone(), bucket));
                if generation != self.system_icon_generation {
                    return Task::none();
                }
                if let Some(thumb) = rgba {
                    self.system_icon_misses.remove(&(key.clone(), bucket));
                    let cleared =
                        self.gpu_system_icons.len() >= fm_preview::DEFAULT_ICON_CACHE_CAPACITY;
                    if cleared {
                        self.gpu_system_icons.clear();
                    }
                    self.gpu_system_icons
                        .insert((key, bucket), rgba_arc_to_handle(thumb));
                    if cleared {
                        return self.queue_visible_system_icons();
                    }
                } else if !cancelled {
                    self.system_icon_misses.insert((key, bucket));
                }
                Task::none()
            }
            Message::OpenCreateDialog(is_dir) => {
                self.context_menu = None;
                self.active_dialog = Some(ActiveDialog::CreateItem {
                    is_dir,
                    name: String::new(),
                    error: None,
                });
                operation::focus(dialog_input_id())
            }
            Message::OpenRenameDialog => {
                self.context_menu = None;
                if self
                    .current_tab()
                    .is_some_and(|t| fm_core::is_virtual_telegram_path(&t.current_path))
                {
                    let sel = self.telegram_drive.ordered_selected_ids();
                    if sel.len() == 1
                        && let Some(entry) = self
                            .telegram_drive
                            .catalog
                            .entries
                            .iter()
                            .find(|e| e.id == sel[0])
                    {
                        return self.update(Message::Telegram(TelegramDriveMsg::OpenRenameDialog(
                            entry.id.clone(),
                            entry.name.clone(),
                        )));
                    }
                    return Task::none();
                }
                let selected_count = self
                    .current_tab()
                    .map(|t| t.selection.selected_ids.len())
                    .unwrap_or(0);
                if selected_count > 1 {
                    return crate::bulk_rename::open_bulk_rename_modal(self);
                }
                let target = self
                    .current_tab()
                    .and_then(|t| t.selection.single_selected(&t.visible_entries))
                    .map(|e| (e.path.clone(), e.name.to_string()));
                if let Some((src, name)) = target {
                    self.active_dialog = Some(ActiveDialog::Rename {
                        src,
                        name,
                        error: None,
                    });
                    return operation::focus(dialog_input_id());
                }
                Task::none()
            }
            Message::OpenBulkRenameDialog => crate::bulk_rename::open_bulk_rename_modal(self),
            Message::BulkRename(msg) => crate::bulk_rename::handle_bulk_rename_msg(self, msg),
            Message::UndoLastBulkRename => crate::bulk_rename::undo_last_bulk_rename(self),
            Message::UndoBulkRenameFinished(res) => match res {
                Ok(count) => {
                    self.status_notice = Some(self.strings().format_items_count(count));
                    self.update(Message::RefreshActiveTab)
                }
                Err(err) => {
                    self.pending_select_paths.clear();
                    self.status_notice = Some(err.to_string());
                    self.update(Message::RefreshActiveTab)
                }
            },
            Message::Archive(msg) => crate::archive_jobs::handle_archive_msg(self, msg),
            Message::DuplicateFinder(msg) => {
                crate::duplicate_finder::handle_duplicate_finder_msg(self, msg)
            }
            Message::DiskAnalyzer(msg) => crate::disk_analyzer::handle_disk_analyzer_msg(self, msg),
            Message::Telegram(msg) => {
                // Em Split View (F3), qualquer interação do usuário dentro do painel do Telegram Drive
                // ativa automaticamente esse painel e fecha menus de contexto abertos.
                if is_user_interaction_telegram_msg(&msg) {
                    self.context_menu = None;
                    if let Some(tg_pane) = self.telegram_pane_in_split()
                        && let Some(split) = &mut self.split_view
                        && split.active_pane != tg_pane
                    {
                        split.active_pane = tg_pane;
                    }
                }

                // Em Split View (F3), se o painel oposto ao Telegram Drive for uma pasta local real,
                // baixa arquivos do Telegram Drive direto para ela!
                let tg_pane_opt = self.telegram_pane_in_split();
                let split_local_dest = self.split_view.as_ref().and_then(|split| {
                    let left_path = self.left_tab().map(|t| &t.current_path);
                    let right_path = Some(&split.right_tab.current_path);
                    let ref_pane = tg_pane_opt.unwrap_or(split.active_pane);
                    let candidate = match ref_pane {
                        SplitPane::Left => right_path,
                        SplitPane::Right => left_path,
                    }?;
                    if !fm_core::is_virtual_telegram_path(candidate)
                        && !fm_core::is_virtual_readonly_dir(candidate)
                        && candidate.is_dir()
                    {
                        Some(candidate.clone())
                    } else {
                        None
                    }
                });
                let download_dir = split_local_dest
                    .clone()
                    .or_else(|| self.places.downloads.clone())
                    .unwrap_or_else(|| self.places.home.clone());
                let downloaded_to_split = matches!(
                    msg,
                    TelegramDriveMsg::EntryDownloaded {
                        open_after: false,
                        result: Ok(_),
                        ..
                    }
                ) && split_local_dest.is_some();
                let nav_changed = matches!(
                    msg,
                    TelegramDriveMsg::SelectSection(_)
                        | TelegramDriveMsg::OpenFolder(_)
                        | TelegramDriveMsg::NavigateParentFolder
                );
                let view_mode_toggled = matches!(msg, TelegramDriveMsg::ToggleViewMode);
                let task = self
                    .telegram_drive
                    .update(msg, download_dir)
                    .map(Message::Telegram);
                if view_mode_toggled {
                    let synced_mode = if self.telegram_drive.grid_mode {
                        ViewMode::Grid
                    } else {
                        ViewMode::DetailTable
                    };
                    if let Some(tab) = self.current_tab_mut()
                        && fm_core::is_virtual_telegram_path(&tab.current_path)
                    {
                        tab.view_mode = synced_mode;
                    }
                }
                if nav_changed {
                    let next_virtual = self.telegram_drive.current_virtual_path();
                    if let Some(tab) = self.current_tab_mut()
                        && fm_core::is_virtual_telegram_path(&tab.current_path)
                    {
                        tab.current_path = next_virtual;
                        tab.title = display_tab_title(&tab.current_path);
                    }
                }
                if downloaded_to_split && let Some(dest) = split_local_dest {
                    let reload = self.reload_matching_dir_tabs(&dest);
                    return Task::batch([task, reload]);
                }
                task
            }
            Message::SendSelectionToP2p => {
                self.context_menu = None;
                let paths = self.selected_paths();
                if paths.is_empty() {
                    return Task::none();
                }
                self.open_or_focus_p2p_with_paths(paths)
            }
            Message::P2p(msg) => self.handle_p2p_message(msg),
            Message::RequestDelete(permanent) => {
                self.context_menu = None;
                if self
                    .current_tab()
                    .is_some_and(|t| fm_core::is_virtual_telegram_path(&t.current_path))
                {
                    if self.telegram_drive.selected_ids.is_empty() {
                        return Task::none();
                    }
                    let perm = permanent
                        || self.telegram_drive.section == fm_telegram::TelegramSection::Trash;
                    return if perm {
                        self.update(Message::Telegram(
                            TelegramDriveMsg::RequestDeleteSelectedPermanent,
                        ))
                    } else {
                        self.update(Message::Telegram(TelegramDriveMsg::TrashSelected))
                    };
                }
                let paths = self.selected_paths();
                if paths.is_empty() {
                    return Task::none();
                }
                if self.active_delete.is_some() {
                    self.status_notice = Some(self.strings().delete_already_running.to_owned());
                    return Task::none();
                }
                let in_vault = self.is_current_tab_vault()
                    || paths.iter().any(|p| self.is_path_inside_unlocked_vault(p));
                let permanent = permanent || self.is_current_tab_trash() || in_vault;
                self.active_dialog = Some(ActiveDialog::ConfirmDelete {
                    paths,
                    permanent,
                    in_vault,
                });
                Task::none()
            }
            Message::CloseDialog => {
                if let Some(cancel) = self.lock_check_cancel.take() {
                    cancel.cancel();
                }
                self.active_dialog = None;
                Task::none()
            }
            Message::DialogSetCreateIsDir(is_dir) => {
                if let Some(ActiveDialog::CreateItem {
                    is_dir: cur, error, ..
                }) = &mut self.active_dialog
                {
                    *cur = is_dir;
                    *error = None;
                }
                operation::focus(dialog_input_id())
            }
            Message::DialogInputChanged(val) => {
                match &mut self.active_dialog {
                    Some(ActiveDialog::CreateItem { name, error, .. })
                    | Some(ActiveDialog::Rename { name, error, .. }) => {
                        *name = val;
                        *error = None;
                    }
                    _ => {}
                }
                Task::none()
            }
            Message::SubmitDialog => self.execute_active_dialog(),
            Message::CopySelected => {
                self.context_menu = None;
                if self
                    .current_tab()
                    .is_some_and(|t| fm_core::is_virtual_telegram_path(&t.current_path))
                {
                    self.clipboard = None;
                    return self.update(Message::Telegram(TelegramDriveMsg::CopySelected));
                }
                let paths = self.selected_paths();
                if !paths.is_empty() {
                    self.clipboard = Some(ClipboardTransfer {
                        mode: CopyMode::Copy,
                        paths,
                    });
                }
                Task::none()
            }
            Message::CutSelected => {
                self.context_menu = None;
                if self
                    .current_tab()
                    .is_some_and(|t| fm_core::is_virtual_telegram_path(&t.current_path))
                {
                    self.clipboard = None;
                    return self.update(Message::Telegram(TelegramDriveMsg::CutSelected));
                }
                let paths = self.selected_paths();
                if !paths.is_empty() {
                    self.clipboard = Some(ClipboardTransfer {
                        mode: CopyMode::Move,
                        paths,
                    });
                }
                Task::none()
            }
            Message::PasteClipboard => {
                self.context_menu = None;
                self.start_clipboard_paste()
            }
            Message::SystemClipboardPasteRead(raw) => {
                let Some(text) = raw else {
                    return Task::none();
                };
                let Some((mode, candidates)) = parse_clipboard_transfer_text(&text) else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            candidates
                                .into_iter()
                                .filter(|p| p.exists())
                                .collect::<Vec<_>>()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    move |paths| Message::SystemClipboardPathsResolved { mode, paths },
                )
            }
            Message::SystemClipboardPathsResolved { mode, paths } => {
                if paths.is_empty() {
                    return Task::none();
                }
                self.start_transfer_with_conflict_check(mode, paths)
            }
            Message::CancelTransfer => {
                if let Some(cancel) = self.transfer_cancel.take() {
                    cancel.cancel();
                }
                Task::none()
            }
            Message::TransferProgress(progress) => {
                let is_active_job = self
                    .active_transfer
                    .as_ref()
                    .is_none_or(|cur| cur.job_id == progress.job_id);
                if !is_active_job {
                    return Task::none();
                }
                match &progress.state {
                    JobState::Running | JobState::Syncing => {
                        self.device_sync_notice = None;
                        self.active_transfer = Some(progress);
                        Task::none()
                    }
                    JobState::Completed => {
                        self.active_transfer = None;
                        self.transfer_cancel = None;
                        self.status_notice = None;
                        let dest = self.active_transfer_dest.take();
                        let expected_paths =
                            std::mem::take(&mut self.active_transfer_expected_paths);
                        let mut extra_bg_reloads = Vec::new();
                        if let Some(dest_dir) = dest.as_deref()
                            && !expected_paths.is_empty()
                        {
                            let mut visible_ids = vec![self.active_tab];
                            if let Some(split) = &self.split_view {
                                visible_ids.push(split.right_tab.id);
                            }
                            let matching_tab_ids: Vec<TabId> = self
                                .tabs
                                .iter()
                                .filter(|t| t.current_path == dest_dir)
                                .map(|t| t.id)
                                .chain(
                                    self.split_view
                                        .as_ref()
                                        .filter(|s| s.right_tab.current_path == dest_dir)
                                        .map(|s| s.right_tab.id),
                                )
                                .collect();
                            for tab_id in matching_tab_ids {
                                self.pending_tab_select_paths
                                    .insert(tab_id, expected_paths.clone());
                                if !visible_ids.contains(&tab_id) {
                                    let req = self.alloc_request_id();
                                    let target_path = self.find_tab_mut(tab_id).map(|tab| {
                                        prepare_tab_for_in_place_reload(tab, req);
                                        tab.current_path.clone()
                                    });
                                    if let Some(path) = target_path {
                                        let cancel = self.reset_tab_cancel(tab_id);
                                        extra_bg_reloads.push(spawn_list_task(
                                            Arc::clone(&self.vfs),
                                            tab_id,
                                            path,
                                            req,
                                            cancel,
                                        ));
                                    }
                                }
                            }
                        }
                        let sync_task = self.set_device_synced_notice(dest.as_deref());
                        let mut batch = vec![self.refresh_visible_panes(), sync_task];
                        batch.extend(extra_bg_reloads);
                        Task::batch(batch)
                    }
                    JobState::Cancelled => {
                        self.active_transfer = None;
                        self.active_transfer_dest = None;
                        self.active_transfer_expected_paths.clear();
                        self.transfer_cancel = None;
                        self.refresh_visible_panes()
                    }
                    JobState::Failed(msg) => {
                        self.active_transfer = None;
                        self.active_transfer_dest = None;
                        self.active_transfer_expected_paths.clear();
                        self.transfer_cancel = None;
                        self.status_notice = Some(msg.clone());
                        self.refresh_visible_panes()
                    }
                }
            }
            Message::DeleteAnimTick => {
                if let Some(active) = &mut self.active_delete {
                    active.anim_phase = (active.anim_phase + 0.035) % 1.0;
                }
                Task::none()
            }
            Message::CancelActiveDelete => {
                if let Some(active) = &mut self.active_delete {
                    if active.progress.phase == DeletePhase::CheckingLocks {
                        if let Some(cancel) = self.lock_check_cancel.take() {
                            cancel.cancel();
                        }
                        self.active_delete = None;
                        self.status_notice =
                            Some(self.strings().delete_cancelled_notice.to_owned());
                        return Task::none();
                    }
                    if active.progress.cancellable && !active.cancelling {
                        active.cancelling = true;
                        if let Some(cancel) = self.delete_cancel.take() {
                            cancel.cancel();
                        }
                    }
                }
                Task::none()
            }
            Message::DeleteJobProgress(progress) => {
                let matches_job = self
                    .active_delete
                    .as_ref()
                    .is_some_and(|d| d.progress.job_id == progress.job_id);
                if !matches_job {
                    return Task::none();
                }
                match &progress.state {
                    JobState::Running | JobState::Syncing => {
                        if let Some(active) = &mut self.active_delete {
                            active.progress = progress;
                        }
                        Task::none()
                    }
                    JobState::Completed => {
                        let Some(active) = self.active_delete.take() else {
                            return Task::none();
                        };
                        self.delete_cancel = None;
                        let strings = self.strings();
                        match progress.phase {
                            DeletePhase::DeletingPermanent => {
                                if progress.items_done > 1 {
                                    self.status_notice = Some(format!(
                                        "{} ({} {})",
                                        strings.delete_completed_notice,
                                        progress.items_done,
                                        strings.delete_items_removed
                                    ));
                                } else {
                                    self.status_notice =
                                        Some(strings.delete_completed_notice.to_owned());
                                }
                                let active_refresh = self.refresh_visible_panes();
                                let trash_tab = self.reload_matching_dir_tabs(
                                    std::path::Path::new(fm_core::VIRTUAL_TRASH_PATH),
                                );
                                Task::batch([active_refresh, trash_tab])
                            }
                            DeletePhase::MovingToTrash => {
                                let restorable_paths: Vec<PathBuf> = active
                                    .targets
                                    .into_iter()
                                    .filter(|p| !self.is_path_inside_unlocked_vault(p))
                                    .collect();
                                if !restorable_paths.is_empty() {
                                    self.push_undo(UndoAction::Trash {
                                        paths: restorable_paths,
                                    });
                                    self.status_notice =
                                        Some(strings.moved_to_trash_undo_hint.to_owned());
                                } else {
                                    self.status_notice =
                                        Some(strings.delete_completed_notice.to_owned());
                                }
                                let active_refresh = self.refresh_visible_panes();
                                let trash_tab = self.reload_matching_dir_tabs(
                                    std::path::Path::new(fm_core::VIRTUAL_TRASH_PATH),
                                );
                                Task::batch([active_refresh, trash_tab])
                            }
                            DeletePhase::EmptyingTrash => {
                                self.undo_stack
                                    .retain(|a| !matches!(a, UndoAction::Trash { .. }));
                                self.status_notice = Some(strings.trash_emptied.to_owned());
                                let active_refresh = self.refresh_visible_panes();
                                let trash_tab = self.reload_matching_dir_tabs(
                                    std::path::Path::new(fm_core::VIRTUAL_TRASH_PATH),
                                );
                                Task::batch([active_refresh, trash_tab])
                            }
                            DeletePhase::CheckingLocks => Task::none(),
                        }
                    }
                    JobState::Cancelled => {
                        let Some(active) = self.active_delete.take() else {
                            return Task::none();
                        };
                        self.delete_cancel = None;
                        if progress.phase == DeletePhase::MovingToTrash {
                            let moved_count = active.progress.items_done as usize;
                            let moved_prefix: Vec<PathBuf> = active
                                .targets
                                .into_iter()
                                .take(moved_count)
                                .filter(|p| !self.is_path_inside_unlocked_vault(p))
                                .collect();
                            if !moved_prefix.is_empty() {
                                self.push_undo(UndoAction::Trash {
                                    paths: moved_prefix,
                                });
                            }
                        }
                        self.status_notice =
                            Some(self.strings().delete_cancelled_notice.to_owned());
                        let active_refresh = self.refresh_visible_panes();
                        let trash_tab = self.reload_matching_dir_tabs(std::path::Path::new(
                            fm_core::VIRTUAL_TRASH_PATH,
                        ));
                        Task::batch([active_refresh, trash_tab])
                    }
                    JobState::Failed(err_msg) => {
                        let Some(active) = self.active_delete.take() else {
                            return Task::none();
                        };
                        self.delete_cancel = None;
                        if fm_core::is_in_use_error_message(err_msg)
                            && matches!(
                                progress.phase,
                                DeletePhase::DeletingPermanent | DeletePhase::MovingToTrash
                            )
                        {
                            return self.inspect_locks_for_failed_op(
                                PendingLockCheckedOp::Delete {
                                    paths: active.targets,
                                    permanent: active.permanent,
                                    in_vault: active.in_vault,
                                },
                            );
                        }
                        self.status_notice = Some(err_msg.clone());
                        self.refresh_visible_panes()
                    }
                }
            }
            Message::DismissDeviceSyncNotice(seq) => {
                if self.device_sync_seq == seq {
                    self.device_sync_notice = None;
                }
                Task::none()
            }
            Message::DismissStatusNotice => {
                self.status_notice = None;
                Task::none()
            }
            Message::FileOpFinished {
                result,
                select_after,
            } => match result {
                Ok(()) => {
                    self.status_notice = None;
                    if let Some(target) = select_after {
                        self.pending_select_path = Some(target);
                    }
                    self.refresh_visible_panes()
                }
                Err(err) => {
                    self.status_notice = Some(format_fs_error_for_ui(&err, self.strings()));
                    Task::none()
                }
            },
            Message::RenameOpFinished { from, to, result } => match result {
                Ok(()) => {
                    self.status_notice = None;
                    self.pending_select_path = Some(to.clone());
                    if let Some(ann) = self.directory_notes.remove(&from) {
                        self.directory_notes.insert(to.clone(), ann);
                    }
                    if self.note_editor_path.as_ref() == Some(&from) {
                        self.note_editor_path = Some(to.clone());
                    }
                    let notes_store = Arc::clone(&self.notes_store);
                    let old_p = from.clone();
                    let new_p = to.clone();
                    let relocate_task = Task::perform(
                        async move {
                            let _ = tokio::task::spawn_blocking(move || {
                                notes_store.relocate_annotation(&old_p, &new_p);
                            })
                            .await;
                        },
                        |()| (),
                    )
                    .discard();
                    self.push_undo(UndoAction::Rename { from, to });
                    Task::batch([relocate_task, self.refresh_visible_panes()])
                }
                Err(err) => {
                    if fm_core::is_in_use_error_message(&err.to_string()) {
                        return self.inspect_locks_for_failed_op(PendingLockCheckedOp::Rename {
                            src: from,
                            dst: to,
                        });
                    }
                    self.status_notice = Some(format_fs_error_for_ui(&err, self.strings()));
                    Task::none()
                }
            },
            Message::FileLockCheckFinished {
                op,
                mut report,
                force_modal_on_empty,
            } => {
                self.lock_check_cancel = None;
                let was_cancelled_delete = matches!(op, PendingLockCheckedOp::Delete { .. })
                    && !force_modal_on_empty
                    && self
                        .active_delete
                        .as_ref()
                        .is_none_or(|d| d.progress.phase != DeletePhase::CheckingLocks)
                    && !matches!(self.active_dialog, Some(ActiveDialog::FileInUse { .. }));
                if was_cancelled_delete {
                    return Task::none();
                }
                if force_modal_on_empty && !report.is_blocked() {
                    report.locked_roots = op.target_paths();
                    report.sandbox_limited = true;
                }
                if report.is_blocked() {
                    if matches!(op, PendingLockCheckedOp::Delete { .. }) {
                        self.active_delete = None;
                    }
                    self.active_dialog = Some(ActiveDialog::FileInUse {
                        op,
                        report,
                        rechecking: false,
                    });
                    Task::none()
                } else {
                    if matches!(self.active_dialog, Some(ActiveDialog::FileInUse { .. })) {
                        self.active_dialog = None;
                    }
                    self.execute_lock_checked_op(op)
                }
            }
            Message::RetryLockedOp => {
                let op = match &mut self.active_dialog {
                    Some(ActiveDialog::FileInUse { op, rechecking, .. }) => {
                        *rechecking = true;
                        op.clone()
                    }
                    _ => return Task::none(),
                };
                self.begin_lock_checked_op(op)
            }
            Message::SkipLockedOp => {
                let filtered = match &self.active_dialog {
                    Some(ActiveDialog::FileInUse { op, report, .. }) => op.without_locked(report),
                    _ => None,
                };
                self.active_dialog = None;
                if let Some(op) = filtered {
                    self.execute_lock_checked_op(op)
                } else {
                    Task::none()
                }
            }
            Message::UndoLastAction => {
                self.context_menu = None;
                let action = self.undo_stack.pop().or_else(|| {
                    self.last_bulk_rename_undo
                        .take()
                        .map(|pairs| UndoAction::BulkRename { pairs })
                });
                let Some(action) = action else {
                    return Task::none();
                };
                match action {
                    UndoAction::Trash { paths } => {
                        let vfs = Arc::clone(&self.vfs);
                        let req_paths = paths.clone();
                        Task::perform(
                            async move { vfs.restore_from_trash(&req_paths).await },
                            move |result| Message::UndoTrashFinished { paths, result },
                        )
                    }
                    UndoAction::Rename { from, to } => {
                        let vfs = Arc::clone(&self.vfs);
                        let src = to.clone();
                        let dst = from.clone();
                        Task::perform(async move { vfs.rename(&src, &dst).await }, move |result| {
                            Message::UndoRenameFinished {
                                restored_path: from,
                                result,
                            }
                        })
                    }
                    UndoAction::BulkRename { pairs } => {
                        self.last_bulk_rename_undo = None;
                        let batch_id = self.next_job_id;
                        self.next_job_id = self.next_job_id.wrapping_add(1).max(1);
                        self.pending_select_paths =
                            pairs.iter().map(|(_, old)| old.clone()).collect();
                        Task::perform(
                            fm_fs::undo_bulk_rename_pairs(
                                pairs,
                                batch_id,
                                fm_core::BulkRenameTargetPolicy::host_default(),
                            ),
                            Message::UndoBulkRenameFinished,
                        )
                    }
                }
            }
            Message::UndoTrashFinished { paths, result } => match result {
                Ok(0) => {
                    self.status_notice = Some(self.strings().undo_nothing_in_trash.to_owned());
                    Task::none()
                }
                Ok(count) => {
                    self.status_notice = Some(self.strings().format_undo_restored(count));
                    self.pending_select_paths = paths.clone();
                    let mut dirs: HashSet<PathBuf> = paths
                        .iter()
                        .filter_map(|p| p.parent().map(std::path::Path::to_path_buf))
                        .collect();
                    dirs.insert(PathBuf::from(fm_core::VIRTUAL_TRASH_PATH));
                    let tasks: Vec<Task<Message>> = dirs
                        .into_iter()
                        .map(|dir| self.reload_matching_dir_tabs(&dir))
                        .collect();
                    Task::batch(tasks)
                }
                Err(err) => {
                    self.status_notice = Some(format_fs_error_for_ui(&err, self.strings()));
                    Task::none()
                }
            },
            Message::UndoRenameFinished {
                restored_path,
                result,
            } => match result {
                Ok(()) => {
                    self.status_notice = Some(self.strings().undo_rename_done.to_owned());
                    self.pending_select_path = Some(restored_path.clone());
                    if let Some(parent) = restored_path.parent() {
                        self.reload_matching_dir_tabs(parent)
                    } else {
                        self.update(Message::RefreshActiveTab)
                    }
                }
                Err(err) => {
                    self.status_notice = Some(format_fs_error_for_ui(&err, self.strings()));
                    Task::none()
                }
            },
            Message::ToggleFavoriteActive => {
                if let Some(cur) = self.current_tab().map(|t| t.current_path.clone()) {
                    if let Some(pos) = self.config.favorites.iter().position(|p| p == &cur) {
                        self.config.favorites.remove(pos);
                    } else {
                        self.config.favorites.push(cur);
                    }
                    return self.persist_config_task();
                }
                Task::none()
            }
            Message::RemoveFavorite(path) => {
                self.context_menu = None;
                if let Some(pos) = self.config.favorites.iter().position(|p| p == &path) {
                    self.config.favorites.remove(pos);
                    return self.persist_config_task();
                }
                Task::none()
            }
            Message::OpenSidebarContextMenu { path, is_favorite } => {
                self.breadcrumb_menu = None;
                self.context_menu = Some(ContextMenuState {
                    kind: ContextMenuKind::SidebarPlace { path, is_favorite },
                    position: self.cursor_position,
                    send_to_open: false,
                });
                Task::none()
            }
            Message::OpenPreferences => {
                self.context_menu = None;
                self.prefs_tab = PreferencesTab::General;
                self.prefs_open = true;
                Task::none()
            }
            Message::OpenAbout => {
                self.context_menu = None;
                self.prefs_tab = PreferencesTab::About;
                self.prefs_open = true;
                Task::none()
            }
            Message::SelectPreferencesTab(tab) => {
                self.prefs_tab = tab;
                Task::none()
            }
            Message::OpenPreferencesContextMenu => {
                self.breadcrumb_menu = None;
                self.context_menu = Some(ContextMenuState {
                    kind: ContextMenuKind::PreferencesMenu,
                    position: self.cursor_position,
                    send_to_open: false,
                });
                Task::none()
            }
            Message::ClosePreferences => {
                self.prefs_open = false;
                Task::none()
            }
            Message::SetDefaultViewMode(mode) => {
                self.config.default_view_mode = mode;
                self.persist_config_task()
            }
            Message::ToggleGridGroupFolders => {
                self.config.grid_group_folders = !self.config.grid_group_folders;
                self.persist_config_task()
            }
            Message::ToggleGridCenterItems => {
                self.config.grid_center_items = !self.config.grid_center_items;
                self.persist_config_task()
            }
            Message::SetGridCenterItems(center) => {
                if self.config.grid_center_items == center {
                    return Task::none();
                }
                self.config.grid_center_items = center;
                self.persist_config_task()
            }
            Message::ToggleSystemIcons => {
                self.config.icon_theme_mode = match self.config.icon_theme_mode {
                    IconThemeMode::Bundled => IconThemeMode::HostSystem,
                    IconThemeMode::HostSystem => IconThemeMode::Bundled,
                };
                if self.config.icon_theme_mode == IconThemeMode::HostSystem {
                    self.system_icon_misses.clear();
                    self.in_flight_system_icons.clear();
                    self.system_icon_generation = self.system_icon_generation.wrapping_add(1);
                }
                let persist = self.persist_config_task();
                let queue = self.queue_visible_system_icons();
                Task::batch([persist, queue])
            }
            Message::ToggleDirsFirst => {
                self.config.dirs_first = !self.config.dirs_first;
                let dirs_first = self.config.dirs_first;
                for tab in &mut self.tabs {
                    tab.sort.dirs_first = dirs_first;
                    apply_tab_filter(tab);
                }
                let persist = self.persist_config_task();
                let thumbs = self.queue_visible_thumbnails();
                Task::batch([persist, thumbs])
            }
            Message::RequestEmptyTrash => {
                self.context_menu = None;
                self.active_dialog = Some(ActiveDialog::ConfirmEmptyTrash);
                Task::none()
            }
            Message::RestoreFromTrash => {
                self.context_menu = None;
                let paths = self.selected_paths();
                if paths.is_empty() {
                    return Task::none();
                }
                let vfs = Arc::clone(&self.vfs);
                let ok_msg = self.strings().trash_restored.to_owned();
                Task::perform(
                    async move { vfs.restore_from_trash(&paths).await.map(|_| ()) },
                    move |result| Message::TrashActionFinished {
                        notice: ok_msg.clone(),
                        clear_trash_undo: false,
                        result,
                    },
                )
            }
            Message::TrashActionFinished {
                notice,
                clear_trash_undo,
                result,
            } => {
                match result {
                    Ok(()) => {
                        if clear_trash_undo {
                            self.undo_stack
                                .retain(|a| !matches!(a, UndoAction::Trash { .. }));
                        }
                        self.status_notice = Some(notice);
                        return self.update(Message::RefreshActiveTab);
                    }
                    Err(err) => {
                        self.status_notice = Some(err.to_string());
                    }
                }
                Task::none()
            }
            Message::ToggleWindowDecorations => {
                self.config.window_decorations = match self.config.window_decorations {
                    WindowDecorationsMode::NativeWm => WindowDecorationsMode::IntegratedCsd,
                    WindowDecorationsMode::IntegratedCsd => WindowDecorationsMode::NativeWm,
                };
                let persist = self.persist_config_task();
                Task::batch([persist, window::toggle_decorations(self.main_window_id)])
            }
            Message::ConfigSaved(err) => {
                if let Some(msg) = err {
                    self.status_notice = Some(msg);
                }
                Task::none()
            }
            Message::OpenDefaultFinished(res) => {
                self.status_notice = res.err().map(|e| e.to_string());
                Task::none()
            }
            Message::OpenNewMenu => {
                self.breadcrumb_menu = None;
                let is_already_new = matches!(
                    self.context_menu.as_ref().map(|m| &m.kind),
                    Some(ContextMenuKind::NewMenu)
                );
                if is_already_new {
                    self.context_menu = None;
                } else {
                    self.context_menu = Some(ContextMenuState {
                        kind: ContextMenuKind::NewMenu,
                        position: self.cursor_position,
                        send_to_open: false,
                    });
                }
                Task::none()
            }
            Message::OpenEntryContextMenu { pane, index } => {
                self.breadcrumb_menu = None;
                self.focus_split_pane(pane);
                let mut side_task = Task::none();
                let mut target_meta = None;
                if let Some(tab) = self.current_tab_mut()
                    && let Some(entry) = tab.visible_entries.get(index)
                {
                    let already_selected = tab.selection.selected_ids.contains(&entry.id);
                    let is_dir = entry.kind.is_dir_like();
                    let posix_mode = if !is_dir
                        && !fm_core::is_virtual_trash_path(&entry.path)
                        && !fm_fs::archive::is_inside_archive_path(&entry.path)
                    {
                        match entry.permissions {
                            PermissionsMeta::PosixMode(mode) => Some(mode),
                            PermissionsMeta::WinAttributes(_) => None,
                        }
                    } else {
                        None
                    };
                    let is_shortcut = views::is_shortcut_entry(entry);
                    target_meta = Some((
                        entry.path.clone(),
                        is_dir,
                        entry.is_vault,
                        is_shortcut,
                        posix_mode,
                    ));
                    if !already_selected {
                        tab.selection.select_single(index, &tab.visible_entries);
                        let single = tab.selection.single_selected(&tab.visible_entries).cloned();
                        tab.selected_telemetry = single.as_ref().map(basic_file_telemetry);
                        side_task = self.dispatch_selection_side_effects(single.as_ref());
                    }
                }
                if let Some((path, is_dir, is_vault, is_shortcut, posix_mode)) = target_meta {
                    self.context_menu = Some(ContextMenuState {
                        kind: ContextMenuKind::Entry {
                            index,
                            path,
                            is_dir,
                            is_vault,
                            is_shortcut,
                            posix_mode,
                        },
                        position: self.cursor_position,
                        send_to_open: false,
                    });
                }
                side_task
            }
            Message::OpenCanvasContextMenu(pane) => {
                self.breadcrumb_menu = None;
                self.focus_split_pane(pane);
                self.context_menu = Some(ContextMenuState {
                    kind: ContextMenuKind::Background,
                    position: self.cursor_position,
                    send_to_open: false,
                });
                Task::none()
            }
            Message::OpenTelegramEntryContextMenu(entry_id) => {
                self.breadcrumb_menu = None;
                if let Some(tg_pane) = self.telegram_pane_in_split() {
                    self.focus_split_pane(tg_pane);
                }
                self.telegram_drive
                    .ensure_entry_selected_for_context_menu(&entry_id);
                self.context_menu = Some(ContextMenuState {
                    kind: ContextMenuKind::TelegramEntry { entry_id },
                    position: self.cursor_position,
                    send_to_open: false,
                });
                Task::none()
            }
            Message::OpenTelegramBackgroundContextMenu => {
                self.breadcrumb_menu = None;
                if let Some(tg_pane) = self.telegram_pane_in_split() {
                    self.focus_split_pane(tg_pane);
                }
                self.context_menu = Some(ContextMenuState {
                    kind: ContextMenuKind::TelegramBackground,
                    position: self.cursor_position,
                    send_to_open: false,
                });
                Task::none()
            }
            Message::CloseContextMenu => {
                self.context_menu = None;
                self.filter_ext_draft.clear();
                Task::none()
            }
            Message::OpenTextInputContextMenu {
                window_id,
                target,
                position,
                selection,
                cursor_index,
            } => {
                self.context_menu = None;
                self.text_input_menu = Some(TextInputMenuState {
                    window_id,
                    target,
                    position,
                    selection,
                    cursor_index,
                });
                Task::none()
            }
            Message::CloseTextInputContextMenu => {
                self.text_input_menu = None;
                Task::none()
            }
            Message::TextInputContextCopy => {
                let Some(menu) = self.text_input_menu.take() else {
                    return Task::none();
                };
                let value = self.text_input_value(&menu.target);
                let input_id = text_input_id_for_target(&menu.target);
                let mut tasks = vec![operation::focus(input_id.clone())];
                if let Some((start, end)) = menu.selection {
                    tasks.push(operation::select_range(input_id, start, end));
                }
                if let Some(copied) = extract_text_input_copy(&value, menu.selection) {
                    tasks.push(clipboard::write(copied));
                }
                Task::batch(tasks)
            }
            Message::TextInputContextCut => {
                let Some(menu) = self.text_input_menu.take() else {
                    return Task::none();
                };
                let value = self.text_input_value(&menu.target);
                let input_id = text_input_id_for_target(&menu.target);
                let Some((cut_text, remaining, next_cursor)) =
                    apply_text_input_cut(&value, menu.selection)
                else {
                    return operation::focus(input_id);
                };
                let side = self.set_text_input_value(&menu.target, remaining);
                Task::batch([
                    clipboard::write(cut_text),
                    side,
                    operation::focus(input_id.clone()),
                    operation::move_cursor_to(input_id, next_cursor),
                ])
            }
            Message::TextInputContextPaste => {
                let Some(menu) = self.text_input_menu.take() else {
                    return Task::none();
                };
                let target = menu.target;
                let selection = menu.selection;
                let cursor_index = menu.cursor_index;
                clipboard::read().map(move |text| Message::TextInputContextPasteRead {
                    target: target.clone(),
                    selection,
                    cursor_index,
                    text,
                })
            }
            Message::TextInputContextPasteRead {
                target,
                selection,
                cursor_index,
                text,
            } => {
                let input_id = text_input_id_for_target(&target);
                let Some(pasted) = text else {
                    return operation::focus(input_id);
                };
                let current = self.text_input_value(&target);
                let (next_val, next_cursor) =
                    apply_text_input_paste(&current, selection, cursor_index, &pasted);
                let side = self.set_text_input_value(&target, next_val);
                Task::batch([
                    side,
                    operation::focus(input_id.clone()),
                    operation::move_cursor_to(input_id, next_cursor),
                ])
            }
            Message::TextInputContextSelectAll => {
                let Some(menu) = self.text_input_menu.take() else {
                    return Task::none();
                };
                let input_id = text_input_id_for_target(&menu.target);
                Task::batch([
                    operation::focus(input_id.clone()),
                    operation::select_all(input_id),
                ])
            }
            Message::ContextMenuSetSendToOpen(open) => {
                if let Some(menu) = self.context_menu.as_mut() {
                    menu.send_to_open = open;
                }
                Task::none()
            }
            Message::CreateShortcutInDir {
                dest_dir,
                fallback_target,
            } => {
                self.context_menu = None;
                let Some(resolved_dest) = dest_dir.or_else(|| self.places.desktop.clone()) else {
                    self.status_notice = Some(self.strings().shortcut_desktop_missing.to_owned());
                    return Task::none();
                };
                let mut targets = self.selected_paths();
                if targets.is_empty() {
                    targets.push(fallback_target);
                }
                targets.retain(|p| {
                    !fm_core::is_virtual_trash_path(p) && !fm_fs::archive::is_inside_archive_path(p)
                });
                if targets.is_empty() {
                    return Task::none();
                }
                let vfs = Arc::clone(&self.vfs);
                let dest_for_task = resolved_dest.clone();
                Task::perform(
                    async move { vfs.create_shortcuts(&targets, &dest_for_task).await },
                    move |result| Message::ShortcutsCreated {
                        dest_dir: resolved_dest.clone(),
                        result,
                    },
                )
            }
            Message::ShortcutsCreated { dest_dir, result } => match result {
                Ok(created) => {
                    if !created.is_empty() {
                        self.status_notice =
                            Some(self.strings().format_shortcuts_created(created.len()));
                    }
                    self.reload_matching_dir_tabs(&dest_dir)
                }
                Err(err) => {
                    self.status_notice = Some(format_fs_error_for_ui(&err, self.strings()));
                    Task::none()
                }
            },
            Message::CopyPath(path) => {
                self.context_menu = None;
                let text = path.to_string_lossy().into_owned();
                self.status_notice = Some(self.strings().path_copied.to_owned());
                clipboard::write(text)
            }
            Message::CopyText(text, notice) => {
                self.context_menu = None;
                self.status_notice = Some(notice);
                clipboard::write(text)
            }
            Message::OpenProperties(path) => {
                self.open_properties_request(path, PropertiesTab::General)
            }
            Message::OpenWithDialog(path) => {
                self.open_properties_request(path, PropertiesTab::OpenWith)
            }
            Message::PropertiesEntryStatLoaded { result, tab } => match result {
                Ok(entry) => self.open_properties_window(entry, tab),
                Err(err) => {
                    self.status_notice = Some(format_fs_error_for_ui(&err, self.strings()));
                    Task::none()
                }
            },
            Message::PropertiesFolderSizeReady {
                window_id,
                request_id,
                size,
            } => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.request_id == request_id
                    && !props.is_locked_vault()
                {
                    props.recursive_size = size;
                    props.size_loading = false;
                }
                Task::none()
            }
            Message::PropertiesVolumeSpaceReady {
                window_id,
                request_id,
                space,
            } => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.request_id == request_id
                {
                    props.volume_space = space;
                }
                Task::none()
            }
            Message::PropertiesTelemetryReady {
                window_id,
                path,
                mime,
                sha,
                git_status,
            } => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.entry.path == path
                    && !props.is_locked_vault()
                {
                    let mut tel = props
                        .telemetry
                        .take()
                        .unwrap_or_else(|| basic_file_telemetry(&props.entry));
                    if mime.is_some() {
                        tel.mime_type = mime;
                    }
                    if let Some((prefix, full)) = sha {
                        tel.sha256_prefix = Some(prefix);
                        tel.sha256_full = Some(full);
                    }
                    if git_status.is_some() {
                        tel.git_status = git_status;
                    }
                    props.telemetry = Some(tel);
                }
                Task::none()
            }
            Message::PropertiesExtraInfoReady {
                window_id,
                path,
                extra,
            } => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.entry.path == path
                    && !props.is_locked_vault()
                {
                    if props.readonly_draft == props.initial_readonly {
                        props.initial_readonly = extra.is_readonly;
                        props.readonly_draft = extra.is_readonly;
                    }
                    props.extra = Some(extra);
                }
                Task::none()
            }
            Message::PropertiesSelectTab(window_id, tab) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id) {
                    if props.is_multi() {
                        props.active_tab = PropertiesTab::General;
                        return Task::none();
                    }
                    props.active_tab = tab;
                }
                if tab == PropertiesTab::OpenWith {
                    return self.maybe_load_open_with_catalog(window_id);
                }
                if tab == PropertiesTab::Permissions {
                    return self.maybe_load_ntfs_acl(window_id);
                }
                Task::none()
            }
            Message::PropertiesNameChanged(window_id, val) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.is_editable()
                {
                    props.draft_name = val;
                    if props.posix_mode_draft.is_some() {
                        props.hidden_draft = props.draft_name.trim_start().starts_with('.');
                    }
                }
                Task::none()
            }
            Message::PropertiesToggleReadonly(window_id) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.is_editable()
                {
                    props.readonly_draft = !props.readonly_draft;
                    if let Some(mode) = &mut props.posix_mode_draft {
                        if props.readonly_draft {
                            *mode &= !0o222;
                        } else {
                            *mode |= 0o200;
                        }
                        props.posix_octal_draft = format!("{:04o}", *mode & 0o7777);
                    }
                }
                Task::none()
            }
            Message::PropertiesToggleHidden(window_id) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.is_editable()
                {
                    props.hidden_draft = !props.hidden_draft;
                    if props.posix_mode_draft.is_some() {
                        if props.hidden_draft {
                            if !props.draft_name.starts_with('.') {
                                props.draft_name.insert(0, '.');
                            }
                        } else {
                            let stripped = props.draft_name.trim_start_matches('.').to_owned();
                            if !stripped.is_empty() {
                                props.draft_name = stripped;
                            } else {
                                props.hidden_draft = true;
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::PropertiesTogglePosixBit(window_id, bit) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.is_editable()
                    && let Some(mode) = &mut props.posix_mode_draft
                {
                    *mode = (*mode ^ bit) & 0o7777;
                    props.readonly_draft = (*mode & 0o222) == 0;
                    props.posix_octal_draft = format!("{:04o}", *mode);
                }
                Task::none()
            }
            Message::PropertiesSetPosixMode(window_id, next_mode) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.is_editable()
                    && let Some(mode) = &mut props.posix_mode_draft
                {
                    let masked = next_mode & 0o7777;
                    *mode = masked;
                    props.readonly_draft = (masked & 0o222) == 0;
                    props.posix_octal_draft = format!("{masked:04o}");
                }
                Task::none()
            }
            Message::PropertiesPosixOctalChanged(window_id, raw) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.is_editable()
                    && let Some(mode) = &mut props.posix_mode_draft
                {
                    let filtered: String = raw
                        .chars()
                        .filter(|c| ('0'..='7').contains(c))
                        .take(4)
                        .collect();
                    props.posix_octal_draft = filtered.clone();
                    if let Some(parsed) = fm_core::domain::parse_posix_octal_mode(&filtered) {
                        *mode = parsed;
                        props.readonly_draft = (parsed & 0o222) == 0;
                    }
                }
                Task::none()
            }
            Message::PropertiesTogglePosixRecursive(window_id) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.is_editable()
                    && props.entry.kind.is_dir_like()
                {
                    props.posix_recursive_draft = !props.posix_recursive_draft;
                }
                Task::none()
            }
            Message::PropertiesToggleExecutable(window_id) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.is_editable()
                    && !props.entry.kind.is_dir_like()
                    && let Some(mode) = &mut props.posix_mode_draft
                {
                    let special = *mode & 0o7000;
                    let base = fm_core::toggle_posix_executable_mode(*mode & 0o0777);
                    *mode = special | base;
                    props.readonly_draft = (*mode & 0o222) == 0;
                    props.posix_octal_draft = format!("{:04o}", *mode);
                }
                Task::none()
            }
            Message::PropertiesCancel(window_id) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id) {
                    if props.applying {
                        return Task::none();
                    }
                    if props.is_dirty() {
                        props.revert_drafts();
                        return Task::none();
                    }
                }
                self.update(Message::ClosePropertiesWindow(window_id))
            }
            Message::PropertiesNtfsAclLoaded {
                window_id,
                path,
                result,
            } => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.entry.path == path
                    && !props.is_locked_vault()
                {
                    props.ntfs_acl_loading = false;
                    match result {
                        Ok(Some(info)) => {
                            props.ntfs_selected_sid =
                                info.principals.first().map(|p| p.sid.clone());
                            props.ntfs_acl_initial = Some(info.clone());
                            props.ntfs_acl_draft = Some(info);
                        }
                        Ok(None) => {}
                        Err(err) => {
                            self.status_notice = Some(err.to_string());
                        }
                    }
                }
                Task::none()
            }
            Message::PropertiesNtfsSelectPrincipal(window_id, sid) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id) {
                    props.ntfs_selected_sid = Some(sid);
                }
                Task::none()
            }
            Message::PropertiesNtfsToggleEditMode(window_id) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.is_editable()
                {
                    props.ntfs_edit_mode = !props.ntfs_edit_mode;
                    if !props.ntfs_edit_mode {
                        props.ntfs_add_input = None;
                    }
                }
                Task::none()
            }
            Message::PropertiesNtfsToggleBit {
                window_id,
                is_allow,
                kind,
            } => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.ntfs_edit_mode
                    && props.is_editable()
                    && let Some(sid) = props.ntfs_selected_sid.clone()
                    && let Some(acl) = &mut props.ntfs_acl_draft
                {
                    acl.toggle_bit(&sid, is_allow, kind);
                }
                Task::none()
            }
            Message::PropertiesNtfsToggleInheritance(window_id) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.ntfs_edit_mode
                    && props.is_editable()
                    && let Some(acl) = &mut props.ntfs_acl_draft
                {
                    acl.inheritance_enabled = !acl.inheritance_enabled;
                    if !acl.inheritance_enabled {
                        for p in &mut acl.principals {
                            p.is_inherited = false;
                        }
                    }
                }
                Task::none()
            }
            Message::PropertiesNtfsOpenAddPrincipal(window_id) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.ntfs_edit_mode
                    && props.is_editable()
                {
                    props.ntfs_add_input = if props.ntfs_add_input.is_some() {
                        None
                    } else {
                        Some(String::new())
                    };
                }
                Task::none()
            }
            Message::PropertiesNtfsAddInputChanged(window_id, val) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && let Some(draft) = &mut props.ntfs_add_input
                {
                    *draft = val;
                }
                Task::none()
            }
            Message::PropertiesNtfsSubmitAddPrincipal(window_id) => {
                let query = self
                    .properties_windows
                    .get(&window_id)
                    .and_then(|p| p.ntfs_add_input.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                let Some(name) = query else {
                    return Task::none();
                };
                Task::perform(fm_fs::lookup_ntfs_account(name), move |result| {
                    Message::PropertiesNtfsAccountResolved { window_id, result }
                })
            }
            Message::PropertiesNtfsAccountResolved { window_id, result } => {
                match result {
                    Ok(principal) => {
                        if let Some(props) = self.properties_windows.get_mut(&window_id)
                            && let Some(acl) = &mut props.ntfs_acl_draft
                        {
                            let sid = principal.sid.clone();
                            if !acl.principals.iter().any(|p| p.sid == sid) {
                                acl.principals.push(principal);
                            }
                            props.ntfs_selected_sid = Some(sid);
                            props.ntfs_add_input = None;
                        }
                    }
                    Err(err) => {
                        self.status_notice = Some(err.to_string());
                    }
                }
                Task::none()
            }
            Message::PropertiesNtfsRemovePrincipal(window_id) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.ntfs_edit_mode
                    && props.is_editable()
                    && let Some(sid) = props.ntfs_selected_sid.clone()
                    && let Some(acl) = &mut props.ntfs_acl_draft
                {
                    acl.principals.retain(|p| p.sid != sid || p.is_inherited);
                    if !acl.principals.iter().any(|p| p.sid == sid) {
                        props.ntfs_selected_sid = acl.principals.first().map(|p| p.sid.clone());
                    }
                }
                Task::none()
            }
            Message::ToggleEntryExecutable { path, next_mode } => {
                self.context_menu = None;
                let target_path = path.clone();
                Task::perform(
                    async move {
                        let patch = fm_fs::PropertyPatch {
                            readonly: None,
                            hidden: None,
                            posix_mode: Some(next_mode),
                            recursive: false,
                        };
                        if let Err(err) =
                            fm_fs::apply_entry_properties(target_path.clone(), patch).await
                        {
                            return (target_path, Err(err));
                        }
                        let stat = fm_fs::stat_entry(target_path.clone()).await;
                        (target_path, stat)
                    },
                    |(path, result)| Message::EntryExecutableToggled { path, result },
                )
            }
            Message::EntryExecutableToggled { path, result } => match result {
                Ok(updated_entry) => {
                    for tab in &mut self.tabs {
                        if let Some(raw) = tab.raw_entries.iter_mut().find(|e| e.path == path) {
                            *raw = updated_entry.clone();
                            apply_tab_filter(tab);
                            if let Some(single) =
                                tab.selection.single_selected(&tab.visible_entries)
                                && single.path == path
                            {
                                tab.selected_telemetry = Some(basic_file_telemetry(single));
                            }
                        }
                    }
                    for props in self.properties_windows.values_mut() {
                        if !props.is_multi() && props.entry.path == path {
                            if let PermissionsMeta::PosixMode(mode) = updated_entry.permissions {
                                let perms = mode & 0o777;
                                props.posix_mode_draft = Some(perms);
                                props.initial_posix_mode = Some(perms);
                            }
                            props.entry = updated_entry.clone();
                        }
                    }
                    self.status_notice = Some(self.strings().prop_applied_notice.to_owned());
                    Task::none()
                }
                Err(err) => {
                    self.status_notice = Some(format_fs_error_for_ui(&err, self.strings()));
                    Task::none()
                }
            },
            Message::PropertiesApply {
                window_id,
                close_after,
            } => {
                let Some(props) = self.properties_windows.get_mut(&window_id) else {
                    return Task::none();
                };
                if props.applying {
                    return Task::none();
                }
                if !props.is_dirty() {
                    if close_after {
                        return self.update(Message::ClosePropertiesWindow(window_id));
                    }
                    return Task::none();
                }
                let trimmed = props.draft_name.trim().to_owned();
                if trimmed.is_empty() || trimmed.contains(['/', '\\']) {
                    self.status_notice = Some(self.strings().invalid_name.to_owned());
                    return Task::none();
                }
                let original_path = props.entry.path.clone();
                let original_name = props.entry.name.to_string();
                let readonly = (props.readonly_draft != props.initial_readonly)
                    .then_some(props.readonly_draft);
                let hidden =
                    (props.hidden_draft != props.initial_hidden).then_some(props.hidden_draft);
                let recursive = props.entry.kind.is_dir_like() && props.posix_recursive_draft;
                let posix_mode = (props.posix_mode_draft != props.initial_posix_mode || recursive)
                    .then_some(props.posix_mode_draft)
                    .flatten();
                let ntfs_acl = (props.ntfs_acl_draft != props.ntfs_acl_initial)
                    .then_some(props.ntfs_acl_draft.clone())
                    .flatten();
                props.applying = true;

                let vfs = Arc::clone(&self.vfs);
                Task::perform(
                    async move {
                        let target_path = if trimmed != original_name {
                            let Some(parent) = original_path.parent() else {
                                return (
                                    original_path.clone(),
                                    Err(FsError::Io {
                                        path: original_path,
                                        message: "caminho pai ausente".to_owned(),
                                    }),
                                );
                            };
                            let dst = parent.join(&trimmed);
                            if let Err(err) = vfs.rename(&original_path, &dst).await {
                                return (original_path, Err(err));
                            }
                            dst
                        } else {
                            original_path.clone()
                        };

                        if readonly.is_some() || hidden.is_some() || posix_mode.is_some() {
                            let patch = fm_fs::PropertyPatch {
                                readonly,
                                hidden,
                                posix_mode,
                                recursive,
                            };
                            if let Err(err) =
                                fm_fs::apply_entry_properties(target_path.clone(), patch).await
                            {
                                return (original_path, Err(err));
                            }
                        }

                        if let Some(acl_info) = ntfs_acl
                            && let Err(err) =
                                fm_fs::apply_ntfs_security(target_path.clone(), acl_info).await
                        {
                            return (original_path, Err(err));
                        }

                        match fm_fs::stat_entry(target_path.clone()).await {
                            Ok(updated_entry) => {
                                let updated_extra = fm_fs::read_entry_extra_info(target_path).await;
                                (original_path, Ok((updated_entry, updated_extra)))
                            }
                            Err(err) => (original_path, Err(err)),
                        }
                    },
                    move |(original_path, result)| Message::PropertiesApplied {
                        window_id,
                        original_path,
                        close_after,
                        result,
                    },
                )
            }
            Message::PropertiesApplied {
                window_id,
                original_path,
                close_after,
                result,
            } => match result {
                Ok((updated_entry, updated_extra)) => {
                    let select_path = updated_entry.path.clone();
                    let mut favorite_config_task = Task::none();
                    if select_path != original_path
                        && let Some(fav) = self
                            .config
                            .favorites
                            .iter_mut()
                            .find(|p| **p == original_path)
                    {
                        *fav = select_path.clone();
                        favorite_config_task = self.persist_config_task();
                    }
                    self.status_notice = Some(self.strings().prop_applied_notice.to_owned());
                    let close_task = if close_after {
                        self.close_properties_window_state(window_id);
                        Task::none()
                    } else {
                        let mut reload_acl = Task::none();
                        if let Some(props) = self.properties_windows.get_mut(&window_id)
                            && props.entry.path == original_path
                        {
                            let (pm, ro) = match updated_entry.permissions {
                                PermissionsMeta::PosixMode(mode) => {
                                    let perms = mode & 0o7777;
                                    (Some(perms), updated_extra.is_readonly)
                                }
                                PermissionsMeta::WinAttributes(_) => {
                                    (None, updated_extra.is_readonly)
                                }
                            };
                            props.draft_name = updated_entry.name.to_string();
                            props.hidden_draft = updated_entry.is_hidden;
                            props.initial_hidden = updated_entry.is_hidden;
                            props.readonly_draft = ro;
                            props.initial_readonly = ro;
                            props.posix_mode_draft = pm;
                            props.initial_posix_mode = pm;
                            props.posix_octal_draft =
                                pm.map(|m| format!("{m:04o}")).unwrap_or_default();
                            props.posix_recursive_draft = false;
                            props.ntfs_edit_mode = false;
                            props.ntfs_add_input = None;
                            if props.ntfs_acl_draft.is_some() {
                                props.ntfs_acl_initial = props.ntfs_acl_draft.clone();
                            }
                            props.entry = updated_entry;
                            props.extra = Some(updated_extra);
                            props.applying = false;
                            if props.active_tab == PropertiesTab::Permissions
                                && props.posix_mode_draft.is_none()
                            {
                                props.ntfs_acl_draft = None;
                                props.ntfs_acl_initial = None;
                                reload_acl = self.maybe_load_ntfs_acl(window_id);
                            }
                        }
                        reload_acl
                    };
                    self.pending_select_path = Some(select_path);
                    let refresh_task = self.update(Message::RefreshActiveTab);
                    Task::batch([close_task, refresh_task, favorite_config_task])
                }
                Err(err) => {
                    if let Some(props) = self.properties_windows.get_mut(&window_id) {
                        props.applying = false;
                    }
                    self.status_notice = Some(err.to_string());
                    Task::none()
                }
            },
            Message::PropertiesOpenDefault(path) => {
                let is_locked = self
                    .properties_windows
                    .values()
                    .any(|p| p.entry.path == path && p.is_locked_vault());
                if is_locked {
                    return self.update(Message::NavigateTo(path));
                }
                self.open_file_respecting_preference(path)
            }
            Message::PropertiesOpenWithLoaded {
                window_id,
                path,
                result,
            } => {
                let mut icon_task = Task::none();
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && props.entry.path == path
                {
                    props.open_with_loading = false;
                    match result {
                        Ok(catalog) => {
                            let saved_default = self
                                .config
                                .open_with_defaults
                                .get(catalog.type_key.as_str())
                                .map(|a| a.app_id.clone());
                            if props.open_with_selected_id.is_none() {
                                props.open_with_selected_id = saved_default
                                    .or_else(|| {
                                        catalog.system_default.as_ref().map(|a| a.id.to_string())
                                    })
                                    .or_else(|| {
                                        catalog.recommended.first().map(|a| a.id.to_string())
                                    });
                            }
                            let batch_cancel = props.cancel.clone().unwrap_or_default();
                            icon_task = self.queue_open_with_icons(&catalog, batch_cancel);
                            if let Some(props_mut) = self.properties_windows.get_mut(&window_id) {
                                props_mut.open_with_catalog = Some(catalog);
                            }
                        }
                        Err(err) => {
                            if !matches!(err, FsError::Cancelled) {
                                self.status_notice = Some(err.to_string());
                            }
                        }
                    }
                }
                icon_task
            }
            Message::OpenWithIconsBatchLoaded(items) => {
                for (hint, handle) in items {
                    self.open_with_icons_in_flight.remove(&hint);
                    if let Some(h) = handle {
                        if self.open_with_icons.len() >= 64 {
                            self.open_with_icons.clear();
                        }
                        self.open_with_icons.insert(hint, h);
                    }
                }
                Task::none()
            }
            Message::OpenWithSelectApp(window_id, app_id) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id) {
                    props.open_with_selected_id = Some(app_id);
                }
                Task::none()
            }
            Message::OpenWithCustomCommandChanged(window_id, val) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id) {
                    props.open_with_custom_command = val;
                    if !props.open_with_custom_command.trim().is_empty() {
                        props.open_with_selected_id = None;
                    }
                }
                Task::none()
            }
            Message::OpenWithAddCustom(window_id) => {
                let Some(props) = self.properties_windows.get(&window_id).cloned() else {
                    return Task::none();
                };
                let cmd = props.open_with_custom_command.trim();
                let Some(assoc) = custom_association_from_command(cmd) else {
                    return Task::none();
                };
                let type_key = open_with_props_type_key(&props);
                let list = self
                    .config
                    .open_with_custom_apps
                    .entry(type_key.clone())
                    .or_default();
                if let Some(existing) = list.iter_mut().find(|a| a.app_id == assoc.app_id) {
                    *existing = assoc.clone();
                } else {
                    list.push(assoc.clone());
                }
                if let Some(props_mut) = self.properties_windows.get_mut(&window_id) {
                    props_mut.open_with_selected_id = Some(assoc.app_id.clone());
                    props_mut.open_with_custom_command.clear();
                }
                let mut custom_hints = Vec::new();
                if let Some(hint) = assoc.icon_hint.as_deref() {
                    custom_hints.push(hint.to_owned());
                }
                let batch_cancel = self
                    .properties_windows
                    .get(&window_id)
                    .and_then(|p| p.cancel.clone())
                    .unwrap_or_default();
                let icon_task = self.queue_open_with_icon_hints(custom_hints, batch_cancel);
                let save_task = self.persist_config_task();
                Task::batch([save_task, icon_task])
            }
            Message::OpenWithSetDefault(window_id) => {
                let Some(props) = self.properties_windows.get(&window_id).cloned() else {
                    return Task::none();
                };
                let Some((type_key, assoc)) = self.resolve_open_with_selection(&props) else {
                    return Task::none();
                };
                self.config
                    .open_with_defaults
                    .insert(type_key.clone(), assoc.clone());
                if assoc.app_id.starts_with("custom:") {
                    let list = self
                        .config
                        .open_with_custom_apps
                        .entry(type_key.clone())
                        .or_default();
                    if !list.iter().any(|a| a.app_id == assoc.app_id) {
                        list.push(assoc.clone());
                    }
                }
                if let Some(props_mut) = self.properties_windows.get_mut(&window_id) {
                    props_mut.open_with_selected_id = Some(assoc.app_id.clone());
                }
                self.status_notice = Some(self.strings().open_with_saved.to_owned());
                let save_cfg = self.persist_config_task();
                let sync_sys = Task::perform(
                    fm_fs::save_open_with_system_default(type_key, assoc),
                    Message::OpenWithSystemSyncFinished,
                );
                Task::batch([save_cfg, sync_sys])
            }
            Message::OpenWithResetDefault(window_id) => {
                let Some(props) = self.properties_windows.get(&window_id).cloned() else {
                    return Task::none();
                };
                let type_key = open_with_props_type_key(&props);
                self.config.open_with_defaults.remove(&type_key);
                if let Some(ext_key) = extension_fallback_key(&props.entry.path) {
                    self.config.open_with_defaults.remove(&ext_key);
                }
                if let Some(props_mut) = self.properties_windows.get_mut(&window_id) {
                    props_mut.open_with_selected_id = None;
                    props_mut.open_with_catalog = None;
                }
                self.status_notice = Some(self.strings().open_with_reset_done.to_owned());
                let save_cfg = self.persist_config_task();
                let reset_sys = Task::perform(
                    fm_fs::reset_open_with_system_default(type_key),
                    Message::OpenWithSystemSyncFinished,
                );
                let reload = self.maybe_load_open_with_catalog(window_id);
                Task::batch([save_cfg, reset_sys, reload])
            }
            Message::OpenWithSystemSyncFinished(result) => {
                if let Err(err) = result {
                    self.status_notice = Some(err.to_string());
                }
                Task::none()
            }
            Message::OpenWithOpenNow(window_id) => {
                let Some(props) = self.properties_windows.get(&window_id) else {
                    return Task::none();
                };
                let Some((_, assoc)) = self.resolve_open_with_selection(props) else {
                    return Task::none();
                };
                let path = props.entry.path.clone();
                let record_task = self.record_recent_file_task(&path);
                let vfs = Arc::clone(&self.vfs);
                let open_task = Task::perform(
                    async move { vfs.open_with(&path, &assoc).await },
                    Message::OpenDefaultFinished,
                );
                Task::batch([record_task, open_task])
            }
            Message::OpenWithToggleExecPicker(window_id) => {
                let Some(props) = self.properties_windows.get_mut(&window_id) else {
                    return Task::none();
                };
                if props.exec_picker.is_some() {
                    props.exec_picker = None;
                    return Task::none();
                }
                let start_dir = default_exec_picker_dir(&self.places);
                props.exec_picker = Some(ExecPickerState {
                    current_dir: start_dir.clone(),
                    entries: Vec::new(),
                    loading: true,
                    error: None,
                });
                self.load_exec_picker_dir(window_id, start_dir)
            }
            Message::OpenWithExecPickerNavigate(window_id, dir) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && let Some(picker) = &mut props.exec_picker
                {
                    picker.current_dir = dir.clone();
                    picker.loading = true;
                    picker.error = None;
                }
                self.load_exec_picker_dir(window_id, dir)
            }
            Message::OpenWithExecPickerLoaded {
                window_id,
                dir,
                result,
            } => {
                if let Some(props) = self.properties_windows.get_mut(&window_id)
                    && let Some(picker) = &mut props.exec_picker
                    && picker.current_dir == dir
                {
                    picker.loading = false;
                    match result {
                        Ok(snap) => {
                            let mut entries: Vec<FileEntry> =
                                snap.entries.into_iter().filter(|e| !e.is_hidden).collect();
                            let sort = fm_core::SortSpec::default();
                            entries.sort_by(|a, b| sort.compare(a, b));
                            picker.entries = entries;
                            picker.error = None;
                        }
                        Err(err) => {
                            picker.entries.clear();
                            picker.error = Some(err.to_string());
                        }
                    }
                }
                Task::none()
            }
            Message::OpenWithExecPickerPick(window_id, path) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id) {
                    props.open_with_custom_command = quote_exec_path_if_needed(&path);
                    props.open_with_selected_id = None;
                    props.exec_picker = None;
                }
                Task::none()
            }
            Message::OpenWithExecPickerClose(window_id) => {
                if let Some(props) = self.properties_windows.get_mut(&window_id) {
                    props.exec_picker = None;
                }
                Task::none()
            }
            Message::FocusPropertiesWindow(window_id) => {
                self.bring_properties_window_to_front(window_id);
                Task::none()
            }
            Message::DragPropertiesWindow(window_id) => {
                self.bring_properties_window_to_front(window_id);
                if let Some(props) = self.properties_windows.get(&window_id) {
                    let (x, y, _, _) = effective_properties_modal_rect(self, props);
                    if let Some(props_mut) = self.properties_windows.get_mut(&window_id) {
                        props_mut.modal_offset = Some((x, y));
                    }
                    self.dragging_properties_modal = Some((window_id, self.cursor_position, x, y));
                }
                Task::none()
            }
            Message::ClosePropertiesWindow(window_id) => {
                self.close_properties_window_state(window_id);
                Task::none()
            }
            Message::OpenFilterMenu => {
                self.breadcrumb_menu = None;
                let is_already_filter = matches!(
                    self.context_menu.as_ref().map(|m| &m.kind),
                    Some(ContextMenuKind::FilterMenu)
                );
                if is_already_filter {
                    self.context_menu = None;
                    self.filter_ext_draft.clear();
                    Task::none()
                } else {
                    self.filter_ext_draft.clear();
                    self.context_menu = Some(ContextMenuState {
                        kind: ContextMenuKind::FilterMenu,
                        position: self.cursor_position,
                        send_to_open: false,
                    });
                    operation::focus(filter_ext_input_id())
                }
            }
            Message::SetExtensionFilter(ext) => {
                self.context_menu = None;
                self.filter_ext_draft.clear();
                if let Some(tab) = self.current_tab_mut() {
                    tab.extension_filter = ext;
                    apply_tab_filter(tab);
                }
                self.canvas_scroll_y = 0.0;
                self.queue_visible_thumbnails()
            }
            Message::FilterExtDraftChanged(val) => {
                self.filter_ext_draft = val;
                let normalized = fm_core::normalize_extension_filter_input(&self.filter_ext_draft);
                if let Some(tab) = self.current_tab_mut() {
                    tab.extension_filter = normalized;
                    apply_tab_filter(tab);
                }
                self.canvas_scroll_y = 0.0;
                self.queue_visible_thumbnails()
            }
            Message::SubmitFilterExtDraft => {
                self.context_menu = None;
                self.filter_ext_draft.clear();
                Task::none()
            }
            Message::StartColumnResize(idx) => {
                if idx < 4 {
                    self.resizing_col = Some((idx, self.cursor_position.x, self.table_col_weights));
                }
                Task::none()
            }
            Message::StartSidebarResize => {
                let current_w = views::sidebar::effective_sidebar_width(self, self.strings());
                let start_x = if self.cursor_position.x > 1.0 {
                    self.cursor_position.x
                } else {
                    current_w
                };
                self.resizing_sidebar = Some((start_x, current_w));
                Task::none()
            }
            Message::StartInspectorResize => {
                let current_w = views::inspector::effective_inspector_width(self);
                let start_x = if self.cursor_position.x > 1.0 {
                    self.cursor_position.x
                } else {
                    (self.window_size.width - current_w).max(0.0)
                };
                self.resizing_inspector = Some((start_x, current_w));
                Task::none()
            }
            Message::StartPropertiesResize(window_id) => {
                self.bring_properties_window_to_front(window_id);
                if let Some(props) = self.properties_windows.get(&window_id) {
                    let (x, y, w, h) = effective_properties_modal_rect(self, props);
                    if let Some(props_mut) = self.properties_windows.get_mut(&window_id) {
                        props_mut.modal_offset = Some((x, y));
                    }
                    self.resizing_properties_modal =
                        Some((window_id, self.cursor_position, x, y, w, h));
                }
                Task::none()
            }
            Message::SidebarDividerHovered(hovered) => {
                self.sidebar_divider_hovered = hovered;
                Task::none()
            }
            Message::ResetSidebarWidth => {
                self.resizing_sidebar = None;
                self.config.sidebar_width = None;
                self.persist_config_task()
            }
            Message::InspectorDividerHovered(hovered) => {
                self.inspector_divider_hovered = hovered;
                Task::none()
            }
            Message::ResetInspectorWidth => {
                self.resizing_inspector = None;
                self.config.inspector_width = None;
                self.canvas_viewport_width = None;
                if let Some(split) = &mut self.split_view {
                    split.right_viewport_width = None;
                }
                self.persist_config_task()
            }
            Message::StartContextMenuResize {
                initial_width,
                from_left_edge,
            } => {
                self.resizing_context_menu =
                    Some((self.cursor_position.x, initial_width, from_left_edge));
                Task::none()
            }
            Message::ContextMenuDividerHovered(hovered) => {
                self.context_menu_divider_hovered = hovered;
                Task::none()
            }
            Message::ResetContextMenuWidth => {
                self.resizing_context_menu = None;
                self.config.context_menu_width = None;
                self.persist_config_task()
            }
            Message::EndColumnResize(window_id) => {
                if window_id != self.main_window_id {
                    return Task::none();
                }
                self.resizing_col = None;
                self.resizing_properties_modal = None;
                self.dragging_properties_modal = None;
                self.dragging_quicklook_modal = None;
                self.resizing_quicklook_modal = None;
                if let Some(split) = &mut self.split_view {
                    split.resizing = None;
                }
                if let Some(modal) = &mut self.bulk_rename_modal {
                    modal.dragging_modal = None;
                    modal.resizing_modal = None;
                }
                if let Some(modal) = &mut self.compress_modal {
                    modal.dragging_modal = None;
                }
                if let Some(modal) = &mut self.duplicate_finder {
                    modal.dragging_modal = None;
                    modal.resizing_modal = None;
                }
                if let Some(modal) = &mut self.disk_analyzer {
                    modal.dragging_modal = None;
                    modal.resizing_modal = None;
                }
                let mut tasks = Vec::new();
                if self.resizing_sidebar.take().is_some()
                    || self.resizing_inspector.take().is_some()
                    || self.resizing_context_menu.take().is_some()
                {
                    tasks.push(self.persist_config_task());
                }
                if self.entry_drag.is_some() {
                    tasks.push(self.finish_entry_drag());
                }
                if self.layout_drag.is_some() {
                    self.finish_layout_drag();
                }
                Task::batch(tasks)
            }
            Message::StepGridCardWidth(delta) => {
                self.grid_zoom_dirty = false;
                let is_detail = self
                    .current_tab()
                    .is_some_and(|t| t.view_mode == ViewMode::DetailTable);
                if is_detail {
                    self.config.detail_icon_size = views::virtualized::clamp_detail_icon_size(
                        self.config.detail_icon_size + delta,
                    );
                } else {
                    self.config.grid_card_width = views::virtualized::clamp_grid_card_width(
                        self.config.grid_card_width + delta,
                    );
                }
                let persist = self.persist_config_task();
                let thumbs = self.queue_visible_thumbnails();
                Task::batch([persist, thumbs])
            }
            Message::ResetGridCardWidth => {
                self.grid_zoom_dirty = false;
                let is_detail = self
                    .current_tab()
                    .is_some_and(|t| t.view_mode == ViewMode::DetailTable);
                if is_detail {
                    self.config.detail_icon_size = views::virtualized::DETAIL_ICON_SIZE_DEFAULT;
                } else {
                    self.config.grid_card_width = views::virtualized::GRID_CARD_WIDTH_DEFAULT;
                }
                let persist = self.persist_config_task();
                let thumbs = self.queue_visible_thumbnails();
                Task::batch([persist, thumbs])
            }
            Message::CtrlWheelZoom(delta) => {
                let px_delta = wheel_zoom_delta(delta);
                if px_delta.abs() <= f32::EPSILON {
                    return Task::none();
                }
                let is_detail = self
                    .current_tab()
                    .is_some_and(|t| t.view_mode == ViewMode::DetailTable);
                if is_detail {
                    let next = views::virtualized::clamp_detail_icon_size(
                        self.config.detail_icon_size + px_delta,
                    );
                    if (next - self.config.detail_icon_size).abs() <= f32::EPSILON {
                        return Task::none();
                    }
                    self.config.detail_icon_size = next;
                } else {
                    let next = views::virtualized::clamp_grid_card_width(
                        self.config.grid_card_width + px_delta,
                    );
                    if (next - self.config.grid_card_width).abs() <= f32::EPSILON {
                        return Task::none();
                    }
                    self.config.grid_card_width = next;
                }
                self.grid_zoom_dirty = true;
                self.zoom_save_seq = self.zoom_save_seq.wrapping_add(1);
                let seq = self.zoom_save_seq;
                let thumbs = self.queue_visible_thumbnails();
                let save_debounce = Task::perform(
                    async move {
                        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                        seq
                    },
                    Message::FlushZoomConfig,
                );
                Task::batch([thumbs, save_debounce])
            }
            Message::FlushZoomConfig(seq) => {
                if seq == self.zoom_save_seq && self.grid_zoom_dirty {
                    self.grid_zoom_dirty = false;
                    return self.persist_config_task();
                }
                Task::none()
            }
            Message::CursorMoved {
                window_id,
                position: pos,
            } => {
                if window_id != self.main_window_id {
                    return Task::none();
                }
                self.cursor_position = pos;
                if let Some((idx, start_x, initial_weights)) = self.resizing_col
                    && idx < 4
                {
                    let content_width = (self.window_size.width - 280.0).max(480.0);
                    let delta_weight = ((pos.x - start_x) / content_width) * 100.0;
                    let pair_sum = initial_weights[idx] + initial_weights[idx + 1];
                    let min_w = 6.0_f32;
                    let max_w = (pair_sum - min_w).max(min_w);
                    let new_left = (initial_weights[idx] + delta_weight).clamp(min_w, max_w);
                    self.table_col_weights[idx] = new_left;
                    self.table_col_weights[idx + 1] = pair_sum - new_left;
                }
                if let Some((start_x, initial_w)) = self.resizing_sidebar {
                    let effective_x = if self.active_layout().sidebar_side == SidePosition::Right {
                        start_x + (start_x - pos.x)
                    } else {
                        pos.x
                    };
                    self.config.sidebar_width = Some(compute_dragged_sidebar_width(
                        initial_w,
                        start_x,
                        effective_x,
                        self.window_size.width,
                    ));
                }
                if let Some((start_x, initial_w)) = self.resizing_inspector {
                    let effective_x = if self.active_layout().inspector_side == SidePosition::Left {
                        start_x + (start_x - pos.x)
                    } else {
                        pos.x
                    };
                    self.config.inspector_width = Some(compute_dragged_inspector_width(
                        initial_w,
                        start_x,
                        effective_x,
                        self.window_size.width,
                    ));
                    self.canvas_viewport_width = None;
                    if let Some(split) = &mut self.split_view {
                        split.right_viewport_width = None;
                    }
                }
                if let Some((start_x, initial_w, from_left_edge)) = self.resizing_context_menu {
                    let delta = if from_left_edge {
                        start_x - pos.x
                    } else {
                        pos.x - start_x
                    };
                    self.config.context_menu_width = Some(views::modals::clamp_context_menu_width(
                        initial_w + delta,
                        self.window_size.width,
                    ));
                }
                if let Some(split) = &mut self.split_view
                    && let Some((start_x, initial_ratio)) = split.resizing
                {
                    let sidebar_w = if self.config.sidebar_collapsed {
                        Spacing::SIDEBAR_COLLAPSED_WIDTH
                    } else {
                        self.config.sidebar_width.unwrap_or(Spacing::SIDEBAR_WIDTH)
                    };
                    let inspector_w = if self.config.show_inspector {
                        views::inspector::clamp_inspector_width(
                            self.config
                                .inspector_width
                                .unwrap_or(Spacing::INSPECTOR_WIDTH),
                            self.window_size.width,
                        )
                    } else {
                        0.0
                    };
                    let avail =
                        (self.window_size.width - sidebar_w - inspector_w - 40.0).max(320.0);
                    split.ratio = compute_split_ratio(initial_ratio, start_x, pos.x, avail);
                    split.right_viewport_width = None;
                    self.canvas_viewport_width = None;
                }
                if let Some((start, start_x, start_y)) = self.dragging_quicklook_modal {
                    let (_, _, w, h) = self.effective_quicklook_rect();
                    self.quicklook_modal_offset = Some(crate::bulk_rename::clamp_modal_pos(
                        start_x + (pos.x - start.x),
                        start_y + (pos.y - start.y),
                        w,
                        h,
                        self.window_size,
                    ));
                }
                if let Some((start, anchor_x, anchor_y, initial_w, initial_h)) =
                    self.resizing_quicklook_modal
                {
                    self.quicklook_modal_size =
                        Some(crate::bulk_rename::compute_dragged_modal_size(
                            (anchor_x, anchor_y),
                            (initial_w, initial_h),
                            (QUICKLOOK_MIN_W, QUICKLOOK_MIN_H),
                            start,
                            pos,
                            self.window_size,
                        ));
                }
                if let Some((win_id, start, start_x, start_y)) = self.dragging_properties_modal {
                    let win_size = self.window_size;
                    if let Some(props) = self.properties_windows.get_mut(&win_id) {
                        let (w, h) = clamp_properties_modal_size(
                            props.modal_size.0,
                            props.modal_size.1,
                            win_size,
                        );
                        props.modal_offset = Some(clamp_properties_modal_pos(
                            start_x + (pos.x - start.x),
                            start_y + (pos.y - start.y),
                            w,
                            h,
                            win_size,
                        ));
                    }
                }
                if let Some((win_id, start, anchor_x, anchor_y, initial_w, initial_h)) =
                    self.resizing_properties_modal
                {
                    let win_size = self.window_size;
                    if let Some(props) = self.properties_windows.get_mut(&win_id) {
                        props.modal_size = compute_dragged_properties_modal_size(
                            anchor_x, anchor_y, initial_w, initial_h, start, pos, win_size,
                        );
                    }
                }
                if let Some(modal) = &mut self.bulk_rename_modal {
                    if let Some((start, start_x, start_y)) = modal.dragging_modal {
                        let (w, h) = crate::bulk_rename::clamp_modal_size(
                            modal.modal_size.0,
                            modal.modal_size.1,
                            crate::bulk_rename::BULK_RENAME_MIN_W,
                            crate::bulk_rename::BULK_RENAME_MIN_H,
                            self.window_size,
                        );
                        modal.modal_offset = Some(crate::bulk_rename::clamp_modal_pos(
                            start_x + (pos.x - start.x),
                            start_y + (pos.y - start.y),
                            w,
                            h,
                            self.window_size,
                        ));
                    }
                    if let Some((start, anchor_x, anchor_y, initial_w, initial_h)) =
                        modal.resizing_modal
                    {
                        modal.modal_size = crate::bulk_rename::compute_dragged_modal_size(
                            (anchor_x, anchor_y),
                            (initial_w, initial_h),
                            (
                                crate::bulk_rename::BULK_RENAME_MIN_W,
                                crate::bulk_rename::BULK_RENAME_MIN_H,
                            ),
                            start,
                            pos,
                            self.window_size,
                        );
                    }
                }
                if let Some(modal) = &mut self.compress_modal
                    && let Some((start, start_x, start_y)) = modal.dragging_modal
                {
                    modal.modal_offset = Some(crate::archive_jobs::clamp_compress_drag_pos(
                        start,
                        start_x,
                        start_y,
                        pos,
                        self.window_size,
                    ));
                }
                if let Some(modal) = &mut self.duplicate_finder {
                    if let Some((start, start_x, start_y)) = modal.dragging_modal {
                        modal.modal_offset =
                            Some(crate::duplicate_finder::clamp_duplicate_drag_pos(
                                modal,
                                start,
                                start_x,
                                start_y,
                                pos,
                                self.window_size,
                            ));
                    }
                    if let Some((start, anchor_x, anchor_y, initial_w, initial_h)) =
                        modal.resizing_modal
                    {
                        modal.modal_size = crate::duplicate_finder::clamp_duplicate_resize_size(
                            anchor_x,
                            anchor_y,
                            initial_w,
                            initial_h,
                            start,
                            pos,
                            self.window_size,
                        );
                    }
                }
                if let Some(modal) = &mut self.disk_analyzer {
                    if let Some((start, start_x, start_y)) = modal.dragging_modal {
                        modal.modal_offset = Some(crate::disk_analyzer::clamp_disk_drag_pos(
                            start_x,
                            start_y,
                            start,
                            pos,
                            modal.modal_size,
                            self.window_size,
                        ));
                    }
                    if let Some((start, anchor_x, anchor_y, initial_w, initial_h)) =
                        modal.resizing_modal
                    {
                        modal.modal_size = crate::disk_analyzer::clamp_disk_resize_size(
                            anchor_x,
                            anchor_y,
                            initial_w,
                            initial_h,
                            start,
                            pos,
                            self.window_size,
                        );
                    }
                }
                Task::none()
            }
            Message::MetaCacheReady(cache) => {
                self.metadata_cache = cache;
                Task::none()
            }
            Message::CheckForUpdates { manual } => {
                if let Some(prev) = self.update_check_cancel.take() {
                    prev.cancel();
                }
                let cancel = CancellationToken::new();
                self.update_check_cancel = Some(cancel.clone());
                if manual {
                    self.update_state = UpdateCheckState::Checking;
                }
                let current_version = env!("CARGO_PKG_VERSION").to_owned();
                Task::perform(
                    async move {
                        crate::updater::fetch_latest_stable_release(current_version, cancel).await
                    },
                    move |result| Message::UpdateCheckFinished { manual, result },
                )
            }
            Message::UpdateCheckFinished { manual, result } => {
                self.update_check_cancel = None;
                match result {
                    Ok(Some(info)) => {
                        self.config.last_update_check_unix = Some(now_unix_secs());
                        if manual {
                            self.update_banner_dismissed_session = false;
                            if self.config.dismissed_update_tag.as_deref()
                                == Some(info.tag_name.as_str())
                            {
                                self.config.dismissed_update_tag = None;
                            }
                        }
                        self.update_state = UpdateCheckState::Available(info);
                        self.persist_config_task()
                    }
                    Ok(None) => {
                        self.config.last_update_check_unix = Some(now_unix_secs());
                        self.update_state = UpdateCheckState::UpToDate;
                        self.persist_config_task()
                    }
                    Err(err) => {
                        tracing::debug!("Update check failed: {err}");
                        if manual {
                            self.update_state = UpdateCheckState::Error(err);
                        } else if matches!(self.update_state, UpdateCheckState::Checking) {
                            self.update_state = UpdateCheckState::Idle;
                        }
                        Task::none()
                    }
                }
            }
            Message::OpenUpdateReleasePage(url) => {
                if let Err(err) = crate::updater::open_release_page_async(url) {
                    self.status_notice = Some(err);
                }
                Task::none()
            }
            Message::DismissUpdateSession => {
                self.update_banner_dismissed_session = true;
                Task::none()
            }
            Message::DismissUpdateVersion(tag) => {
                self.update_banner_dismissed_session = true;
                self.config.dismissed_update_tag = Some(tag);
                self.persist_config_task()
            }
            Message::ToggleAutoCheckUpdates => {
                self.config.check_updates_on_startup = !self.config.check_updates_on_startup;
                self.persist_config_task()
            }
            Message::ToggleStartupLocation => {
                self.config.startup_location = self.config.startup_location.toggled();
                if self.config.startup_location != fm_core::StartupLocation::Home {
                    self.record_active_last_visited_dir();
                }
                self.persist_config_task()
            }
            Message::ToggleRecentFiles => {
                self.config.show_recent_files = !self.config.show_recent_files;
                let mut tasks = Vec::new();
                if !self.config.show_recent_files {
                    self.config.clear_recent_files();
                    if self.active_sidebar == Some(SidebarTarget::Recent) {
                        self.active_sidebar = Some(SidebarTarget::Home);
                    }
                    let recent_dir = std::path::Path::new(fm_core::VIRTUAL_RECENT_PATH);
                    let (_, redirect_task) = self.release_tabs_under_mount(recent_dir);
                    tasks.push(redirect_task);
                }
                tasks.push(self.persist_config_task());
                Task::batch(tasks)
            }
            Message::ClearRecentFiles => {
                self.context_menu = None;
                self.config.clear_recent_files();
                let persist = self.persist_config_task();
                let reload = self
                    .reload_matching_dir_tabs(std::path::Path::new(fm_core::VIRTUAL_RECENT_PATH));
                Task::batch([persist, reload])
            }
            Message::RemoveFromRecent(path) => {
                self.context_menu = None;
                if self.config.remove_recent_file(&path) {
                    let persist = self.persist_config_task();
                    let reload = self.reload_matching_dir_tabs(std::path::Path::new(
                        fm_core::VIRTUAL_RECENT_PATH,
                    ));
                    return Task::batch([persist, reload]);
                }
                Task::none()
            }
            Message::OpenEntryParentLocation(path) => {
                self.context_menu = None;
                if let Some(parent) = path.parent().map(PathBuf::from) {
                    self.pending_select_path = Some(path);
                    self.active_sidebar = None;
                    return self.navigate_active_tab(parent);
                }
                Task::none()
            }
            Message::OpenShortcutTargetLocation(path) => {
                self.context_menu = None;
                Task::perform(
                    fm_fs::resolve_shortcut_target(path),
                    Message::ShortcutTargetResolved,
                )
            }
            Message::ShortcutTargetResolved(Ok(target)) => {
                self.active_sidebar = None;
                if let Some(parent) = target.parent().map(PathBuf::from) {
                    self.pending_select_path = Some(target);
                    return self.navigate_active_tab(parent);
                }
                self.navigate_active_tab(target)
            }
            Message::ShortcutTargetResolved(Err(err)) => {
                self.status_notice = Some(err.to_string());
                Task::none()
            }
            Message::WindowResized { window_id, size } => {
                if window_id == self.main_window_id {
                    self.window_size = size;
                    self.canvas_viewport_width = None;
                    if let Some(split) = &mut self.split_view {
                        split.right_viewport_width = None;
                    }
                }
                Task::none()
            }
            Message::MonitorSizeReady(Some(mon)) => {
                let fitted = fit_window_size_to_monitor(mon);
                self.window_size = fitted;
                self.canvas_viewport_width = None;
                if let Some(split) = &mut self.split_view {
                    split.right_viewport_width = None;
                }
                let x = ((mon.width - fitted.width) * 0.5).max(8.0);
                let y = ((mon.height - 48.0 - fitted.height) * 0.5).max(16.0);
                let mut tasks = vec![window::resize(self.main_window_id, fitted)];
                // No protocolo Wayland, clientes não posicionam janelas em coordenadas globais.
                if !fm_fs::detect_display_server().is_wayland() {
                    tasks.push(window::move_to(self.main_window_id, iced::Point::new(x, y)));
                }
                Task::batch(tasks)
            }
            Message::MonitorSizeReady(None) => Task::none(),
            Message::WindowClosed(window_id) => {
                if window_id == self.main_window_id {
                    self.record_active_last_visited_dir();
                    self.vfs.vaults().lock_all_vaults();
                    let _ = fm_fs::save_config_blocking(&self.config);
                    if let Some(mut modal) = self.bulk_rename_modal.take()
                        && let Some(cancel) = modal.tags_cancel.take()
                    {
                        cancel.cancel();
                    }
                    for (_, runtime) in std::mem::take(&mut self.archive_jobs) {
                        runtime.cancel.cancel();
                    }
                    if let Some(mut dup) = self.duplicate_finder.take()
                        && let Some(cancel) = dup.cancel.take()
                    {
                        cancel.cancel();
                    }
                    if let Some(mut disk) = self.disk_analyzer.take()
                        && let Some(cancel) = disk.cancel.take()
                    {
                        cancel.cancel();
                    }
                    for (_, mut props) in self.properties_windows.drain() {
                        if let Some(cancel) = props.cancel.take() {
                            cancel.cancel();
                        }
                    }
                    self.properties_z_order.clear();
                    return iced::exit();
                }
                self.close_properties_window_state(window_id);
                Task::none()
            }
            Message::FileDropped { window_id, path } => {
                if window_id != self.main_window_id {
                    return Task::none();
                }
                if !self.pending_dropped_paths.contains(&path) {
                    self.pending_dropped_paths.push(path);
                }
                self.drop_batch_id += 1;
                let batch_id = self.drop_batch_id;
                Task::perform(
                    async move {
                        tokio::time::sleep(std::time::Duration::from_millis(45)).await;
                        batch_id
                    },
                    Message::FlushDroppedFiles,
                )
            }
            Message::FlushDroppedFiles(batch_id) => {
                if batch_id == self.drop_batch_id {
                    return self.flush_dropped_files();
                }
                Task::none()
            }
            Message::WindowMinimize => window::minimize(self.main_window_id, true),
            Message::WindowToggleMaximize => window::toggle_maximize(self.main_window_id),
            Message::WindowDrag => window::drag(self.main_window_id),
            Message::WindowDragResize(dir) => window::drag_resize(self.main_window_id, dir),
            Message::WindowShowSystemMenu => window::show_system_menu(self.main_window_id),
            Message::WindowClose => {
                self.record_active_last_visited_dir();
                self.vfs.vaults().lock_all_vaults();
                let _ = fm_fs::save_config_blocking(&self.config);
                window::close(self.main_window_id)
            }
            Message::ModifiersChanged(modifiers) => {
                self.current_modifiers = modifiers;
                if !modifiers.control() && self.grid_zoom_dirty {
                    self.grid_zoom_dirty = false;
                    return self.persist_config_task();
                }
                Task::none()
            }
            Message::WindowUnfocused(window_id) => {
                if self
                    .text_input_menu
                    .as_ref()
                    .is_some_and(|m| m.window_id == window_id)
                {
                    self.text_input_menu = None;
                }
                if window_id == self.main_window_id {
                    self.current_modifiers = keyboard::Modifiers::empty();
                    self.entry_drag = None;
                    self.drag_hover_pane = None;
                    self.drag_hover_folder = None;
                    self.drag_hover_sidebar = None;
                    self.drag_hover_tab = None;
                    self.layout_drag = None;
                    self.layout_drop_target = None;
                    if let Some(split) = &mut self.split_view {
                        split.resizing = None;
                    }
                    if self.grid_zoom_dirty {
                        self.grid_zoom_dirty = false;
                        return self.persist_config_task();
                    }
                }
                Task::none()
            }
            Message::GlobalKeyPressed {
                window_id,
                key,
                modifiers,
            } => {
                if window_id == self.main_window_id {
                    self.current_modifiers = modifiers;
                }
                self.handle_global_key(window_id, key, modifiers)
            }
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let events_sub = event::listen_with(|event, status, window_id| match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                Some(Message::ModifiersChanged(modifiers))
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                let effective = apply_modifier_key_press(&key, modifiers);
                let is_modifier_key = effective != modifiers;
                let is_shortcut = effective.control()
                    || effective.alt()
                    || matches!(
                        key,
                        keyboard::Key::Named(Named::Escape | Named::F3 | Named::F5 | Named::Tab)
                    );
                if is_modifier_key {
                    Some(Message::ModifiersChanged(effective))
                } else if status == event::Status::Ignored || is_shortcut {
                    Some(Message::GlobalKeyPressed {
                        window_id,
                        key,
                        modifiers: effective,
                    })
                } else {
                    None
                }
            }
            Event::Keyboard(keyboard::Event::KeyReleased { key, modifiers, .. }) => {
                let effective = apply_modifier_key_release(&key, modifiers);
                if effective != modifiers
                    || matches!(
                        key,
                        keyboard::Key::Named(
                            Named::Control | Named::Shift | Named::Alt | Named::Super
                        )
                    )
                {
                    Some(Message::ModifiersChanged(effective))
                } else {
                    None
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => Some(Message::CursorMoved {
                window_id,
                position,
            }),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                Some(Message::EndColumnResize(window_id))
            }
            Event::Window(window::Event::Resized(size)) => {
                Some(Message::WindowResized { window_id, size })
            }
            Event::Window(window::Event::Unfocused) => Some(Message::WindowUnfocused(window_id)),
            Event::Window(window::Event::FileDropped(path)) => {
                Some(Message::FileDropped { window_id, path })
            }
            _ => None,
        });

        let mut subs = vec![
            events_sub,
            window::close_events().map(Message::WindowClosed),
            Subscription::run(watch_drives_stream),
        ];
        if !self.config.theme_customized {
            subs.push(system::theme_changes().map(Message::SystemThemeDetected));
        }
        if let Some(active_path) = self
            .current_tab()
            .map(|t| t.current_path.clone())
            .filter(|p| {
                !fm_core::is_virtual_readonly_dir(p)
                    && !fm_core::is_virtual_telegram_path(p)
                    && !fm_core::is_virtual_p2p_path(p)
                    && self.active_vault_root_for_path(p).is_none()
                    && !self.tab_locked_vaults.contains_key(&self.active_tab)
            })
        {
            subs.push(Subscription::run_with(active_path, watch_directory_stream));
        }
        if !self.vault_unlocked_summaries.is_empty() {
            subs.push(
                iced::time::every(Duration::from_secs(1)).map(|_| Message::VaultAutoLockTick),
            );
        }
        if self.deep_search_open && !self.deep_search_minimized && self.deep_search_loading {
            subs.push(
                iced::time::every(Duration::from_millis(32))
                    .map(|_| Message::DeepSearchSpinnerTick),
            );
        }
        if self.marquee_auto_scroll.is_some() {
            subs.push(
                iced::time::every(Duration::from_millis(16))
                    .map(|_| Message::MarqueeAutoScrollTick),
            );
        }
        if self.quicklook_open && self.quicklook_audio.is_some() {
            subs.push(
                iced::time::every(Duration::from_millis(200)).map(|_| Message::QuickLookAudioTick),
            );
        }
        if self.quicklook_open && self.quicklook_video.is_some() {
            let interval = if self.quicklook_minimized {
                Duration::from_millis(200)
            } else {
                Duration::from_millis(33)
            };
            subs.push(iced::time::every(interval).map(|_| Message::QuickLookVideoTick));
        }
        if self.active_delete.is_some() {
            subs.push(
                iced::time::every(Duration::from_millis(40)).map(|_| Message::DeleteAnimTick),
            );
        }
        if self.p2p_share.is_engine_running() {
            subs.push(
                iced::time::every(Duration::from_millis(50))
                    .map(|_| Message::P2p(P2pShareMsg::PollEvents)),
            );
        }
        Subscription::batch(subs)
    }

    pub fn view(&self, window_id: window::Id) -> Element<'_, Message> {
        let palette = self.palette();
        let strings = self.strings();
        if window_id != self.main_window_id
            && let Some(props) = self.properties_windows.get(&window_id)
        {
            let props_view =
                views::modals::properties_window_view(self, window_id, props, palette, strings);
            if let Some(menu) = self
                .text_input_menu
                .as_ref()
                .filter(|m| m.window_id == window_id)
            {
                let menu_layer = views::modals::text_input_context_menu_overlay(
                    self,
                    menu,
                    Size::new(760.0, 560.0),
                    palette,
                    strings,
                );
                return stack![props_view, menu_layer].into();
            }
            return props_view;
        }
        let tab = self.current_tab();

        let sidebar_divider: Element<'_, Message> = if self.config.sidebar_collapsed {
            container(iced::widget::Space::new().width(1).height(Length::Fill))
                .style(fm_theme::styles::divider_line(palette))
                .into()
        } else {
            let active = self.resizing_sidebar.is_some();
            let highlighted = active || self.sidebar_divider_hovered;
            let line_color = if highlighted {
                palette.accent_primary
            } else {
                palette.border
            };
            let line_width = if highlighted { 2.0 } else { 1.0 };
            let full_line = container(
                container(
                    iced::widget::Space::new()
                        .width(line_width)
                        .height(Length::Fill),
                )
                .style(move |_| {
                    fm_theme::styles::panel_surface(line_color, iced::Color::TRANSPARENT, 0.0)
                }),
            )
            .width(Length::Fixed(10.0))
            .height(Length::Fill)
            .align_x(iced::Alignment::Center);

            let content: Element<'_, Message> = if highlighted {
                let grip = container(
                    container(iced::widget::Space::new().width(4.0).height(36.0)).style(
                        move |_| {
                            fm_theme::styles::panel_surface(
                                palette.accent_primary,
                                iced::Color::TRANSPARENT,
                                9999.0,
                            )
                        },
                    ),
                )
                .width(Length::Fixed(10.0))
                .height(Length::Fill)
                .align_x(iced::Alignment::Center)
                .align_y(iced::Alignment::Center);
                stack![full_line, grip].into()
            } else {
                full_line.into()
            };

            iced::widget::mouse_area(content)
                .interaction(mouse::Interaction::ResizingHorizontally)
                .on_enter(Message::SidebarDividerHovered(true))
                .on_exit(Message::SidebarDividerHovered(false))
                .on_press(Message::StartSidebarResize)
                .on_right_press(Message::ResetSidebarWidth)
                .into()
        };

        let inspector_divider: Element<'_, Message> = if !self.config.show_inspector {
            iced::widget::Space::new().width(0).height(0).into()
        } else {
            let active = self.resizing_inspector.is_some();
            let highlighted = active || self.inspector_divider_hovered;
            let line_color = if highlighted {
                palette.accent_primary
            } else {
                palette.border
            };
            let line_width = if highlighted { 2.0 } else { 1.0 };
            let full_line = container(
                container(
                    iced::widget::Space::new()
                        .width(line_width)
                        .height(Length::Fill),
                )
                .style(move |_| {
                    fm_theme::styles::panel_surface(line_color, iced::Color::TRANSPARENT, 0.0)
                }),
            )
            .width(Length::Fixed(10.0))
            .height(Length::Fill)
            .align_x(iced::Alignment::Center);

            let content: Element<'_, Message> = if highlighted {
                let grip = container(
                    container(iced::widget::Space::new().width(4.0).height(36.0)).style(
                        move |_| {
                            fm_theme::styles::panel_surface(
                                palette.accent_primary,
                                iced::Color::TRANSPARENT,
                                9999.0,
                            )
                        },
                    ),
                )
                .width(Length::Fixed(10.0))
                .height(Length::Fill)
                .align_x(iced::Alignment::Center)
                .align_y(iced::Alignment::Center);
                stack![full_line, grip].into()
            } else {
                full_line.into()
            };

            iced::widget::mouse_area(content)
                .interaction(mouse::Interaction::ResizingHorizontally)
                .on_enter(Message::InspectorDividerHovered(true))
                .on_exit(Message::InspectorDividerHovered(false))
                .on_press(Message::StartInspectorResize)
                .on_right_press(Message::ResetInspectorWidth)
                .into()
        };

        let layout = self.active_layout();
        let editing = self.is_layout_editing();

        let sidebar_view: Element<'_, Message> = if editing {
            let w = if self.config.sidebar_collapsed {
                Spacing::SIDEBAR_COLLAPSED_WIDTH
            } else {
                views::sidebar::effective_sidebar_width(self, strings)
            };
            column![
                views::layout_editor::panel_edit_handle(
                    self,
                    LayoutPanelId::Sidebar,
                    strings.layout_panel_sidebar,
                    palette,
                ),
                views::sidebar::view(self, palette, strings),
            ]
            .width(Length::Fixed(w))
            .height(Length::Fill)
            .into()
        } else {
            views::sidebar::view(self, palette, strings)
        };

        let inspector_view: Element<'_, Message> = if editing && self.config.show_inspector {
            let w = views::inspector::effective_inspector_width(self);
            column![
                views::layout_editor::panel_edit_handle(
                    self,
                    LayoutPanelId::Inspector,
                    strings.layout_panel_inspector,
                    palette,
                ),
                views::inspector::drawer(self, tab, palette, strings),
            ]
            .width(Length::Fixed(w))
            .height(Length::Fill)
            .into()
        } else {
            views::inspector::drawer(self, tab, palette, strings)
        };

        let mut sidebar_slot = Some((sidebar_view, sidebar_divider));
        let mut inspector_slot = Some((inspector_view, inspector_divider));

        let mut body_items = row![].height(Length::Fill).width(Length::Fill);
        if layout.sidebar_side == SidePosition::Left
            && let Some((sb, div)) = sidebar_slot.take()
        {
            body_items = body_items.push(sb).push(div);
        }
        if layout.inspector_side == SidePosition::Left
            && let Some((insp, div)) = inspector_slot.take()
        {
            body_items = body_items.push(insp).push(div);
        }
        body_items = body_items.push(views::canvas::view(self, tab, palette, strings));
        if layout.inspector_side == SidePosition::Right
            && let Some((insp, div)) = inspector_slot.take()
        {
            body_items = body_items.push(div).push(insp);
        }
        if layout.sidebar_side == SidePosition::Right
            && let Some((sb, div)) = sidebar_slot.take()
        {
            body_items = body_items.push(div).push(sb);
        }

        let body_area: Element<'_, Message> = if let Some(dock_overlay) =
            views::layout_editor::side_panel_dock_overlay(self, palette, strings)
        {
            stack![body_items, dock_overlay]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            body_items.into()
        };

        let mut shell_col = column![].width(Length::Fill).height(Length::Fill);
        if editing {
            shell_col = shell_col.push(views::layout_editor::edit_mode_header(
                self, palette, strings,
            ));
        }
        shell_col = shell_col
            .push(views::header::view(self, tab, palette, strings))
            .push(
                container(iced::widget::Space::new().width(Length::Fill).height(1))
                    .style(fm_theme::styles::divider_line(palette)),
            );
        if let Some(bar_dock) =
            views::layout_editor::horizontal_bar_dock_overlay(self, palette, strings)
        {
            shell_col = shell_col.push(bar_dock);
        }
        shell_col = shell_col.push(body_area);
        if layout.show_footer {
            shell_col = shell_col
                .push(
                    container(iced::widget::Space::new().width(Length::Fill).height(1))
                        .style(fm_theme::styles::divider_line(palette)),
                )
                .push(views::footer::view(self, tab, palette, strings));
        }

        let main_shell: Element<'_, Message> = container(shell_col)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(fm_theme::styles::canvas_container(palette))
            .into();

        let main_shell = if self.config.window_decorations == WindowDecorationsMode::IntegratedCsd {
            wrap_csd_resize_borders(main_shell, palette)
        } else {
            main_shell
        };

        // Mantém `Stack` sempre como raiz para que abrir/fechar menus e modais não descarte o estado da árvore (ex.: scroll do canvas).
        let overlay: Option<Element<'_, Message>> = if let Some(modal) = &self.vault_modal {
            Some(views::vault_modal::vault_modal_overlay(
                self, modal, palette, strings,
            ))
        } else if let Some(modal) = &self.bulk_rename_modal {
            Some(views::bulk_rename::bulk_rename_modal_overlay(
                self, modal, palette, strings,
            ))
        } else if let Some(modal) = &self.archive_password_modal {
            Some(views::archive_modal::archive_password_modal_overlay(
                modal, palette, strings,
            ))
        } else if let Some(modal) = self.compress_modal.as_ref().filter(|m| !m.minimized) {
            Some(views::archive_modal::compress_modal_overlay(
                self, modal, palette, strings,
            ))
        } else if let Some(modal) = self.duplicate_finder.as_ref().filter(|m| !m.minimized) {
            Some(views::duplicate_finder::duplicate_finder_modal_overlay(
                self, modal, palette, strings,
            ))
        } else if let Some(modal) = self.disk_analyzer.as_ref().filter(|m| !m.minimized) {
            Some(views::disk_analyzer::disk_analyzer_modal_overlay(
                self, modal, palette, strings,
            ))
        } else if let Some(dialog) = &self.active_dialog {
            Some(views::modals::dialog_modal(
                dialog,
                self.main_window_id,
                palette,
                strings,
            ))
        } else if self.prefs_open {
            Some(views::modals::preferences_modal(self, palette, strings))
        } else if self.command_palette_open {
            Some(views::inspector::command_palette_modal(
                self, palette, strings,
            ))
        } else if self.quick_jump_open {
            Some(views::inspector::quick_jump_modal(self, palette, strings))
        } else if self.deep_search_open && !self.deep_search_minimized {
            Some(views::inspector::deep_search_modal(self, palette, strings))
        } else if let Some((root, folders)) = &self.breadcrumb_menu {
            Some(views::modals::breadcrumb_menu_overlay(
                root, folders, palette, strings,
            ))
        } else {
            self.context_menu
                .as_ref()
                .map(|menu| views::modals::context_menu_overlay(self, menu, palette, strings))
        };

        let drag_overlay: Option<Element<'_, Message>> = self
            .entry_drag
            .as_ref()
            .map(|drag| views::canvas::drag_preview_overlay(self, drag, palette, strings));

        let layout_drag_overlay: Option<Element<'_, Message>> = self
            .layout_drag
            .as_ref()
            .map(|drag| views::layout_editor::layout_drag_preview_overlay(self, drag, palette));

        let text_menu_overlay: Option<Element<'_, Message>> = self
            .text_input_menu
            .as_ref()
            .filter(|m| {
                m.window_id == self.main_window_id
                    || self.properties_windows.contains_key(&m.window_id)
            })
            .map(|menu| {
                views::modals::text_input_context_menu_overlay(
                    self,
                    menu,
                    self.window_size,
                    palette,
                    strings,
                )
            });

        let mut layers: Vec<Element<'_, Message>> = vec![main_shell];
        let prop_count = self.properties_z_order.len();
        for (idx, &prop_id) in self.properties_z_order.iter().enumerate() {
            if let Some(props) = self.properties_windows.get(&prop_id) {
                let is_topmost = idx + 1 == prop_count;
                layers.push(views::modals::properties_modal_overlay(
                    self, prop_id, props, is_topmost, palette, strings,
                ));
            }
        }
        if self.quicklook_open && !self.quicklook_minimized {
            layers.push(views::inspector::quicklook_modal(
                self, tab, palette, strings,
            ));
        }
        if let Some(layer) = overlay {
            layers.push(layer);
        }
        if let Some(drag_layer) = drag_overlay {
            layers.push(drag_layer);
        }
        if let Some(layout_drag_layer) = layout_drag_overlay {
            layers.push(layout_drag_layer);
        }
        if let Some(text_menu) = text_menu_overlay {
            layers.push(text_menu);
        }
        iced::widget::Stack::with_children(layers).into()
    }

    /// Libera todas as abas (ativas, inativas e painel dividido) posicionadas dentro de `mount_path`,
    /// movendo-as para `Home` e encerrando leituras/watchers pendentes antes de desmontar/ejetar.
    fn release_tabs_under_mount(&mut self, mount_path: &std::path::Path) -> (bool, Task<Message>) {
        let mut affected_ids: Vec<TabId> = self
            .tabs
            .iter()
            .filter(|tab| tab.current_path.starts_with(mount_path))
            .map(|tab| tab.id)
            .collect();
        if let Some(split) = &self.split_view
            && split.right_tab.current_path.starts_with(mount_path)
        {
            affected_ids.push(split.right_tab.id);
        }
        if affected_ids.is_empty() {
            return (false, Task::none());
        }
        let home = self.places.home.clone();
        let active_id = self.active_tab_id();
        let mut tasks = Vec::with_capacity(affected_ids.len());
        for tab_id in affected_ids {
            if tab_id == active_id {
                tasks.push(self.navigate_active_tab(home.clone()));
            } else {
                let req = self.alloc_request_id();
                if let Some(tab) = find_tab_mut_parts(&mut self.tabs, &mut self.split_view, tab_id)
                {
                    tab.push_navigation(home.clone());
                    prepare_tab_for_load(tab, req);
                }
                let cancel = self.reset_tab_cancel(tab_id);
                tasks.push(spawn_list_task(
                    Arc::clone(&self.vfs),
                    tab_id,
                    home.clone(),
                    req,
                    cancel,
                ));
            }
        }
        (true, Task::batch(tasks))
    }

    fn alloc_request_id(&mut self) -> u64 {
        let id = self.next_request_id;
        self.next_request_id += 1;
        id
    }

    /// Registra uma ação reversível na pilha de Desfazer (`Ctrl+Z`), respeitando `MAX_UNDO_HISTORY`.
    pub(crate) fn push_undo(&mut self, action: UndoAction) {
        push_undo_entry(&mut self.undo_stack, action);
    }

    /// Recarrega o painel ativo e, no modo de tela dividida, também o painel secundário.
    fn refresh_visible_panes(&mut self) -> Task<Message> {
        let mut ids = vec![self.active_tab];
        if let Some(split) = &self.split_view {
            ids.push(split.right_tab.id);
        }
        let mut tasks = Vec::with_capacity(ids.len());
        for tab_id in ids {
            let req = self.alloc_request_id();
            let target_path = self.find_tab_mut(tab_id).map(|tab| {
                prepare_tab_for_in_place_reload(tab, req);
                tab.current_path.clone()
            });
            if let Some(path) = target_path {
                let cancel = self.reset_tab_cancel(tab_id);
                tasks.push(spawn_list_task(
                    Arc::clone(&self.vfs),
                    tab_id,
                    path,
                    req,
                    cancel,
                ));
            }
        }
        Task::batch(tasks)
    }

    /// Recarrega todas as abas abertas (incluindo painel dividido) cujo diretório coincide com `dir`.
    pub(crate) fn reload_matching_dir_tabs(&mut self, dir: &std::path::Path) -> Task<Message> {
        let mut matching_ids: Vec<TabId> = self
            .tabs
            .iter()
            .filter(|tab| tab.current_path == dir)
            .map(|tab| tab.id)
            .collect();
        if let Some(split) = &self.split_view
            && split.right_tab.current_path == dir
        {
            matching_ids.push(split.right_tab.id);
        }
        if matching_ids.is_empty() {
            return Task::none();
        }
        let mut tasks = Vec::with_capacity(matching_ids.len());
        for tab_id in matching_ids {
            let req = self.alloc_request_id();
            let target_path = self.find_tab_mut(tab_id).map(|tab| {
                prepare_tab_for_in_place_reload(tab, req);
                tab.current_path.clone()
            });
            if let Some(path) = target_path {
                let cancel = self.reset_tab_cancel(tab_id);
                tasks.push(spawn_list_task(
                    Arc::clone(&self.vfs),
                    tab_id,
                    path,
                    req,
                    cancel,
                ));
            }
        }
        Task::batch(tasks)
    }

    fn open_properties_request(&mut self, path: PathBuf, tab: PropertiesTab) -> Task<Message> {
        self.context_menu = None;
        if tab == PropertiesTab::General {
            let selected_entries: Vec<FileEntry> = self
                .current_tab()
                .map(|t| {
                    t.visible_entries
                        .iter()
                        .filter(|e| t.selection.selected_ids.contains(&e.id))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            if selected_entries.len() > 1 && selected_entries.iter().any(|e| e.path == path) {
                return self.open_multi_properties_window(selected_entries);
            }
        }
        if let Some((&existing_id, _)) = self
            .properties_windows
            .iter()
            .find(|(_, props)| !props.is_multi() && props.entry.path == path)
        {
            self.bring_properties_window_to_front(existing_id);
            return self.update(Message::PropertiesSelectTab(existing_id, tab));
        }
        let entry = self.current_tab().and_then(|t| {
            t.visible_entries
                .iter()
                .find(|e| e.path == path)
                .or_else(|| t.raw_entries.iter().find(|e| e.path == path))
                .cloned()
        });
        if let Some(entry) = entry {
            return self.open_properties_window(entry, tab);
        }
        Task::perform(fm_fs::stat_entry(path), move |result| {
            Message::PropertiesEntryStatLoaded { result, tab }
        })
    }

    fn next_properties_req_id(&mut self) -> u64 {
        self.next_properties_request_id = self.next_properties_request_id.wrapping_add(1);
        self.next_properties_request_id
    }

    fn bring_properties_window_to_front(&mut self, window_id: window::Id) {
        if self.properties_windows.contains_key(&window_id) {
            self.properties_z_order.retain(|&id| id != window_id);
            self.properties_z_order.push(window_id);
        }
    }

    fn close_properties_window_state(&mut self, window_id: window::Id) {
        self.properties_z_order.retain(|&id| id != window_id);
        if let Some(mut props) = self.properties_windows.remove(&window_id)
            && let Some(cancel) = props.cancel.take()
        {
            cancel.cancel();
        }
        if self
            .dragging_properties_modal
            .is_some_and(|(id, _, _, _)| id == window_id)
        {
            self.dragging_properties_modal = None;
        }
        if self
            .resizing_properties_modal
            .is_some_and(|(id, _, _, _, _, _)| id == window_id)
        {
            self.resizing_properties_modal = None;
        }
        if self
            .text_input_menu
            .as_ref()
            .is_some_and(|m| m.window_id == window_id)
        {
            self.text_input_menu = None;
        }
        if self.properties_windows.is_empty() {
            self.open_with_icons.clear();
            self.open_with_icons.shrink_to_fit();
            self.open_with_icons_in_flight.clear();
            self.dragging_properties_modal = None;
            self.resizing_properties_modal = None;
        }
    }

    fn next_floating_properties_geometry(
        &self,
        is_multi: bool,
    ) -> ((f32, f32), Option<(f32, f32)>) {
        let size = if is_multi {
            (PROPERTIES_MULTI_W, PROPERTIES_MULTI_H)
        } else {
            (PROPERTIES_DEFAULT_W, PROPERTIES_DEFAULT_H)
        };
        let existing_rects: Vec<(f32, f32, f32, f32)> = self
            .properties_z_order
            .iter()
            .filter_map(|id| self.properties_windows.get(id))
            .map(|p| effective_properties_modal_rect(self, p))
            .collect();
        let offset = initial_floating_properties_offset(&existing_rects, size, self.window_size);
        (size, Some(offset))
    }

    /// Abre janela flutuante de Propriedades agregada para múltiplos itens selecionados,
    /// somando recursivamente o tamanho total e a quantidade de itens em background.
    fn open_multi_properties_window(&mut self, entries: Vec<FileEntry>) -> Task<Message> {
        let Some(first) = entries.first().cloned() else {
            return Task::none();
        };
        let dir_count = entries.iter().filter(|e| e.kind.is_dir_like()).count();
        let file_count = entries.len().saturating_sub(dir_count);
        let paths: Vec<PathBuf> = entries.iter().map(|e| e.path.clone()).collect();
        let common_parent = common_parent_dir(&paths).unwrap_or_else(|| {
            first
                .path
                .parent()
                .map(std::path::Path::to_path_buf)
                .unwrap_or_else(|| first.path.clone())
        });
        let is_archive = paths
            .iter()
            .any(|p| fm_fs::archive::is_inside_archive_path(p));

        let initial_volume_space = self.current_tab().and_then(|t| {
            (t.current_path == common_parent)
                .then_some(t.telemetry.volume_space.clone())
                .flatten()
        });

        let win_id = window::Id::unique();
        let (modal_size, modal_offset) = self.next_floating_properties_geometry(true);
        let request_id = self.next_properties_req_id();
        let win_cancel = CancellationToken::new();
        let mut tasks: Vec<Task<Message>> = Vec::new();

        if !is_archive && initial_volume_space.is_none() {
            let vfs = Arc::clone(&self.vfs);
            let vpath = common_parent.clone();
            tasks.push(Task::perform(
                async move { vfs.volume_space(&vpath).await.ok().flatten() },
                move |space| Message::PropertiesVolumeSpaceReady {
                    window_id: win_id,
                    request_id,
                    space,
                },
            ));
        }

        let calc_paths: Vec<PathBuf> = entries
            .iter()
            .filter(|e| !(e.is_vault && !self.is_vault_unlocked(&e.path)))
            .map(|e| e.path.clone())
            .collect();
        let all_locked_vaults = calc_paths.is_empty();
        let locked_vault_root = all_locked_vaults.then(|| first.path.clone());

        let (recursive_size, size_loading) = if all_locked_vaults {
            (None, false)
        } else if is_archive {
            let total_bytes: u64 = entries
                .iter()
                .filter(|e| !e.kind.is_dir_like())
                .map(|e| e.size_bytes)
                .fold(0u64, u64::saturating_add);
            let hidden_count = entries.iter().filter(|e| e.is_hidden).count() as u64;
            (
                Some(RecursiveSize {
                    total_bytes,
                    item_count: entries.len() as u64,
                    hidden_count,
                    truncated: false,
                }),
                false,
            )
        } else {
            let cancel = win_cancel.clone();
            let meta_cache = self.metadata_cache.clone();
            tasks.push(Task::perform(
                async move {
                    fm_telemetry::compute_paths_size_cached(calc_paths, meta_cache, cancel).await
                },
                move |size| Message::PropertiesFolderSizeReady {
                    window_id: win_id,
                    request_id,
                    size,
                },
            ));
            (None, true)
        };

        self.properties_windows.insert(
            win_id,
            PropertiesWindowState {
                request_id,
                entry: first,
                locked_vault_root,
                multi: Some(MultiPropertiesSummary {
                    paths,
                    dir_count,
                    file_count,
                    common_parent,
                }),
                telemetry: None,
                recursive_size,
                volume_space: initial_volume_space,
                size_loading,
                extra: None,
                active_tab: PropertiesTab::General,
                draft_name: String::new(),
                readonly_draft: false,
                initial_readonly: false,
                hidden_draft: false,
                initial_hidden: false,
                posix_mode_draft: None,
                initial_posix_mode: None,
                posix_octal_draft: String::new(),
                posix_recursive_draft: false,
                ntfs_acl_loading: false,
                ntfs_acl_initial: None,
                ntfs_acl_draft: None,
                ntfs_selected_sid: None,
                ntfs_edit_mode: false,
                ntfs_add_input: None,
                applying: false,
                open_with_loading: false,
                open_with_catalog: None,
                open_with_selected_id: None,
                open_with_custom_command: String::new(),
                exec_picker: None,
                modal_size,
                modal_offset,
                cancel: Some(win_cancel),
            },
        );
        self.properties_z_order.push(win_id);
        Task::batch(tasks)
    }

    /// Opens (or focuses) a floating non-blocking Properties window for `entry`.
    fn open_properties_window(
        &mut self,
        entry: FileEntry,
        initial_tab: PropertiesTab,
    ) -> Task<Message> {
        if let Some((&existing_id, _)) = self
            .properties_windows
            .iter()
            .find(|(_, props)| !props.is_multi() && props.entry.path == entry.path)
        {
            self.bring_properties_window_to_front(existing_id);
            return self.update(Message::PropertiesSelectTab(existing_id, initial_tab));
        }
        let existing_telemetry = self.current_tab().and_then(|t| {
            let selected = t.selection.single_selected(&t.visible_entries)?;
            (selected.path == entry.path)
                .then_some(t.selected_telemetry.as_ref())
                .flatten()
                .cloned()
        });
        let is_archive = fm_fs::archive::is_inside_archive_path(&entry.path);
        let is_locked_vault = entry.is_vault && !self.is_vault_unlocked(&entry.path);
        let locked_vault_root = is_locked_vault.then(|| entry.path.clone());
        let unlocked_vault_subpath: Option<(PathBuf, PathBuf)> = if is_locked_vault {
            None
        } else {
            self.active_vault_root_for_path(&entry.path).map(|root| {
                let rel = entry
                    .path
                    .strip_prefix(root)
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or_default();
                (root.to_path_buf(), rel)
            })
        };
        let is_virtual_vault_child = unlocked_vault_subpath
            .as_ref()
            .is_some_and(|(_, rel)| !rel.as_os_str().is_empty());

        let needs_file_telemetry = !entry.kind.is_dir_like()
            && !is_archive
            && !is_locked_vault
            && !is_virtual_vault_child
            && existing_telemetry
                .as_ref()
                .is_none_or(|tel| tel.mime_type.is_none() || tel.sha256_full.is_none());
        let telemetry = if is_locked_vault {
            None
        } else {
            Some(existing_telemetry.unwrap_or_else(|| basic_file_telemetry(&entry)))
        };
        let size_loading = entry.kind.is_dir_like() && !is_archive && !is_locked_vault;

        let initial_volume_space = self.current_tab().and_then(|t| {
            (t.current_path == entry.path)
                .then_some(t.telemetry.volume_space.clone())
                .flatten()
        });

        let win_id = window::Id::unique();
        let (modal_size, modal_offset) = self.next_floating_properties_geometry(false);
        let request_id = self.next_properties_req_id();
        let win_cancel = CancellationToken::new();
        let mut tasks: Vec<Task<Message>> = Vec::new();

        if !is_archive && initial_volume_space.is_none() {
            let vfs = Arc::clone(&self.vfs);
            let vpath = entry.path.clone();
            tasks.push(Task::perform(
                async move { vfs.volume_space(&vpath).await.ok().flatten() },
                move |space| Message::PropertiesVolumeSpaceReady {
                    window_id: win_id,
                    request_id,
                    space,
                },
            ));
        }

        if size_loading {
            if let Some((v_root, v_rel)) = unlocked_vault_subpath.clone() {
                let vaults = self.vfs.vaults();
                tasks.push(Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            vaults.logical_recursive_size(&v_root, &v_rel).ok()
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    move |size| Message::PropertiesFolderSizeReady {
                        window_id: win_id,
                        request_id,
                        size,
                    },
                ));
            } else {
                let cancel = win_cancel.clone();
                let size_dir = entry.path.clone();
                let meta_cache = self.metadata_cache.clone();
                tasks.push(Task::perform(
                    async move {
                        fm_telemetry::compute_paths_size_cached(vec![size_dir], meta_cache, cancel)
                            .await
                    },
                    move |size| Message::PropertiesFolderSizeReady {
                        window_id: win_id,
                        request_id,
                        size,
                    },
                ));
            }
        } else if needs_file_telemetry {
            let tel_path = entry.path.clone();
            let cancel_mime = win_cancel.clone();
            let cancel_sha = win_cancel.clone();
            let cancel_git = win_cancel.clone();
            let size_bytes = entry.size_bytes;
            let modified_nanos = entry_mtime_nanos(entry.modified_at);
            let meta_cache = self.metadata_cache.clone();
            tasks.push(Task::perform(
                async move {
                    let cached = if let Some(ref cache) = meta_cache {
                        let p = tel_path.clone();
                        let c = Arc::clone(cache);
                        tokio::task::spawn_blocking(move || {
                            c.get_file(&p, size_bytes, modified_nanos)
                        })
                        .await
                        .ok()
                        .flatten()
                    } else {
                        None
                    };
                    let mime = match cached.as_ref().and_then(|c| c.mime.clone()) {
                        Some(m) => Some(m),
                        None => fm_telemetry::detect_mime_type(&tel_path, cancel_mime).await,
                    };
                    let sha = match cached
                        .as_ref()
                        .and_then(|c| c.sha_prefix.clone().zip(c.sha_full.clone()))
                    {
                        Some(pair) => Some(pair),
                        None => fm_telemetry::compute_sha256(&tel_path, cancel_sha).await,
                    };
                    let git_status =
                        fm_telemetry::detect_file_git_status(&tel_path, cancel_git).await;
                    if let Some(cache) = meta_cache
                        && (mime.is_some() || sha.is_some())
                    {
                        let p = tel_path.clone();
                        let val = CachedFileTelemetry {
                            mime: mime.clone(),
                            sha_prefix: sha.as_ref().map(|(pre, _)| pre.clone()),
                            sha_full: sha.as_ref().map(|(_, full)| full.clone()),
                        };
                        drop(tokio::task::spawn_blocking(move || {
                            cache.put_file(&p, size_bytes, modified_nanos, &val);
                        }));
                    }
                    (tel_path, mime, sha, git_status)
                },
                move |(path, mime, sha, git_status)| Message::PropertiesTelemetryReady {
                    window_id: win_id,
                    path,
                    mime,
                    sha,
                    git_status,
                },
            ));
        }

        if !is_archive && !is_locked_vault && !is_virtual_vault_child {
            let extra_path = entry.path.clone();
            tasks.push(Task::perform(
                async move {
                    let extra = fm_fs::read_entry_extra_info(extra_path.clone()).await;
                    (extra_path, extra)
                },
                move |(path, extra)| Message::PropertiesExtraInfoReady {
                    window_id: win_id,
                    path,
                    extra,
                },
            ));
        }

        let (initial_posix_mode, initial_readonly) = if is_locked_vault {
            (None, false)
        } else {
            match entry.permissions {
                PermissionsMeta::PosixMode(mode) => {
                    let perms = mode & 0o7777;
                    (Some(perms), (perms & 0o222) == 0)
                }
                PermissionsMeta::WinAttributes(attrs) => (None, (attrs & 0x1) != 0),
            }
        };
        let initial_posix_octal = initial_posix_mode
            .map(|m| format!("{m:04o}"))
            .unwrap_or_default();
        let draft_name = entry.name.to_string();
        let initial_hidden = !is_locked_vault && entry.is_hidden;

        let can_open_with = !entry.kind.is_dir_like()
            && !is_archive
            && !is_locked_vault
            && !fm_core::is_virtual_trash_path(&entry.path);
        let active_tab = if initial_tab == PropertiesTab::OpenWith && !can_open_with {
            PropertiesTab::General
        } else {
            initial_tab
        };

        self.properties_windows.insert(
            win_id,
            PropertiesWindowState {
                request_id,
                entry,
                locked_vault_root,
                multi: None,
                telemetry,
                recursive_size: None,
                volume_space: initial_volume_space,
                size_loading,
                extra: None,
                active_tab,
                draft_name,
                readonly_draft: initial_readonly,
                initial_readonly,
                hidden_draft: initial_hidden,
                initial_hidden,
                posix_mode_draft: initial_posix_mode,
                initial_posix_mode,
                posix_octal_draft: initial_posix_octal,
                posix_recursive_draft: false,
                ntfs_acl_loading: false,
                ntfs_acl_initial: None,
                ntfs_acl_draft: None,
                ntfs_selected_sid: None,
                ntfs_edit_mode: false,
                ntfs_add_input: None,
                applying: false,
                open_with_loading: false,
                open_with_catalog: None,
                open_with_selected_id: None,
                open_with_custom_command: String::new(),
                exec_picker: None,
                modal_size,
                modal_offset,
                cancel: Some(win_cancel),
            },
        );
        self.properties_z_order.push(win_id);
        if active_tab == PropertiesTab::OpenWith {
            tasks.push(self.maybe_load_open_with_catalog(win_id));
        } else if active_tab == PropertiesTab::Permissions {
            tasks.push(self.maybe_load_ntfs_acl(win_id));
        }
        Task::batch(tasks)
    }

    fn maybe_load_ntfs_acl(&mut self, window_id: window::Id) -> Task<Message> {
        let Some(props) = self.properties_windows.get_mut(&window_id) else {
            return Task::none();
        };
        if props.is_multi()
            || props.is_archive()
            || props.is_locked_vault()
            || props.posix_mode_draft.is_some()
            || props.ntfs_acl_loading
            || props.ntfs_acl_draft.is_some()
        {
            return Task::none();
        }
        props.ntfs_acl_loading = true;
        let path = props.entry.path.clone();
        Task::perform(
            async move {
                let result = fm_fs::read_ntfs_security(path.clone()).await;
                (path, result)
            },
            move |(path, result)| Message::PropertiesNtfsAclLoaded {
                window_id,
                path,
                result,
            },
        )
    }

    fn resolve_open_with_default_for_path(
        &self,
        path: &std::path::Path,
    ) -> Option<OpenWithAssociation> {
        let telemetry_mime = self
            .current_tab()
            .and_then(|t| {
                let selected = t.selection.single_selected(&t.visible_entries)?;
                (selected.path == path)
                    .then_some(t.selected_telemetry.as_ref())
                    .flatten()
            })
            .and_then(|tel| tel.mime_type.as_deref())
            .filter(|m| !m.starts_with("ext/"));

        let primary_key = fm_fs::open_with_type_key_for_path(path, telemetry_mime);
        if let Some(assoc) = self.config.open_with_defaults.get(&primary_key) {
            return Some(assoc.clone());
        }
        let glob_key = fm_fs::open_with_type_key_for_path(path, None);
        if glob_key != primary_key
            && let Some(assoc) = self.config.open_with_defaults.get(&glob_key)
        {
            return Some(assoc.clone());
        }
        if let Some(ext_key) = extension_fallback_key(path)
            && ext_key != primary_key
            && ext_key != glob_key
            && let Some(assoc) = self.config.open_with_defaults.get(&ext_key)
        {
            return Some(assoc.clone());
        }
        None
    }

    fn record_recent_file_task(&mut self, path: &std::path::Path) -> Task<Message> {
        if fm_fs::archive::is_inside_archive_path(path) || fm_core::is_virtual_readonly_dir(path) {
            return Task::none();
        }
        if self.config.record_recent_file(path.to_path_buf()) {
            let persist = self.persist_config_task();
            let reload =
                self.reload_matching_dir_tabs(std::path::Path::new(fm_core::VIRTUAL_RECENT_PATH));
            Task::batch([persist, reload])
        } else {
            Task::none()
        }
    }

    fn open_file_respecting_preference(&mut self, path: PathBuf) -> Task<Message> {
        let record_task = self.record_recent_file_task(&path);
        let vfs = Arc::clone(&self.vfs);
        let open_task = if let Some(assoc) = self.resolve_open_with_default_for_path(&path) {
            Task::perform(
                async move { vfs.open_with(&path, &assoc).await },
                Message::OpenDefaultFinished,
            )
        } else {
            Task::perform(
                async move { vfs.open_default(&path).await },
                Message::OpenDefaultFinished,
            )
        };
        Task::batch([record_task, open_task])
    }

    fn maybe_load_open_with_catalog(&mut self, window_id: window::Id) -> Task<Message> {
        let Some(props) = self.properties_windows.get_mut(&window_id) else {
            return Task::none();
        };
        if !props.supports_open_with()
            || props.open_with_loading
            || props.open_with_catalog.is_some()
        {
            return Task::none();
        }
        props.open_with_loading = true;
        let path = props.entry.path.clone();
        let mime_hint = props
            .telemetry
            .as_ref()
            .and_then(|t| t.mime_type.as_deref())
            .filter(|m| !m.starts_with("ext/"))
            .map(ToOwned::to_owned);
        let cancel = props.cancel.clone().unwrap_or_else(CancellationToken::new);

        Task::perform(
            async move {
                let result =
                    fm_fs::discover_open_with_catalog(path.clone(), mime_hint, cancel).await;
                (window_id, path, result)
            },
            |(window_id, path, result)| Message::PropertiesOpenWithLoaded {
                window_id,
                path,
                result,
            },
        )
    }

    fn queue_open_with_icons(
        &mut self,
        catalog: &OpenWithCatalog,
        cancel: CancellationToken,
    ) -> Task<Message> {
        const MAX_OTHER_OPEN_WITH_ICONS: usize = 24;
        const MAX_OPEN_WITH_ICONS_BATCH: usize = 48;

        let mut hints: Vec<String> = Vec::new();
        let mut seen = HashSet::new();
        let mut push_hint = |opt: Option<&str>| {
            if hints.len() >= MAX_OPEN_WITH_ICONS_BATCH {
                return;
            }
            if let Some(h) = opt.map(str::trim).filter(|s| !s.is_empty())
                && seen.insert(h.to_owned())
            {
                hints.push(h.to_owned());
            }
        };

        if let Some(assoc) = self
            .config
            .open_with_defaults
            .get(catalog.type_key.as_str())
        {
            push_hint(assoc.icon_hint.as_deref());
        }
        if let Some(def) = &catalog.system_default {
            push_hint(def.icon_hint.as_deref());
        }
        for app in &catalog.recommended {
            push_hint(app.icon_hint.as_deref());
        }
        if let Some(customs) = self
            .config
            .open_with_custom_apps
            .get(catalog.type_key.as_str())
        {
            for assoc in customs {
                push_hint(assoc.icon_hint.as_deref());
            }
        }
        for app in catalog.others.iter().take(MAX_OTHER_OPEN_WITH_ICONS) {
            push_hint(app.icon_hint.as_deref());
        }

        self.queue_open_with_icon_hints(hints, cancel)
    }

    fn queue_open_with_icon_hints(
        &mut self,
        hints: Vec<String>,
        cancel: CancellationToken,
    ) -> Task<Message> {
        let mut to_load = Vec::new();
        for raw in hints {
            let trimmed = raw.trim();
            if trimmed.is_empty()
                || self.open_with_icons.contains_key(trimmed)
                || !self.open_with_icons_in_flight.insert(trimmed.to_owned())
            {
                continue;
            }
            to_load.push(trimmed.to_owned());
        }
        if to_load.is_empty() {
            return Task::none();
        }

        // Um único worker sequencial evita dezenas de threads bloqueantes e segmentos extras no mimalloc.
        let sent_keys = to_load.clone();
        Task::perform(
            tokio::task::spawn_blocking(move || {
                let mut out = Vec::with_capacity(to_load.len());
                for hint in to_load {
                    if cancel.is_cancelled() {
                        out.push((hint, None));
                        continue;
                    }
                    let rgba = fm_fs::resolve_app_icon(&hint, SystemIconBucket::Small24).and_then(
                        |payload| {
                            rasterize_system_icon(payload, SystemIconBucket::Small24, &cancel)
                        },
                    );
                    out.push((hint, rgba));
                }
                out
            }),
            move |res| match res {
                Ok(items) => Message::OpenWithIconsBatchLoaded(
                    items
                        .into_iter()
                        .map(|(hint, rgba)| (hint, rgba.map(rgba_arc_to_handle)))
                        .collect(),
                ),
                Err(_) => Message::OpenWithIconsBatchLoaded(
                    sent_keys.into_iter().map(|h| (h, None)).collect(),
                ),
            },
        )
    }

    fn resolve_open_with_selection(
        &self,
        props: &PropertiesWindowState,
    ) -> Option<(String, OpenWithAssociation)> {
        let type_key = open_with_props_type_key(props);
        if let Some(sel_id) = props.open_with_selected_id.as_deref() {
            if let Some(def) = self.config.open_with_defaults.get(&type_key)
                && def.app_id == sel_id
            {
                return Some((type_key, def.clone()));
            }
            if let Some(customs) = self.config.open_with_custom_apps.get(&type_key)
                && let Some(found) = customs.iter().find(|a| a.app_id == sel_id)
            {
                return Some((type_key, found.clone()));
            }
            if let Some(cat) = &props.open_with_catalog
                && let Some(app) = cat
                    .system_default
                    .iter()
                    .chain(cat.recommended.iter())
                    .chain(cat.others.iter())
                    .find(|a| a.id.as_str() == sel_id)
            {
                return Some((type_key, app.to_association()));
            }
        }
        let custom_cmd = props.open_with_custom_command.trim();
        custom_association_from_command(custom_cmd).map(|assoc| (type_key, assoc))
    }

    fn load_exec_picker_dir(&self, window_id: window::Id, dir: PathBuf) -> Task<Message> {
        let vfs = Arc::clone(&self.vfs);
        Task::perform(
            async move {
                let result = vfs.list_dir(&dir, 0, CancellationToken::new()).await;
                (window_id, dir, result)
            },
            |(window_id, dir, result)| Message::OpenWithExecPickerLoaded {
                window_id,
                dir,
                result,
            },
        )
    }

    fn reset_tab_cancel(&mut self, tab_id: TabId) -> CancellationToken {
        if let Some(prev) = self.tab_cancels.remove(&tab_id) {
            prev.cancel();
        }
        let next = CancellationToken::new();
        self.tab_cancels.insert(tab_id, next.clone());
        next
    }

    fn navigate_active_tab(&mut self, path: PathBuf) -> Task<Message> {
        let req = self.alloc_request_id();
        let active = self.active_tab_id();
        if let Some(tab) = self.current_tab_mut() {
            tab.push_navigation(path.clone());
            prepare_tab_for_load(tab, req);
        }
        self.finish_navigation_tasks(active, path, req)
    }

    fn finish_navigation_tasks(
        &mut self,
        tab_id: TabId,
        path: PathBuf,
        request_id: u64,
    ) -> Task<Message> {
        self.path_editing = false;
        self.context_menu = None;
        if !self.quicklook_open {
            self.quicklook_image = None;
            self.quicklook_image_view = None;
            self.quicklook_text = None;
            self.quicklook_pdf = None;
            self.quicklook_editor = text_editor::Content::new();
            self.quicklook_extension.clear();
        }
        if let Some(cancel) = self.breadcrumb_menu_cancel.take() {
            cancel.cancel();
        }
        self.breadcrumb_menu = None;
        if let Some(cancel) = self.selection_telemetry_cancel.take() {
            cancel.cancel();
        }
        self.status_notice = None;
        let is_right = self
            .split_view
            .as_ref()
            .is_some_and(|s| s.right_tab.id == tab_id);
        let scroll_id = if is_right {
            if let Some(split) = &mut self.split_view {
                split.right_scroll_y = 0.0;
            }
            secondary_canvas_scroll_id()
        } else {
            self.canvas_scroll_y = 0.0;
            canvas_scroll_id()
        };
        self.record_last_visited_dir(&path);
        let cancel = self.reset_tab_cancel(tab_id);
        if fm_core::is_virtual_telegram_path(&path) {
            return self.activate_telegram_tab(tab_id, &path);
        }
        if fm_core::is_virtual_p2p_path(&path) {
            return self.activate_p2p_tab(tab_id, &path);
        }
        Task::batch([
            spawn_list_task(Arc::clone(&self.vfs), tab_id, path, request_id, cancel),
            operation::snap_to(scroll_id, RelativeOffset::START),
        ])
    }

    fn activate_telegram_tab(&mut self, tab_id: TabId, path: &std::path::Path) -> Task<Message> {
        let tab_opt = if let Some(split) = self.split_view.as_mut()
            && split.right_tab.id == tab_id
        {
            Some(&mut split.right_tab)
        } else {
            self.tabs.iter_mut().find(|t| t.id == tab_id)
        };
        if let Some(tab) = tab_opt {
            tab.is_loading = false;
            tab.last_error = None;
            tab.title = display_tab_title(path);
            tab.raw_entries.clear();
            tab.visible_entries.clear();
            self.telegram_drive.grid_mode = matches!(tab.view_mode, ViewMode::Grid);
            self.telegram_drive.scroll_y = 0.0;
        }
        self.telegram_drive.sync_from_virtual_path(path);
        let download_dir = self
            .places
            .downloads
            .clone()
            .unwrap_or_else(|| self.places.home.clone());
        self.telegram_drive
            .update(TelegramDriveMsg::EnsureBootstrapped, download_dir)
            .map(Message::Telegram)
    }

    fn activate_p2p_tab(&mut self, tab_id: TabId, path: &std::path::Path) -> Task<Message> {
        let tab_opt = if let Some(split) = self.split_view.as_mut()
            && split.right_tab.id == tab_id
        {
            Some(&mut split.right_tab)
        } else {
            self.tabs.iter_mut().find(|t| t.id == tab_id)
        };
        if let Some(tab) = tab_opt {
            tab.is_loading = false;
            tab.last_error = None;
            tab.title = display_tab_title(path);
            tab.raw_entries.clear();
            tab.visible_entries.clear();
        }
        self.p2p_share.sync_from_virtual_path(path);
        self.p2p_share.ensure_started();
        Task::none()
    }

    fn maybe_shutdown_idle_p2p(&mut self) {
        let has_p2p_tab = self
            .tabs
            .iter()
            .any(|t| fm_core::is_virtual_p2p_path(&t.current_path))
            || self
                .split_view
                .as_ref()
                .is_some_and(|s| fm_core::is_virtual_p2p_path(&s.right_tab.current_path));
        if !has_p2p_tab {
            self.p2p_share.shutdown_if_idle();
        }
    }

    fn open_or_focus_p2p_with_paths(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        self.p2p_share.ensure_started();
        let added = self.p2p_share.enqueue_paths(paths);
        if self.p2p_share.active_session.is_some() {
            self.p2p_share.section = P2pSection::Session;
            if added > 0 {
                let files = std::mem::take(&mut self.p2p_share.send_queue);
                self.p2p_share
                    .send_cmd(fm_p2p::P2pCommand::SendFilesInSession { files });
            }
        } else if !self.p2p_share.lan_peers.is_empty() {
            self.p2p_share.section = P2pSection::Lan;
        } else {
            self.p2p_share.section = P2pSection::Code;
        }

        let target_path = self.p2p_share.current_virtual_path();

        if let Some(existing_id) = self
            .tabs
            .iter()
            .find(|t| fm_core::is_virtual_p2p_path(&t.current_path))
            .map(|t| t.id)
        {
            self.active_tab = existing_id;
            self.focus_split_pane(SplitPane::Left);
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == existing_id) {
                tab.current_path = target_path.clone();
                tab.title = display_tab_title(&target_path);
            }
            return self.activate_p2p_tab(existing_id, &target_path);
        }
        if let Some(split) = self.split_view.as_mut()
            && fm_core::is_virtual_p2p_path(&split.right_tab.current_path)
        {
            split.active_pane = SplitPane::Right;
            split.right_tab.current_path = target_path.clone();
            split.right_tab.title = display_tab_title(&target_path);
            let right_id = split.right_tab.id;
            return self.activate_p2p_tab(right_id, &target_path);
        }

        let id = TabId(self.next_tab_id);
        self.next_tab_id += 1;
        let tab = TabState::new(id, target_path.clone());
        self.tabs.push(tab);
        self.active_tab = id;
        self.focus_split_pane(SplitPane::Left);
        self.activate_p2p_tab(id, &target_path)
    }

    fn handle_p2p_message(&mut self, msg: P2pShareMsg) -> Task<Message> {
        match msg {
            P2pShareMsg::PollEvents => {
                let completed_receives = self.p2p_share.drain_events();
                let vpath = self.p2p_share.current_virtual_path();
                if let Some(tab) = self.current_tab_mut()
                    && fm_core::is_virtual_p2p_path(&tab.current_path)
                    && tab.current_path != vpath
                {
                    tab.current_path = vpath;
                    tab.title = display_tab_title(&tab.current_path);
                }
                if completed_receives.is_empty() {
                    return Task::none();
                }
                let mut tasks = Vec::new();
                for (dir, saved_paths) in completed_receives {
                    if !saved_paths.is_empty() {
                        for tab in self
                            .tabs
                            .iter()
                            .chain(self.split_view.iter().map(|s| &s.right_tab))
                        {
                            if tab.current_path == dir {
                                self.pending_tab_select_paths
                                    .insert(tab.id, saved_paths.clone());
                                self.pending_tab_scroll_to_focus.insert(tab.id);
                            }
                        }
                    }
                    tasks.push(self.reload_matching_dir_tabs(&dir));
                }
                Task::batch(tasks)
            }
            P2pShareMsg::SelectSection(sec) => {
                self.p2p_share.section = sec;
                let vpath = sec.virtual_path();
                if let Some(tab) = self.current_tab_mut()
                    && fm_core::is_virtual_p2p_path(&tab.current_path)
                {
                    tab.current_path = vpath;
                    tab.title = display_tab_title(&tab.current_path);
                }
                Task::none()
            }
            P2pShareMsg::ToggleLanDiscoverable => {
                self.p2p_share.lan_discoverable = !self.p2p_share.lan_discoverable;
                self.config.p2p_lan_discoverable = self.p2p_share.lan_discoverable;
                self.p2p_share
                    .send_cmd(fm_p2p::P2pCommand::SetLanDiscoverable(
                        self.p2p_share.lan_discoverable,
                    ));
                self.persist_config_task()
            }
            P2pShareMsg::ToggleInternetEnabled => {
                self.p2p_share.internet_enabled = !self.p2p_share.internet_enabled;
                Task::none()
            }
            P2pShareMsg::ToggleSettingsPanel => {
                self.p2p_share.settings_expanded = !self.p2p_share.settings_expanded;
                Task::none()
            }
            P2pShareMsg::DeviceNameChanged(val) => {
                self.p2p_share.device_name = val;
                Task::none()
            }
            P2pShareMsg::RelayAddrChanged(val) => {
                self.p2p_share.relay_addr_input = val;
                Task::none()
            }
            P2pShareMsg::SaveNetworkSettings => {
                let clean_name = self.p2p_share.device_name.trim().to_owned();
                if !clean_name.is_empty() {
                    self.config.p2p_device_name = Some(clean_name);
                } else {
                    self.config.p2p_device_name = None;
                    self.p2p_share.device_name = fm_p2p::types::default_device_name();
                }
                self.config.p2p_lan_discoverable = self.p2p_share.lan_discoverable;
                self.config.p2p_internet_enabled = self.p2p_share.internet_enabled;
                let clean_relay = self.p2p_share.relay_addr_input.trim().to_owned();
                self.config.p2p_relay_addr = (!clean_relay.is_empty()).then_some(clean_relay);
                let cfg = self.p2p_share.current_engine_config();
                self.p2p_share
                    .send_cmd(fm_p2p::P2pCommand::UpdateConfig(cfg));
                self.p2p_share.settings_expanded = false;
                self.p2p_share.last_info = Some("Configurações de rede P2P aplicadas.".to_owned());
                self.persist_config_task()
            }
            P2pShareMsg::RemoveQueuedPath(idx) => {
                if idx < self.p2p_share.send_queue.len() {
                    self.p2p_share.send_queue.remove(idx);
                }
                Task::none()
            }
            P2pShareMsg::ClearQueue => {
                self.p2p_share.send_queue.clear();
                Task::none()
            }
            P2pShareMsg::StartCodeShare => {
                self.p2p_share.ensure_started();
                let files = self.p2p_share.send_queue.clone();
                self.p2p_share.send_cmd(fm_p2p::P2pCommand::StartCodeShare {
                    files,
                    forced_code: None,
                });
                Task::none()
            }
            P2pShareMsg::CancelCodeShare => {
                self.p2p_share.send_cmd(fm_p2p::P2pCommand::CancelCodeShare);
                Task::none()
            }
            P2pShareMsg::CopyShareCode => {
                if let Some((code, _, _)) = &self.p2p_share.active_code {
                    self.p2p_share.last_info = Some(format!(
                        "Código \"{code}\" copiado para a área de transferência."
                    ));
                    return clipboard::write(code.clone());
                }
                Task::none()
            }
            P2pShareMsg::ReceiveCodeChanged(val) => {
                self.p2p_share.receive_code_input = val;
                Task::none()
            }
            P2pShareMsg::SaveDirInputChanged(val) => {
                self.p2p_share.save_dir_input = val.clone();
                let candidate = PathBuf::from(val.trim());
                if !candidate.as_os_str().is_empty() {
                    self.p2p_share.save_dir = candidate;
                }
                Task::none()
            }
            P2pShareMsg::ConnectWithCode => {
                self.p2p_share.ensure_started();
                let code = self.p2p_share.receive_code_input.trim().to_owned();
                let save_dir = self.p2p_share.save_dir.clone();
                self.p2p_share
                    .send_cmd(fm_p2p::P2pCommand::ConnectWithCode { code, save_dir });
                Task::none()
            }
            P2pShareMsg::SendToLanPeer(peer_id) => {
                self.p2p_share.ensure_started();
                let files = self.p2p_share.send_queue.clone();
                self.p2p_share
                    .send_cmd(fm_p2p::P2pCommand::ConnectLanPeer { peer_id, files });
                Task::none()
            }
            P2pShareMsg::OpenLanSession(peer_id) => {
                self.p2p_share.ensure_started();
                self.p2p_share.send_cmd(fm_p2p::P2pCommand::ConnectLanPeer {
                    peer_id,
                    files: Vec::new(),
                });
                Task::none()
            }
            P2pShareMsg::RespondIncoming { request_id, accept } => {
                let save_dir = self.p2p_share.save_dir.clone();
                self.p2p_share.incoming_request = None;
                self.p2p_share
                    .send_cmd(fm_p2p::P2pCommand::RespondIncoming {
                        request_id,
                        accept,
                        save_dir,
                    });
                Task::none()
            }
            P2pShareMsg::SendQueuedInSession => {
                let files = std::mem::take(&mut self.p2p_share.send_queue);
                if !files.is_empty() {
                    self.p2p_share
                        .send_cmd(fm_p2p::P2pCommand::SendFilesInSession { files });
                }
                Task::none()
            }
            P2pShareMsg::CancelTransfer(transfer_id) => {
                self.p2p_share
                    .send_cmd(fm_p2p::P2pCommand::CancelTransfer { transfer_id });
                Task::none()
            }
            P2pShareMsg::DisconnectSession => {
                self.p2p_share
                    .send_cmd(fm_p2p::P2pCommand::DisconnectSession);
                Task::none()
            }
            P2pShareMsg::OpenSavedFolder { dir, highlight } => {
                let target_tab_id = self.active_tab_id();
                if !highlight.is_empty() {
                    self.pending_tab_select_paths
                        .insert(target_tab_id, highlight);
                    self.pending_tab_scroll_to_focus.insert(target_tab_id);
                }
                self.navigate_active_tab(dir)
            }
            P2pShareMsg::OpenMountedShare(path) => self.navigate_active_tab(path),
            P2pShareMsg::DismissBanner => {
                self.p2p_share.last_error = None;
                self.p2p_share.last_info = None;
                Task::none()
            }
        }
    }

    fn record_last_visited_dir(&mut self, path: &std::path::Path) {
        if let Some(clean) = sanitize_last_visited_dir(path) {
            self.config.last_visited_dir = Some(clean);
        }
        self.sync_session_state();
    }

    fn record_active_last_visited_dir(&mut self) {
        if let Some(path) = self.current_tab().map(|t| t.current_path.clone()) {
            self.record_last_visited_dir(&path);
        } else {
            self.sync_session_state();
        }
    }

    fn sync_session_state(&mut self) {
        let mut session_tabs = Vec::with_capacity(self.tabs.len());
        let mut active_idx = 0usize;
        for tab in &self.tabs {
            if let Some(clean) = sanitize_last_visited_dir(&tab.current_path) {
                if tab.id == self.active_tab {
                    active_idx = session_tabs.len();
                }
                session_tabs.push(clean);
            }
        }
        self.config.session_tabs = session_tabs;
        self.config.session_active_tab = active_idx;
        self.config.session_split_right_dir = self
            .split_view
            .as_ref()
            .and_then(|s| sanitize_last_visited_dir(&s.right_tab.current_path));
    }

    pub fn is_vault_unlocked(&self, vault_root: &std::path::Path) -> bool {
        self.vault_unlocked_summaries
            .iter()
            .any(|s| s.root == vault_root)
    }

    pub fn active_vault_root_for_path(&self, path: &std::path::Path) -> Option<&std::path::Path> {
        self.vault_unlocked_summaries
            .iter()
            .find(|s| path.starts_with(&s.root))
            .map(|s| s.root.as_path())
    }

    fn sync_unlocked_vaults_cache(&mut self) {
        self.vault_unlocked_summaries = self.vfs.vaults().unlocked_summaries();
    }

    fn purge_vault_ram_caches(&mut self, vault_root: &std::path::Path) {
        if let Some((img_path, _)) = &self.quicklook_image
            && img_path.starts_with(vault_root)
        {
            self.quicklook_image = None;
            self.quicklook_image_view = None;
            self.quicklook_text = None;
            self.quicklook_editor = text_editor::Content::new();
            self.quicklook_extension.clear();
        }
        if self
            .quicklook_text
            .as_ref()
            .is_some_and(|t| t.path.starts_with(vault_root))
        {
            self.quicklook_text = None;
            self.quicklook_editor = text_editor::Content::new();
            self.quicklook_extension.clear();
        }
        let keys: Vec<ThumbnailKey> = self.vault_ram_thumb_keys.drain().collect();
        for k in &keys {
            self.gpu_thumbnails.remove(k);
        }
        self.gpu_thumbnails_order.retain(|k| !keys.contains(k));
    }

    fn mark_vault_tabs_locked(&mut self, vault_root: &std::path::Path) {
        for tab in &mut self.tabs {
            if tab.current_path.starts_with(vault_root) {
                tab.raw_entries.clear();
                tab.visible_entries.clear();
                tab.selection.clear();
                tab.selected_telemetry = None;
                tab.last_error = None;
                self.tab_locked_vaults
                    .insert(tab.id, vault_root.to_path_buf());
            }
        }
        if let Some(split) = &mut self.split_view
            && split.right_tab.current_path.starts_with(vault_root)
        {
            split.right_tab.raw_entries.clear();
            split.right_tab.visible_entries.clear();
            split.right_tab.selection.clear();
            split.right_tab.selected_telemetry = None;
            split.right_tab.last_error = None;
            self.tab_locked_vaults
                .insert(split.right_tab.id, vault_root.to_path_buf());
        }
    }

    fn lock_and_purge_vault(&mut self, vault_root: &std::path::Path) {
        self.vfs.vaults().lock_vault(vault_root);
        self.purge_vault_ram_caches(vault_root);
        self.purge_properties_for_locked_vault(vault_root);
        self.mark_vault_tabs_locked(vault_root);
        self.sync_unlocked_vaults_cache();
    }

    /// Ao bloquear um cofre, fecha janelas de Propriedades de itens internos e purga da RAM
    /// qualquer metadado carregado para a raiz do cofre.
    fn purge_properties_for_locked_vault(&mut self, vault_root: &std::path::Path) {
        let mut to_close = Vec::new();
        let mut to_lock_root = Vec::new();
        for (&win_id, props) in &self.properties_windows {
            if let Some(multi) = &props.multi {
                if multi.paths.iter().any(|p| p.starts_with(vault_root)) {
                    to_close.push(win_id);
                }
            } else if props.entry.path == vault_root {
                to_lock_root.push(win_id);
            } else if props.entry.path.starts_with(vault_root) {
                to_close.push(win_id);
            }
        }
        for win_id in to_close {
            self.close_properties_window_state(win_id);
        }
        for win_id in to_lock_root {
            if let Some(props) = self.properties_windows.get_mut(&win_id) {
                if let Some(cancel) = props.cancel.take() {
                    cancel.cancel();
                }
                props.locked_vault_root = Some(vault_root.to_path_buf());
                props.telemetry = None;
                props.recursive_size = None;
                props.size_loading = false;
                props.extra = None;
                props.draft_name = props.entry.name.to_string();
                props.readonly_draft = false;
                props.initial_readonly = false;
                props.hidden_draft = false;
                props.initial_hidden = false;
                props.posix_mode_draft = None;
                props.initial_posix_mode = None;
                props.posix_octal_draft.clear();
                props.posix_recursive_draft = false;
                props.ntfs_acl_loading = false;
                props.ntfs_acl_initial = None;
                props.ntfs_acl_draft = None;
                props.ntfs_selected_sid = None;
                props.ntfs_edit_mode = false;
                props.ntfs_add_input = None;
            }
        }
    }

    /// Ao desbloquear um cofre, reativa automaticamente qualquer janela de Propriedades aberta
    /// para aquela raiz `.vault` e carrega estatísticas lógicas em RAM + metadados.
    fn refresh_properties_for_unlocked_vault(
        &mut self,
        vault_root: &std::path::Path,
    ) -> Task<Message> {
        let matching_ids: Vec<window::Id> = self
            .properties_windows
            .iter()
            .filter(|(_, props)| {
                !props.is_multi() && props.locked_vault_root.as_deref() == Some(vault_root)
            })
            .map(|(&id, _)| id)
            .collect();
        let mut tasks = Vec::new();
        for win_id in matching_ids {
            let next_req = self.next_properties_req_id();
            let mut needs_ntfs = false;
            let mut extra_path = None;
            if let Some(props) = self.properties_windows.get_mut(&win_id) {
                props.request_id = next_req;
                props.locked_vault_root = None;
                props.telemetry = Some(basic_file_telemetry(&props.entry));
                props.size_loading = true;
                props.recursive_size = None;
                props.cancel = Some(CancellationToken::new());
                let (posix_mode, readonly) = match props.entry.permissions {
                    PermissionsMeta::PosixMode(mode) => {
                        let perms = mode & 0o7777;
                        (Some(perms), (perms & 0o222) == 0)
                    }
                    PermissionsMeta::WinAttributes(attrs) => (None, (attrs & 0x1) != 0),
                };
                props.initial_posix_mode = posix_mode;
                props.posix_mode_draft = posix_mode;
                props.posix_octal_draft =
                    posix_mode.map(|m| format!("{m:04o}")).unwrap_or_default();
                props.initial_readonly = readonly;
                props.readonly_draft = readonly;
                props.initial_hidden = props.entry.is_hidden;
                props.hidden_draft = props.entry.is_hidden;
                needs_ntfs = props.active_tab == PropertiesTab::Permissions;
                extra_path = Some(props.entry.path.clone());
            }
            let vaults = self.vfs.vaults();
            let v_root = vault_root.to_path_buf();
            tasks.push(Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        vaults
                            .logical_recursive_size(&v_root, std::path::Path::new(""))
                            .ok()
                    })
                    .await
                    .ok()
                    .flatten()
                },
                move |size| Message::PropertiesFolderSizeReady {
                    window_id: win_id,
                    request_id: next_req,
                    size,
                },
            ));
            if let Some(ep) = extra_path {
                tasks.push(Task::perform(
                    async move {
                        let extra = fm_fs::read_entry_extra_info(ep.clone()).await;
                        (ep, extra)
                    },
                    move |(path, extra)| Message::PropertiesExtraInfoReady {
                        window_id: win_id,
                        path,
                        extra,
                    },
                ));
            }
            if needs_ntfs {
                tasks.push(self.maybe_load_ntfs_acl(win_id));
            }
        }
        Task::batch(tasks)
    }

    fn handle_vault_modal_msg(&mut self, msg: VaultModalMsg) -> Task<Message> {
        let strings = self.strings();
        let vaults = self.vfs.vaults();
        let Some(modal) = self.vault_modal.as_mut() else {
            return Task::none();
        };
        match msg {
            VaultModalMsg::Close => {
                self.vault_modal = None;
                Task::none()
            }
            VaultModalMsg::NameChanged(v) => {
                modal.vault_name = v;
                modal.error_message = None;
                Task::none()
            }
            VaultModalMsg::CurrentPasswordChanged(v) => {
                modal.current_password = v;
                modal.error_message = None;
                Task::none()
            }
            VaultModalMsg::PasswordChanged(v) => {
                modal.password = v;
                modal.error_message = None;
                Task::none()
            }
            VaultModalMsg::ConfirmPasswordChanged(v) => {
                modal.confirm_password = v;
                modal.error_message = None;
                Task::none()
            }
            VaultModalMsg::KeyFilePathChanged(v) => {
                modal.key_file_path = v;
                modal.error_message = None;
                modal.info_message = None;
                Task::none()
            }
            VaultModalMsg::RecoveryCodeChanged(v) => {
                modal.recovery_code_input = v;
                modal.error_message = None;
                Task::none()
            }
            VaultModalMsg::ToggleShowPasswords => {
                modal.show_passwords = !modal.show_passwords;
                Task::none()
            }
            VaultModalMsg::SelectAutoLock(policy) => {
                modal.auto_lock = policy;
                Task::none()
            }
            VaultModalMsg::ToggleRemoveSource(remove) => {
                modal.remove_source = remove;
                Task::none()
            }
            VaultModalMsg::CopyRecoveryCode => {
                if let Some(backup) = modal.exported_backup.clone() {
                    let copied_notice = strings.vault_backup_key_copied.to_owned();
                    modal.info_message = Some(copied_notice.clone());
                    return self.update(Message::CopyText(backup.recovery_code, copied_notice));
                }
                Task::none()
            }
            VaultModalMsg::SaveKeyBackupFile => {
                if modal.busy {
                    return Task::none();
                }
                let VaultModalKind::ExportKey { vault_root } = modal.kind.clone() else {
                    return Task::none();
                };
                let Some(backup) = modal.exported_backup.clone() else {
                    return Task::none();
                };
                let dest_raw = modal.key_file_path.trim().to_owned();
                if dest_raw.is_empty() {
                    modal.error_message = Some(strings.vault_backup_key_dest_label.to_owned());
                    return Task::none();
                }
                let dest_path = PathBuf::from(dest_raw);
                modal.busy = true;
                modal.error_message = None;
                modal.info_message = None;
                Task::perform(
                    async move {
                        let out_path = dest_path.clone();
                        tokio::task::spawn_blocking(move || {
                            fm_fs::write_key_backup_file(&vault_root, &dest_path, &backup)
                                .map(|()| out_path)
                        })
                        .await
                        .unwrap_or_else(|e| {
                            Err(FsError::Io {
                                path: PathBuf::new(),
                                message: e.to_string(),
                            })
                        })
                    },
                    Message::VaultKeyFileSaved,
                )
            }
            VaultModalMsg::LoadKeyBackupFile => {
                if modal.busy {
                    return Task::none();
                }
                let raw_path = modal.key_file_path.trim().to_owned();
                if raw_path.is_empty() {
                    modal.error_message = Some(strings.vault_recover_key_file_label.to_owned());
                    return Task::none();
                }
                let path = PathBuf::from(raw_path);
                modal.busy = true;
                modal.error_message = None;
                modal.info_message = None;
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || fm_fs::read_key_backup_file(&path))
                            .await
                            .unwrap_or_else(|e| {
                                Err(FsError::Io {
                                    path: PathBuf::new(),
                                    message: e.to_string(),
                                })
                            })
                    },
                    Message::VaultKeyFileLoaded,
                )
            }
            VaultModalMsg::Submit => {
                if modal.busy {
                    return Task::none();
                }
                let kind = modal.kind.clone();
                if let VaultModalKind::ExportKey { vault_root } = kind {
                    if modal.current_password.is_empty() {
                        modal.error_message = Some(strings.vault_invalid_password.to_owned());
                        return Task::none();
                    }
                    let cur_pw = modal.current_password.clone();
                    modal.busy = true;
                    modal.error_message = None;
                    return Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                vaults.export_vault_key_backup(&vault_root, &cur_pw)
                            })
                            .await
                            .unwrap_or_else(|e| {
                                Err(FsError::Io {
                                    path: PathBuf::new(),
                                    message: e.to_string(),
                                })
                            })
                        },
                        Message::VaultKeyExported,
                    );
                }
                if modal.password.is_empty() || modal.password != modal.confirm_password {
                    modal.error_message = Some(strings.vault_password_mismatch.to_owned());
                    return Task::none();
                }
                if matches!(kind, VaultModalKind::RecoverKey { .. })
                    && modal.recovery_code_input.trim().is_empty()
                {
                    modal.error_message = Some(strings.vault_backup_key_code_label.to_owned());
                    return Task::none();
                }
                let clean_name = modal.vault_name.trim().to_owned();
                if !matches!(
                    kind,
                    VaultModalKind::ChangePassword { .. } | VaultModalKind::RecoverKey { .. }
                ) && clean_name.is_empty()
                {
                    modal.error_message = Some(strings.vault_name_label.to_owned());
                    return Task::none();
                }

                modal.busy = true;
                let pw = modal.password.clone();
                let cur_pw = modal.current_password.clone();
                let recovery_code = modal.recovery_code_input.clone();
                let auto_lock = modal.auto_lock;
                let remove_source = modal.remove_source;

                let target_root = match &kind {
                    VaultModalKind::CreateNew { parent_dir } => parent_dir.join(&clean_name),
                    VaultModalKind::EncryptFolder { source_dir } => source_dir
                        .parent()
                        .unwrap_or_else(|| std::path::Path::new("/"))
                        .join(&clean_name),
                    VaultModalKind::ChangePassword { vault_root }
                    | VaultModalKind::ExportKey { vault_root }
                    | VaultModalKind::RecoverKey { vault_root } => vault_root.clone(),
                };
                let ret_root = target_root.clone();

                Task::perform(
                    async move {
                        let res = tokio::task::spawn_blocking(move || match kind {
                            VaultModalKind::CreateNew { .. } => {
                                vaults.create_vault(&target_root, &pw, auto_lock)
                            }
                            VaultModalKind::EncryptFolder { source_dir } => vaults
                                .encrypt_folder_into_vault(
                                    &source_dir,
                                    &target_root,
                                    &pw,
                                    auto_lock,
                                    remove_source,
                                    &CancellationToken::new(),
                                ),
                            VaultModalKind::ChangePassword { .. } => {
                                vaults.change_vault_password(&target_root, &cur_pw, &pw)
                            }
                            VaultModalKind::RecoverKey { .. } => vaults
                                .recover_vault_with_recovery_code(
                                    &target_root,
                                    &recovery_code,
                                    &pw,
                                    auto_lock,
                                ),
                            VaultModalKind::ExportKey { .. } => Ok(()),
                        })
                        .await
                        .unwrap_or_else(|e| {
                            Err(FsError::Io {
                                path: ret_root.clone(),
                                message: e.to_string(),
                            })
                        });
                        (ret_root, res)
                    },
                    |(vault_root, result)| Message::VaultModalFinished { vault_root, result },
                )
            }
        }
    }

    fn dispatch_selection_side_effects(&mut self, entry: Option<&FileEntry>) -> Task<Message> {
        self.sync_note_editor_to_entry(entry);
        let tel_task = self.maybe_load_selection_telemetry(entry);
        let preview_task = if !self.quicklook_open && self.config.show_inspector {
            self.maybe_load_preview(entry)
        } else {
            Task::none()
        };
        let thumb_task = self.queue_visible_thumbnails();
        Task::batch([tel_task, preview_task, thumb_task])
    }

    fn sync_note_editor_to_entry(&mut self, entry: Option<&FileEntry>) {
        let next_path = entry.map(|e| e.path.clone());
        if self.note_editor_path != next_path {
            self.note_editor_path = next_path.clone();
            self.note_tag_draft.clear();
            let text = next_path
                .as_ref()
                .and_then(|p| self.directory_notes.get(p))
                .map(|a| a.description.as_str())
                .unwrap_or("");
            self.note_editor_content = text_editor::Content::with_text(text);
        }
    }

    fn schedule_note_save(&mut self, path: PathBuf) -> Task<Message> {
        self.note_save_seq += 1;
        let seq = self.note_save_seq;
        self.note_saving = true;
        if let Some(entry) = self.directory_notes.get_mut(&path) {
            entry.updated_at = std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
        }
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_millis(350)).await;
                (path, seq)
            },
            |(path, seq)| Message::NoteSaveDebounced { path, seq },
        )
    }

    fn persist_config_task(&self) -> Task<Message> {
        self.vfs.sync_recent_files(
            self.config.show_recent_files,
            self.config.recent_files.clone(),
        );
        let cfg = self.config.clone();
        Task::perform(
            async move { fm_fs::save_config(cfg).await.err().map(|e| e.to_string()) },
            Message::ConfigSaved,
        )
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        let Some(tab) = self.current_tab() else {
            return Vec::new();
        };
        tab.visible_entries
            .iter()
            .filter(|e| tab.selection.selected_ids.contains(&e.id))
            .map(|e| e.path.clone())
            .collect()
    }

    fn execute_active_dialog(&mut self) -> Task<Message> {
        let Some(dialog) = self.active_dialog.take() else {
            return Task::none();
        };
        let vfs = Arc::clone(&self.vfs);
        match dialog {
            ActiveDialog::CreateItem {
                is_dir,
                name,
                error: _,
            } => {
                let strings = self.strings();
                match validate_dialog_item_name(self.current_tab(), &name, None, strings) {
                    Ok(trimmed) => {
                        let Some(dir) = self.current_tab().map(|t| t.current_path.clone()) else {
                            return Task::none();
                        };
                        self.status_notice = None;
                        let target = dir.join(&trimmed);
                        let select_target = target.clone();
                        Task::perform(
                            async move {
                                if is_dir {
                                    vfs.create_dir(&target).await
                                } else {
                                    vfs.create_file(&target).await
                                }
                            },
                            move |result| Message::FileOpFinished {
                                result,
                                select_after: Some(select_target),
                            },
                        )
                    }
                    Err(msg) => {
                        self.active_dialog = Some(ActiveDialog::CreateItem {
                            is_dir,
                            name,
                            error: Some(msg),
                        });
                        operation::focus(dialog_input_id())
                    }
                }
            }
            ActiveDialog::Rename {
                src,
                name,
                error: _,
            } => {
                let Some(parent) = src.parent() else {
                    return Task::none();
                };
                let strings = self.strings();
                let trimmed = name.trim();
                if !trimmed.is_empty() && parent.join(trimmed) == src {
                    return Task::none();
                }
                match validate_dialog_item_name(self.current_tab(), &name, Some(&src), strings) {
                    Ok(trimmed) => {
                        self.status_notice = None;
                        let dst = parent.join(trimmed);
                        self.begin_lock_checked_op(PendingLockCheckedOp::Rename { src, dst })
                    }
                    Err(msg) => {
                        self.active_dialog = Some(ActiveDialog::Rename {
                            src,
                            name,
                            error: Some(msg),
                        });
                        operation::focus(dialog_input_id())
                    }
                }
            }
            ActiveDialog::ConfirmDelete {
                paths,
                permanent,
                in_vault,
            } => self.begin_lock_checked_op(PendingLockCheckedOp::Delete {
                paths,
                permanent,
                in_vault,
            }),
            ActiveDialog::ConfirmEmptyTrash => {
                if self.active_delete.is_some() {
                    self.status_notice = Some(self.strings().delete_already_running.to_owned());
                    return Task::none();
                }
                self.dispatch_empty_trash_job()
            }
            ActiveDialog::Conflict { .. } | ActiveDialog::FileInUse { .. } => Task::none(),
        }
    }

    fn begin_lock_checked_op(&mut self, op: PendingLockCheckedOp) -> Task<Message> {
        // Libera imediatamente leituras internas do próprio app antes da inspeção de bloqueios.
        if let Some(cancel) = self.preview_cancel.take() {
            cancel.cancel();
        }
        if let Some(cancel) = self.selection_telemetry_cancel.take() {
            cancel.cancel();
        }

        let skip_check = match &op {
            PendingLockCheckedOp::Delete { in_vault, .. } if *in_vault => true,
            _ => op.target_paths().iter().all(|p| {
                self.is_path_inside_unlocked_vault(p)
                    || fm_core::is_virtual_readonly_dir(p)
                    || fm_core::is_virtual_telegram_path(p)
                    || fm_fs::archive::split_archive_path(p).is_some()
            }),
        };
        if skip_check {
            return self.execute_lock_checked_op(op);
        }

        if let Some(prev) = self.lock_check_cancel.take() {
            prev.cancel();
        }
        let cancel = CancellationToken::new();
        self.lock_check_cancel = Some(cancel.clone());
        let paths = op.target_paths();

        if let PendingLockCheckedOp::Delete {
            paths: del_paths,
            permanent,
            in_vault,
        } = &op
        {
            let job_id = self.next_job_id;
            self.next_job_id += 1;
            self.active_delete = Some(ActiveDeleteState {
                progress: DeleteProgress {
                    job_id,
                    phase: DeletePhase::CheckingLocks,
                    target_label: fm_fs::format_delete_target_label(del_paths),
                    target_count: del_paths.len(),
                    items_done: 0,
                    items_total: None,
                    current_item: CompactString::default(),
                    cancellable: true,
                    state: JobState::Running,
                },
                targets: del_paths.clone(),
                permanent: *permanent,
                in_vault: *in_vault,
                started_at: Instant::now(),
                anim_phase: 0.0,
                cancelling: false,
            });
        }

        Task::perform(
            async move {
                let report = fm_fs::inspect_file_locks(paths, cancel).await;
                (op, report)
            },
            |(op, report)| Message::FileLockCheckFinished {
                op,
                report,
                force_modal_on_empty: false,
            },
        )
    }

    fn inspect_locks_for_failed_op(&mut self, op: PendingLockCheckedOp) -> Task<Message> {
        if let Some(prev) = self.lock_check_cancel.take() {
            prev.cancel();
        }
        let cancel = CancellationToken::new();
        self.lock_check_cancel = Some(cancel.clone());
        let paths = op.target_paths();

        Task::perform(
            async move {
                let report = fm_fs::inspect_file_locks(paths, cancel).await;
                (op, report)
            },
            |(op, report)| Message::FileLockCheckFinished {
                op,
                report,
                force_modal_on_empty: true,
            },
        )
    }

    fn execute_lock_checked_op(&mut self, op: PendingLockCheckedOp) -> Task<Message> {
        let vfs = Arc::clone(&self.vfs);
        match op {
            PendingLockCheckedOp::Delete {
                paths,
                permanent,
                in_vault,
            } => {
                if permanent || in_vault {
                    self.dispatch_permanent_delete_job(paths, in_vault)
                } else {
                    self.dispatch_trash_delete_job(paths)
                }
            }
            PendingLockCheckedOp::Rename { src, dst } => {
                let from_undo = src.clone();
                let to_undo = dst.clone();
                Task::perform(async move { vfs.rename(&src, &dst).await }, move |result| {
                    Message::RenameOpFinished {
                        from: from_undo,
                        to: to_undo,
                        result,
                    }
                })
            }
            PendingLockCheckedOp::Move {
                sources,
                dest_dir,
                policy,
            } => self.dispatch_transfer_unchecked(CopyMode::Move, sources, dest_dir, policy),
        }
    }

    fn dispatch_permanent_delete_job(
        &mut self,
        paths: Vec<PathBuf>,
        in_vault: bool,
    ) -> Task<Message> {
        if let Some(prev) = self.delete_cancel.take() {
            prev.cancel();
        }
        let (started_at, anim_phase) = self
            .active_delete
            .as_ref()
            .map(|d| (d.started_at, d.anim_phase))
            .unwrap_or_else(|| (Instant::now(), 0.0));
        let job_id = self.next_job_id;
        self.next_job_id += 1;
        let cancel = CancellationToken::new();
        self.delete_cancel = Some(cancel.clone());

        let target_label = fm_fs::format_delete_target_label(&paths);
        self.active_delete = Some(ActiveDeleteState {
            progress: DeleteProgress {
                job_id,
                phase: DeletePhase::DeletingPermanent,
                target_label: target_label.clone(),
                target_count: paths.len(),
                items_done: 0,
                items_total: None,
                current_item: target_label,
                cancellable: true,
                state: JobState::Running,
            },
            targets: paths.clone(),
            permanent: true,
            in_vault,
            started_at,
            anim_phase,
            cancelling: false,
        });

        let vaults = self.vfs.vaults();
        let delete_stream = stream::channel(32, async move |mut output| {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let handle = tokio::spawn(async move {
                let _ = fm_fs::run_permanent_delete_job(job_id, paths, vaults, cancel, tx).await;
            });
            while let Some(mut progress) = rx.recv().await {
                while matches!(progress.state, JobState::Running) {
                    match rx.try_recv() {
                        Ok(newer) => progress = newer,
                        Err(_) => break,
                    }
                }
                if output
                    .send(Message::DeleteJobProgress(progress))
                    .await
                    .is_err()
                {
                    break;
                }
            }
            let _ = handle.await;
        });

        Task::stream(delete_stream)
    }

    fn dispatch_trash_delete_job(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        if let Some(prev) = self.delete_cancel.take() {
            prev.cancel();
        }
        let (started_at, anim_phase) = self
            .active_delete
            .as_ref()
            .map(|d| (d.started_at, d.anim_phase))
            .unwrap_or_else(|| (Instant::now(), 0.0));
        let job_id = self.next_job_id;
        self.next_job_id += 1;
        let cancel = CancellationToken::new();
        self.delete_cancel = Some(cancel.clone());

        let target_label = fm_fs::format_delete_target_label(&paths);
        self.active_delete = Some(ActiveDeleteState {
            progress: DeleteProgress {
                job_id,
                phase: DeletePhase::MovingToTrash,
                target_label: target_label.clone(),
                target_count: paths.len(),
                items_done: 0,
                items_total: Some(paths.len() as u64),
                current_item: target_label,
                cancellable: true,
                state: JobState::Running,
            },
            targets: paths.clone(),
            permanent: false,
            in_vault: false,
            started_at,
            anim_phase,
            cancelling: false,
        });

        let vaults = self.vfs.vaults();
        let delete_stream = stream::channel(32, async move |mut output| {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let handle = tokio::spawn(async move {
                let _ = fm_fs::run_trash_delete_job(job_id, paths, vaults, cancel, tx).await;
            });
            while let Some(mut progress) = rx.recv().await {
                while matches!(progress.state, JobState::Running) {
                    match rx.try_recv() {
                        Ok(newer) => progress = newer,
                        Err(_) => break,
                    }
                }
                if output
                    .send(Message::DeleteJobProgress(progress))
                    .await
                    .is_err()
                {
                    break;
                }
            }
            let _ = handle.await;
        });

        Task::stream(delete_stream)
    }

    fn dispatch_empty_trash_job(&mut self) -> Task<Message> {
        if let Some(prev) = self.delete_cancel.take() {
            prev.cancel();
        }
        let job_id = self.next_job_id;
        self.next_job_id += 1;

        self.active_delete = Some(ActiveDeleteState {
            progress: DeleteProgress {
                job_id,
                phase: DeletePhase::EmptyingTrash,
                target_label: CompactString::default(),
                target_count: 0,
                items_done: 0,
                items_total: None,
                current_item: CompactString::default(),
                cancellable: false,
                state: JobState::Running,
            },
            targets: Vec::new(),
            permanent: true,
            in_vault: false,
            started_at: Instant::now(),
            anim_phase: 0.0,
            cancelling: false,
        });

        let delete_stream = stream::channel(16, async move |mut output| {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let handle = tokio::spawn(async move {
                let _ = fm_fs::run_empty_trash_job(job_id, tx).await;
            });
            while let Some(progress) = rx.recv().await {
                if output
                    .send(Message::DeleteJobProgress(progress))
                    .await
                    .is_err()
                {
                    break;
                }
            }
            let _ = handle.await;
        });

        Task::stream(delete_stream)
    }

    fn start_clipboard_paste(&mut self) -> Task<Message> {
        let on_telegram = self
            .current_tab()
            .is_some_and(|t| fm_core::is_virtual_telegram_path(&t.current_path));
        let on_p2p = self
            .current_tab()
            .is_some_and(|t| fm_core::is_virtual_p2p_path(&t.current_path));
        if on_telegram && self.telegram_drive.clipboard.is_some() {
            return self.update(Message::Telegram(TelegramDriveMsg::PasteTelegramClipboard));
        }
        let Some(transfer) = self.clipboard.clone() else {
            return clipboard::read().map(Message::SystemClipboardPasteRead);
        };
        if on_telegram {
            self.clipboard = None;
            return self.update(Message::Telegram(TelegramDriveMsg::UploadLocalPaths(
                transfer.paths,
            )));
        }
        if on_p2p {
            self.clipboard = None;
            return self.open_or_focus_p2p_with_paths(transfer.paths);
        }
        let task = self.start_transfer_with_conflict_check(transfer.mode, transfer.paths);
        if !matches!(self.active_dialog, Some(ActiveDialog::Conflict { .. })) {
            self.clipboard = None;
        }
        task
    }

    fn telegram_pane_in_split(&self) -> Option<SplitPane> {
        let split = self.split_view.as_ref()?;
        if fm_core::is_virtual_telegram_path(&split.right_tab.current_path) {
            Some(SplitPane::Right)
        } else if self
            .left_tab()
            .is_some_and(|t| fm_core::is_virtual_telegram_path(&t.current_path))
        {
            Some(SplitPane::Left)
        } else {
            None
        }
    }

    fn flush_dropped_files(&mut self) -> Task<Message> {
        if self.pending_dropped_paths.is_empty() {
            return Task::none();
        }
        let sources = std::mem::take(&mut self.pending_dropped_paths);
        let drop_dest = if let Some(split) = &self.split_view {
            let hovered = self.drag_hover_pane.or_else(|| {
                let sidebar_w = if self.config.sidebar_collapsed {
                    Spacing::SIDEBAR_COLLAPSED_WIDTH
                } else {
                    views::sidebar::effective_sidebar_width(self, self.strings())
                };
                let inspector_w = views::inspector::effective_inspector_width(self);
                let canvas_w = (self.window_size.width - sidebar_w - inspector_w).max(1.0);
                let rel_x = (self.cursor_position.x - sidebar_w).clamp(0.0, canvas_w);
                if rel_x / canvas_w <= split.ratio {
                    Some(SplitPane::Left)
                } else {
                    Some(SplitPane::Right)
                }
            });
            match hovered.unwrap_or(split.active_pane) {
                SplitPane::Left => self.left_tab().map(|t| t.current_path.clone()),
                SplitPane::Right => Some(split.right_tab.current_path.clone()),
            }
        } else {
            self.current_tab().map(|t| t.current_path.clone())
        };
        if drop_dest
            .as_deref()
            .is_some_and(fm_core::is_virtual_telegram_path)
        {
            return self.update(Message::Telegram(TelegramDriveMsg::UploadLocalPaths(
                sources,
            )));
        }
        if drop_dest
            .as_deref()
            .is_some_and(fm_core::is_virtual_p2p_path)
        {
            return self.open_or_focus_p2p_with_paths(sources);
        }
        if let Some(dest_dir) = drop_dest {
            return self.start_transfer_with_conflict_check_to(CopyMode::Copy, sources, dest_dir);
        }
        self.start_transfer_with_conflict_check(CopyMode::Copy, sources)
    }

    fn start_transfer_with_conflict_check(
        &mut self,
        mode: CopyMode,
        sources: Vec<PathBuf>,
    ) -> Task<Message> {
        let Some(dest_dir) = self.current_tab().map(|t| t.current_path.clone()) else {
            return Task::none();
        };
        self.start_transfer_with_conflict_check_to(mode, sources, dest_dir)
    }

    fn start_transfer_with_conflict_check_to(
        &mut self,
        mode: CopyMode,
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
    ) -> Task<Message> {
        if sources.is_empty() {
            return Task::none();
        }
        if fm_core::is_virtual_telegram_path(&dest_dir) {
            return self.update(Message::Telegram(TelegramDriveMsg::UploadLocalPaths(
                sources,
            )));
        }
        if fm_core::is_virtual_p2p_path(&dest_dir) {
            return self.open_or_focus_p2p_with_paths(sources);
        }

        let dest_entries: Option<&[FileEntry]> = self
            .tabs
            .iter()
            .chain(self.split_view.iter().map(|s| &s.right_tab))
            .find(|t| t.current_path == dest_dir)
            .map(|t| t.raw_entries.as_slice());

        let conflicts = if let Some(entries) = dest_entries {
            sources
                .iter()
                .filter(|src| {
                    src.parent() != Some(&dest_dir)
                        && src.file_name().is_some_and(|n| {
                            let target_name = n.to_string_lossy();
                            entries
                                .iter()
                                .any(|e| e.name.as_str() == target_name.as_ref())
                        })
                })
                .count()
        } else {
            0
        };

        if conflicts > 0 {
            self.active_dialog = Some(ActiveDialog::Conflict {
                mode,
                sources,
                dest_dir,
                conflicts,
            });
            return Task::none();
        }

        self.dispatch_transfer(mode, sources, dest_dir, ConflictPolicy::RenameAuto)
    }

    pub(crate) fn is_dragging_from_archive(&self) -> bool {
        self.entry_drag.as_ref().is_some_and(|d| {
            d.paths
                .iter()
                .any(|p| fm_fs::archive::is_inside_archive_path(p))
        })
    }

    pub(crate) fn current_drag_mode(&self) -> CopyMode {
        if self.current_modifiers.control() || self.is_dragging_from_archive() {
            CopyMode::Copy
        } else {
            CopyMode::Move
        }
    }

    pub(crate) fn current_drag_destination(&self) -> Option<PathBuf> {
        let drag = self.entry_drag.as_ref()?;
        let left_dir = self.left_tab().map(|t| t.current_path.as_path());
        let right_dir = self
            .split_view
            .as_ref()
            .map(|s| s.right_tab.current_path.as_path());
        resolve_internal_drop_destination(
            drag,
            self.drag_hover_tab.as_ref().map(|(_, p)| p),
            self.drag_hover_sidebar.as_ref(),
            self.drag_hover_folder.as_ref(),
            self.drag_hover_pane,
            left_dir,
            right_dir,
            self.current_drag_mode(),
        )
    }

    fn finish_entry_drag(&mut self) -> Task<Message> {
        let dest = self.current_drag_destination();
        let mode = self.current_drag_mode();
        let drag = self.entry_drag.take();
        self.drag_hover_pane = None;
        self.drag_hover_folder = None;
        self.drag_hover_sidebar = None;
        self.drag_hover_tab = None;
        self.suppress_click_until = Some(Instant::now() + Duration::from_millis(120));

        let (Some(drag), Some(dest_dir)) = (drag, dest) else {
            return Task::none();
        };
        if drag.paths.is_empty() {
            return Task::none();
        }
        self.start_transfer_with_conflict_check_to(mode, drag.paths, dest_dir)
    }

    fn finish_layout_drag(&mut self) {
        let drag = self.layout_drag.take();
        let target = self.layout_drop_target.take();
        let (Some(drag), Some(target), Some(draft)) = (drag, target, &mut self.layout_edit_draft)
        else {
            return;
        };

        use views::layout_editor::{LayoutDragPayload, LayoutDropTarget};
        match (drag.payload, target) {
            (
                LayoutDragPayload::Item { item, from },
                LayoutDropTarget::InsertAt { zone, index },
            ) => {
                draft.move_or_insert_item(item, from, zone, index);
            }
            (
                LayoutDragPayload::Item {
                    from: Some((zone, idx)),
                    ..
                },
                LayoutDropTarget::PaletteTray,
            ) => {
                draft.remove_item(zone, idx);
            }
            (
                LayoutDragPayload::Panel(LayoutPanelId::Sidebar),
                LayoutDropTarget::DockSidebar(side),
            ) => {
                draft.sidebar_side = side;
            }
            (
                LayoutDragPayload::Panel(LayoutPanelId::Inspector),
                LayoutDropTarget::DockInspector(side),
            ) => {
                draft.inspector_side = side;
            }
            (
                LayoutDragPayload::Panel(LayoutPanelId::TabBar),
                LayoutDropTarget::DockTabBar(pos),
            ) => {
                draft.tab_bar_position = pos;
            }
            (
                LayoutDragPayload::Panel(LayoutPanelId::ActionBar),
                LayoutDropTarget::DockActionBar(pos),
            ) => {
                draft.action_bar_position = pos;
            }
            _ => {}
        }
    }

    fn dispatch_transfer(
        &mut self,
        mode: CopyMode,
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
        policy: ConflictPolicy,
    ) -> Task<Message> {
        let mut archive_groups: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
        let mut normal_sources: Vec<PathBuf> = Vec::new();
        for src in sources {
            if let Some((arch_path, inner_rel, _)) = fm_fs::archive::split_archive_path(&src)
                && !inner_rel.is_empty()
            {
                archive_groups.entry(arch_path).or_default().push(inner_rel);
            } else {
                normal_sources.push(src);
            }
        }
        let mut archive_tasks = Vec::new();
        for (arch_path, inner_paths) in archive_groups {
            archive_tasks.push(crate::archive_jobs::dispatch_extract_entries_job(
                self,
                arch_path,
                inner_paths,
                dest_dir.clone(),
                policy,
                None,
            ));
        }
        if normal_sources.is_empty() {
            return Task::batch(archive_tasks);
        }
        let sources = normal_sources;

        if mode == CopyMode::Move {
            let lock_task = self.begin_lock_checked_op(PendingLockCheckedOp::Move {
                sources,
                dest_dir,
                policy,
            });
            archive_tasks.push(lock_task);
            return Task::batch(archive_tasks);
        }

        let transfer_task = self.dispatch_transfer_unchecked(mode, sources, dest_dir, policy);
        archive_tasks.push(transfer_task);
        Task::batch(archive_tasks)
    }

    fn dispatch_transfer_unchecked(
        &mut self,
        mode: CopyMode,
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
        policy: ConflictPolicy,
    ) -> Task<Message> {
        if let Some(prev) = self.transfer_cancel.take() {
            prev.cancel();
        }
        let job_id = self.next_job_id;
        self.next_job_id += 1;
        let cancel = CancellationToken::new();
        self.transfer_cancel = Some(cancel.clone());

        self.device_sync_notice = None;
        self.active_transfer_dest = Some(dest_dir.clone());
        self.active_transfer_expected_paths = sources
            .iter()
            .filter_map(|s| s.file_name().map(|name| dest_dir.join(name)))
            .collect();
        self.active_transfer = Some(JobProgress {
            job_id,
            mode,
            bytes_done: 0,
            bytes_total: 0,
            items_done: 0,
            items_total: sources.len(),
            current_item: CompactString::new("..."),
            state: JobState::Running,
        });

        let vaults = self.vfs.vaults();
        let transfer_stream = stream::channel(32, async move |mut output| {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let handle = tokio::spawn(async move {
                let _ = fm_fs::run_transfer_job_with_vaults(
                    job_id,
                    mode,
                    sources,
                    dest_dir,
                    policy,
                    cancel,
                    tx,
                    Some(vaults),
                )
                .await;
            });
            while let Some(mut progress) = rx.recv().await {
                // Coalesce snapshots intermediários (`Running`) acumulados no canal para
                // nunca atrasar a entrega do estado final (`Completed`/`Cancelled`/`Failed`).
                while matches!(progress.state, JobState::Running) {
                    match rx.try_recv() {
                        Ok(newer) => progress = newer,
                        Err(_) => break,
                    }
                }
                if output
                    .send(Message::TransferProgress(progress))
                    .await
                    .is_err()
                {
                    break;
                }
            }
            let _ = handle.await;
        });

        Task::stream(transfer_stream)
    }

    pub fn set_device_synced_notice(
        &mut self,
        dest_dir: Option<&std::path::Path>,
    ) -> Task<Message> {
        let drive_label = dest_dir.and_then(|dir| {
            self.drives
                .iter()
                .filter(|d| dir.starts_with(&d.mount_path))
                .max_by_key(|d| d.mount_path.as_os_str().len())
                .map(|d| d.label.clone())
        });
        let safe_text = self.strings().device_synced_safe;
        let msg = match drive_label {
            Some(lbl) if !lbl.is_empty() => CompactString::from(format!("{lbl} • {safe_text}")),
            _ => CompactString::new(safe_text),
        };
        self.device_sync_seq += 1;
        let seq = self.device_sync_seq;
        self.device_sync_notice = Some(msg);
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_secs(15)).await;
                seq
            },
            Message::DismissDeviceSyncNotice,
        )
    }

    fn maybe_load_selection_telemetry(&mut self, entry: Option<&FileEntry>) -> Task<Message> {
        if let Some(prev) = self.selection_telemetry_cancel.take() {
            prev.cancel();
        }
        let Some(entry) = entry else {
            return Task::none();
        };
        if entry.kind.is_dir_like()
            || fm_fs::archive::is_inside_archive_path(&entry.path)
            || entry.is_vault
            || self.active_vault_root_for_path(&entry.path).is_some()
        {
            return Task::none();
        }
        self.selection_telemetry_request_id += 1;
        let req_id = self.selection_telemetry_request_id;
        let cancel = CancellationToken::new();
        self.selection_telemetry_cancel = Some(cancel.clone());

        let path_mime = entry.path.clone();
        let path_sha = entry.path.clone();
        let path_git = entry.path.clone();
        let size_bytes = entry.size_bytes;
        let modified_nanos = entry_mtime_nanos(entry.modified_at);
        let meta_cache_mime = self.metadata_cache.clone();
        let meta_cache_sha = self.metadata_cache.clone();
        let cancel_mime = cancel.clone();
        let cancel_git = cancel.clone();

        let mime_task = Task::perform(
            async move {
                if let Some(cache) = meta_cache_mime {
                    let p = path_mime.clone();
                    if let Ok(Some(cached)) = tokio::task::spawn_blocking(move || {
                        cache.get_file(&p, size_bytes, modified_nanos)
                    })
                    .await
                        && cached.mime.is_some()
                    {
                        return (req_id, path_mime, cached.mime);
                    }
                }
                let mime = fm_telemetry::detect_mime_type(&path_mime, cancel_mime).await;
                (req_id, path_mime, mime)
            },
            |(request_id, path, mime)| Message::MimeDetected {
                request_id,
                path,
                mime,
            },
        );

        let git_task = Task::perform(
            async move {
                let status = fm_telemetry::detect_file_git_status(&path_git, cancel_git).await;
                (req_id, path_git, status)
            },
            |(request_id, path, status)| Message::GitStatusDetected {
                request_id,
                path,
                status,
            },
        );

        let sha_task = Task::perform(
            async move {
                if let Some(cache) = meta_cache_sha {
                    let p = path_sha.clone();
                    if let Ok(Some(cached)) = tokio::task::spawn_blocking(move || {
                        cache.get_file(&p, size_bytes, modified_nanos)
                    })
                    .await
                        && let (Some(prefix), Some(full)) = (cached.sha_prefix, cached.sha_full)
                    {
                        return (req_id, path_sha, Some((prefix, full)));
                    }
                }
                let sha = fm_telemetry::compute_sha256(&path_sha, cancel).await;
                (req_id, path_sha, sha)
            },
            |(request_id, path, sha)| Message::Sha256Computed {
                request_id,
                path,
                sha,
            },
        );

        Task::batch([mime_task, git_task, sha_task])
    }

    fn persist_file_telemetry(&self, entry: &FileEntry, tel: &SelectedFileTelemetry) {
        let Some(cache) = self.metadata_cache.clone() else {
            return;
        };
        let path = entry.path.clone();
        let size_bytes = entry.size_bytes;
        let mod_nanos = entry_mtime_nanos(entry.modified_at);
        let val = CachedFileTelemetry {
            mime: tel.mime_type.clone(),
            sha_prefix: tel.sha256_prefix.clone(),
            sha_full: tel.sha256_full.clone(),
        };
        drop(tokio::task::spawn_blocking(move || {
            cache.put_file(&path, size_bytes, mod_nanos, &val);
        }));
    }

    fn render_quicklook_pdf_page(&mut self, target_page: usize, zoom_scale: f32) -> Task<Message> {
        let Some(pdf) = self.quicklook_pdf.as_mut() else {
            return Task::none();
        };
        let path = pdf.path.clone();
        let cached_bytes = pdf.bytes.clone();
        pdf.current_page = target_page;
        pdf.zoom_scale = zoom_scale;
        pdf.loading = true;
        pdf.error = None;

        if let Some(prev) = self.preview_cancel.take() {
            prev.cancel();
        }
        self.preview_request_id += 1;
        let req_id = self.preview_request_id;
        let cancel = CancellationToken::new();
        self.preview_cancel = Some(cancel.clone());
        let max_px = (1100.0 * zoom_scale).round().clamp(550.0, 2600.0) as u32;
        let is_in_archive = fm_fs::archive::is_inside_archive_path(&path);
        let is_in_vault = self.active_vault_root_for_path(&path).is_some();
        let vfs = Arc::clone(&self.vfs);

        Task::perform(
            async move {
                let bytes_res = if let Some(b) = cached_bytes {
                    Ok(b)
                } else if is_in_archive || is_in_vault {
                    vfs.read_bytes(&path, fm_preview::MAX_PDF_PREVIEW_BYTES, cancel.clone())
                        .await
                        .map(Arc::new)
                        .map_err(|_| fm_preview::PdfPreviewError::Io)
                } else {
                    let read_path = path.clone();
                    let read_cancel = cancel.clone();
                    tokio::task::spawn_blocking(move || {
                        fm_preview::read_pdf_bytes_bounded(&read_path, &read_cancel)
                    })
                    .await
                    .unwrap_or(Err(fm_preview::PdfPreviewError::Io))
                };

                match bytes_res {
                    Ok(bytes) => {
                        let bytes_for_render = Arc::clone(&bytes);
                        let render_cancel = cancel.clone();
                        let res = tokio::task::spawn_blocking(move || {
                            fm_preview::render_pdf_page_from_bytes(
                                bytes_for_render,
                                target_page,
                                max_px,
                                &render_cancel,
                            )
                        })
                        .await
                        .unwrap_or(Err(fm_preview::PdfPreviewError::InvalidPdf));
                        (req_id, path, Some(bytes), res)
                    }
                    Err(err) => (req_id, path, None, Err(err)),
                }
            },
            |(request_id, path, bytes, result)| Message::QuickLookPdfLoaded {
                request_id,
                path,
                bytes,
                result,
            },
        )
    }

    fn stop_quicklook_audio(&mut self) {
        if let Some(audio) = self.quicklook_audio.take()
            && let Some(player) = audio.player
        {
            player.stop();
        }
    }

    fn stop_quicklook_video(&mut self) {
        if let Some(video) = self.quicklook_video.take()
            && let Some(player) = video.player
        {
            player.stop();
        }
    }

    /// Retorna `true` somente quando o QuickLook está aberto e visível (não minimizado).
    #[must_use]
    pub fn is_quicklook_visible(&self) -> bool {
        self.quicklook_open && !self.quicklook_minimized
    }

    /// Retorna o caminho do arquivo atualmente carregado na sessão QuickLook (aberta ou minimizada).
    #[must_use]
    pub fn active_quicklook_path(&self) -> Option<&std::path::Path> {
        if let Some(a) = &self.quicklook_audio {
            return Some(a.path.as_path());
        }
        if let Some(v) = &self.quicklook_video {
            return Some(v.path.as_path());
        }
        if let Some(img) = &self.quicklook_image_view {
            return Some(img.path.as_path());
        }
        if let Some(txt) = &self.quicklook_text {
            return Some(txt.path.as_path());
        }
        if let Some(pdf) = &self.quicklook_pdf {
            return Some(pdf.path.as_path());
        }
        self.quicklook_image.as_ref().map(|(p, _)| p.as_path())
    }

    /// Calcula retângulo efetivo `(x, y, width, height)` da janela flutuante do QuickLook,
    /// respeitando tamanho padrão por mídia, redimensionamento do usuário e limites da janela principal.
    #[must_use]
    pub fn effective_quicklook_rect(&self) -> (f32, f32, f32, f32) {
        let win = self.window_size;
        let (def_w, def_h) = if self.quicklook_audio.is_some() {
            (440.0, 340.0)
        } else if self.quicklook_video.is_some() {
            (
                (win.width - 120.0).clamp(520.0, 820.0),
                (win.height - 150.0).clamp(380.0, 560.0),
            )
        } else if self.quicklook_pdf.is_some() {
            (
                (win.width - 96.0).clamp(540.0, 840.0),
                (win.height - 130.0).clamp(460.0, 760.0),
            )
        } else if self.quicklook_image_view.is_some() {
            (
                (win.width - 96.0).clamp(560.0, 900.0),
                (win.height - 140.0).clamp(440.0, 740.0),
            )
        } else if self.quicklook_text.is_some() {
            (
                (win.width - 96.0).clamp(560.0, 860.0),
                (win.height - 150.0).clamp(440.0, 720.0),
            )
        } else {
            (520.0, 340.0)
        };
        let (req_w, req_h) = self.quicklook_modal_size.unwrap_or((def_w, def_h));
        let (w, h) = crate::bulk_rename::clamp_modal_size(
            req_w,
            req_h,
            QUICKLOOK_MIN_W,
            QUICKLOOK_MIN_H,
            win,
        );
        let default_pos = (
            ((win.width - w) * 0.5).max(8.0),
            ((win.height - h) * 0.5).max(8.0),
        );
        let (req_x, req_y) = self.quicklook_modal_offset.unwrap_or(default_pos);
        let (x, y) = crate::bulk_rename::clamp_modal_pos(req_x, req_y, w, h, win);
        (x, y, w, h)
    }

    fn switch_quicklook_video_clip(&mut self, next_index: usize) -> Task<Message> {
        let Some((path, title, playlist)) = self.quicklook_video.as_ref().and_then(|v| {
            v.playlist
                .get(next_index)
                .map(|(p, t)| (p.clone(), t.clone(), v.playlist.clone()))
        }) else {
            return Task::none();
        };
        self.sync_active_tab_selection_to_path(&path);
        self.start_quicklook_video_session(path, title, playlist, next_index)
    }

    fn start_quicklook_video_session(
        &mut self,
        path: PathBuf,
        title: String,
        playlist: Vec<(PathBuf, String)>,
        current_index: usize,
    ) -> Task<Message> {
        self.stop_quicklook_audio();
        self.stop_quicklook_video();
        if let Some(prev) = self.preview_cancel.take() {
            prev.cancel();
        }
        self.preview_request_id += 1;
        let req_id = self.preview_request_id;

        let ext_owned = path.extension().and_then(|e| e.to_str()).map(str::to_owned);
        let format_label = fm_preview::video_format_label(ext_owned.as_deref());
        let is_in_archive = fm_fs::archive::is_inside_archive_path(&path);
        let is_in_vault = self.active_vault_root_for_path(&path).is_some()
            || fm_core::is_inside_vault_path(&path);

        self.quicklook_video = Some(QuickLookVideoState {
            path: path.clone(),
            title,
            playlist,
            current_index,
            player: None,
            frame_handle: None,
            last_frame_seq: 0,
            position_secs: 0.0,
            duration_secs: 0.0,
            is_playing: false,
            is_muted: false,
            width: 0,
            height: 0,
            format_label,
            loading: !is_in_archive && !is_in_vault,
            error: if is_in_archive || is_in_vault {
                Some(fm_preview::VideoPreviewError::UnsupportedSource)
            } else {
                None
            },
        });

        if is_in_archive || is_in_vault {
            return Task::none();
        }

        Task::perform(
            async move {
                let res = fm_preview::VideoPreviewPlayer::start(path.clone())
                    .await
                    .map(Arc::new);
                (req_id, path, res)
            },
            |(request_id, path, result)| Message::QuickLookVideoLoaded {
                request_id,
                path,
                result,
            },
        )
    }

    fn switch_quicklook_audio_track(&mut self, next_index: usize) -> Task<Message> {
        let Some((path, title, playlist)) = self.quicklook_audio.as_ref().and_then(|a| {
            a.playlist
                .get(next_index)
                .map(|(p, t)| (p.clone(), t.clone(), a.playlist.clone()))
        }) else {
            return Task::none();
        };

        // Sincroniza a seleção na aba atual com a faixa tocando no mini player.
        if let Some(tab) = self.current_tab_mut()
            && let Some(entry_idx) = tab.visible_entries.iter().position(|e| e.path == path)
        {
            tab.selection.select_single(entry_idx, &tab.visible_entries);
        }

        self.start_quicklook_audio_session(path, title, playlist, next_index)
    }

    fn start_quicklook_audio_session(
        &mut self,
        path: PathBuf,
        title: String,
        playlist: Vec<(PathBuf, String)>,
        current_index: usize,
    ) -> Task<Message> {
        self.stop_quicklook_audio();
        if let Some(prev) = self.preview_cancel.take() {
            prev.cancel();
        }
        self.preview_request_id += 1;
        let req_id = self.preview_request_id;
        let cancel = CancellationToken::new();
        self.preview_cancel = Some(cancel.clone());

        let ext_owned = path.extension().and_then(|e| e.to_str()).map(str::to_owned);
        let format_label = fm_preview::audio_format_label(ext_owned.as_deref());

        self.quicklook_audio = Some(QuickLookAudioState {
            path: path.clone(),
            title,
            playlist,
            current_index,
            player: None,
            position_secs: 0.0,
            duration_secs: 0.0,
            is_playing: false,
            sample_rate: 0,
            channels: 0,
            format_label,
            loading: true,
            error: None,
        });

        let is_in_archive = fm_fs::archive::is_inside_archive_path(&path);
        let is_in_vault = self.active_vault_root_for_path(&path).is_some();
        let vfs = Arc::clone(&self.vfs);
        Task::perform(
            async move {
                let input = if is_in_archive || is_in_vault {
                    match vfs
                        .read_bytes(&path, fm_preview::MAX_AUDIO_MEMORY_BYTES, cancel)
                        .await
                    {
                        Ok(bytes) => fm_preview::AudioSourceInput::MemoryBytes {
                            bytes,
                            ext: ext_owned,
                        },
                        Err(err) => {
                            return (req_id, path, Err(err.to_string()));
                        }
                    }
                } else {
                    fm_preview::AudioSourceInput::LocalFile(path.clone())
                };
                let res = fm_preview::AudioPreviewPlayer::start(input)
                    .await
                    .map(Arc::new);
                (req_id, path, res)
            },
            |(request_id, path, result)| Message::QuickLookAudioLoaded {
                request_id,
                path,
                result,
            },
        )
    }

    fn force_close_quicklook(&mut self) {
        self.stop_quicklook_audio();
        self.stop_quicklook_video();
        self.quicklook_open = false;
        self.quicklook_minimized = false;
        self.quicklook_modal_size = None;
        self.quicklook_modal_offset = None;
        self.dragging_quicklook_modal = None;
        self.resizing_quicklook_modal = None;
        self.quicklook_image = None;
        self.quicklook_image_view = None;
        self.quicklook_text = None;
        self.quicklook_pdf = None;
        if let Some(cancel) = self.preview_cancel.take() {
            cancel.cancel();
        }
    }

    fn open_quicklook_external_now(&mut self) -> Task<Message> {
        let target_path = self.active_quicklook_path().map(PathBuf::from);
        self.force_close_quicklook();
        if let Some(path) = target_path {
            let vfs = Arc::clone(&self.vfs);
            return Task::perform(async move { vfs.open_default(&path).await }, |result| {
                Message::FileOpFinished {
                    result,
                    select_after: None,
                }
            });
        }
        Task::none()
    }

    fn execute_quicklook_pending_action(
        &mut self,
        action: QuickLookPendingAction,
    ) -> Task<Message> {
        match action {
            QuickLookPendingAction::Close => {
                self.force_close_quicklook();
                Task::none()
            }
            QuickLookPendingAction::OpenExternal => self.open_quicklook_external_now(),
            QuickLookPendingAction::Step(delta) => {
                let next_idx = self
                    .quicklook_text
                    .as_ref()
                    .and_then(|t| carousel_step_index(t.current_index, t.playlist.len(), delta));
                if let Some(idx) = next_idx {
                    return self.switch_quicklook_text_index(idx);
                }
                Task::none()
            }
        }
    }

    fn sync_active_tab_selection_to_path(&mut self, path: &std::path::Path) {
        if let Some(tab) = self.current_tab_mut()
            && let Some(entry_idx) = tab.visible_entries.iter().position(|e| e.path == path)
        {
            tab.selection.select_single(entry_idx, &tab.visible_entries);
        }
    }

    fn switch_quicklook_image_index(&mut self, next_index: usize) -> Task<Message> {
        let Some((path, title, playlist)) = self.quicklook_image_view.as_ref().and_then(|img| {
            img.playlist
                .get(next_index)
                .map(|(p, t)| (p.clone(), t.clone(), img.playlist.clone()))
        }) else {
            return Task::none();
        };

        self.sync_active_tab_selection_to_path(&path);
        Task::batch([
            self.load_quicklook_image_session(path, title, playlist, next_index),
            operation::snap_to(quicklook_image_scroll_id(), RelativeOffset::START),
        ])
    }

    fn load_quicklook_image_session(
        &mut self,
        path: PathBuf,
        title: String,
        playlist: Vec<(PathBuf, String)>,
        current_index: usize,
    ) -> Task<Message> {
        if let Some(prev) = self.preview_cancel.take() {
            prev.cancel();
        }
        self.preview_request_id += 1;
        let req_id = self.preview_request_id;
        let cancel = CancellationToken::new();
        self.preview_cancel = Some(cancel.clone());

        self.quicklook_image = None;
        self.quicklook_image_view = Some(QuickLookImageState {
            path: path.clone(),
            title,
            natural_width: 0,
            natural_height: 0,
            aspect: 1.0,
            zoom_scale: 1.0,
            loading: true,
            error: false,
            playlist,
            current_index,
        });

        let max_px = 2048;
        let is_in_archive = fm_fs::archive::is_inside_archive_path(&path);
        let is_in_vault = self.active_vault_root_for_path(&path).is_some()
            || fm_core::is_inside_vault_path(&path);
        if is_in_archive || is_in_vault {
            let vfs = Arc::clone(&self.vfs);
            let is_svg = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
            return Task::perform(
                async move {
                    let decoded = match vfs
                        .read_bytes(&path, 24 * 1024 * 1024, cancel.clone())
                        .await
                    {
                        Ok(bytes) => fm_preview::decode_quicklook_image_from_bytes(
                            &bytes, is_svg, max_px, &cancel,
                        ),
                        Err(_) => None,
                    };
                    (req_id, path, decoded)
                },
                |(request_id, path, decoded)| Message::QuickLookImageLoaded {
                    request_id,
                    path,
                    decoded,
                },
            );
        }

        Task::perform(
            async move {
                let decoded = fm_preview::decode_quicklook_image(&path, max_px, cancel).await;
                (req_id, path, decoded)
            },
            |(request_id, path, decoded)| Message::QuickLookImageLoaded {
                request_id,
                path,
                decoded,
            },
        )
    }

    fn switch_quicklook_text_index(&mut self, next_index: usize) -> Task<Message> {
        let Some((path, title, playlist)) = self.quicklook_text.as_ref().and_then(|t| {
            t.playlist
                .get(next_index)
                .map(|(p, name)| (p.clone(), name.clone(), t.playlist.clone()))
        }) else {
            return Task::none();
        };

        self.sync_active_tab_selection_to_path(&path);
        self.load_quicklook_text_session(path, title, playlist, next_index)
    }

    fn load_quicklook_text_session(
        &mut self,
        path: PathBuf,
        title: String,
        playlist: Vec<(PathBuf, String)>,
        current_index: usize,
    ) -> Task<Message> {
        if let Some(prev) = self.preview_cancel.take() {
            prev.cancel();
        }
        self.preview_request_id += 1;
        let req_id = self.preview_request_id;
        let cancel = CancellationToken::new();
        self.preview_cancel = Some(cancel.clone());

        self.quicklook_editor = text_editor::Content::new();
        self.quicklook_extension = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_else(|| "txt".to_owned());
        self.quicklook_text = Some(QuickLookTextState {
            path: path.clone(),
            title,
            original_editor_text: String::new(),
            had_crlf: false,
            had_trailing_newline: false,
            dirty: false,
            saving: false,
            saved_feedback: false,
            loading: true,
            is_binary: false,
            read_only_reason: None,
            save_error: None,
            pending_action: None,
            playlist,
            current_index,
        });

        let is_in_archive = fm_fs::archive::is_inside_archive_path(&path);
        let is_in_vault = self.active_vault_root_for_path(&path).is_some()
            || fm_core::is_inside_vault_path(&path);
        let max_bytes = fm_preview::MAX_TEXT_PREVIEW_BYTES;
        if is_in_archive || is_in_vault {
            let vfs = Arc::clone(&self.vfs);
            return Task::perform(
                async move {
                    let data = match vfs.read_bytes(&path, max_bytes + 1, cancel).await {
                        Ok(bytes) => fm_preview::decode_text_preview_bytes(&bytes, max_bytes),
                        Err(_) => None,
                    };
                    (req_id, path, data, true)
                },
                |(request_id, path, data, read_only_file)| Message::TextPreviewLoaded {
                    request_id,
                    path,
                    data,
                    read_only_file,
                },
            );
        }

        Task::perform(
            async move {
                let meta_path = path.clone();
                let read_only_file = tokio::task::spawn_blocking(move || {
                    std::fs::metadata(&meta_path).is_ok_and(|m| m.permissions().readonly())
                })
                .await
                .unwrap_or(false);
                let data = fm_preview::read_text_preview_detailed(&path, max_bytes, cancel).await;
                (req_id, path, data, read_only_file)
            },
            |(request_id, path, data, read_only_file)| Message::TextPreviewLoaded {
                request_id,
                path,
                data,
                read_only_file,
            },
        )
    }

    fn maybe_load_preview(&mut self, entry: Option<&FileEntry>) -> Task<Message> {
        self.stop_quicklook_audio();
        self.stop_quicklook_video();
        if let Some(prev) = self.preview_cancel.take() {
            prev.cancel();
        }
        self.quicklook_image = None;
        self.quicklook_image_view = None;
        self.quicklook_text = None;
        self.quicklook_pdf = None;
        self.quicklook_editor = text_editor::Content::new();
        self.quicklook_extension.clear();

        let Some(entry) = entry else {
            return Task::none();
        };
        if entry.kind.is_dir_like() {
            return Task::none();
        }

        if self.quicklook_open && fm_preview::is_video_extension(entry.extension.as_deref()) {
            let playlist: Vec<(PathBuf, String)> = self
                .current_tab()
                .map(|t| {
                    t.visible_entries
                        .iter()
                        .filter(|e| {
                            !e.kind.is_dir_like()
                                && fm_preview::is_video_extension(e.extension.as_deref())
                        })
                        .map(|e| (e.path.clone(), e.name.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let current_index = playlist
                .iter()
                .position(|(p, _)| *p == entry.path)
                .unwrap_or(0);
            let playlist = if playlist.is_empty() {
                vec![(entry.path.clone(), entry.name.to_string())]
            } else {
                playlist
            };
            return self.start_quicklook_video_session(
                entry.path.clone(),
                entry.name.to_string(),
                playlist,
                current_index,
            );
        }

        if self.quicklook_open && fm_preview::is_audio_extension(entry.extension.as_deref()) {
            let playlist: Vec<(PathBuf, String)> = self
                .current_tab()
                .map(|t| {
                    t.visible_entries
                        .iter()
                        .filter(|e| {
                            !e.kind.is_dir_like()
                                && fm_preview::is_audio_extension(e.extension.as_deref())
                        })
                        .map(|e| (e.path.clone(), e.name.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let current_index = playlist
                .iter()
                .position(|(p, _)| *p == entry.path)
                .unwrap_or(0);
            let playlist = if playlist.is_empty() {
                vec![(entry.path.clone(), entry.name.to_string())]
            } else {
                playlist
            };
            return self.start_quicklook_audio_session(
                entry.path.clone(),
                entry.name.to_string(),
                playlist,
                current_index,
            );
        }

        if self.quicklook_open && fm_preview::is_image_extension(entry.extension.as_deref()) {
            let playlist: Vec<(PathBuf, String)> = self
                .current_tab()
                .map(|t| {
                    t.visible_entries
                        .iter()
                        .filter(|e| {
                            !e.kind.is_dir_like()
                                && fm_preview::is_image_extension(e.extension.as_deref())
                        })
                        .map(|e| (e.path.clone(), e.name.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let current_index = playlist
                .iter()
                .position(|(p, _)| *p == entry.path)
                .unwrap_or(0);
            let playlist = if playlist.is_empty() {
                vec![(entry.path.clone(), entry.name.to_string())]
            } else {
                playlist
            };
            return Task::batch([
                self.load_quicklook_image_session(
                    entry.path.clone(),
                    entry.name.to_string(),
                    playlist,
                    current_index,
                ),
                operation::snap_to(quicklook_image_scroll_id(), RelativeOffset::START),
            ]);
        }

        if self.quicklook_open && !fm_preview::is_pdf_extension(entry.extension.as_deref()) {
            let mut playlist: Vec<(PathBuf, String)> = self
                .current_tab()
                .map(|t| {
                    t.visible_entries
                        .iter()
                        .filter(|e| {
                            !e.kind.is_dir_like()
                                && fm_preview::is_likely_text_file(
                                    e.name.as_str(),
                                    e.extension.as_deref(),
                                )
                        })
                        .map(|e| (e.path.clone(), e.name.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let current_index =
                if let Some(idx) = playlist.iter().position(|(p, _)| *p == entry.path) {
                    idx
                } else {
                    playlist.push((entry.path.clone(), entry.name.to_string()));
                    playlist.len() - 1
                };
            return self.load_quicklook_text_session(
                entry.path.clone(),
                entry.name.to_string(),
                playlist,
                current_index,
            );
        }

        self.preview_request_id += 1;
        let req_id = self.preview_request_id;
        let cancel = CancellationToken::new();
        self.preview_cancel = Some(cancel.clone());
        let path = entry.path.clone();
        let is_in_archive = fm_fs::archive::is_inside_archive_path(&path);
        let is_in_vault = self.active_vault_root_for_path(&path).is_some();

        if fm_preview::is_pdf_extension(entry.extension.as_deref()) {
            let max_px = if self.quicklook_open { 1100 } else { 240 };
            self.quicklook_pdf = Some(QuickLookPdfState {
                path: path.clone(),
                bytes: None,
                current_page: 0,
                rendered_page: None,
                total_pages: 0,
                zoom_scale: 1.0,
                page_aspect: 0.707,
                loading: true,
                error: None,
            });
            let vfs = Arc::clone(&self.vfs);
            return Task::perform(
                async move {
                    let bytes_res = if is_in_archive || is_in_vault {
                        vfs.read_bytes(&path, fm_preview::MAX_PDF_PREVIEW_BYTES, cancel.clone())
                            .await
                            .map(Arc::new)
                            .map_err(|_| fm_preview::PdfPreviewError::Io)
                    } else {
                        let read_path = path.clone();
                        let read_cancel = cancel.clone();
                        tokio::task::spawn_blocking(move || {
                            fm_preview::read_pdf_bytes_bounded(&read_path, &read_cancel)
                        })
                        .await
                        .unwrap_or(Err(fm_preview::PdfPreviewError::Io))
                    };
                    match bytes_res {
                        Ok(bytes) => {
                            let bytes_for_render = Arc::clone(&bytes);
                            let render_cancel = cancel.clone();
                            let res = tokio::task::spawn_blocking(move || {
                                fm_preview::render_pdf_page_from_bytes(
                                    bytes_for_render,
                                    0,
                                    max_px,
                                    &render_cancel,
                                )
                            })
                            .await
                            .unwrap_or(Err(fm_preview::PdfPreviewError::InvalidPdf));
                            (req_id, path, Some(bytes), res)
                        }
                        Err(err) => (req_id, path, None, Err(err)),
                    }
                },
                |(request_id, path, bytes, result)| Message::QuickLookPdfLoaded {
                    request_id,
                    path,
                    bytes,
                    result,
                },
            );
        }

        if fm_preview::is_image_extension(entry.extension.as_deref()) {
            let max_px = 160;
            if is_in_archive || is_in_vault {
                let vfs = Arc::clone(&self.vfs);
                let is_svg = entry
                    .extension
                    .as_deref()
                    .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
                return Task::perform(
                    async move {
                        let decoded =
                            match vfs.read_bytes(&path, 8 * 1024 * 1024, cancel.clone()).await {
                                Ok(bytes) => fm_preview::decode_quicklook_image_from_bytes(
                                    &bytes, is_svg, max_px, &cancel,
                                ),
                                Err(_) => None,
                            };
                        (req_id, path, decoded)
                    },
                    |(request_id, path, decoded)| Message::QuickLookImageLoaded {
                        request_id,
                        path,
                        decoded,
                    },
                );
            }
            return Task::perform(
                async move {
                    let decoded = fm_preview::decode_quicklook_image(&path, max_px, cancel).await;
                    (req_id, path, decoded)
                },
                |(request_id, path, decoded)| Message::QuickLookImageLoaded {
                    request_id,
                    path,
                    decoded,
                },
            );
        }

        let max_bytes = fm_preview::MAX_TEXT_PREVIEW_BYTES;
        if is_in_archive || is_in_vault {
            let vfs = Arc::clone(&self.vfs);
            return Task::perform(
                async move {
                    let data = match vfs.read_bytes(&path, max_bytes + 1, cancel).await {
                        Ok(bytes) => fm_preview::decode_text_preview_bytes(&bytes, max_bytes),
                        Err(_) => None,
                    };
                    (req_id, path, data, true)
                },
                |(request_id, path, data, read_only_file)| Message::TextPreviewLoaded {
                    request_id,
                    path,
                    data,
                    read_only_file,
                },
            );
        }

        Task::perform(
            async move {
                let data = fm_preview::read_text_preview_detailed(&path, max_bytes, cancel).await;
                (req_id, path, data, false)
            },
            |(request_id, path, data, read_only_file)| Message::TextPreviewLoaded {
                request_id,
                path,
                data,
                read_only_file,
            },
        )
    }

    fn apply_marquee_rect(
        &mut self,
        rect: views::virtualized::ContentRect,
        viewport_width: f32,
        additive: bool,
    ) {
        let strings = self.strings();
        let card_width = self.config.grid_card_width;
        let group_folders = self.config.grid_group_folders;
        let center_items = self.config.grid_center_items;
        let detail_row_h = self
            .config
            .list_density
            .effective_detail_row_height(self.config.detail_icon_size);
        let detail_row_step = self
            .config
            .list_density
            .effective_detail_row_step(self.config.detail_icon_size);
        let base_selection = self.marquee_base_selection.clone();
        if let Some(tab) = self.current_tab_mut() {
            let hits = match tab.view_mode {
                ViewMode::Grid => views::virtualized::grid_marquee_hits(
                    &tab.visible_entries,
                    viewport_width,
                    card_width,
                    group_folders,
                    center_items,
                    strings,
                    rect,
                ),
                ViewMode::DetailTable => views::virtualized::list_marquee_hits_with_row(
                    tab.visible_entries.len(),
                    viewport_width,
                    views::virtualized::DETAIL_LIST_SIDE_PADDING,
                    rect,
                    detail_row_h,
                    detail_row_step,
                ),
            };

            tab.selection.selected_ids = base_selection;
            for &idx in &hits {
                if let Some(entry) = tab.visible_entries.get(idx) {
                    tab.selection.selected_ids.insert(entry.id);
                }
            }
            if let (Some(&first), Some(&last)) = (hits.first(), hits.last()) {
                if tab.selection.anchor.is_none() || !additive {
                    tab.selection.anchor = Some(first);
                }
                tab.selection.focused = Some(last);
            } else if !additive {
                tab.selection.anchor = None;
                tab.selection.focused = None;
            }
            let single = tab.selection.single_selected(&tab.visible_entries).cloned();
            tab.selected_telemetry = single.as_ref().map(basic_file_telemetry);
        }
    }

    fn spawn_quick_jump_task(&mut self) -> Task<Message> {
        if let Some(prev) = self.quick_jump_cancel.take() {
            prev.cancel();
        }
        let mem = crate::quick_jump::collect_memory_candidates(self);
        self.quick_jump_items =
            crate::quick_jump::rank_quick_jump_items(&mem, &[], &self.quick_jump_query, 50);
        self.quick_jump_selected = 0;

        let trimmed = self.quick_jump_query.trim().to_owned();
        if trimmed.is_empty() {
            return Task::none();
        }

        let mut roots = Vec::new();
        let mut include_hidden = false;
        if let Some(tab) = self.current_tab() {
            include_hidden = tab.show_hidden;
            if !fm_core::is_virtual_readonly_dir(&tab.current_path) {
                roots.push(tab.current_path.clone());
            }
        }
        if !roots.contains(&self.places.home) {
            roots.push(self.places.home.clone());
        }
        if roots.is_empty() {
            return Task::none();
        }

        self.quick_jump_request_id += 1;
        let req_id = self.quick_jump_request_id;
        let cancel = CancellationToken::new();
        self.quick_jump_cancel = Some(cancel.clone());

        Task::perform(
            async move {
                let items =
                    fm_index::quick_jump_dirs(roots, trimmed, 40, include_hidden, cancel).await;
                (req_id, items)
            },
            |(request_id, items)| Message::QuickJumpResults { request_id, items },
        )
    }

    fn spawn_deep_search_task(&mut self) -> Task<Message> {
        if let Some(prev) = self.deep_search_cancel.take() {
            prev.cancel();
        }
        let Some((tab_root, tab_hidden)) = self
            .current_tab()
            .map(|t| (t.current_path.clone(), t.show_hidden))
        else {
            return Task::none();
        };
        let root = self.deep_search_root_override.clone().unwrap_or(tab_root);

        let adv_query = AdvancedSearchQuery {
            name_query: self.deep_search_query.trim().to_owned(),
            name_regex: self.deep_search_name_regex,
            content_query: self.deep_search_content_query.trim().to_owned(),
            content_case_sensitive: self.deep_search_content_case_sensitive,
            content_regex: self.deep_search_content_regex,
            size_filter: self.deep_search_size_filter,
            date_filter: self.deep_search_date_filter,
            type_filter: self.deep_search_type_filter,
            include_hidden: self.deep_search_include_hidden
                || tab_hidden
                || self.deep_search_query.trim().starts_with('.'),
            ..Default::default()
        };

        if adv_query.is_empty() {
            self.deep_search_loading = false;
            self.deep_search_results.clear();
            return Task::none();
        }

        self.deep_search_request_id += 1;
        let req_id = self.deep_search_request_id;
        let cancel = CancellationToken::new();
        self.deep_search_cancel = Some(cancel.clone());
        self.deep_search_loading = true;

        Task::perform(
            async move {
                let results = fm_index::advanced_search(&root, adv_query, 100, cancel).await;
                (req_id, results)
            },
            |(request_id, results)| Message::DeepSearchResults {
                request_id,
                results,
            },
        )
    }

    fn queue_visible_thumbnails(&mut self) -> Task<Message> {
        let mut candidates: Vec<(ThumbnailKey, PathBuf, TabId)> = Vec::new();
        let panes: &[SplitPane] = if self.split_view.is_some() {
            &[SplitPane::Left, SplitPane::Right]
        } else {
            &[SplitPane::Left]
        };

        for &pane in panes {
            let Some(tab) = self.pane_tab(pane) else {
                continue;
            };
            let (scroll_y, viewport_h, _) = self.pane_scroll_metrics(pane);
            let tab_id = tab.id;

            if tab.view_mode == ViewMode::Grid {
                let dirs_count = tab
                    .visible_entries
                    .iter()
                    .filter(|e| e.kind.is_dir_like())
                    .count();
                let files: Vec<&FileEntry> = tab
                    .visible_entries
                    .iter()
                    .filter(|e| !e.kind.is_dir_like())
                    .collect();

                if !files.is_empty() {
                    let step = 148.0;
                    let min_row = ((scroll_y - 32.0).max(0.0) / step).floor() as usize;
                    let max_row = ((scroll_y + viewport_h + 280.0) / step).ceil() as usize;

                    let start_idx = min_row.saturating_sub(dirs_count.div_ceil(2) + 2) * 2;
                    let end_idx =
                        (max_row.saturating_sub(dirs_count / 8) * 8 + 16).min(files.len());
                    let clamped_start = start_idx.min(end_idx);

                    for entry in &files[clamped_start..end_idx] {
                        if fm_preview::is_image_extension(entry.extension.as_deref()) {
                            candidates.push((
                                thumbnail_key_for_entry(entry),
                                entry.path.clone(),
                                tab_id,
                            ));
                        }
                    }
                }
            } else if tab.view_mode == ViewMode::DetailTable && self.config.detail_icon_size >= 28.0
            {
                let row_step = self
                    .config
                    .list_density
                    .effective_detail_row_step(self.config.detail_icon_size);
                let win = views::virtualized::compute_fixed_window(
                    tab.visible_entries.len(),
                    row_step,
                    scroll_y,
                    viewport_h,
                    6,
                );
                for entry in &tab.visible_entries[win.range] {
                    if !entry.kind.is_dir_like()
                        && fm_preview::is_image_extension(entry.extension.as_deref())
                    {
                        candidates.push((
                            thumbnail_key_for_entry(entry),
                            entry.path.clone(),
                            tab_id,
                        ));
                    }
                }
            }

            if let Some(selected) = tab.selection.single_selected(&tab.visible_entries)
                && !selected.kind.is_dir_like()
                && fm_preview::is_image_extension(selected.extension.as_deref())
            {
                candidates.push((
                    thumbnail_key_for_entry(selected),
                    selected.path.clone(),
                    tab_id,
                ));
            }
        }

        let mut tasks = Vec::new();
        for (key, path, tab_id) in candidates {
            if tasks.len() >= 24 {
                break;
            }
            if self.gpu_thumbnails.contains_key(&key) {
                continue;
            }
            if self.in_flight_thumbs.contains(&path) {
                continue;
            }
            self.in_flight_thumbs.insert(path.clone());
            let cancel = self.tab_cancels.get(&tab_id).cloned().unwrap_or_default();
            if self.active_vault_root_for_path(&path).is_some() {
                self.vault_ram_thumb_keys.insert(key.clone());
                let vfs = Arc::clone(&self.vfs);
                let is_svg = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
                tasks.push(Task::perform(
                    async move {
                        let rgba =
                            match vfs.read_bytes(&path, 8 * 1024 * 1024, cancel.clone()).await {
                                Ok(bytes) => fm_preview::decode_thumbnail_from_bytes(
                                    &bytes, is_svg, 160, &cancel,
                                ),
                                Err(_) => None,
                            };
                        (key, rgba)
                    },
                    |(key, rgba)| Message::ThumbnailReady { key, rgba },
                ));
                continue;
            }
            let disk_cache = self.disk_thumbnail_cache.clone();
            tasks.push(Task::perform(
                async move {
                    let key_for_disk = key.clone();
                    let rgba = fm_preview::generate_or_load_thumbnail(
                        &path,
                        Some(key_for_disk),
                        160,
                        disk_cache,
                        cancel,
                    )
                    .await;
                    (key, rgba)
                },
                |(key, rgba)| Message::ThumbnailReady { key, rgba },
            ));
        }

        Task::batch([Task::batch(tasks), self.queue_visible_system_icons()])
    }

    fn queue_visible_system_icons(&mut self) -> Task<Message> {
        if self.config.icon_theme_mode != IconThemeMode::HostSystem {
            return Task::none();
        }

        let mut needed: Vec<(SystemIconKey, SystemIconBucket)> = Vec::new();
        let mut seen: HashSet<(SystemIconKey, SystemIconBucket)> = HashSet::new();
        let mut push_icon = |key: SystemIconKey, bucket: SystemIconBucket| {
            let pair = (key, bucket);
            if seen.insert(pair.clone()) {
                needed.push(pair);
            }
        };

        for place in [
            SystemPlaceKind::Home,
            SystemPlaceKind::Desktop,
            SystemPlaceKind::Documents,
            SystemPlaceKind::Downloads,
            SystemPlaceKind::Music,
            SystemPlaceKind::Pictures,
            SystemPlaceKind::Videos,
            SystemPlaceKind::Public,
            SystemPlaceKind::Templates,
            SystemPlaceKind::Trash,
        ] {
            push_icon(
                SystemIconKey::SpecialPlace(place),
                SystemIconBucket::Small24,
            );
        }
        if self.sidebar_home_expanded {
            push_icon(SystemIconKey::Directory, SystemIconBucket::Small24);
        }
        for drive in &self.drives {
            push_icon(SystemIconKey::Drive(drive.kind), SystemIconBucket::Small24);
        }

        let panes: &[SplitPane] = if self.split_view.is_some() {
            &[SplitPane::Left, SplitPane::Right]
        } else {
            &[SplitPane::Left]
        };
        let strings = self.strings();
        for &pane in panes {
            let Some(tab) = self.pane_tab(pane) else {
                continue;
            };
            let (scroll_y, viewport_h, _) = self.pane_scroll_metrics(pane);
            let entry_bucket =
                if tab.view_mode == ViewMode::Grid || self.config.detail_icon_size >= 32.0 {
                    SystemIconBucket::Large64
                } else {
                    SystemIconBucket::Small24
                };
            match tab.view_mode {
                ViewMode::Grid => {
                    let card_w =
                        views::virtualized::clamp_grid_card_width(self.config.grid_card_width);
                    let card_h = views::virtualized::grid_card_height(card_w);
                    let fit_cols = views::virtualized::grid_columns_for_width(
                        self.effective_pane_width(pane),
                        card_w,
                    );
                    let bands = views::virtualized::build_tab_grid_bands(
                        &tab.visible_entries,
                        fit_cols,
                        self.config.grid_group_folders,
                        strings,
                    );
                    let win = views::virtualized::compute_band_window_with_row_height(
                        &bands, card_h, scroll_y, viewport_h, 280.0,
                    );
                    for band in &bands[win.range] {
                        if let views::virtualized::GridBand::Items(chunk) = band {
                            for &(_, entry) in chunk {
                                push_icon(
                                    SystemIconKey::for_entry(
                                        entry,
                                        fm_fs::is_archive_file(&entry.path),
                                    ),
                                    entry_bucket,
                                );
                            }
                        }
                    }
                }
                ViewMode::DetailTable => {
                    let row_step = self
                        .config
                        .list_density
                        .effective_detail_row_step(self.config.detail_icon_size);
                    let win = views::virtualized::compute_fixed_window(
                        tab.visible_entries.len(),
                        row_step,
                        scroll_y,
                        viewport_h,
                        6,
                    );
                    for entry in &tab.visible_entries[win.range] {
                        push_icon(
                            SystemIconKey::for_entry(entry, fm_fs::is_archive_file(&entry.path)),
                            entry_bucket,
                        );
                    }
                }
            }

            if (self.config.show_inspector || self.quicklook_open)
                && let Some(selected) = tab.selection.single_selected(&tab.visible_entries)
            {
                push_icon(
                    SystemIconKey::for_entry(selected, fm_fs::is_archive_file(&selected.path)),
                    SystemIconBucket::Large64,
                );
            }
        }

        let generation = self.system_icon_generation;
        // Ícones do sistema são globais (compartilhados entre todas as abas/painéis); não devem
        // ser cancelados ao navegar entre pastas para evitar envenenar `system_icon_misses`.
        let cancel = CancellationToken::new();

        let mut tasks = Vec::new();
        for (key, bucket) in needed {
            let pair = (key.clone(), bucket);
            if self.gpu_system_icons.contains_key(&pair) || self.system_icon_misses.contains(&pair)
            {
                continue;
            }
            if self.in_flight_system_icons.contains(&pair) {
                continue;
            }
            self.in_flight_system_icons.insert(pair);
            let cancel = cancel.clone();
            tasks.push(Task::perform(
                async move {
                    let k_bg = key.clone();
                    let cancel_bg = cancel.clone();
                    let rgba = tokio::task::spawn_blocking(move || {
                        if cancel_bg.is_cancelled() {
                            return None;
                        }
                        let payload = fm_fs::resolve_system_icon(&k_bg, bucket)?;
                        rasterize_system_icon(payload, bucket, &cancel_bg)
                    })
                    .await
                    .ok()
                    .flatten();
                    let cancelled = cancel.is_cancelled();
                    (generation, key, bucket, rgba, cancelled)
                },
                |(generation, key, bucket, rgba, cancelled)| Message::SystemIconReady {
                    generation,
                    key,
                    bucket,
                    rgba,
                    cancelled,
                },
            ));
        }

        Task::batch(tasks)
    }

    fn clear_active_canvas_filters(&mut self) -> Task<Message> {
        self.filter_ext_draft.clear();
        let changed = self.current_tab_mut().is_some_and(clear_tab_filters);
        if changed {
            self.canvas_scroll_y = 0.0;
            self.queue_visible_thumbnails()
        } else {
            Task::none()
        }
    }

    fn handle_global_key(
        &mut self,
        _window_id: window::Id,
        key: keyboard::Key,
        modifiers: keyboard::Modifiers,
    ) -> Task<Message> {
        let is_ctrl_q = matches!(
            key.as_ref(),
            keyboard::Key::Character(c) if c.eq_ignore_ascii_case("q") && modifiers.control()
        );
        let compress_modal_visible = self.compress_modal.as_ref().is_some_and(|m| !m.minimized);
        let dup_modal_visible = self.duplicate_finder.as_ref().is_some_and(|m| !m.minimized);
        let disk_modal_visible = self.disk_analyzer.as_ref().is_some_and(|m| !m.minimized);
        if is_ctrl_q {
            if self.bulk_rename_modal.is_some() {
                return self.update(Message::BulkRename(BulkRenameMsg::Close));
            }
            if self.archive_password_modal.is_some() {
                return self.update(Message::Archive(ArchiveUiMsg::ClosePasswordModal));
            }
            if compress_modal_visible {
                return self.update(Message::Archive(ArchiveUiMsg::CloseModal));
            }
            if dup_modal_visible {
                return self.update(Message::DuplicateFinder(DuplicateFinderMsg::Close));
            }
            if disk_modal_visible {
                return self.update(Message::DiskAnalyzer(DiskAnalyzerMsg::Close));
            }
            if let Some(&top_prop_id) = self.properties_z_order.last() {
                return self.update(Message::ClosePropertiesWindow(top_prop_id));
            }
            if self.prefs_open {
                return self.update(Message::ClosePreferences);
            }
            if self.deep_search_open && !self.deep_search_minimized {
                return self.update(Message::CloseDeepSearch);
            }
            if self.active_dialog.is_some() {
                return self.update(Message::CloseDialog);
            }
            if self.is_quicklook_visible() {
                return self.update(Message::CloseQuickLook);
            }
            return self.update(Message::WindowClose);
        }

        if self.text_input_menu.is_some()
            && matches!(key.as_ref(), keyboard::Key::Named(Named::Escape))
        {
            self.text_input_menu = None;
            return Task::none();
        }

        if matches!(key.as_ref(), keyboard::Key::Named(Named::Escape))
            && self.context_menu.is_none()
            && self.breadcrumb_menu.is_none()
            && self.active_dialog.is_none()
            && !self.prefs_open
            && !self.is_quicklook_visible()
            && !(self.deep_search_open && !self.deep_search_minimized)
            && let Some(&top_prop_id) = self.properties_z_order.last()
        {
            return self.update(Message::ClosePropertiesWindow(top_prop_id));
        }
        let filter_menu_open = matches!(
            self.context_menu.as_ref().map(|m| &m.kind),
            Some(ContextMenuKind::FilterMenu)
        );
        let deep_search_modal_visible = self.deep_search_open && !self.deep_search_minimized;
        let text_input_modal_active = self.vault_modal.is_some()
            || self.bulk_rename_modal.is_some()
            || self.archive_password_modal.is_some()
            || compress_modal_visible
            || dup_modal_visible
            || disk_modal_visible
            || self.active_dialog.is_some()
            || self.command_palette_open
            || self.quick_jump_open
            || deep_search_modal_visible
            || self.path_editing
            || self.prefs_open
            || filter_menu_open;
        if text_input_modal_active {
            if self.quick_jump_open {
                match key.as_ref() {
                    keyboard::Key::Named(Named::Escape) => {
                        return self.update(Message::CloseQuickJump);
                    }
                    keyboard::Key::Character("p") if modifiers.control() && !modifiers.shift() => {
                        return self.update(Message::CloseQuickJump);
                    }
                    keyboard::Key::Named(Named::ArrowUp) => {
                        return self.update(Message::QuickJumpMoveSelection(-1));
                    }
                    keyboard::Key::Named(Named::ArrowDown) => {
                        return self.update(Message::QuickJumpMoveSelection(1));
                    }
                    keyboard::Key::Named(Named::Enter) => {
                        return self.update(Message::QuickJumpOpenSelected {
                            new_tab: modifiers.control(),
                        });
                    }
                    _ => return Task::none(),
                }
            }
            if self.command_palette_open {
                match key.as_ref() {
                    keyboard::Key::Named(Named::Escape) => {
                        return self.update(Message::CloseCommandPalette);
                    }
                    keyboard::Key::Character("p") if modifiers.control() && modifiers.shift() => {
                        return self.update(Message::CloseCommandPalette);
                    }
                    keyboard::Key::Named(Named::ArrowUp) => {
                        return self.update(Message::CommandPaletteMoveSelection(-1));
                    }
                    keyboard::Key::Named(Named::ArrowDown) => {
                        return self.update(Message::CommandPaletteMoveSelection(1));
                    }
                    keyboard::Key::Named(Named::Enter) => {
                        return self.update(Message::CommandPaletteExecuteSelected);
                    }
                    _ => return Task::none(),
                }
            }
            let path_edit_only_active = self.path_editing
                && self.vault_modal.is_none()
                && self.bulk_rename_modal.is_none()
                && self.archive_password_modal.is_none()
                && !compress_modal_visible
                && !dup_modal_visible
                && !disk_modal_visible
                && self.active_dialog.is_none()
                && !self.prefs_open
                && !deep_search_modal_visible
                && !filter_menu_open;
            if path_edit_only_active {
                if matches!(key.as_ref(), keyboard::Key::Named(Named::Tab)) {
                    return self.autocomplete_path_draft();
                }
                if modifiers.control()
                    && !modifiers.alt()
                    && matches!(
                        key.as_ref(),
                        keyboard::Key::Character(c) if c.eq_ignore_ascii_case("a")
                    )
                {
                    return operation::focus(path_input_id())
                        .chain(operation::select_all(path_input_id()));
                }
                if modifiers.control()
                    && !modifiers.shift()
                    && !modifiers.alt()
                    && matches!(
                        key.as_ref(),
                        keyboard::Key::Character(c) if c.eq_ignore_ascii_case("l")
                    )
                {
                    return operation::focus(path_input_id())
                        .chain(operation::select_all(path_input_id()));
                }
            }
            if matches!(key.as_ref(), keyboard::Key::Named(Named::Enter))
                && matches!(
                    self.active_dialog,
                    Some(ActiveDialog::ConfirmDelete { .. } | ActiveDialog::ConfirmEmptyTrash)
                )
            {
                return self.update(Message::SubmitDialog);
            }
            if matches!(key.as_ref(), keyboard::Key::Named(Named::Escape)) {
                if self.vault_modal.is_some() {
                    return self.update(Message::VaultModal(VaultModalMsg::Close));
                } else if self.bulk_rename_modal.is_some() {
                    return self.update(Message::BulkRename(BulkRenameMsg::Close));
                } else if self.archive_password_modal.is_some() {
                    return self.update(Message::Archive(ArchiveUiMsg::ClosePasswordModal));
                } else if compress_modal_visible {
                    return self.update(Message::Archive(ArchiveUiMsg::CloseModal));
                } else if dup_modal_visible {
                    return self.update(Message::DuplicateFinder(DuplicateFinderMsg::Close));
                } else if self.active_dialog.is_some() {
                    return self.update(Message::CloseDialog);
                } else if self.prefs_open {
                    return self.update(Message::ClosePreferences);
                } else if self.command_palette_open {
                    return self.update(Message::CloseCommandPalette);
                } else if self.deep_search_open {
                    return self.update(Message::CloseDeepSearch);
                } else if filter_menu_open {
                    return self.update(Message::CloseContextMenu);
                } else if self.path_editing {
                    self.path_editing = false;
                    return Task::none();
                }
            }
            return Task::none();
        }

        let quicklook_visible = self.quicklook_open && !self.quicklook_minimized;
        if quicklook_visible && self.quicklook_text.is_some() {
            return match key.as_ref() {
                keyboard::Key::Character(c)
                    if c.eq_ignore_ascii_case("s") && modifiers.control() && !modifiers.alt() =>
                {
                    self.update(Message::QuickLookTextSave)
                }
                keyboard::Key::Named(Named::ArrowLeft) if modifiers.alt() => {
                    self.update(Message::QuickLookTextStep(-1))
                }
                keyboard::Key::Named(Named::ArrowRight) if modifiers.alt() => {
                    self.update(Message::QuickLookTextStep(1))
                }
                keyboard::Key::Named(Named::PageUp) if modifiers.control() => {
                    self.update(Message::QuickLookTextStep(-1))
                }
                keyboard::Key::Named(Named::PageDown) if modifiers.control() => {
                    self.update(Message::QuickLookTextStep(1))
                }
                keyboard::Key::Named(Named::Escape) => {
                    if self
                        .quicklook_text
                        .as_ref()
                        .is_some_and(|t| t.pending_action.is_some())
                    {
                        self.update(Message::QuickLookTextCancelPending)
                    } else {
                        self.update(Message::CloseQuickLook)
                    }
                }
                // Quando o editor de texto NÃO está focado, Espaço fecha (se não houver edições)
                // e setas esquerda/direita alternam entre arquivos de texto da pasta.
                keyboard::Key::Named(Named::Space) if !modifiers.control() && !modifiers.alt() => {
                    self.update(Message::CloseQuickLook)
                }
                keyboard::Key::Named(Named::ArrowLeft)
                    if !modifiers.control() && !modifiers.alt() =>
                {
                    self.update(Message::QuickLookTextStep(-1))
                }
                keyboard::Key::Named(Named::ArrowRight)
                    if !modifiers.control() && !modifiers.alt() =>
                {
                    self.update(Message::QuickLookTextStep(1))
                }
                _ => Task::none(),
            };
        }

        match key.as_ref() {
            keyboard::Key::Character("t") if modifiers.control() && modifiers.shift() => {
                self.update(Message::OpenTerminal)
            }
            keyboard::Key::Character("t") if modifiers.control() => self.update(Message::TabNew),
            keyboard::Key::Character("w") if modifiers.control() => {
                let id = self.active_tab;
                self.update(Message::TabClose(id))
            }
            keyboard::Key::Named(Named::Tab) if modifiers.control() => {
                self.update(Message::TabNext(modifiers.shift()))
            }
            keyboard::Key::Named(Named::Tab)
                if !modifiers.control() && !modifiers.shift() && !modifiers.alt() =>
            {
                if self.split_view.is_some() {
                    let next = match self.active_pane() {
                        SplitPane::Left => SplitPane::Right,
                        SplitPane::Right => SplitPane::Left,
                    };
                    self.update(Message::FocusSplitPane(next))
                } else {
                    Task::none()
                }
            }
            keyboard::Key::Named(Named::F3) => self.update(Message::ToggleSplitView),
            keyboard::Key::Character("a") if modifiers.control() => self.update(Message::SelectAll),
            keyboard::Key::Character("r") if modifiers.control() => {
                self.update(Message::RefreshActiveTab)
            }
            keyboard::Key::Named(Named::F5) => self.update(Message::RefreshActiveTab),
            keyboard::Key::Named(Named::F2) => self.update(Message::OpenRenameDialog),
            keyboard::Key::Named(Named::Delete) => {
                self.update(Message::RequestDelete(modifiers.shift()))
            }
            keyboard::Key::Character("c") if modifiers.control() => {
                self.update(Message::CopySelected)
            }
            keyboard::Key::Character("x") if modifiers.control() => {
                self.update(Message::CutSelected)
            }
            keyboard::Key::Character("v") if modifiers.control() => {
                self.update(Message::PasteClipboard)
            }
            keyboard::Key::Character("z")
                if modifiers.control() && !modifiers.shift() && !modifiers.alt() =>
            {
                self.update(Message::UndoLastAction)
            }
            keyboard::Key::Character("n") if modifiers.control() && modifiers.shift() => {
                self.update(Message::OpenCreateDialog(true))
            }
            keyboard::Key::Character("n")
                if modifiers.control() && !modifiers.shift() && !modifiers.alt() =>
            {
                self.update(Message::OpenCreateDialog(false))
            }
            keyboard::Key::Character("b") if modifiers.control() => {
                self.update(Message::ToggleSidebar)
            }
            keyboard::Key::Character("h") if modifiers.control() => {
                self.update(Message::ToggleHidden)
            }
            keyboard::Key::Character("i") if modifiers.alt() => {
                self.update(Message::ToggleInspector)
            }
            keyboard::Key::Character("k") if modifiers.control() => {
                if self
                    .current_tab()
                    .is_some_and(|t| fm_core::is_virtual_telegram_path(&t.current_path))
                {
                    operation::focus(telegram_search_input_id())
                } else {
                    operation::focus(search_input_id())
                }
            }
            keyboard::Key::Character("f") if modifiers.control() && modifiers.shift() => {
                self.update(Message::OpenDeepSearch)
            }
            keyboard::Key::Character("p") if modifiers.control() && modifiers.shift() => {
                self.update(Message::OpenCommandPalette)
            }
            keyboard::Key::Character("p") if modifiers.control() && !modifiers.shift() => {
                self.update(Message::OpenQuickJump)
            }
            keyboard::Key::Character(c)
                if c.eq_ignore_ascii_case("l") && modifiers.control() && modifiers.shift() =>
            {
                self.update(Message::LockAllVaults)
            }
            keyboard::Key::Character(c) if c.eq_ignore_ascii_case("l") && modifiers.control() => {
                self.update(Message::TogglePathEdit)
            }
            keyboard::Key::Named(Named::ArrowLeft) if modifiers.alt() => {
                self.update(Message::NavigateBack)
            }
            keyboard::Key::Named(Named::ArrowRight) if modifiers.alt() => {
                self.update(Message::NavigateForward)
            }
            keyboard::Key::Named(Named::ArrowUp) if modifiers.alt() => {
                self.update(Message::NavigateUp)
            }
            keyboard::Key::Named(Named::Backspace) if !quicklook_visible => {
                self.update(Message::NavigateUp)
            }
            keyboard::Key::Named(Named::Space) if !modifiers.control() && !modifiers.alt() => {
                self.update(Message::ToggleQuickLook)
            }
            keyboard::Key::Character("p" | "P" | "k" | "K")
                if quicklook_visible
                    && (self.quicklook_audio.is_some() || self.quicklook_video.is_some())
                    && !modifiers.control()
                    && !modifiers.alt() =>
            {
                if self.quicklook_video.is_some() {
                    self.update(Message::QuickLookVideoTogglePlayPause)
                } else {
                    self.update(Message::QuickLookAudioTogglePlayPause)
                }
            }
            keyboard::Key::Character("m" | "M")
                if quicklook_visible
                    && self.quicklook_video.is_some()
                    && !modifiers.control()
                    && !modifiers.alt() =>
            {
                self.update(Message::QuickLookVideoToggleMute)
            }
            keyboard::Key::Named(Named::ArrowLeft)
                if quicklook_visible && self.quicklook_video.is_some() && !modifiers.alt() =>
            {
                if modifiers.shift() {
                    self.update(Message::QuickLookVideoPrevClip)
                } else {
                    let cur = self
                        .quicklook_video
                        .as_ref()
                        .map(|v| v.position_secs)
                        .unwrap_or(0.0);
                    self.update(Message::QuickLookVideoSeek((cur - 5.0).max(0.0)))
                }
            }
            keyboard::Key::Named(Named::ArrowRight)
                if quicklook_visible && self.quicklook_video.is_some() && !modifiers.alt() =>
            {
                if modifiers.shift() {
                    self.update(Message::QuickLookVideoNextClip)
                } else {
                    let cur = self
                        .quicklook_video
                        .as_ref()
                        .map(|v| v.position_secs)
                        .unwrap_or(0.0);
                    self.update(Message::QuickLookVideoSeek(cur + 5.0))
                }
            }
            keyboard::Key::Named(Named::ArrowLeft)
                if quicklook_visible && self.quicklook_audio.is_some() && !modifiers.alt() =>
            {
                if modifiers.shift() {
                    self.update(Message::QuickLookAudioPrevTrack)
                } else {
                    let cur = self
                        .quicklook_audio
                        .as_ref()
                        .map(|a| a.position_secs)
                        .unwrap_or(0.0);
                    self.update(Message::QuickLookAudioSeek((cur - 5.0).max(0.0)))
                }
            }
            keyboard::Key::Named(Named::ArrowRight)
                if quicklook_visible && self.quicklook_audio.is_some() && !modifiers.alt() =>
            {
                if modifiers.shift() {
                    self.update(Message::QuickLookAudioNextTrack)
                } else {
                    let cur = self
                        .quicklook_audio
                        .as_ref()
                        .map(|a| a.position_secs)
                        .unwrap_or(0.0);
                    self.update(Message::QuickLookAudioSeek(cur + 5.0))
                }
            }
            keyboard::Key::Named(Named::Escape) => {
                if self.layout_drag.is_some() {
                    self.layout_drag = None;
                    self.layout_drop_target = None;
                    Task::none()
                } else if self.layout_edit_draft.is_some() {
                    self.update(Message::CancelLayoutEdit)
                } else if self.entry_drag.is_some() {
                    self.entry_drag = None;
                    self.drag_hover_pane = None;
                    self.drag_hover_folder = None;
                    self.drag_hover_sidebar = None;
                    self.drag_hover_tab = None;
                    Task::none()
                } else if self.context_menu.is_some() {
                    self.update(Message::CloseContextMenu)
                } else if self.breadcrumb_menu.is_some() {
                    self.update(Message::CloseBreadcrumbMenu)
                } else if quicklook_visible {
                    self.update(Message::CloseQuickLook)
                } else {
                    self.clipboard = None;
                    if self
                        .current_tab()
                        .is_some_and(|t| fm_core::is_virtual_telegram_path(&t.current_path))
                    {
                        if self.telegram_drive.inline_dialog.is_some() {
                            return self
                                .update(Message::Telegram(TelegramDriveMsg::DismissInlineDialog));
                        }
                        if self.telegram_drive.version_history.is_some() {
                            self.telegram_drive.version_history = None;
                            return Task::none();
                        }
                        if self.telegram_drive.new_menu_open
                            || self.telegram_drive.account_menu_open
                        {
                            self.telegram_drive.new_menu_open = false;
                            self.telegram_drive.account_menu_open = false;
                            return Task::none();
                        }
                        self.telegram_drive.selected_ids.clear();
                        self.telegram_drive.selection_anchor = None;
                        self.telegram_drive.clipboard = None;
                        if !self.telegram_drive.search_query.is_empty() {
                            self.telegram_drive.scroll_y = 0.0;
                            return self.update(Message::Telegram(
                                TelegramDriveMsg::SearchChanged(String::new()),
                            ));
                        }
                    }
                    self.clear_active_canvas_filters()
                }
            }
            keyboard::Key::Character("=" | "+") if modifiers.control() => {
                if quicklook_visible && self.quicklook_pdf.is_some() {
                    self.update(Message::QuickLookPdfZoom(0.25))
                } else if quicklook_visible && self.quicklook_image_view.is_some() {
                    self.update(Message::QuickLookImageZoom(0.25))
                } else {
                    self.update(Message::StepGridCardWidth(16.0))
                }
            }
            keyboard::Key::Character("-") if modifiers.control() => {
                if quicklook_visible && self.quicklook_pdf.is_some() {
                    self.update(Message::QuickLookPdfZoom(-0.25))
                } else if quicklook_visible && self.quicklook_image_view.is_some() {
                    self.update(Message::QuickLookImageZoom(-0.25))
                } else {
                    self.update(Message::StepGridCardWidth(-16.0))
                }
            }
            keyboard::Key::Character("0") if modifiers.control() => {
                if quicklook_visible && self.quicklook_pdf.is_some() {
                    self.update(Message::QuickLookPdfZoom(0.0))
                } else if quicklook_visible && self.quicklook_image_view.is_some() {
                    self.update(Message::QuickLookImageZoom(0.0))
                } else {
                    self.update(Message::ResetGridCardWidth)
                }
            }
            keyboard::Key::Named(Named::PageDown) if quicklook_visible => {
                if self.quicklook_pdf.is_some() {
                    self.update(Message::QuickLookPdfStepPage(1))
                } else if self.quicklook_image_view.is_some() {
                    self.update(Message::QuickLookImageStep(1))
                } else {
                    Task::none()
                }
            }
            keyboard::Key::Named(Named::PageUp) if quicklook_visible => {
                if self.quicklook_pdf.is_some() {
                    self.update(Message::QuickLookPdfStepPage(-1))
                } else if self.quicklook_image_view.is_some() {
                    self.update(Message::QuickLookImageStep(-1))
                } else {
                    Task::none()
                }
            }
            keyboard::Key::Named(Named::PageDown) if !quicklook_visible => {
                let (_, vh, _) = self.pane_scroll_metrics(self.active_pane());
                let page = (vh * 0.85).max(200.0);
                operation::scroll_by(
                    self.active_canvas_scroll_id(),
                    AbsoluteOffset { x: 0.0, y: page },
                )
            }
            keyboard::Key::Named(Named::PageUp) if !quicklook_visible => {
                let (_, vh, _) = self.pane_scroll_metrics(self.active_pane());
                let page = (vh * 0.85).max(200.0);
                operation::scroll_by(
                    self.active_canvas_scroll_id(),
                    AbsoluteOffset { x: 0.0, y: -page },
                )
            }
            keyboard::Key::Named(Named::ArrowDown) => {
                self.navigate_selection_arrow(0, 1, modifiers)
            }
            keyboard::Key::Named(Named::ArrowUp) => self.navigate_selection_arrow(0, -1, modifiers),
            keyboard::Key::Named(Named::ArrowRight) => {
                if quicklook_visible && self.quicklook_pdf.is_some() {
                    self.update(Message::QuickLookPdfStepPage(1))
                } else if quicklook_visible && self.quicklook_image_view.is_some() {
                    self.update(Message::QuickLookImageStep(1))
                } else {
                    self.navigate_selection_arrow(1, 0, modifiers)
                }
            }
            keyboard::Key::Named(Named::ArrowLeft) => {
                if quicklook_visible && self.quicklook_pdf.is_some() {
                    self.update(Message::QuickLookPdfStepPage(-1))
                } else if quicklook_visible && self.quicklook_image_view.is_some() {
                    self.update(Message::QuickLookImageStep(-1))
                } else {
                    self.navigate_selection_arrow(-1, 0, modifiers)
                }
            }
            keyboard::Key::Named(Named::Home) if !modifiers.alt() => {
                if let Some(pdf) = self.quicklook_pdf.as_ref()
                    && quicklook_visible
                {
                    let delta = -(pdf.current_page as isize);
                    return self.update(Message::QuickLookPdfStepPage(delta));
                }
                if quicklook_visible && self.quicklook_image_view.is_some() {
                    return self.update(Message::QuickLookImageJump(0));
                }
                self.navigate_selection_edge(false, modifiers)
            }
            keyboard::Key::Named(Named::End) if !modifiers.alt() => {
                if let Some(pdf) = self.quicklook_pdf.as_ref()
                    && quicklook_visible
                {
                    let delta = pdf.total_pages as isize;
                    return self.update(Message::QuickLookPdfStepPage(delta));
                }
                if let Some(img) = self.quicklook_image_view.as_ref()
                    && quicklook_visible
                    && !img.playlist.is_empty()
                {
                    return self.update(Message::QuickLookImageJump(img.playlist.len() - 1));
                }
                self.navigate_selection_edge(true, modifiers)
            }
            keyboard::Key::Named(Named::Enter) => {
                if let Some(focused) = self.current_tab().and_then(|t| t.selection.focused) {
                    return self.update(Message::ActivateEntry(focused));
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn open_tab_at(&mut self, path: PathBuf) -> Task<Message> {
        self.open_tabs_at(vec![path])
    }

    fn open_tabs_at(&mut self, paths: Vec<PathBuf>) -> Task<Message> {
        let mut seen = HashSet::new();
        let mut unique_paths = Vec::with_capacity(paths.len());
        for path in paths {
            if seen.insert(path.clone()) {
                unique_paths.push(path);
            }
        }
        if unique_paths.is_empty() {
            return Task::none();
        }

        let mut first_new_id = None;
        let mut tasks = Vec::with_capacity(unique_paths.len() + 1);
        for path in unique_paths {
            let id = TabId(self.next_tab_id);
            self.next_tab_id += 1;
            let is_first = first_new_id.is_none();
            if is_first {
                first_new_id = Some(id);
            }
            let req = self.alloc_request_id();
            let mut tab = TabState::new(id, path.clone());
            tab.title = display_tab_title(&path);
            tab.view_mode = self.config.default_view_mode;
            tab.sort.dirs_first = self.config.dirs_first;
            tab.active_request_id = req;
            if fm_core::is_virtual_telegram_path(&path) {
                tab.is_loading = false;
                tab.last_error = None;
                self.tabs.push(tab);
                let _ = self.reset_tab_cancel(id);
                if is_first {
                    tasks.push(self.activate_telegram_tab(id, &path));
                }
            } else {
                tab.is_loading = true;
                self.tabs.push(tab);
                let cancel = self.reset_tab_cancel(id);
                tasks.push(spawn_list_task(
                    Arc::clone(&self.vfs),
                    id,
                    path,
                    req,
                    cancel,
                ));
            }
        }

        if let Some(id) = first_new_id {
            self.active_tab = id;
            self.focus_split_pane(SplitPane::Left);
        }
        self.path_editing = false;
        tasks.push(operation::snap_to(
            canvas_scroll_id(),
            RelativeOffset::START,
        ));
        Task::batch(tasks)
    }

    fn autocomplete_path_draft(&mut self) -> Task<Message> {
        let raw = self.path_draft.trim().to_owned();
        if raw.is_empty() {
            return Task::none();
        }
        let ends_sep = raw.ends_with('/') || raw.ends_with('\\');
        let raw_path = PathBuf::from(&raw);
        let (parent, prefix) = if ends_sep {
            (raw_path, String::new())
        } else {
            let parent = raw_path
                .parent()
                .map(PathBuf::from)
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| PathBuf::from("/"));
            let prefix = raw_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            (parent, prefix)
        };

        if let Some(tab) = self.current_tab()
            && tab.current_path == parent
        {
            let dir_names: Vec<String> = tab
                .raw_entries
                .iter()
                .filter(|e| e.kind.is_dir_like())
                .map(|e| e.name.to_string())
                .collect();
            return self.apply_path_completion(&parent, &prefix, &dir_names);
        }

        let base_draft = self.path_draft.clone();
        let vfs = Arc::clone(&self.vfs);
        Task::perform(
            async move {
                let cancel = CancellationToken::new();
                let dir_names = match vfs.list_dir(&parent, 0, cancel).await {
                    Ok(snap) => snap
                        .entries
                        .into_iter()
                        .filter(|e| e.kind.is_dir_like())
                        .map(|e| e.name.to_string())
                        .collect(),
                    Err(_) => Vec::new(),
                };
                (base_draft, parent, prefix, dir_names)
            },
            |(base_draft, parent, prefix, dir_names)| Message::PathAutocompleteLoaded {
                base_draft,
                parent,
                prefix,
                dir_names,
            },
        )
    }

    fn apply_path_completion(
        &mut self,
        parent: &std::path::Path,
        prefix: &str,
        dir_names: &[String],
    ) -> Task<Message> {
        let lower_prefix = prefix.to_lowercase();
        let mut matches: Vec<&str> = dir_names
            .iter()
            .map(String::as_str)
            .filter(|name| name.to_lowercase().starts_with(&lower_prefix))
            .collect();
        if matches.is_empty() {
            return Task::none();
        }
        matches.sort_by_key(|a| a.to_lowercase());

        if matches.len() == 1 {
            let mut completed = parent.join(matches[0]).to_string_lossy().into_owned();
            if !completed.ends_with(std::path::MAIN_SEPARATOR) {
                completed.push(std::path::MAIN_SEPARATOR);
            }
            self.path_draft = completed;
            return operation::move_cursor_to_end(path_input_id());
        }

        let common = longest_common_prefix(&matches);
        if common.len() > prefix.len() {
            self.path_draft = parent.join(common).to_string_lossy().into_owned();
            return operation::move_cursor_to_end(path_input_id());
        }
        // Quando múltiplos diretórios empatam exatamente no prefixo, cicla para o primeiro candidato.
        let mut first = parent.join(matches[0]).to_string_lossy().into_owned();
        if !first.ends_with(std::path::MAIN_SEPARATOR) {
            first.push(std::path::MAIN_SEPARATOR);
        }
        self.path_draft = first;
        operation::move_cursor_to_end(path_input_id())
    }

    fn effective_pane_width(&self, pane: SplitPane) -> f32 {
        let (_, _, measured) = self.pane_scroll_metrics(pane);
        if let Some(measured) = measured {
            return measured.max(200.0);
        }
        let sidebar = if self.config.sidebar_collapsed {
            Spacing::SIDEBAR_COLLAPSED_WIDTH
        } else {
            views::sidebar::effective_sidebar_width(self, self.strings())
        };
        let inspector = views::inspector::effective_inspector_width(self);
        let total = (self.window_size.width - sidebar - inspector - 40.0).max(200.0);
        if let Some(split) = &self.split_view {
            let frac = match pane {
                SplitPane::Left => split.ratio,
                SplitPane::Right => 1.0 - split.ratio,
            };
            ((total - 10.0) * frac).max(200.0)
        } else {
            total
        }
    }

    fn effective_canvas_width(&self) -> f32 {
        self.effective_pane_width(self.active_pane())
    }

    fn current_tab_visual_order(&self) -> Vec<usize> {
        let Some(tab) = self.current_tab() else {
            return Vec::new();
        };
        if tab.view_mode != ViewMode::Grid {
            return Vec::new();
        }
        let card_w = views::virtualized::clamp_grid_card_width(self.config.grid_card_width);
        let cols =
            views::virtualized::grid_columns_for_width(self.effective_canvas_width(), card_w);
        let bands = views::virtualized::build_tab_grid_bands(
            &tab.visible_entries,
            cols,
            self.config.grid_group_folders,
            self.strings(),
        );
        views::virtualized::grid_visual_order(&bands)
    }

    fn navigate_selection_arrow(
        &mut self,
        dx: isize,
        dy: isize,
        modifiers: keyboard::Modifiers,
    ) -> Task<Message> {
        let Some(tab) = self.current_tab() else {
            return Task::none();
        };
        if tab.visible_entries.is_empty() {
            return Task::none();
        }

        let view_mode = tab.view_mode;
        let focused = tab.selection.focused;

        let (next_idx, visual_order) = if view_mode == ViewMode::Grid {
            let card_w = views::virtualized::clamp_grid_card_width(self.config.grid_card_width);
            let cols =
                views::virtualized::grid_columns_for_width(self.effective_canvas_width(), card_w);
            let strings = self.strings();
            let bands = views::virtualized::build_tab_grid_bands(
                &tab.visible_entries,
                cols,
                self.config.grid_group_folders,
                strings,
            );
            let next = views::virtualized::step_grid_selection(&bands, focused, dx, dy);
            let order = if modifiers.shift() {
                views::virtualized::grid_visual_order(&bands)
            } else {
                Vec::new()
            };
            (next, order)
        } else {
            let delta = if dy != 0 { dy } else { dx };
            let len = tab.visible_entries.len();
            let next = match focused {
                Some(cur) => (cur as isize + delta).clamp(0, len as isize - 1) as usize,
                None if delta < 0 => len - 1,
                None => 0,
            };
            (Some(next), Vec::new())
        };

        let Some(next_idx) = next_idx else {
            return Task::none();
        };

        self.apply_keyboard_selection(next_idx, &visual_order, modifiers)
    }

    fn navigate_selection_edge(
        &mut self,
        to_end: bool,
        modifiers: keyboard::Modifiers,
    ) -> Task<Message> {
        let Some(tab) = self.current_tab() else {
            return Task::none();
        };
        if tab.visible_entries.is_empty() {
            return Task::none();
        }

        let visual_order = self.current_tab_visual_order();
        let target_idx = if !visual_order.is_empty() {
            if to_end {
                visual_order.last().copied()
            } else {
                visual_order.first().copied()
            }
        } else if to_end {
            Some(tab.visible_entries.len() - 1)
        } else {
            Some(0)
        };

        let Some(target_idx) = target_idx else {
            return Task::none();
        };
        self.apply_keyboard_selection(target_idx, &visual_order, modifiers)
    }

    fn apply_keyboard_selection(
        &mut self,
        next_idx: usize,
        visual_order: &[usize],
        modifiers: keyboard::Modifiers,
    ) -> Task<Message> {
        let mut selected_entry = None;
        if let Some(tab_mut) = self.current_tab_mut() {
            if modifiers.shift() {
                tab_mut.selection.select_range_in_order(
                    next_idx,
                    visual_order,
                    modifiers.control(),
                    &tab_mut.visible_entries,
                );
            } else {
                tab_mut
                    .selection
                    .select_single(next_idx, &tab_mut.visible_entries);
            }
            let single = tab_mut
                .selection
                .single_selected(&tab_mut.visible_entries)
                .cloned();
            tab_mut.selected_telemetry = single.as_ref().map(basic_file_telemetry);
            selected_entry = single;
        }

        let side_task = self.dispatch_selection_side_effects(selected_entry.as_ref());
        let scroll_task = self.scroll_entry_into_view(next_idx);
        Task::batch([side_task, scroll_task])
    }

    fn scroll_entry_into_view(&mut self, idx: usize) -> Task<Message> {
        let pane = self.active_pane();
        self.scroll_pane_entry_into_view(pane, idx, false)
    }

    fn scroll_pane_entry_into_view(
        &mut self,
        pane: SplitPane,
        idx: usize,
        center_if_outside: bool,
    ) -> Task<Message> {
        let Some(tab) = (match pane {
            SplitPane::Left => self.left_tab(),
            SplitPane::Right => self.split_view.as_ref().map(|s| &s.right_tab),
        }) else {
            return Task::none();
        };
        if idx >= tab.visible_entries.len() {
            return Task::none();
        }
        let (top_y, bottom_y) = match tab.view_mode {
            ViewMode::Grid => {
                let card_w = views::virtualized::clamp_grid_card_width(self.config.grid_card_width);
                let row_h = views::virtualized::grid_card_height(card_w);
                let cols = views::virtualized::grid_columns_for_width(
                    self.effective_pane_width(pane),
                    card_w,
                );
                let bands = views::virtualized::build_tab_grid_bands(
                    &tab.visible_entries,
                    cols,
                    self.config.grid_group_folders,
                    self.strings(),
                );
                let Some(span) = views::virtualized::grid_band_y_span(&bands, idx, row_h) else {
                    return Task::none();
                };
                span
            }
            ViewMode::DetailTable => {
                let row_step = self
                    .config
                    .list_density
                    .effective_detail_row_step(self.config.detail_icon_size);
                let row_height = self
                    .config
                    .list_density
                    .effective_detail_row_height(self.config.detail_icon_size);
                let top = idx as f32 * row_step;
                (top, top + row_height)
            }
        };

        let (scroll_y, viewport_h, _) = self.pane_scroll_metrics(pane);
        let vh = viewport_h.max(120.0);
        let scroll_id = pane_scroll_id(pane);
        let outside = top_y < scroll_y || bottom_y > scroll_y + vh;
        let target_y = if center_if_outside && outside {
            Some(((top_y + bottom_y) * 0.5 - vh * 0.45).max(0.0))
        } else if top_y < scroll_y {
            Some(top_y.max(0.0))
        } else if bottom_y > scroll_y + vh {
            Some((bottom_y - vh).max(0.0))
        } else {
            None
        };

        if let Some(y) = target_y {
            match pane {
                SplitPane::Left => self.canvas_scroll_y = y,
                SplitPane::Right => {
                    if let Some(split) = &mut self.split_view {
                        split.right_scroll_y = y;
                    }
                }
            }
            operation::scroll_to(
                scroll_id,
                AbsoluteOffset {
                    x: None,
                    y: Some(y),
                },
            )
        } else {
            Task::none()
        }
    }
}

#[allow(clippy::ptr_arg)] // Requerido por `Subscription::run_with::<PathBuf, _>` (`fn(&D) -> S`).
fn watch_drives_stream() -> impl iced::futures::Stream<Item = Message> {
    stream::channel(8, async move |mut output| {
        let mut last = tokio::task::spawn_blocking(fm_fs::drives_fingerprint)
            .await
            .unwrap_or(0);
        loop {
            tokio::time::sleep(Duration::from_millis(1_500)).await;
            let current = tokio::task::spawn_blocking(fm_fs::drives_fingerprint)
                .await
                .unwrap_or(last);
            if current != last {
                last = current;
                if output.send(Message::RefreshDrives).await.is_err() {
                    break;
                }
            }
        }
    })
}

#[allow(clippy::ptr_arg)]
fn watch_directory_stream(root: &PathBuf) -> impl iced::futures::Stream<Item = Message> + use<> {
    let root = root.clone();
    stream::channel(16, async move |mut output| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let Ok(_debouncer) = fm_index::watcher::start_directory_watcher(root.clone(), tx) else {
            return;
        };
        while let Some(ev) = rx.recv().await {
            if output
                .send(Message::DirectoryChangedOnDisk {
                    watched_root: ev.watched_root,
                    has_visible_change: ev.has_visible_change,
                })
                .await
                .is_err()
            {
                break;
            }
        }
    })
}

fn apply_tab_filter(tab: &mut TabState) {
    let empty_notes = HashMap::new();
    apply_tab_filter_with_notes(tab, &empty_notes);
}

fn apply_tab_filter_with_notes(tab: &mut TabState, notes: &HashMap<PathBuf, FileAnnotation>) {
    if tab.filter_query.trim().is_empty() {
        tab.recompute_visible();
        return;
    }

    let mut base: Vec<FileEntry> = tab
        .raw_entries
        .iter()
        .filter(|entry| {
            let hidden_ok = tab.show_hidden || !entry.is_hidden;
            let ext_ok = match tab.extension_filter.as_deref() {
                None => true,
                Some(filter) => fm_core::matches_extension_filter(entry, filter),
            };
            hidden_ok && ext_ok
        })
        .cloned()
        .collect();
    base.sort_by(|a, b| tab.sort.compare(a, b));
    let ranked = fm_index::quick_filter_entries_with_notes(&base, &tab.filter_query, notes);
    tab.telemetry.folder_stats = FolderSummary::from_entries(&ranked);
    tab.visible_entries = ranked;

    let valid_ids: HashSet<EntryId> = tab.visible_entries.iter().map(|e| e.id).collect();
    tab.selection
        .selected_ids
        .retain(|id| valid_ids.contains(id));
}

fn push_undo_entry(stack: &mut Vec<UndoAction>, action: UndoAction) {
    stack.push(action);
    if stack.len() > MAX_UNDO_HISTORY {
        let excess = stack.len() - MAX_UNDO_HISTORY;
        stack.drain(0..excess);
    }
}

fn spawn_list_task(
    vfs: Arc<LocalFs>,
    tab_id: TabId,
    path: PathBuf,
    request_id: u64,
    cancel: CancellationToken,
) -> Task<Message> {
    Task::perform(
        async move {
            let result = vfs.list_dir(&path, request_id, cancel).await;
            let volume_space = if result.is_ok() {
                vfs.volume_space(&path).await.ok().flatten()
            } else {
                None
            };
            (tab_id, request_id, result, volume_space)
        },
        |(tab_id, request_id, result, volume_space)| Message::DirectoryLoaded {
            tab_id,
            request_id,
            result,
            volume_space,
        },
    )
}

fn prepare_tab_for_load(tab: &mut TabState, request_id: u64) {
    tab.active_request_id = request_id;
    tab.is_loading = true;
    tab.last_error = None;
    tab.title = display_tab_title(&tab.current_path);
}

/// Prepara a aba para recarga in-place do mesmo diretório (após apagar, renomear,
/// colar, extrair ou F5) sem ativar `is_loading`, evitando desmontar o `scrollable`
/// e resetar a posição da barra de rolagem ao topo.
fn prepare_tab_for_in_place_reload(tab: &mut TabState, request_id: u64) {
    tab.active_request_id = request_id;
    tab.last_error = None;
    tab.title = display_tab_title(&tab.current_path);
}

fn display_tab_title(path: &std::path::Path) -> CompactString {
    if fm_core::is_virtual_trash_path(path) {
        return CompactString::from("Trash");
    }
    if fm_core::is_virtual_recent_path(path) {
        return CompactString::from("Recent");
    }
    if fm_core::is_virtual_telegram_path(path) {
        return CompactString::from("Telegram Drive");
    }
    if fm_core::is_virtual_p2p_path(path) {
        return CompactString::from("Rede & P2P");
    }
    let raw = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    CompactString::from(views::sanitize_single_line(&raw))
}

fn basic_file_telemetry(entry: &fm_core::FileEntry) -> SelectedFileTelemetry {
    let mime = if entry.kind.is_dir_like() {
        Some(CompactString::new("inode/directory"))
    } else {
        entry
            .extension
            .as_ref()
            .map(|e| CompactString::from(format!("ext/{e}")))
    };
    SelectedFileTelemetry {
        sha256_prefix: None,
        sha256_full: None,
        mime_type: mime,
        git_status: None,
        preview_snippet: None,
    }
}

pub fn selected_id_set_contains(tab: &TabState, id: EntryId) -> bool {
    tab.selection.selected_ids.contains(&id)
}

fn longest_common_prefix<'a>(items: &[&'a str]) -> &'a str {
    let Some(first) = items.first().copied() else {
        return "";
    };
    let mut prefix_len = first.len();
    for item in &items[1..] {
        prefix_len = first
            .char_indices()
            .zip(item.chars())
            .take_while(|((_, a), b)| a.to_lowercase().eq(b.to_lowercase()))
            .last()
            .map(|((idx, a), _)| idx + a.len_utf8())
            .unwrap_or(0)
            .min(prefix_len);
    }
    &first[..prefix_len]
}

const PROPERTIES_DEFAULT_W: f32 = 640.0;
const PROPERTIES_DEFAULT_H: f32 = 600.0;
const PROPERTIES_MULTI_W: f32 = 620.0;
const PROPERTIES_MULTI_H: f32 = 430.0;
const PROPERTIES_MIN_W: f32 = 460.0;
const PROPERTIES_MIN_H: f32 = 400.0;

pub fn effective_properties_modal_rect(
    app: &App,
    props: &PropertiesWindowState,
) -> (f32, f32, f32, f32) {
    crate::bulk_rename::effective_modal_rect(
        props.modal_size,
        props.modal_offset,
        PROPERTIES_MIN_W,
        PROPERTIES_MIN_H,
        app.window_size,
    )
}

fn initial_floating_properties_offset(
    existing_rects: &[(f32, f32, f32, f32)],
    size: (f32, f32),
    window_size: Size,
) -> (f32, f32) {
    let (w, h) = clamp_properties_modal_size(size.0, size.1, window_size);
    let Some(&(last_x, last_y, last_w, _)) = existing_rects.last() else {
        let centered_x = ((window_size.width - w) * 0.5).max(12.0);
        let centered_y = ((window_size.height - h) * 0.5).max(12.0);
        return clamp_properties_modal_pos(centered_x, centered_y, w, h, window_size);
    };

    // Ao abrir a 2ª janela, tenta posicionar lado a lado automaticamente se couber no viewport.
    if existing_rects.len() == 1 {
        let side_by_side_x = last_x + last_w + 16.0;
        if side_by_side_x + w <= window_size.width - 12.0 {
            return clamp_properties_modal_pos(side_by_side_x, last_y, w, h, window_size);
        }
        let left_side_x = last_x - w - 16.0;
        if left_side_x >= 12.0 {
            return clamp_properties_modal_pos(left_side_x, last_y, w, h, window_size);
        }
    }

    // Caso contrário, aplica cascata suave para manter cabeçalhos visíveis e arrastáveis.
    clamp_properties_modal_pos(last_x + 32.0, last_y + 28.0, w, h, window_size)
}

fn clamp_properties_modal_pos(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    window_size: Size,
) -> (f32, f32) {
    crate::bulk_rename::clamp_modal_pos(x, y, width, height, window_size)
}

fn clamp_properties_modal_size(width: f32, height: f32, window_size: Size) -> (f32, f32) {
    crate::bulk_rename::clamp_modal_size(
        width,
        height,
        PROPERTIES_MIN_W,
        PROPERTIES_MIN_H,
        window_size,
    )
}

fn compute_dragged_properties_modal_size(
    anchor_x: f32,
    anchor_y: f32,
    initial_w: f32,
    initial_h: f32,
    start: Point,
    current: Point,
    window_size: Size,
) -> (f32, f32) {
    crate::bulk_rename::compute_dragged_modal_size(
        (anchor_x, anchor_y),
        (initial_w, initial_h),
        (PROPERTIES_MIN_W, PROPERTIES_MIN_H),
        start,
        current,
        window_size,
    )
}

fn rgba_arc_to_handle(thumb: Arc<ThumbnailRgba>) -> image::Handle {
    let w = thumb.width;
    let h = thumb.height;
    let pixels = match Arc::try_unwrap(thumb) {
        Ok(owned) => owned.pixels,
        Err(shared) => shared.pixels.clone(),
    };
    image::Handle::from_rgba(w, h, pixels)
}

pub(crate) fn open_with_props_type_key(props: &PropertiesWindowState) -> String {
    if let Some(cat) = &props.open_with_catalog {
        return cat.type_key.to_string();
    }
    let mime_hint = props
        .telemetry
        .as_ref()
        .and_then(|t| t.mime_type.as_deref())
        .filter(|m| !m.starts_with("ext/"));
    fm_fs::open_with_type_key_for_path(&props.entry.path, mime_hint)
}

fn extension_fallback_key(path: &std::path::Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(|e| format!(".{}", e.to_ascii_lowercase()))
}

fn custom_association_from_command(raw_cmd: &str) -> Option<OpenWithAssociation> {
    let trimmed = raw_cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    let first_tok = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or(trimmed)
    } else if let Some(rest) = trimmed.strip_prefix('\'') {
        rest.split('\'').next().unwrap_or(trimmed)
    } else {
        trimmed.split_whitespace().next().unwrap_or(trimmed)
    };
    let display_name = std::path::Path::new(first_tok)
        .file_stem()
        .or_else(|| std::path::Path::new(first_tok).file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| first_tok.to_owned());

    Some(OpenWithAssociation {
        app_id: format!("custom:{trimmed}"),
        display_name,
        exec: trimmed.to_owned(),
        icon_hint: (!first_tok.is_empty()).then(|| first_tok.to_owned()),
        runs_in_terminal: false,
    })
}

fn default_exec_picker_dir(places: &UserPlaces) -> PathBuf {
    for candidate in ["/usr/bin", r"C:\Program Files"] {
        let p = PathBuf::from(candidate);
        if p.is_dir() {
            return p;
        }
    }
    places.home.clone()
}

fn quote_exec_path_if_needed(path: &std::path::Path) -> String {
    let s = path.to_string_lossy();
    if s.chars().any(char::is_whitespace) {
        format!("\"{s}\"")
    } else {
        s.into_owned()
    }
}

#[cfg(target_os = "linux")]
const LINUX_APP_ID: &str = "dev.vagnarok.FileManager";

const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/icons/vagnarok-128.png");

fn load_app_window_icon() -> Option<window::Icon> {
    let thumb = fm_preview::decode_thumbnail_from_bytes(
        APP_ICON_PNG,
        false,
        128,
        &CancellationToken::new(),
    )?;
    window::icon::from_rgba(thumb.pixels.clone(), thumb.width, thumb.height).ok()
}

/// Envolve o shell principal com alças finas de redimensionamento nas 4 bordas e 4 cantos
/// no modo CSD Integrado (funciona nativamente em Wayland `xdg_toplevel.resize`, Xorg e Windows).
fn wrap_csd_resize_borders<'a>(
    inner: Element<'a, Message>,
    palette: ThemePalette,
) -> Element<'a, Message> {
    const EDGE: f32 = 4.0;
    const CORNER: f32 = 6.0;

    let handle = |w: Length, h: Length, dir: window::Direction, cursor: mouse::Interaction| {
        iced::widget::mouse_area(iced::widget::Space::new().width(w).height(h))
            .interaction(cursor)
            .on_press(Message::WindowDragResize(dir))
    };

    let top_row = row![
        handle(
            Length::Fixed(CORNER),
            Length::Fixed(EDGE),
            window::Direction::NorthWest,
            mouse::Interaction::ResizingDiagonallyDown,
        ),
        handle(
            Length::Fill,
            Length::Fixed(EDGE),
            window::Direction::North,
            mouse::Interaction::ResizingVertically,
        ),
        handle(
            Length::Fixed(CORNER),
            Length::Fixed(EDGE),
            window::Direction::NorthEast,
            mouse::Interaction::ResizingDiagonallyUp,
        ),
    ]
    .width(Length::Fill);

    let mid_row = row![
        handle(
            Length::Fixed(EDGE),
            Length::Fill,
            window::Direction::West,
            mouse::Interaction::ResizingHorizontally,
        ),
        inner,
        handle(
            Length::Fixed(EDGE),
            Length::Fill,
            window::Direction::East,
            mouse::Interaction::ResizingHorizontally,
        ),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    let bottom_row = row![
        handle(
            Length::Fixed(CORNER),
            Length::Fixed(EDGE),
            window::Direction::SouthWest,
            mouse::Interaction::ResizingDiagonallyUp,
        ),
        handle(
            Length::Fill,
            Length::Fixed(EDGE),
            window::Direction::South,
            mouse::Interaction::ResizingVertically,
        ),
        handle(
            Length::Fixed(CORNER),
            Length::Fixed(EDGE),
            window::Direction::SouthEast,
            mouse::Interaction::ResizingDiagonallyDown,
        ),
    ]
    .width(Length::Fill);

    container(
        column![top_row, mid_row, bottom_row]
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| fm_theme::styles::panel_surface(palette.canvas, palette.border, 0.0))
    .into()
}

#[cfg(target_os = "windows")]
fn apply_window_vibrancy(id: window::Id, theme: ThemePreset) -> Task<Message> {
    let is_dark = theme == ThemePreset::ObsidianFlow;
    window::run(id, move |win| {
        let _ = window_vibrancy::apply_mica(win, Some(is_dark))
            .or_else(|_| window_vibrancy::apply_acrylic(win, None));
    })
    .discard()
}

#[cfg(not(target_os = "windows"))]
fn apply_window_vibrancy(_id: window::Id, _theme: ThemePreset) -> Task<Message> {
    Task::none()
}

fn apply_modifier_key_press(
    key: &keyboard::Key,
    mut modifiers: keyboard::Modifiers,
) -> keyboard::Modifiers {
    match key {
        keyboard::Key::Named(Named::Control) => modifiers.insert(keyboard::Modifiers::CTRL),
        keyboard::Key::Named(Named::Shift) => modifiers.insert(keyboard::Modifiers::SHIFT),
        keyboard::Key::Named(Named::Alt) => modifiers.insert(keyboard::Modifiers::ALT),
        keyboard::Key::Named(Named::Super) => modifiers.insert(keyboard::Modifiers::LOGO),
        _ => {}
    }
    modifiers
}

fn apply_modifier_key_release(
    key: &keyboard::Key,
    mut modifiers: keyboard::Modifiers,
) -> keyboard::Modifiers {
    match key {
        keyboard::Key::Named(Named::Control) => modifiers.remove(keyboard::Modifiers::CTRL),
        keyboard::Key::Named(Named::Shift) => modifiers.remove(keyboard::Modifiers::SHIFT),
        keyboard::Key::Named(Named::Alt) => modifiers.remove(keyboard::Modifiers::ALT),
        keyboard::Key::Named(Named::Super) => modifiers.remove(keyboard::Modifiers::LOGO),
        _ => {}
    }
    modifiers
}

fn fit_window_size_to_monitor(mon: Size) -> Size {
    let max_w = (mon.width - 24.0).max(760.0);
    let max_h = (mon.height - 96.0).max(500.0);
    let width = (mon.width * 0.86).clamp(760.0, 1320.0).min(max_w);
    let height = (mon.height * 0.82).clamp(500.0, 860.0).min(max_h);
    Size::new(width.round(), height.round())
}

const TAB_SCROLL_PIXEL_THRESHOLD: f32 = 28.0;

/// Converte o scroll da roda do mouse/touchpad sobre a barra de ações em deslocamento horizontal:
/// rolar para baixo (`y < 0`) ou para a direita (`x < 0`) avança para a direita (`dx > 0`).
fn resolve_horizontal_scroll_delta(delta: mouse::ScrollDelta) -> f32 {
    const LINE_STEP_PX: f32 = 64.0;
    match delta {
        mouse::ScrollDelta::Lines { x, y } => {
            if x.abs() > y.abs() {
                -x * LINE_STEP_PX
            } else {
                -y * LINE_STEP_PX
            }
        }
        mouse::ScrollDelta::Pixels { x, y } => {
            if x.abs() > y.abs() {
                -x
            } else {
                -y
            }
        }
    }
}

/// Converte o evento de roda do mouse/touchpad sobre a barra de abas em direção de troca:
/// `Some(true)` = aba anterior (esquerda), `Some(false)` = próxima aba (direita).
fn resolve_tab_scroll_direction(delta: mouse::ScrollDelta, pixel_accum: &mut f32) -> Option<bool> {
    match delta {
        mouse::ScrollDelta::Lines { x, y } => {
            *pixel_accum = 0.0;
            if y > 0.0 {
                Some(true)
            } else if y < 0.0 {
                Some(false)
            } else if x > 0.0 {
                Some(true)
            } else if x < 0.0 {
                Some(false)
            } else {
                None
            }
        }
        mouse::ScrollDelta::Pixels { x, y } => {
            let axis = if y.abs() >= x.abs() { y } else { x };
            if axis == 0.0 {
                return None;
            }
            if (*pixel_accum > 0.0 && axis < 0.0) || (*pixel_accum < 0.0 && axis > 0.0) {
                *pixel_accum = 0.0;
            }
            *pixel_accum += axis;
            if *pixel_accum >= TAB_SCROLL_PIXEL_THRESHOLD {
                *pixel_accum = 0.0;
                Some(true)
            } else if *pixel_accum <= -TAB_SCROLL_PIXEL_THRESHOLD {
                *pixel_accum = 0.0;
                Some(false)
            } else {
                None
            }
        }
    }
}

fn wheel_zoom_delta(delta: mouse::ScrollDelta) -> f32 {
    match delta {
        mouse::ScrollDelta::Lines { y, .. } => y * 16.0,
        mouse::ScrollDelta::Pixels { y, .. } => y * 0.25,
    }
}

/// Navegação circular em carrossel (`0..len`): última volta para a primeira e vice-versa.
fn carousel_step_index(current: usize, len: usize, delta: isize) -> Option<usize> {
    if len <= 1 {
        return None;
    }
    let next = ((current as isize + delta).rem_euclid(len as isize)) as usize;
    Some(next)
}

/// Localiza na listagem do diretório destino os índices correspondentes aos arquivos recém-copiados/movidos
/// (incluindo fallback para auto-renomeação por conflito como `nome (1).ext`).
fn match_transferred_entries(visible: &[FileEntry], expected_paths: &[PathBuf]) -> Vec<usize> {
    let mut matched = Vec::new();
    for target in expected_paths {
        if let Some(idx) = visible.iter().position(|e| e.path == *target) {
            if !matched.contains(&idx) {
                matched.push(idx);
            }
            continue;
        }
        // Fallback quando houve conflito com AutoRename (`arquivo (1).ext`).
        let stem = target
            .file_stem()
            .map(|s| s.to_string_lossy().to_ascii_lowercase());
        let ext = target
            .extension()
            .map(|s| s.to_string_lossy().to_ascii_lowercase());
        if let Some(stem_lower) = stem {
            let prefix = format!("{stem_lower} (");
            let best = visible
                .iter()
                .enumerate()
                .filter(|(idx, e)| {
                    !matched.contains(idx)
                        && e.path
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_ascii_lowercase())
                            .is_some_and(|s| s.starts_with(&prefix))
                        && e.path
                            .extension()
                            .map(|s| s.to_string_lossy().to_ascii_lowercase())
                            == ext
                })
                .max_by_key(|(_, e)| e.modified_at)
                .map(|(idx, _)| idx);
            if let Some(idx) = best {
                matched.push(idx);
            }
        }
    }
    matched
}

/// Normaliza o texto retornado por `text_editor::Content::text()` preservando quebra final e CRLF originais.
fn normalize_editor_text_for_save(
    editor_text: &str,
    _had_trailing_newline: bool,
    had_crlf: bool,
) -> String {
    let normalized = editor_text.replace("\r\n", "\n");
    if had_crlf {
        normalized.replace('\n', "\r\n")
    } else {
        normalized
    }
}

fn pdf_wheel_zoom_delta(delta: mouse::ScrollDelta) -> f32 {
    match delta {
        mouse::ScrollDelta::Lines { y, .. } => {
            if y.abs() <= f32::EPSILON {
                0.0
            } else {
                (y * 0.15).clamp(-0.25, 0.25)
            }
        }
        mouse::ScrollDelta::Pixels { y, .. } => (y * 0.0025).clamp(-0.25, 0.25),
    }
}

fn resolve_cli_initial_dir(arg: &std::ffi::OsStr) -> Option<PathBuf> {
    let raw = arg.to_string_lossy();
    let candidate = if let Some(rest) = raw.strip_prefix("file://") {
        let decoded = percent_decode_uri_path(rest);
        #[cfg(target_os = "windows")]
        let normalized = decoded.strip_prefix('/').unwrap_or(&decoded).to_owned();
        #[cfg(not(target_os = "windows"))]
        let normalized = decoded;
        PathBuf::from(normalized)
    } else {
        PathBuf::from(arg)
    };
    if candidate.is_dir() {
        Some(candidate)
    } else if candidate.exists() {
        candidate.parent().filter(|p| p.is_dir()).map(PathBuf::from)
    } else {
        None
    }
}

/// Sanitiza um diretório para persistência como última pasta visitada:
/// ignora caminhos virtuais (`trash://`, `recent://`) e extrai a pasta pai caso o caminho esteja dentro de um arquivo compactado.
fn sanitize_last_visited_dir(path: &std::path::Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty()
        || fm_core::is_virtual_readonly_dir(path)
        || fm_core::is_virtual_telegram_path(path)
        || fm_core::is_virtual_p2p_path(path)
    {
        return None;
    }
    if let Some((vault_root, _)) = fm_core::resolve_vault_subpath(path) {
        return vault_root
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from);
    }
    if let Some((archive_path, _, _)) = fm_fs::archive::split_archive_path(path) {
        return archive_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from);
    }
    Some(path.to_path_buf())
}

struct StartupSessionPlan {
    tabs: Vec<PathBuf>,
    active_idx: usize,
    split_right_dir: Option<PathBuf>,
}

fn resolve_startup_session(
    cli_initial: Option<PathBuf>,
    config: &AppConfig,
    home: &std::path::Path,
) -> StartupSessionPlan {
    if let Some(cli) = cli_initial {
        return StartupSessionPlan {
            tabs: vec![cli],
            active_idx: 0,
            split_right_dir: None,
        };
    }

    if config.startup_location == fm_core::StartupLocation::RestoreSession {
        let mut tabs = Vec::new();
        let mut active_idx = 0usize;
        for (raw_idx, p) in config.session_tabs.iter().enumerate() {
            if !fm_core::is_virtual_readonly_dir(p) && p.is_dir() {
                if raw_idx == config.session_active_tab {
                    active_idx = tabs.len();
                }
                tabs.push(p.clone());
            }
        }
        if !tabs.is_empty() {
            let split_right_dir = config
                .session_split_right_dir
                .as_ref()
                .filter(|p| !fm_core::is_virtual_readonly_dir(p) && p.is_dir())
                .cloned();
            return StartupSessionPlan {
                tabs,
                active_idx,
                split_right_dir,
            };
        }
    }

    StartupSessionPlan {
        tabs: vec![resolve_startup_dir(
            None,
            config.startup_location,
            config.last_visited_dir.as_deref(),
            home,
        )],
        active_idx: 0,
        split_right_dir: None,
    }
}

/// Resolve a pasta inicial da aba única ao abrir o aplicativo (Windows e Linux).
/// Prioridade: 1) argumento CLI; 2) última pasta acessada (se opção ativa e existente); 3) pasta do usuário (`home`).
fn resolve_startup_dir(
    cli_initial: Option<PathBuf>,
    mode: fm_core::StartupLocation,
    last_visited: Option<&std::path::Path>,
    home: &std::path::Path,
) -> PathBuf {
    if let Some(cli) = cli_initial {
        return cli;
    }
    if mode == fm_core::StartupLocation::LastVisited
        && let Some(last) = last_visited
        && !fm_core::is_virtual_readonly_dir(last)
        && last.is_dir()
    {
        return last.to_path_buf();
    }
    home.to_path_buf()
}

fn parse_clipboard_transfer_text(raw: &str) -> Option<(CopyMode, Vec<PathBuf>)> {
    let mut lines = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .peekable();

    let mode = match lines.peek().copied() {
        Some("copy") => {
            lines.next();
            CopyMode::Copy
        }
        Some("cut") => {
            lines.next();
            CopyMode::Move
        }
        _ => CopyMode::Copy,
    };

    let mut paths = Vec::new();
    for line in lines {
        let candidate = if let Some(rest) = line
            .strip_prefix("file://localhost/")
            .map(|r| format!("/{r}"))
            .or_else(|| line.strip_prefix("file://").map(str::to_owned))
        {
            let decoded = percent_decode_uri_path(&rest);
            #[cfg(target_os = "windows")]
            let normalized = decoded.strip_prefix('/').unwrap_or(&decoded).to_owned();
            #[cfg(not(target_os = "windows"))]
            let normalized = decoded;
            PathBuf::from(normalized)
        } else {
            let p = PathBuf::from(line);
            if !p.is_absolute() {
                continue;
            }
            p
        };
        if !candidate.as_os_str().is_empty() {
            paths.push(candidate);
        }
    }

    (!paths.is_empty()).then_some((mode, paths))
}

fn percent_decode_uri_path(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex_str, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Retorna o diretório ancestral comum mais profundo entre os pais de `paths`.
fn common_parent_dir(paths: &[PathBuf]) -> Option<PathBuf> {
    let mut parents = paths.iter().filter_map(|p| p.parent());
    let first = parents.next()?;
    let mut prefix: Vec<std::path::Component<'_>> = first.components().collect();
    for parent in parents {
        let mut matched = 0usize;
        for (a, b) in prefix.iter().zip(parent.components()) {
            if *a == b {
                matched += 1;
            } else {
                break;
            }
        }
        prefix.truncate(matched);
        if prefix.is_empty() {
            return None;
        }
    }
    let out: PathBuf = prefix.into_iter().collect();
    (!out.as_os_str().is_empty()).then_some(out)
}

/// Limpa filtro de texto e filtro de extensão da aba e restaura a listagem normal.
fn clear_tab_filters(tab: &mut TabState) -> bool {
    if tab.filter_query.is_empty() && tab.extension_filter.is_none() {
        return false;
    }
    tab.filter_query.clear();
    tab.extension_filter = None;
    apply_tab_filter(tab);
    true
}

/// Calcula a largura da barra lateral durante o arraste respeitando o limite mínimo, máximo e largura da janela.
fn compute_dragged_sidebar_width(
    initial_w: f32,
    start_x: f32,
    pos_x: f32,
    window_width: f32,
) -> f32 {
    let min_w = views::sidebar::SIDEBAR_WIDTH_MIN;
    let max_w = if window_width.is_finite() && window_width > min_w + 280.0 {
        (window_width - 280.0).min(views::sidebar::SIDEBAR_WIDTH_MAX)
    } else {
        views::sidebar::SIDEBAR_WIDTH_MAX
    };
    views::sidebar::clamp_sidebar_width(initial_w + (pos_x - start_x)).clamp(min_w, max_w)
}

/// Calcula a largura do painel Inspetor durante o arraste da borda esquerda, respeitando limites e largura da janela.
fn compute_dragged_inspector_width(
    initial_w: f32,
    start_x: f32,
    pos_x: f32,
    window_width: f32,
) -> f32 {
    views::inspector::clamp_inspector_width(initial_w + (start_x - pos_x), window_width)
}

fn load_canvas_wallpaper_task(path: PathBuf) -> Task<Message> {
    let target = path.clone();
    Task::perform(
        async move {
            let rgba =
                fm_preview::generate_thumbnail(&target, 1920, CancellationToken::new()).await;
            let handle =
                rgba.map(|r| image::Handle::from_rgba(r.width, r.height, r.pixels.clone()));
            (Some(target), handle)
        },
        |(p, h)| Message::CanvasWallpaperLoaded(p, h),
    )
}

pub(crate) fn resolve_open_in_new_tab_targets(
    clicked_path: &std::path::Path,
    clicked_is_dir: bool,
    visible_entries: &[FileEntry],
    selected_ids: &HashSet<EntryId>,
) -> Vec<PathBuf> {
    let clicked_is_selected = visible_entries
        .iter()
        .any(|e| e.path == clicked_path && selected_ids.contains(&e.id));

    if clicked_is_selected {
        let selected_dirs: Vec<PathBuf> = visible_entries
            .iter()
            .filter(|e| selected_ids.contains(&e.id) && e.kind.is_dir_like())
            .map(|e| e.path.clone())
            .collect();
        if !selected_dirs.is_empty() {
            return selected_dirs;
        }
    }

    if clicked_is_dir {
        vec![clicked_path.to_path_buf()]
    } else {
        Vec::new()
    }
}

/// Aplica a transição de estado ao fechar um painel no modo dividido.
/// Retorna `(cancelled_tab_id, promoted_scroll_y)` quando um split estava ativo.
fn close_split_pane_state(
    pane: SplitPane,
    tabs: &mut Vec<TabState>,
    active_tab: &mut TabId,
    split_view: &mut Option<SplitViewState>,
    canvas_scroll_y: &mut f32,
) -> Option<(TabId, Option<f32>)> {
    let split = split_view.take()?;
    match pane {
        SplitPane::Right => Some((split.right_tab.id, None)),
        SplitPane::Left => {
            let old_left_id = *active_tab;
            let promoted_id = split.right_tab.id;
            if let Some(slot) = tabs.iter_mut().find(|t| t.id == old_left_id) {
                *slot = split.right_tab;
            } else {
                tabs.push(split.right_tab);
            }
            *active_tab = promoted_id;
            *canvas_scroll_y = split.right_scroll_y;
            Some((old_left_id, Some(split.right_scroll_y)))
        }
    }
}

fn find_tab_mut_parts<'a>(
    tabs: &'a mut [TabState],
    split_view: &'a mut Option<SplitViewState>,
    id: TabId,
) -> Option<&'a mut TabState> {
    if let Some(split) = split_view
        && split.right_tab.id == id
    {
        return Some(&mut split.right_tab);
    }
    tabs.iter_mut().find(|t| t.id == id)
}

pub(crate) fn compute_split_ratio(
    initial_ratio: f32,
    start_x: f32,
    pos_x: f32,
    available_width: f32,
) -> f32 {
    if available_width <= 1.0 {
        return initial_ratio.clamp(0.25, 0.75);
    }
    let delta = (pos_x - start_x) / available_width;
    (initial_ratio + delta).clamp(0.25, 0.75)
}

pub(crate) fn collect_drag_paths(
    clicked_index: usize,
    visible_entries: &[FileEntry],
    selected_ids: &HashSet<EntryId>,
) -> Option<(Vec<PathBuf>, String)> {
    let clicked = visible_entries.get(clicked_index)?;
    let paths: Vec<PathBuf> = if selected_ids.contains(&clicked.id) {
        visible_entries
            .iter()
            .filter(|e| selected_ids.contains(&e.id) && !fm_core::is_virtual_trash_path(&e.path))
            .map(|e| e.path.clone())
            .collect()
    } else {
        vec![clicked.path.clone()]
    };
    if paths.is_empty() {
        return None;
    }
    Some((paths, clicked.name.to_string()))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_internal_drop_destination(
    drag: &InternalEntryDrag,
    hover_tab: Option<&PathBuf>,
    hover_sidebar: Option<&PathBuf>,
    hover_folder: Option<&(SplitPane, PathBuf)>,
    hover_pane: Option<SplitPane>,
    left_dir: Option<&std::path::Path>,
    right_dir: Option<&std::path::Path>,
    mode: CopyMode,
) -> Option<PathBuf> {
    let dest = if let Some(tab_path) = hover_tab {
        tab_path.clone()
    } else if let Some(sidebar_path) = hover_sidebar {
        sidebar_path.clone()
    } else if let Some((_, folder_path)) = hover_folder {
        folder_path.clone()
    } else {
        match hover_pane? {
            SplitPane::Left => left_dir?.to_path_buf(),
            SplitPane::Right => right_dir?.to_path_buf(),
        }
    };

    if fm_core::is_virtual_readonly_dir(&dest)
        || fm_core::is_virtual_trash_path(&dest)
        || fm_fs::archive::split_archive_path(&dest).is_some()
    {
        return None;
    }

    // Itens internos de um arquivo compactado só podem ser extraídos para diretórios locais reais.
    let from_archive = drag
        .paths
        .iter()
        .any(|p| fm_fs::archive::is_inside_archive_path(p));
    if from_archive
        && (fm_core::is_virtual_telegram_path(&dest) || fm_core::is_virtual_p2p_path(&dest))
    {
        return None;
    }

    // Impede soltar uma pasta dentro de si mesma ou de um subdiretório descendente.
    if drag
        .paths
        .iter()
        .any(|src| dest == *src || dest.starts_with(src))
    {
        return None;
    }

    // Soltar na exata pasta onde todos os itens já estão é sempre no-op (tanto Mover quanto
    // Copiar com Ctrl), evitando duplicação acidental ao fazer seleção múltipla com Ctrl+Clique.
    // Duplicação na mesma pasta continua disponível explicitamente via Ctrl+C / Ctrl+V;
    // Ctrl+Arrastar para subpasta, outra aba, barra lateral ou outro painel continua copiando.
    let _ = mode;
    if drag
        .paths
        .iter()
        .all(|src| src.parent() == Some(dest.as_path()))
    {
        return None;
    }

    Some(dest)
}

fn text_input_id_for_target(target: &TextInputTarget) -> Id {
    match target {
        TextInputTarget::DialogInput => dialog_input_id(),
        TextInputTarget::PropertiesName(win_id) => properties_name_input_id(*win_id),
        TextInputTarget::SearchBar => search_input_id(),
        TextInputTarget::DeepSearchInput => deep_search_input_id(),
        TextInputTarget::DeepSearchContentInput => deep_search_content_input_id(),
        TextInputTarget::CommandPaletteInput => command_palette_input_id(),
        TextInputTarget::QuickJumpInput => quick_jump_input_id(),
        TextInputTarget::NoteTagInput => note_tag_input_id(),
        TextInputTarget::PathDraft => path_input_id(),
        TextInputTarget::VaultUnlockInput(_) => vault_unlock_input_id(),
        TextInputTarget::VaultModalName => Id::new("vault-modal-name"),
        TextInputTarget::VaultModalCurrentPw => Id::new("vault-modal-current-pw"),
        TextInputTarget::VaultModalPw => Id::new("vault-modal-pw"),
        TextInputTarget::VaultModalConfirmPw => Id::new("vault-modal-confirm-pw"),
    }
}

pub(crate) fn extract_text_input_copy(
    text: &str,
    selection: Option<(usize, usize)>,
) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return None;
    }
    if let Some((start, end)) = selection {
        let s = start.min(chars.len());
        let e = end.min(chars.len());
        if s < e {
            return Some(chars[s..e].iter().collect());
        }
    }
    Some(text.to_owned())
}

pub(crate) fn apply_text_input_cut(
    text: &str,
    selection: Option<(usize, usize)>,
) -> Option<(String, String, usize)> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let (start, end) = match selection {
        Some((s, e)) if s < e => (s.min(chars.len()), e.min(chars.len())),
        _ => (0, chars.len()),
    };
    if start >= end {
        return None;
    }
    let cut: String = chars[start..end].iter().collect();
    let mut remaining = String::with_capacity(text.len().saturating_sub(cut.len()));
    for &c in &chars[..start] {
        remaining.push(c);
    }
    for &c in &chars[end..] {
        remaining.push(c);
    }
    Some((cut, remaining, start))
}

pub(crate) fn apply_text_input_paste(
    text: &str,
    selection: Option<(usize, usize)>,
    cursor_index: usize,
    pasted: &str,
) -> (String, usize) {
    let sanitized: String = pasted.chars().filter(|&c| c != '\r' && c != '\n').collect();
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = match selection {
        Some((s, e)) if s < e => (s.min(chars.len()), e.min(chars.len())),
        _ => {
            let pos = cursor_index.min(chars.len());
            (pos, pos)
        }
    };
    let pasted_len = sanitized.chars().count();
    let mut out = String::with_capacity(text.len() + sanitized.len());
    for &c in &chars[..start] {
        out.push(c);
    }
    out.push_str(&sanitized);
    for &c in &chars[end..] {
        out.push(c);
    }
    (out, start + pasted_len)
}

/// Valida nome de criação/renomeação e detecta colisão imediata com pasta ou arquivo no diretório ativo.
fn validate_dialog_item_name(
    tab: Option<&TabState>,
    raw_name: &str,
    ignore_path: Option<&std::path::Path>,
    strings: Strings,
) -> Result<String, String> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." || trimmed.contains(['/', '\\']) {
        return Err(strings.invalid_name.to_owned());
    }
    if let Some(tab) = tab {
        let is_vault = fm_core::resolve_vault_subpath(&tab.current_path).is_some();
        let conflict = tab.raw_entries.iter().find(|entry| {
            if ignore_path.is_some_and(|p| p == entry.path.as_path()) {
                return false;
            }
            if cfg!(windows) && !is_vault {
                entry.name.eq_ignore_ascii_case(trimmed)
            } else {
                entry.name.as_str() == trimmed
            }
        });
        if let Some(existing) = conflict {
            return Err(
                strings.format_name_exists_error(trimmed, Some(existing.kind.is_dir_like()))
            );
        }
    }
    Ok(trimmed.to_owned())
}

/// Formata erro de VFS de forma concisa para exibição em modais e no rodapé da janela.
fn format_fs_error_for_ui(err: &FsError, strings: Strings) -> String {
    let extract_name = |path: &std::path::Path| {
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| path.to_string_lossy().into_owned())
    };
    match err {
        FsError::AlreadyExists {
            path,
            existing_is_dir,
        } => strings.format_name_exists_error(&extract_name(path), *existing_is_dir),
        FsError::VaultProtected { path, locked } => {
            strings.format_vault_protected_error(&extract_name(path), *locked)
        }
        _ => err.to_string(),
    }
}

fn is_user_interaction_telegram_msg(msg: &TelegramDriveMsg) -> bool {
    !matches!(
        msg,
        TelegramDriveMsg::EnsureBootstrapped
            | TelegramDriveMsg::BootstrapFinished(_)
            | TelegramDriveMsg::CredentialsSaved(_)
            | TelegramDriveMsg::CredentialsCleared(_)
            | TelegramDriveMsg::QrPollTick(_)
            | TelegramDriveMsg::QrPollFinished { .. }
            | TelegramDriveMsg::PhoneCodeSent(_)
            | TelegramDriveMsg::PhoneCodeSubmitted(_)
            | TelegramDriveMsg::PasswordSubmitted(_)
            | TelegramDriveMsg::SignedOut(_)
            | TelegramDriveMsg::CatalogRefreshed { .. }
            | TelegramDriveMsg::CatalogUpdated(_)
            | TelegramDriveMsg::ProxyConfigLoaded(_)
            | TelegramDriveMsg::ProxyConfigSaved(_)
            | TelegramDriveMsg::ProgressPollTick(_)
            | TelegramDriveMsg::RemoteSyncTick(_)
            | TelegramDriveMsg::RemoteSyncFinished { .. }
            | TelegramDriveMsg::LocalFilesPicked(_)
            | TelegramDriveMsg::UploadFinished { .. }
            | TelegramDriveMsg::EntryDownloaded { .. }
            | TelegramDriveMsg::E2eeUnlocked(_)
            | TelegramDriveMsg::E2eeLocked
            | TelegramDriveMsg::BackupFoldersLoaded(_)
            | TelegramDriveMsg::BackupFolderPicked(_)
            | TelegramDriveMsg::BackupPollTick(_)
            | TelegramDriveMsg::BackupFinished(_)
            | TelegramDriveMsg::BackupWatchTick(_)
            | TelegramDriveMsg::BackupWatchChecked { .. }
            | TelegramDriveMsg::EntryVersionsLoaded { .. }
            | TelegramDriveMsg::ThumbnailLoaded { .. }
            | TelegramDriveMsg::ContentScrolled(_)
    )
}

fn is_path_strictly_inside_vault_roots(
    path: &std::path::Path,
    summaries: &[UnlockedVaultSummary],
) -> bool {
    summaries
        .iter()
        .any(|s| path.starts_with(&s.root) && path != s.root)
}

#[cfg(test)]
mod tests {
    use super::{
        compute_dragged_sidebar_width, fit_window_size_to_monitor, pdf_wheel_zoom_delta,
        percent_decode_uri_path, resolve_cli_initial_dir, wheel_zoom_delta,
    };
    use iced::Size;
    use iced::mouse::ScrollDelta;
    use std::ffi::OsStr;

    #[test]
    fn resolves_cli_directory_and_file_uri() {
        let tmp = std::env::temp_dir();
        assert_eq!(resolve_cli_initial_dir(tmp.as_os_str()), Some(tmp.clone()));
        assert_eq!(
            percent_decode_uri_path("/tmp/My%20Folder"),
            "/tmp/My Folder"
        );
        assert!(resolve_cli_initial_dir(OsStr::new("/nonexistent_vagnarok_dir_xyz")).is_none());
    }

    #[test]
    fn fits_window_size_to_common_monitors() {
        let hd = fit_window_size_to_monitor(Size::new(1366.0, 768.0));
        assert!(hd.width <= 1342.0 && hd.width >= 1100.0);
        assert!(hd.height <= 672.0 && hd.height >= 500.0);

        let fhd = fit_window_size_to_monitor(Size::new(1920.0, 1080.0));
        assert_eq!(fhd, Size::new(1320.0, 860.0));
    }

    #[test]
    fn wheel_zoom_delta_maps_lines_and_pixels() {
        assert_eq!(
            wheel_zoom_delta(ScrollDelta::Lines { x: 0.0, y: 1.0 }),
            16.0
        );
        assert_eq!(
            wheel_zoom_delta(ScrollDelta::Lines { x: 0.0, y: -1.0 }),
            -16.0
        );
        assert_eq!(
            wheel_zoom_delta(ScrollDelta::Pixels { x: 0.0, y: 40.0 }),
            10.0
        );
        assert_eq!(
            wheel_zoom_delta(ScrollDelta::Pixels { x: 12.0, y: 0.0 }),
            0.0
        );
    }

    #[test]
    fn pdf_wheel_zoom_delta_maps_lines_and_pixels() {
        assert!((pdf_wheel_zoom_delta(ScrollDelta::Lines { x: 0.0, y: 1.0 }) - 0.15).abs() < 1e-6);
        assert!((pdf_wheel_zoom_delta(ScrollDelta::Lines { x: 0.0, y: -1.0 }) + 0.15).abs() < 1e-6);
        assert!((pdf_wheel_zoom_delta(ScrollDelta::Lines { x: 0.0, y: 3.0 }) - 0.25).abs() < 1e-6);
        assert!(
            (pdf_wheel_zoom_delta(ScrollDelta::Pixels { x: 0.0, y: 40.0 }) - 0.10).abs() < 1e-6
        );
        assert_eq!(
            pdf_wheel_zoom_delta(ScrollDelta::Pixels { x: 12.0, y: 0.0 }),
            0.0
        );
    }

    #[test]
    fn sidebar_resize_supports_dragging_right_and_left() {
        assert_eq!(
            compute_dragged_sidebar_width(350.0, 355.0, 435.0, 1280.0),
            430.0
        );
        assert_eq!(
            compute_dragged_sidebar_width(350.0, 355.0, 275.0, 1280.0),
            270.0
        );
        assert_eq!(
            compute_dragged_sidebar_width(350.0, 355.0, 900.0, 1280.0),
            super::views::sidebar::SIDEBAR_WIDTH_MAX
        );
        assert_eq!(
            compute_dragged_sidebar_width(350.0, 355.0, 700.0, 720.0),
            440.0
        );
    }

    #[test]
    fn inspector_resize_drags_from_left_edge_and_adapts_to_small_window() {
        // Arrastar para a esquerda (pos_x < start_x) aumenta o Inspetor.
        assert_eq!(
            super::compute_dragged_inspector_width(280.0, 1000.0, 920.0, 1280.0),
            360.0
        );
        // Arrastar para a direita (pos_x > start_x) diminui o Inspetor até o mínimo.
        assert_eq!(
            super::compute_dragged_inspector_width(280.0, 1000.0, 1100.0, 1280.0),
            super::views::inspector::INSPECTOR_WIDTH_MIN
        );
        // Janela pequena limita automaticamente a largura do Inspetor.
        assert_eq!(
            super::views::inspector::clamp_inspector_width(420.0, 640.0),
            640.0 * 0.42
        );
        // Janela muito estreita mantém espaço para o canvas.
        assert_eq!(
            super::views::inspector::clamp_inspector_width(280.0, 500.0),
            180.0
        );
    }

    #[test]
    fn custom_open_with_command_builds_association_and_quotes_paths() {
        let assoc = super::custom_association_from_command(r#""/opt/My App/player" --fs"#)
            .expect("valid custom command");
        assert_eq!(assoc.display_name, "player");
        assert_eq!(assoc.icon_hint.as_deref(), Some("/opt/My App/player"));
        assert_eq!(
            super::quote_exec_path_if_needed(std::path::Path::new("/usr/bin/mpv")),
            "/usr/bin/mpv"
        );
        assert_eq!(
            super::quote_exec_path_if_needed(std::path::Path::new("/opt/My App/bin")),
            "\"/opt/My App/bin\""
        );
    }

    #[test]
    fn properties_modal_resize_and_drag_clamp_within_viewport() {
        let win = Size::new(1000.0, 700.0);
        assert_eq!(
            super::compute_dragged_properties_modal_size(
                120.0,
                70.0,
                760.0,
                560.0,
                iced::Point::new(880.0, 630.0),
                iced::Point::new(920.0, 650.0),
                win,
            ),
            (800.0, 580.0)
        );
        assert_eq!(
            super::compute_dragged_properties_modal_size(
                120.0,
                70.0,
                760.0,
                560.0,
                iced::Point::new(880.0, 630.0),
                iced::Point::new(500.0, 300.0),
                win,
            ),
            (super::PROPERTIES_MIN_W, super::PROPERTIES_MIN_H)
        );
        assert_eq!(
            super::clamp_properties_modal_pos(-20.0, 500.0, 760.0, 560.0, win),
            (8.0, 132.0)
        );
    }

    #[test]
    fn quicklook_carousel_wraps_around_at_both_ends() {
        assert_eq!(super::carousel_step_index(0, 0, 1), None);
        assert_eq!(super::carousel_step_index(0, 1, 1), None);
        assert_eq!(super::carousel_step_index(2, 3, 1), Some(0));
        assert_eq!(super::carousel_step_index(0, 3, -1), Some(2));
        assert_eq!(super::carousel_step_index(1, 3, 1), Some(2));
        assert_eq!(super::carousel_step_index(1, 3, -1), Some(0));
    }

    #[test]
    fn normalize_editor_text_preserves_crlf_and_trailing_newline() {
        let content_no_nl: iced::widget::text_editor::Content<iced::Renderer> =
            iced::widget::text_editor::Content::with_text("linha1\nlinha2");
        assert_eq!(
            super::normalize_editor_text_for_save(&content_no_nl.text(), false, false),
            "linha1\nlinha2"
        );

        let content_with_nl: iced::widget::text_editor::Content<iced::Renderer> =
            iced::widget::text_editor::Content::with_text("linha1\nlinha2\n");
        assert_eq!(
            super::normalize_editor_text_for_save(&content_with_nl.text(), true, true),
            "linha1\r\nlinha2\r\n"
        );
    }

    #[test]
    fn active_delete_state_respects_anti_flicker_and_elapsed_formatting() {
        let fresh = super::ActiveDeleteState {
            progress: fm_core::DeleteProgress {
                job_id: 1,
                phase: fm_core::DeletePhase::DeletingPermanent,
                target_label: compact_str::CompactString::new("PastaGrande"),
                target_count: 1,
                items_done: 0,
                items_total: None,
                current_item: compact_str::CompactString::default(),
                cancellable: true,
                state: fm_core::JobState::Running,
            },
            targets: vec![std::path::PathBuf::from("/tmp/PastaGrande")],
            permanent: true,
            in_vault: false,
            started_at: std::time::Instant::now(),
            anim_phase: 0.0,
            cancelling: false,
        };
        assert!(!fresh.should_display());
        assert_eq!(fresh.elapsed_label(), "0s");

        let mut progressed = fresh.clone();
        progressed.progress.items_done = 25;
        assert!(progressed.should_display());
    }

    #[test]
    fn quicklook_window_size_and_pos_clamp_cleanly_within_viewport() {
        let win = Size::new(1000.0, 700.0);
        let (w, h) = crate::bulk_rename::clamp_modal_size(
            180.0,
            120.0,
            super::QUICKLOOK_MIN_W,
            super::QUICKLOOK_MIN_H,
            win,
        );
        assert_eq!((w, h), (super::QUICKLOOK_MIN_W, super::QUICKLOOK_MIN_H));

        let (x, y) = crate::bulk_rename::clamp_modal_pos(900.0, 650.0, w, h, win);
        assert!(x + w <= win.width);
        assert!(y + h <= win.height);
    }

    #[test]
    fn match_transferred_entries_finds_exact_and_auto_renamed_targets() {
        let mk = |name: &str| fm_core::FileEntry {
            id: fm_core::compute_entry_id(std::path::Path::new(&format!("/dst/{name}"))),
            name: compact_str::CompactString::new(name),
            path: std::path::PathBuf::from(format!("/dst/{name}")),
            kind: fm_core::EntryKind::File,
            size_bytes: 10,
            modified_at: None,
            created_at: None,
            permissions: fm_core::PermissionsMeta::PosixMode(0o644),
            extension: std::path::Path::new(name)
                .extension()
                .map(|e| compact_str::CompactString::new(e.to_string_lossy())),
            is_hidden: false,
            is_vault: false,
            child_count: None,
            mime_badge: None,
        };
        let visible = vec![mk("aaa.txt"), mk("foto (1).png"), mk("zzz.pdf")];
        let expected = vec![
            std::path::PathBuf::from("/dst/zzz.pdf"),
            std::path::PathBuf::from("/dst/foto.png"),
        ];
        let matched = super::match_transferred_entries(&visible, &expected);
        assert_eq!(matched, vec![2, 1]);
    }

    #[test]
    fn undo_stack_caps_history_and_preserves_lifo_order() {
        let mut stack = Vec::new();
        for idx in 0..(super::MAX_UNDO_HISTORY + 5) {
            super::push_undo_entry(
                &mut stack,
                super::UndoAction::Trash {
                    paths: vec![std::path::PathBuf::from(format!("/tmp/item_{idx}"))],
                },
            );
        }
        assert_eq!(stack.len(), super::MAX_UNDO_HISTORY);
        assert_eq!(
            stack.pop(),
            Some(super::UndoAction::Trash {
                paths: vec![std::path::PathBuf::from(format!(
                    "/tmp/item_{}",
                    super::MAX_UNDO_HISTORY + 4
                ))]
            })
        );
        assert_eq!(
            stack.first(),
            Some(&super::UndoAction::Trash {
                paths: vec![std::path::PathBuf::from("/tmp/item_5")]
            })
        );
    }

    #[test]
    fn common_parent_dir_handles_same_dir_and_nested_selection() {
        let same = vec![
            std::path::PathBuf::from("/home/user/Dantes"),
            std::path::PathBuf::from("/home/user/Videos"),
            std::path::PathBuf::from("/home/user/bug.mp4"),
        ];
        assert_eq!(
            super::common_parent_dir(&same),
            Some(std::path::PathBuf::from("/home/user"))
        );

        let nested = vec![
            std::path::PathBuf::from("/home/user/projects/a/file1.rs"),
            std::path::PathBuf::from("/home/user/projects/b/sub/file2.rs"),
        ];
        assert_eq!(
            super::common_parent_dir(&nested),
            Some(std::path::PathBuf::from("/home/user/projects"))
        );
    }

    #[test]
    fn clear_tab_filters_resets_extension_and_query_and_restores_directories() {
        use fm_core::{EntryId, EntryKind, FileEntry, PermissionsMeta, TabId, TabState};
        use std::path::PathBuf;

        let mut tab = TabState::new(TabId(1), PathBuf::from("/tmp"));
        tab.raw_entries = vec![
            FileEntry {
                id: EntryId(1),
                name: "Projetos".into(),
                path: PathBuf::from("/tmp/Projetos"),
                kind: EntryKind::Directory,
                size_bytes: 0,
                modified_at: None,
                created_at: None,
                permissions: PermissionsMeta::PosixMode(0o755),
                is_hidden: false,
                is_vault: false,
                extension: None,
                mime_badge: None,
                child_count: Some(3),
            },
            FileEntry {
                id: EntryId(2),
                name: "backup.zip".into(),
                path: PathBuf::from("/tmp/backup.zip"),
                kind: EntryKind::File,
                size_bytes: 1024,
                modified_at: None,
                created_at: None,
                permissions: PermissionsMeta::PosixMode(0o644),
                is_hidden: false,
                is_vault: false,
                extension: Some("zip".into()),
                mime_badge: None,
                child_count: None,
            },
            FileEntry {
                id: EntryId(3),
                name: "notas.txt".into(),
                path: PathBuf::from("/tmp/notas.txt"),
                kind: EntryKind::File,
                size_bytes: 64,
                modified_at: None,
                created_at: None,
                permissions: PermissionsMeta::PosixMode(0o644),
                is_hidden: false,
                is_vault: false,
                extension: Some("txt".into()),
                mime_badge: None,
                child_count: None,
            },
        ];

        tab.extension_filter = Some("zip".into());
        tab.filter_query = "back".to_owned();
        super::apply_tab_filter(&mut tab);
        assert_eq!(tab.visible_entries.len(), 1);
        assert_eq!(tab.visible_entries[0].name.as_str(), "backup.zip");

        assert!(super::clear_tab_filters(&mut tab));
        assert!(tab.extension_filter.is_none());
        assert!(tab.filter_query.is_empty());
        assert_eq!(tab.visible_entries.len(), 3);
        assert!(!super::clear_tab_filters(&mut tab));
    }

    #[test]
    fn parses_system_clipboard_uris_gnome_format_and_absolute_paths() {
        let gnome_copy = "copy\nfile:///home/user/FilmCraft%20Previews\nfile:///home/user/doc.txt";
        let (mode, paths) =
            super::parse_clipboard_transfer_text(gnome_copy).expect("gnome copy parses");
        assert_eq!(mode, fm_core::CopyMode::Copy);
        assert_eq!(
            paths,
            vec![
                std::path::PathBuf::from("/home/user/FilmCraft Previews"),
                std::path::PathBuf::from("/home/user/doc.txt"),
            ]
        );

        let gnome_cut = "cut\nfile:///tmp/pasta";
        let (mode_cut, paths_cut) =
            super::parse_clipboard_transfer_text(gnome_cut).expect("gnome cut parses");
        assert_eq!(mode_cut, fm_core::CopyMode::Move);
        assert_eq!(paths_cut, vec![std::path::PathBuf::from("/tmp/pasta")]);

        assert!(super::parse_clipboard_transfer_text("apenas texto solto").is_none());
    }

    #[test]
    fn resolves_open_in_new_tab_targets_for_single_and_multi_selection() {
        use fm_core::{EntryId, EntryKind, FileEntry, PermissionsMeta};
        use std::collections::HashSet;
        use std::path::{Path, PathBuf};

        let make_entry = |id: u64, name: &str, kind: EntryKind| FileEntry {
            id: EntryId(id),
            name: name.into(),
            path: PathBuf::from(format!("/tmp/{name}")),
            kind,
            size_bytes: 0,
            modified_at: None,
            created_at: None,
            permissions: PermissionsMeta::PosixMode(0o755),
            is_hidden: false,
            is_vault: false,
            extension: None,
            mime_badge: None,
            child_count: None,
        };

        let entries = vec![
            make_entry(1, "Alpha", EntryKind::Directory),
            make_entry(2, "Beta", EntryKind::Directory),
            make_entry(
                3,
                "LinkDir",
                EntryKind::Symlink {
                    target_is_dir: true,
                },
            ),
            make_entry(4, "notes.txt", EntryKind::File),
        ];

        // Multiple folders selected -> returns all selected folders in visible order
        let sel_dirs: HashSet<EntryId> = [EntryId(1), EntryId(2), EntryId(3)].into_iter().collect();
        assert_eq!(
            super::resolve_open_in_new_tab_targets(
                Path::new("/tmp/Beta"),
                true,
                &entries,
                &sel_dirs,
            ),
            vec![
                PathBuf::from("/tmp/Alpha"),
                PathBuf::from("/tmp/Beta"),
                PathBuf::from("/tmp/LinkDir"),
            ]
        );

        // Mixed selection (folders + file) -> returns only the selected folders, even if right-clicked on the file
        let sel_mixed: HashSet<EntryId> = [EntryId(1), EntryId(4)].into_iter().collect();
        assert_eq!(
            super::resolve_open_in_new_tab_targets(
                Path::new("/tmp/notes.txt"),
                false,
                &entries,
                &sel_mixed,
            ),
            vec![PathBuf::from("/tmp/Alpha")]
        );

        // Unselected folder clicked -> falls back to just the clicked folder
        let sel_other: HashSet<EntryId> = [EntryId(1)].into_iter().collect();
        assert_eq!(
            super::resolve_open_in_new_tab_targets(
                Path::new("/tmp/Beta"),
                true,
                &entries,
                &sel_other,
            ),
            vec![PathBuf::from("/tmp/Beta")]
        );

        // Single file selected -> returns empty
        let sel_file: HashSet<EntryId> = [EntryId(4)].into_iter().collect();
        assert!(
            super::resolve_open_in_new_tab_targets(
                Path::new("/tmp/notes.txt"),
                false,
                &entries,
                &sel_file,
            )
            .is_empty()
        );
    }

    #[test]
    fn split_ratio_clamps_within_bounds_and_drop_destination_validates_safety() {
        use fm_core::CopyMode;
        use std::path::{Path, PathBuf};

        assert!((super::compute_split_ratio(0.5, 500.0, 600.0, 1000.0) - 0.6).abs() < 1e-4);
        assert!((super::compute_split_ratio(0.5, 500.0, 1200.0, 1000.0) - 0.75).abs() < 1e-4);
        assert!((super::compute_split_ratio(0.5, 500.0, 0.0, 1000.0) - 0.25).abs() < 1e-4);

        let drag = super::InternalEntryDrag {
            paths: vec![PathBuf::from("/tmp/left/docs")],
            primary_label: "docs".into(),
        };

        // Arrastar do painel esquerdo para o painel direito (diretório diferente) -> válido
        assert_eq!(
            super::resolve_internal_drop_destination(
                &drag,
                None,
                None,
                None,
                Some(super::SplitPane::Right),
                Some(Path::new("/tmp/left")),
                Some(Path::new("/tmp/right")),
                CopyMode::Move,
            ),
            Some(PathBuf::from("/tmp/right"))
        );

        // Arrastar para outra aba aberta (Mover padrão ou Ctrl+Copiar) -> resolve para o diretório da aba
        let other_tab_dir = PathBuf::from("/tmp/other_tab");
        assert_eq!(
            super::resolve_internal_drop_destination(
                &drag,
                Some(&other_tab_dir),
                None,
                None,
                None,
                Some(Path::new("/tmp/left")),
                None,
                CopyMode::Move,
            ),
            Some(other_tab_dir.clone())
        );
        assert_eq!(
            super::resolve_internal_drop_destination(
                &drag,
                Some(&other_tab_dir),
                None,
                None,
                None,
                Some(Path::new("/tmp/left")),
                None,
                CopyMode::Copy,
            ),
            Some(other_tab_dir)
        );

        // Mover para o mesmo diretório -> no-op (None)
        assert_eq!(
            super::resolve_internal_drop_destination(
                &drag,
                None,
                None,
                None,
                Some(super::SplitPane::Left),
                Some(Path::new("/tmp/left")),
                Some(Path::new("/tmp/right")),
                CopyMode::Move,
            ),
            None
        );

        // Soltar (mesmo com Ctrl pressionado) no mesmo diretório pai -> no-op (evita cópia acidental em Ctrl+Clique)
        assert_eq!(
            super::resolve_internal_drop_destination(
                &drag,
                None,
                None,
                None,
                Some(super::SplitPane::Left),
                Some(Path::new("/tmp/left")),
                Some(Path::new("/tmp/right")),
                CopyMode::Copy,
            ),
            None
        );

        // Ctrl+Arrastar para uma subpasta do mesmo diretório -> permitido (cópia explícita)
        let same_dir_subfolder = (super::SplitPane::Left, PathBuf::from("/tmp/left/destino"));
        assert_eq!(
            super::resolve_internal_drop_destination(
                &drag,
                None,
                None,
                Some(&same_dir_subfolder),
                Some(super::SplitPane::Left),
                Some(Path::new("/tmp/left")),
                Some(Path::new("/tmp/right")),
                CopyMode::Copy,
            ),
            Some(PathBuf::from("/tmp/left/destino"))
        );

        // Impede soltar pasta dentro dela mesma ou de um subdiretório descendente
        let self_folder = (super::SplitPane::Left, PathBuf::from("/tmp/left/docs"));
        assert_eq!(
            super::resolve_internal_drop_destination(
                &drag,
                None,
                None,
                Some(&self_folder),
                Some(super::SplitPane::Left),
                Some(Path::new("/tmp/left")),
                Some(Path::new("/tmp/right")),
                CopyMode::Copy,
            ),
            None
        );
        let child_folder = (
            super::SplitPane::Right,
            PathBuf::from("/tmp/left/docs/nested"),
        );
        assert_eq!(
            super::resolve_internal_drop_destination(
                &drag,
                None,
                None,
                Some(&child_folder),
                Some(super::SplitPane::Right),
                Some(Path::new("/tmp/left")),
                Some(Path::new("/tmp/right")),
                CopyMode::Move,
            ),
            None
        );

        // Soltar sobre uma subpasta válida no painel direito -> resolve para a subpasta
        let target_folder = (super::SplitPane::Right, PathBuf::from("/tmp/right/inbox"));
        assert_eq!(
            super::resolve_internal_drop_destination(
                &drag,
                None,
                None,
                Some(&target_folder),
                Some(super::SplitPane::Right),
                Some(Path::new("/tmp/left")),
                Some(Path::new("/tmp/right")),
                CopyMode::Move,
            ),
            Some(PathBuf::from("/tmp/right/inbox"))
        );

        // Arrastar item de dentro de arquivo compactado aberto sobre qualquer destino do Acesso Rápido
        let test_dir = std::env::temp_dir().join(format!(
            "vagnarok_fm_archive_drop_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&test_dir);
        let archive_file = test_dir.join("pacote.zip");
        let other_archive = test_dir.join("outro.zip");
        std::fs::write(&archive_file, b"").expect("criar placeholder pacote.zip");
        std::fs::write(&other_archive, b"").expect("criar placeholder outro.zip");

        let archive_drag = super::InternalEntryDrag {
            paths: vec![archive_file.join("fotos/praia.png")],
            primary_label: "praia.png".into(),
        };
        let quick_downloads = PathBuf::from("/home/user/Downloads");
        assert_eq!(
            super::resolve_internal_drop_destination(
                &archive_drag,
                None,
                Some(&quick_downloads),
                Some(&target_folder),
                Some(super::SplitPane::Right),
                Some(archive_file.as_path()),
                Some(Path::new("/tmp/right")),
                CopyMode::Copy,
            ),
            Some(quick_downloads)
        );

        // Rejeita soltar item de compactado sobre caminhos virtuais somente leitura (recent:// / trash:// / telegram://) ou outro compactado
        for blocked in [
            PathBuf::from(fm_core::VIRTUAL_RECENT_PATH),
            PathBuf::from(fm_core::VIRTUAL_TRASH_PATH),
            PathBuf::from(fm_core::VIRTUAL_TELEGRAM_DRIVE_PATH),
            other_archive.clone(),
            other_archive.join("sub"),
        ] {
            assert_eq!(
                super::resolve_internal_drop_destination(
                    &archive_drag,
                    None,
                    Some(&blocked),
                    None,
                    None,
                    Some(archive_file.as_path()),
                    None,
                    CopyMode::Copy,
                ),
                None,
                "destino bloqueado deveria retornar None: {}",
                blocked.display()
            );
        }

        let _ = std::fs::remove_dir_all(&test_dir);
    }

    #[test]
    fn text_input_context_copy_cut_and_paste_preserve_utf8_selection() {
        // Cópia de seleção parcial (sem a extensão) e com acentos UTF-8
        assert_eq!(
            super::extract_text_input_copy("cabello1.jpg", Some((0, 8))),
            Some("cabello1".to_owned())
        );
        assert_eq!(
            super::extract_text_input_copy("ação_final.png", Some((0, 4))),
            Some("ação".to_owned())
        );
        // Sem seleção explícita -> copia o nome completo
        assert_eq!(
            super::extract_text_input_copy("cabello1.jpg", None),
            Some("cabello1.jpg".to_owned())
        );

        // Recortar seleção parcial
        assert_eq!(
            super::apply_text_input_cut("cabello1.jpg", Some((0, 8))),
            Some(("cabello1".to_owned(), ".jpg".to_owned(), 0))
        );

        // Colar substituindo seleção e removendo quebras de linha
        assert_eq!(
            super::apply_text_input_paste("cabello1.jpg", Some((0, 8)), 8, "foto_nova\n"),
            ("foto_nova.jpg".to_owned(), 9)
        );

        // Colar na posição do cursor sem seleção
        assert_eq!(
            super::apply_text_input_paste("cabello.jpg", None, 7, "_v2"),
            ("cabello_v2.jpg".to_owned(), 10)
        );
    }

    #[test]
    fn action_toolbar_horizontal_scroll_maps_wheel_and_trackpad_deltas() {
        // Roda do mouse para baixo -> rola barra para a direita (dx > 0)
        assert_eq!(
            super::resolve_horizontal_scroll_delta(iced::mouse::ScrollDelta::Lines {
                x: 0.0,
                y: -1.0,
            }),
            64.0
        );
        // Roda do mouse para cima -> rola barra para a esquerda (dx < 0)
        assert_eq!(
            super::resolve_horizontal_scroll_delta(iced::mouse::ScrollDelta::Lines {
                x: 0.0,
                y: 1.0,
            }),
            -64.0
        );
        // Scroll horizontal (touchpad/tilt) tem prioridade quando dominante
        assert_eq!(
            super::resolve_horizontal_scroll_delta(iced::mouse::ScrollDelta::Pixels {
                x: -32.0,
                y: 4.0,
            }),
            32.0
        );
        assert_eq!(
            super::resolve_horizontal_scroll_delta(iced::mouse::ScrollDelta::Pixels {
                x: 0.0,
                y: 0.0,
            }),
            0.0
        );
    }

    #[test]
    fn tab_strip_scroll_switches_tabs_for_lines_pixels_and_horizontal_wheel() {
        let mut accum = 0.0_f32;
        assert_eq!(
            super::resolve_tab_scroll_direction(
                iced::mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
                &mut accum
            ),
            Some(true)
        );
        assert_eq!(
            super::resolve_tab_scroll_direction(
                iced::mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 },
                &mut accum
            ),
            Some(false)
        );
        assert_eq!(
            super::resolve_tab_scroll_direction(
                iced::mouse::ScrollDelta::Lines { x: -1.0, y: 0.0 },
                &mut accum
            ),
            Some(false)
        );
        assert_eq!(
            super::resolve_tab_scroll_direction(
                iced::mouse::ScrollDelta::Lines { x: 0.0, y: 0.0 },
                &mut accum
            ),
            None
        );

        // Touchpad em pixels acumula até o limiar antes de alternar e reseta em seguida.
        assert_eq!(
            super::resolve_tab_scroll_direction(
                iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -15.0 },
                &mut accum
            ),
            None
        );
        assert_eq!(
            super::resolve_tab_scroll_direction(
                iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -15.0 },
                &mut accum
            ),
            Some(false)
        );
        assert_eq!(accum, 0.0);
    }

    #[test]
    fn resolves_startup_dir_and_sanitizes_last_visited_paths() {
        let home = std::env::temp_dir();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let existing_dir = home.join(format!("vagnarok_startup_test_{unique}"));
        std::fs::create_dir_all(&existing_dir).expect("create temp dir");
        let missing_dir = home.join(format!("vagnarok_startup_missing_{unique}"));

        // Modo padrão (Home) sempre abre na pasta do usuário, mesmo havendo last_visited.
        assert_eq!(
            super::resolve_startup_dir(
                None,
                fm_core::StartupLocation::Home,
                Some(&existing_dir),
                &home,
            ),
            home
        );

        // Modo LastVisited abre na última pasta salva quando ela existe.
        assert_eq!(
            super::resolve_startup_dir(
                None,
                fm_core::StartupLocation::LastVisited,
                Some(&existing_dir),
                &home,
            ),
            existing_dir
        );

        // Modo LastVisited cai para Home se a pasta salva não existir mais.
        assert_eq!(
            super::resolve_startup_dir(
                None,
                fm_core::StartupLocation::LastVisited,
                Some(&missing_dir),
                &home,
            ),
            home
        );

        // Argumento CLI sempre tem precedência sobre Home e LastVisited.
        assert_eq!(
            super::resolve_startup_dir(
                Some(existing_dir.clone()),
                fm_core::StartupLocation::Home,
                None,
                &home,
            ),
            existing_dir
        );

        // Sanitização ignora caminhos virtuais e preserva diretórios reais.
        assert_eq!(
            super::sanitize_last_visited_dir(std::path::Path::new(fm_core::VIRTUAL_TRASH_PATH)),
            None
        );
        assert_eq!(
            super::sanitize_last_visited_dir(std::path::Path::new(fm_core::VIRTUAL_RECENT_PATH)),
            None
        );
        assert_eq!(
            super::sanitize_last_visited_dir(&existing_dir),
            Some(existing_dir.clone())
        );

        // Modo RestoreSession restaura múltiplas abas válidas, ignora ausentes e preserva split view.
        let cfg = fm_core::AppConfig {
            startup_location: fm_core::StartupLocation::RestoreSession,
            session_tabs: vec![missing_dir.clone(), existing_dir.clone(), home.clone()],
            session_active_tab: 2,
            session_split_right_dir: Some(existing_dir.clone()),
            ..fm_core::AppConfig::default()
        };
        let plan = super::resolve_startup_session(None, &cfg, &home);
        assert_eq!(plan.tabs, vec![existing_dir.clone(), home.clone()]);
        assert_eq!(plan.active_idx, 1);
        assert_eq!(plan.split_right_dir, Some(existing_dir.clone()));

        let _ = std::fs::remove_dir_all(&existing_dir);
    }

    #[test]
    fn host_system_icons_resolve_for_directory_and_generic_file() {
        let cancel = tokio_util::sync::CancellationToken::new();
        for (key, bucket) in [
            (
                fm_core::SystemIconKey::Directory,
                fm_core::SystemIconBucket::Large64,
            ),
            (
                fm_core::SystemIconKey::Directory,
                fm_core::SystemIconBucket::Small24,
            ),
            (
                fm_core::SystemIconKey::GenericFile,
                fm_core::SystemIconBucket::Large64,
            ),
        ] {
            if let Some(payload) = fm_fs::resolve_system_icon(&key, bucket) {
                let rgba = fm_preview::rasterize_system_icon(payload, bucket, &cancel);
                assert!(
                    rgba.is_some(),
                    "falha ao rasterizar ícone do sistema para {key:?} ({bucket:?})"
                );
            }
        }
    }

    #[test]
    fn close_split_pane_promotes_right_pane_when_closing_left_and_keeps_left_when_closing_right() {
        use std::path::PathBuf;

        let left_tab = fm_core::TabState::new(fm_core::TabId(1), PathBuf::from("/tmp/left"));
        let other_tab = fm_core::TabState::new(fm_core::TabId(2), PathBuf::from("/tmp/other"));
        let right_tab = fm_core::TabState::new(fm_core::TabId(3), PathBuf::from("/tmp/right"));

        // 1. Fechar o painel esquerdo promove o painel direito na mesma posição e preserva outras abas.
        let mut tabs = vec![left_tab.clone(), other_tab.clone()];
        let mut active_tab = fm_core::TabId(1);
        let mut scroll_y = 42.0;
        let mut split = Some(super::SplitViewState {
            right_tab: right_tab.clone(),
            active_pane: super::SplitPane::Right,
            ratio: 0.5,
            divider_hovered: false,
            resizing: None,
            right_scroll_y: 185.5,
            right_viewport_height: 600.0,
            right_viewport_width: Some(500.0),
        });

        let result = super::close_split_pane_state(
            super::SplitPane::Left,
            &mut tabs,
            &mut active_tab,
            &mut split,
            &mut scroll_y,
        );
        assert_eq!(result, Some((fm_core::TabId(1), Some(185.5))));
        assert!(split.is_none());
        assert_eq!(active_tab, fm_core::TabId(3));
        assert_eq!(scroll_y, 185.5);
        assert_eq!(tabs.len(), 2);
        assert_eq!(tabs[0].id, fm_core::TabId(3));
        assert_eq!(tabs[0].current_path, PathBuf::from("/tmp/right"));
        assert_eq!(tabs[1].id, fm_core::TabId(2));

        // 2. Fechar o painel direito mantém a aba esquerda intacta e cancela apenas a direita.
        let mut tabs_r = vec![left_tab, other_tab];
        let mut active_r = fm_core::TabId(1);
        let mut scroll_r = 75.0;
        let mut split_r = Some(super::SplitViewState {
            right_tab,
            active_pane: super::SplitPane::Left,
            ratio: 0.5,
            divider_hovered: false,
            resizing: None,
            right_scroll_y: 300.0,
            right_viewport_height: 600.0,
            right_viewport_width: Some(500.0),
        });

        let result_r = super::close_split_pane_state(
            super::SplitPane::Right,
            &mut tabs_r,
            &mut active_r,
            &mut split_r,
            &mut scroll_r,
        );
        assert_eq!(result_r, Some((fm_core::TabId(3), None)));
        assert!(split_r.is_none());
        assert_eq!(active_r, fm_core::TabId(1));
        assert_eq!(scroll_r, 75.0);
        assert_eq!(tabs_r[0].current_path, PathBuf::from("/tmp/left"));
    }

    #[test]
    fn floating_properties_positions_second_window_side_by_side_or_cascaded() {
        let size = (super::PROPERTIES_DEFAULT_W, super::PROPERTIES_DEFAULT_H);

        // 1ª janela centralizada em viewport 1400x800.
        let wide_vp = iced::Size::new(1400.0, 800.0);
        let first = super::initial_floating_properties_offset(&[], size, wide_vp);
        assert_eq!(first, (380.0, 100.0));

        // 2ª janela quando há espaço à esquerda ou direita fica lado a lado sem sobrepor.
        let left_placed = [(40.0, 100.0, size.0, size.1)];
        let second_wide = super::initial_floating_properties_offset(&left_placed, size, wide_vp);
        assert_eq!(second_wide, (40.0 + size.0 + 16.0, 100.0));

        // Em viewport menor (1100x700), aplica cascata suave (+32, +28) dentro dos limites.
        let narrow_vp = iced::Size::new(1100.0, 700.0);
        let centered_first = [(260.0, 50.0, size.0, size.1)];
        let second_narrow =
            super::initial_floating_properties_offset(&centered_first, size, narrow_vp);
        assert_eq!(second_narrow, (292.0, 78.0));
    }

    #[test]
    fn validate_dialog_item_name_detects_folder_and_file_collisions() {
        use fm_core::{
            EntryId, EntryKind, FileEntry, Language, PermissionsMeta, Strings, TabId, TabState,
        };
        use std::path::PathBuf;
        use std::time::SystemTime;

        let strings = Strings::for_language(Language::PtBr);
        let mut tab = TabState::new(TabId(1), PathBuf::from("/tmp/cofre.vault"));
        tab.raw_entries = vec![
            FileEntry {
                id: EntryId(1),
                name: "Documentos".into(),
                path: PathBuf::from("/tmp/cofre.vault/Documentos"),
                extension: None,
                kind: EntryKind::Directory,
                size_bytes: 0,
                created_at: None,
                modified_at: Some(SystemTime::UNIX_EPOCH),
                is_hidden: false,
                is_vault: false,
                permissions: PermissionsMeta::PosixMode(0o755),
                child_count: Some(0),
                mime_badge: None,
            },
            FileEntry {
                id: EntryId(2),
                name: "notas".into(),
                path: PathBuf::from("/tmp/cofre.vault/notas"),
                extension: None,
                kind: EntryKind::File,
                size_bytes: 42,
                created_at: None,
                modified_at: Some(SystemTime::UNIX_EPOCH),
                is_hidden: false,
                is_vault: false,
                permissions: PermissionsMeta::PosixMode(0o644),
                child_count: None,
                mime_badge: None,
            },
        ];

        assert!(
            super::validate_dialog_item_name(Some(&tab), "   ", None, strings).is_err(),
            "nome vazio deve falhar"
        );
        assert!(
            super::validate_dialog_item_name(Some(&tab), "a/b", None, strings).is_err(),
            "separador de caminho deve falhar"
        );

        let dir_err = super::validate_dialog_item_name(Some(&tab), "Documentos", None, strings)
            .expect_err("pasta duplicada deve acusar erro");
        assert!(dir_err.contains("pasta") && dir_err.contains("Documentos"));

        let file_err = super::validate_dialog_item_name(Some(&tab), "notas", None, strings)
            .expect_err("pasta com mesmo nome de arquivo deve acusar erro");
        assert!(file_err.contains("arquivo") && file_err.contains("notas"));

        // Extensão diferente ("notas.txt") ou pasta nova ("Fotos") deve ser permitida.
        assert_eq!(
            super::validate_dialog_item_name(Some(&tab), "Fotos", None, strings).as_deref(),
            Ok("Fotos")
        );

        // Em Rename, ignorar o próprio caminho permite confirmar mantendo/ajustando outro alvo válido.
        assert!(
            super::validate_dialog_item_name(
                Some(&tab),
                "notas",
                Some(std::path::Path::new("/tmp/cofre.vault/notas")),
                strings,
            )
            .is_ok()
        );
    }

    #[test]
    fn locked_vault_properties_state_blocks_editing_and_dirty_flags() {
        use fm_core::{EntryId, EntryKind, FileEntry, PermissionsMeta};
        use std::path::PathBuf;

        let vault_path = PathBuf::from("/tmp/Sigiloso.vault");
        let entry = FileEntry {
            id: EntryId(7),
            name: "Sigiloso.vault".into(),
            path: vault_path.clone(),
            extension: Some("vault".into()),
            kind: EntryKind::Directory,
            size_bytes: 0,
            created_at: None,
            modified_at: None,
            is_hidden: false,
            is_vault: true,
            permissions: PermissionsMeta::PosixMode(0o755),
            child_count: Some(3),
            mime_badge: None,
        };
        let mut props = super::PropertiesWindowState {
            request_id: 1,
            entry,
            locked_vault_root: Some(vault_path),
            multi: None,
            telemetry: None,
            recursive_size: None,
            volume_space: None,
            size_loading: false,
            extra: None,
            active_tab: super::PropertiesTab::General,
            draft_name: "OutroNome.vault".to_owned(),
            readonly_draft: true,
            initial_readonly: false,
            hidden_draft: false,
            initial_hidden: false,
            posix_mode_draft: None,
            initial_posix_mode: None,
            posix_octal_draft: String::new(),
            posix_recursive_draft: false,
            ntfs_acl_loading: false,
            ntfs_acl_initial: None,
            ntfs_acl_draft: None,
            ntfs_selected_sid: None,
            ntfs_edit_mode: false,
            ntfs_add_input: None,
            applying: false,
            open_with_loading: false,
            open_with_catalog: None,
            open_with_selected_id: None,
            open_with_custom_command: String::new(),
            exec_picker: None,
            modal_size: (super::PROPERTIES_DEFAULT_W, super::PROPERTIES_DEFAULT_H),
            modal_offset: None,
            cancel: None,
        };

        assert!(props.is_locked_vault());
        assert!(!props.is_editable());
        assert!(!props.is_dirty());
        assert!(!props.supports_open_with());

        props.locked_vault_root = None;
        assert!(!props.is_locked_vault());
        assert!(props.is_editable());
        assert!(props.is_dirty());
    }

    #[test]
    fn embedded_window_icon_decodes_cleanly() {
        assert!(
            super::load_app_window_icon().is_some(),
            "ícone PNG embutido da janela deve decodificar com sucesso"
        );
    }

    #[test]
    fn vault_inner_path_detection_distinguishes_inner_items_from_vault_root() {
        let summaries = vec![super::UnlockedVaultSummary {
            root: std::path::PathBuf::from("/home/user/Cofre"),
            auto_lock: fm_core::VaultAutoLock::default(),
            remaining_secs: Some(600),
        }];
        assert!(super::is_path_strictly_inside_vault_roots(
            std::path::Path::new("/home/user/Cofre/segredo.txt"),
            &summaries
        ));
        assert!(super::is_path_strictly_inside_vault_roots(
            std::path::Path::new("/home/user/Cofre/sub/foto.png"),
            &summaries
        ));
        assert!(!super::is_path_strictly_inside_vault_roots(
            std::path::Path::new("/home/user/Cofre"),
            &summaries
        ));
        assert!(!super::is_path_strictly_inside_vault_roots(
            std::path::Path::new("/home/user/Documentos/publico.txt"),
            &summaries
        ));
    }

    #[test]
    fn in_place_reload_preserves_loaded_viewport_flag() {
        let mut tab =
            fm_core::TabState::new(fm_core::TabId(1), std::path::PathBuf::from("/home/user"));
        tab.is_loading = false;
        tab.last_error = Some("erro temporário".to_owned());

        super::prepare_tab_for_in_place_reload(&mut tab, 42);
        assert_eq!(tab.active_request_id, 42);
        assert!(
            !tab.is_loading,
            "recarga in-place não deve ativar is_loading para não desmontar o scrollable"
        );
        assert!(tab.last_error.is_none());

        super::prepare_tab_for_load(&mut tab, 43);
        assert_eq!(tab.active_request_id, 43);
        assert!(tab.is_loading);
    }
}
