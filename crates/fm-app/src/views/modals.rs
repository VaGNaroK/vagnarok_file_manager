use std::path::Path;

use fm_core::{
    AccentColorPreset, ConflictPolicy, DIR_FILTER_SENTINEL, DarkStylePreset, FileEntry,
    IconThemeMode, Language, ListDensity, OpenWithApp, PermissionsMeta, SortDirection, SortField,
    Strings, SurfaceTintPreset, ThemePreset, UiFontPreset, ViewMode, WindowDecorationsMode,
    format_bytes, is_posix_executable, toggle_posix_executable_mode,
};
use fm_theme::{
    FONT_MONO, FONT_MONO_BOLD, FONT_UI, FONT_UI_BOLD, FONT_UI_SEMIBOLD, ThemePalette,
    accent_swatch_color, font_for_ui_preset, styles,
};
use iced::Alignment::Center;
use iced::widget::{
    Space, button, column, container, image, mouse_area, opaque, pick_list, row, scrollable,
    slider, space, stack, text, text_input, toggler, tooltip,
};
use iced::{Background, Border, Color, Element, Length, Padding, border::Radius, mouse, window};
use lucide_icons::iced::{
    icon_archive, icon_arrow_down, icon_arrow_left, icon_arrow_up, icon_arrow_up_from_line,
    icon_check, icon_check_square, icon_chevron_right, icon_clipboard_copy, icon_clipboard_paste,
    icon_clock, icon_copy, icon_disc_3, icon_download, icon_external_link, icon_eye,
    icon_file_archive, icon_file_plus, icon_file_text, icon_filter, icon_folder, icon_folder_plus,
    icon_hard_drive, icon_image, icon_info, icon_layout_grid, icon_link_2, icon_list, icon_lock,
    icon_monitor, icon_pencil, icon_plug, icon_plus, icon_power, icon_refresh_cw, icon_rotate_ccw,
    icon_scissors, icon_search, icon_send, icon_settings, icon_shield_alert, icon_shield_check,
    icon_sliders_horizontal, icon_star, icon_star_off, icon_terminal, icon_trash_2, icon_upload,
    icon_x,
};

use crate::app::{
    ActiveDialog, App, ContextMenuKind, ContextMenuState, Message, PreferencesTab, PropertiesTab,
    PropertiesWindowState, TextInputMenuState, TextInputTarget, UndoAction, dialog_input_id,
    effective_properties_modal_rect, filter_ext_input_id, open_with_props_type_key,
    properties_name_input_id, resolve_open_in_new_tab_targets,
};
use crate::archive_jobs::ArchiveUiMsg;
use crate::disk_analyzer::DiskAnalyzerMsg;
use crate::duplicate_finder::DuplicateFinderMsg;
use crate::telegram_drive::{TelegramClipboardMode, TelegramDriveMsg};
use crate::views::{
    floating_window_at, modal_overlay_backdrop, render_entry_icon, sanitize_single_line,
    with_tooltip, wrap_text_input_context_menu,
};

fn dialog_error_banner<'a>(
    error: Option<&'a str>,
    palette: ThemePalette,
) -> Option<Element<'a, Message>> {
    let msg = error?;
    Some(
        container(
            row![
                icon_shield_alert().size(13).color(palette.status_error),
                text(msg)
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.status_error),
            ]
            .spacing(8)
            .align_y(Center),
        )
        .width(Length::Fill)
        .padding([8, 10])
        .style(move |_| {
            styles::panel_surface(
                Color {
                    a: 0.12,
                    ..palette.status_error
                },
                Color {
                    a: 0.35,
                    ..palette.status_error
                },
                8.0,
            )
        })
        .into(),
    )
}

pub fn dialog_modal<'a>(
    dialog: &'a ActiveDialog,
    window_id: window::Id,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let body: Element<'a, Message> = match dialog {
        ActiveDialog::CreateItem {
            is_dir,
            name,
            error,
        } => {
            let folder_pill = button(
                row![
                    icon_folder_plus().size(13),
                    text(strings.new_folder).size(12)
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([6, 12])
            .style(styles::tab_button(palette, *is_dir))
            .on_press(Message::DialogSetCreateIsDir(true));

            let file_pill = button(
                row![icon_file_plus().size(13), text(strings.new_file).size(12)]
                    .spacing(6)
                    .align_y(Center),
            )
            .padding([6, 12])
            .style(styles::tab_button(palette, !*is_dir))
            .on_press(Message::DialogSetCreateIsDir(false));

            let input = container(wrap_text_input_context_menu(
                text_input(strings.name_label, name)
                    .id(dialog_input_id())
                    .on_input(Message::DialogInputChanged)
                    .on_submit(Message::SubmitDialog)
                    .size(13)
                    .padding([6, 10])
                    .style(styles::search_input_style(palette))
                    .into(),
                window_id,
                TextInputTarget::DialogInput,
                name.clone(),
            ))
            .padding([2, 6])
            .style(move |_| styles::panel_surface(palette.surface_low, palette.accent_border, 8.0));

            let actions = row![
                space::horizontal(),
                button(text(strings.cancel).size(12))
                    .padding([6, 14])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::CloseDialog),
                button(text(strings.create).size(12).font(FONT_UI_SEMIBOLD))
                    .padding([6, 16])
                    .style(styles::pill_primary_button(palette))
                    .on_press(Message::SubmitDialog),
            ]
            .spacing(8)
            .align_y(Center);

            let mut col = column![
                row![
                    text(if *is_dir {
                        strings.new_folder
                    } else {
                        strings.new_file
                    })
                    .size(15)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                    space::horizontal(),
                    button(icon_x().size(14))
                        .padding([4, 6])
                        .style(styles::ghost_button(palette, 6.0))
                        .on_press(Message::CloseDialog),
                ]
                .align_y(Center),
                row![folder_pill, file_pill].spacing(8),
                input,
            ]
            .spacing(14);
            if let Some(err_box) = dialog_error_banner(error.as_deref(), palette) {
                col = col.push(err_box);
            }
            col.push(actions).into()
        }
        ActiveDialog::Rename {
            src: _,
            name,
            error,
        } => {
            let input = container(wrap_text_input_context_menu(
                text_input(strings.name_label, name)
                    .id(dialog_input_id())
                    .on_input(Message::DialogInputChanged)
                    .on_submit(Message::SubmitDialog)
                    .size(13)
                    .padding([6, 10])
                    .style(styles::search_input_style(palette))
                    .into(),
                window_id,
                TextInputTarget::DialogInput,
                name.clone(),
            ))
            .padding([2, 6])
            .style(move |_| styles::panel_surface(palette.surface_low, palette.accent_border, 8.0));

            let actions = row![
                space::horizontal(),
                button(text(strings.cancel).size(12))
                    .padding([6, 14])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::CloseDialog),
                button(text(strings.confirm).size(12).font(FONT_UI_SEMIBOLD))
                    .padding([6, 16])
                    .style(styles::pill_primary_button(palette))
                    .on_press(Message::SubmitDialog),
            ]
            .spacing(8)
            .align_y(Center);

            let mut col = column![
                row![
                    icon_pencil().size(15).color(palette.accent_primary),
                    text(strings.rename)
                        .size(15)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    space::horizontal(),
                    button(icon_x().size(14))
                        .padding([4, 6])
                        .style(styles::ghost_button(palette, 6.0))
                        .on_press(Message::CloseDialog),
                ]
                .spacing(8)
                .align_y(Center),
                input,
            ]
            .spacing(14);
            if let Some(err_box) = dialog_error_banner(error.as_deref(), palette) {
                col = col.push(err_box);
            }
            col.push(actions).into()
        }
        ActiveDialog::ConfirmDelete {
            paths,
            permanent,
            in_vault,
        } => {
            let effective_permanent = *permanent || *in_vault;
            let title = if effective_permanent {
                strings.delete_permanent
            } else {
                strings.move_to_trash
            };
            let warn = if *in_vault {
                strings.vault_confirm_delete_msg
            } else if effective_permanent {
                strings.confirm_delete_msg
            } else {
                strings.confirm_trash_msg
            };

            let mut list_preview = column![].spacing(4);
            for p in paths.iter().take(6) {
                let label = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.to_string_lossy().into_owned());
                list_preview = list_preview.push(
                    text(format!("• {label}"))
                        .size(12)
                        .font(FONT_MONO)
                        .color(palette.text_secondary),
                );
            }
            if paths.len() > 6 {
                list_preview = list_preview.push(
                    text(format!("+ {} ...", paths.len() - 6))
                        .size(11)
                        .font(FONT_MONO)
                        .color(palette.text_muted),
                );
            }

            let actions = row![
                space::horizontal(),
                button(text(strings.cancel).size(12))
                    .padding([6, 14])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::CloseDialog),
                button(text(strings.confirm).size(12).font(FONT_UI_SEMIBOLD))
                    .padding([6, 16])
                    .style(styles::pill_primary_button(palette))
                    .on_press(Message::SubmitDialog),
            ]
            .spacing(8)
            .align_y(Center);

            column![
                row![
                    icon_trash_2().size(16).color(if effective_permanent {
                        palette.status_error
                    } else {
                        palette.accent_primary
                    }),
                    text(title)
                        .size(15)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    space::horizontal(),
                    button(icon_x().size(14))
                        .padding([4, 6])
                        .style(styles::ghost_button(palette, 6.0))
                        .on_press(Message::CloseDialog),
                ]
                .spacing(8)
                .align_y(Center),
                text(warn).size(13).font(FONT_UI).color(if *permanent {
                    palette.status_error
                } else {
                    palette.text_secondary
                }),
                container(list_preview)
                    .width(Length::Fill)
                    .padding(10)
                    .style(move |_| styles::panel_surface(
                        palette.surface_low,
                        palette.border,
                        8.0
                    )),
                actions,
            ]
            .spacing(12)
            .into()
        }
        ActiveDialog::ConfirmEmptyTrash => {
            let actions = row![
                space::horizontal(),
                button(text(strings.cancel).size(12))
                    .padding([6, 14])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::CloseDialog),
                button(text(strings.empty_trash).size(12).font(FONT_UI_SEMIBOLD))
                    .padding([6, 16])
                    .style(styles::pill_primary_button(palette))
                    .on_press(Message::SubmitDialog),
            ]
            .spacing(8)
            .align_y(Center);

            column![
                row![
                    icon_trash_2().size(16).color(palette.status_error),
                    text(strings.empty_trash)
                        .size(15)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    space::horizontal(),
                    button(icon_x().size(14))
                        .padding([4, 6])
                        .style(styles::ghost_button(palette, 6.0))
                        .on_press(Message::CloseDialog),
                ]
                .spacing(8)
                .align_y(Center),
                text(strings.confirm_empty_trash_msg)
                    .size(13)
                    .font(FONT_UI)
                    .color(palette.status_error),
                actions,
            ]
            .spacing(12)
            .into()
        }
        ActiveDialog::Conflict {
            mode: _,
            sources,
            dest_dir: _,
            conflicts,
        } => {
            let mut list_preview = column![].spacing(4);
            for p in sources.iter().take(5) {
                let label = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.to_string_lossy().into_owned());
                list_preview = list_preview.push(
                    text(format!("• {label}"))
                        .size(12)
                        .font(FONT_MONO)
                        .color(palette.text_secondary),
                );
            }
            if sources.len() > 5 {
                list_preview = list_preview.push(
                    text(format!("+ {} ...", sources.len() - 5))
                        .size(11)
                        .font(FONT_MONO)
                        .color(palette.text_muted),
                );
            }

            let actions = column![
                row![
                    button(
                        text(strings.conflict_rename)
                            .size(12)
                            .font(FONT_UI_SEMIBOLD),
                    )
                    .width(Length::Fill)
                    .padding([8, 12])
                    .style(styles::pill_primary_button(palette))
                    .on_press(Message::ResolveConflict(ConflictPolicy::RenameAuto)),
                ],
                row![
                    button(text(strings.conflict_overwrite).size(12))
                        .width(Length::Fill)
                        .padding([7, 12])
                        .style(styles::pill_secondary_button(palette))
                        .on_press(Message::ResolveConflict(ConflictPolicy::Overwrite)),
                    button(text(strings.conflict_skip).size(12))
                        .width(Length::Fill)
                        .padding([7, 12])
                        .style(styles::pill_secondary_button(palette))
                        .on_press(Message::ResolveConflict(ConflictPolicy::Skip)),
                ]
                .spacing(8),
                row![
                    space::horizontal(),
                    button(text(strings.cancel).size(12))
                        .padding([6, 14])
                        .style(styles::ghost_button(palette, 8.0))
                        .on_press(Message::CloseDialog),
                ],
            ]
            .spacing(8);

            column![
                row![
                    text(format!("{} ({conflicts})", strings.conflict_title))
                        .size(15)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    space::horizontal(),
                    button(icon_x().size(14))
                        .padding([4, 6])
                        .style(styles::ghost_button(palette, 6.0))
                        .on_press(Message::CloseDialog),
                ]
                .align_y(Center),
                text(strings.conflict_msg)
                    .size(13)
                    .font(FONT_UI)
                    .color(palette.text_secondary),
                container(list_preview)
                    .width(Length::Fill)
                    .padding(10)
                    .style(move |_| styles::panel_surface(
                        palette.surface_low,
                        palette.border,
                        8.0
                    )),
                actions,
            ]
            .spacing(12)
            .into()
        }
        ActiveDialog::FileInUse {
            op,
            report,
            rechecking,
        } => {
            let desc = match op.kind() {
                fm_core::LockBlockedOperation::Delete { .. } => strings.file_in_use_desc_delete,
                fm_core::LockBlockedOperation::Rename => strings.file_in_use_desc_rename,
                fm_core::LockBlockedOperation::Move => strings.file_in_use_desc_move,
            };

            let fallback_roots = op.target_paths();
            let roots_iter: &[std::path::PathBuf] = if !report.locked_roots.is_empty() {
                &report.locked_roots
            } else {
                &fallback_roots
            };

            let mut locked_items_col = column![
                text(strings.file_in_use_items_label)
                    .size(11)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_muted),
            ]
            .spacing(4);
            for p in roots_iter.iter().take(4) {
                let label = p
                    .file_name()
                    .map(|n| sanitize_single_line(&n.to_string_lossy()))
                    .unwrap_or_else(|| sanitize_single_line(&p.to_string_lossy()));
                locked_items_col = locked_items_col.push(
                    text(format!("• {label}"))
                        .size(12)
                        .font(FONT_MONO)
                        .color(palette.text_primary),
                );
            }
            if roots_iter.len() > 4 {
                locked_items_col = locked_items_col.push(
                    text(format!("+ {} ...", roots_iter.len() - 4))
                        .size(11)
                        .font(FONT_MONO)
                        .color(palette.text_muted),
                );
            }

            let mut holders_col = column![
                text(strings.file_in_use_holders_label)
                    .size(11)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_muted),
            ]
            .spacing(6);

            if report.holders.is_empty() {
                holders_col = holders_col.push(
                    text(strings.file_in_use_unknown_holder)
                        .size(12)
                        .font(FONT_UI)
                        .color(palette.text_secondary),
                );
            } else {
                let mut rows = column![].spacing(6);
                for holder in &report.holders {
                    let kind_label = match holder.kind {
                        fm_core::LockHolderKind::Application => strings.file_in_use_kind_app,
                        fm_core::LockHolderKind::Service => strings.file_in_use_kind_service,
                        fm_core::LockHolderKind::SystemOrUnknown => strings.file_in_use_kind_system,
                    };
                    let badge = container(
                        text(kind_label)
                            .size(10)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.accent_primary),
                    )
                    .padding([2, 6])
                    .style(styles::badge_container(
                        palette.accent_surface,
                        palette.accent_border,
                        palette.accent_primary,
                        6.0,
                    ));
                    let subtitle = if holder.process_name.as_str() != holder.display_name.as_str() {
                        format!("{} · PID {}", holder.process_name, holder.pid)
                    } else {
                        format!("PID {}", holder.pid)
                    };
                    rows = rows.push(
                        row![
                            column![
                                text(sanitize_single_line(holder.display_name.as_str()))
                                    .size(12)
                                    .font(FONT_UI_SEMIBOLD)
                                    .color(palette.text_primary),
                                text(subtitle)
                                    .size(11)
                                    .font(FONT_MONO)
                                    .color(palette.text_muted),
                            ]
                            .spacing(1)
                            .width(Length::Fill),
                            badge,
                        ]
                        .spacing(8)
                        .align_y(Center),
                    );
                }
                holders_col = holders_col.push(
                    scrollable(rows)
                        .direction(scrollable::Direction::Vertical(
                            scrollable::Scrollbar::new().width(5).scroller_width(5),
                        ))
                        .height(Length::Shrink)
                        .width(Length::Fill),
                );
            }

            let mut retry_btn = button(
                row![
                    icon_rotate_ccw().size(13),
                    text(if *rechecking {
                        strings.loading
                    } else {
                        strings.file_in_use_retry
                    })
                    .size(12)
                    .font(FONT_UI_SEMIBOLD),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([7, 14])
            .style(styles::pill_primary_button(palette));
            if !*rechecking {
                retry_btn = retry_btn.on_press(Message::RetryLockedOp);
            }

            let mut action_buttons = row![
                button(text(strings.cancel).size(12))
                    .padding([7, 14])
                    .style(styles::ghost_button(palette, 8.0))
                    .on_press(Message::CloseDialog),
                space::horizontal(),
            ]
            .spacing(8)
            .align_y(Center);

            if op.without_locked(report).is_some() {
                action_buttons = action_buttons.push(
                    button(text(strings.file_in_use_skip_locked).size(12))
                        .padding([7, 12])
                        .style(styles::pill_secondary_button(palette))
                        .on_press(Message::SkipLockedOp),
                );
            }
            action_buttons = action_buttons.push(retry_btn);

            column![
                row![
                    icon_lock().size(16).color(palette.accent_primary),
                    text(strings.file_in_use_title)
                        .size(15)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    space::horizontal(),
                    button(icon_x().size(14))
                        .padding([4, 6])
                        .style(styles::ghost_button(palette, 6.0))
                        .on_press(Message::CloseDialog),
                ]
                .spacing(8)
                .align_y(Center),
                text(desc)
                    .size(13)
                    .font(FONT_UI)
                    .color(palette.text_secondary),
                container(locked_items_col)
                    .width(Length::Fill)
                    .padding(10)
                    .style(move |_| styles::panel_surface(
                        palette.surface_low,
                        palette.border,
                        8.0
                    )),
                container(holders_col)
                    .width(Length::Fill)
                    .max_height(180.0)
                    .padding(10)
                    .style(move |_| styles::panel_surface(
                        palette.surface_low,
                        palette.border,
                        8.0
                    )),
                action_buttons,
            ]
            .spacing(12)
            .into()
        }
    };

    let card = container(column![body].width(Length::Fixed(460.0)))
        .padding(20)
        .style(styles::modal_card(palette));

    modal_overlay_backdrop(card)
}

pub fn properties_modal_overlay<'a>(
    app: &'a App,
    win_id: window::Id,
    props: &'a PropertiesWindowState,
    is_topmost: bool,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let (x, y, modal_w, modal_h) = effective_properties_modal_rect(app, props);
    let card = container(properties_window_view(app, win_id, props, palette, strings))
        .width(Length::Fixed(modal_w))
        .height(Length::Fixed(modal_h))
        .clip(true)
        .style(move |theme| {
            let mut style = styles::modal_card(palette)(theme);
            if is_topmost {
                style.border.color = palette.accent_border;
                style.border.width = 1.5;
            }
            style
        });

    floating_window_at(card, x, y, win_id, is_topmost)
}

