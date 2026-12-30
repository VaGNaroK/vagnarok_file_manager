use std::path::PathBuf;

use fm_core::{
    DriveInfo, DriveKind, Strings, SystemIconKey, SystemPlaceKind, drive_needs_disambiguation,
    drive_short_device_name, format_bytes,
};
use fm_theme::{FONT_MONO, FONT_UI, FONT_UI_SEMIBOLD, Spacing, ThemePalette, styles};
use iced::Alignment::Center;
use iced::widget::{
    Space, button, column, container, mouse_area, row, scrollable, space, text, tooltip,
};
use iced::{Background, Border, Color, Element, Length, Padding};
use lucide_icons::iced::{
    icon_arrow_up_from_line, icon_chevron_down, icon_chevron_right, icon_clock, icon_cloud,
    icon_database, icon_disc_3, icon_download, icon_file_text, icon_folder, icon_hard_drive,
    icon_home, icon_image, icon_monitor, icon_music, icon_panel_left, icon_plug, icon_radio,
    icon_refresh_cw, icon_settings, icon_star, icon_trash_2, icon_video,
};

use crate::app::{App, Message, SidebarTarget};
use crate::views::{
    render_drive_icon, render_place_icon, render_system_or_fallback, sanitize_single_line,
    with_tooltip,
};

pub const SIDEBAR_WIDTH_MIN: f32 = 180.0;
pub const SIDEBAR_WIDTH_MAX: f32 = 560.0;

pub fn clamp_sidebar_width(width: f32) -> f32 {
    if width.is_finite() {
        width.clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX)
    } else {
        Spacing::SIDEBAR_WIDTH
    }
}

fn format_drive_subtitle(
    drive: &DriveInfo,
    all_drives: &[DriveInfo],
    strings: Strings,
) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if drive.is_mounted {
        if let Some(space_info) = &drive.space {
            parts.push(format!(
                "{} {}",
                format_bytes(space_info.free_bytes),
                strings.drive_free_label
            ));
        }
    } else {
        if let Some(total) = drive.total_bytes_hint {
            parts.push(format_bytes(total).to_string());
        }
        parts.push(strings.unmounted_label.to_owned());
    }

    if drive_needs_disambiguation(drive, all_drives)
        && let Some(dev_short) = drive_short_device_name(drive)
        && !drive.label.eq_ignore_ascii_case(dev_short)
    {
        parts.push(dev_short.to_owned());
    }

    (!parts.is_empty()).then(|| parts.join(" • "))
}

fn format_drive_tooltip(drive: &DriveInfo, strings: Strings) -> String {
    let mut lines: Vec<String> = Vec::new();
    let header = match drive.model.as_deref().filter(|m| !m.is_empty()) {
        Some(model) => format!("{} — {model}", drive.label),
        None => drive.label.to_string(),
    };
    lines.push(header);

    let mut tech: Vec<String> = Vec::new();
    if let Some(dev) = &drive.device_path {
        tech.push(dev.to_string_lossy().into_owned());
    }
    if let Some(fs) = drive.fs_type.as_deref().filter(|s| !s.is_empty()) {
        tech.push(fs.to_ascii_uppercase());
    }
    if !tech.is_empty() {
        lines.push(tech.join(" • "));
    }

    if drive.is_mounted {
        if let Some(space_info) = &drive.space
            && space_info.total_bytes > 0
        {
            lines.push(format!(
                "{} {} {} {}",
                format_bytes(space_info.free_bytes),
                strings.drive_free_label,
                strings.free_of,
                format_bytes(space_info.total_bytes)
            ));
        }
        if !drive.mount_path.as_os_str().is_empty() {
            lines.push(drive.mount_path.to_string_lossy().into_owned());
        }
    } else if let Some(total) = drive.total_bytes_hint {
        lines.push(format!(
            "{} • {} — {}",
            format_bytes(total),
            strings.unmounted_label,
            strings.drive_click_to_mount
        ));
    } else {
        lines.push(format!(
            "{} — {}",
            strings.unmounted_label, strings.drive_click_to_mount
        ));
    }

    lines.join("\n")
}

