use std::path::PathBuf;

use fm_core::{
    ArchiveFormat, ArchiveJobKind, ArchiveJobProgress, CompressionLevel, ConflictPolicy,
    ExtractTargetMode, FsError, JobState, SplitSizeUnit, SplitVolumePreset, is_virtual_trash_path,
    parse_custom_split_bytes, suggest_archive_base_name,
};
use fm_fs::{run_compress_job, run_extract_entries_job, run_extract_job};
use iced::futures::SinkExt;
use iced::widget::operation;
use iced::{Point, Size, Task, stream};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::app::{App, Message, archive_password_input_id};
use crate::bulk_rename::clamp_modal_pos;

pub const COMPRESS_MODAL_W: f32 = 540.0;
pub const COMPRESS_MODAL_EST_H: f32 = 470.0;

#[derive(Debug, Clone)]
pub struct ArchiveEntriesSelection {
    pub inner_paths: Vec<String>,
    pub dest_dir: PathBuf,
    pub conflict: ConflictPolicy,
}

#[derive(Debug, Clone)]
pub enum ArchiveUiMsg {
    OpenCompressDialog,
    QuickAddSevenZ,
    Extract {
        archive_path: PathBuf,
        mode: ExtractTargetMode,
    },
    ExtractNeedsPassword {
        job_id: u64,
        archive_path: PathBuf,
        mode: ExtractTargetMode,
        selection: Option<ArchiveEntriesSelection>,
        wrong_password: bool,
    },
    PasswordChanged(String),
    TogglePasswordVisibility,
    SubmitPassword,
    ClosePasswordModal,
    CloseModal,
    MinimizeModal,
    RestoreModal,
    RestoreJob(u64),
    DragStart,
    NameChanged(String),
    SetFormat(ArchiveFormat),
    SetLevel(CompressionLevel),
    SetSplitPreset(SplitVolumePreset),
    SplitCustomChanged(String),
    SetSplitUnit(SplitSizeUnit),
    SetConflict(ConflictPolicy),
    StartCompress,
    Progress(ArchiveJobProgress),
    CancelJob(u64),
}

#[derive(Debug, Clone)]
pub struct ArchivePasswordModalState {
    pub archive_path: PathBuf,
    pub mode: ExtractTargetMode,
    pub selection: Option<ArchiveEntriesSelection>,
    pub password: String,
    pub show_password: bool,
    pub wrong_password: bool,
}

#[derive(Debug, Clone)]
pub struct ArchiveJobRuntime {
    pub progress: ArchiveJobProgress,
    pub cancel: CancellationToken,
}

#[derive(Debug, Clone)]
pub struct CompressModalState {
    pub sources: Vec<PathBuf>,
    pub total_source_bytes: u64,
    pub dest_dir: PathBuf,
    pub archive_name: String,
    pub format: ArchiveFormat,
    pub level: CompressionLevel,
    pub split_preset: SplitVolumePreset,
    pub split_custom_input: String,
    pub split_custom_unit: SplitSizeUnit,
    pub conflict: ConflictPolicy,
    pub running_job_id: Option<u64>,
    pub minimized: bool,
    pub modal_offset: Option<(f32, f32)>,
    pub dragging_modal: Option<(Point, f32, f32)>,
}

impl CompressModalState {
    pub fn from_selection(
        sources: Vec<PathBuf>,
        total_source_bytes: u64,
        dest_dir: PathBuf,
    ) -> Self {
        let archive_name = suggest_archive_base_name(&sources, &dest_dir);
        Self {
            sources,
            total_source_bytes,
            dest_dir,
            archive_name,
            format: ArchiveFormat::SevenZ,
            level: CompressionLevel::Normal,
            split_preset: SplitVolumePreset::None,
            split_custom_input: "1.5".to_owned(),
            split_custom_unit: SplitSizeUnit::Gb,
            conflict: ConflictPolicy::RenameAuto,
            running_job_id: None,
            minimized: false,
            modal_offset: None,
            dragging_modal: None,
        }
    }