pub fn properties_window_view<'a>(
    app: &'a App,
    win_id: window::Id,
    props: &'a PropertiesWindowState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let entry = &props.entry;
    let is_dir = entry.kind.is_dir_like();
    let is_multi = props.is_multi();
    let is_archive = props.is_archive();
    let is_locked_vault = props.is_locked_vault();
    let dirty = props.is_dirty();

    // 1. Cabeçalho arrastável da janela flutuante
    let header_title = if let Some(multi) = &props.multi {
        format!(
            "{}{}",
            strings.properties_header_prefix,
            strings.format_items_count(multi.paths.len())
        )
    } else {
        format!(
            "{}{}",
            strings.properties_header_prefix,
            sanitize_single_line(entry.name.as_str())
        )
    };
    let drag_header = mouse_area(
        row![
            container(icon_info().size(15).color(palette.accent_primary))
                .padding(6)
                .style(move |_| styles::panel_surface(
                    palette.accent_surface,
                    palette.accent_border,
                    8.0
                )),
            container(
                text(header_title)
                    .size(15)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary)
                    .wrapping(text::Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true),
        ]
        .spacing(10)
        .align_y(Center),
    )
    .interaction(
        if app
            .dragging_properties_modal
            .is_some_and(|(id, _, _, _)| id == win_id)
        {
            mouse::Interaction::Grabbing
        } else {
            mouse::Interaction::Grab
        },
    )
    .on_press(Message::DragPropertiesWindow(win_id));

    let header = row![
        container(drag_header).width(Length::Fill),
        button(icon_x().size(14))
            .padding([5, 7])
            .style(styles::ghost_button(palette, 6.0))
            .on_press(Message::ClosePropertiesWindow(win_id)),
    ]
    .spacing(8)
    .align_y(Center);

    // 2. Barra de abas (Geral | Segurança | Histórico | Metadados | Permissões)
    let tab_item = |tab: PropertiesTab, label: &'a str| {
        modal_tab_button(
            label,
            props.active_tab == tab,
            palette,
            Message::PropertiesSelectTab(win_id, tab),
        )
    };

    let mut tabs_row = row![tab_item(PropertiesTab::General, strings.prop_tab_general)]
        .spacing(4)
        .width(Length::Fill);

    if !is_multi {
        tabs_row = tabs_row
            .push(tab_item(PropertiesTab::Security, strings.prop_tab_security))
            .push(tab_item(PropertiesTab::History, strings.prop_tab_history))
            .push(tab_item(PropertiesTab::Metadata, strings.prop_tab_metadata))
            .push(tab_item(
                PropertiesTab::Permissions,
                strings.prop_tab_permissions,
            ));
    }

    if props.supports_open_with() {
        tabs_row = tabs_row.push(tab_item(
            PropertiesTab::OpenWith,
            strings.prop_tab_open_with,
        ));
    }

    let tab_bar = column![
        tabs_row,
        container(Space::new().width(Length::Fill).height(1)).style(styles::divider_line(palette)),
    ];

    // 3. Conteúdo da aba ativa
    let tab_body: Element<'a, Message> = match props.active_tab {
        PropertiesTab::General => {
            properties_general_tab(app, win_id, props, palette, strings, is_dir)
        }
        PropertiesTab::Security
        | PropertiesTab::History
        | PropertiesTab::Metadata
        | PropertiesTab::Permissions
            if is_locked_vault =>
        {
            let vault_root = props
                .locked_vault_root
                .as_deref()
                .unwrap_or(entry.path.as_path());
            properties_locked_vault_card(vault_root, palette, strings)
        }
        PropertiesTab::Security => properties_security_tab(props, palette, strings, is_dir),
        PropertiesTab::History => properties_history_tab(props, palette, strings),
        PropertiesTab::Metadata => properties_metadata_tab(props, palette, strings, is_dir),
        PropertiesTab::Permissions => properties_permissions_tab(win_id, props, palette, strings),
        PropertiesTab::OpenWith => properties_open_with_tab(app, win_id, props, palette, strings),
    };

    // 4. Rodapé (Confirmar | Cancelar | Aplicar)
    let status_hint: Element<'a, Message> = if is_locked_vault {
        let amber = Color::from_rgb8(217, 119, 6);
        row![
            icon_lock().size(12).color(amber),
            text(strings.vault_locked_label)
                .size(11)
                .font(FONT_UI_SEMIBOLD)
                .color(amber),
        ]
        .spacing(6)
        .align_y(Center)
        .into()
    } else if is_archive {
        text(strings.prop_archive_notice)
            .size(11)
            .font(FONT_UI)
            .color(palette.text_muted)
            .into()
    } else if dirty {
        text(strings.prop_pending_changes)
            .size(11)
            .font(FONT_UI_SEMIBOLD)
            .color(palette.accent_primary)
            .into()
    } else {
        Space::new().width(0).height(0).into()
    };

    let confirm_btn = button(text(strings.prop_confirm).size(12).font(FONT_UI_SEMIBOLD))
        .padding([7, 16])
        .style(styles::pill_primary_button(palette))
        .on_press_maybe((!props.applying).then_some(Message::PropertiesApply {
            window_id: win_id,
            close_after: true,
        }));

    let cancel_btn = button(text(strings.cancel).size(12).font(FONT_UI))
        .padding([7, 16])
        .style(styles::pill_secondary_button(palette))
        .on_press(Message::PropertiesCancel(win_id));

    let apply_active = dirty && !props.applying;
    let apply_btn = button(text(strings.prop_apply).size(12).font(if apply_active {
        FONT_UI_SEMIBOLD
    } else {
        FONT_UI
    }))
    .padding([7, 16])
    .style(move |theme, status| {
        if apply_active {
            styles::pill_primary_button(palette)(theme, status)
        } else {
            button::Style {
                background: Some(Background::Color(palette.surface_high)),
                text_color: palette.text_muted,
                border: Border {
                    color: palette.border,
                    width: 1.0,
                    radius: Radius::from(9999.0),
                },
                ..Default::default()
            }
        }
    })
    .on_press_maybe(apply_active.then_some(Message::PropertiesApply {
        window_id: win_id,
        close_after: false,
    }));

    let resize_grip = mouse_area(
        container(
            column![
                row![Space::new().width(6).height(2), grip_dot(palette),].spacing(2),
                row![
                    Space::new().width(2).height(2),
                    grip_dot(palette),
                    grip_dot(palette),
                ]
                .spacing(2),
                row![grip_dot(palette), grip_dot(palette), grip_dot(palette),].spacing(2),
            ]
            .spacing(2),
        )
        .padding([4, 4]),
    )
    .interaction(mouse::Interaction::ResizingDiagonallyDown)
    .on_press(Message::StartPropertiesResize(win_id));

    let close_only_btn = button(text(strings.close).size(12).font(FONT_UI_SEMIBOLD))
        .padding([7, 16])
        .style(styles::pill_secondary_button(palette))
        .on_press(Message::ClosePropertiesWindow(win_id));

    let footer_buttons = if is_locked_vault {
        row![close_only_btn].spacing(8)
    } else if is_multi {
        row![confirm_btn].spacing(8)
    } else {
        row![confirm_btn, cancel_btn, apply_btn].spacing(8)
    };

    let footer = row![
        status_hint,
        space::horizontal(),
        footer_buttons,
        resize_grip,
    ]
    .spacing(6)
    .align_y(Center);

    let body_slot: Element<'a, Message> = if props.active_tab == PropertiesTab::OpenWith
        || (props.active_tab == PropertiesTab::Permissions && props.ntfs_acl_draft.is_some())
    {
        container(tab_body)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        container(
            scrollable(container(tab_body).width(Length::Fill).padding(Padding {
                top: 0.0,
                right: 8.0,
                bottom: 0.0,
                left: 0.0,
            }))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new()
                    .width(6)
                    .scroller_width(6)
                    .spacing(4),
            ))
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    };

    container(
        column![
            header,
            tab_bar,
            body_slot,
            container(Space::new().width(Length::Fill).height(1))
                .style(styles::divider_line(palette)),
            footer,
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(18)
    .into()
}

fn grip_dot<'a>(palette: ThemePalette) -> Element<'a, Message> {
    container(Space::new().width(2).height(2))
        .style(move |_| container::Style {
            background: Some(Background::Color(palette.text_muted)),
            border: Border {
                radius: Radius::from(1.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

fn properties_locked_vault_card<'a>(
    vault_root: &Path,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let amber = Color::from_rgb8(217, 119, 6);
    let unlock_target = vault_root.to_path_buf();
    container(
        column![
            container(icon_lock().size(28).color(amber))
                .width(Length::Fixed(56.0))
                .height(Length::Fixed(56.0))
                .align_x(Center)
                .align_y(Center)
                .style(move |_| styles::panel_surface(
                    Color { a: 0.14, ..amber },
                    Color { a: 0.38, ..amber },
                    14.0,
                )),
            text(strings.vault_locked_label)
                .size(15)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary),
            text(strings.vault_props_locked_notice)
                .size(12.5)
                .font(FONT_UI)
                .color(palette.text_secondary),
            text(strings.vault_ram_session_note)
                .size(11.5)
                .font(FONT_UI)
                .color(palette.text_muted),
            button(
                row![
                    icon_lock().size(13),
                    text(strings.vault_unlock_btn)
                        .size(12.5)
                        .font(FONT_UI_SEMIBOLD),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([8, 16])
            .style(styles::pill_primary_button(palette))
            .on_press(Message::NavigateTo(unlock_target)),
        ]
        .spacing(12)
        .align_x(Center)
        .max_width(400),
    )
    .width(Length::Fill)
    .padding(24)
    .align_x(Center)
    .align_y(Center)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 12.0))
    .into()
}

fn properties_general_tab<'a>(
    app: &'a App,
    win_id: window::Id,
    props: &'a PropertiesWindowState,
    palette: ThemePalette,
    strings: Strings,
    is_dir: bool,
) -> Element<'a, Message> {
    let entry = &props.entry;
    let multi = props.multi.as_ref();
    let is_multi = multi.is_some();
    let is_archive = props.is_archive();
    let is_locked_vault = props.is_locked_vault();
    let hero_icon: Element<'a, Message> = if let Some(m) = multi {
        if m.file_count == 0 {
            icon_folder().size(28).color(palette.accent_primary).into()
        } else if m.dir_count == 0 {
            icon_file_text()
                .size(28)
                .color(palette.accent_primary)
                .into()
        } else {
            icon_check_square()
                .size(26)
                .color(palette.accent_primary)
                .into()
        }
    } else {
        render_entry_icon(app, entry, palette, 28.0)
    };

    // Caixa Hero (ícone 52x52 + nome / resumo de seleção)
    let icon_tile = container(hero_icon)
        .width(Length::Fixed(52.0))
        .height(Length::Fixed(52.0))
        .align_x(Center)
        .align_y(Center)
        .style(move |_| styles::panel_surface(palette.accent_surface, palette.accent_border, 10.0));

    let name_control: Element<'a, Message> = if let Some(m) = multi {
        text(strings.format_items_count(m.paths.len()))
            .size(16)
            .font(FONT_UI_SEMIBOLD)
            .color(palette.text_primary)
            .wrapping(text::Wrapping::None)
            .into()
    } else if is_archive || is_locked_vault {
        text(sanitize_single_line(entry.name.as_str()))
            .size(16)
            .font(FONT_UI_SEMIBOLD)
            .color(palette.text_primary)
            .wrapping(text::Wrapping::None)
            .into()
    } else {
        wrap_text_input_context_menu(
            text_input("", &props.draft_name)
                .id(properties_name_input_id(win_id))
                .size(15)
                .padding([8, 12])
                .style(move |_, status| {
                    let border_color = match status {
                        text_input::Status::Focused { .. } => palette.accent_primary,
                        text_input::Status::Hovered => palette.border_strong,
                        _ => Color::TRANSPARENT,
                    };
                    text_input::Style {
                        background: Background::Color(palette.surface_lowest),
                        border: Border {
                            color: border_color,
                            width: 1.0,
                            radius: Radius::from(8.0),
                        },
                        icon: palette.text_muted,
                        placeholder: palette.text_muted,
                        value: palette.text_primary,
                        selection: styles::text_selection_color(palette),
                    }
                })
                .on_input(move |val| Message::PropertiesNameChanged(win_id, val))
                .on_submit(Message::PropertiesApply {
                    window_id: win_id,
                    close_after: true,
                })
                .into(),
            win_id,
            TextInputTarget::PropertiesName(win_id),
            props.draft_name.clone(),
        )
    };

    let hero_box = container(
        row![icon_tile, container(name_control).width(Length::Fill),]
            .spacing(12)
            .align_y(Center),
    )
    .width(Length::Fill)
    .padding(10)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 12.0));

    // Grade de metadados em 2 colunas
    let kind_desc = if let Some(m) = multi {
        if m.dir_count > 0 && m.file_count > 0 {
            format!(
                "{}, {}",
                strings.format_folders_count(m.dir_count),
                strings.format_files_count(m.file_count)
            )
        } else if m.dir_count > 0 {
            strings.format_folders_count(m.dir_count)
        } else {
            strings.format_files_count(m.file_count)
        }
    } else if is_locked_vault {
        strings.vault_locked_label.to_owned()
    } else {
        strings.describe_entry_kind(entry)
    };
    let mime_desc = if is_locked_vault {
        strings.vault_metadata_hidden.to_owned()
    } else {
        props
            .telemetry
            .as_ref()
            .and_then(|t| t.mime_type.as_ref())
            .map(|m| m.to_string())
            .unwrap_or_else(|| {
                if is_dir {
                    "inode/directory".to_owned()
                } else if let Some(ext) = &entry.extension {
                    format!(".{}", ext.to_ascii_lowercase())
                } else {
                    "application/octet-stream".to_owned()
                }
            })
    };

    let parent_path = multi
        .map(|m| m.common_parent.as_path())
        .unwrap_or_else(|| entry.path.parent().unwrap_or(&entry.path));
    let parent_str = sanitize_single_line(&parent_path.to_string_lossy());
    let copy_path_target = multi
        .map(|m| m.common_parent.clone())
        .unwrap_or_else(|| entry.path.clone());

    let uses_recursive_size = is_dir || is_multi;
    let (size_short, size_exact, size_ratio): (String, String, f32) = if is_locked_vault {
        (strings.vault_metadata_hidden.to_owned(), String::new(), 0.0)
    } else if uses_recursive_size {
        if props.size_loading {
            (strings.prop_calculating.to_owned(), String::new(), 0.35)
        } else if let Some(sz) = props.recursive_size {
            let prefix = if sz.truncated { ">" } else { "" };
            let short = format!("{prefix}{}", format_bytes(sz.total_bytes));
            let exact = strings.format_exact_bytes(sz.total_bytes);
            let ratio = if sz.total_bytes == 0 {
                0.0
            } else {
                props
                    .volume_space
                    .as_ref()
                    .filter(|vs| vs.total_bytes > 0)
                    .map(|vs| {
                        (sz.total_bytes as f64 / vs.total_bytes as f64).clamp(0.02, 1.0) as f32
                    })
                    .unwrap_or_else(|| size_bar_ratio(sz.total_bytes))
            };
            (short, exact, ratio)
        } else {
            ("—".to_owned(), String::new(), 0.0)
        }
    } else {
        (
            format_bytes(entry.size_bytes).to_string(),
            strings.format_exact_bytes(entry.size_bytes),
            size_bar_ratio(entry.size_bytes),
        )
    };

    let col_kind = row![
        icon_file_text().size(16).color(palette.text_muted),
        container(
            column![
                text(strings.prop_kind_label)
                    .size(11)
                    .font(FONT_UI)
                    .color(palette.text_muted),
                text(kind_desc)
                    .size(13)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(2),
        )
        .width(Length::Fill)
        .clip(true),
    ]
    .spacing(10)
    .align_y(Center)
    .width(Length::FillPortion(1));

    let col_path = row![
        icon_folder().size(16).color(palette.text_muted),
        container(
            column![
                text(strings.location_label)
                    .size(11)
                    .font(FONT_UI)
                    .color(palette.text_muted),
                text(parent_str)
                    .size(12)
                    .font(FONT_MONO)
                    .color(palette.text_primary)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(2),
        )
        .width(Length::Fill)
        .clip(true),
        button(icon_copy().size(13))
            .padding([6, 8])
            .style(styles::ghost_button(palette, 6.0))
            .on_press(Message::CopyPath(copy_path_target)),
    ]
    .spacing(10)
    .align_y(Center)
    .width(Length::FillPortion(1));

    let filled_units = (size_ratio * 100.0).round() as u16;
    let empty_units = 100u16.saturating_sub(filled_units);
    let mut bar_children: Vec<Element<'a, Message>> = Vec::new();
    if filled_units > 0 {
        bar_children.push(
            container(Space::new().width(Length::Fill).height(6))
                .width(Length::FillPortion(filled_units))
                .style(move |_| container::Style {
                    background: Some(Background::Color(palette.accent_primary)),
                    border: Border {
                        radius: Radius::from(3.0),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .into(),
        );
    }
    if empty_units > 0 {
        bar_children.push(
            Space::new()
                .width(Length::FillPortion(empty_units))
                .height(6)
                .into(),
        );
    }
    let size_bar = container(row(bar_children).height(Length::Fixed(6.0)))
        .width(Length::Fill)
        .height(Length::Fixed(6.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(palette.surface_high)),
            border: Border {
                radius: Radius::from(3.0),
                ..Default::default()
            },
            ..Default::default()
        });

    let col_size = row![
        icon_hard_drive().size(16).color(palette.text_muted),
        column![
            row![
                text(strings.col_size)
                    .size(11)
                    .font(FONT_UI)
                    .color(palette.text_muted),
                size_bar,
            ]
            .spacing(10)
            .align_y(Center),
            row![
                text(size_short)
                    .size(13)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                space::horizontal(),
                text(size_exact)
                    .size(11)
                    .font(FONT_MONO)
                    .color(palette.text_muted),
            ]
            .align_y(Center),
        ]
        .spacing(4)
        .width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Center)
    .width(Length::FillPortion(1));

    let make_contents_and_free = || {
        let contents_text = if is_locked_vault {
            strings.vault_metadata_hidden.to_owned()
        } else if props.size_loading {
            strings.prop_calculating.to_owned()
        } else if let Some(sz) = props.recursive_size {
            let prefix = if sz.truncated { ">" } else { "" };
            let total_txt = strings.format_items_count(sz.item_count as usize);
            if sz.hidden_count > 0 {
                format!(
                    "{prefix}{total_txt} ({})",
                    strings.format_hidden_items_count(sz.hidden_count)
                )
            } else {
                format!("{prefix}{total_txt}")
            }
        } else if !is_multi && let Some(cnt) = entry.child_count {
            strings.format_items_count(cnt as usize)
        } else {
            "—".to_owned()
        };

        let free_text = props
            .volume_space
            .as_ref()
            .map(|vs| {
                format!(
                    "{} {} {} ({})",
                    format_bytes(vs.free_bytes),
                    strings.free_of,
                    format_bytes(vs.total_bytes),
                    sanitize_single_line(&vs.label)
                )
            })
            .unwrap_or_else(|| "—".to_owned());

        let col_contents = row![
            icon_folder().size(16).color(palette.text_muted),
            container(
                column![
                    text(strings.prop_contents_label)
                        .size(11)
                        .font(FONT_UI)
                        .color(palette.text_muted),
                    text(contents_text)
                        .size(12)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(2),
            )
            .width(Length::Fill)
            .clip(true),
        ]
        .spacing(10)
        .align_y(Center)
        .width(Length::FillPortion(1));

        let col_free = row![
            icon_hard_drive().size(16).color(palette.text_muted),
            container(
                column![
                    text(strings.prop_free_space_label)
                        .size(11)
                        .font(FONT_UI)
                        .color(palette.text_muted),
                    text(free_text)
                        .size(12)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(2),
            )
            .width(Length::Fill)
            .clip(true),
        ]
        .spacing(10)
        .align_y(Center)
        .width(Length::FillPortion(1));

        (col_contents, col_free)
    };

    let meta_rows: Vec<Element<'a, Message>> = if is_multi {
        let (col_contents, col_free) = make_contents_and_free();
        vec![
            row![col_kind, col_size].spacing(20).align_y(Center).into(),
            row![col_path, col_free].spacing(20).align_y(Center).into(),
            row![col_contents, Space::new().width(Length::FillPortion(1))]
                .spacing(20)
                .align_y(Center)
                .into(),
        ]
    } else {
        let col_system = row![
            icon_sliders_horizontal().size(16).color(palette.text_muted),
            container(
                column![
                    text(strings.prop_system_mime_label)
                        .size(11)
                        .font(FONT_UI)
                        .color(palette.text_muted),
                    text(sanitize_single_line(&mime_desc))
                        .size(13)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(2),
            )
            .width(Length::Fill)
            .clip(true),
            button(icon_external_link().size(13))
                .padding([6, 8])
                .style(styles::pill_secondary_button(palette))
                .on_press_maybe(
                    (!is_archive && !is_locked_vault)
                        .then(|| Message::PropertiesOpenDefault(entry.path.clone())),
                ),
        ]
        .spacing(10)
        .align_y(Center)
        .width(Length::FillPortion(1));

        let mut rows = vec![
            row![col_kind, col_system]
                .spacing(20)
                .align_y(Center)
                .into(),
            row![col_path, col_size].spacing(20).align_y(Center).into(),
        ];
        if is_dir {
            let (col_contents, col_free) = make_contents_and_free();
            rows.push(
                row![col_contents, col_free]
                    .spacing(20)
                    .align_y(Center)
                    .into(),
            );
        }
        rows
    };

    let meta_grid = container(column(meta_rows).spacing(14))
        .width(Length::Fill)
        .padding([4, 6]);

    if is_multi {
        return column![hero_box, meta_grid].spacing(12).into();
    }

    // Linha do tempo de timestamps (3 nós verticais)
    let (created_val, modified_val, accessed_val) = if is_locked_vault {
        (
            strings.vault_metadata_hidden.to_owned(),
            strings.vault_metadata_hidden.to_owned(),
            strings.vault_metadata_hidden.to_owned(),
        )
    } else {
        (
            entry
                .created_at
                .map(|t| strings.format_timestamp_short(t))
                .unwrap_or_else(|| "—".to_owned()),
            entry
                .modified_at
                .map(|t| strings.format_timestamp_short(t))
                .unwrap_or_else(|| "—".to_owned()),
            props
                .extra
                .as_ref()
                .and_then(|e| e.accessed_at)
                .map(|t| strings.format_timestamp_short(t))
                .unwrap_or_else(|| "—".to_owned()),
        )
    };

    let timeline_node =
        |dot_color: Color, label: &'a str, val: String, connect_top: bool, connect_bottom: bool| {
            let top_seg =
                container(Space::new().width(2).height(7)).style(move |_| container::Style {
                    background: if connect_top {
                        Some(Background::Color(palette.border_strong))
                    } else {
                        None
                    },
                    ..Default::default()
                });
            let bottom_seg =
                container(Space::new().width(2).height(7)).style(move |_| container::Style {
                    background: if connect_bottom {
                        Some(Background::Color(palette.border_strong))
                    } else {
                        None
                    },
                    ..Default::default()
                });
            let dot = container(Space::new().width(8).height(8)).style(move |_| container::Style {
                background: Some(Background::Color(dot_color)),
                border: Border {
                    radius: Radius::from(4.0),
                    ..Default::default()
                },
                ..Default::default()
            });
            row![
                column![top_seg, dot, bottom_seg]
                    .width(Length::Fixed(14.0))
                    .align_x(Center),
                text(format!("{label}: "))
                    .size(12)
                    .font(FONT_UI)
                    .color(palette.text_muted),
                text(val)
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
            ]
            .spacing(8)
            .align_y(Center)
        };

    let timeline = container(
        column![
            timeline_node(
                palette.accent_primary,
                strings.created,
                created_val,
                false,
                true,
            ),
            timeline_node(
                palette.accent_tertiary,
                strings.modified,
                modified_val,
                true,
                true,
            ),
            timeline_node(
                palette.status_success,
                strings.prop_accessed_label,
                accessed_val,
                true,
                false,
            ),
        ]
        .spacing(0),
    )
    .width(Length::Fill)
    .padding([2, 8]);

    // Propriedades Rápidas + Configurações Avançadas (ou aviso de cofre bloqueado)
    let quick_bar: Element<'a, Message> = if is_locked_vault {
        let amber = Color::from_rgb8(217, 119, 6);
        let unlock_target = props
            .locked_vault_root
            .clone()
            .unwrap_or_else(|| entry.path.clone());
        container(
            row![
                icon_lock().size(14).color(amber),
                container(
                    text(strings.vault_props_locked_notice)
                        .size(11.5)
                        .font(FONT_UI)
                        .color(palette.text_primary),
                )
                .width(Length::Fill),
                button(
                    row![
                        icon_lock().size(12),
                        text(strings.vault_unlock_btn)
                            .size(12)
                            .font(FONT_UI_SEMIBOLD),
                    ]
                    .spacing(6)
                    .align_y(Center),
                )
                .padding([6, 12])
                .style(styles::pill_primary_button(palette))
                .on_press(Message::NavigateTo(unlock_target)),
            ]
            .spacing(10)
            .align_y(Center),
        )
        .width(Length::Fill)
        .padding([8, 10])
        .style(move |_| {
            styles::panel_surface(Color { a: 0.10, ..amber }, Color { a: 0.30, ..amber }, 8.0)
        })
        .into()
    } else {
        row![
            text(strings.prop_quick_props)
                .size(12)
                .font(FONT_UI)
                .color(palette.text_muted),
            quick_toggle_pill(
                strings.prop_readonly,
                props.readonly_draft,
                !is_archive && !props.applying,
                palette,
                Message::PropertiesToggleReadonly(win_id),
            ),
            quick_toggle_pill(
                strings.prop_hidden,
                props.hidden_draft,
                !is_archive && !props.applying,
                palette,
                Message::PropertiesToggleHidden(win_id),
            ),
            space::horizontal(),
            button(
                row![
                    icon_settings().size(13),
                    text(strings.prop_advanced_settings).size(12),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([6, 12])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::PropertiesSelectTab(
                win_id,
                PropertiesTab::Permissions
            )),
        ]
        .spacing(10)
        .align_y(Center)
        .into()
    };

    column![
        hero_box,
        meta_grid,
        container(Space::new().width(Length::Fill).height(1)).style(styles::divider_line(palette)),
        timeline,
        container(Space::new().width(Length::Fill).height(1)).style(styles::divider_line(palette)),
        quick_bar,
    ]
    .spacing(10)
    .into()
}

fn quick_toggle_pill<'a>(
    label: &'a str,
    checked: bool,
    enabled: bool,
    palette: ThemePalette,
    msg: Message,
) -> Element<'a, Message> {
    let track_bg = if checked {
        palette.accent_primary
    } else {
        palette.surface_high
    };
    let thumb_color = if checked {
        palette.on_accent
    } else {
        palette.text_muted
    };
    let left_pad = if checked { 12 } else { 2 };
    let switch_track = container(
        row![
            Space::new().width(Length::Fixed(left_pad as f32)),
            container(Space::new().width(10).height(10)).style(move |_| container::Style {
                background: Some(Background::Color(thumb_color)),
                border: Border {
                    radius: Radius::from(5.0),
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]
        .align_y(Center),
    )
    .width(Length::Fixed(26.0))
    .height(Length::Fixed(16.0))
    .padding(2)
    .style(move |_| container::Style {
        background: Some(Background::Color(track_bg)),
        border: Border {
            color: if checked {
                palette.accent_primary
            } else {
                palette.border_strong
            },
            width: 1.0,
            radius: Radius::from(8.0),
        },
        ..Default::default()
    });

    button(
        row![
            switch_track,
            text(label)
                .size(12)
                .font(if checked { FONT_UI_SEMIBOLD } else { FONT_UI })
                .color(if checked {
                    palette.text_primary
                } else {
                    palette.text_secondary
                }),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .padding([5, 10])
    .style(move |_, status| {
        let bg = if checked {
            palette.accent_surface
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed if enabled => {
                    palette.surface_high
                }
                _ => palette.surface_low,
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: palette.text_primary,
            border: Border {
                color: if checked {
                    palette.accent_border
                } else {
                    palette.border
                },
                width: 1.0,
                radius: Radius::from(9999.0),
            },
            ..Default::default()
        }
    })
    .on_press_maybe(enabled.then_some(msg))
    .into()
}

fn properties_security_tab<'a>(
    props: &'a PropertiesWindowState,
    palette: ThemePalette,
    strings: Strings,
    is_dir: bool,
) -> Element<'a, Message> {
    let entry = &props.entry;
    let full_sha = props
        .telemetry
        .as_ref()
        .and_then(|t| t.sha256_full.as_ref())
        .map(|s| s.to_string());
    let sha_text = full_sha.clone().unwrap_or_else(|| {
        if is_dir {
            strings.prop_sha_na_folders.to_owned()
        } else {
            strings.prop_sha_computing.to_owned()
        }
    });

    let mut sha_card = column![
        row![
            icon_shield_check().size(15).color(palette.accent_primary),
            text("SHA-256")
                .size(13)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary),
        ]
        .spacing(8)
        .align_y(Center),
        container(
            text(sha_text)
                .size(12)
                .font(FONT_MONO)
                .color(palette.text_secondary),
        )
        .width(Length::Fill)
        .padding(10)
        .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 8.0)),
    ]
    .spacing(8);

    if let Some(sha) = full_sha {
        let notice = strings.hash_copied.to_owned();
        sha_card = sha_card.push(
            row![
                space::horizontal(),
                button(
                    row![icon_copy().size(13), text(strings.copy_sha256).size(12)]
                        .spacing(6)
                        .align_y(Center),
                )
                .padding([6, 12])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::CopyText(sha, notice)),
            ]
            .align_y(Center),
        );
    }

    let symlink_row: Option<Element<'a, Message>> = props
        .extra
        .as_ref()
        .and_then(|e| e.symlink_target.as_ref())
        .map(|target| {
            prop_kv_row(
                strings.prop_symlink_target,
                target.to_string_lossy().into_owned(),
                true,
                palette,
            )
        });

    let yes = strings.yes_label;
    let no = strings.no_label;
    let mut flags_col = column![
        prop_kv_row(
            strings.prop_readonly,
            if props.readonly_draft { yes } else { no }.to_owned(),
            false,
            palette,
        ),
        prop_kv_row(
            strings.prop_hidden,
            if props.hidden_draft { yes } else { no }.to_owned(),
            false,
            palette,
        ),
        prop_kv_row(
            strings.permissions,
            entry.permissions.format_compact(is_dir).to_string(),
            true,
            palette,
        ),
    ]
    .spacing(8);

    if let Some(sr) = symlink_row {
        flags_col = flags_col.push(sr);
    }

    column![
        container(sha_card)
            .width(Length::Fill)
            .padding(12)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0)),
        container(flags_col)
            .width(Length::Fill)
            .padding(12)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0)),
    ]
    .spacing(10)
    .into()
}