/// Calcula a largura efetiva da barra lateral: respeita o tamanho salvo pelo usuário ou ajusta ao maior disco/item.
pub fn effective_sidebar_width(app: &App, strings: Strings) -> f32 {
    if app.config.sidebar_collapsed {
        return Spacing::SIDEBAR_COLLAPSED_WIDTH;
    }
    if let Some(custom) = app.config.sidebar_width {
        return clamp_sidebar_width(custom);
    }

    let mut max_drive_px = 0.0_f32;
    for drive in &app.drives {
        let title_px = drive.label.chars().count() as f32 * 7.6;
        let sub_px = format_drive_subtitle(drive, &app.drives, strings)
            .map(|s| s.chars().count() as f32 * 6.4)
            .unwrap_or(0.0);
        let has_action_btn = !drive.is_mounted || drive.can_unmount;
        let chrome = if has_action_btn { 108.0 } else { 76.0 };
        max_drive_px = max_drive_px.max(title_px.max(sub_px) + chrome);
    }

    let quick_labels = [
        strings.home,
        strings.recent_files,
        strings.desktop,
        strings.documents,
        strings.downloads,
        strings.music,
        strings.pictures,
        strings.videos,
        strings.public_dir,
        strings.templates,
        strings.trash,
        strings.preferences,
    ];
    let mut max_place_px = 0.0_f32;
    for lbl in quick_labels {
        max_place_px = max_place_px.max(lbl.chars().count() as f32 * 7.6 + 88.0);
    }

    max_drive_px
        .max(max_place_px)
        .clamp(Spacing::SIDEBAR_WIDTH, 390.0)
        .round()
}