    pub fn effective_level(&self) -> CompressionLevel {
        if self.format.supports_compression_level() {
            self.level
        } else {
            CompressionLevel::Store
        }
    }

    /// Resolve o tamanho de divisão em bytes:
    /// - `Ok(None)`: arquivo único sem divisão
    /// - `Ok(Some(bytes))`: divide em volumes de `bytes`
    /// - `Err(())`: preset `Custom` com entrada inválida/menor que 1 MB
    pub fn resolved_split_volume_bytes(&self) -> Result<Option<u64>, ()> {
        match self.split_preset {
            SplitVolumePreset::None => Ok(None),
            SplitVolumePreset::Custom => {
                parse_custom_split_bytes(&self.split_custom_input, self.split_custom_unit)
                    .map(Some)
                    .ok_or(())
            }
            preset => Ok(preset.fixed_bytes()),
        }
    }

    pub fn full_output_filename(&self) -> String {
        let trimmed = self.archive_name.trim();
        let base = if trimmed.is_empty() {
            "archive"
        } else {
            trimmed
        };
        let suffix = format!(".{}", self.format.extension());
        let single = if base.to_ascii_lowercase().ends_with(&suffix) {
            base.to_owned()
        } else {
            format!("{base}{suffix}")
        };
        if matches!(self.resolved_split_volume_bytes(), Ok(Some(_))) {
            format!("{single}.001, .002...")
        } else {
            single
        }
    }
}

pub fn effective_compress_modal_pos(window_size: Size, modal: &CompressModalState) -> (f32, f32) {
    let w = COMPRESS_MODAL_W.min((window_size.width - 16.0).max(360.0));
    let h = COMPRESS_MODAL_EST_H.min((window_size.height - 16.0).max(320.0));
    let (raw_x, raw_y) = modal.modal_offset.unwrap_or_else(|| {
        (
            ((window_size.width - w) * 0.5).max(8.0),
            ((window_size.height - h) * 0.5).max(8.0),
        )
    });
    clamp_modal_pos(raw_x, raw_y, w, h, window_size)
}

pub fn clamp_compress_drag_pos(
    start: Point,
    start_x: f32,
    start_y: f32,
    current: Point,
    window_size: Size,
) -> (f32, f32) {
    let w = COMPRESS_MODAL_W.min((window_size.width - 16.0).max(360.0));
    let h = COMPRESS_MODAL_EST_H.min((window_size.height - 16.0).max(320.0));
    clamp_modal_pos(
        start_x + (current.x - start.x),
        start_y + (current.y - start.y),
        w,
        h,
        window_size,
    )
}