fn properties_history_tab<'a>(
    props: &'a PropertiesWindowState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let entry = &props.entry;
    let format_ts = |opt: Option<std::time::SystemTime>| -> String {
        opt.map(|t| {
            format!(
                "{} ({})",
                strings.format_timestamp_short(t),
                strings.format_age(t)
            )
        })
        .unwrap_or_else(|| "—".to_owned())
    };
    let git_val = props
        .telemetry
        .as_ref()
        .and_then(|t| t.git_status.as_ref())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "—".to_owned());

    container(
        column![
            prop_kv_row(strings.created, format_ts(entry.created_at), false, palette),
            prop_kv_row(
                strings.modified,
                format_ts(entry.modified_at),
                false,
                palette,
            ),
            prop_kv_row(
                strings.prop_accessed_label,
                format_ts(props.extra.as_ref().and_then(|e| e.accessed_at)),
                false,
                palette,
            ),
            prop_kv_row("Git", git_val, true, palette),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(14)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
    .into()
}

fn properties_metadata_tab<'a>(
    props: &'a PropertiesWindowState,
    palette: ThemePalette,
    strings: Strings,
    is_dir: bool,
) -> Element<'a, Message> {
    let entry = &props.entry;
    let ext = entry
        .extension
        .as_ref()
        .map(|e| e.to_string())
        .unwrap_or_else(|| "—".to_owned());
    let mime = props
        .telemetry
        .as_ref()
        .and_then(|t| t.mime_type.as_ref())
        .map(|m| m.to_string())
        .unwrap_or_else(|| "—".to_owned());
    let size_line = if is_dir {
        props
            .recursive_size
            .map(|sz| {
                format!(
                    "{}{} {}",
                    if sz.truncated { ">" } else { "" },
                    format_bytes(sz.total_bytes),
                    strings.format_exact_bytes(sz.total_bytes)
                )
            })
            .unwrap_or_else(|| "—".to_owned())
    } else {
        format!(
            "{} {}",
            format_bytes(entry.size_bytes),
            strings.format_exact_bytes(entry.size_bytes)
        )
    };

    container(
        column![
            prop_kv_row(strings.name_label, entry.name.to_string(), false, palette),
            row![
                prop_kv_row(
                    strings.location_label,
                    entry.path.to_string_lossy().into_owned(),
                    true,
                    palette,
                ),
                button(icon_copy().size(13))
                    .padding([5, 7])
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press(Message::CopyPath(entry.path.clone())),
            ]
            .spacing(8)
            .align_y(Center),
            prop_kv_row(strings.ext_label, ext, true, palette),
            prop_kv_row("MIME", mime, true, palette),
            prop_kv_row(strings.col_size, size_line, true, palette),
            prop_kv_row("EntryId", format!("0x{:016X}", entry.id.0), true, palette),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(14)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
    .into()
}

fn properties_permissions_tab<'a>(
    win_id: window::Id,
    props: &'a PropertiesWindowState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let is_archive = props.is_archive();
    let is_dir = props.entry.kind.is_dir_like();
    let editable = !is_archive && !props.applying;

    if let Some(mode) = props.posix_mode_draft {
        let symbolic = PermissionsMeta::PosixMode(mode)
            .format_compact(is_dir)
            .to_string();

        let owner_name = props
            .extra
            .as_ref()
            .and_then(|e| e.owner_name.as_deref())
            .unwrap_or("—");
        let owner_uid_str = props
            .extra
            .as_ref()
            .and_then(|e| e.owner_uid)
            .map(|u| format!("({u})"))
            .unwrap_or_default();
        let group_name = props
            .extra
            .as_ref()
            .and_then(|e| e.group_name.as_deref())
            .unwrap_or("—");
        let group_gid_str = props
            .extra
            .as_ref()
            .and_then(|e| e.group_gid)
            .map(|g| format!("({g})"))
            .unwrap_or_default();

        let owner_pill = container(
            row![
                text(format!("{}:", strings.prop_owner))
                    .size(11)
                    .font(FONT_UI)
                    .color(palette.text_muted),
                text(owner_name)
                    .size(11)
                    .font(FONT_MONO_BOLD)
                    .color(palette.text_primary),
                text(owner_uid_str)
                    .size(10)
                    .font(FONT_MONO)
                    .color(palette.text_muted),
            ]
            .spacing(4)
            .align_y(Center),
        )
        .padding([4, 8])
        .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 8.0));

        let group_pill = container(
            row![
                text(format!("{}:", strings.prop_group))
                    .size(11)
                    .font(FONT_UI)
                    .color(palette.text_muted),
                text(group_name)
                    .size(11)
                    .font(FONT_MONO_BOLD)
                    .color(palette.text_primary),
                text(group_gid_str)
                    .size(10)
                    .font(FONT_MONO)
                    .color(palette.text_muted),
            ]
            .spacing(4)
            .align_y(Center),
        )
        .padding([4, 8])
        .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 8.0));

        let owner_card = container(
            column![
                text(strings.posix_owner_group_header)
                    .size(10)
                    .font(FONT_MONO_BOLD)
                    .color(palette.text_muted),
                row![owner_pill, group_pill].spacing(8).align_y(Center),
            ]
            .spacing(6),
        )
        .width(Length::FillPortion(6))
        .padding([10, 12])
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

        let octal_input = text_input("0755", &props.posix_octal_draft)
            .size(13)
            .font(FONT_MONO_BOLD)
            .padding([5, 8])
            .width(Length::Fixed(72.0))
            .style(styles::search_input_style(palette))
            .on_input_maybe(
                editable.then_some(move |v| Message::PropertiesPosixOctalChanged(win_id, v)),
            );

        let symbolic_badge = container(
            text(symbolic)
                .size(12)
                .font(FONT_MONO_BOLD)
                .color(palette.accent_primary)
                .wrapping(text::Wrapping::None),
        )
        .padding([5, 10])
        .style(styles::badge_container(
            palette.accent_surface,
            palette.accent_primary,
            palette.accent_border,
            8.0,
        ));

        let mode_card = container(
            column![
                text(strings.posix_octal_symbolic_header)
                    .size(10)
                    .font(FONT_MONO_BOLD)
                    .color(palette.text_muted),
                row![
                    icon_lock().size(14).color(palette.accent_primary),
                    octal_input,
                    space::horizontal(),
                    symbolic_badge,
                ]
                .spacing(8)
                .align_y(Center),
            ]
            .spacing(6),
        )
        .width(Length::FillPortion(5))
        .padding([10, 12])
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

        let top_summary = row![owner_card, mode_card].spacing(10).width(Length::Fill);

        // Presets rápidos (1 clique)
        let presets: Vec<(String, u32)> = if is_dir {
            vec![
                (format!("0755 {}", strings.posix_preset_default), 0o0755),
                (format!("0700 {}", strings.posix_preset_private), 0o0700),
                (format!("0775 {}", strings.posix_preset_group), 0o0775),
                (format!("1777 {}", strings.posix_preset_shared), 0o1777),
            ]
        } else {
            vec![
                (format!("0644 {}", strings.posix_preset_default), 0o0644),
                (format!("0755 {}", strings.posix_preset_exec), 0o0755),
                (format!("0600 {}", strings.posix_preset_private), 0o0600),
                (format!("0444 {}", strings.posix_preset_readonly), 0o0444),
            ]
        };

        let mut presets_row = row![
            text(strings.posix_presets_label)
                .size(11)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_muted),
        ]
        .spacing(6)
        .align_y(Center);

        for (label, preset_mode) in presets {
            let active = (mode & 0o7777) == preset_mode;
            presets_row = presets_row.push(
                button(
                    text(label)
                        .size(11)
                        .font(FONT_MONO)
                        .wrapping(text::Wrapping::None),
                )
                .padding([4, 10])
                .style(styles::tab_button(palette, active))
                .on_press_maybe(
                    editable.then_some(Message::PropertiesSetPosixMode(win_id, preset_mode)),
                ),
            );
        }

        // Matriz tabular (Escopo | Leitura | Escrita | Execução | Resumo)
        let mut matrix_col = column![
            container(
                row![
                    text(strings.posix_scope_col)
                        .size(11)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_secondary)
                        .width(Length::Fill),
                    container(
                        text(format!("{} (r)", strings.perm_read))
                            .size(11)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_secondary),
                    )
                    .width(Length::Fixed(86.0))
                    .align_x(Center),
                    container(
                        text(format!("{} (w)", strings.perm_write))
                            .size(11)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_secondary),
                    )
                    .width(Length::Fixed(86.0))
                    .align_x(Center),
                    container(
                        text(format!("{} (x)", strings.perm_execute))
                            .size(11)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_secondary),
                    )
                    .width(Length::Fixed(92.0))
                    .align_x(Center),
                    container(
                        text(strings.posix_summary_col)
                            .size(11)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_secondary),
                    )
                    .width(Length::Fixed(64.0))
                    .align_x(Center),
                ]
                .align_y(Center),
            )
            .width(Length::Fill)
            .padding([7, 12])
            .style(move |_| styles::panel_surface(
                palette.surface_high,
                Color::TRANSPARENT,
                0.0
            )),
        ]
        .width(Length::Fill);

        let scopes = [
            (strings.prop_owner, owner_name, 0o400, 0o200, 0o100),
            (strings.prop_group, group_name, 0o040, 0o020, 0o010),
            (
                strings.prop_others,
                strings.posix_others_sub,
                0o004,
                0o002,
                0o001,
            ),
        ];

        for (scope_title, scope_sub, r_bit, w_bit, x_bit) in scopes {
            let r_on = (mode & r_bit) != 0;
            let w_on = (mode & w_bit) != 0;
            let x_on = (mode & x_bit) != 0;
            let rwx = format!(
                "{}{}{}",
                if r_on { 'r' } else { '-' },
                if w_on { 'w' } else { '-' },
                if x_on { 'x' } else { '-' },
            );

            let cell_toggle = |active: bool, bit: u32, col_w: f32| {
                container(
                    button(perm_checkbox_box(active, palette))
                        .padding(3)
                        .style(styles::ghost_button(palette, 6.0))
                        .on_press_maybe(
                            editable.then_some(Message::PropertiesTogglePosixBit(win_id, bit)),
                        ),
                )
                .width(Length::Fixed(col_w))
                .align_x(Center)
            };

            matrix_col = matrix_col
                .push(
                    container(Space::new().width(Length::Fill).height(1))
                        .style(styles::divider_line(palette)),
                )
                .push(
                    container(
                        row![
                            column![
                                text(scope_title)
                                    .size(12)
                                    .font(FONT_UI_SEMIBOLD)
                                    .color(palette.text_primary),
                                text(scope_sub)
                                    .size(10)
                                    .font(FONT_MONO)
                                    .color(palette.text_muted),
                            ]
                            .spacing(1)
                            .width(Length::Fill),
                            cell_toggle(r_on, r_bit, 86.0),
                            cell_toggle(w_on, w_bit, 86.0),
                            cell_toggle(x_on, x_bit, 92.0),
                            container(
                                text(rwx)
                                    .size(12)
                                    .font(FONT_MONO_BOLD)
                                    .color(palette.text_secondary),
                            )
                            .width(Length::Fixed(64.0))
                            .align_x(Center),
                        ]
                        .align_y(Center),
                    )
                    .width(Length::Fill)
                    .padding([6, 12]),
                );
        }

        let matrix_card = container(matrix_col)
            .width(Length::Fill)
            .clip(true)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

        // Bits Especiais POSIX (SetUID, SetGID, Sticky)
        let special_btn = |label: &'static str, bit: u32| {
            let active = (mode & bit) != 0;
            button(
                row![
                    perm_checkbox_box(active, palette),
                    text(label)
                        .size(11)
                        .font(FONT_UI)
                        .color(palette.text_primary)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([4, 6])
            .style(styles::ghost_button(palette, 6.0))
            .on_press_maybe(editable.then_some(Message::PropertiesTogglePosixBit(win_id, bit)))
        };

        let special_card = container(
            column![
                text(strings.posix_special_bits_header)
                    .size(10)
                    .font(FONT_MONO_BOLD)
                    .color(palette.text_muted),
                row![
                    special_btn("SetUID (4)", 0o4000),
                    special_btn("SetGID (2)", 0o2000),
                    special_btn("Sticky (1)", 0o1000),
                ]
                .spacing(6)
                .align_y(Center),
            ]
            .spacing(6),
        )
        .width(Length::FillPortion(1))
        .padding([10, 12])
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

        // Ação contextual: Executável (arquivo) ou Recursivo (pasta)
        let context_card = if is_dir {
            container(
                column![
                    text(strings.posix_recursive_header)
                        .size(10)
                        .font(FONT_MONO_BOLD)
                        .color(palette.text_muted),
                    button(
                        row![
                            perm_checkbox_box(props.posix_recursive_draft, palette),
                            text(strings.posix_apply_recursive)
                                .size(11)
                                .font(FONT_UI_SEMIBOLD)
                                .color(palette.text_primary),
                        ]
                        .spacing(8)
                        .align_y(Center),
                    )
                    .padding([4, 6])
                    .width(Length::Fill)
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press_maybe(
                        editable.then_some(Message::PropertiesTogglePosixRecursive(win_id)),
                    ),
                ]
                .spacing(6),
            )
            .width(Length::FillPortion(1))
            .padding([10, 12])
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
        } else {
            let exec_active = is_posix_executable(mode);
            container(
                column![
                    text(strings.posix_quick_action_header)
                        .size(10)
                        .font(FONT_MONO_BOLD)
                        .color(palette.text_muted),
                    button(
                        row![
                            perm_checkbox_box(exec_active, palette),
                            text(strings.perm_allow_exec)
                                .size(11)
                                .font(FONT_UI_SEMIBOLD)
                                .color(palette.text_primary),
                        ]
                        .spacing(8)
                        .align_y(Center),
                    )
                    .padding([4, 6])
                    .width(Length::Fill)
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press_maybe(
                        editable.then_some(Message::PropertiesToggleExecutable(win_id)),
                    ),
                ]
                .spacing(6),
            )
            .width(Length::FillPortion(1))
            .padding([10, 12])
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
        };

        let extras_row = row![special_card, context_card]
            .spacing(10)
            .width(Length::Fill);

        return column![top_summary, presets_row, matrix_card, extras_row]
            .spacing(10)
            .width(Length::Fill)
            .into();
    }

    // Windows NTFS ACL UI (conforme mockup v2)
    if props.ntfs_acl_loading {
        return container(
            text(strings.ntfs_loading)
                .size(12)
                .font(FONT_UI)
                .color(palette.text_muted),
        )
        .width(Length::Fill)
        .padding(16)
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
        .into();
    }

    if let Some(acl) = &props.ntfs_acl_draft {
        return properties_ntfs_permissions_view(
            win_id, props, acl, palette, strings, is_dir, editable,
        );
    }

    // Fallback attributes (ex.: sistema de arquivos FAT32/exFAT sem DACL NTFS)
    let attrs_hex = match props.entry.permissions {
        PermissionsMeta::WinAttributes(a) => format!("0x{a:08X}"),
        PermissionsMeta::PosixMode(m) => format!("0o{m:04o}"),
    };
    container(
        column![
            prop_kv_row(
                strings.permissions,
                props.entry.permissions.format_compact(is_dir).to_string(),
                true,
                palette,
            ),
            prop_kv_row("Attributes", attrs_hex, true, palette),
            row![
                quick_toggle_pill(
                    strings.prop_readonly,
                    props.readonly_draft,
                    editable,
                    palette,
                    Message::PropertiesToggleReadonly(win_id),
                ),
                quick_toggle_pill(
                    strings.prop_hidden,
                    props.hidden_draft,
                    editable,
                    palette,
                    Message::PropertiesToggleHidden(win_id),
                ),
            ]
            .spacing(10),
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .padding(14)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
    .into()
}

fn properties_ntfs_permissions_view<'a>(
    win_id: window::Id,
    props: &'a PropertiesWindowState,
    acl: &'a fm_core::NtfsSecurityInfo,
    palette: ThemePalette,
    strings: Strings,
    is_dir: bool,
    editable: bool,
) -> Element<'a, Message> {
    let path_str = sanitize_single_line(&props.entry.path.to_string_lossy());
    let object_bar = container(
        row![
            text(strings.ntfs_object_name)
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_muted),
            container(
                text(path_str)
                    .size(12)
                    .font(FONT_MONO)
                    .color(palette.text_primary)
                    .wrapping(text::Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true),
            button(icon_copy().size(13))
                .padding([4, 7])
                .style(styles::ghost_button(palette, 6.0))
                .on_press(Message::CopyPath(props.entry.path.clone())),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding([8, 12])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

    let selected_sid = props
        .ntfs_selected_sid
        .as_deref()
        .or_else(|| acl.principals.first().map(|p| p.sid.as_str()));

    let mut principals_col = column![].spacing(3).width(Length::Fill);
    for p in &acl.principals {
        let is_sel = selected_sid == Some(p.sid.as_str());
        let label = if p.domain.is_empty() {
            p.display_name.clone()
        } else {
            format!("{} ({}\\{})", p.display_name, p.domain, p.display_name)
        };
        let badge_txt = if p.is_inherited {
            strings.ntfs_inherited_badge
        } else {
            strings.ntfs_explicit_badge
        };
        let sid_clone = p.sid.clone();
        principals_col = principals_col.push(
            button(
                row![
                    icon_shield_check().size(14).color(if is_sel {
                        palette.accent_primary
                    } else {
                        palette.text_muted
                    }),
                    container(
                        text(label)
                            .size(12)
                            .font(if is_sel { FONT_UI_SEMIBOLD } else { FONT_UI })
                            .color(palette.text_primary)
                            .wrapping(text::Wrapping::None),
                    )
                    .width(Length::Fill)
                    .clip(true),
                    container(
                        text(badge_txt)
                            .size(10)
                            .font(FONT_MONO)
                            .color(palette.text_muted),
                    )
                    .padding([2, 6])
                    .style(styles::badge_container(
                        palette.surface_lowest,
                        palette.text_muted,
                        palette.border,
                        9999.0,
                    )),
                ]
                .spacing(8)
                .align_y(Center),
            )
            .width(Length::Fill)
            .padding([6, 10])
            .style(styles::tab_button(palette, is_sel))
            .on_press(Message::PropertiesNtfsSelectPrincipal(win_id, sid_clone)),
        );
    }

    let principals_box = container(scrollable(principals_col).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::FillPortion(2))
        .padding(6)
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

    let active_principal = selected_sid.and_then(|s| acl.principals.iter().find(|p| p.sid == s));
    let can_remove =
        props.ntfs_edit_mode && editable && active_principal.is_some_and(|p| !p.is_inherited);

    let mut edit_controls = row![].spacing(6).align_y(Center);
    if props.ntfs_edit_mode {
        edit_controls = edit_controls
            .push(
                button(
                    row![icon_plus().size(12), text(strings.ntfs_add_btn).size(11)]
                        .spacing(4)
                        .align_y(Center),
                )
                .padding([5, 10])
                .style(styles::pill_secondary_button(palette))
                .on_press_maybe(
                    editable.then_some(Message::PropertiesNtfsOpenAddPrincipal(win_id)),
                ),
            )
            .push(
                button(text(strings.ntfs_remove_btn).size(11).color(if can_remove {
                    palette.status_error
                } else {
                    palette.text_muted
                }))
                .padding([5, 10])
                .style(styles::pill_secondary_button(palette))
                .on_press_maybe(
                    can_remove.then_some(Message::PropertiesNtfsRemovePrincipal(win_id)),
                ),
            );
    }
    edit_controls = edit_controls.push(
        button(
            text(if props.ntfs_edit_mode {
                strings.ntfs_done_edit_btn
            } else {
                strings.ntfs_edit_btn
            })
            .size(12)
            .font(FONT_UI_SEMIBOLD),
        )
        .padding([5, 12])
        .style(styles::pill_primary_button(palette))
        .on_press_maybe(editable.then_some(Message::PropertiesNtfsToggleEditMode(win_id))),
    );

    let action_strip = row![
        text(if props.ntfs_edit_mode {
            strings.ntfs_edit_active_hint
        } else {
            strings.ntfs_edit_hint
        })
        .size(11)
        .font(FONT_UI)
        .color(palette.text_muted),
        space::horizontal(),
        edit_controls,
    ]
    .spacing(8)
    .align_y(Center);

    let mut main_col = column![
        object_bar,
        text(strings.ntfs_principals_label)
            .size(12)
            .font(FONT_UI_SEMIBOLD)
            .color(palette.text_secondary),
        principals_box,
        action_strip,
    ]
    .spacing(8)
    .width(Length::Fill)
    .height(Length::Fill);

    if let Some(add_draft) = &props.ntfs_add_input {
        main_col = main_col.push(
            container(
                row![
                    text_input(strings.ntfs_add_placeholder, add_draft)
                        .size(12)
                        .padding([6, 10])
                        .width(Length::Fill)
                        .style(styles::search_input_style(palette))
                        .on_input(move |v| Message::PropertiesNtfsAddInputChanged(win_id, v))
                        .on_submit(Message::PropertiesNtfsSubmitAddPrincipal(win_id)),
                    button(text(strings.ntfs_add_btn).size(12).font(FONT_UI_SEMIBOLD))
                        .padding([6, 12])
                        .style(styles::pill_primary_button(palette))
                        .on_press(Message::PropertiesNtfsSubmitAddPrincipal(win_id)),
                ]
                .spacing(8)
                .align_y(Center),
            )
            .width(Length::Fill)
            .padding(8)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.accent_border, 8.0)),
        );
    }

    let principal_title = active_principal
        .map(|p| format!("{} {}", strings.ntfs_permissions_for, p.display_name))
        .unwrap_or_else(|| strings.ntfs_permissions_for.to_owned());

    let mut acl_rows = column![
        container(
            row![
                text(principal_title)
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_secondary)
                    .width(Length::Fill),
                container(
                    text(strings.ntfs_allow_col)
                        .size(11)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_secondary),
                )
                .width(Length::Fixed(72.0))
                .align_x(Center),
                container(
                    text(strings.ntfs_deny_col)
                        .size(11)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_secondary),
                )
                .width(Length::Fixed(72.0))
                .align_x(Center),
            ]
            .align_y(Center),
        )
        .width(Length::Fill)
        .padding([7, 12])
        .style(move |_| styles::panel_surface(
            palette.surface_high,
            Color::TRANSPARENT,
            0.0
        )),
    ]
    .width(Length::Fill);

    let mut perm_defs: Vec<(fm_core::NtfsPermissionKind, &'static str)> = vec![
        (
            fm_core::NtfsPermissionKind::FullControl,
            strings.ntfs_full_control,
        ),
        (fm_core::NtfsPermissionKind::Read, strings.perm_read),
        (fm_core::NtfsPermissionKind::Write, strings.perm_write),
        (fm_core::NtfsPermissionKind::Execute, strings.perm_execute),
    ];
    if is_dir {
        perm_defs.push((
            fm_core::NtfsPermissionKind::ListDir,
            strings.ntfs_list_folder,
        ));
    }
    perm_defs.push((
        fm_core::NtfsPermissionKind::Delete,
        strings.ntfs_delete_modify,
    ));

    let can_toggle = props.ntfs_edit_mode && editable && active_principal.is_some();
    for (kind, label) in perm_defs {
        let allow_checked = active_principal.is_some_and(|p| p.allow.get(kind, is_dir));
        let deny_checked = active_principal.is_some_and(|p| p.deny.get(kind, is_dir));
        let inherited = active_principal.is_some_and(|p| p.is_inherited);
        let allow_box = ntfs_checkbox_box(allow_checked, false, inherited, palette);
        let deny_box = ntfs_checkbox_box(deny_checked, true, false, palette);

        acl_rows = acl_rows
            .push(
                container(Space::new().width(Length::Fill).height(1))
                    .style(styles::divider_line(palette)),
            )
            .push(
                container(
                    row![
                        text(label)
                            .size(12)
                            .font(if kind == fm_core::NtfsPermissionKind::FullControl {
                                FONT_UI_SEMIBOLD
                            } else {
                                FONT_UI
                            })
                            .color(palette.text_primary)
                            .width(Length::Fill),
                        container(
                            button(allow_box)
                                .padding(3)
                                .style(styles::ghost_button(palette, 6.0))
                                .on_press_maybe(can_toggle.then_some(
                                    Message::PropertiesNtfsToggleBit {
                                        window_id: win_id,
                                        is_allow: true,
                                        kind,
                                    },
                                )),
                        )
                        .width(Length::Fixed(72.0))
                        .align_x(Center),
                        container(
                            button(deny_box)
                                .padding(3)
                                .style(styles::ghost_button(palette, 6.0))
                                .on_press_maybe(can_toggle.then_some(
                                    Message::PropertiesNtfsToggleBit {
                                        window_id: win_id,
                                        is_allow: false,
                                        kind,
                                    },
                                )),
                        )
                        .width(Length::Fixed(72.0))
                        .align_x(Center),
                    ]
                    .align_y(Center),
                )
                .width(Length::Fill)
                .padding([5, 12]),
            );
    }

    let acl_card = container(scrollable(acl_rows).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::FillPortion(3))
        .clip(true)
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

    let inheritance_card = container(
        row![
            column![
                text(strings.ntfs_owner_label)
                    .size(10)
                    .font(FONT_MONO_BOLD)
                    .color(palette.text_muted),
                text(acl.owner.as_str())
                    .size(12)
                    .font(FONT_MONO)
                    .color(palette.text_primary),
            ]
            .spacing(2)
            .width(Length::FillPortion(1)),
            row![
                column![
                    text(strings.ntfs_inheritance_label)
                        .size(10)
                        .font(FONT_MONO_BOLD)
                        .color(palette.text_muted),
                    text(if acl.inheritance_enabled {
                        strings.ntfs_inheritance_on
                    } else {
                        strings.ntfs_inheritance_off
                    })
                    .size(11)
                    .font(FONT_UI)
                    .color(palette.text_primary),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(
                    text(if acl.inheritance_enabled { "ON" } else { "OFF" })
                        .size(11)
                        .font(FONT_MONO_BOLD),
                )
                .padding([4, 10])
                .style(styles::tab_button(palette, acl.inheritance_enabled))
                .on_press_maybe(
                    (props.ntfs_edit_mode && editable)
                        .then_some(Message::PropertiesNtfsToggleInheritance(win_id)),
                ),
            ]
            .spacing(8)
            .align_y(Center)
            .width(Length::FillPortion(1)),
        ]
        .spacing(12)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding([10, 12])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

    main_col.push(acl_card).push(inheritance_card).into()
}

fn ntfs_checkbox_box<'a>(
    active: bool,
    is_deny: bool,
    is_inherited: bool,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let (bg, border, icon_color) = if !active {
        (
            palette.surface_lowest,
            palette.border_strong,
            palette.on_accent,
        )
    } else if is_deny {
        (
            palette.status_error,
            palette.status_error,
            palette.on_accent,
        )
    } else if is_inherited {
        (
            palette.surface_high,
            palette.border_strong,
            palette.text_muted,
        )
    } else {
        (
            palette.accent_primary,
            palette.accent_primary,
            palette.on_accent,
        )
    };
    container(if active {
        Element::from(icon_check().size(11).color(icon_color))
    } else {
        Space::new().width(11).height(11).into()
    })
    .width(Length::Fixed(18.0))
    .height(Length::Fixed(18.0))
    .align_x(Center)
    .align_y(Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border,
            width: 1.0,
            radius: Radius::from(4.0),
        },
        ..Default::default()
    })
    .into()
}