pub fn view<'a>(app: &'a App, palette: ThemePalette, strings: Strings) -> Element<'a, Message> {
    let collapsed = app.config.sidebar_collapsed;
    let width = effective_sidebar_width(app, strings);

    let quick_candidates = [
        (
            SidebarTarget::Desktop,
            SystemPlaceKind::Desktop,
            strings.desktop,
            icon_monitor().size(16),
        ),
        (
            SidebarTarget::Documents,
            SystemPlaceKind::Documents,
            strings.documents,
            icon_folder().size(16),
        ),
        (
            SidebarTarget::Downloads,
            SystemPlaceKind::Downloads,
            strings.downloads,
            icon_download().size(16),
        ),
        (
            SidebarTarget::Music,
            SystemPlaceKind::Music,
            strings.music,
            icon_music().size(16),
        ),
        (
            SidebarTarget::Pictures,
            SystemPlaceKind::Pictures,
            strings.pictures,
            icon_image().size(16),
        ),
        (
            SidebarTarget::Videos,
            SystemPlaceKind::Videos,
            strings.videos,
            icon_video().size(16),
        ),
        (
            SidebarTarget::PublicDir,
            SystemPlaceKind::Public,
            strings.public_dir,
            icon_folder().size(16),
        ),
        (
            SidebarTarget::Templates,
            SystemPlaceKind::Templates,
            strings.templates,
            icon_file_text().size(16),
        ),
    ];

    let mut sections = column![].spacing(14).width(Length::Fill);

    if !collapsed {
        sections = sections.push(section_header(strings.quick_access, palette));
    }

    let mut quick_col = column![].spacing(2);
    let is_dragging = app.entry_drag.is_some();
    let dragging_from_archive = app.is_dragging_from_archive();
    let home_path = app.places.home.clone();
    let home_active = app
        .current_tab()
        .is_some_and(|t| t.current_path == home_path);
    let home_btn = sidebar_btn_owned(
        render_place_icon(app, SystemPlaceKind::Home, icon_home().size(16), 16.0),
        strings.home.to_owned(),
        collapsed,
        home_active,
        palette,
        Message::SelectSidebar(SidebarTarget::Home),
        Some(Message::OpenSidebarContextMenu {
            path: home_path.clone(),
            is_favorite: false,
        }),
        Some(home_path),
        is_dragging,
        app.drag_hover_sidebar.as_ref(),
    );

    if collapsed {
        quick_col = quick_col.push(home_btn);
    } else {
        let expand_icon = if app.sidebar_home_expanded {
            icon_chevron_down().size(13).color(palette.text_muted)
        } else {
            icon_chevron_right().size(13).color(palette.text_muted)
        };
        let expand_btn = with_tooltip(
            button(expand_icon)
                .padding([5, 5])
                .style(styles::ghost_button(palette, 6.0))
                .on_press(Message::ToggleSidebarHomeExpanded),
            strings.tip_expand_home,
            tooltip::Position::Right,
            palette,
        );
        quick_col = quick_col.push(
            row![
                expand_btn,
                container(home_btn).width(Length::Fill).clip(true)
            ]
            .spacing(2)
            .align_y(Center),
        );

        if app.sidebar_home_expanded {
            for sub_path in &app.home_subdirs {
                let raw_name = sub_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| sub_path.to_string_lossy().into_owned());
                let label = sanitize_single_line(&raw_name);
                let sub_active = app
                    .current_tab()
                    .is_some_and(|t| &t.current_path == sub_path);
                let sub_btn = sidebar_btn_owned(
                    render_system_or_fallback(
                        app,
                        &SystemIconKey::Directory,
                        icon_folder().size(14),
                        14.0,
                    ),
                    label,
                    false,
                    sub_active,
                    palette,
                    Message::NavigateTo(sub_path.clone()),
                    Some(Message::OpenSidebarContextMenu {
                        path: sub_path.clone(),
                        is_favorite: false,
                    }),
                    Some(sub_path.clone()),
                    is_dragging,
                    app.drag_hover_sidebar.as_ref(),
                );
                quick_col = quick_col.push(
                    container(sub_btn)
                        .padding(Padding {
                            top: 0.0,
                            right: 0.0,
                            bottom: 0.0,
                            left: 18.0,
                        })
                        .width(Length::Fill),
                );
            }
        }
    }

    if app.config.show_recent_files {
        let recent_path = std::path::PathBuf::from(fm_core::VIRTUAL_RECENT_PATH);
        let recent_active = app
            .current_tab()
            .is_some_and(|t| fm_core::is_virtual_recent_path(&t.current_path));
        quick_col = quick_col.push(sidebar_btn_owned(
            icon_clock().size(16).into(),
            strings.recent_files.to_owned(),
            collapsed,
            recent_active,
            palette,
            Message::SelectSidebar(SidebarTarget::Recent),
            Some(Message::OpenSidebarContextMenu {
                path: recent_path,
                is_favorite: false,
            }),
            None,
            is_dragging,
            app.drag_hover_sidebar.as_ref(),
        ));
    }

    for (target, place_kind, label, icon) in quick_candidates {
        if let Some(resolved) = target.resolve_path(&app.places) {
            let active = app
                .current_tab()
                .is_some_and(|t| t.current_path == resolved);
            quick_col = quick_col.push(sidebar_btn_owned(
                render_place_icon(app, place_kind, icon, 16.0),
                label.to_owned(),
                collapsed,
                active,
                palette,
                Message::SelectSidebar(target),
                Some(Message::OpenSidebarContextMenu {
                    path: resolved.clone(),
                    is_favorite: false,
                }),
                Some(resolved),
                is_dragging,
                app.drag_hover_sidebar.as_ref(),
            ));
        }
    }
    sections = sections.push(quick_col);

    // Seção Nuvem & Rede — Vagnarok Telegram Drive (`telegram://drive/`) + Rede & P2P (`p2p://lan`)
    if !collapsed {
        sections = sections.push(section_header(strings.tg_cloud_section, palette));
    }
    let tg_path = std::path::PathBuf::from(fm_core::VIRTUAL_TELEGRAM_DRIVE_PATH);
    let tg_active = app
        .current_tab()
        .is_some_and(|t| fm_core::is_virtual_telegram_path(&t.current_path));
    let p2p_path = std::path::PathBuf::from(fm_core::VIRTUAL_P2P_LAN_PATH);
    let p2p_active = app
        .current_tab()
        .is_some_and(|t| fm_core::is_virtual_p2p_path(&t.current_path));
    let p2p_label = if !collapsed && !app.p2p_share.lan_peers.is_empty() {
        format!("{} ({})", strings.p2p_title, app.p2p_share.lan_peers.len())
    } else {
        strings.p2p_title.to_owned()
    };
    let cloud_col = column![
        sidebar_btn_owned(
            icon_cloud().size(16).color(palette.accent_primary).into(),
            strings.tg_drive_title.to_owned(),
            collapsed,
            tg_active,
            palette,
            Message::SelectSidebar(SidebarTarget::TelegramDrive),
            Some(Message::OpenSidebarContextMenu {
                path: tg_path.clone(),
                is_favorite: false,
            }),
            (!dragging_from_archive).then_some(tg_path),
            is_dragging,
            app.drag_hover_sidebar.as_ref(),
        ),
        sidebar_btn_owned(
            icon_radio().size(16).color(palette.accent_primary).into(),
            p2p_label,
            collapsed,
            p2p_active,
            palette,
            Message::SelectSidebar(SidebarTarget::P2pShare),
            None,
            (!dragging_from_archive).then_some(p2p_path),
            is_dragging,
            app.drag_hover_sidebar.as_ref(),
        ),
    ]
    .spacing(4);
    sections = sections.push(cloud_col);

    if !app.drives.is_empty() {
        if !collapsed {
            let refresh_btn = with_tooltip(
                button(icon_refresh_cw().size(12).color(palette.text_muted))
                    .padding([2, 5])
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press(Message::RefreshDrives),
                strings.refresh_drives,
                tooltip::Position::Right,
                palette,
            );
            sections = sections.push(
                row![
                    section_header(strings.drives, palette),
                    space::horizontal(),
                    refresh_btn
                ]
                .align_y(Center)
                .width(Length::Fill),
            );
        }

        let mut drives_col = column![].spacing(4);
        for drive in &app.drives {
            let base_icon = match drive.kind {
                DriveKind::InternalSsd => icon_hard_drive().size(16),
                DriveKind::OpticalOrIso => icon_disc_3().size(16),
                _ => icon_database().size(16),
            };
            let icon = if drive.is_mounted {
                base_icon
            } else {
                base_icon.color(palette.text_muted)
            };
            let title = if collapsed {
                String::new()
            } else {
                sanitize_single_line(&drive.label)
            };
            let subtitle = if collapsed {
                None
            } else {
                format_drive_subtitle(drive, &app.drives, strings)
            };
            let tip_text = format_drive_tooltip(drive, strings);
            let active = drive.is_mounted
                && app
                    .current_tab()
                    .is_some_and(|t| t.current_path == drive.mount_path);
            let primary_msg = if drive.is_mounted {
                Message::SelectDrive(drive.mount_path.clone())
            } else if let Some(dev) = &drive.device_path {
                Message::MountAndOpenDrive(dev.clone())
            } else {
                Message::RefreshDrives
            };
            let ctx_msg = Message::OpenDriveContextMenu {
                label: drive.label.to_string(),
                mount_path: drive.mount_path.clone(),
                device_path: drive.device_path.clone(),
                is_mounted: drive.is_mounted,
                can_unmount: drive.can_unmount,
                is_ejectable: drive.is_ejectable,
                is_disk_image: drive.is_disk_image,
            };
            let drive_drop_target = drive.is_mounted.then(|| drive.mount_path.clone());
            let btn = with_tooltip(
                sidebar_drive_btn(
                    render_drive_icon(app, drive, icon, 16.0),
                    title,
                    subtitle,
                    collapsed,
                    active,
                    palette,
                    primary_msg,
                    ctx_msg,
                    drive_drop_target,
                    is_dragging,
                    app.drag_hover_sidebar.as_ref(),
                ),
                tip_text,
                tooltip::Position::Right,
                palette,
            );

            let row_widget: Element<'a, Message> =
                if !collapsed && drive.is_mounted && drive.can_unmount {
                    let unmount_btn = with_tooltip(
                        button(
                            icon_arrow_up_from_line()
                                .size(13)
                                .color(palette.text_secondary),
                        )
                        .padding([5, 6])
                        .style(styles::ghost_button(palette, 6.0))
                        .on_press(Message::UnmountDrive {
                            device_path: drive.device_path.clone(),
                            mount_path: Some(drive.mount_path.clone()),
                            label: drive.label.to_string(),
                        }),
                        if drive.is_disk_image {
                            strings.unmount_disk_image
                        } else {
                            strings.unmount_drive
                        },
                        tooltip::Position::Right,
                        palette,
                    );
                    row![container(btn).width(Length::Fill).clip(true), unmount_btn]
                        .spacing(2)
                        .align_y(Center)
                        .into()
                } else if !collapsed && !drive.is_mounted {
                    if let Some(dev) = &drive.device_path {
                        let mount_btn = with_tooltip(
                            button(icon_plug().size(13).color(palette.accent_primary))
                                .padding([5, 6])
                                .style(styles::ghost_button(palette, 6.0))
                                .on_press(Message::MountAndOpenDrive(dev.clone())),
                            strings.mount_drive,
                            tooltip::Position::Right,
                            palette,
                        );
                        row![container(btn).width(Length::Fill).clip(true), mount_btn]
                            .spacing(2)
                            .align_y(Center)
                            .into()
                    } else {
                        btn
                    }
                } else {
                    btn
                };

            if !collapsed
                && drive.is_mounted
                && let Some(space_info) = &drive.space
                && space_info.total_bytes > 0
            {
                let used = space_info.total_bytes.saturating_sub(space_info.free_bytes);
                let ratio = ((used as f64) / (space_info.total_bytes as f64)).clamp(0.0, 1.0);
                let filled = ((ratio * 1000.0).round() as u16).clamp(1, 1000);
                let remaining = 1000u16.saturating_sub(filled);
                let fill_color = if ratio > 0.9 {
                    palette.status_error
                } else if ratio > 0.75 {
                    palette.status_warning
                } else {
                    palette.accent_primary
                };
                let bar = container(
                    row![
                        container(Space::new().width(Length::Fill).height(3))
                            .width(Length::FillPortion(filled))
                            .style(move |_| styles::panel_surface(fill_color, fill_color, 9999.0)),
                        container(Space::new().width(Length::Fill).height(3))
                            .width(Length::FillPortion(remaining.max(1)))
                            .style(move |_| styles::panel_surface(
                                palette.surface_high,
                                palette.surface_high,
                                9999.0
                            )),
                    ]
                    .width(Length::Fill),
                )
                .padding(Padding::from([0, 10]));

                drives_col = drives_col.push(column![row_widget, bar].spacing(2));
            } else {
                drives_col = drives_col.push(row_widget);
            }
        }
        sections = sections.push(drives_col);
    }

    let has_tags_or_trash = !app.config.favorites.is_empty() || app.places.trash.is_some();
    if has_tags_or_trash && !collapsed {
        sections = sections.push(section_header(strings.tags_and_system, palette));
    }

    if !app.config.favorites.is_empty() {
        let mut fav_col = column![].spacing(2);
        for fav_path in &app.config.favorites {
            let raw_label = fav_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| fav_path.to_string_lossy().into_owned());
            let label = sanitize_single_line(&raw_label);
            let active = app
                .current_tab()
                .is_some_and(|t| &t.current_path == fav_path);
            fav_col = fav_col.push(sidebar_btn_owned(
                icon_star().size(15).color(palette.accent_tertiary).into(),
                label,
                collapsed,
                active,
                palette,
                Message::NavigateTo(fav_path.clone()),
                Some(Message::OpenSidebarContextMenu {
                    path: fav_path.clone(),
                    is_favorite: true,
                }),
                Some(fav_path.clone()),
                is_dragging,
                app.drag_hover_sidebar.as_ref(),
            ));
        }
        sections = sections.push(fav_col);
    }

    if let Some(trash_path) = &app.places.trash {
        let active = app
            .current_tab()
            .is_some_and(|t| &t.current_path == trash_path);
        sections = sections.push(sidebar_btn_owned(
            render_place_icon(app, SystemPlaceKind::Trash, icon_trash_2().size(16), 16.0),
            strings.trash.to_owned(),
            collapsed,
            active,
            palette,
            Message::SelectSidebar(SidebarTarget::Trash),
            Some(Message::OpenSidebarContextMenu {
                path: trash_path.clone(),
                is_favorite: false,
            }),
            None,
            is_dragging,
            app.drag_hover_sidebar.as_ref(),
        ));
    }

    let footer_actions = row![
        with_tooltip(
            sidebar_btn_owned(
                icon_settings().size(16).into(),
                strings.preferences.to_owned(),
                collapsed,
                false,
                palette,
                Message::OpenPreferences,
                Some(Message::OpenPreferencesContextMenu),
                None,
                is_dragging,
                app.drag_hover_sidebar.as_ref(),
            ),
            strings.tip_preferences,
            tooltip::Position::Top,
            palette,
        ),
        with_tooltip(
            button(icon_panel_left().size(15))
                .padding([6, 8])
                .style(styles::ghost_button(palette, 8.0))
                .on_press(Message::ToggleSidebar),
            strings.tip_toggle_sidebar,
            tooltip::Position::Top,
            palette,
        ),
    ]
    .spacing(4)
    .align_y(Center);

    container(
        column![
            scrollable(sections)
                .height(Length::Fill)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new()
                        .width(6)
                        .scroller_width(6)
                        .spacing(6),
                )),
            footer_actions,
        ]
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fixed(width))
    .height(Length::Fill)
    .padding(Padding {
        top: 12.0,
        right: 4.0,
        bottom: 12.0,
        left: 8.0,
    })
    .clip(true)
    .style(styles::sidebar_container(palette))
    .into()
}