pub fn handle_archive_msg(app: &mut App, msg: ArchiveUiMsg) -> Task<Message> {
    match msg {
        ArchiveUiMsg::OpenCompressDialog => {
            app.context_menu = None;
            let Some((sources, total_bytes, dest_dir)) = collect_writable_selection(app) else {
                return Task::none();
            };
            app.compress_modal = Some(CompressModalState::from_selection(
                sources,
                total_bytes,
                dest_dir,
            ));
            Task::none()
        }
        ArchiveUiMsg::QuickAddSevenZ => {
            app.context_menu = None;
            let Some((sources, total_bytes, dest_dir)) = collect_writable_selection(app) else {
                return Task::none();
            };
            let base_name = suggest_archive_base_name(&sources, &dest_dir);
            let _ = total_bytes;
            dispatch_compress_job(
                app,
                sources,
                dest_dir,
                base_name,
                ArchiveFormat::SevenZ,
                CompressionLevel::Normal,
                ConflictPolicy::RenameAuto,
                None,
                false,
            )
        }
        ArchiveUiMsg::Extract { archive_path, mode } => {
            app.context_menu = None;
            dispatch_extract_job(app, archive_path, mode, None)
        }
        ArchiveUiMsg::ExtractNeedsPassword {
            job_id,
            archive_path,
            mode,
            selection,
            wrong_password,
        } => {
            app.archive_jobs.remove(&job_id);
            if app
                .compress_modal
                .as_ref()
                .is_some_and(|m| m.running_job_id == Some(job_id))
            {
                app.compress_modal = None;
            }
            app.archive_password_modal = Some(ArchivePasswordModalState {
                archive_path,
                mode,
                selection,
                password: String::new(),
                show_password: false,
                wrong_password,
            });
            operation::focus(archive_password_input_id())
        }
        ArchiveUiMsg::PasswordChanged(val) => {
            if let Some(modal) = &mut app.archive_password_modal {
                modal.password = val;
                modal.wrong_password = false;
            }
            Task::none()
        }
        ArchiveUiMsg::TogglePasswordVisibility => {
            if let Some(modal) = &mut app.archive_password_modal {
                modal.show_password = !modal.show_password;
            }
            Task::none()
        }
        ArchiveUiMsg::SubmitPassword => {
            let Some(modal) = app.archive_password_modal.take() else {
                return Task::none();
            };
            if modal.password.is_empty() {
                app.archive_password_modal = Some(modal);
                return operation::focus(archive_password_input_id());
            }
            if let Some(sel) = modal.selection {
                dispatch_extract_entries_job(
                    app,
                    modal.archive_path,
                    sel.inner_paths,
                    sel.dest_dir,
                    sel.conflict,
                    Some(modal.password),
                )
            } else {
                dispatch_extract_job(app, modal.archive_path, modal.mode, Some(modal.password))
            }
        }
        ArchiveUiMsg::ClosePasswordModal => {
            app.archive_password_modal = None;
            Task::none()
        }
        ArchiveUiMsg::CloseModal => {
            if let Some(modal) = &mut app.compress_modal {
                if modal.running_job_id.is_some() {
                    // Se há compactação ativa, fechar pelo [x] apenas minimiza para evitar cancelamento acidental.
                    modal.minimized = true;
                    modal.dragging_modal = None;
                } else {
                    app.compress_modal = None;
                }
            }
            Task::none()
        }
        ArchiveUiMsg::MinimizeModal => {
            if let Some(modal) = &mut app.compress_modal {
                modal.minimized = true;
                modal.dragging_modal = None;
            }
            Task::none()
        }
        ArchiveUiMsg::RestoreModal => {
            if let Some(modal) = &mut app.compress_modal {
                modal.minimized = false;
            }
            Task::none()
        }
        ArchiveUiMsg::RestoreJob(job_id) => {
            if let Some(modal) = &mut app.compress_modal
                && modal.running_job_id == Some(job_id)
            {
                modal.minimized = false;
                return Task::none();
            }
            if let Some(runtime) = app.archive_jobs.get(&job_id) {
                let (format, level) = match runtime.progress.kind {
                    ArchiveJobKind::Compress { format, level, .. } => (format, level),
                    ArchiveJobKind::Extract { .. } => {
                        (ArchiveFormat::Zip, CompressionLevel::Normal)
                    }
                };
                app.compress_modal = Some(CompressModalState {
                    sources: Vec::new(),
                    total_source_bytes: runtime.progress.bytes_total,
                    dest_dir: runtime.progress.dest_dir.clone(),
                    archive_name: runtime.progress.title.to_string(),
                    format,
                    level,
                    split_preset: SplitVolumePreset::None,
                    split_custom_input: "1.5".to_owned(),
                    split_custom_unit: SplitSizeUnit::Gb,
                    conflict: ConflictPolicy::RenameAuto,
                    running_job_id: Some(job_id),
                    minimized: false,
                    modal_offset: None,
                    dragging_modal: None,
                });
            }
            Task::none()
        }
        ArchiveUiMsg::DragStart => {
            let window_size = app.window_size;
            let cursor_pos = app.cursor_position;
            if let Some(modal) = &mut app.compress_modal {
                let (x, y) = effective_compress_modal_pos(window_size, modal);
                modal.modal_offset = Some((x, y));
                modal.dragging_modal = Some((cursor_pos, x, y));
            }
            Task::none()
        }
        ArchiveUiMsg::NameChanged(name) => {
            if let Some(modal) = &mut app.compress_modal
                && modal.running_job_id.is_none()
            {
                modal.archive_name = name;
            }
            Task::none()
        }
        ArchiveUiMsg::SetFormat(fmt) => {
            if let Some(modal) = &mut app.compress_modal
                && modal.running_job_id.is_none()
            {
                modal.format = fmt;
            }
            Task::none()
        }
        ArchiveUiMsg::SetLevel(lvl) => {
            if let Some(modal) = &mut app.compress_modal
                && modal.running_job_id.is_none()
            {
                modal.level = lvl;
            }
            Task::none()
        }
        ArchiveUiMsg::SetSplitPreset(preset) => {
            if let Some(modal) = &mut app.compress_modal
                && modal.running_job_id.is_none()
            {
                modal.split_preset = preset;
            }
            Task::none()
        }
        ArchiveUiMsg::SplitCustomChanged(val) => {
            if let Some(modal) = &mut app.compress_modal
                && modal.running_job_id.is_none()
            {
                modal.split_custom_input = val
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
                    .take(12)
                    .collect();
            }
            Task::none()
        }
        ArchiveUiMsg::SetSplitUnit(unit) => {
            if let Some(modal) = &mut app.compress_modal
                && modal.running_job_id.is_none()
            {
                modal.split_custom_unit = unit;
            }
            Task::none()
        }
        ArchiveUiMsg::SetConflict(policy) => {
            if let Some(modal) = &mut app.compress_modal
                && modal.running_job_id.is_none()
            {
                modal.conflict = policy;
            }
            Task::none()
        }
        ArchiveUiMsg::StartCompress => {
            let Some((
                sources,
                dest_dir,
                archive_name,
                format,
                level,
                conflict,
                split_volume_bytes,
            )) = app
                .compress_modal
                .as_ref()
                .filter(|m| m.running_job_id.is_none() && !m.sources.is_empty())
                .and_then(|m| {
                    let split_bytes = m.resolved_split_volume_bytes().ok()?;
                    Some((
                        m.sources.clone(),
                        m.dest_dir.clone(),
                        m.archive_name.clone(),
                        m.format,
                        m.effective_level(),
                        m.conflict,
                        split_bytes,
                    ))
                })
            else {
                return Task::none();
            };

            let clean_name = if archive_name.trim().is_empty() {
                "archive".to_owned()
            } else {
                archive_name
            };
            dispatch_compress_job(
                app,
                sources,
                dest_dir,
                clean_name,
                format,
                level,
                conflict,
                split_volume_bytes,
                true,
            )
        }
        ArchiveUiMsg::Progress(progress) => {
            let job_id = progress.job_id;
            match &progress.state {
                JobState::Running | JobState::Syncing => {
                    if let Some(runtime) = app.archive_jobs.get_mut(&job_id) {
                        runtime.progress = progress;
                    }
                    Task::none()
                }
                JobState::Completed => {
                    app.archive_jobs.remove(&job_id);
                    if app
                        .compress_modal
                        .as_ref()
                        .is_some_and(|m| m.running_job_id == Some(job_id))
                    {
                        app.compress_modal = None;
                    }
                    let done_prefix = match progress.kind {
                        ArchiveJobKind::Compress { .. } => app.strings().arch_done_compress,
                        ArchiveJobKind::Extract { .. } => app.strings().arch_done_extract,
                    };
                    app.status_notice = Some(format!("{done_prefix}: {}", progress.title));
                    let dest_visible = app
                        .tabs
                        .iter()
                        .chain(app.split_view.iter().map(|s| &s.right_tab))
                        .any(|t| t.current_path == progress.dest_dir);
                    if dest_visible {
                        app.pending_select_path = Some(progress.output_path.clone());
                    }
                    let sync_notice_task = app.set_device_synced_notice(Some(&progress.dest_dir));
                    Task::batch([
                        app.reload_matching_dir_tabs(&progress.dest_dir),
                        sync_notice_task,
                    ])
                }
                JobState::Cancelled => {
                    app.archive_jobs.remove(&job_id);
                    if app
                        .compress_modal
                        .as_ref()
                        .is_some_and(|m| m.running_job_id == Some(job_id))
                    {
                        app.compress_modal = None;
                    }
                    app.status_notice = Some(app.strings().arch_cancelled.to_owned());
                    app.reload_matching_dir_tabs(&progress.dest_dir)
                }
                JobState::Failed(err_msg) => {
                    app.archive_jobs.remove(&job_id);
                    if app
                        .compress_modal
                        .as_ref()
                        .is_some_and(|m| m.running_job_id == Some(job_id))
                    {
                        app.compress_modal = None;
                    }
                    app.status_notice = Some(err_msg.clone());
                    app.reload_matching_dir_tabs(&progress.dest_dir)
                }
            }
        }
        ArchiveUiMsg::CancelJob(job_id) => {
            if let Some(runtime) = app.archive_jobs.get(&job_id) {
                runtime.cancel.cancel();
            }
            if app
                .compress_modal
                .as_ref()
                .is_some_and(|m| m.running_job_id == Some(job_id))
            {
                app.compress_modal = None;
            }
            Task::none()
        }
    }
}