fn properties_open_with_tab<'a>(
    app: &'a App,
    win_id: window::Id,
    props: &'a PropertiesWindowState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    if let Some(picker) = &props.exec_picker {
        return open_with_exec_picker_view(win_id, picker, palette, strings);
    }

    let type_key = open_with_props_type_key(props);
    let type_label = props
        .open_with_catalog
        .as_ref()
        .map(|c| c.type_label.as_str())
        .unwrap_or(type_key.as_str());

    let intro_card = container(
        row![
            container(
                icon_sliders_horizontal()
                    .size(16)
                    .color(palette.accent_primary)
            )
            .padding(8)
            .style(move |_| styles::panel_surface(
                palette.accent_surface,
                palette.accent_border,
                8.0
            )),
            column![
                text(strings.open_with_prompt)
                    .size(12)
                    .font(FONT_UI)
                    .color(palette.text_secondary),
                row![
                    text(sanitize_single_line(props.entry.name.as_str()))
                        .size(12)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    container(
                        text(format!("{type_label} ({type_key})"))
                            .size(11)
                            .font(FONT_MONO)
                            .color(palette.accent_primary),
                    )
                    .padding([2, 8])
                    .style(move |_| styles::panel_surface(
                        palette.accent_surface,
                        palette.accent_border,
                        9999.0
                    )),
                ]
                .spacing(8)
                .align_y(Center),
            ]
            .spacing(4)
            .width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding(10)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

    let list_body: Element<'a, Message> = if props.open_with_loading {
        container(
            text(strings.open_with_loading)
                .size(12)
                .font(FONT_UI)
                .color(palette.text_muted),
        )
        .width(Length::Fill)
        .padding(20)
        .into()
    } else if let Some(catalog) = &props.open_with_catalog {
        let user_override = app.config.open_with_defaults.get(&type_key);
        let active_default: Option<OpenWithApp> = user_override
            .map(|a| a.to_app(true, true, a.app_id.starts_with("custom:")))
            .or_else(|| catalog.system_default.clone());
        let active_default_id = active_default.as_ref().map(|a| a.id.as_str().to_owned());

        let mut list_col = column![].spacing(4).width(Length::Fill);

        if let Some(def_app) = active_default {
            list_col = list_col.push(open_with_section_label(
                strings.open_with_default_app,
                palette,
            ));
            list_col = list_col.push(render_open_with_app_row(
                app, win_id, props, &def_app, palette,
            ));
        }

        let mut recommended: Vec<OpenWithApp> = catalog
            .recommended
            .iter()
            .filter(|a| active_default_id.as_deref() != Some(a.id.as_str()))
            .cloned()
            .collect();

        if let Some(customs) = app.config.open_with_custom_apps.get(&type_key) {
            for custom in customs {
                if active_default_id.as_deref() != Some(custom.app_id.as_str())
                    && !recommended
                        .iter()
                        .any(|a| a.id.as_str() == custom.app_id.as_str())
                {
                    recommended.push(custom.to_app(true, false, true));
                }
            }
        }

        if let Some(sys_def) = &catalog.system_default
            && active_default_id.as_deref() != Some(sys_def.id.as_str())
            && !recommended
                .iter()
                .any(|a| a.id.as_str() == sys_def.id.as_str())
        {
            recommended.insert(0, sys_def.clone());
        }

        if !recommended.is_empty() {
            list_col = list_col.push(open_with_section_label(
                strings.open_with_recommended_apps,
                palette,
            ));
            for item in &recommended {
                list_col =
                    list_col.push(render_open_with_app_row(app, win_id, props, item, palette));
            }
        }

        let others: Vec<&OpenWithApp> = catalog
            .others
            .iter()
            .filter(|a| active_default_id.as_deref() != Some(a.id.as_str()))
            .collect();
        if !others.is_empty() {
            list_col = list_col.push(open_with_section_label(
                strings.open_with_other_apps,
                palette,
            ));
            for item in others {
                list_col =
                    list_col.push(render_open_with_app_row(app, win_id, props, item, palette));
            }
        }

        if active_default_id.is_none() && recommended.is_empty() && catalog.others.is_empty() {
            list_col = list_col.push(
                container(
                    text(strings.open_with_empty)
                        .size(12)
                        .font(FONT_UI)
                        .color(palette.text_muted),
                )
                .padding(14),
            );
        }

        scrollable(list_col.padding([4, 6]))
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
    } else {
        container(
            text(strings.open_with_empty)
                .size(12)
                .font(FONT_UI)
                .color(palette.text_muted),
        )
        .padding(16)
        .into()
    };

    let apps_box = container(list_body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(4)
        .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 10.0));

    let has_custom = !props.open_with_custom_command.trim().is_empty();
    let has_selection = props.open_with_selected_id.is_some() || has_custom;
    let has_saved_override = app.config.open_with_defaults.contains_key(&type_key)
        || props.entry.extension.as_deref().is_some_and(|e| {
            app.config
                .open_with_defaults
                .contains_key(&format!(".{}", e.to_ascii_lowercase()))
        })
        || props
            .open_with_catalog
            .as_ref()
            .is_some_and(|c| c.system_default.is_some());

    let custom_row = column![
        text(strings.open_with_custom_hint)
            .size(11)
            .font(FONT_UI)
            .color(palette.text_secondary),
        row![
            container(
                text_input(
                    strings.open_with_custom_placeholder,
                    &props.open_with_custom_command,
                )
                .on_input(move |val| Message::OpenWithCustomCommandChanged(win_id, val))
                .size(12)
                .padding([6, 10])
                .style(styles::search_input_style(palette)),
            )
            .padding([1, 4])
            .width(Length::Fill)
            .style(move |_| styles::panel_surface(
                palette.surface_low,
                palette.border,
                8.0
            )),
            with_tooltip(
                button(icon_folder().size(15).color(palette.text_primary))
                    .padding([7, 10])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::OpenWithToggleExecPicker(win_id)),
                strings.open_with_pick_exec,
                tooltip::Position::Top,
                palette,
            ),
        ]
        .spacing(8)
        .align_y(Center),
    ]
    .spacing(6);

    let add_btn = open_with_action_btn(
        strings.open_with_add_to_list,
        false,
        has_custom,
        palette,
        Message::OpenWithAddCustom(win_id),
    );
    let set_def_btn = open_with_action_btn(
        strings.open_with_set_default,
        true,
        has_selection,
        palette,
        Message::OpenWithSetDefault(win_id),
    );
    let reset_btn = open_with_action_btn(
        strings.open_with_reset_default,
        false,
        has_saved_override,
        palette,
        Message::OpenWithResetDefault(win_id),
    );
    let open_now_btn = open_with_action_btn(
        strings.open_with_open_once,
        false,
        has_selection,
        palette,
        Message::OpenWithOpenNow(win_id),
    );

    let actions_row = row![
        add_btn,
        set_def_btn,
        reset_btn,
        space::horizontal(),
        open_now_btn
    ]
    .spacing(8)
    .align_y(Center);

    column![intro_card, apps_box, custom_row, actions_row]
        .spacing(10)
        .width(Length::Fill)
        .into()
}

fn open_with_section_label<'a>(label: &'a str, palette: ThemePalette) -> Element<'a, Message> {
    container(
        text(label.to_uppercase())
            .size(10)
            .font(FONT_MONO_BOLD)
            .color(palette.text_muted),
    )
    .padding([6, 8])
    .into()
}

fn render_open_with_app_row<'a>(
    app: &'a App,
    win_id: window::Id,
    props: &'a PropertiesWindowState,
    item: &OpenWithApp,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let selected = props.open_with_selected_id.as_deref() == Some(item.id.as_str());
    let icon_widget: Element<'a, Message> = if let Some(hint) = item.icon_hint.as_deref()
        && let Some(handle) = app.open_with_icons.get(hint)
    {
        image(handle.clone())
            .width(Length::Fixed(20.0))
            .height(Length::Fixed(20.0))
            .into()
    } else if item.runs_in_terminal || item.is_custom {
        icon_terminal()
            .size(16)
            .color(palette.accent_primary)
            .into()
    } else {
        icon_external_link()
            .size(16)
            .color(palette.accent_primary)
            .into()
    };

    let mut row_content = row![
        icon_widget,
        text(sanitize_single_line(item.display_name.as_str()))
            .size(12)
            .font(if selected { FONT_UI_SEMIBOLD } else { FONT_UI })
            .color(palette.text_primary)
            .wrapping(text::Wrapping::None),
        space::horizontal(),
    ]
    .spacing(10)
    .align_y(Center);

    if selected {
        row_content = row_content.push(icon_check().size(13).color(palette.accent_primary));
    }

    let app_id = item.id.to_string();
    button(row_content)
        .width(Length::Fill)
        .padding([7, 10])
        .style(move |_, status| {
            let bg = if selected {
                palette.accent_surface
            } else {
                match status {
                    button::Status::Hovered | button::Status::Pressed => palette.surface_high,
                    _ => Color::TRANSPARENT,
                }
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: palette.text_primary,
                border: Border {
                    color: if selected {
                        palette.accent_border
                    } else {
                        Color::TRANSPARENT
                    },
                    width: if selected { 1.0 } else { 0.0 },
                    radius: Radius::from(6.0),
                },
                ..Default::default()
            }
        })
        .on_press(Message::OpenWithSelectApp(win_id, app_id))
        .into()
}

fn open_with_action_btn<'a>(
    label: &'a str,
    primary: bool,
    enabled: bool,
    palette: ThemePalette,
    msg: Message,
) -> Element<'a, Message> {
    button(text(label).size(12).font(if primary && enabled {
        FONT_UI_SEMIBOLD
    } else {
        FONT_UI
    }))
    .padding([6, 12])
    .style(move |theme, status| {
        if !enabled {
            button::Style {
                background: Some(Background::Color(palette.surface_high)),
                text_color: palette.text_muted,
                border: Border {
                    color: palette.border,
                    width: 1.0,
                    radius: Radius::from(9999.0),
                },
                ..Default::default()
            }
        } else if primary {
            styles::pill_primary_button(palette)(theme, status)
        } else {
            styles::pill_secondary_button(palette)(theme, status)
        }
    })
    .on_press_maybe(enabled.then_some(msg))
    .into()
}

fn open_with_exec_picker_view<'a>(
    win_id: window::Id,
    picker: &'a crate::app::ExecPickerState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let parent_btn = picker.current_dir.parent().map(|parent| {
        let parent_owned = parent.to_path_buf();
        button(
            row![
                icon_arrow_left().size(13),
                text("..").size(12).font(FONT_MONO)
            ]
            .spacing(4)
            .align_y(Center),
        )
        .padding([5, 10])
        .style(styles::pill_secondary_button(palette))
        .on_press(Message::OpenWithExecPickerNavigate(win_id, parent_owned))
    });

    let mut top_bar = row![].spacing(8).align_y(Center);
    if let Some(p_btn) = parent_btn {
        top_bar = top_bar.push(p_btn);
    }
    top_bar = top_bar
        .push(
            container(
                text(sanitize_single_line(&picker.current_dir.to_string_lossy()))
                    .size(11)
                    .font(FONT_MONO)
                    .color(palette.text_secondary)
                    .wrapping(text::Wrapping::None),
            )
            .padding([5, 8])
            .width(Length::Fill)
            .clip(true)
            .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 6.0)),
        )
        .push(
            button(text(strings.close).size(12))
                .padding([5, 12])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::OpenWithExecPickerClose(win_id)),
        );

    let list_el: Element<'a, Message> = if picker.loading {
        container(
            text(strings.loading)
                .size(12)
                .font(FONT_UI)
                .color(palette.text_muted),
        )
        .padding(18)
        .into()
    } else if let Some(err) = &picker.error {
        container(
            text(err.as_str())
                .size(12)
                .font(FONT_UI)
                .color(palette.status_error),
        )
        .padding(14)
        .into()
    } else {
        let mut col = column![].spacing(2).width(Length::Fill);
        for entry in &picker.entries {
            let is_dir = entry.kind.is_dir_like();
            let path = entry.path.clone();
            let msg = if is_dir {
                Message::OpenWithExecPickerNavigate(win_id, path)
            } else {
                Message::OpenWithExecPickerPick(win_id, path)
            };
            let ico: Element<'a, Message> = if is_dir {
                icon_folder().size(14).color(palette.accent_primary).into()
            } else {
                icon_terminal()
                    .size(14)
                    .color(palette.text_secondary)
                    .into()
            };
            col = col.push(
                button(
                    row![
                        ico,
                        text(sanitize_single_line(entry.name.as_str()))
                            .size(12)
                            .font(if is_dir { FONT_UI_SEMIBOLD } else { FONT_MONO })
                            .color(palette.text_primary)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(8)
                    .align_y(Center),
                )
                .width(Length::Fill)
                .padding([5, 8])
                .style(styles::ghost_button(palette, 6.0))
                .on_press(msg),
            );
        }
        scrollable(col.padding(4))
            .height(Length::Fixed(275.0))
            .width(Length::Fill)
            .into()
    };

    column![
        top_bar,
        container(list_el)
            .width(Length::Fill)
            .padding(4)
            .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 10.0)),
    ]
    .spacing(10)
    .width(Length::Fill)
    .into()
}

fn prop_kv_row<'a>(
    label: &'a str,
    val: String,
    mono: bool,
    palette: ThemePalette,
) -> Element<'a, Message> {
    row![
        text(label)
            .size(12)
            .font(FONT_UI_SEMIBOLD)
            .color(palette.text_muted)
            .width(Length::Fixed(130.0)),
        container(
            text(sanitize_single_line(&val))
                .size(12)
                .font(if mono { FONT_MONO } else { FONT_UI })
                .color(palette.text_primary)
                .wrapping(text::Wrapping::None),
        )
        .width(Length::Fill)
        .clip(true),
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

fn size_bar_ratio(bytes: u64) -> f32 {
    if bytes == 0 {
        return 0.04;
    }
    let log_val = (bytes as f64).log10();
    ((log_val / 11.0) as f32).clamp(0.10, 0.96)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LanguageOption {
    language: Option<Language>,
    label: String,
}

impl std::fmt::Display for LanguageOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

pub fn preferences_modal<'a>(
    app: &'a App,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let theme_pills: Element<'a, Message> = row![
        button(text("Aether Light").size(11).font(FONT_MONO))
            .padding([4, 9])
            .style(styles::tab_button(
                palette,
                app.config.theme == ThemePreset::AetherLight
            ))
            .on_press(Message::SetTheme(ThemePreset::AetherLight)),
        button(text("Silver Mist").size(11).font(FONT_MONO))
            .padding([4, 9])
            .style(styles::tab_button(
                palette,
                app.config.theme == ThemePreset::SilverMist
            ))
            .on_press(Message::SetTheme(ThemePreset::SilverMist)),
        button(text("Obsidian Flow").size(11).font(FONT_MONO))
            .padding([4, 9])
            .style(styles::tab_button(
                palette,
                app.config.theme == ThemePreset::ObsidianFlow
            ))
            .on_press(Message::SetTheme(ThemePreset::ObsidianFlow)),
    ]
    .spacing(4)
    .into();
    let deco_name = match app.config.window_decorations {
        WindowDecorationsMode::NativeWm => strings.window_bar_native,
        WindowDecorationsMode::IntegratedCsd => strings.window_bar_csd,
    };

    let mut lang_options = Vec::with_capacity(Language::ALL.len() + 1);
    lang_options.push(LanguageOption {
        language: None,
        label: strings.follow_system.to_owned(),
    });
    for lang in Language::ALL {
        lang_options.push(LanguageOption {
            language: Some(lang),
            label: lang.native_name().to_owned(),
        });
    }
    let selected_lang = if app.config.language_customized {
        LanguageOption {
            language: Some(app.config.language),
            label: app.config.language.native_name().to_owned(),
        }
    } else {
        LanguageOption {
            language: None,
            label: strings.follow_system.to_owned(),
        }
    };
    let lang_controls: Element<'a, Message> = pick_list(lang_options, Some(selected_lang), |opt| {
        match opt.language {
            Some(lang) => Message::SetLanguage(lang),
            None => Message::UseSystemLanguage,
        }
    })
    .text_size(12)
    .font(FONT_UI)
    .padding([6, 10])
    .width(Length::Fixed(220.0))
    .style(styles::pick_list_style(palette))
    .menu_style(styles::dropdown_menu_style(palette))
    .into();

    let pref_row = |label: &'a str, control: Element<'a, Message>| {
        container(
            row![
                text(label)
                    .size(13)
                    .font(FONT_UI)
                    .color(palette.text_primary),
                space::horizontal(),
                control,
            ]
            .align_y(Center),
        )
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 8.0))
    };

    let view_pills = row![
        button(text(strings.view_grid).size(11).font(FONT_MONO))
            .padding([4, 10])
            .style(styles::tab_button(
                palette,
                app.config.default_view_mode == ViewMode::Grid
            ))
            .on_press(Message::SetDefaultViewMode(ViewMode::Grid)),
        button(text(strings.view_list).size(11).font(FONT_MONO))
            .padding([4, 10])
            .style(styles::tab_button(
                palette,
                app.config.default_view_mode == ViewMode::DetailTable
            ))
            .on_press(Message::SetDefaultViewMode(ViewMode::DetailTable)),
    ]
    .spacing(4);

    let cfg_path_hint = fm_fs::config_file_path()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();

    let prefs_tabs = column![
        row![
            modal_tab_button(
                strings.prefs_tab_general,
                app.prefs_tab == PreferencesTab::General,
                palette,
                Message::SelectPreferencesTab(PreferencesTab::General),
            ),
            modal_tab_button(
                strings.prefs_tab_appearance,
                app.prefs_tab == PreferencesTab::Appearance,
                palette,
                Message::SelectPreferencesTab(PreferencesTab::Appearance),
            ),
            modal_tab_button(
                strings.about_tab,
                app.prefs_tab == PreferencesTab::About,
                palette,
                Message::SelectPreferencesTab(PreferencesTab::About),
            ),
        ]
        .spacing(4),
        container(Space::new().width(Length::Fill).height(1)).style(move |_| container::Style {
            background: Some(Background::Color(palette.border)),
            ..Default::default()
        }),
    ]
    .spacing(0);

    let tab_body: Element<'a, Message> = match app.prefs_tab {
        PreferencesTab::General => column![
            pref_row(strings.theme_label, theme_pills),
            pref_row(strings.lang_label, lang_controls),
            pref_row(
                strings.hero_card_label,
                button(
                    text(if app.config.show_hero_card {
                        "ON"
                    } else {
                        "OFF"
                    })
                    .size(12)
                    .font(FONT_MONO_BOLD),
                )
                .padding([5, 12])
                .style(styles::tab_button(palette, app.config.show_hero_card))
                .on_press(Message::ToggleHeroCard)
                .into(),
            ),
            pref_row(strings.default_view_label, view_pills.into()),
            pref_row(
                strings.grid_group_label,
                button(
                    text(if app.config.grid_group_folders {
                        "ON"
                    } else {
                        "OFF"
                    })
                    .size(12)
                    .font(FONT_MONO_BOLD),
                )
                .padding([5, 12])
                .style(styles::tab_button(palette, app.config.grid_group_folders))
                .on_press(Message::ToggleGridGroupFolders)
                .into(),
            ),
            pref_row(
                strings.grid_center_label,
                row![
                    button(
                        text(strings.grid_align_left)
                            .size(12)
                            .font(FONT_UI_SEMIBOLD)
                    )
                    .padding([5, 10])
                    .style(styles::tab_button(palette, !app.config.grid_center_items))
                    .on_press(Message::SetGridCenterItems(false)),
                    button(
                        text(strings.grid_align_center)
                            .size(12)
                            .font(FONT_UI_SEMIBOLD)
                    )
                    .padding([5, 10])
                    .style(styles::tab_button(palette, app.config.grid_center_items))
                    .on_press(Message::SetGridCenterItems(true)),
                ]
                .spacing(6)
                .into(),
            ),
            pref_row(
                strings.dirs_first_label,
                button(
                    text(if app.config.dirs_first { "ON" } else { "OFF" })
                        .size(12)
                        .font(FONT_MONO_BOLD),
                )
                .padding([5, 12])
                .style(styles::tab_button(palette, app.config.dirs_first))
                .on_press(Message::ToggleDirsFirst)
                .into(),
            ),
            pref_row(
                strings.decorations_label,
                button(text(deco_name).size(12).font(FONT_MONO_BOLD))
                    .padding([5, 12])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::ToggleWindowDecorations)
                    .into(),
            ),
            pref_row(
                strings.update_auto_check_label,
                button(
                    text(if app.config.check_updates_on_startup {
                        "ON"
                    } else {
                        "OFF"
                    })
                    .size(12)
                    .font(FONT_MONO_BOLD),
                )
                .padding([5, 12])
                .style(styles::tab_button(
                    palette,
                    app.config.check_updates_on_startup,
                ))
                .on_press(Message::ToggleAutoCheckUpdates)
                .into(),
            ),
            pref_row(
                strings.prefs_startup_location_label,
                button(
                    text(match app.config.startup_location {
                        fm_core::StartupLocation::Home => strings.startup_home,
                        fm_core::StartupLocation::LastVisited => strings.startup_last_visited,
                        fm_core::StartupLocation::RestoreSession => strings.startup_restore_session,
                    })
                    .size(12)
                    .font(FONT_UI_SEMIBOLD),
                )
                .padding([5, 12])
                .style(styles::tab_button(
                    palette,
                    app.config.startup_location != fm_core::StartupLocation::Home,
                ))
                .on_press(Message::ToggleStartupLocation)
                .into(),
            ),
            pref_row(
                strings.prefs_recent_files_label,
                row![
                    button(
                        text(strings.clear_recent_files)
                            .size(11)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_secondary),
                    )
                    .padding([5, 10])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::ClearRecentFiles),
                    button(
                        text(if app.config.show_recent_files {
                            "ON"
                        } else {
                            "OFF"
                        })
                        .size(12)
                        .font(FONT_MONO_BOLD),
                    )
                    .padding([5, 12])
                    .style(styles::tab_button(palette, app.config.show_recent_files))
                    .on_press(Message::ToggleRecentFiles),
                ]
                .spacing(6)
                .align_y(Center)
                .into(),
            ),
            Space::new().height(2),
            text(cfg_path_hint)
                .size(10)
                .font(FONT_MONO)
                .color(palette.text_muted),
        ]
        .spacing(10)
        .into(),
        PreferencesTab::Appearance => appearance_tab_view(app, palette, strings),
        PreferencesTab::About => about_tab_view(app, palette, strings),
    };

    let scrollable_body = scrollable(container(tab_body).width(Length::Fill).padding(Padding {
        top: 0.0,
        right: 10.0,
        bottom: 2.0,
        left: 0.0,
    }))
    .height(Length::Shrink);

    let max_prefs_h = (app.window_size.height - 64.0).clamp(360.0, 660.0);
    let prefs_w = if app.prefs_tab == PreferencesTab::Appearance {
        600.0
    } else {
        540.0
    };
    let card = container(
        column![
            row![
                text(strings.prefs_title)
                    .size(15)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                space::horizontal(),
                button(
                    row![icon_x().size(14), text(strings.close).size(12)]
                        .spacing(4)
                        .align_y(Center),
                )
                .padding([4, 10])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::ClosePreferences),
            ]
            .align_y(Center),
            prefs_tabs,
            scrollable_body,
        ]
        .spacing(12)
        .width(Length::Fixed(prefs_w)),
    )
    .max_height(max_prefs_h)
    .padding(20)
    .style(styles::modal_card(palette));

    modal_overlay_backdrop(card)
}

/// Renders an underline-accented modal tab button shared between Preferences and Properties.
fn modal_tab_button<'a>(
    label: &'a str,
    active: bool,
    palette: ThemePalette,
    msg: Message,
) -> Element<'a, Message> {
    let underline_color = if active {
        palette.accent_primary
    } else {
        Color::TRANSPARENT
    };
    let label_color = if active {
        palette.text_primary
    } else {
        palette.text_muted
    };
    button(
        column![
            container(
                text(label)
                    .size(12)
                    .font(if active { FONT_UI_SEMIBOLD } else { FONT_UI })
                    .color(label_color)
                    .wrapping(text::Wrapping::None),
            )
            .width(Length::Fill)
            .align_x(Center)
            .padding([6, 4]),
            container(Space::new().width(Length::Fill).height(2)).style(move |_| {
                container::Style {
                    background: Some(Background::Color(underline_color)),
                    ..Default::default()
                }
            }),
        ]
        .spacing(2),
    )
    .width(Length::Fill)
    .padding(0)
    .style(move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed if !active => {
                Some(Background::Color(palette.surface_low))
            }
            _ => None,
        };
        button::Style {
            background: bg,
            text_color: label_color,
            border: Border::default(),
            ..Default::default()
        }
    })
    .on_press(msg)
    .into()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NamedOption<T: Clone + PartialEq> {
    value: T,
    label: String,
}

impl<T: Clone + PartialEq> std::fmt::Display for NamedOption<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

fn accent_display_name(accent: AccentColorPreset) -> &'static str {
    match accent {
        AccentColorPreset::Cobalt => "Azul Cobalto",
        AccentColorPreset::Orange => "Laranja",
        AccentColorPreset::Indigo => "Índigo",
        AccentColorPreset::Purple => "Roxo",
        AccentColorPreset::Magenta => "Magenta",
        AccentColorPreset::Crimson => "Vermelho",
        AccentColorPreset::Amber => "Âmbar",
        AccentColorPreset::Emerald => "Esmeralda",
        AccentColorPreset::Teal => "Petróleo",
        AccentColorPreset::Slate => "Grafite",
    }
}