fn section_header<'a>(label: &'a str, palette: ThemePalette) -> Element<'a, Message> {
    container(
        text(label)
            .size(11)
            .font(FONT_MONO)
            .color(palette.text_muted),
    )
    .padding(Padding::from([2, 10]))
    .into()
}

#[allow(clippy::too_many_arguments)]
fn sidebar_btn_owned<'a>(
    icon: Element<'a, Message>,
    label: String,
    collapsed: bool,
    active: bool,
    palette: ThemePalette,
    msg: Message,
    right_click: Option<Message>,
    drop_target: Option<PathBuf>,
    is_dragging: bool,
    drag_hover_sidebar: Option<&PathBuf>,
) -> Element<'a, Message> {
    let is_drop_hovered = is_dragging
        && drop_target
            .as_ref()
            .is_some_and(|p| drag_hover_sidebar == Some(p));

    let content: Element<'a, Message> = if collapsed {
        row![space::horizontal(), icon, space::horizontal()]
            .align_y(Center)
            .into()
    } else {
        row![
            icon,
            container(
                text(label)
                    .size(13)
                    .font(if active || is_drop_hovered {
                        FONT_UI_SEMIBOLD
                    } else {
                        FONT_UI
                    })
                    .wrapping(text::Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true),
        ]
        .spacing(8)
        .align_y(Center)
        .into()
    };

    let btn = button(content)
        .width(Length::Fill)
        .padding([6, 10])
        .style(styles::sidebar_item_button(palette, active))
        .on_press_maybe((!is_dragging).then_some(msg));

    let wrapped: Element<'a, Message> = if is_drop_hovered {
        container(btn)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.14,
                    ..palette.accent_primary
                })),
                border: Border {
                    color: palette.accent_primary,
                    width: 1.5,
                    radius: 8.0.into(),
                },
                ..Default::default()
            })
            .into()
    } else {
        btn.into()
    };

    if right_click.is_some() || (is_dragging && drop_target.is_some()) {
        let mut area = mouse_area(wrapped);
        if let Some(ctx_msg) = right_click {
            area = area.on_right_press(ctx_msg);
        }
        if is_dragging && let Some(target_path) = drop_target {
            area = area
                .on_enter(Message::DragHoverSidebarEnter(target_path.clone()))
                .on_exit(Message::DragHoverSidebarExit(target_path));
        }
        area.into()
    } else {
        wrapped
    }
}