fn dispatch_extract_job(
    app: &mut App,
    archive_path: PathBuf,
    mode: ExtractTargetMode,
    password: Option<String>,
) -> Task<Message> {
    let strings = app.strings();
    let Some(tab) = app.current_tab() else {
        return Task::none();
    };
    if is_virtual_trash_path(&tab.current_path)
        || fm_fs::archive::split_archive_path(&tab.current_path).is_some()
    {
        app.status_notice = Some(strings.br_readonly_error.to_owned());
        return Task::none();
    }
    let dest_dir = archive_path
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| tab.current_path.clone());
    let title = archive_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let job_id = app.next_job_id;
    app.next_job_id = app.next_job_id.wrapping_add(1).max(1);
    let cancel = CancellationToken::new();

    let initial = ArchiveJobProgress {
        job_id,
        kind: ArchiveJobKind::Extract { mode },
        title: title.into(),
        bytes_done: 0,
        bytes_total: 0,
        items_done: 0,
        items_total: 0,
        current_item: "...".into(),
        dest_dir: dest_dir.clone(),
        output_path: dest_dir,
        state: JobState::Running,
    };
    app.archive_jobs.insert(
        job_id,
        ArchiveJobRuntime {
            progress: initial,
            cancel: cancel.clone(),
        },
    );

    let archive_for_prompt = archive_path.clone();
    let worker_stream = stream::channel(32, async move |mut output| {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let handle = tokio::spawn(async move {
            run_extract_job(
                job_id,
                archive_path,
                mode,
                ConflictPolicy::RenameAuto,
                password,
                cancel,
                tx,
            )
            .await
        });
        while let Some(progress) = rx.recv().await {
            let _ = output
                .send(Message::Archive(ArchiveUiMsg::Progress(progress)))
                .await;
        }
        match handle.await {
            Ok(Err(FsError::PasswordRequired(_))) => {
                let _ = output
                    .send(Message::Archive(ArchiveUiMsg::ExtractNeedsPassword {
                        job_id,
                        archive_path: archive_for_prompt,
                        mode,
                        selection: None,
                        wrong_password: false,
                    }))
                    .await;
            }
            Ok(Err(FsError::InvalidPassword(_))) => {
                let _ = output
                    .send(Message::Archive(ArchiveUiMsg::ExtractNeedsPassword {
                        job_id,
                        archive_path: archive_for_prompt,
                        mode,
                        selection: None,
                        wrong_password: true,
                    }))
                    .await;
            }
            _ => {}
        }
    });
    Task::run(worker_stream, std::convert::identity)
}

