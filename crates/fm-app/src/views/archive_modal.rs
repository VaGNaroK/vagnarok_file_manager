use std::fmt;

use fm_core::{
    ArchiveFormat, ArchiveJobKind, CompressionLevel, ConflictPolicy, SplitSizeUnit,
    SplitVolumePreset, Strings, format_bytes,
};
use fm_theme::{FONT_MONO, FONT_UI, FONT_UI_BOLD, FONT_UI_SEMIBOLD, ThemePalette, styles};
use iced::Alignment::Center;
use iced::widget::{
    Space, button, column, container, mouse_area, pick_list, row, space, text, text_input,
};
use iced::{Color, Element, Length, mouse};
use lucide_icons::iced::{
    icon_eye, icon_eye_off, icon_file_archive, icon_lock, icon_minus, icon_x,
};

use crate::app::{App, Message, archive_password_input_id};
use crate::archive_jobs::{
    ArchivePasswordModalState, ArchiveUiMsg, COMPRESS_MODAL_W, CompressModalState,
    effective_compress_modal_pos,
};
use crate::views::{
    modal_overlay_backdrop, modal_overlay_backdrop_at, sanitize_single_line, with_tooltip,
};

#[derive(Debug, Clone, Copy)]
struct LabeledOption<T: PartialEq + Copy> {
    value: T,
    label: &'static str,
}

impl<T: PartialEq + Copy> PartialEq for LabeledOption<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T: PartialEq + Copy> Eq for LabeledOption<T> {}

impl<T: PartialEq + Copy> fmt::Display for LabeledOption<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label)
    }
}