fn dark_style_label(style: DarkStylePreset) -> &'static str {
    match style {
        DarkStylePreset::Obsidian => "Obsidian (Padrão)",
        DarkStylePreset::Midnight => "Meia-Noite",
        DarkStylePreset::Oled => "OLED (Preto puro)",
    }
}

fn surface_tint_label(tint: SurfaceTintPreset) -> &'static str {
    match tint {
        SurfaceTintPreset::Default => "Padrão",
        SurfaceTintPreset::Neutral => "Neutro",
        SurfaceTintPreset::AccentTint => "Tinta do destaque",
        SurfaceTintPreset::HighContrast => "Contraste reforçado",
    }
}

fn ui_font_label(font: UiFontPreset) -> &'static str {
    match font {
        UiFontPreset::Inter => "Padrão (Inter)",
        UiFontPreset::SystemSans => "Sistema",
        UiFontPreset::JetBrainsMono => "JetBrains Mono",
    }
}

fn list_density_label(density: ListDensity) -> &'static str {
    match density {
        ListDensity::Compact => "Compacta",
        ListDensity::Standard => "Padrão",
        ListDensity::Comfortable => "Confortável",
    }
}

fn theme_preview_card<'a>(
    label: &'a str,
    active: bool,
    bg_left: Color,
    bg_right: Color,
    accent: Color,
    palette: ThemePalette,
    msg: Message,
) -> Element<'a, Message> {
    let preview_box = container(
        row![
            container(
                column![
                    container(Space::new().width(16).height(3)).style(move |_| {
                        styles::panel_surface(
                            Color { a: 0.45, ..accent },
                            Color::TRANSPARENT,
                            9999.0,
                        )
                    }),
                    container(Space::new().width(12).height(3)).style(move |_| {
                        styles::panel_surface(
                            Color::from_rgba(0.5, 0.5, 0.5, 0.35),
                            Color::TRANSPARENT,
                            9999.0,
                        )
                    }),
                ]
                .spacing(4),
            )
            .width(Length::Fixed(28.0))
            .height(Length::Fill)
            .padding(6)
            .style(move |_| styles::panel_surface(bg_left, Color::TRANSPARENT, 0.0)),
            container(
                column![
                    container(Space::new().width(36).height(4)).style(move |_| {
                        styles::panel_surface(
                            Color::from_rgba(0.5, 0.5, 0.5, 0.4),
                            Color::TRANSPARENT,
                            9999.0,
                        )
                    }),
                    container(Space::new().width(24).height(3)).style(move |_| {
                        styles::panel_surface(
                            Color::from_rgba(0.5, 0.5, 0.5, 0.25),
                            Color::TRANSPARENT,
                            9999.0,
                        )
                    }),
                    space::vertical(),
                    row![
                        space::horizontal(),
                        container(Space::new().width(14).height(6)).style(move |_| {
                            styles::panel_surface(accent, Color::TRANSPARENT, 9999.0)
                        }),
                    ],
                ]
                .spacing(4),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(6)
            .style(move |_| styles::panel_surface(bg_right, Color::TRANSPARENT, 0.0)),
        ]
        .width(Length::Fill)
        .height(Length::Fixed(52.0)),
    )
    .width(Length::Fill)
    .clip(true)
    .style(move |_| styles::panel_surface(bg_right, palette.border, 6.0));

    button(
        column![
            preview_box,
            text(label)
                .size(11.5)
                .font(if active { FONT_UI_SEMIBOLD } else { FONT_UI })
                .color(if active {
                    palette.text_primary
                } else {
                    palette.text_secondary
                })
                .align_x(Center),
        ]
        .spacing(6)
        .width(Length::Fill)
        .align_x(Center),
    )
    .width(Length::Fill)
    .padding(6)
    .style(move |_, status| {
        let border_color = if active {
            palette.accent_primary
        } else if matches!(status, button::Status::Hovered) {
            palette.border_strong
        } else {
            palette.border
        };
        button::Style {
            background: Some(Background::Color(palette.surface_lowest)),
            text_color: palette.text_primary,
            border: Border {
                color: border_color,
                width: if active { 2.0 } else { 1.0 },
                radius: 10.0.into(),
            },
            ..Default::default()
        }
    })
    .on_press(msg)
    .into()
}

/// Renderiza a aba Aparência em Preferências com temas, cores de destaque, fonte, escala, densidade e imagem de fundo.
fn appearance_tab_view<'a>(
    app: &'a App,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let overrides = app.config.appearance_overrides_count();
    let reset_label = if overrides > 0 {
        format!("{} ({overrides})", strings.appearance_reset_page)
    } else {
        strings.appearance_reset_page.to_owned()
    };
    let mut reset_page_btn = button(
        row![
            icon_rotate_ccw().size(12).color(if overrides > 0 {
                palette.accent_primary
            } else {
                palette.text_muted
            }),
            text(reset_label).size(11.5).color(if overrides > 0 {
                palette.text_primary
            } else {
                palette.text_muted
            }),
        ]
        .spacing(5)
        .align_y(Center),
    )
    .padding([4, 10])
    .style(styles::ghost_button(palette, 8.0));
    if overrides > 0 {
        reset_page_btn = reset_page_btn.on_press(Message::ResetAppearance);
    }

    let theme_cards = row![
        theme_preview_card(
            "Claro",
            app.config.theme_customized && app.config.theme == ThemePreset::AetherLight,
            Color::from_rgb8(244, 246, 251),
            Color::from_rgb8(255, 255, 255),
            palette.accent_primary,
            palette,
            Message::SetTheme(ThemePreset::AetherLight),
        ),
        theme_preview_card(
            "Cinza Claro",
            app.config.theme_customized && app.config.theme == ThemePreset::SilverMist,
            Color::from_rgb8(220, 224, 230),
            Color::from_rgb8(243, 244, 246),
            palette.accent_primary,
            palette,
            Message::SetTheme(ThemePreset::SilverMist),
        ),
        theme_preview_card(
            "Escuro",
            app.config.theme_customized && app.config.theme == ThemePreset::ObsidianFlow,
            Color::from_rgb8(17, 19, 25),
            Color::from_rgb8(28, 31, 38),
            palette.accent_primary,
            palette,
            Message::SetTheme(ThemePreset::ObsidianFlow),
        ),
        theme_preview_card(
            strings.follow_system,
            !app.config.theme_customized,
            Color::from_rgb8(244, 246, 251),
            Color::from_rgb8(20, 22, 29),
            palette.accent_primary,
            palette,
            Message::UseSystemTheme,
        ),
    ]
    .spacing(8)
    .width(Length::Fill);

    let dark_style_opts: Vec<NamedOption<DarkStylePreset>> = DarkStylePreset::ALL
        .into_iter()
        .map(|v| NamedOption {
            value: v,
            label: dark_style_label(v).to_owned(),
        })
        .collect();
    let dark_style_selected = NamedOption {
        value: app.config.dark_style,
        label: dark_style_label(app.config.dark_style).to_owned(),
    };
    let dark_style_picker = pick_list(dark_style_opts, Some(dark_style_selected), |opt| {
        Message::SetDarkStyle(opt.value)
    })
    .text_size(12)
    .padding([5, 10])
    .width(Length::Fixed(180.0))
    .style(styles::pick_list_style(palette))
    .menu_style(styles::dropdown_menu_style(palette));

    let mut swatch_row = row![].spacing(8).align_y(Center);
    for accent in AccentColorPreset::ALL {
        let swatch = accent_swatch_color(accent);
        let active = app.config.accent_color == accent;
        let dot = button(Space::new().width(18).height(18))
            .padding(2)
            .style(move |_, status| {
                let border_color = if active {
                    palette.text_primary
                } else if matches!(status, button::Status::Hovered) {
                    palette.border_strong
                } else {
                    Color::TRANSPARENT
                };
                button::Style {
                    background: Some(Background::Color(swatch)),
                    border: Border {
                        color: border_color,
                        width: if active { 2.0 } else { 1.0 },
                        radius: 9999.0.into(),
                    },
                    ..Default::default()
                }
            })
            .on_press(Message::SetAccentColor(accent));
        swatch_row = swatch_row.push(with_tooltip(
            dot,
            accent_display_name(accent),
            tooltip::Position::Bottom,
            palette,
        ));
    }

    let tint_opts: Vec<NamedOption<SurfaceTintPreset>> = SurfaceTintPreset::ALL
        .into_iter()
        .map(|v| NamedOption {
            value: v,
            label: surface_tint_label(v).to_owned(),
        })
        .collect();
    let tint_selected = NamedOption {
        value: app.config.surface_tint,
        label: surface_tint_label(app.config.surface_tint).to_owned(),
    };
    let tint_picker = pick_list(tint_opts, Some(tint_selected), |opt| {
        Message::SetSurfaceTint(opt.value)
    })
    .text_size(12)
    .padding([5, 10])
    .width(Length::Fixed(180.0))
    .style(styles::pick_list_style(palette))
    .menu_style(styles::dropdown_menu_style(palette));

    let selected_img_ready = app
        .current_tab()
        .and_then(|t| t.selection.single_selected(&t.visible_entries))
        .is_some_and(|e| {
            !e.kind.is_dir_like() && fm_preview::is_image_extension(e.extension.as_deref())
        });
    let wallpaper_label = app
        .config
        .canvas_wallpaper_path
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| strings.appearance_none.to_owned());

    let mut wallpaper_actions = row![
        text_input("/caminho/para/imagem.png", &app.canvas_wallpaper_draft)
            .on_input(Message::CanvasWallpaperDraftChanged)
            .on_submit(Message::ApplyCanvasWallpaper(None))
            .size(11.5)
            .padding([5, 8])
            .width(Length::Fill)
            .style(styles::search_input_style(palette)),
        button(text(strings.confirm).size(11.5).font(FONT_UI_SEMIBOLD))
            .padding([5, 10])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::ApplyCanvasWallpaper(None)),
    ]
    .spacing(6)
    .align_y(Center);

    if selected_img_ready {
        wallpaper_actions = wallpaper_actions.push(
            button(text(strings.appearance_bg_use_selected).size(11.5))
                .padding([5, 10])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::UseSelectedImageAsWallpaper),
        );
    }
    if app.config.canvas_wallpaper_path.is_some() {
        wallpaper_actions = wallpaper_actions.push(
            button(
                text(strings.appearance_bg_remove)
                    .size(11.5)
                    .color(palette.status_error),
            )
            .padding([5, 10])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::ClearCanvasWallpaper),
        );
    }

    let mut wallpaper_block = column![
        row![
            column![
                text(strings.appearance_bg_image)
                    .size(12.5)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                text(strings.appearance_bg_image_desc)
                    .size(11)
                    .color(palette.text_muted),
            ]
            .spacing(2),
            space::horizontal(),
            text(wallpaper_label)
                .size(11.5)
                .font(FONT_MONO)
                .color(palette.text_secondary),
        ]
        .align_y(Center),
        wallpaper_actions,
    ]
    .spacing(8);

    if app.config.canvas_wallpaper_path.is_some() {
        let scrim_pct = (app.config.canvas_wallpaper_scrim * 100.0).round() as u32;
        wallpaper_block = wallpaper_block.push(
            row![
                text(strings.appearance_bg_opacity)
                    .size(11.5)
                    .color(palette.text_secondary),
                slider(
                    0.55_f32..=0.96_f32,
                    app.config.canvas_wallpaper_scrim,
                    Message::SetCanvasWallpaperScrim,
                )
                .step(0.02_f32)
                .width(Length::Fill)
                .style(styles::themed_slider_style(palette)),
                text(format!("{scrim_pct}%"))
                    .size(11)
                    .font(FONT_MONO)
                    .color(palette.text_muted),
            ]
            .spacing(10)
            .align_y(Center),
        );
    }

    let icon_opts = vec![
        NamedOption {
            value: IconThemeMode::Bundled,
            label: "Vagnarok (Padrão)".to_owned(),
        },
        NamedOption {
            value: IconThemeMode::HostSystem,
            label: strings.follow_system.to_owned(),
        },
    ];
    let icon_selected = NamedOption {
        value: app.config.icon_theme_mode,
        label: match app.config.icon_theme_mode {
            IconThemeMode::Bundled => "Vagnarok (Padrão)".to_owned(),
            IconThemeMode::HostSystem => strings.follow_system.to_owned(),
        },
    };
    let icon_picker = pick_list(icon_opts, Some(icon_selected), |opt| {
        Message::SetIconThemeMode(opt.value)
    })
    .text_size(12)
    .padding([5, 10])
    .width(Length::Fixed(180.0))
    .style(styles::pick_list_style(palette))
    .menu_style(styles::dropdown_menu_style(palette));

    let font_opts: Vec<NamedOption<UiFontPreset>> = UiFontPreset::ALL
        .into_iter()
        .map(|v| NamedOption {
            value: v,
            label: ui_font_label(v).to_owned(),
        })
        .collect();
    let font_selected = NamedOption {
        value: app.config.ui_font,
        label: ui_font_label(app.config.ui_font).to_owned(),
    };
    let font_picker = pick_list(font_opts, Some(font_selected), |opt| {
        Message::SetUiFont(opt.value)
    })
    .text_size(12)
    .padding([5, 10])
    .width(Length::Fixed(180.0))
    .style(styles::pick_list_style(palette))
    .menu_style(styles::dropdown_menu_style(palette));

    let scale_values: [u32; 5] = [90, 100, 110, 120, 130];
    let scale_opts: Vec<NamedOption<u32>> = scale_values
        .into_iter()
        .map(|pct| NamedOption {
            value: pct,
            label: format!("{pct}%"),
        })
        .collect();
    let cur_scale_pct = ((app.config.ui_scale * 100.0).round() as u32).clamp(90, 130);
    let nearest_pct = scale_values
        .into_iter()
        .min_by_key(|&p| p.abs_diff(cur_scale_pct))
        .unwrap_or(100);
    let scale_selected = NamedOption {
        value: nearest_pct,
        label: format!("{nearest_pct}%"),
    };
    let scale_picker = pick_list(scale_opts, Some(scale_selected), |opt| {
        Message::SetUiScale(opt.value as f32 / 100.0)
    })
    .text_size(12)
    .padding([5, 10])
    .width(Length::Fixed(180.0))
    .style(styles::pick_list_style(palette))
    .menu_style(styles::dropdown_menu_style(palette));

    let density_opts: Vec<NamedOption<ListDensity>> = ListDensity::ALL
        .into_iter()
        .map(|v| NamedOption {
            value: v,
            label: list_density_label(v).to_owned(),
        })
        .collect();
    let density_selected = NamedOption {
        value: app.config.list_density,
        label: list_density_label(app.config.list_density).to_owned(),
    };
    let density_picker = pick_list(density_opts, Some(density_selected), |opt| {
        Message::SetListDensity(opt.value)
    })
    .text_size(12)
    .padding([5, 10])
    .width(Length::Fixed(180.0))
    .style(styles::pick_list_style(palette))
    .menu_style(styles::dropdown_menu_style(palette));

    let has_custom_layout = app.config.has_custom_layout();
    let mut reset_layout_btn = button(text(strings.appearance_reset_layout).size(12).color(
        if has_custom_layout {
            palette.text_primary
        } else {
            palette.text_muted
        },
    ))
    .padding([5, 12])
    .style(styles::pill_secondary_button(palette));
    if has_custom_layout {
        reset_layout_btn = reset_layout_btn.on_press(Message::ResetLayout);
    }

    let section_divider = || {
        container(Space::new().width(Length::Fill).height(1)).style(styles::divider_line(palette))
    };

    let theme_card = container(
        column![
            text(strings.theme_label)
                .size(12.5)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary),
            theme_cards,
            row![
                column![
                    text(strings.appearance_dark_style)
                        .size(12.5)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    text(strings.appearance_dark_style_desc)
                        .size(11)
                        .color(palette.text_muted),
                ]
                .spacing(2),
                space::horizontal(),
                dark_style_picker,
            ]
            .align_y(Center),
            section_divider(),
            row![
                column![
                    text(strings.appearance_accent_color)
                        .size(12.5)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    text(strings.appearance_accent_desc)
                        .size(11)
                        .color(palette.text_muted),
                ]
                .spacing(2),
                space::horizontal(),
                text(accent_display_name(app.config.accent_color))
                    .size(11.5)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.accent_primary),
            ]
            .align_y(Center),
            swatch_row,
            section_divider(),
            row![
                column![
                    text(strings.appearance_surface_tint)
                        .size(12.5)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    text(strings.appearance_surface_tint_desc)
                        .size(11)
                        .color(palette.text_muted),
                ]
                .spacing(2),
                space::horizontal(),
                tint_picker,
            ]
            .align_y(Center),
            section_divider(),
            wallpaper_block,
            section_divider(),
            row![
                column![
                    text(strings.appearance_icons_title)
                        .size(12.5)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    text(strings.appearance_icons_desc)
                        .size(11)
                        .color(palette.text_muted),
                ]
                .spacing(2),
                space::horizontal(),
                icon_picker,
            ]
            .align_y(Center),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(14)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

    let preview_font = font_for_ui_preset(app.config.ui_font);
    let font_card = container(
        column![
            row![
                column![
                    text(strings.appearance_font_title)
                        .size(12.5)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    text("Vagnarok File Manager Aa 123")
                        .size(11.5)
                        .font(preview_font)
                        .color(palette.text_secondary),
                ]
                .spacing(2),
                space::horizontal(),
                font_picker,
            ]
            .align_y(Center),
            section_divider(),
            row![
                text(strings.appearance_ui_scale)
                    .size(12.5)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                space::horizontal(),
                scale_picker,
            ]
            .align_y(Center),
            section_divider(),
            row![
                text(strings.appearance_list_density)
                    .size(12.5)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                space::horizontal(),
                density_picker,
            ]
            .align_y(Center),
            section_divider(),
            row![
                text(strings.appearance_layout_title)
                    .size(12.5)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                space::horizontal(),
                row![
                    button(
                        text(strings.layout_edit_btn)
                            .size(12)
                            .font(FONT_UI_SEMIBOLD)
                    )
                    .padding([5, 12])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::EnterLayoutEditMode),
                    reset_layout_btn,
                ]
                .spacing(6)
                .align_y(Center),
            ]
            .align_y(Center),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(14)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

    column![
        row![
            text(strings.prefs_tab_appearance)
                .size(14)
                .font(FONT_UI_BOLD)
                .color(palette.text_primary),
            space::horizontal(),
            reset_page_btn,
        ]
        .align_y(Center),
        text(strings.appearance_section_theme)
            .size(11.5)
            .font(FONT_UI_SEMIBOLD)
            .color(palette.text_muted),
        theme_card,
        text(strings.appearance_section_font)
            .size(11.5)
            .font(FONT_UI_SEMIBOLD)
            .color(palette.text_muted),
        font_card,
    ]
    .spacing(10)
    .into()
}