/// Extrai seletivamente entradas internas (`inner_paths`) de um arquivo compactado aberto para `dest_dir`.
pub fn dispatch_extract_entries_job(
    app: &mut App,
    archive_path: PathBuf,
    inner_paths: Vec<String>,
    dest_dir: PathBuf,
    conflict: ConflictPolicy,
    password: Option<String>,
) -> Task<Message> {
    if inner_paths.is_empty() {
        return Task::none();
    }
    let title = archive_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let job_id = app.next_job_id;
    app.next_job_id = app.next_job_id.wrapping_add(1).max(1);
    let cancel = CancellationToken::new();

    let initial = ArchiveJobProgress {
        job_id,
        kind: ArchiveJobKind::Extract {
            mode: ExtractTargetMode::Here,
        },
        title: title.into(),
        bytes_done: 0,
        bytes_total: 0,
        items_done: 0,
        items_total: inner_paths.len(),
        current_item: "...".into(),
        dest_dir: dest_dir.clone(),
        output_path: dest_dir.clone(),
        state: JobState::Running,
    };
    app.archive_jobs.insert(
        job_id,
        ArchiveJobRuntime {
            progress: initial,
            cancel: cancel.clone(),
        },
    );

    let archive_for_prompt = archive_path.clone();
    let sel_for_prompt = ArchiveEntriesSelection {
        inner_paths: inner_paths.clone(),
        dest_dir: dest_dir.clone(),
        conflict,
    };
    let worker_stream = stream::channel(32, async move |mut output| {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let handle = tokio::spawn(async move {
            run_extract_entries_job(
                job_id,
                archive_path,
                inner_paths,
                dest_dir,
                conflict,
                password,
                cancel,
                tx,
            )
            .await
        });
        while let Some(progress) = rx.recv().await {
            let _ = output
                .send(Message::Archive(ArchiveUiMsg::Progress(progress)))
                .await;
        }
        match handle.await {
            Ok(Err(FsError::PasswordRequired(_))) => {
                let _ = output
                    .send(Message::Archive(ArchiveUiMsg::ExtractNeedsPassword {
                        job_id,
                        archive_path: archive_for_prompt,
                        mode: ExtractTargetMode::Here,
                        selection: Some(sel_for_prompt),
                        wrong_password: false,
                    }))
                    .await;
            }
            Ok(Err(FsError::InvalidPassword(_))) => {
                let _ = output
                    .send(Message::Archive(ArchiveUiMsg::ExtractNeedsPassword {
                        job_id,
                        archive_path: archive_for_prompt,
                        mode: ExtractTargetMode::Here,
                        selection: Some(sel_for_prompt),
                        wrong_password: true,
                    }))
                    .await;
            }
            _ => {}
        }
    });
    Task::run(worker_stream, std::convert::identity)
}