/// Renderiza a janela flutuante "Compactar como..." (arrastável e minimizável).
pub fn compress_modal_overlay<'a>(
    app: &'a App,
    modal: &'a CompressModalState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let (x, y) = effective_compress_modal_pos(app.window_size, modal);
    let modal_w = COMPRESS_MODAL_W.min((app.window_size.width - 16.0).max(360.0));

    let title_str = match modal.running_job_id {
        Some(job_id) => match app.archive_jobs.get(&job_id) {
            Some(job) => match job.progress.kind {
                ArchiveJobKind::Compress { .. } => {
                    format!("{}: {}", strings.arch_compressing, job.progress.title)
                }
                ArchiveJobKind::Extract { .. } => {
                    format!("{}: {}", strings.arch_extracting, job.progress.title)
                }
            },
            None => strings.arch_modal_title.to_owned(),
        },
        None => strings.arch_modal_title.to_owned(),
    };

    let drag_header = mouse_area(
        row![
            container(icon_file_archive().size(15).color(palette.accent_primary))
                .padding(6)
                .style(move |_| styles::panel_surface(
                    palette.accent_surface,
                    palette.accent_border,
                    8.0
                )),
            container(
                text(title_str)
                    .size(14)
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
    .interaction(if modal.dragging_modal.is_some() {
        mouse::Interaction::Grabbing
    } else {
        mouse::Interaction::Grab
    })
    .on_press(Message::Archive(ArchiveUiMsg::DragStart));

    let minimize_btn = with_tooltip(
        button(icon_minus().size(14))
            .padding([5, 7])
            .style(styles::ghost_button(palette, 6.0))
            .on_press(Message::Archive(ArchiveUiMsg::MinimizeModal)),
        strings.arch_minimize,
        iced::widget::tooltip::Position::Bottom,
        palette,
    );

    let close_btn = button(icon_x().size(14))
        .padding([5, 7])
        .style(styles::ghost_button(palette, 6.0))
        .on_press(Message::Archive(ArchiveUiMsg::CloseModal));

    let header = row![
        container(drag_header).width(Length::Fill),
        minimize_btn,
        close_btn,
    ]
    .spacing(6)
    .align_y(Center);

    let body = if let Some(job_id) = modal.running_job_id {
        running_progress_body(app, job_id, palette, strings)
    } else {
        config_form_body(modal, palette, strings)
    };

    let card = container(
        column![
            header,
            container(Space::new().width(Length::Fill).height(1))
                .style(styles::divider_line(palette)),
            body,
        ]
        .spacing(12)
        .padding(16)
        .width(Length::Fill),
    )
    .width(Length::Fixed(modal_w))
    .style(styles::modal_card(palette));

    modal_overlay_backdrop_at(card, x, y)
}

fn config_form_body<'a>(
    modal: &'a CompressModalState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let summary_text = if modal.total_source_bytes > 0 {
        format!(
            "{} • {}",
            strings.format_items_count(modal.sources.len()),
            format_bytes(modal.total_source_bytes)
        )
    } else {
        strings.format_items_count(modal.sources.len())
    };
    let dest_display = sanitize_single_line(&modal.dest_dir.to_string_lossy());

    let info_banner = container(
        column![
            row![
                text(summary_text)
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                space::horizontal(),
                container(
                    text(modal.full_output_filename())
                        .size(11)
                        .font(FONT_MONO)
                        .color(palette.accent_primary)
                )
                .padding([2, 8])
                .style(styles::badge_container(
                    palette.accent_surface,
                    palette.accent_primary,
                    palette.accent_border,
                    6.0,
                )),
            ]
            .align_y(Center),
            text(format!("{}: {dest_display}", strings.arch_destination))
                .size(11)
                .font(FONT_MONO)
                .color(palette.text_muted)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(4),
    )
    .padding([8, 10])
    .width(Length::Fill)
    .clip(true)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 8.0));

    let name_field = column![
        text(strings.arch_output_name)
            .size(11)
            .font(FONT_UI_BOLD)
            .color(palette.text_secondary),
        container(
            text_input(strings.arch_output_name, &modal.archive_name)
                .on_input(|s| Message::Archive(ArchiveUiMsg::NameChanged(s)))
                .on_submit(Message::Archive(ArchiveUiMsg::StartCompress))
                .size(13)
                .padding([6, 10])
                .style(styles::search_input_style(palette)),
        )
        .padding([1, 4])
        .width(Length::Fill)
        .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 8.0)),
    ]
    .spacing(4);

    let format_opts = vec![
        LabeledOption {
            value: ArchiveFormat::SevenZ,
            label: strings.arch_format_7z,
        },
        LabeledOption {
            value: ArchiveFormat::Zip,
            label: strings.arch_format_zip,
        },
        LabeledOption {
            value: ArchiveFormat::Tar,
            label: strings.arch_format_tar,
        },
        LabeledOption {
            value: ArchiveFormat::TarGz,
            label: strings.arch_format_targz,
        },
        LabeledOption {
            value: ArchiveFormat::TarXz,
            label: strings.arch_format_tarxz,
        },
        LabeledOption {
            value: ArchiveFormat::TarBz2,
            label: strings.arch_format_tarbz2,
        },
    ];
    let selected_format = format_opts
        .iter()
        .copied()
        .find(|o| o.value == modal.format);

    let format_field = column![
        text(strings.arch_format_label)
            .size(11)
            .font(FONT_UI_BOLD)
            .color(palette.text_secondary),
        pick_list(format_opts, selected_format, |opt| {
            Message::Archive(ArchiveUiMsg::SetFormat(opt.value))
        })
        .text_size(12)
        .font(FONT_UI)
        .padding([7, 10])
        .width(Length::Fill)
        .style(styles::pick_list_style(palette))
        .menu_style(styles::dropdown_menu_style(palette)),
    ]
    .spacing(4);

    // Ordem obrigatória: Armazenar -> Mínimo -> Normal -> Máximo (última escolha).
    let level_opts = vec![
        LabeledOption {
            value: CompressionLevel::Store,
            label: strings.arch_level_store,
        },
        LabeledOption {
            value: CompressionLevel::Minimum,
            label: strings.arch_level_min,
        },
        LabeledOption {
            value: CompressionLevel::Normal,
            label: strings.arch_level_normal,
        },
        LabeledOption {
            value: CompressionLevel::Maximum,
            label: strings.arch_level_max,
        },
    ];

    let level_control: Element<'a, Message> = if modal.format.supports_compression_level() {
        let selected_level = level_opts.iter().copied().find(|o| o.value == modal.level);
        pick_list(level_opts, selected_level, |opt| {
            Message::Archive(ArchiveUiMsg::SetLevel(opt.value))
        })
        .text_size(12)
        .font(FONT_UI)
        .padding([7, 10])
        .width(Length::Fill)
        .style(styles::pick_list_style(palette))
        .menu_style(styles::dropdown_menu_style(palette))
        .into()
    } else {
        container(
            column![
                text(strings.arch_level_store)
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_muted),
                text(strings.arch_tar_store_hint)
                    .size(11)
                    .color(palette.text_muted),
            ]
            .spacing(2),
        )
        .padding([7, 10])
        .width(Length::Fill)
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 8.0))
        .into()
    };

    let level_field = column![
        text(strings.arch_level_label)
            .size(11)
            .font(FONT_UI_BOLD)
            .color(palette.text_secondary),
        level_control,
    ]
    .spacing(4);

    let split_opts = vec![
        LabeledOption {
            value: SplitVolumePreset::None,
            label: strings.arch_split_none,
        },
        LabeledOption {
            value: SplitVolumePreset::Mb100,
            label: "100 MB",
        },
        LabeledOption {
            value: SplitVolumePreset::Mb700,
            label: "700 MB (CD)",
        },
        LabeledOption {
            value: SplitVolumePreset::Gb1_5,
            label: "1,5 GB",
        },
        LabeledOption {
            value: SplitVolumePreset::Gb1_9,
            label: "1,9 GB (Telegram)",
        },
        LabeledOption {
            value: SplitVolumePreset::Gb4Fat32,
            label: "4 GB (FAT32)",
        },
        LabeledOption {
            value: SplitVolumePreset::Custom,
            label: strings.arch_split_custom,
        },
    ];
    let selected_split = split_opts
        .iter()
        .copied()
        .find(|o| o.value == modal.split_preset);

    let split_resolution = modal.resolved_split_volume_bytes();
    let split_invalid = split_resolution.is_err();

    let mut split_col = column![
        text(strings.arch_split_label)
            .size(11)
            .font(FONT_UI_BOLD)
            .color(palette.text_secondary),
        pick_list(split_opts, selected_split, |opt| {
            Message::Archive(ArchiveUiMsg::SetSplitPreset(opt.value))
        })
        .text_size(12)
        .font(FONT_UI)
        .padding([7, 10])
        .width(Length::Fill)
        .style(styles::pick_list_style(palette))
        .menu_style(styles::dropdown_menu_style(palette)),
    ]
    .spacing(4);

    if modal.split_preset == SplitVolumePreset::Custom {
        let unit_opts = vec![
            LabeledOption {
                value: SplitSizeUnit::Mb,
                label: "MB",
            },
            LabeledOption {
                value: SplitSizeUnit::Gb,
                label: "GB",
            },
        ];
        let selected_unit = unit_opts
            .iter()
            .copied()
            .find(|o| o.value == modal.split_custom_unit);
        let input_border = if split_invalid {
            palette.status_error
        } else {
            palette.border
        };
        let custom_row = row![
            container(
                text_input(strings.arch_split_placeholder, &modal.split_custom_input)
                    .on_input(|s| Message::Archive(ArchiveUiMsg::SplitCustomChanged(s)))
                    .on_submit(Message::Archive(ArchiveUiMsg::StartCompress))
                    .size(12)
                    .padding([6, 10])
                    .style(styles::search_input_style(palette)),
            )
            .padding([1, 4])
            .width(Length::Fill)
            .style(move |_| styles::panel_surface(
                palette.surface_lowest,
                input_border,
                8.0
            )),
            pick_list(unit_opts, selected_unit, |opt| {
                Message::Archive(ArchiveUiMsg::SetSplitUnit(opt.value))
            })
            .text_size(12)
            .font(FONT_UI_SEMIBOLD)
            .padding([7, 10])
            .width(Length::Fixed(86.0))
            .style(styles::pick_list_style(palette))
            .menu_style(styles::dropdown_menu_style(palette)),
        ]
        .spacing(8)
        .align_y(Center);
        split_col = split_col.push(custom_row);
    }

    if split_invalid {
        split_col = split_col.push(
            text(strings.arch_split_invalid)
                .size(11)
                .color(palette.status_error),
        );
    } else if matches!(split_resolution, Ok(Some(_))) {
        split_col = split_col.push(
            text(strings.arch_split_hint)
                .size(11)
                .color(palette.text_muted),
        );
    }

    let conflict_opts = vec![
        LabeledOption {
            value: ConflictPolicy::RenameAuto,
            label: strings.arch_conflict_rename,
        },
        LabeledOption {
            value: ConflictPolicy::Overwrite,
            label: strings.arch_conflict_overwrite,
        },
        LabeledOption {
            value: ConflictPolicy::Skip,
            label: strings.arch_conflict_skip,
        },
    ];
    let selected_conflict = conflict_opts
        .iter()
        .copied()
        .find(|o| o.value == modal.conflict);

    let conflict_field = column![
        text(strings.arch_conflict_label)
            .size(11)
            .font(FONT_UI_BOLD)
            .color(palette.text_secondary),
        pick_list(conflict_opts, selected_conflict, |opt| {
            Message::Archive(ArchiveUiMsg::SetConflict(opt.value))
        })
        .text_size(12)
        .font(FONT_UI)
        .padding([7, 10])
        .width(Length::Fill)
        .style(styles::pick_list_style(palette))
        .menu_style(styles::dropdown_menu_style(palette)),
    ]
    .spacing(4);

    let can_start =
        !modal.archive_name.trim().is_empty() && !modal.sources.is_empty() && !split_invalid;
    let mut start_btn = button(
        text(strings.arch_start_compress)
            .size(12)
            .font(FONT_UI_SEMIBOLD),
    )
    .padding([7, 16])
    .style(styles::pill_primary_button(palette));
    if can_start {
        start_btn = start_btn.on_press(Message::Archive(ArchiveUiMsg::StartCompress));
    }

    let actions = row![
        button(text(strings.arch_minimize).size(12))
            .padding([7, 12])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::Archive(ArchiveUiMsg::MinimizeModal)),
        space::horizontal(),
        button(text(strings.cancel).size(12))
            .padding([7, 14])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::Archive(ArchiveUiMsg::CloseModal)),
        start_btn,
    ]
    .spacing(8)
    .align_y(Center);

    let format_and_level = row![
        container(format_field).width(Length::FillPortion(1)),
        container(level_field).width(Length::FillPortion(1)),
    ]
    .spacing(10);

    column![
        info_banner,
        name_field,
        format_and_level,
        split_col,
        conflict_field,
        actions,
    ]
    .spacing(10)
    .width(Length::Fill)
    .into()
}