/// Renders the About tab inside the Preferences modal with version, update status, and GPLv3 details.
fn about_tab_view<'a>(
    app: &'a App,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let raw_version = env!("CARGO_PKG_VERSION");
    let version_tag = concat!("v", env!("CARGO_PKG_VERSION"));
    let stage_value = if raw_version.contains("-alpha") {
        strings.about_stage_alpha
    } else if raw_version.contains("-beta") || raw_version.contains("-rc") {
        strings.about_stage_beta
    } else {
        strings.about_stage_stable
    };
    let copy_payload = format!(
        "Vagnarok File Manager {version_tag} ({} / {}) · {} <{}> · GNU GPL v3.0 (GPL-3.0-or-later)",
        std::env::consts::OS,
        std::env::consts::ARCH,
        fm_core::version::APP_DEVELOPER_NAME,
        fm_core::version::APP_CONTACT_EMAIL,
    );
    let copied_notice = strings.about_info_copied.to_owned();

    let hero = container(
        row![
            container(icon_hard_drive().size(24).color(palette.accent_primary))
                .width(48)
                .height(48)
                .align_x(Center)
                .align_y(Center)
                .style(move |_| styles::panel_surface(
                    palette.accent_surface,
                    palette.accent_border,
                    10.0
                )),
            column![
                row![
                    text("Vagnarok File Manager")
                        .size(16)
                        .font(FONT_UI_BOLD)
                        .color(palette.text_primary),
                    container(
                        text(version_tag)
                            .size(11)
                            .font(FONT_MONO_BOLD)
                            .color(palette.accent_primary),
                    )
                    .padding([2, 8])
                    .style(styles::badge_container(
                        palette.accent_surface,
                        palette.accent_border,
                        palette.accent_primary,
                        9999.0,
                    )),
                ]
                .spacing(8)
                .align_y(Center),
                text(strings.about_subtitle)
                    .size(12)
                    .font(FONT_UI)
                    .color(palette.text_secondary),
            ]
            .spacing(4)
            .width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding(14)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

    let meta_card = container(
        column![
            prop_kv_row(
                strings.about_version_label,
                version_tag.to_owned(),
                true,
                palette
            ),
            prop_kv_row(
                strings.about_stage_label,
                stage_value.to_owned(),
                false,
                palette,
            ),
            prop_kv_row(
                strings.about_developer_label,
                strings.about_developer_value.to_owned(),
                false,
                palette,
            ),
            prop_kv_row(
                strings.about_contact_label,
                fm_core::version::APP_CONTACT_EMAIL.to_owned(),
                true,
                palette,
            ),
            prop_kv_row(
                strings.about_license_label,
                "GNU GPL v3.0 (GPL-3.0-or-later)".to_owned(),
                true,
                palette,
            ),
            prop_kv_row(
                strings.about_stack_label,
                "Rust · Iced 0.14 + wgpu".to_owned(),
                true,
                palette,
            ),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(14)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

    let is_checking = matches!(app.update_state, crate::updater::UpdateCheckState::Checking);
    let update_status_row: Element<'a, Message> = match &app.update_state {
        crate::updater::UpdateCheckState::Idle => text(strings.update_auto_check_label)
            .size(11)
            .font(FONT_UI)
            .color(palette.text_muted)
            .into(),
        crate::updater::UpdateCheckState::Checking => text(strings.update_checking)
            .size(12)
            .font(FONT_MONO)
            .color(palette.text_secondary)
            .into(),
        crate::updater::UpdateCheckState::UpToDate => row![
            icon_check().size(14).color(palette.status_success),
            text(strings.update_up_to_date)
                .size(12)
                .font(FONT_UI)
                .color(palette.status_success),
        ]
        .spacing(6)
        .align_y(Center)
        .into(),
        crate::updater::UpdateCheckState::Available(info) => row![
            text(format!(
                "{} {}",
                strings.update_available_banner, info.tag_name
            ))
            .size(12)
            .font(FONT_UI_SEMIBOLD)
            .color(palette.accent_primary),
            space::horizontal(),
            button(
                row![
                    icon_external_link().size(13),
                    text(strings.update_open_releases)
                        .size(12)
                        .font(FONT_UI_SEMIBOLD),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([5, 12])
            .style(styles::pill_primary_button(palette))
            .on_press(Message::OpenUpdateReleasePage(info.release_url.clone())),
        ]
        .spacing(8)
        .align_y(Center)
        .into(),
        crate::updater::UpdateCheckState::Error(_) => text(strings.update_check_failed)
            .size(12)
            .font(FONT_UI)
            .color(palette.status_warning)
            .into(),
    };

    let update_card = container(update_status_row)
        .width(Length::Fill)
        .padding([10, 14])
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

    let mut check_btn = button(
        row![
            icon_rotate_ccw().size(13),
            text(if is_checking {
                strings.update_checking
            } else {
                strings.update_check_btn
            })
            .size(12)
            .font(FONT_UI_SEMIBOLD),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .padding([6, 14])
    .style(styles::pill_secondary_button(palette));
    if !is_checking {
        check_btn = check_btn.on_press(Message::CheckForUpdates { manual: true });
    }

    let actions = row![
        check_btn,
        space::horizontal(),
        button(
            row![icon_copy().size(13), text(strings.about_copy_info).size(12)]
                .spacing(6)
                .align_y(Center),
        )
        .padding([6, 14])
        .style(styles::pill_secondary_button(palette))
        .on_press(Message::CopyText(copy_payload, copied_notice)),
    ]
    .spacing(8)
    .align_y(Center);

    column![hero, meta_card, update_card, actions]
        .spacing(12)
        .width(Length::Fill)
        .into()
}

pub fn format_transfer_summary(done: u64, total: u64) -> String {
    if total == 0 {
        format_bytes(done).to_string()
    } else {
        let pct = ((done as f64 / total as f64) * 100.0).min(100.0);
        format!(
            "{} / {} ({pct:.0}%)",
            format_bytes(done),
            format_bytes(total)
        )
    }
}

pub fn breadcrumb_menu_overlay<'a>(
    root: &'a Path,
    folders: &'a [FileEntry],
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let mut items_col = column![].spacing(2).width(Length::Fill);

    if folders.is_empty() {
        items_col = items_col.push(
            container(
                text(strings.empty_subdir)
                    .size(12)
                    .font(FONT_UI)
                    .color(palette.text_muted),
            )
            .padding([6, 8]),
        );
    } else {
        for entry in folders.iter().take(40) {
            let p = entry.path.clone();
            items_col = items_col.push(
                button(
                    row![
                        icon_folder().size(14).color(palette.text_secondary),
                        text(sanitize_single_line(entry.name.as_str()))
                            .size(12)
                            .font(FONT_UI)
                            .color(palette.text_primary)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(8)
                    .align_y(Center),
                )
                .width(Length::Fill)
                .padding([5, 8])
                .style(styles::ghost_button(palette, 6.0))
                .on_press(Message::NavigateTo(p)),
            );
        }
    }

    let menu_card = container(
        column![
            row![
                text(sanitize_single_line(
                    &root
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| root.to_string_lossy().into_owned()),
                ))
                .size(11)
                .font(FONT_MONO_BOLD)
                .color(palette.text_muted),
                space::horizontal(),
                button(icon_x().size(12))
                    .padding([2, 4])
                    .style(styles::ghost_button(palette, 4.0))
                    .on_press(Message::CloseBreadcrumbMenu),
            ]
            .align_y(Center),
            scrollable(items_col)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::hidden(),
                ))
                .height(Length::Shrink),
        ]
        .spacing(6)
        .width(Length::Fixed(240.0)),
    )
    .max_height(320.0)
    .padding(10)
    .style(styles::modal_card(palette));

    mouse_area(
        container(menu_card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: 82.0,
                right: 16.0,
                bottom: 16.0,
                left: 160.0,
            }),
    )
    .on_press(Message::CloseBreadcrumbMenu)
    .into()
}

pub fn context_menu_overlay<'a>(
    app: &'a App,
    menu: &'a ContextMenuState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let base_menu_width = match &menu.kind {
        ContextMenuKind::Entry { path, .. }
            if fm_fs::archive::detect_archive_kind(path).is_some() =>
        {
            288.0_f32
        }
        ContextMenuKind::Entry {
            posix_mode: Some(_),
            ..
        } => 278.0_f32,
        ContextMenuKind::Entry { is_dir: true, .. }
        | ContextMenuKind::Background
        | ContextMenuKind::TelegramEntry { .. }
        | ContextMenuKind::TelegramBackground => 256.0_f32,
        _ => 236.0_f32,
    };
    let is_resizable = !matches!(
        menu.kind,
        ContextMenuKind::ViewPopover | ContextMenuKind::SortPopover
    );
    let custom_menu_width = if is_resizable {
        app.config
            .context_menu_width
            .map(|w| clamp_context_menu_width(w, app.window_size.width))
    } else {
        None
    };
    let effective_label_width = custom_menu_width.unwrap_or(base_menu_width);
    let label_max_chars = context_menu_max_label_chars(effective_label_width);
    let ctx_item = |icon: Element<'a, Message>,
                    label: &'a str,
                    label_color: iced::Color,
                    msg: Message,
                    palette: ThemePalette|
     -> Element<'a, Message> {
        ctx_item_owned(
            icon,
            ellipsize_menu_label(label, label_max_chars),
            label_color,
            msg,
            palette,
        )
    };
    let ctx_item_owned = |icon: Element<'a, Message>,
                          label: String,
                          label_color: iced::Color,
                          msg: Message,
                          palette: ThemePalette|
     -> Element<'a, Message> {
        ctx_item_owned(
            icon,
            ellipsize_menu_label(&label, label_max_chars),
            label_color,
            msg,
            palette,
        )
    };
    let ctx_entry_item = |icon: Element<'a, Message>,
                          label: &'a str,
                          label_color: iced::Color,
                          msg: Message,
                          palette: ThemePalette,
                          close_sub_on_hover: bool|
     -> Element<'a, Message> {
        ctx_entry_item_owned(
            icon,
            ellipsize_menu_label(label, label_max_chars),
            label_color,
            msg,
            palette,
            close_sub_on_hover,
        )
    };
    let ctx_entry_item_owned = |icon: Element<'a, Message>,
                                label: String,
                                label_color: iced::Color,
                                msg: Message,
                                palette: ThemePalette,
                                close_sub_on_hover: bool|
     -> Element<'a, Message> {
        ctx_entry_item_owned(
            icon,
            ellipsize_menu_label(&label, label_max_chars),
            label_color,
            msg,
            palette,
            close_sub_on_hover,
        )
    };
    let mut max_label_chars: usize = 0;
    let has_clipboard = app.clipboard.is_some();
    let show_open_as_root = fm_fs::supports_open_as_root();

    let mut items = column![].spacing(2).width(Length::Fill);
    let mut send_to_submenu: Option<(f32, std::path::PathBuf, std::path::PathBuf)> = None;
    let ctx_icon_color = palette.text_secondary;

    match &menu.kind {
        ContextMenuKind::NewMenu => {
            items = items
                .push(ctx_item(
                    icon_folder_plus().size(14).color(ctx_icon_color).into(),
                    strings.new_folder,
                    palette.text_primary,
                    Message::OpenCreateDialog(true),
                    palette,
                ))
                .push(ctx_item(
                    icon_file_plus().size(14).color(ctx_icon_color).into(),
                    strings.new_file,
                    palette.text_primary,
                    Message::OpenCreateDialog(false),
                    palette,
                ));
        }
        ContextMenuKind::Entry {
            index,
            path,
            is_dir,
            is_vault,
            is_shortcut,
            posix_mode,
        } => {
            let close_sub_on_hover = menu.send_to_open;
            let mut offset_y = 8.0_f32;
            const ROW_STEP: f32 = 30.0;
            const DIVIDER_STEP: f32 = 9.0;

            items = items.push(ctx_entry_item(
                icon_external_link().size(14).color(ctx_icon_color).into(),
                strings.open_item,
                palette.text_primary,
                Message::ActivateEntry(*index),
                palette,
                close_sub_on_hover,
            ));
            offset_y += ROW_STEP;

            let open_tab_targets = app
                .current_tab()
                .map(|tab| {
                    resolve_open_in_new_tab_targets(
                        path,
                        *is_dir,
                        &tab.visible_entries,
                        &tab.selection.selected_ids,
                    )
                })
                .unwrap_or_else(|| {
                    if *is_dir {
                        vec![path.clone()]
                    } else {
                        Vec::new()
                    }
                });

            if !open_tab_targets.is_empty() {
                let target_count = open_tab_targets.len();
                let open_tab_item = if target_count > 1 {
                    ctx_entry_item_owned(
                        icon_folder().size(14).color(ctx_icon_color).into(),
                        format!("{} ({target_count})", strings.open_in_new_tab),
                        palette.text_primary,
                        Message::OpenManyInNewTabs(open_tab_targets),
                        palette,
                        close_sub_on_hover,
                    )
                } else {
                    ctx_entry_item(
                        icon_folder().size(14).color(ctx_icon_color).into(),
                        strings.open_in_new_tab,
                        palette.text_primary,
                        Message::OpenManyInNewTabs(open_tab_targets),
                        palette,
                        close_sub_on_hover,
                    )
                };
                items = items.push(open_tab_item);
                offset_y += ROW_STEP;
            }

            items = items.push(ctx_entry_item(
                icon_file_text().size(14).color(ctx_icon_color).into(),
                strings.notes_edit_action,
                palette.text_primary,
                Message::OpenNoteEditorForPath(path.clone()),
                palette,
                close_sub_on_hover,
            ));
            offset_y += ROW_STEP;
            if *is_dir {
                if !fm_core::is_virtual_trash_path(path)
                    && !fm_fs::archive::is_inside_archive_path(path)
                {
                    let selected_dirs: Vec<std::path::PathBuf> = app
                        .current_tab()
                        .map(|t| {
                            t.visible_entries
                                .iter()
                                .filter(|e| {
                                    t.selection.selected_ids.contains(&e.id)
                                        && e.kind.is_dir_like()
                                        && !fm_core::is_virtual_readonly_dir(&e.path)
                                        && fm_fs::archive::split_archive_path(&e.path).is_none()
                                })
                                .map(|e| e.path.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                    let analyze_targets = if selected_dirs.is_empty() {
                        vec![path.clone()]
                    } else {
                        selected_dirs
                    };
                    items = items.push(ctx_entry_item(
                        icon_search().size(14).color(ctx_icon_color).into(),
                        strings.analyze_space,
                        palette.text_primary,
                        Message::DiskAnalyzer(DiskAnalyzerMsg::OpenForPaths(analyze_targets)),
                        palette,
                        close_sub_on_hover,
                    ));
                    offset_y += ROW_STEP;
                    items = items.push(ctx_entry_item(
                        icon_file_text().size(14).color(ctx_icon_color).into(),
                        strings.search_containing_label,
                        palette.text_primary,
                        Message::OpenDeepSearchIn(path.clone()),
                        palette,
                        close_sub_on_hover,
                    ));
                    offset_y += ROW_STEP;
                }
                if show_open_as_root
                    && !fm_core::is_virtual_trash_path(path)
                    && !fm_fs::archive::is_inside_archive_path(path)
                {
                    items = items.push(ctx_entry_item(
                        icon_shield_alert().size(14).color(ctx_icon_color).into(),
                        strings.open_as_root,
                        palette.text_primary,
                        Message::OpenAsRoot(path.clone()),
                        palette,
                        close_sub_on_hover,
                    ));
                    offset_y += ROW_STEP;
                }
                if *is_shortcut
                    && !fm_core::is_virtual_trash_path(path)
                    && !fm_fs::archive::is_inside_archive_path(path)
                {
                    items = items.push(ctx_entry_item(
                        icon_folder().size(14).color(ctx_icon_color).into(),
                        strings.open_target_location,
                        palette.text_primary,
                        Message::OpenShortcutTargetLocation(path.clone()),
                        palette,
                        close_sub_on_hover,
                    ));
                    offset_y += ROW_STEP;
                }
            } else {
                let sel_count_preview = app.current_tab().map(|t| t.selection.count()).unwrap_or(0);
                if *is_shortcut
                    && sel_count_preview <= 1
                    && !fm_core::is_virtual_trash_path(path)
                    && !fm_fs::archive::is_inside_archive_path(path)
                {
                    items = items.push(ctx_entry_item(
                        icon_folder().size(14).color(ctx_icon_color).into(),
                        strings.open_target_location,
                        palette.text_primary,
                        Message::OpenShortcutTargetLocation(path.clone()),
                        palette,
                        close_sub_on_hover,
                    ));
                    offset_y += ROW_STEP;
                }
                if sel_count_preview <= 1
                    && !fm_core::is_virtual_trash_path(path)
                    && !fm_fs::archive::is_inside_archive_path(path)
                    && fm_core::is_mountable_disk_image(path)
                {
                    items = items.push(ctx_entry_item(
                        icon_disc_3().size(14).color(ctx_icon_color).into(),
                        strings.mount_disk_image,
                        palette.text_primary,
                        Message::MountDiskImage(path.clone()),
                        palette,
                        close_sub_on_hover,
                    ));
                    offset_y += ROW_STEP;
                }
                if sel_count_preview <= 1
                    && !app.is_current_tab_trash()
                    && !app.is_current_tab_vault()
                    && !app.is_path_inside_unlocked_vault(path)
                    && !fm_core::is_virtual_trash_path(path)
                    && !fm_fs::archive::is_inside_archive_path(path)
                    && fm_fs::is_supported_wallpaper_image(path)
                {
                    max_label_chars = max_label_chars.max(strings.set_as_wallpaper.chars().count());
                    items = items.push(ctx_entry_item(
                        icon_image().size(14).color(ctx_icon_color).into(),
                        strings.set_as_wallpaper,
                        palette.text_primary,
                        Message::SetAsWallpaper(path.clone()),
                        palette,
                        close_sub_on_hover,
                    ));
                    offset_y += ROW_STEP;
                }
                if !fm_core::is_virtual_trash_path(path)
                    && !fm_fs::archive::is_inside_archive_path(path)
                {
                    items = items.push(ctx_entry_item(
                        icon_sliders_horizontal()
                            .size(14)
                            .color(ctx_icon_color)
                            .into(),
                        strings.open_with,
                        palette.text_primary,
                        Message::OpenWithDialog(path.clone()),
                        palette,
                        close_sub_on_hover,
                    ));
                    offset_y += ROW_STEP;
                }
                items = items.push(ctx_entry_item(
                    icon_eye().size(14).color(ctx_icon_color).into(),
                    strings.quicklook_title,
                    palette.text_primary,
                    Message::ToggleQuickLook,
                    palette,
                    close_sub_on_hover,
                ));
                offset_y += ROW_STEP;
            }
            let is_in_recent = app.is_current_tab_recent();
            let is_in_trash = app.is_current_tab_trash()
                || app
                    .places
                    .trash
                    .as_ref()
                    .is_some_and(|tr| path.starts_with(tr));
            if is_in_recent {
                items = items
                    .push(ctx_entry_item(
                        icon_folder().size(14).color(ctx_icon_color).into(),
                        strings.open_file_location,
                        palette.text_primary,
                        Message::OpenEntryParentLocation(path.clone()),
                        palette,
                        close_sub_on_hover,
                    ))
                    .push(ctx_entry_item(
                        icon_x().size(14).color(ctx_icon_color).into(),
                        strings.remove_from_recent,
                        palette.text_primary,
                        Message::RemoveFromRecent(path.clone()),
                        palette,
                        close_sub_on_hover,
                    ));
                offset_y += ROW_STEP * 2.0;
            }
            if is_in_trash {
                items = items.push(ctx_entry_item(
                    icon_rotate_ccw().size(14).color(ctx_icon_color).into(),
                    strings.restore_item,
                    palette.text_primary,
                    Message::RestoreFromTrash,
                    palette,
                    close_sub_on_hover,
                ));
                offset_y += ROW_STEP;
            }
            items = items.push(ctx_divider(palette)).push(ctx_entry_item(
                icon_copy().size(14).color(ctx_icon_color).into(),
                strings.copy,
                palette.text_primary,
                Message::CopySelected,
                palette,
                close_sub_on_hover,
            ));
            offset_y += DIVIDER_STEP + ROW_STEP;
            if !is_in_trash {
                items = items.push(ctx_entry_item(
                    icon_scissors().size(14).color(ctx_icon_color).into(),
                    strings.cut,
                    palette.text_primary,
                    Message::CutSelected,
                    palette,
                    close_sub_on_hover,
                ));
                offset_y += ROW_STEP;
                if has_clipboard && !is_in_recent {
                    items = items.push(ctx_entry_item(
                        icon_clipboard_paste().size(14).color(ctx_icon_color).into(),
                        strings.paste,
                        palette.text_primary,
                        Message::PasteClipboard,
                        palette,
                        close_sub_on_hover,
                    ));
                    offset_y += ROW_STEP;
                }
            }
            items = items.push(ctx_entry_item(
                icon_clipboard_copy().size(14).color(ctx_icon_color).into(),
                strings.copy_path,
                palette.text_primary,
                Message::CopyPath(path.clone()),
                palette,
                close_sub_on_hover,
            ));
            offset_y += ROW_STEP;
            let sel_count = app.current_tab().map(|t| t.selection.count()).unwrap_or(0);
            if !is_in_trash && !fm_fs::archive::is_inside_archive_path(path) {
                match rename_menu_action(sel_count) {
                    RenameMenuAction::Bulk => {
                        items = items.push(ctx_entry_item(
                            icon_pencil().size(14).color(ctx_icon_color).into(),
                            strings.br_menu_item,
                            palette.text_primary,
                            Message::OpenBulkRenameDialog,
                            palette,
                            close_sub_on_hover,
                        ));
                    }
                    RenameMenuAction::Single => {
                        items = items.push(ctx_entry_item(
                            icon_pencil().size(14).color(ctx_icon_color).into(),
                            strings.rename,
                            palette.text_primary,
                            Message::OpenRenameDialog,
                            palette,
                            close_sub_on_hover,
                        ));
                    }
                }
                offset_y += ROW_STEP;
            }
            let can_send_to_shortcut = !is_in_trash
                && !fm_core::is_virtual_trash_path(path)
                && !fm_fs::archive::is_inside_archive_path(path);
            if can_send_to_shortcut {
                let trigger_y = offset_y;
                items = items.push(ctx_submenu_trigger(
                    icon_send().size(14).color(ctx_icon_color).into(),
                    strings.ctx_send_to,
                    menu.send_to_open,
                    palette,
                ));
                if menu.send_to_open {
                    let here_dir = path
                        .parent()
                        .map(Path::to_path_buf)
                        .or_else(|| app.current_tab().map(|t| t.current_path.clone()))
                        .unwrap_or_default();
                    send_to_submenu = Some((trigger_y, path.clone(), here_dir));
                }
            }
            let tab_is_writable_local = !is_in_trash
                && !is_in_recent
                && app.current_tab().is_some_and(|t| {
                    !fm_core::is_virtual_readonly_dir(&t.current_path)
                        && fm_fs::archive::split_archive_path(&t.current_path).is_none()
                });
            if tab_is_writable_local {
                let in_vault =
                    app.is_current_tab_vault() || app.is_path_inside_unlocked_vault(path);
                let can_extract = !in_vault
                    && sel_count <= 1
                    && !*is_dir
                    && fm_fs::archive::detect_archive_kind(path).is_some();
                let can_compress = !in_vault;
                if can_extract || can_compress || *is_dir {
                    items = items.push(ctx_divider(palette));
                }
                if can_extract {
                    let folder_hint = path
                        .file_name()
                        .map(|n| fm_core::strip_known_archive_suffix(&n.to_string_lossy()))
                        .unwrap_or_default();
                    let subdir_label =
                        format_extract_subdir_label(strings.arch_extract_subdir, &folder_hint);
                    max_label_chars = max_label_chars.max(subdir_label.chars().count());
                    items = items
                        .push(ctx_entry_item(
                            icon_file_archive().size(14).color(ctx_icon_color).into(),
                            strings.arch_extract_here,
                            palette.text_primary,
                            Message::Archive(ArchiveUiMsg::Extract {
                                archive_path: path.clone(),
                                mode: fm_core::ExtractTargetMode::Here,
                            }),
                            palette,
                            close_sub_on_hover,
                        ))
                        .push(ctx_entry_item_owned(
                            icon_folder_plus().size(14).color(ctx_icon_color).into(),
                            subdir_label,
                            palette.text_primary,
                            Message::Archive(ArchiveUiMsg::Extract {
                                archive_path: path.clone(),
                                mode: fm_core::ExtractTargetMode::Subfolder,
                            }),
                            palette,
                            close_sub_on_hover,
                        ));
                }
                if can_compress {
                    items = items
                        .push(ctx_entry_item(
                            icon_file_archive().size(14).color(ctx_icon_color).into(),
                            strings.arch_add_7z,
                            palette.text_primary,
                            Message::Archive(ArchiveUiMsg::QuickAddSevenZ),
                            palette,
                            close_sub_on_hover,
                        ))
                        .push(ctx_entry_item(
                            icon_file_archive().size(14).color(ctx_icon_color).into(),
                            strings.arch_compress_as,
                            palette.text_primary,
                            Message::Archive(ArchiveUiMsg::OpenCompressDialog),
                            palette,
                            close_sub_on_hover,
                        ));
                }
                if can_compress && !*is_vault {
                    items = items.push(ctx_entry_item(
                        icon_send().size(14).color(ctx_icon_color).into(),
                        strings.p2p_ctx_send,
                        palette.text_primary,
                        Message::SendSelectionToP2p,
                        palette,
                        close_sub_on_hover,
                    ));
                }
                if *is_dir {
                    items = items.push(ctx_entry_item(
                        icon_search().size(14).color(ctx_icon_color).into(),
                        strings.dup_menu_action,
                        palette.text_primary,
                        Message::DuplicateFinder(DuplicateFinderMsg::OpenForPath(path.clone())),
                        palette,
                        close_sub_on_hover,
                    ));
                    if *is_vault {
                        if app.is_vault_unlocked(path) {
                            items = items.push(ctx_entry_item(
                                icon_lock().size(14).color(ctx_icon_color).into(),
                                strings.vault_lock_now,
                                palette.text_primary,
                                Message::LockVault(path.clone()),
                                palette,
                                close_sub_on_hover,
                            ));
                        }
                        max_label_chars = max_label_chars
                            .max(strings.vault_backup_key_action.chars().count())
                            .max(strings.vault_recover_key_action.chars().count());
                        items = items
                            .push(ctx_entry_item(
                                icon_shield_check().size(14).color(ctx_icon_color).into(),
                                "Alterar senha do cofre...",
                                palette.text_primary,
                                Message::OpenChangeVaultPasswordModal(path.clone()),
                                palette,
                                close_sub_on_hover,
                            ))
                            .push(ctx_entry_item(
                                icon_lock().size(14).color(ctx_icon_color).into(),
                                strings.vault_backup_key_action,
                                palette.text_primary,
                                Message::OpenExportVaultKeyModal(path.clone()),
                                palette,
                                close_sub_on_hover,
                            ))
                            .push(ctx_entry_item(
                                icon_rotate_ccw().size(14).color(ctx_icon_color).into(),
                                strings.vault_recover_key_action,
                                palette.text_primary,
                                Message::OpenRecoverVaultKeyModal(path.clone()),
                                palette,
                                close_sub_on_hover,
                            ));
                    } else if fm_core::is_recoverable_vault_dir(path) {
                        max_label_chars =
                            max_label_chars.max(strings.vault_recover_key_action.chars().count());
                        items = items.push(ctx_entry_item(
                            icon_rotate_ccw().size(14).color(ctx_icon_color).into(),
                            strings.vault_recover_key_action,
                            palette.text_primary,
                            Message::OpenRecoverVaultKeyModal(path.clone()),
                            palette,
                            close_sub_on_hover,
                        ));
                    } else if app.active_vault_root_for_path(path).is_none() {
                        max_label_chars = max_label_chars
                            .max(strings.vault_encrypt_folder_action.chars().count());
                        items = items.push(ctx_entry_item(
                            icon_lock().size(14).color(ctx_icon_color).into(),
                            strings.vault_encrypt_folder_action,
                            palette.text_primary,
                            Message::OpenEncryptFolderVaultModal(path.clone()),
                            palette,
                            close_sub_on_hover,
                        ));
                    }
                }
            }
            if !is_in_trash && let Some(mode) = *posix_mode {
                let exec_enabled = is_posix_executable(mode);
                let next_mode = toggle_posix_executable_mode(mode);
                items = items
                    .push(ctx_divider(palette))
                    .push(
                        container(
                            text(strings.permissions.to_uppercase())
                                .size(10)
                                .font(FONT_MONO_BOLD)
                                .color(palette.text_muted),
                        )
                        .padding([2, 10]),
                    )
                    .push(ctx_entry_item(
                        perm_checkbox_box(exec_enabled, palette),
                        strings.perm_allow_exec,
                        palette.text_primary,
                        Message::ToggleEntryExecutable {
                            path: path.clone(),
                            next_mode,
                        },
                        palette,
                        close_sub_on_hover,
                    ));
            }
            let force_permanent = is_in_trash
                || app.is_current_tab_vault()
                || app.is_path_inside_unlocked_vault(path);
            items = items
                .push(ctx_entry_item(
                    icon_info().size(14).color(palette.text_secondary).into(),
                    strings.properties,
                    palette.text_primary,
                    Message::OpenProperties(path.clone()),
                    palette,
                    close_sub_on_hover,
                ))
                .push(ctx_divider(palette))
                .push(ctx_entry_item(
                    icon_trash_2().size(14).color(palette.status_error).into(),
                    if force_permanent {
                        strings.delete_permanent
                    } else {
                        strings.move_to_trash
                    },
                    palette.status_error,
                    Message::RequestDelete(force_permanent),
                    palette,
                    close_sub_on_hover,
                ));
        }
        ContextMenuKind::SidebarPlace { path, is_favorite } => {
            items = items
                .push(ctx_item(
                    icon_external_link().size(14).color(ctx_icon_color).into(),
                    strings.open_item,
                    palette.text_primary,
                    Message::NavigateTo(path.clone()),
                    palette,
                ))
                .push(ctx_item(
                    icon_folder().size(14).color(ctx_icon_color).into(),
                    strings.open_in_new_tab,
                    palette.text_primary,
                    Message::OpenInNewTab(path.clone()),
                    palette,
                ));
            if show_open_as_root && !fm_core::is_virtual_readonly_dir(path) {
                items = items.push(ctx_item(
                    icon_shield_alert().size(14).color(ctx_icon_color).into(),
                    strings.open_as_root,
                    palette.text_primary,
                    Message::OpenAsRoot(path.clone()),
                    palette,
                ));
            }
            if !fm_core::is_virtual_readonly_dir(path) {
                items = items.push(ctx_item(
                    icon_search().size(14).color(ctx_icon_color).into(),
                    strings.analyze_space,
                    palette.text_primary,
                    Message::DiskAnalyzer(DiskAnalyzerMsg::OpenForPaths(vec![path.clone()])),
                    palette,
                ));
                items = items.push(ctx_item(
                    icon_file_text().size(14).color(ctx_icon_color).into(),
                    strings.search_containing_label,
                    palette.text_primary,
                    Message::OpenDeepSearchIn(path.clone()),
                    palette,
                ));
            }
            items = items.push(ctx_item(
                icon_clipboard_copy().size(14).color(ctx_icon_color).into(),
                strings.copy_path,
                palette.text_primary,
                Message::CopyPath(path.clone()),
                palette,
            ));
            if !fm_core::is_virtual_recent_path(path) {
                items = items.push(ctx_item(
                    icon_info().size(14).color(ctx_icon_color).into(),
                    strings.properties,
                    palette.text_primary,
                    Message::OpenProperties(path.clone()),
                    palette,
                ));
            }
            if fm_core::is_virtual_trash_path(path) {
                items = items.push(ctx_divider(palette)).push(ctx_item(
                    icon_trash_2().size(14).color(palette.status_error).into(),
                    strings.empty_trash,
                    palette.status_error,
                    Message::RequestEmptyTrash,
                    palette,
                ));
            } else if fm_core::is_virtual_recent_path(path) {
                items = items.push(ctx_divider(palette)).push(ctx_item(
                    icon_trash_2().size(14).color(palette.status_error).into(),
                    strings.clear_recent_files,
                    palette.status_error,
                    Message::ClearRecentFiles,
                    palette,
                ));
            } else if *is_favorite {
                items = items.push(ctx_divider(palette)).push(ctx_item(
                    icon_star_off().size(14).color(palette.status_error).into(),
                    strings.remove_favorite,
                    palette.status_error,
                    Message::RemoveFavorite(path.clone()),
                    palette,
                ));
            }
        }
        ContextMenuKind::Drive {
            label,
            mount_path,
            device_path,
            is_mounted,
            can_unmount,
            is_ejectable,
            is_disk_image,
        } => {
            if *is_mounted {
                items = items
                    .push(ctx_item(
                        icon_external_link().size(14).color(ctx_icon_color).into(),
                        strings.open_item,
                        palette.text_primary,
                        Message::NavigateTo(mount_path.clone()),
                        palette,
                    ))
                    .push(ctx_item(
                        icon_folder().size(14).color(ctx_icon_color).into(),
                        strings.open_in_new_tab,
                        palette.text_primary,
                        Message::OpenInNewTab(mount_path.clone()),
                        palette,
                    ));
                if show_open_as_root {
                    items = items.push(ctx_item(
                        icon_shield_alert().size(14).color(ctx_icon_color).into(),
                        strings.open_as_root,
                        palette.text_primary,
                        Message::OpenAsRoot(mount_path.clone()),
                        palette,
                    ));
                }
                items = items.push(ctx_item(
                    icon_search().size(14).color(ctx_icon_color).into(),
                    strings.analyze_space,
                    palette.text_primary,
                    Message::DiskAnalyzer(DiskAnalyzerMsg::OpenForPaths(vec![mount_path.clone()])),
                    palette,
                ));
                items = items
                    .push(ctx_item(
                        icon_clipboard_copy().size(14).color(ctx_icon_color).into(),
                        strings.copy_path,
                        palette.text_primary,
                        Message::CopyPath(mount_path.clone()),
                        palette,
                    ))
                    .push(ctx_item(
                        icon_info().size(14).color(ctx_icon_color).into(),
                        strings.properties,
                        palette.text_primary,
                        Message::OpenProperties(mount_path.clone()),
                        palette,
                    ));
                if *can_unmount || *is_ejectable {
                    items = items.push(ctx_divider(palette));
                }
                if *can_unmount {
                    items = items.push(ctx_item(
                        icon_arrow_up_from_line()
                            .size(14)
                            .color(ctx_icon_color)
                            .into(),
                        if *is_disk_image {
                            strings.unmount_disk_image
                        } else {
                            strings.unmount_drive
                        },
                        palette.text_primary,
                        Message::UnmountDrive {
                            device_path: device_path.clone(),
                            mount_path: Some(mount_path.clone()),
                            label: label.clone(),
                        },
                        palette,
                    ));
                }
                if *is_ejectable && !*is_disk_image {
                    items = items.push(ctx_item(
                        icon_power().size(14).color(ctx_icon_color).into(),
                        strings.eject_safely,
                        palette.text_primary,
                        Message::EjectDrive {
                            device_path: device_path.clone(),
                            mount_path: Some(mount_path.clone()),
                            label: label.clone(),
                        },
                        palette,
                    ));
                }
            } else if let Some(dev) = device_path {
                items = items.push(ctx_item(
                    icon_plug().size(14).color(ctx_icon_color).into(),
                    strings.mount_drive,
                    palette.text_primary,
                    Message::MountAndOpenDrive(dev.clone()),
                    palette,
                ));
                if *is_ejectable {
                    items = items.push(ctx_divider(palette)).push(ctx_item(
                        icon_power().size(14).color(ctx_icon_color).into(),
                        strings.eject_safely,
                        palette.text_primary,
                        Message::EjectDrive {
                            device_path: Some(dev.clone()),
                            mount_path: None,
                            label: label.clone(),
                        },
                        palette,
                    ));
                }
            }
        }
        ContextMenuKind::FilterMenu => {
            if let Some(tab) = app.current_tab() {
                let active_ext = tab.extension_filter.as_deref();
                items = items.push(ctx_item_owned(
                    icon_filter()
                        .size(14)
                        .color(if active_ext.is_none() {
                            palette.accent_primary
                        } else {
                            ctx_icon_color
                        })
                        .into(),
                    strings.filter_all.to_owned(),
                    if active_ext.is_none() {
                        palette.accent_primary
                    } else {
                        palette.text_primary
                    },
                    Message::SetExtensionFilter(None),
                    palette,
                ));
                items = items.push(ctx_item_owned(
                    icon_folder()
                        .size(14)
                        .color(if active_ext == Some(DIR_FILTER_SENTINEL) {
                            palette.accent_primary
                        } else {
                            ctx_icon_color
                        })
                        .into(),
                    strings.directories_only.to_owned(),
                    if active_ext == Some(DIR_FILTER_SENTINEL) {
                        palette.accent_primary
                    } else {
                        palette.text_primary
                    },
                    Message::SetExtensionFilter(Some(DIR_FILTER_SENTINEL.into())),
                    palette,
                ));
                items = items.push(ctx_divider(palette)).push(
                    container(
                        container(
                            text_input(strings.filter_ext_placeholder, &app.filter_ext_draft)
                                .id(filter_ext_input_id())
                                .size(12)
                                .font(FONT_UI)
                                .padding([5, 8])
                                .width(Length::Fill)
                                .style(styles::search_input_style(palette))
                                .on_input(Message::FilterExtDraftChanged)
                                .on_submit(Message::SubmitFilterExtDraft),
                        )
                        .padding([2, 4])
                        .style(move |_| {
                            styles::panel_surface(palette.surface_low, palette.accent_border, 8.0)
                        }),
                    )
                    .padding([4, 4]),
                );
            }
        }
        ContextMenuKind::LanguageMenu => {
            let auto_active = !app.config.language_customized;
            items = items
                .push(ctx_item(
                    if auto_active {
                        icon_check().size(14).color(palette.accent_primary).into()
                    } else {
                        Space::new().width(14).height(14).into()
                    },
                    strings.follow_system,
                    if auto_active {
                        palette.accent_primary
                    } else {
                        palette.text_primary
                    },
                    Message::UseSystemLanguage,
                    palette,
                ))
                .push(ctx_divider(palette));
            for lang in Language::ALL {
                let active = app.config.language_customized && app.config.language == lang;
                items = items.push(ctx_item(
                    if active {
                        icon_check().size(14).color(palette.accent_primary).into()
                    } else {
                        Space::new().width(14).height(14).into()
                    },
                    lang.native_name(),
                    if active {
                        palette.accent_primary
                    } else {
                        palette.text_primary
                    },
                    Message::SetLanguage(lang),
                    palette,
                ));
            }
        }
        ContextMenuKind::PreferencesMenu => {
            items = items
                .push(ctx_item(
                    icon_settings().size(14).color(ctx_icon_color).into(),
                    strings.preferences,
                    palette.text_primary,
                    Message::OpenPreferences,
                    palette,
                ))
                .push(ctx_item(
                    icon_info().size(14).color(ctx_icon_color).into(),
                    strings.about_tab,
                    palette.text_primary,
                    Message::OpenAbout,
                    palette,
                ));
        }
        ContextMenuKind::ViewPopover => {
            let current_mode = app
                .current_tab()
                .map(|t| t.view_mode)
                .unwrap_or(ViewMode::Grid);
            let show_hidden = app.current_tab().is_some_and(|t| t.show_hidden);
            let sys_icons = app.config.icon_theme_mode == IconThemeMode::HostSystem;
            let is_detail = current_mode == ViewMode::DetailTable;
            let (size_min, size_max, size_val) = if is_detail {
                (
                    crate::views::virtualized::DETAIL_ICON_SIZE_MIN,
                    crate::views::virtualized::DETAIL_ICON_SIZE_MAX,
                    crate::views::virtualized::clamp_detail_icon_size(app.config.detail_icon_size),
                )
            } else {
                (
                    crate::views::virtualized::GRID_CARD_WIDTH_MIN,
                    crate::views::virtualized::GRID_CARD_WIDTH_MAX,
                    crate::views::virtualized::clamp_grid_card_width(app.config.grid_card_width),
                )
            };
            let card_px = size_val.round() as u32;

            let layout_btn =
                |icon: iced::widget::Text<'a, iced::Theme>, label: &'static str, mode: ViewMode| {
                    let active = current_mode == mode;
                    button(
                        column![
                            icon.color(if active {
                                palette.accent_primary
                            } else {
                                palette.text_secondary
                            }),
                            text(label)
                                .size(11.5)
                                .font(if active { FONT_UI_SEMIBOLD } else { FONT_UI })
                                .color(if active {
                                    palette.accent_primary
                                } else {
                                    palette.text_primary
                                }),
                        ]
                        .spacing(4)
                        .width(Length::Fill)
                        .align_x(Center),
                    )
                    .width(Length::Fill)
                    .padding([8, 10])
                    .style(styles::tab_button(palette, active))
                    .on_press(Message::SetViewMode(mode))
                };

            let layout_track = container(
                row![
                    layout_btn(
                        icon_layout_grid().size(16),
                        strings.view_popover_grid,
                        ViewMode::Grid,
                    ),
                    layout_btn(
                        icon_list().size(16),
                        strings.view_popover_details,
                        ViewMode::DetailTable,
                    ),
                ]
                .spacing(4)
                .align_y(Center),
            )
            .width(Length::Fill)
            .padding(3)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

            let size_slider = row![
                button(icon_layout_grid().size(12).color(palette.text_muted))
                    .padding([4, 5])
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press(Message::StepGridCardWidth(-16.0)),
                slider(
                    size_min..=size_max,
                    size_val,
                    Message::SetGridCardWidthSlider,
                )
                .step(4.0_f32)
                .width(Length::Fill)
                .style(styles::themed_slider_style(palette)),
                button(icon_layout_grid().size(16).color(palette.text_muted))
                    .padding([4, 5])
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press(Message::StepGridCardWidth(16.0)),
            ]
            .spacing(8)
            .align_y(Center);

            let switch_row = |label: &'static str,
                              shortcut: Option<&'static str>,
                              checked: bool,
                              msg: Message| {
                let mut r = row![
                    text(label)
                        .size(12)
                        .font(FONT_UI)
                        .color(palette.text_primary),
                    space::horizontal(),
                ]
                .spacing(8)
                .align_y(Center);
                if let Some(kbd) = shortcut {
                    r = r.push(
                        container(
                            text(kbd)
                                .size(10)
                                .font(FONT_MONO)
                                .color(palette.text_secondary),
                        )
                        .padding([2, 6])
                        .style(styles::badge_container(
                            palette.surface_high,
                            palette.border,
                            palette.text_secondary,
                            6.0,
                        )),
                    );
                }
                r.push(
                    toggler(checked)
                        .size(18.0)
                        .style(styles::themed_toggler_style(palette))
                        .on_toggle(move |_| msg.clone()),
                )
            };

            let popover_body = column![
                text(strings.view_popover_layout)
                    .size(11)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_muted),
                layout_track,
                column![
                    row![
                        text(strings.view_popover_item_size)
                            .size(12)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_primary),
                        space::horizontal(),
                        text(format!("{card_px} px"))
                            .size(11.5)
                            .font(FONT_MONO)
                            .color(palette.text_secondary),
                    ]
                    .align_y(Center),
                    size_slider,
                ]
                .spacing(6),
                ctx_divider(palette),
                switch_row(
                    strings.view_popover_show_hidden,
                    Some("Ctrl+H"),
                    show_hidden,
                    Message::ToggleHidden,
                ),
                switch_row(
                    strings.view_popover_system_icons,
                    None,
                    sys_icons,
                    Message::ToggleSystemIcons,
                ),
                switch_row(
                    strings.view_popover_group_grid,
                    None,
                    app.config.grid_group_folders,
                    Message::ToggleGridGroupFolders,
                ),
                switch_row(
                    strings.view_popover_center_grid,
                    None,
                    app.config.grid_center_items,
                    Message::ToggleGridCenterItems,
                ),
                switch_row(
                    strings.view_popover_show_extensions,
                    None,
                    app.config.show_file_extensions,
                    Message::ToggleShowFileExtensions,
                ),
            ]
            .spacing(10)
            .padding([6, 8]);

            items = items.push(popover_body);
        }
        ContextMenuKind::SortPopover => {
            let current_sort = app.current_tab().map(|t| t.sort).unwrap_or_default();

            let dir_btn = |icon: iced::widget::Text<'a, iced::Theme>, dir: SortDirection| {
                let active = current_sort.direction == dir;
                button(icon.color(if active {
                    palette.accent_primary
                } else {
                    palette.text_secondary
                }))
                .padding([5, 10])
                .style(styles::tab_button(palette, active))
                .on_press(Message::SetSortDirection(dir))
            };

            let dir_toggle = container(
                row![
                    dir_btn(icon_arrow_up().size(13), SortDirection::Ascending),
                    dir_btn(icon_arrow_down().size(13), SortDirection::Descending),
                ]
                .spacing(2)
                .align_y(Center),
            )
            .padding(2)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 8.0));

            let field_btn = |label: &'static str, field: SortField| {
                let active = current_sort.field == field;
                button(
                    text(label)
                        .size(12)
                        .font(if active { FONT_UI_BOLD } else { FONT_UI })
                        .color(if active {
                            palette.text_primary
                        } else {
                            palette.text_secondary
                        })
                        .wrapping(text::Wrapping::None),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(styles::tab_button(palette, active))
                .on_press(Message::SetSortField(field))
            };

            let fields_grid = container(
                column![
                    row![
                        field_btn(strings.col_name, SortField::Name),
                        field_btn(strings.col_modified, SortField::Modified),
                    ]
                    .spacing(4),
                    row![
                        field_btn(strings.col_type, SortField::Kind),
                        field_btn(strings.col_size, SortField::Size),
                    ]
                    .spacing(4),
                    row![
                        field_btn(strings.created, SortField::Created),
                        field_btn(strings.permissions, SortField::Permissions),
                    ]
                    .spacing(4),
                ]
                .spacing(4),
            )
            .width(Length::Fill)
            .padding(4)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0));

            let popover_body = column![
                row![
                    text(strings.sort_popover_title)
                        .size(12)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_secondary),
                    space::horizontal(),
                    dir_toggle,
                ]
                .align_y(Center),
                fields_grid,
            ]
            .spacing(8)
            .padding([6, 8])
            .width(Length::Fill);

            items = items.push(popover_body);
        }
        ContextMenuKind::Background => {
            if !app.is_current_tab_trash() && !app.is_current_tab_recent() {
                items = items
                    .push(ctx_item(
                        icon_folder_plus().size(14).color(ctx_icon_color).into(),
                        strings.new_folder,
                        palette.text_primary,
                        Message::OpenCreateDialog(true),
                        palette,
                    ))
                    .push(ctx_item(
                        icon_file_plus().size(14).color(ctx_icon_color).into(),
                        strings.new_file,
                        palette.text_primary,
                        Message::OpenCreateDialog(false),
                        palette,
                    ))
                    .push(ctx_item(
                        icon_lock().size(14).color(ctx_icon_color).into(),
                        strings.vault_new_action,
                        palette.text_primary,
                        Message::OpenCreateVaultModal,
                        palette,
                    ));
                if has_clipboard {
                    items = items.push(ctx_item(
                        icon_clipboard_paste().size(14).color(ctx_icon_color).into(),
                        strings.paste,
                        palette.text_primary,
                        Message::PasteClipboard,
                        palette,
                    ));
                }
                items = items.push(ctx_divider(palette));
            } else if app.is_current_tab_recent() {
                items = items
                    .push(ctx_item(
                        icon_trash_2().size(14).color(palette.status_error).into(),
                        strings.clear_recent_files,
                        palette.status_error,
                        Message::ClearRecentFiles,
                        palette,
                    ))
                    .push(ctx_divider(palette));
            }
            items = items.push(ctx_item(
                icon_check_square().size(14).color(ctx_icon_color).into(),
                strings.select_all,
                palette.text_primary,
                Message::SelectAll,
                palette,
            ));
            if let Some(tab) = app.current_tab() {
                items = items.push(ctx_item(
                    icon_clipboard_copy().size(14).color(ctx_icon_color).into(),
                    strings.copy_path,
                    palette.text_primary,
                    Message::CopyPath(tab.current_path.clone()),
                    palette,
                ));
            }
            items = items.push(ctx_item(
                icon_terminal().size(14).color(ctx_icon_color).into(),
                strings.open_terminal,
                palette.text_primary,
                Message::OpenTerminal,
                palette,
            ));
            if let Some(top_undo) = app.undo_stack.last() {
                let undo_label = match top_undo {
                    UndoAction::Trash { .. } => strings.undo_trash_action,
                    UndoAction::BulkRename { .. } => strings.br_undo_last,
                    UndoAction::Rename { .. } => strings.undo_action,
                };
                items = items.push(ctx_item(
                    icon_rotate_ccw().size(14).color(ctx_icon_color).into(),
                    undo_label,
                    palette.text_primary,
                    Message::UndoLastAction,
                    palette,
                ));
            } else if app.last_bulk_rename_undo.is_some() {
                items = items.push(ctx_item(
                    icon_rotate_ccw().size(14).color(ctx_icon_color).into(),
                    strings.br_undo_last,
                    palette.text_primary,
                    Message::UndoLastBulkRename,
                    palette,
                ));
            }
            if let Some(tab) = app.current_tab() {
                let can_scan_dups = !fm_core::is_virtual_readonly_dir(&tab.current_path)
                    && fm_fs::archive::split_archive_path(&tab.current_path).is_none();
                if can_scan_dups {
                    items = items
                        .push(ctx_item(
                            icon_search().size(14).color(ctx_icon_color).into(),
                            strings.dup_menu_action,
                            palette.text_primary,
                            Message::DuplicateFinder(DuplicateFinderMsg::OpenForCurrentDir),
                            palette,
                        ))
                        .push(ctx_item(
                            icon_search().size(14).color(ctx_icon_color).into(),
                            strings.analyze_space,
                            palette.text_primary,
                            Message::DiskAnalyzer(DiskAnalyzerMsg::OpenForCurrentDir),
                            palette,
                        ));
                }
                if show_open_as_root && can_scan_dups {
                    items = items.push(ctx_item(
                        icon_shield_alert().size(14).color(ctx_icon_color).into(),
                        strings.open_as_root,
                        palette.text_primary,
                        Message::OpenAsRoot(tab.current_path.clone()),
                        palette,
                    ));
                }
                items = items.push(ctx_divider(palette)).push(ctx_item(
                    icon_info().size(14).color(ctx_icon_color).into(),
                    strings.properties,
                    palette.text_primary,
                    Message::OpenProperties(tab.current_path.clone()),
                    palette,
                ));
            }
        }
        ContextMenuKind::TelegramEntry { entry_id } => {
            let tg = &app.telegram_drive;
            let sel_ids = tg.ordered_selected_ids();
            let sel_count = sel_ids.len().max(1);
            let multi = sel_count > 1;
            let in_trash = tg.section == fm_telegram::TelegramSection::Trash;
            let entry_opt = tg.catalog.entries.iter().find(|e| e.id == *entry_id);

            if let Some(entry) = entry_opt {
                let is_folder = entry.is_folder();
                let count_suffix = if multi {
                    format!(" ({sel_count})")
                } else {
                    String::new()
                };

                if in_trash {
                    items = items
                        .push(ctx_item_owned(
                            icon_rotate_ccw().size(14).color(ctx_icon_color).into(),
                            format!("{}{count_suffix}", strings.tg_restore),
                            palette.text_primary,
                            Message::Telegram(TelegramDriveMsg::RestoreSelected),
                            palette,
                        ))
                        .push(ctx_divider(palette))
                        .push(ctx_item_owned(
                            icon_trash_2().size(14).color(palette.status_error).into(),
                            format!("{}{count_suffix}", strings.delete_permanent),
                            palette.status_error,
                            Message::Telegram(TelegramDriveMsg::RequestDeleteSelectedPermanent),
                            palette,
                        ));
                } else {
                    if !multi {
                        let open_msg = if is_folder {
                            Message::Telegram(TelegramDriveMsg::OpenFolder(entry.full_cloud_path()))
                        } else {
                            Message::Telegram(TelegramDriveMsg::OpenEntry(entry.id.clone()))
                        };
                        items = items.push(ctx_item(
                            icon_external_link().size(14).color(ctx_icon_color).into(),
                            strings.open_item,
                            palette.text_primary,
                            open_msg,
                            palette,
                        ));
                    }

                    let has_downloadable = if multi {
                        tg.visible_entries()
                            .iter()
                            .any(|e| tg.selected_ids.contains(&e.id) && !e.is_folder())
                    } else {
                        !is_folder
                    };
                    if has_downloadable {
                        items = items.push(ctx_item_owned(
                            icon_download().size(14).color(ctx_icon_color).into(),
                            format!("{}{count_suffix}", strings.tg_download),
                            palette.text_primary,
                            if multi {
                                Message::Telegram(TelegramDriveMsg::DownloadSelected)
                            } else {
                                Message::Telegram(TelegramDriveMsg::DownloadEntry(entry.id.clone()))
                            },
                            palette,
                        ));
                    }

                    items = items
                        .push(ctx_divider(palette))
                        .push(ctx_item_owned(
                            icon_copy().size(14).color(ctx_icon_color).into(),
                            format!("{}{count_suffix}", strings.copy),
                            palette.text_primary,
                            Message::Telegram(TelegramDriveMsg::CopySelected),
                            palette,
                        ))
                        .push(ctx_item_owned(
                            icon_scissors().size(14).color(ctx_icon_color).into(),
                            format!("{}{count_suffix}", strings.cut),
                            palette.text_primary,
                            Message::Telegram(TelegramDriveMsg::CutSelected),
                            palette,
                        ));

                    if let Some(cb) = &tg.clipboard
                        && !cb.entry_ids.is_empty()
                    {
                        let paste_label = match cb.mode {
                            TelegramClipboardMode::Copy => {
                                format!("{} ({})", strings.paste, cb.entry_ids.len())
                            }
                            TelegramClipboardMode::Cut => {
                                format!("Mover aqui ({})", cb.entry_ids.len())
                            }
                        };
                        items = items.push(ctx_item_owned(
                            icon_clipboard_paste().size(14).color(ctx_icon_color).into(),
                            paste_label,
                            palette.text_primary,
                            Message::Telegram(TelegramDriveMsg::PasteTelegramClipboard),
                            palette,
                        ));
                    }

                    items = items.push(ctx_divider(palette));

                    if !multi {
                        items = items.push(ctx_item(
                            icon_pencil().size(14).color(ctx_icon_color).into(),
                            strings.rename,
                            palette.text_primary,
                            Message::Telegram(TelegramDriveMsg::OpenRenameDialog(
                                entry.id.clone(),
                                entry.name.clone(),
                            )),
                            palette,
                        ));
                    }

                    let all_starred = if multi {
                        tg.visible_entries()
                            .iter()
                            .filter(|e| tg.selected_ids.contains(&e.id))
                            .all(|e| e.starred)
                    } else {
                        entry.starred
                    };
                    items = items.push(ctx_item_owned(
                        if all_starred {
                            icon_star_off().size(14).color(ctx_icon_color).into()
                        } else {
                            icon_star().size(14).color(ctx_icon_color).into()
                        },
                        if all_starred {
                            format!("Remover estrela{count_suffix}")
                        } else {
                            format!("Favoritar com estrela{count_suffix}")
                        },
                        palette.text_primary,
                        Message::Telegram(TelegramDriveMsg::SetStarSelected(!all_starred)),
                        palette,
                    ));

                    let all_archived = if multi {
                        tg.visible_entries()
                            .iter()
                            .filter(|e| tg.selected_ids.contains(&e.id))
                            .all(|e| e.archived)
                    } else {
                        entry.archived
                    };
                    items = items.push(ctx_item_owned(
                        icon_archive().size(14).color(ctx_icon_color).into(),
                        if all_archived {
                            format!("{}{count_suffix}", strings.tg_unarchive)
                        } else {
                            format!("{}{count_suffix}", strings.tg_archive)
                        },
                        palette.text_primary,
                        Message::Telegram(TelegramDriveMsg::SetArchiveSelected(!all_archived)),
                        palette,
                    ));

                    if !multi && !is_folder && entry.folder_path.starts_with("/Backups") {
                        items = items.push(ctx_item(
                            icon_clock().size(14).color(ctx_icon_color).into(),
                            "Versões anteriores",
                            palette.text_primary,
                            Message::Telegram(TelegramDriveMsg::InspectEntryVersions {
                                entry_id: entry.id.clone(),
                                entry_name: entry.name.clone(),
                            }),
                            palette,
                        ));
                    }

                    items = items
                        .push(ctx_divider(palette))
                        .push(ctx_item_owned(
                            icon_trash_2().size(14).color(palette.status_error).into(),
                            format!("{}{count_suffix}", strings.move_to_trash),
                            palette.status_error,
                            Message::Telegram(TelegramDriveMsg::TrashSelected),
                            palette,
                        ))
                        .push(ctx_item_owned(
                            icon_trash_2().size(14).color(palette.status_error).into(),
                            format!("{}{count_suffix}", strings.delete_permanent),
                            palette.status_error,
                            Message::Telegram(TelegramDriveMsg::RequestDeleteSelectedPermanent),
                            palette,
                        ));
                }
            }
        }
        ContextMenuKind::TelegramBackground => {
            let tg = &app.telegram_drive;
            let in_trash = tg.section == fm_telegram::TelegramSection::Trash;

            if !in_trash {
                items = items
                    .push(ctx_item(
                        icon_folder_plus().size(14).color(ctx_icon_color).into(),
                        strings.tg_new_folder,
                        palette.text_primary,
                        Message::Telegram(TelegramDriveMsg::OpenNewFolderDialog),
                        palette,
                    ))
                    .push(ctx_item(
                        icon_upload().size(14).color(ctx_icon_color).into(),
                        strings.tg_upload_file,
                        palette.text_primary,
                        Message::Telegram(TelegramDriveMsg::PickLocalFileForUpload),
                        palette,
                    ));

                if let Some(cb) = &tg.clipboard
                    && !cb.entry_ids.is_empty()
                {
                    let paste_label = match cb.mode {
                        TelegramClipboardMode::Copy => {
                            format!("{} ({})", strings.paste, cb.entry_ids.len())
                        }
                        TelegramClipboardMode::Cut => {
                            format!("Mover aqui ({})", cb.entry_ids.len())
                        }
                    };
                    items = items.push(ctx_divider(palette)).push(ctx_item_owned(
                        icon_clipboard_paste().size(14).color(ctx_icon_color).into(),
                        paste_label,
                        palette.text_primary,
                        Message::Telegram(TelegramDriveMsg::PasteTelegramClipboard),
                        palette,
                    ));
                } else if has_clipboard {
                    items = items.push(ctx_divider(palette)).push(ctx_item(
                        icon_clipboard_paste().size(14).color(ctx_icon_color).into(),
                        strings.paste,
                        palette.text_primary,
                        Message::PasteClipboard,
                        palette,
                    ));
                }
            } else if tg.catalog.trashed_count() > 0 {
                items = items.push(ctx_item(
                    icon_trash_2().size(14).color(palette.status_error).into(),
                    strings.empty_trash,
                    palette.status_error,
                    Message::Telegram(TelegramDriveMsg::EmptyTrash),
                    palette,
                ));
            }

            items = items
                .push(ctx_divider(palette))
                .push(ctx_item(
                    icon_check_square().size(14).color(ctx_icon_color).into(),
                    strings.select_all,
                    palette.text_primary,
                    Message::Telegram(TelegramDriveMsg::SelectAll),
                    palette,
                ))
                .push(ctx_item(
                    icon_refresh_cw().size(14).color(ctx_icon_color).into(),
                    strings.tg_refresh,
                    palette.text_primary,
                    Message::Telegram(TelegramDriveMsg::RefreshCatalog),
                    palette,
                ));
        }
    }

    let root_extra = if show_open_as_root { 30.0 } else { 0.0 };
    let undo_extra = if !app.undo_stack.is_empty() || app.last_bulk_rename_undo.is_some() {
        30.0
    } else {
        0.0
    };
    let clipboard_extra = if has_clipboard { 30.0 } else { 0.0 };
    let est_height: f32 = match &menu.kind {
        ContextMenuKind::NewMenu => 84.0,
        ContextMenuKind::Entry {
            path,
            is_dir,
            is_shortcut,
            posix_mode,
            ..
        } => {
            let shortcut_extra = if *is_shortcut
                && !fm_core::is_virtual_trash_path(path)
                && !fm_fs::archive::is_inside_archive_path(path)
            {
                30.0
            } else {
                0.0
            };
            if app.is_current_tab_trash() {
                192.0
            } else if *is_dir {
                540.0 + root_extra + shortcut_extra + clipboard_extra
            } else {
                let archive_extra = if fm_fs::archive::detect_archive_kind(path).is_some() {
                    60.0
                } else {
                    0.0
                };
                let disk_image_extra = if fm_core::is_mountable_disk_image(path) {
                    30.0
                } else {
                    0.0
                };
                let wallpaper_extra = if !app.is_current_tab_vault()
                    && !app.is_path_inside_unlocked_vault(path)
                    && !fm_fs::archive::is_inside_archive_path(path)
                    && fm_fs::is_supported_wallpaper_image(path)
                {
                    30.0
                } else {
                    0.0
                };
                let perm_extra = if posix_mode.is_some() { 59.0 } else { 0.0 };
                let open_tab_extra = app
                    .current_tab()
                    .map(|tab| {
                        if resolve_open_in_new_tab_targets(
                            path,
                            *is_dir,
                            &tab.visible_entries,
                            &tab.selection.selected_ids,
                        )
                        .is_empty()
                        {
                            0.0
                        } else {
                            30.0
                        }
                    })
                    .unwrap_or(0.0);
                460.0
                    + clipboard_extra
                    + wallpaper_extra
                    + archive_extra
                    + disk_image_extra
                    + perm_extra
                    + open_tab_extra
                    + shortcut_extra
            }
        }
        ContextMenuKind::SidebarPlace {
            path, is_favorite, ..
        } => {
            if fm_core::is_virtual_readonly_dir(path) {
                186.0
            } else if *is_favorite {
                276.0 + root_extra
            } else {
                240.0 + root_extra
            }
        }
        ContextMenuKind::Drive {
            is_mounted,
            can_unmount,
            is_ejectable,
            is_disk_image,
            ..
        } => {
            if !*is_mounted {
                if *is_ejectable { 92.0 } else { 52.0 }
            } else {
                let mut h = 186.0 + root_extra;
                if *can_unmount || *is_ejectable {
                    h += 10.0;
                }
                if *can_unmount {
                    h += 30.0;
                }
                if *is_ejectable && !*is_disk_image {
                    h += 30.0;
                }
                h
            }
        }
        ContextMenuKind::Background => 360.0 + clipboard_extra + root_extra + undo_extra,
        ContextMenuKind::TelegramEntry { .. } => {
            if app.telegram_drive.section == fm_telegram::TelegramSection::Trash {
                86.0
            } else {
                let paste_extra = if app.telegram_drive.clipboard.is_some() {
                    30.0
                } else {
                    0.0
                };
                360.0 + paste_extra
            }
        }
        ContextMenuKind::TelegramBackground => {
            let tg_paste = if app.telegram_drive.clipboard.is_some() || has_clipboard {
                38.0
            } else {
                0.0
            };
            156.0 + tg_paste
        }
        ContextMenuKind::FilterMenu => 128.0,
        ContextMenuKind::LanguageMenu => 246.0,
        ContextMenuKind::PreferencesMenu => 84.0,
        ContextMenuKind::ViewPopover => 360.0,
        ContextMenuKind::SortPopover => 180.0,
    };

    let menu_width = if !is_resizable {
        312.0
    } else if let Some(custom) = custom_menu_width {
        custom
    } else {
        let _ = max_label_chars;
        base_menu_width
    };
    let main_card_w = menu_width + 16.0;
    let viewport_max_h = (app.window_size.height - 16.0).max(160.0);
    let rendered_h = est_height.min(viewport_max_h);
    let (x, y) = compute_context_menu_origin(
        menu.position,
        main_card_w + 2.0,
        rendered_h,
        app.window_size,
    );
    let max_card_h = (app.window_size.height - y - 8.0)
        .max(160.0)
        .min(viewport_max_h);

    // Permite rolar suavemente com a roda do mouse/touchpad quando o menu excede a altura útil da janela,
    // sem exibir barra de rolagem visual para preservar a estética limpa do menu de contexto.
    let card_body: Element<'a, Message> = scrollable(items.width(Length::Fixed(menu_width)))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::hidden(),
        ))
        .height(Length::Shrink)
        .into();

    let flipped_left = x < menu.position.x - 8.0;
    let card_content: Element<'a, Message> = if is_resizable {
        let active = app.resizing_context_menu.is_some();
        let highlighted = active || app.context_menu_divider_hovered;
        let line_color = if highlighted {
            palette.accent_primary
        } else {
            Color::TRANSPARENT
        };
        let line_w = if highlighted { 2.5 } else { 0.0 };
        let grip = container(
            container(Space::new().width(line_w).height(Length::Fill))
                .style(move |_| styles::panel_surface(line_color, Color::TRANSPARENT, 9999.0)),
        )
        .width(Length::Fixed(6.0))
        .height(Length::Fill)
        .align_x(Center);

        let resize_handle = mouse_area(grip)
            .interaction(mouse::Interaction::ResizingHorizontally)
            .on_enter(Message::ContextMenuDividerHovered(true))
            .on_exit(Message::ContextMenuDividerHovered(false))
            .on_press(Message::StartContextMenuResize {
                initial_width: menu_width,
                from_left_edge: flipped_left,
            })
            .on_right_press(Message::ResetContextMenuWidth);

        let aligned_handle = container(resize_handle)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(if flipped_left {
                iced::Alignment::Start
            } else {
                iced::Alignment::End
            });

        stack![card_body, aligned_handle].into()
    } else {
        card_body
    };

    let card = opaque(
        container(card_content)
            .max_height(max_card_h)
            .padding(8)
            .clip(true)
            .style(styles::modal_card(palette)),
    );

    let backdrop_catcher = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
        .on_press(Message::CloseContextMenu)
        .on_right_press(Message::CloseContextMenu);

    let main_layer = container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: y,
            right: 0.0,
            bottom: 0.0,
            left: x,
        });

    if let Some((trigger_offset_y, fallback_target, here_dir)) = send_to_submenu {
        let sub_inner_w = 276.0_f32;
        let sub_card_w = sub_inner_w + 16.0;
        let sub_card_h = 84.0_f32;
        let (sub_x, sub_y) = compute_submenu_origin(
            x,
            y,
            main_card_w,
            trigger_offset_y,
            sub_card_w,
            sub_card_h,
            app.window_size,
        );

        let here_label = if cfg!(target_os = "windows") {
            strings.ctx_shortcut_here_win
        } else {
            strings.ctx_shortcut_here_unix
        };

        let sub_items = column![
            ctx_item(
                icon_monitor().size(14).color(ctx_icon_color).into(),
                strings.ctx_shortcut_desktop,
                palette.text_primary,
                Message::CreateShortcutInDir {
                    dest_dir: None,
                    fallback_target: fallback_target.clone(),
                },
                palette,
            ),
            ctx_item(
                icon_link_2().size(14).color(ctx_icon_color).into(),
                here_label,
                palette.text_primary,
                Message::CreateShortcutInDir {
                    dest_dir: Some(here_dir),
                    fallback_target,
                },
                palette,
            ),
        ]
        .spacing(2)
        .width(Length::Fixed(sub_inner_w));

        let sub_card = opaque(
            mouse_area(
                container(sub_items)
                    .padding(8)
                    .style(styles::modal_card(palette)),
            )
            .on_enter(Message::ContextMenuSetSendToOpen(true)),
        );

        let sub_layer = container(sub_card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: sub_y,
                right: 0.0,
                bottom: 0.0,
                left: sub_x,
            });

        stack![backdrop_catcher, main_layer, sub_layer].into()
    } else {
        stack![backdrop_catcher, main_layer].into()
    }
}