fn collect_writable_selection(app: &mut App) -> Option<(Vec<PathBuf>, u64, PathBuf)> {
    let strings = app.strings();
    let tab = app.current_tab()?;
    if is_virtual_trash_path(&tab.current_path)
        || fm_fs::archive::split_archive_path(&tab.current_path).is_some()
        || app.is_current_tab_vault()
        || app.is_path_inside_unlocked_vault(&tab.current_path)
    {
        app.status_notice = Some(strings.br_readonly_error.to_owned());
        return None;
    }
    let mut sources = Vec::new();
    let mut total_bytes = 0u64;
    for entry in &tab.visible_entries {
        if tab.selection.selected_ids.contains(&entry.id) {
            sources.push(entry.path.clone());
            if !entry.kind.is_dir_like() {
                total_bytes = total_bytes.saturating_add(entry.size_bytes);
            }
        }
    }
    if sources.is_empty() {
        return None;
    }
    Some((sources, total_bytes, tab.current_path.clone()))
}

#[allow(clippy::too_many_arguments)]
fn dispatch_compress_job(
    app: &mut App,
    sources: Vec<PathBuf>,
    dest_dir: PathBuf,
    archive_name: String,
    format: ArchiveFormat,
    level: CompressionLevel,
    conflict: ConflictPolicy,
    split_volume_bytes: Option<u64>,
    attach_modal: bool,
) -> Task<Message> {
    let job_id = app.next_job_id;
    app.next_job_id = app.next_job_id.wrapping_add(1).max(1);
    let cancel = CancellationToken::new();

    let display_title = if split_volume_bytes.is_some() {
        format!("{}.{}.001", archive_name.trim(), format.extension())
    } else {
        format!("{}.{}", archive_name.trim(), format.extension())
    };
    let initial = ArchiveJobProgress {
        job_id,
        kind: ArchiveJobKind::Compress {
            format,
            level,
            split_volume_bytes,
        },
        title: display_title.into(),
        bytes_done: 0,
        bytes_total: 0,
        items_done: 0,
        items_total: sources.len(),
        current_item: "...".into(),
        dest_dir: dest_dir.clone(),
        output_path: dest_dir.clone(),
        state: JobState::Running,
    };

    app.archive_jobs.insert(
        job_id,
        ArchiveJobRuntime {
            progress: initial,
            cancel: cancel.clone(),
        },
    );

    if attach_modal && let Some(modal) = &mut app.compress_modal {
        modal.running_job_id = Some(job_id);
    }

    let worker_stream = stream::channel(32, async move |mut output| {
        let (tx, mut rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let _ = run_compress_job(
                job_id,
                sources,
                dest_dir,
                archive_name,
                format,
                level,
                conflict,
                split_volume_bytes,
                cancel,
                tx,
            )
            .await;
        });
        while let Some(progress) = rx.recv().await {
            let _ = output
                .send(Message::Archive(ArchiveUiMsg::Progress(progress)))
                .await;
        }
    });

    Task::run(worker_stream, std::convert::identity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compress_modal_tar_forces_store_and_preserves_selected_level_otherwise() {
        let mut modal = CompressModalState::from_selection(
            vec![PathBuf::from("/tmp/pasta")],
            1024,
            PathBuf::from("/tmp"),
        );
        assert_eq!(modal.archive_name, "pasta");
        assert_eq!(modal.format, ArchiveFormat::SevenZ);
        assert_eq!(modal.level, CompressionLevel::Normal);
        assert_eq!(modal.full_output_filename(), "pasta.7z");

        modal.level = CompressionLevel::Maximum;
        assert_eq!(modal.effective_level(), CompressionLevel::Maximum);

        modal.format = ArchiveFormat::Tar;
        assert_eq!(modal.effective_level(), CompressionLevel::Store);
        assert_eq!(modal.full_output_filename(), "pasta.tar");

        modal.format = ArchiveFormat::TarGz;
        assert_eq!(modal.effective_level(), CompressionLevel::Maximum);
        assert_eq!(modal.full_output_filename(), "pasta.tar.gz");

        modal.split_preset = SplitVolumePreset::Gb1_5;
        assert_eq!(
            modal.resolved_split_volume_bytes(),
            Ok(Some(1536 * 1024 * 1024))
        );
        assert_eq!(modal.full_output_filename(), "pasta.tar.gz.001, .002...");

        modal.split_preset = SplitVolumePreset::Custom;
        modal.split_custom_input = "2,5".to_owned();
        modal.split_custom_unit = SplitSizeUnit::Gb;
        assert_eq!(
            modal.resolved_split_volume_bytes(),
            Ok(Some(2560 * 1024 * 1024))
        );

        modal.split_custom_input = "0".to_owned();
        assert!(modal.resolved_split_volume_bytes().is_err());
    }
}