fn running_progress_body<'a>(
    app: &'a App,
    job_id: u64,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let Some(runtime) = app.archive_jobs.get(&job_id) else {
        return column![text(strings.loading).size(12).color(palette.text_secondary),].into();
    };
    let job = &runtime.progress;
    let ratio = if job.bytes_total == 0 {
        0.0
    } else {
        (job.bytes_done as f32 / job.bytes_total as f32).clamp(0.0, 1.0)
    };
    let pct = (ratio * 100.0).round() as u32;
    let filled = (ratio * 1000.0).round() as u16;
    let remaining = 1000u16.saturating_sub(filled);

    let bar = container(
        row![
            container(Space::new().width(Length::Fill).height(8))
                .width(Length::FillPortion(filled.max(1)))
                .style(move |_| styles::panel_surface(
                    palette.accent_primary,
                    Color::TRANSPARENT,
                    9999.0
                )),
            Space::new()
                .width(Length::FillPortion(remaining.max(1)))
                .height(8),
        ]
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding(1)
    .style(move |_| styles::panel_surface(palette.surface_high, palette.border, 9999.0));

    let bytes_summary = if job.bytes_total > 0 {
        format!(
            "{pct}%  ({} / {})",
            format_bytes(job.bytes_done),
            format_bytes(job.bytes_total)
        )
    } else {
        format!(
            "{} ({} / {})",
            strings.loading, job.items_done, job.items_total
        )
    };

    let current_display = sanitize_single_line(&job.current_item);

    column![
        container(
            column![
                row![
                    text(bytes_summary)
                        .size(13)
                        .font(FONT_MONO)
                        .color(palette.accent_primary),
                    space::horizontal(),
                    text(format!("{} / {}", job.items_done, job.items_total))
                        .size(11)
                        .font(FONT_MONO)
                        .color(palette.text_secondary),
                ]
                .align_y(Center),
                bar,
                text(current_display)
                    .size(11)
                    .font(FONT_MONO)
                    .color(palette.text_muted)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(8),
        )
        .padding([10, 12])
        .width(Length::Fill)
        .clip(true)
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 8.0)),
        row![
            button(
                row![icon_minus().size(12), text(strings.arch_minimize).size(12)]
                    .spacing(6)
                    .align_y(Center),
            )
            .padding([7, 14])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::Archive(ArchiveUiMsg::MinimizeModal)),
            space::horizontal(),
            button(text(strings.cancel).size(12))
                .padding([7, 14])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::Archive(ArchiveUiMsg::CancelJob(job_id))),
        ]
        .align_y(Center),
    ]
    .spacing(12)
    .width(Length::Fill)
    .into()
}