/// Menu de contexto para campos de texto (`text_input`): Recortar, Copiar, Colar e Selecionar tudo.
pub fn text_input_context_menu_overlay<'a>(
    app: &'a App,
    menu: &'a TextInputMenuState,
    viewport_size: iced::Size,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let has_text = !app.text_input_value(&menu.target).is_empty();
    let has_selection = menu.selection.is_some_and(|(s, e)| s < e);
    let mut items = column![].spacing(2).width(Length::Fixed(196.0));

    let disabled_color = palette.text_muted;
    let cut_btn: Element<'a, Message> = if has_selection || has_text {
        ctx_item(
            icon_scissors()
                .size(14)
                .color(palette.text_secondary)
                .into(),
            strings.cut,
            palette.text_primary,
            Message::TextInputContextCut,
            palette,
        )
    } else {
        container(
            row![
                icon_scissors().size(14).color(disabled_color),
                text(strings.cut)
                    .size(12)
                    .font(FONT_UI)
                    .color(disabled_color),
            ]
            .spacing(10)
            .align_y(Center),
        )
        .padding([6, 10])
        .width(Length::Fill)
        .into()
    };

    let copy_btn: Element<'a, Message> = if has_selection || has_text {
        ctx_item(
            icon_copy().size(14).color(palette.text_secondary).into(),
            strings.copy,
            palette.text_primary,
            Message::TextInputContextCopy,
            palette,
        )
    } else {
        container(
            row![
                icon_copy().size(14).color(disabled_color),
                text(strings.copy)
                    .size(12)
                    .font(FONT_UI)
                    .color(disabled_color),
            ]
            .spacing(10)
            .align_y(Center),
        )
        .padding([6, 10])
        .width(Length::Fill)
        .into()
    };

    let paste_btn = ctx_item(
        icon_clipboard_paste()
            .size(14)
            .color(palette.text_secondary)
            .into(),
        strings.paste,
        palette.text_primary,
        Message::TextInputContextPaste,
        palette,
    );

    items = items.push(cut_btn).push(copy_btn).push(paste_btn);

    if has_text {
        items = items.push(ctx_divider(palette)).push(ctx_item(
            icon_check_square()
                .size(14)
                .color(palette.text_secondary)
                .into(),
            strings.select_all,
            palette.text_primary,
            Message::TextInputContextSelectAll,
            palette,
        ));
    }

    let est_h = if has_text { 150.0 } else { 112.0 };
    let (x, y) = compute_context_menu_origin(menu.position, 212.0, est_h, viewport_size);

    let card = opaque(
        container(items)
            .padding(8)
            .style(styles::modal_card(palette)),
    );

    let backdrop = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
        .on_press(Message::CloseTextInputContextMenu)
        .on_right_press(Message::CloseTextInputContextMenu);

    let menu_layer = container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: y,
            right: 0.0,
            bottom: 0.0,
            left: x,
        });

    stack![backdrop, menu_layer].into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RenameMenuAction {
    Single,
    Bulk,
}