#[allow(clippy::too_many_arguments)]
fn sidebar_drive_btn<'a>(
    icon: Element<'a, Message>,
    title: String,
    subtitle: Option<String>,
    collapsed: bool,
    active: bool,
    palette: ThemePalette,
    msg: Message,
    context_msg: Message,
    drop_target: Option<PathBuf>,
    is_dragging: bool,
    drag_hover_sidebar: Option<&PathBuf>,
) -> Element<'a, Message> {
    let is_drop_hovered = is_dragging
        && drop_target
            .as_ref()
            .is_some_and(|p| drag_hover_sidebar == Some(p));

    let content: Element<'a, Message> = if collapsed {
        container(icon)
            .width(Length::Fill)
            .align_x(Center)
            .align_y(Center)
            .into()
    } else {
        let title_widget = text(title)
            .size(12.5)
            .font(if active || is_drop_hovered {
                FONT_UI_SEMIBOLD
            } else {
                FONT_UI
            })
            .wrapping(text::Wrapping::None);
        let text_col: Element<'a, Message> = if let Some(sub) = subtitle {
            column![
                title_widget,
                text(sub)
                    .size(10.5)
                    .font(FONT_UI)
                    .color(palette.text_muted)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(1)
            .width(Length::Fill)
            .into()
        } else {
            title_widget.into()
        };
        row![icon, container(text_col).width(Length::Fill).clip(true)]
            .spacing(9)
            .align_y(Center)
            .width(Length::Fill)
            .into()
    };

    let btn = button(content)
        .width(Length::Fill)
        .padding(if collapsed { [8, 0] } else { [5, 10] })
        .style(styles::sidebar_item_button(palette, active))
        .on_press_maybe((!is_dragging).then_some(msg));

    let wrapped: Element<'a, Message> = if is_drop_hovered {
        container(btn)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.14,
                    ..palette.accent_primary
                })),
                border: Border {
                    color: palette.accent_primary,
                    width: 1.5,
                    radius: 8.0.into(),
                },
                ..Default::default()
            })
            .into()
    } else {
        btn.into()
    };

    let mut area = mouse_area(wrapped).on_right_press(context_msg);
    if is_dragging && let Some(target_path) = drop_target {
        area = area
            .on_enter(Message::DragHoverSidebarEnter(target_path.clone()))
            .on_exit(Message::DragHoverSidebarExit(target_path));
    }
    area.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use compact_str::CompactString;
    use fm_core::{DriveInfo, DriveKind};
    use std::path::PathBuf;

    #[test]
    fn clamps_sidebar_width_within_allowed_bounds() {
        assert_eq!(clamp_sidebar_width(120.0), SIDEBAR_WIDTH_MIN);
        assert_eq!(clamp_sidebar_width(640.0), SIDEBAR_WIDTH_MAX);
        assert_eq!(clamp_sidebar_width(305.0), 305.0);
        assert_eq!(clamp_sidebar_width(f32::NAN), Spacing::SIDEBAR_WIDTH);
    }

    #[test]
    fn formats_drive_subtitles_with_selective_disambiguation_and_rich_tooltip() {
        let strings = Strings::for_language(fm_core::Language::PtBr);
        let drive_a = DriveInfo {
            label: CompactString::new("Download"),
            mount_path: PathBuf::new(),
            device_path: Some(PathBuf::from("/dev/sdc1")),
            model: Some(CompactString::new("ST1000DM010")),
            fs_type: Some(CompactString::new("ntfs")),
            kind: DriveKind::SecondaryDisk,
            is_mounted: false,
            can_unmount: false,
            is_ejectable: false,
            is_disk_image: false,
            total_bytes_hint: Some(1_000_200_994_816),
            space: None,
        };
        let drive_b = DriveInfo {
            label: CompactString::new("Downloads"),
            mount_path: PathBuf::new(),
            device_path: Some(PathBuf::from("/dev/sdd2")),
            model: None,
            fs_type: Some(CompactString::new("ntfs")),
            kind: DriveKind::SecondaryDisk,
            is_mounted: false,
            can_unmount: false,
            is_ejectable: false,
            is_disk_image: false,
            total_bytes_hint: Some(1_000_186_314_752),
            space: None,
        };
        let unique = DriveInfo {
            label: CompactString::new("Backup"),
            mount_path: PathBuf::new(),
            device_path: Some(PathBuf::from("/dev/sde1")),
            model: None,
            fs_type: Some(CompactString::new("ext4")),
            kind: DriveKind::SecondaryDisk,
            is_mounted: false,
            can_unmount: false,
            is_ejectable: false,
            is_disk_image: false,
            total_bytes_hint: Some(480_102_055_936),
            space: None,
        };
        let all = [drive_a.clone(), drive_b, unique.clone()];

        let sub_ambig = format_drive_subtitle(&drive_a, &all, strings).expect("subtitle");
        assert!(sub_ambig.contains("sdc1"));
        assert!(sub_ambig.contains(strings.unmounted_label));

        let sub_unique = format_drive_subtitle(&unique, &all, strings).expect("subtitle");
        assert!(!sub_unique.contains("sde1"));
        assert!(sub_unique.contains(strings.unmounted_label));

        let tip = format_drive_tooltip(&drive_a, strings);
        assert!(tip.contains("Download — ST1000DM010"));
        assert!(tip.contains("/dev/sdc1"));
        assert!(tip.contains("NTFS"));
        assert!(tip.contains(strings.drive_click_to_mount));
    }
}