/// Modal centralizado solicitando senha para extração de arquivos criptografados (`.zip`, `.7z`, `.rar`).
pub fn archive_password_modal_overlay<'a>(
    modal: &'a ArchivePasswordModalState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let file_name = modal
        .archive_path
        .file_name()
        .map(|n| sanitize_single_line(&n.to_string_lossy()))
        .unwrap_or_default();

    let header = row![
        container(icon_lock().size(15).color(palette.accent_primary))
            .padding(6)
            .style(move |_| styles::panel_surface(
                palette.accent_surface,
                palette.accent_border,
                8.0
            )),
        text(strings.arch_password_title)
            .size(14)
            .font(FONT_UI_SEMIBOLD)
            .color(palette.text_primary),
        space::horizontal(),
        button(icon_x().size(14))
            .padding([5, 7])
            .style(styles::ghost_button(palette, 6.0))
            .on_press(Message::Archive(ArchiveUiMsg::ClosePasswordModal)),
    ]
    .spacing(10)
    .align_y(Center);

    let file_badge = container(
        text(file_name)
            .size(12)
            .font(FONT_MONO)
            .color(palette.text_primary)
            .wrapping(text::Wrapping::None),
    )
    .padding([6, 10])
    .width(Length::Fill)
    .clip(true)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 8.0));

    let eye_icon = if modal.show_password {
        icon_eye_off().size(15)
    } else {
        icon_eye().size(15)
    };
    let toggle_btn = with_tooltip(
        button(eye_icon)
            .padding([6, 8])
            .style(styles::ghost_button(palette, 6.0))
            .on_press(Message::Archive(ArchiveUiMsg::TogglePasswordVisibility)),
        strings.arch_password_toggle,
        iced::widget::tooltip::Position::Bottom,
        palette,
    );

    let password_row = container(
        row![
            text_input(strings.arch_password_placeholder, &modal.password)
                .id(archive_password_input_id())
                .secure(!modal.show_password)
                .on_input(|val| Message::Archive(ArchiveUiMsg::PasswordChanged(val)))
                .on_submit(Message::Archive(ArchiveUiMsg::SubmitPassword))
                .size(13)
                .padding([7, 10])
                .width(Length::Fill)
                .style(styles::search_input_style(palette)),
            toggle_btn,
        ]
        .spacing(4)
        .align_y(Center),
    )
    .padding([2, 4])
    .width(Length::Fill)
    .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border_strong, 10.0));

    let mut content = column![
        header,
        container(Space::new().width(Length::Fill).height(1)).style(styles::divider_line(palette)),
        text(strings.arch_password_hint)
            .size(12)
            .font(FONT_UI)
            .color(palette.text_secondary),
        file_badge,
        password_row,
    ]
    .spacing(10)
    .width(Length::Fill);

    if modal.wrong_password {
        content = content.push(
            text(strings.arch_password_wrong)
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.status_error),
        );
    }

    let can_submit = !modal.password.is_empty();
    let mut submit_btn = button(
        text(strings.arch_password_submit)
            .size(12)
            .font(FONT_UI_SEMIBOLD),
    )
    .padding([7, 16])
    .style(styles::pill_primary_button(palette));
    if can_submit {
        submit_btn = submit_btn.on_press(Message::Archive(ArchiveUiMsg::SubmitPassword));
    }

    let actions = row![
        space::horizontal(),
        button(text(strings.cancel).size(12))
            .padding([7, 14])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::Archive(ArchiveUiMsg::ClosePasswordModal)),
        submit_btn,
    ]
    .spacing(8)
    .align_y(Center);

    content = content.push(actions);

    let card = container(content.padding(16))
        .width(Length::Fixed(430.0))
        .style(styles::modal_card(palette));

    modal_overlay_backdrop(card)
}