fn rename_menu_action(selected_count: usize) -> RenameMenuAction {
    if selected_count > 1 {
        RenameMenuAction::Bulk
    } else {
        RenameMenuAction::Single
    }
}

/// Posiciona o submenu lateral em cascata ("Enviar para... ▸") alinhado à linha de gatilho:
/// - Abre à direita do menu principal (com sobreposição de 2px para evitar vão morto ao mover o mouse);
/// - Inverte automaticamente para a esquerda se não houver espaço até a borda direita da janela;
/// - Limita a coordenada vertical dentro da área útil da janela.
fn compute_submenu_origin(
    main_x: f32,
    main_y: f32,
    main_w: f32,
    trigger_offset_y: f32,
    sub_w: f32,
    sub_h: f32,
    window_size: iced::Size,
) -> (f32, f32) {
    const MARGIN: f32 = 8.0;
    const OVERLAP: f32 = 2.0;

    let right_x = main_x + main_w - OVERLAP;
    let left_x = main_x - sub_w + OVERLAP;
    let sub_x = if right_x + sub_w + MARGIN <= window_size.width {
        right_x
    } else if left_x >= MARGIN {
        left_x
    } else {
        (window_size.width - sub_w - MARGIN).max(MARGIN)
    };

    let desired_y = (main_y + trigger_offset_y - 8.0).max(MARGIN);
    let max_y = (window_size.height - sub_h - MARGIN).max(MARGIN);
    let sub_y = desired_y.min(max_y);

    (sub_x, sub_y)
}

/// Posiciona o menu de contexto no estilo Windows/nativo:
/// - Abre para baixo do cursor quando couber;
/// - Quando acionado próximo à borda inferior (ex.: pasta no rodapé), inverte e abre **acima** do cursor;
/// - Mesmo comportamento horizontal (inverte para a esquerda próximo à borda direita);
/// - Mantém margem mínima segura dentro da janela.
fn compute_context_menu_origin(
    cursor: iced::Point,
    menu_w: f32,
    menu_h: f32,
    window_size: iced::Size,
) -> (f32, f32) {
    const MARGIN: f32 = 8.0;
    let clamped_w = menu_w.min((window_size.width - MARGIN * 2.0).max(160.0));
    let clamped_h = menu_h.min((window_size.height - MARGIN * 2.0).max(120.0));

    let x = if cursor.x + clamped_w + MARGIN <= window_size.width {
        cursor.x.max(MARGIN)
    } else if cursor.x - clamped_w >= MARGIN {
        cursor.x - clamped_w
    } else {
        (window_size.width - clamped_w - MARGIN).max(MARGIN)
    };

    let y = if cursor.y + clamped_h + MARGIN <= window_size.height {
        cursor.y.max(MARGIN)
    } else if cursor.y - clamped_h >= MARGIN {
        cursor.y - clamped_h
    } else {
        (window_size.height - clamped_h - MARGIN).max(MARGIN)
    };

    (x, y)
}

fn ctx_entry_item_owned<'a>(
    icon: Element<'a, Message>,
    label: String,
    label_color: iced::Color,
    msg: Message,
    palette: ThemePalette,
    close_sub_on_hover: bool,
) -> Element<'a, Message> {
    let item = ctx_item_owned(icon, label, label_color, msg, palette);
    if close_sub_on_hover {
        mouse_area(item)
            .on_enter(Message::ContextMenuSetSendToOpen(false))
            .into()
    } else {
        item
    }
}

fn ctx_submenu_trigger<'a>(
    icon: Element<'a, Message>,
    label: &'a str,
    is_open: bool,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let btn = button(
        row![
            icon,
            text(label)
                .size(12)
                .font(FONT_UI)
                .color(if is_open {
                    palette.accent_primary
                } else {
                    palette.text_primary
                })
                .wrapping(text::Wrapping::None),
            Space::new().width(Length::Fill),
            icon_chevron_right().size(13).color(if is_open {
                palette.accent_primary
            } else {
                palette.text_muted
            }),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding([5, 10])
    .style(move |theme, status| {
        if is_open {
            styles::tab_button(palette, true)(theme, status)
        } else {
            styles::ghost_button(palette, 6.0)(theme, status)
        }
    })
    .on_press(Message::ContextMenuSetSendToOpen(!is_open));

    mouse_area(btn)
        .on_enter(Message::ContextMenuSetSendToOpen(true))
        .into()
}

fn ctx_item<'a>(
    icon: Element<'a, Message>,
    label: &'a str,
    label_color: iced::Color,
    msg: Message,
    palette: ThemePalette,
) -> Element<'a, Message> {
    button(
        container(
            row![
                icon,
                text(label)
                    .size(12)
                    .font(FONT_UI)
                    .color(label_color)
                    .wrapping(text::Wrapping::None)
            ]
            .spacing(8)
            .align_y(Center),
        )
        .width(Length::Fill)
        .clip(true),
    )
    .width(Length::Fill)
    .padding([5, 10])
    .style(styles::ghost_button(palette, 6.0))
    .on_press(msg)
    .into()
}

fn ctx_item_owned<'a>(
    icon: Element<'a, Message>,
    label: String,
    label_color: iced::Color,
    msg: Message,
    palette: ThemePalette,
) -> Element<'a, Message> {
    button(
        container(
            row![
                icon,
                text(label)
                    .size(12)
                    .font(FONT_UI)
                    .color(label_color)
                    .wrapping(text::Wrapping::None)
            ]
            .spacing(8)
            .align_y(Center),
        )
        .width(Length::Fill)
        .clip(true),
    )
    .width(Length::Fill)
    .padding([5, 10])
    .style(styles::ghost_button(palette, 6.0))
    .on_press(msg)
    .into()
}

const MAX_EXTRACT_SUBDIR_HINT_CHARS: usize = 22;
pub const CONTEXT_MENU_WIDTH_MIN: f32 = 185.0;
pub const CONTEXT_MENU_WIDTH_MAX: f32 = 380.0;

pub fn clamp_context_menu_width(width: f32, window_width: f32) -> f32 {
    let max_w = if window_width.is_finite() && window_width > 0.0 {
        (window_width - 48.0).clamp(CONTEXT_MENU_WIDTH_MIN, CONTEXT_MENU_WIDTH_MAX)
    } else {
        CONTEXT_MENU_WIDTH_MAX
    };
    let base = if width.is_finite() { width } else { 248.0 };
    base.clamp(CONTEXT_MENU_WIDTH_MIN, max_w)
}

fn context_menu_max_label_chars(menu_width: f32) -> usize {
    ((menu_width - 48.0).max(48.0) / 6.4).floor() as usize
}

fn ellipsize_menu_label(label: &str, max_chars: usize) -> String {
    let clean = sanitize_single_line(label);
    let chars: Vec<char> = clean.chars().collect();
    if chars.len() <= max_chars || max_chars < 4 {
        return clean;
    }
    let truncated: String = chars[..max_chars - 1].iter().collect();
    format!("{}…", truncated.trim_end())
}

fn truncate_middle_hint(input: &str, max_chars: usize) -> String {
    let clean = sanitize_single_line(input);
    let chars: Vec<char> = clean.chars().collect();
    if chars.len() <= max_chars || max_chars < 4 {
        return clean;
    }
    let keep = max_chars - 1;
    let head_len = keep.div_ceil(2);
    let tail_len = keep - head_len;
    let head: String = chars[..head_len].iter().collect();
    let tail: String = chars[chars.len() - tail_len..].iter().collect();
    format!("{head}…{tail}")
}

fn format_extract_subdir_label(base_label: &str, folder_hint: &str) -> String {
    let clean_hint = truncate_middle_hint(folder_hint.trim(), MAX_EXTRACT_SUBDIR_HINT_CHARS);
    if clean_hint.is_empty() {
        base_label.to_owned()
    } else {
        format!("{base_label} ({clean_hint}/)")
    }
}

fn perm_checkbox_box<'a>(active: bool, palette: ThemePalette) -> Element<'a, Message> {
    container(if active {
        Element::from(icon_check().size(11).color(palette.on_accent))
    } else {
        Space::new().width(11).height(11).into()
    })
    .width(Length::Fixed(18.0))
    .height(Length::Fixed(18.0))
    .align_x(Center)
    .align_y(Center)
    .style(move |_| container::Style {
        background: Some(Background::Color(if active {
            palette.accent_primary
        } else {
            palette.surface_lowest
        })),
        border: Border {
            color: if active {
                palette.accent_primary
            } else {
                palette.border_strong
            },
            width: 1.0,
            radius: Radius::from(4.0),
        },
        ..Default::default()
    })
    .into()
}

fn ctx_divider<'a>(palette: ThemePalette) -> Element<'a, Message> {
    container(
        container(Space::new().width(Length::Fill).height(1)).style(styles::divider_line(palette)),
    )
    .padding([3, 4])
    .into()
}

#[cfg(test)]
mod tests {
    use super::{
        CONTEXT_MENU_WIDTH_MAX, CONTEXT_MENU_WIDTH_MIN, RenameMenuAction, clamp_context_menu_width,
        compute_context_menu_origin, compute_submenu_origin, ellipsize_menu_label,
        format_extract_subdir_label, rename_menu_action, truncate_middle_hint,
    };
    use iced::{Point, Size};

    #[test]
    fn rename_menu_action_switches_between_single_and_bulk() {
        assert_eq!(rename_menu_action(0), RenameMenuAction::Single);
        assert_eq!(rename_menu_action(1), RenameMenuAction::Single);
        assert_eq!(rename_menu_action(2), RenameMenuAction::Bulk);
        assert_eq!(rename_menu_action(15), RenameMenuAction::Bulk);
    }

    #[test]
    fn context_menu_flips_above_and_left_near_viewport_edges() {
        let win = Size::new(1280.0, 800.0);
        // Área superior esquerda: abre para baixo e para a direita do cursor.
        let (x, y) = compute_context_menu_origin(Point::new(120.0, 100.0), 280.0, 480.0, win);
        assert_eq!((x, y), (120.0, 100.0));

        // Item na parte inferior da tela: inverte e abre acima do cursor.
        let (x_bot, y_bot) =
            compute_context_menu_origin(Point::new(300.0, 720.0), 280.0, 480.0, win);
        assert_eq!(x_bot, 300.0);
        assert_eq!(y_bot, 720.0 - 480.0);

        // Item próximo à borda direita: inverte para a esquerda do cursor.
        let (x_right, y_right) =
            compute_context_menu_origin(Point::new(1200.0, 140.0), 280.0, 480.0, win);
        assert_eq!(x_right, 1200.0 - 280.0);
        assert_eq!(y_right, 140.0);

        // Janela curta onde não cabe nem acima nem abaixo do cursor: encaixa na margem superior/inferior.
        let short_win = Size::new(1000.0, 560.0);
        let (_, y_mid) =
            compute_context_menu_origin(Point::new(200.0, 300.0), 280.0, 480.0, short_win);
        assert_eq!(y_mid, 560.0 - 480.0 - 8.0);
    }

    #[test]
    fn submenu_flips_left_near_right_edge_and_clamps_vertically() {
        let win = Size::new(1280.0, 800.0);
        // Espaço livre à direita: abre à direita do menu principal com overlap de 2px.
        let (sx, sy) = compute_submenu_origin(200.0, 100.0, 260.0, 180.0, 292.0, 84.0, win);
        assert_eq!(sx, 200.0 + 260.0 - 2.0);
        assert_eq!(sy, 100.0 + 180.0 - 8.0);

        // Menu principal encostado à borda direita: submenu inverte para a esquerda.
        let (sx_left, _) = compute_submenu_origin(990.0, 100.0, 260.0, 180.0, 292.0, 84.0, win);
        assert_eq!(sx_left, 990.0 - 292.0 + 2.0);

        // Gatilho muito próximo ao rodapé: submenu permanece dentro da margem inferior.
        let (_, sy_bot) = compute_submenu_origin(200.0, 620.0, 260.0, 160.0, 292.0, 84.0, win);
        assert_eq!(sy_bot, 800.0 - 84.0 - 8.0);
    }

    #[test]
    fn truncates_extract_subdir_hint_and_adapts_menu_width_within_bounds() {
        assert_eq!(truncate_middle_hint("projeto", 22), "projeto");
        let long_name = "vagnarok-file-manager-0.1.0-alpha.10-linux-x86_64";
        let truncated = truncate_middle_hint(long_name, 22);
        assert_eq!(truncated.chars().count(), 22);
        assert!(truncated.contains('…'));
        assert!(truncated.starts_with("vagnarok-fi"));
        assert!(truncated.ends_with("nux-x86_64"));

        let label = format_extract_subdir_label("Extrair em subpasta", long_name);
        assert_eq!(label, "Extrair em subpasta (vagnarok-fi…nux-x86_64/)");

        assert_eq!(
            clamp_context_menu_width(120.0, 1280.0),
            CONTEXT_MENU_WIDTH_MIN
        );
        assert_eq!(
            clamp_context_menu_width(500.0, 1280.0),
            CONTEXT_MENU_WIDTH_MAX
        );
        assert_eq!(clamp_context_menu_width(340.0, 320.0), 272.0);
        assert_eq!(
            ellipsize_menu_label("Recuperar acesso com chave de backup...", 20),
            "Recuperar acesso co…"
        );
        assert_eq!(ellipsize_menu_label("Propriedades", 20), "Propriedades");
    }
}
