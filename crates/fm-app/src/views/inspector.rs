use fm_core::{NotesStorageMode, Strings, TabState, TagColor, ThemePreset, format_bytes};
use fm_index::{DateFilter, FileTypeFilter, SizeFilter};
use fm_theme::{
    FONT_MONO, FONT_MONO_BOLD, FONT_UI, FONT_UI_BOLD, FONT_UI_SEMIBOLD, Spacing, ThemePalette,
    styles,
};
use iced::Alignment::Center;
use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke, stroke};
use iced::widget::{
    Space, button, column, container, image, mouse_area, opaque, pick_list, row, scrollable,
    slider, space, stack, text, text_editor, text_input,
};
use iced::{ContentFit, Element, Length, Padding, Point, Radians, Rectangle, Renderer, Theme};
use lucide_icons::iced::{
    icon_check, icon_chevron_left, icon_chevron_right, icon_external_link, icon_file_text,
    icon_film, icon_folder, icon_image, icon_lock, icon_maximize_2, icon_minus, icon_music,
    icon_pause, icon_play, icon_plus, icon_rotate_ccw, icon_save, icon_search, icon_skip_back,
    icon_skip_forward, icon_volume_2, icon_volume_x, icon_x,
};

use crate::app::{
    App, Message, QuickLookTextReadOnly, TextInputTarget, command_palette_input_id,
    deep_search_content_input_id, deep_search_input_id, note_tag_input_id, quick_jump_input_id,
    quicklook_image_scroll_id, quicklook_pdf_scroll_id, thumbnail_key_for_entry,
};
use crate::views::canvas::{wrap_ctrl_wheel_zoom, wrap_drag_pan};
use crate::views::{
    modal_overlay_backdrop, render_entry_icon, sanitize_single_line, wrap_text_input_context_menu,
};

pub const INSPECTOR_WIDTH_MIN: f32 = 220.0;
pub const INSPECTOR_WIDTH_MAX: f32 = 520.0;

pub fn clamp_inspector_width(width: f32, window_width: f32) -> f32 {
    let max_w = if window_width.is_finite() && window_width > 0.0 {
        let by_ratio = (window_width * 0.42).min(INSPECTOR_WIDTH_MAX);
        let by_canvas = (window_width - 320.0).max(160.0);
        by_ratio.min(by_canvas).clamp(160.0, INSPECTOR_WIDTH_MAX)
    } else {
        INSPECTOR_WIDTH_MAX
    };
    let min_w = INSPECTOR_WIDTH_MIN.min(max_w);
    let base = if width.is_finite() {
        width
    } else {
        Spacing::INSPECTOR_WIDTH
    };
    base.clamp(min_w, max_w)
}

pub fn effective_inspector_width(app: &App) -> f32 {
    if !app.config.show_inspector {
        return 0.0;
    }
    let desired = app
        .config
        .inspector_width
        .unwrap_or(Spacing::INSPECTOR_WIDTH);
    clamp_inspector_width(desired, app.window_size.width)
}

pub fn drawer<'a>(
    app: &'a App,
    tab: Option<&'a TabState>,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    if !app.config.show_inspector {
        return Space::new().width(0).height(0).into();
    }

    let body: Element<'a, Message> = match tab {
        Some(tab) => {
            let count = tab.selection.count();
            if count == 0 {
                text(strings.inspector_empty)
                    .size(12)
                    .color(palette.text_secondary)
                    .into()
            } else if count > 1 {
                let total = tab.selection.selected_bytes(&tab.visible_entries);
                column![
                    text(strings.format_items_count(count))
                        .size(15)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    text(format_bytes(total).to_string())
                        .size(13)
                        .font(FONT_MONO_BOLD)
                        .color(palette.accent_primary),
                ]
                .spacing(6)
                .into()
            } else if let Some(entry) = tab.selection.single_selected(&tab.visible_entries) {
                let is_locked_vault = entry.is_vault && !app.is_vault_unlocked(&entry.path);
                let is_inside_vault = app.active_vault_root_for_path(&entry.path).is_some();
                let preview_box: Element<'a, Message> = if is_locked_vault {
                    render_entry_icon(app, entry, palette, 46.0)
                } else if let Some(handle) = app.gpu_thumbnails.get(&thumbnail_key_for_entry(entry))
                {
                    image(handle.clone())
                        .width(74)
                        .height(74)
                        .content_fit(ContentFit::Contain)
                        .into()
                } else {
                    render_entry_icon(app, entry, palette, 46.0)
                };

                if is_locked_vault {
                    let amber = iced::Color::from_rgb8(217, 119, 6);
                    let col = column![
                        container(preview_box)
                            .width(Length::Fill)
                            .height(92)
                            .align_x(Center)
                            .align_y(Center)
                            .style(move |_| styles::panel_surface(
                                palette.surface_low,
                                palette.border,
                                12.0
                            )),
                        text(sanitize_single_line(entry.name.as_str()))
                            .size(15)
                            .font(FONT_UI_BOLD)
                            .color(palette.text_primary),
                        text(sanitize_single_line(&entry.path.to_string_lossy()))
                            .size(11)
                            .font(FONT_MONO)
                            .color(palette.text_muted),
                        meta_row(
                            strings.permissions,
                            strings.vault_locked_label.to_owned(),
                            palette,
                        ),
                        meta_row(
                            strings.col_size,
                            strings.vault_metadata_hidden.to_owned(),
                            palette,
                        ),
                        container(
                            text(strings.vault_unlock_hint)
                                .size(11.5)
                                .font(FONT_UI)
                                .color(palette.text_primary),
                        )
                        .width(Length::Fill)
                        .padding([8, 10])
                        .style(move |_| styles::panel_surface(
                            iced::Color { a: 0.10, ..amber },
                            iced::Color { a: 0.30, ..amber },
                            8.0
                        )),
                        button(
                            text(strings.vault_unlock_btn)
                                .size(12.5)
                                .font(FONT_UI_BOLD)
                                .align_x(Center),
                        )
                        .width(Length::Fill)
                        .padding([8, 12])
                        .style(styles::pill_primary_button(palette))
                        .on_press(Message::NavigateTo(entry.path.clone())),
                    ]
                    .spacing(10);
                    col.into()
                } else {
                    let perms = entry.permissions.format_compact(entry.kind.is_dir_like());
                    let size_str = if entry.kind.is_dir_like() {
                        entry
                            .child_count
                            .map(|c| strings.format_items_count(c as usize))
                            .unwrap_or_else(|| strings.dir_badge.to_owned())
                    } else {
                        format_bytes(entry.size_bytes).to_string()
                    };

                    let mut info_col = column![
                        container(preview_box)
                            .width(Length::Fill)
                            .height(92)
                            .align_x(Center)
                            .align_y(Center)
                            .style(move |_| styles::panel_surface(
                                palette.surface_low,
                                palette.border,
                                12.0
                            )),
                        text(sanitize_single_line(entry.name.as_str()))
                            .size(15)
                            .font(FONT_UI_BOLD)
                            .color(palette.text_primary),
                        text(sanitize_single_line(&entry.path.to_string_lossy()))
                            .size(11)
                            .font(FONT_MONO)
                            .color(palette.text_muted),
                        meta_row(strings.col_size, size_str, palette),
                        meta_row(strings.permissions, perms.to_string(), palette),
                    ]
                    .spacing(10);

                    if let Some(modified) = entry.modified_at {
                        info_col = info_col.push(meta_row(
                            strings.modified,
                            strings.format_age(modified),
                            palette,
                        ));
                    }
                    if let Some(created) = entry.created_at {
                        info_col = info_col.push(meta_row(
                            strings.created,
                            strings.format_age(created),
                            palette,
                        ));
                    }

                    if let Some(tel) = &tab.selected_telemetry {
                        if let Some(mime) = &tel.mime_type {
                            info_col = info_col.push(meta_row(
                                strings.mime_type,
                                mime.to_string(),
                                palette,
                            ));
                        }
                        if let Some(git_st) = &tel.git_status {
                            info_col = info_col.push(meta_row(
                                strings.git_status_label,
                                git_st.to_string(),
                                palette,
                            ));
                        }
                        if let Some(hash) = &tel.sha256_prefix {
                            info_col = info_col.push(meta_row(
                                strings.checksum,
                                hash.to_string(),
                                palette,
                            ));
                        } else if !entry.kind.is_dir_like() && !is_inside_vault {
                            info_col = info_col.push(meta_row(
                                strings.checksum,
                                strings.computing_hash.to_owned(),
                                palette,
                            ));
                        }
                    }

                    if is_inside_vault {
                        let green = iced::Color::from_rgb8(16, 185, 129);
                        info_col = info_col.push(
                            container(
                                text(strings.vault_ram_session_note)
                                    .size(11.5)
                                    .font(FONT_UI)
                                    .color(palette.text_primary),
                            )
                            .width(Length::Fill)
                            .padding([8, 10])
                            .style(move |_| {
                                styles::panel_surface(
                                    iced::Color { a: 0.10, ..green },
                                    iced::Color { a: 0.30, ..green },
                                    8.0,
                                )
                            }),
                        );
                    } else {
                        info_col =
                            info_col.push(notes_inspector_section(app, entry, palette, strings));
                    }

                    info_col.into()
                }
            } else {
                Space::new().into()
            }
        }
        None => Space::new().into(),
    };

    let drawer_panel = container(
        column![
            row![
                text(strings.inspector_title)
                    .size(12)
                    .font(FONT_MONO_BOLD)
                    .color(palette.text_muted),
                space::horizontal(),
                button(icon_x().size(14))
                    .padding([3, 5])
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press(Message::ToggleInspector),
            ]
            .align_y(Center),
            scrollable(container(body).width(Length::Fill).padding(Padding {
                top: 0.0,
                right: 12.0,
                bottom: 0.0,
                left: 0.0,
            }),)
            .height(Length::Fill)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new()
                    .width(6)
                    .scroller_width(6)
                    .margin(2),
            )),
        ]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fixed(effective_inspector_width(app)))
    .height(Length::Fill)
    .padding(Padding {
        top: 14.0,
        right: 6.0,
        bottom: 14.0,
        left: 14.0,
    })
    .style(styles::inspector_container(palette));

    drawer_panel.into()
}

fn meta_row<'a>(label: &'a str, value: String, palette: ThemePalette) -> Element<'a, Message> {
    container(
        column![
            text(label)
                .size(10)
                .font(FONT_MONO)
                .color(palette.text_muted),
            text(value)
                .size(12)
                .font(FONT_MONO)
                .color(palette.text_primary),
        ]
        .spacing(2),
    )
    .width(Length::Fill)
    .padding([8, 10])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 8.0))
    .into()
}

fn tag_color_rgba(color: TagColor) -> iced::Color {
    match color {
        TagColor::Blue => iced::Color::from_rgb8(59, 130, 246),
        TagColor::Green => iced::Color::from_rgb8(16, 185, 129),
        TagColor::Amber => iced::Color::from_rgb8(245, 158, 11),
        TagColor::Red => iced::Color::from_rgb8(239, 68, 68),
        TagColor::Purple => iced::Color::from_rgb8(139, 92, 246),
    }
}

fn notes_inspector_section<'a>(
    app: &'a App,
    entry: &'a fm_core::FileEntry,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let ann = app.directory_notes.get(&entry.path);
    let save_label = if app.note_saving {
        strings.notes_saving
    } else {
        strings.notes_saved
    };

    let mut tag_items: Vec<Element<'_, Message>> = Vec::new();
    if let Some(a) = ann {
        for (idx, tag) in a.tags.iter().enumerate() {
            let fg = tag_color_rgba(tag.color);
            let bg = iced::Color { a: 0.16, ..fg };
            let border = iced::Color { a: 0.35, ..fg };
            tag_items.push(
                button(
                    row![
                        text(sanitize_single_line(tag.title.as_str()))
                            .size(10)
                            .font(FONT_UI_SEMIBOLD)
                            .color(fg),
                        text("×").size(10).font(FONT_MONO_BOLD).color(fg),
                    ]
                    .spacing(4)
                    .align_y(Center),
                )
                .padding([2, 7])
                .style(move |_, _| iced::widget::button::Style {
                    background: Some(iced::Background::Color(bg)),
                    border: iced::Border {
                        color: border,
                        width: 1.0,
                        radius: 9999.0.into(),
                    },
                    text_color: fg,
                    ..Default::default()
                })
                .on_press(Message::NoteRemoveTag(idx))
                .into(),
            );
        }
    }
    let tags_row = iced::widget::Row::with_children(tag_items)
        .spacing(4)
        .wrap();

    let mut color_dots = row![].spacing(4).align_y(Center);
    for c in TagColor::ALL {
        let dot_color = tag_color_rgba(c);
        let active = app.note_tag_color == c;
        color_dots = color_dots.push(
            button(Space::new().width(10).height(10))
                .padding(2)
                .style(move |_, _| iced::widget::button::Style {
                    background: Some(iced::Background::Color(dot_color)),
                    border: iced::Border {
                        color: if active {
                            palette.text_primary
                        } else {
                            iced::Color::TRANSPARENT
                        },
                        width: if active { 1.5 } else { 0.0 },
                        radius: 9999.0.into(),
                    },
                    ..Default::default()
                })
                .on_press(Message::NoteTagSelectColor(c)),
        );
    }

    let storage_label = match app.config.notes_storage_mode {
        NotesStorageMode::Sidecar => strings.notes_storage_sidecar,
        NotesStorageMode::LocalDb => strings.notes_storage_localdb,
    };

    container(
        column![
            row![
                text(strings.notes_section_title)
                    .size(11)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_secondary),
                space::horizontal(),
                text(save_label)
                    .size(10)
                    .font(FONT_MONO)
                    .color(palette.status_success),
            ]
            .align_y(Center),
            tags_row,
            row![
                wrap_text_input_context_menu(
                    text_input(strings.notes_add_tag_placeholder, &app.note_tag_draft)
                        .id(note_tag_input_id())
                        .on_input(Message::NoteTagDraftChanged)
                        .on_submit(Message::NoteAddTag)
                        .size(11)
                        .padding([4, 7])
                        .style(styles::search_input_style(palette))
                        .into(),
                    app.main_window_id,
                    TextInputTarget::NoteTagInput,
                    app.note_tag_draft.clone(),
                ),
                color_dots,
            ]
            .spacing(6)
            .align_y(Center),
            text_editor(&app.note_editor_content)
                .placeholder(strings.notes_placeholder)
                .on_action(Message::NoteEditorAction)
                .height(Length::Fixed(110.0))
                .size(12),
            row![
                space::horizontal(),
                button(
                    text(storage_label)
                        .size(10)
                        .font(FONT_MONO)
                        .color(palette.accent_primary),
                )
                .padding([2, 7])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::ToggleNotesStorageMode),
            ],
        ]
        .spacing(8),
    )
    .width(Length::Fill)
    .padding(10)
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
    .into()
}

pub fn quicklook_modal<'a>(
    app: &'a App,
    tab: Option<&'a TabState>,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let entry = tab.and_then(|t| t.selection.single_selected(&t.visible_entries));
    let snippet = tab
        .and_then(|t| t.selected_telemetry.as_ref())
        .and_then(|st| st.preview_snippet.as_deref());

    let title = entry
        .map(|e| sanitize_single_line(e.name.as_str()))
        .unwrap_or_else(|| strings.quicklook_title.to_owned());

    let img_handle = entry.and_then(|e| {
        app.quicklook_image
            .as_ref()
            .filter(|(p, _)| *p == e.path)
            .map(|(_, h)| h)
    });
    let pdf_state = entry.and_then(|e| app.quicklook_pdf.as_ref().filter(|pdf| pdf.path == e.path));
    let audio_state = app.quicklook_audio.as_ref();
    let video_state = app.quicklook_video.as_ref();
    let image_view_state = app.quicklook_image_view.as_ref();
    let text_view_state = app.quicklook_text.as_ref();

    let (win_x, win_y, win_w, win_h) = app.effective_quicklook_rect();
    let is_dragging = app.dragging_quicklook_modal.is_some();

    if let Some(audio) = audio_state {
        return audio_quicklook_card(
            audio,
            win_x,
            win_y,
            win_w,
            win_h,
            is_dragging,
            palette,
            strings,
        );
    }

    if let Some(video) = video_state {
        return video_quicklook_card(
            video,
            win_x,
            win_y,
            win_w,
            win_h,
            is_dragging,
            palette,
            strings,
        );
    }

    let title = if let Some(img_view) = image_view_state {
        sanitize_single_line(img_view.title.as_str())
    } else if let Some(txt_view) = text_view_state {
        let base = sanitize_single_line(txt_view.title.as_str());
        if txt_view.dirty {
            format!("• {base}")
        } else {
            base
        }
    } else if let Some(pdf) = pdf_state {
        pdf.path
            .file_name()
            .map(|n| sanitize_single_line(&n.to_string_lossy()))
            .unwrap_or(title)
    } else {
        title
    };

    let modal_w = (win_w - 32.0).max(320.0);
    let pdf_view_h = (win_h - 126.0).max(150.0);
    let text_view_h = (win_h - 148.0).max(140.0);

    let body: Element<'a, Message> = if let Some(pdf) = pdf_state {
        if let Some(err) = pdf.error {
            let err_text = match err {
                fm_preview::PdfPreviewError::PasswordProtected => strings.pdf_password_protected,
                fm_preview::PdfPreviewError::TooLarge => strings.pdf_too_large,
                _ => strings.pdf_invalid_error,
            };
            let icon_widget = entry
                .map(|e| render_entry_icon(app, e, palette, 52.0))
                .unwrap_or_else(|| icon_file_text().size(48).color(palette.status_error).into());
            container(
                column![
                    icon_widget,
                    text(title.clone())
                        .size(15)
                        .font(FONT_UI_BOLD)
                        .color(palette.text_primary),
                    text(err_text).size(12).color(palette.text_secondary),
                    button(
                        row![
                            icon_external_link().size(13).color(palette.on_accent),
                            text(strings.pdf_open_external)
                                .size(12)
                                .font(FONT_UI_SEMIBOLD)
                                .color(palette.on_accent),
                        ]
                        .spacing(6)
                        .align_y(Center),
                    )
                    .padding([7, 14])
                    .style(styles::pill_primary_button(palette))
                    .on_press(Message::QuickLookOpenExternal),
                ]
                .spacing(12)
                .align_x(Center),
            )
            .width(Length::Fill)
            .height(Length::Fixed(320.0))
            .align_x(Center)
            .align_y(Center)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
            .into()
        } else if let Some(handle) = img_handle {
            let zoom = pdf.zoom_scale;
            let min_w = (modal_w - 4.0).max(320.0);
            let min_h = (pdf_view_h - 2.0).max(200.0);
            let avail_w = (min_w - 20.0).max(200.0);
            let avail_h = (min_h - 20.0).max(200.0);
            let aspect = pdf.page_aspect.clamp(0.25, 4.0);
            let fit_w = (avail_h * aspect).min(avail_w);
            let fit_h = fit_w / aspect;
            let disp_w = (fit_w * zoom).max(120.0);
            let disp_h = (fit_h * zoom).max(120.0);
            let needs_horizontal = disp_w + 20.0 > min_w;
            let needs_vertical = disp_h + 20.0 > min_h;
            let can_pan = needs_horizontal || needs_vertical;

            let page_box = container(
                image(handle.clone())
                    .width(Length::Fixed(disp_w))
                    .height(Length::Fixed(disp_h))
                    .content_fit(ContentFit::Contain),
            )
            .width(if needs_horizontal {
                Length::Fixed(disp_w + 20.0)
            } else {
                Length::Fill
            })
            .height(Length::Fixed((disp_h + 20.0).max(min_h)))
            .padding(10)
            .align_x(Center)
            .align_y(if needs_vertical {
                iced::alignment::Vertical::Top
            } else {
                iced::alignment::Vertical::Center
            });

            let page_content: Element<'a, Message> = if can_pan {
                mouse_area(page_box)
                    .interaction(iced::mouse::Interaction::Grab)
                    .into()
            } else {
                page_box.into()
            };

            let direction = if needs_horizontal {
                scrollable::Direction::Both {
                    vertical: scrollable::Scrollbar::default(),
                    horizontal: scrollable::Scrollbar::default(),
                }
            } else {
                scrollable::Direction::Vertical(scrollable::Scrollbar::default())
            };

            let scroll = scrollable(page_content)
                .id(quicklook_pdf_scroll_id())
                .direction(direction)
                .width(Length::Fill)
                .height(Length::Fixed(pdf_view_h));

            let pannable = wrap_drag_pan(scroll.into(), can_pan, |dx, dy| {
                Message::QuickLookPdfPan { dx, dy }
            });

            let page_viewport: Element<'a, Message> = wrap_ctrl_wheel_zoom(
                pannable,
                true,
                app.current_modifiers.control(),
                Message::QuickLookPdfWheelZoom,
            );

            let can_prev = pdf.current_page > 0;
            let can_next = pdf.current_page + 1 < pdf.total_pages;
            let mut prev_btn = button(icon_chevron_left().size(14).color(if can_prev {
                palette.text_primary
            } else {
                palette.text_muted
            }))
            .padding([5, 8])
            .style(styles::pill_secondary_button(palette));
            if can_prev {
                prev_btn = prev_btn.on_press(Message::QuickLookPdfStepPage(-1));
            }
            let mut next_btn = button(icon_chevron_right().size(14).color(if can_next {
                palette.text_primary
            } else {
                palette.text_muted
            }))
            .padding([5, 8])
            .style(styles::pill_secondary_button(palette));
            if can_next {
                next_btn = next_btn.on_press(Message::QuickLookPdfStepPage(1));
            }

            let page_counter = if pdf.loading {
                format!(
                    "{} {} / {} …",
                    strings.pdf_page_label,
                    pdf.current_page + 1,
                    pdf.total_pages.max(1)
                )
            } else {
                format!(
                    "{} {} / {}",
                    strings.pdf_page_label,
                    pdf.current_page + 1,
                    pdf.total_pages.max(1)
                )
            };

            let zoom_pct = (zoom * 100.0).round() as u32;
            let zoom_controls = row![
                button(icon_minus().size(12).color(palette.text_primary))
                    .padding([5, 7])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::QuickLookPdfZoom(-0.25)),
                button(
                    text(format!("{zoom_pct}%"))
                        .size(11)
                        .font(FONT_MONO)
                        .color(palette.text_secondary),
                )
                .padding([5, 8])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::QuickLookPdfZoom(0.0)),
                button(icon_plus().size(12).color(palette.text_primary))
                    .padding([5, 7])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::QuickLookPdfZoom(0.25)),
            ]
            .spacing(4)
            .align_y(Center);

            let open_ext_btn = button(
                row![
                    icon_external_link().size(13).color(palette.text_secondary),
                    text(strings.pdf_open_external)
                        .size(12)
                        .color(palette.text_primary),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([5, 10])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::QuickLookOpenExternal);

            let controls_bar = row![
                prev_btn,
                text(page_counter)
                    .size(12)
                    .font(FONT_MONO)
                    .color(palette.text_primary),
                next_btn,
                space::horizontal(),
                zoom_controls,
                open_ext_btn,
            ]
            .spacing(8)
            .align_y(Center);

            column![
                container(page_viewport)
                    .width(Length::Fill)
                    .style(move |_| styles::panel_surface(
                        palette.surface_low,
                        palette.border,
                        10.0
                    )),
                controls_bar,
            ]
            .spacing(10)
            .width(Length::Fill)
            .into()
        } else {
            container(
                column![
                    icon_file_text().size(36).color(palette.accent_primary),
                    text(strings.pdf_loading_page)
                        .size(13)
                        .color(palette.text_secondary),
                ]
                .spacing(10)
                .align_x(Center),
            )
            .width(Length::Fill)
            .height(Length::Fixed(320.0))
            .align_x(Center)
            .align_y(Center)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
            .into()
        }
    } else if let Some(img_view) = image_view_state {
        let view_img_handle = app
            .quicklook_image
            .as_ref()
            .filter(|(p, _)| *p == img_view.path)
            .map(|(_, h)| h);

        let viewport_el: Element<'a, Message> = if img_view.loading {
            container(
                column![
                    icon_image().size(36).color(palette.accent_primary),
                    text(strings.quicklook_loading)
                        .size(13)
                        .color(palette.text_secondary),
                ]
                .spacing(10)
                .align_x(Center),
            )
            .width(Length::Fill)
            .height(Length::Fixed(pdf_view_h))
            .align_x(Center)
            .align_y(Center)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
            .into()
        } else if img_view.error || view_img_handle.is_none() {
            container(
                column![
                    icon_image().size(36).color(palette.status_error),
                    text(strings.quicklook_image_error)
                        .size(13)
                        .color(palette.text_secondary),
                ]
                .spacing(10)
                .align_x(Center),
            )
            .width(Length::Fill)
            .height(Length::Fixed(pdf_view_h))
            .align_x(Center)
            .align_y(Center)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
            .into()
        } else if let Some(handle) = view_img_handle {
            let zoom = img_view.zoom_scale;
            let min_w = (modal_w - 4.0).max(320.0);
            let min_h = (pdf_view_h - 2.0).max(200.0);
            let avail_w = (min_w - 20.0).max(200.0);
            let avail_h = (min_h - 20.0).max(200.0);
            let aspect = img_view.aspect.clamp(0.1, 10.0);
            let fit_w = (avail_h * aspect).min(avail_w);
            let fit_h = fit_w / aspect;
            let disp_w = (fit_w * zoom).max(96.0);
            let disp_h = (fit_h * zoom).max(96.0);
            let needs_horizontal = disp_w + 20.0 > min_w;
            let needs_vertical = disp_h + 20.0 > min_h;
            let can_pan = needs_horizontal || needs_vertical;

            let img_box = container(
                image(handle.clone())
                    .width(Length::Fixed(disp_w))
                    .height(Length::Fixed(disp_h))
                    .content_fit(ContentFit::Contain),
            )
            .width(if needs_horizontal {
                Length::Fixed(disp_w + 20.0)
            } else {
                Length::Fill
            })
            .height(Length::Fixed((disp_h + 20.0).max(min_h)))
            .padding(10)
            .align_x(Center)
            .align_y(if needs_vertical {
                iced::alignment::Vertical::Top
            } else {
                iced::alignment::Vertical::Center
            });

            let img_content: Element<'a, Message> = if can_pan {
                mouse_area(img_box)
                    .interaction(iced::mouse::Interaction::Grab)
                    .into()
            } else {
                img_box.into()
            };

            let direction = if needs_horizontal {
                scrollable::Direction::Both {
                    vertical: scrollable::Scrollbar::default(),
                    horizontal: scrollable::Scrollbar::default(),
                }
            } else {
                scrollable::Direction::Vertical(scrollable::Scrollbar::default())
            };

            let scroll = scrollable(img_content)
                .id(quicklook_image_scroll_id())
                .direction(direction)
                .width(Length::Fill)
                .height(Length::Fixed(pdf_view_h));

            let pannable = wrap_drag_pan(scroll.into(), can_pan, |dx, dy| {
                Message::QuickLookImagePan { dx, dy }
            });

            let zoomable: Element<'a, Message> = wrap_ctrl_wheel_zoom(
                pannable,
                true,
                app.current_modifiers.control(),
                Message::QuickLookImageWheelZoom,
            );

            container(zoomable)
                .width(Length::Fill)
                .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
                .into()
        } else {
            Space::new().height(Length::Fixed(pdf_view_h)).into()
        };

        let mut controls = row![].spacing(8).align_y(Center);
        if img_view.playlist.len() > 1 {
            controls = controls
                .push(
                    button(icon_chevron_left().size(14).color(palette.text_primary))
                        .padding([5, 8])
                        .style(styles::pill_secondary_button(palette))
                        .on_press(Message::QuickLookImageStep(-1)),
                )
                .push(
                    text(format!(
                        "{} / {}",
                        img_view.current_index + 1,
                        img_view.playlist.len()
                    ))
                    .size(12)
                    .font(FONT_MONO)
                    .color(palette.text_primary),
                )
                .push(
                    button(icon_chevron_right().size(14).color(palette.text_primary))
                        .padding([5, 8])
                        .style(styles::pill_secondary_button(palette))
                        .on_press(Message::QuickLookImageStep(1)),
                );
        }

        if img_view.natural_width > 0 && img_view.natural_height > 0 {
            controls = controls.push(
                text(format!(
                    "{} × {}",
                    img_view.natural_width, img_view.natural_height
                ))
                .size(11)
                .font(FONT_MONO)
                .color(palette.text_muted),
            );
        }

        let zoom_pct = (img_view.zoom_scale * 100.0).round() as u32;
        let zoom_controls = row![
            button(icon_minus().size(12).color(palette.text_primary))
                .padding([5, 7])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::QuickLookImageZoom(-0.25)),
            button(
                text(format!("{zoom_pct}%"))
                    .size(11)
                    .font(FONT_MONO)
                    .color(palette.text_secondary),
            )
            .padding([5, 8])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::QuickLookImageZoom(0.0)),
            button(icon_plus().size(12).color(palette.text_primary))
                .padding([5, 7])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::QuickLookImageZoom(0.25)),
        ]
        .spacing(4)
        .align_y(Center);

        let open_ext_btn = button(
            row![
                icon_external_link().size(13).color(palette.text_secondary),
                text(strings.pdf_open_external)
                    .size(12)
                    .color(palette.text_primary),
            ]
            .spacing(6)
            .align_y(Center),
        )
        .padding([5, 10])
        .style(styles::pill_secondary_button(palette))
        .on_press(Message::QuickLookOpenExternal);

        controls = controls
            .push(space::horizontal())
            .push(zoom_controls)
            .push(open_ext_btn);

        column![viewport_el, controls]
            .spacing(10)
            .width(Length::Fill)
            .into()
    } else if let Some(ql_text) = text_view_state {
        let mut content_col = column![].spacing(10).width(Length::Fill);

        if ql_text.pending_action.is_some() {
            let prompt_bar = container(
                row![
                    text(strings.quicklook_unsaved_prompt)
                        .size(12)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    space::horizontal(),
                    button(text(strings.cancel).size(11).color(palette.text_secondary),)
                        .padding([4, 9])
                        .style(styles::ghost_button(palette, 6.0))
                        .on_press(Message::QuickLookTextCancelPending),
                    button(
                        text(strings.quicklook_discard)
                            .size(11)
                            .color(palette.text_primary),
                    )
                    .padding([4, 9])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::QuickLookTextConfirmPending { save: false }),
                    button(
                        row![
                            icon_save().size(12).color(palette.on_accent),
                            text(strings.quicklook_save_and_continue)
                                .size(11)
                                .font(FONT_UI_SEMIBOLD)
                                .color(palette.on_accent),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([4, 10])
                    .style(styles::pill_primary_button(palette))
                    .on_press(Message::QuickLookTextConfirmPending { save: true }),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(move |_| {
                styles::panel_surface(palette.accent_surface, palette.accent_border, 8.0)
            });
            content_col = content_col.push(prompt_bar);
        }

        if let Some(err) = &ql_text.save_error {
            let err_bar = container(text(err.as_str()).size(11).color(palette.status_error))
                .width(Length::Fill)
                .padding([6, 10])
                .style(move |_| {
                    styles::panel_surface(palette.surface_low, palette.status_error, 8.0)
                });
            content_col = content_col.push(err_bar);
        }

        let editor_body: Element<'a, Message> = if ql_text.loading {
            container(
                column![
                    icon_file_text().size(34).color(palette.accent_primary),
                    text(strings.quicklook_loading)
                        .size(13)
                        .color(palette.text_secondary),
                ]
                .spacing(10)
                .align_x(Center),
            )
            .width(Length::Fill)
            .height(Length::Fixed(text_view_h))
            .align_x(Center)
            .align_y(Center)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
            .into()
        } else if ql_text.is_binary {
            let icon_widget = entry
                .map(|e| render_entry_icon(app, e, palette, 52.0))
                .unwrap_or_else(|| icon_file_text().size(48).color(palette.text_muted).into());
            let size_label = entry
                .map(|e| format_bytes(e.size_bytes).to_string())
                .unwrap_or_default();
            container(
                column![
                    icon_widget,
                    text(sanitize_single_line(ql_text.title.as_str()))
                        .size(15)
                        .font(FONT_UI_BOLD)
                        .color(palette.text_primary),
                    text(size_label)
                        .size(12)
                        .font(FONT_MONO)
                        .color(palette.text_secondary),
                    text(strings.binary_preview_hint)
                        .size(12)
                        .color(palette.text_muted),
                ]
                .spacing(8)
                .align_x(Center),
            )
            .width(Length::Fill)
            .height(Length::Fixed(text_view_h))
            .align_x(Center)
            .align_y(Center)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
            .into()
        } else {
            let hl_theme = match app.config.theme {
                ThemePreset::ObsidianFlow => iced::highlighter::Theme::Base16Ocean,
                ThemePreset::AetherLight | ThemePreset::SilverMist => {
                    iced::highlighter::Theme::InspiredGitHub
                }
            };
            let syntax_token = if app.quicklook_extension.is_empty() {
                "txt"
            } else {
                app.quicklook_extension.as_str()
            };
            container(
                text_editor(&app.quicklook_editor)
                    .highlight(syntax_token, hl_theme)
                    .font(FONT_MONO)
                    .size(12)
                    .height(Length::Fixed(text_view_h))
                    .on_action(Message::QuickLookEditorAction),
            )
            .width(Length::Fill)
            .padding(8)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
            .into()
        };

        content_col = content_col.push(editor_body);

        let mut controls = row![].spacing(8).align_y(Center);
        if ql_text.playlist.len() > 1 {
            controls = controls
                .push(
                    button(icon_chevron_left().size(14).color(palette.text_primary))
                        .padding([5, 8])
                        .style(styles::pill_secondary_button(palette))
                        .on_press(Message::QuickLookTextStep(-1)),
                )
                .push(
                    text(format!(
                        "{} / {}",
                        ql_text.current_index + 1,
                        ql_text.playlist.len()
                    ))
                    .size(12)
                    .font(FONT_MONO)
                    .color(palette.text_primary),
                )
                .push(
                    button(icon_chevron_right().size(14).color(palette.text_primary))
                        .padding([5, 8])
                        .style(styles::pill_secondary_button(palette))
                        .on_press(Message::QuickLookTextStep(1)),
                );
        }

        if let Some(reason) = ql_text.read_only_reason {
            let ro_label = match reason {
                QuickLookTextReadOnly::Vault => strings.quicklook_readonly_vault,
                QuickLookTextReadOnly::Archive => strings.quicklook_readonly_archive,
                QuickLookTextReadOnly::Truncated => strings.quicklook_readonly_truncated,
                QuickLookTextReadOnly::NonUtf8 => strings.quicklook_readonly_encoding,
                QuickLookTextReadOnly::Virtual | QuickLookTextReadOnly::ReadOnlyFile => {
                    strings.quicklook_readonly_file
                }
            };
            controls = controls.push(
                row![
                    icon_lock().size(12).color(palette.text_muted),
                    text(ro_label).size(11).color(palette.text_muted),
                ]
                .spacing(5)
                .align_y(Center),
            );
        } else if ql_text.dirty || ql_text.saving {
            controls = controls.push(
                text(format!("• {}", strings.quicklook_unsaved_badge))
                    .size(11)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.accent_primary),
            );
        } else if ql_text.saved_feedback {
            controls = controls.push(
                row![
                    icon_check().size(13).color(palette.status_success),
                    text(strings.quicklook_saved)
                        .size(11)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.status_success),
                ]
                .spacing(4)
                .align_y(Center),
            );
        }

        controls = controls.push(space::horizontal());

        if !ql_text.is_binary
            && ql_text.read_only_reason.is_none()
            && (ql_text.dirty || ql_text.saving)
        {
            let mut discard_btn = button(
                row![
                    icon_rotate_ccw().size(12).color(palette.text_secondary),
                    text(strings.quicklook_discard)
                        .size(12)
                        .color(palette.text_primary),
                ]
                .spacing(5)
                .align_y(Center),
            )
            .padding([5, 10])
            .style(styles::pill_secondary_button(palette));
            if !ql_text.saving {
                discard_btn = discard_btn.on_press(Message::QuickLookTextDiscard);
            }

            let save_label = if ql_text.saving {
                strings.quicklook_saving
            } else {
                strings.quicklook_save
            };
            let mut save_btn = button(
                row![
                    icon_save().size(13).color(palette.on_accent),
                    text(save_label)
                        .size(12)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.on_accent),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([5, 12])
            .style(styles::pill_primary_button(palette));
            if !ql_text.saving {
                save_btn = save_btn.on_press(Message::QuickLookTextSave);
            }

            controls = controls.push(discard_btn).push(save_btn);
        }

        let open_ext_btn = button(
            row![
                icon_external_link().size(13).color(palette.text_secondary),
                text(strings.pdf_open_external)
                    .size(12)
                    .color(palette.text_primary),
            ]
            .spacing(6)
            .align_y(Center),
        )
        .padding([5, 10])
        .style(styles::pill_secondary_button(palette))
        .on_press(Message::QuickLookOpenExternal);

        controls = controls.push(open_ext_btn);
        content_col = content_col.push(controls);
        content_col.into()
    } else if let Some(handle) = img_handle {
        container(
            image(handle.clone())
                .width(Length::Fill)
                .height(Length::Fixed(360.0))
                .content_fit(ContentFit::Contain),
        )
        .width(Length::Fill)
        .padding(10)
        .align_x(Center)
        .align_y(Center)
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
        .into()
    } else if snippet.is_some() {
        let hl_theme = match app.config.theme {
            ThemePreset::ObsidianFlow => iced::highlighter::Theme::Base16Ocean,
            ThemePreset::AetherLight | ThemePreset::SilverMist => {
                iced::highlighter::Theme::InspiredGitHub
            }
        };
        let syntax_token = if app.quicklook_extension.is_empty() {
            "txt"
        } else {
            app.quicklook_extension.as_str()
        };
        container(
            text_editor(&app.quicklook_editor)
                .highlight(syntax_token, hl_theme)
                .font(FONT_MONO)
                .size(12)
                .height(Length::Fixed(360.0))
                .on_action(Message::QuickLookEditorAction),
        )
        .width(Length::Fill)
        .padding(8)
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
        .into()
    } else if let Some(e) = entry {
        let icon_widget = render_entry_icon(app, e, palette, 56.0);
        column![
            icon_widget,
            text(sanitize_single_line(e.name.as_str()))
                .size(16)
                .font(FONT_UI_BOLD)
                .color(palette.text_primary),
            text(format_bytes(e.size_bytes).to_string())
                .size(13)
                .font(FONT_MONO)
                .color(palette.text_secondary),
            text(strings.binary_preview_hint)
                .size(12)
                .color(palette.text_muted),
        ]
        .spacing(10)
        .align_x(Center)
        .into()
    } else {
        text(strings.inspector_empty).into()
    };

    let drag_title = mouse_area(
        row![
            text(format!("{} — {title}", strings.quicklook_title))
                .size(13.5)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary),
            space::horizontal(),
        ]
        .width(Length::Fill)
        .align_y(Center),
    )
    .on_press(Message::StartDragQuickLook)
    .interaction(if is_dragging {
        iced::mouse::Interaction::Grabbing
    } else {
        iced::mouse::Interaction::Grab
    });

    let header_bar = row![
        drag_title,
        button(icon_minus().size(14).color(palette.text_primary))
            .padding([4, 8])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::MinimizeQuickLook),
        button(
            row![icon_x().size(14), text(strings.close).size(12)]
                .spacing(4)
                .align_y(Center),
        )
        .padding([4, 10])
        .style(styles::pill_secondary_button(palette))
        .on_press(Message::CloseQuickLook),
    ]
    .spacing(6)
    .align_y(Center);

    let card_inner = column![header_bar, body]
        .spacing(12)
        .width(Length::Fill)
        .height(Length::Fill);

    floating_quicklook_frame(card_inner, win_x, win_y, win_w, win_h, palette)
}

/// Moldura flutuante não-bloqueante para todas as janelas QuickLook (sem backdrop escuro,
/// com borda destacada e alça de redimensionamento no canto inferior direito).
fn floating_quicklook_frame<'a>(
    content: impl Into<Element<'a, Message>>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let body = container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(16);

    let resize_grip = container(
        mouse_area(
            container(text("◢").size(11).color(palette.text_muted))
                .width(Length::Fixed(18.0))
                .height(Length::Fixed(18.0))
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(iced::alignment::Vertical::Bottom)
                .padding(Padding {
                    top: 0.0,
                    right: 3.0,
                    bottom: 1.0,
                    left: 0.0,
                }),
        )
        .on_press(Message::StartResizeQuickLook)
        .interaction(iced::mouse::Interaction::ResizingDiagonallyDown),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(iced::alignment::Horizontal::Right)
    .align_y(iced::alignment::Vertical::Bottom);

    let card = container(stack![body, resize_grip])
        .width(Length::Fixed(w))
        .height(Length::Fixed(h))
        .clip(true)
        .style(move |theme| {
            let mut style = styles::modal_card(palette)(theme);
            style.border.color = palette.accent_border;
            style.border.width = 1.5;
            style
        });

    container(opaque(card))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: y.max(0.0),
            right: 0.0,
            bottom: 0.0,
            left: x.max(0.0),
        })
        .into()
}

/// Mini player compacto de áudio no QuickLook (`Space`), arrastável, redimensionável e minimizável.
#[allow(clippy::too_many_arguments)]
fn audio_quicklook_card<'a>(
    audio: &'a crate::app::QuickLookAudioState,
    win_x: f32,
    win_y: f32,
    win_w: f32,
    win_h: f32,
    is_dragging: bool,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let title = sanitize_single_line(audio.title.as_str());
    let track_badge = if audio.playlist.len() > 1 {
        format!(
            "{} {} / {}",
            strings.audio_track_label,
            audio.current_index + 1,
            audio.playlist.len()
        )
    } else {
        audio.format_label.to_owned()
    };

    let channels_label = match audio.channels {
        1 => "Mono",
        2 => "Estéreo",
        n if n > 2 => "Multi",
        _ => "",
    };
    let tech_subtitle = if audio.loading {
        strings.audio_loading.to_owned()
    } else if audio.sample_rate > 0 {
        let khz = audio.sample_rate as f32 / 1000.0;
        if channels_label.is_empty() {
            format!("{} · {khz:.1} kHz", audio.format_label)
        } else {
            format!("{} · {khz:.1} kHz · {channels_label}", audio.format_label)
        }
    } else {
        audio.format_label.to_owned()
    };

    let disc_outer = container(
        container(
            container(
                container(icon_music().size(22).color(palette.on_accent))
                    .width(Length::Fixed(46.0))
                    .height(Length::Fixed(46.0))
                    .align_x(Center)
                    .align_y(Center)
                    .style(move |_| {
                        styles::panel_surface(
                            palette.accent_primary,
                            palette.surface_lowest,
                            9999.0,
                        )
                    }),
            )
            .width(Length::Fixed(96.0))
            .height(Length::Fixed(96.0))
            .align_x(Center)
            .align_y(Center)
            .style(move |_| {
                styles::panel_surface(palette.surface_high, palette.border_strong, 9999.0)
            }),
        )
        .width(Length::Fixed(148.0))
        .height(Length::Fixed(148.0))
        .align_x(Center)
        .align_y(Center)
        .style(move |_| styles::panel_surface(palette.surface_low, palette.accent_border, 9999.0)),
    )
    .width(Length::Fill)
    .align_x(Center)
    .padding([6, 0]);

    let can_prev = audio.current_index > 0 || audio.position_secs > 3.0;
    let can_next = audio.current_index + 1 < audio.playlist.len();
    let has_player = audio.player.is_some();

    let mut prev_btn = button(icon_skip_back().size(15).color(if can_prev {
        palette.text_primary
    } else {
        palette.text_muted
    }))
    .padding([6, 8])
    .style(styles::ghost_button(palette, 8.0));
    if can_prev {
        prev_btn = prev_btn.on_press(Message::QuickLookAudioPrevTrack);
    }

    let play_icon = if audio.is_playing {
        icon_pause().size(16).color(palette.on_accent)
    } else {
        icon_play().size(16).color(palette.on_accent)
    };
    let mut play_btn = button(play_icon)
        .padding([7, 10])
        .style(styles::pill_primary_button(palette));
    if has_player {
        play_btn = play_btn.on_press(Message::QuickLookAudioTogglePlayPause);
    }

    let mut next_btn = button(icon_skip_forward().size(15).color(if can_next {
        palette.text_primary
    } else {
        palette.text_muted
    }))
    .padding([6, 8])
    .style(styles::ghost_button(palette, 8.0));
    if can_next {
        next_btn = next_btn.on_press(Message::QuickLookAudioNextTrack);
    }

    let max_secs = audio.duration_secs.max(1.0);
    let cur_secs = audio.position_secs.clamp(0.0, max_secs);
    let elapsed_txt = fm_preview::format_audio_time(audio.position_secs);
    let total_txt = if audio.duration_secs > 0.0 {
        fm_preview::format_audio_time(audio.duration_secs)
    } else {
        "--:--".to_owned()
    };

    let controls_bar = container(
        row![
            prev_btn,
            play_btn,
            next_btn,
            text(elapsed_txt)
                .size(11.5)
                .font(FONT_MONO)
                .color(palette.text_primary),
            slider(0.0..=max_secs, cur_secs, Message::QuickLookAudioSeek)
                .step(0.5_f32)
                .width(Length::Fill)
                .style(styles::themed_slider_style(palette)),
            text(total_txt)
                .size(11.5)
                .font(FONT_MONO)
                .color(palette.text_secondary),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding([8, 12])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 12.0));

    let drag_header = mouse_area(
        row![
            container(
                text(track_badge)
                    .size(10.5)
                    .font(FONT_MONO)
                    .color(palette.accent_primary),
            )
            .padding([3, 8])
            .style(styles::badge_container(
                palette.accent_surface,
                palette.accent_primary,
                palette.accent_border,
                9999.0,
            )),
            space::horizontal(),
        ]
        .width(Length::Fill)
        .align_y(Center),
    )
    .on_press(Message::StartDragQuickLook)
    .interaction(if is_dragging {
        iced::mouse::Interaction::Grabbing
    } else {
        iced::mouse::Interaction::Grab
    });

    let mut content = column![
        row![
            drag_header,
            button(icon_minus().size(14).color(palette.text_primary))
                .padding([4, 6])
                .style(styles::ghost_button(palette, 8.0))
                .on_press(Message::MinimizeQuickLook),
            button(icon_x().size(14).color(palette.text_primary))
                .padding([4, 6])
                .style(styles::ghost_button(palette, 8.0))
                .on_press(Message::CloseQuickLook),
        ]
        .spacing(4)
        .align_y(Center),
        text(title)
            .size(14.5)
            .font(FONT_UI_BOLD)
            .color(palette.text_primary)
            .width(Length::Fill)
            .align_x(Center),
        container(disc_outer)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Center)
            .align_y(Center),
        text(tech_subtitle)
            .size(11)
            .font(FONT_MONO)
            .color(palette.text_muted)
            .width(Length::Fill)
            .align_x(Center),
    ]
    .spacing(8)
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Center);

    if let Some(err) = &audio.error {
        content = content.push(
            container(text(err.as_str()).size(11.5).color(palette.status_error))
                .width(Length::Fill)
                .padding([8, 10])
                .style(move |_| {
                    styles::panel_surface(
                        iced::Color {
                            a: 0.12,
                            ..palette.status_error
                        },
                        palette.status_error,
                        8.0,
                    )
                }),
        );
    }

    content = content.push(controls_bar).push(
        text(strings.audio_exit_hint)
            .size(10.5)
            .font(FONT_MONO)
            .color(palette.text_muted),
    );

    floating_quicklook_frame(content, win_x, win_y, win_w, win_h, palette)
}

/// Player de vídeo no QuickLook (`Space`) usando a mesma identidade visual do player de áudio,
/// com quadro ao vivo responsivo, controles de transporte, mudo, minimizar e redimensionar.
#[allow(clippy::too_many_arguments)]
fn video_quicklook_card<'a>(
    video: &'a crate::app::QuickLookVideoState,
    win_x: f32,
    win_y: f32,
    win_w: f32,
    win_h: f32,
    is_dragging: bool,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let title = sanitize_single_line(video.title.as_str());
    let clip_badge = if video.playlist.len() > 1 {
        format!(
            "{} {} / {}",
            strings.video_label,
            video.current_index + 1,
            video.playlist.len()
        )
    } else {
        video.format_label.to_owned()
    };

    let res_badge = if video.width > 0 && video.height > 0 {
        format!("{} · {}×{}", video.format_label, video.width, video.height)
    } else {
        video.format_label.to_owned()
    };

    let drag_header = mouse_area(
        row![
            container(
                text(clip_badge)
                    .size(10.5)
                    .font(FONT_MONO)
                    .color(palette.accent_primary),
            )
            .padding([3, 8])
            .style(styles::badge_container(
                palette.accent_surface,
                palette.accent_primary,
                palette.accent_border,
                9999.0,
            )),
            text(title)
                .size(13.5)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary),
            space::horizontal(),
            text(res_badge)
                .size(11)
                .font(FONT_MONO)
                .color(palette.text_muted),
        ]
        .spacing(8)
        .width(Length::Fill)
        .align_y(Center),
    )
    .on_press(Message::StartDragQuickLook)
    .interaction(if is_dragging {
        iced::mouse::Interaction::Grabbing
    } else {
        iced::mouse::Interaction::Grab
    });

    let header_bar = row![
        drag_header,
        button(icon_minus().size(14).color(palette.text_primary))
            .padding([4, 6])
            .style(styles::ghost_button(palette, 8.0))
            .on_press(Message::MinimizeQuickLook),
        button(icon_x().size(14).color(palette.text_primary))
            .padding([4, 6])
            .style(styles::ghost_button(palette, 8.0))
            .on_press(Message::CloseQuickLook),
    ]
    .spacing(4)
    .align_y(Center);

    let stage: Element<'a, Message> = if let Some(handle) = &video.frame_handle {
        container(
            image(handle.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Contain),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Center)
        .align_y(Center)
        .style(move |_| {
            styles::panel_surface(iced::Color::from_rgb8(10, 12, 16), palette.border, 10.0)
        })
        .into()
    } else if video.loading {
        container(
            column![
                icon_film().size(34).color(palette.accent_primary),
                text(strings.video_loading)
                    .size(13)
                    .color(palette.text_secondary),
            ]
            .spacing(10)
            .align_x(Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Center)
        .align_y(Center)
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
        .into()
    } else if let Some(err) = &video.error {
        let hint = match err {
            fm_preview::VideoPreviewError::FfmpegNotFound => strings.video_ffmpeg_missing,
            _ => strings.video_external_hint,
        };
        container(
            column![
                icon_film().size(40).color(palette.accent_primary),
                text(hint)
                    .size(12.5)
                    .color(palette.text_secondary)
                    .align_x(Center),
                button(
                    row![
                        icon_external_link().size(13).color(palette.on_accent),
                        text(strings.pdf_open_external)
                            .size(12)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.on_accent),
                    ]
                    .spacing(6)
                    .align_y(Center),
                )
                .padding([7, 14])
                .style(styles::pill_primary_button(palette))
                .on_press(Message::QuickLookOpenExternal),
            ]
            .spacing(12)
            .align_x(Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(16)
        .align_x(Center)
        .align_y(Center)
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
        .into()
    } else {
        container(icon_film().size(36).color(palette.accent_primary))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Center)
            .align_y(Center)
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
            .into()
    };

    let has_multi = video.playlist.len() > 1;
    let can_prev = has_multi || video.position_secs > 3.0;
    let has_player = video.player.is_some();

    let mut prev_btn = button(icon_skip_back().size(15).color(if can_prev {
        palette.text_primary
    } else {
        palette.text_muted
    }))
    .padding([6, 8])
    .style(styles::ghost_button(palette, 8.0));
    if can_prev {
        prev_btn = prev_btn.on_press(Message::QuickLookVideoPrevClip);
    }

    let play_icon = if video.is_playing {
        icon_pause().size(16).color(palette.on_accent)
    } else {
        icon_play().size(16).color(palette.on_accent)
    };
    let mut play_btn = button(play_icon)
        .padding([7, 10])
        .style(styles::pill_primary_button(palette));
    if has_player {
        play_btn = play_btn.on_press(Message::QuickLookVideoTogglePlayPause);
    }

    let mut next_btn = button(icon_skip_forward().size(15).color(if has_multi {
        palette.text_primary
    } else {
        palette.text_muted
    }))
    .padding([6, 8])
    .style(styles::ghost_button(palette, 8.0));
    if has_multi {
        next_btn = next_btn.on_press(Message::QuickLookVideoNextClip);
    }

    let max_secs = video.duration_secs.max(1.0);
    let cur_secs = video.position_secs.clamp(0.0, max_secs);
    let elapsed_txt = fm_preview::format_audio_time(video.position_secs);
    let total_txt = if video.duration_secs > 0.0 {
        fm_preview::format_audio_time(video.duration_secs)
    } else {
        "--:--".to_owned()
    };

    let mute_icon = if video.is_muted {
        icon_volume_x().size(14).color(palette.text_muted)
    } else {
        icon_volume_2().size(14).color(palette.text_primary)
    };
    let mut mute_btn = button(mute_icon)
        .padding([6, 7])
        .style(styles::ghost_button(palette, 8.0));
    if has_player {
        mute_btn = mute_btn.on_press(Message::QuickLookVideoToggleMute);
    }

    let open_ext_btn = button(icon_external_link().size(13).color(palette.text_secondary))
        .padding([6, 7])
        .style(styles::ghost_button(palette, 8.0))
        .on_press(Message::QuickLookOpenExternal);

    let controls_bar = container(
        row![
            prev_btn,
            play_btn,
            next_btn,
            text(elapsed_txt)
                .size(11.5)
                .font(FONT_MONO)
                .color(palette.text_primary),
            slider(0.0..=max_secs, cur_secs, Message::QuickLookVideoSeek)
                .step(0.5_f32)
                .width(Length::Fill)
                .style(styles::themed_slider_style(palette)),
            text(total_txt)
                .size(11.5)
                .font(FONT_MONO)
                .color(palette.text_secondary),
            mute_btn,
            open_ext_btn,
        ]
        .spacing(7)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding([8, 12])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 12.0));

    let content = column![header_bar, stage, controls_bar]
        .spacing(10)
        .width(Length::Fill)
        .height(Length::Fill);

    floating_quicklook_frame(content, win_x, win_y, win_w, win_h, palette)
}

/// Pill compacta na barra inferior direita quando qualquer QuickLook está minimizado.
/// Para áudio/vídeo, inclui controles inline (`⏮`, `▶/⏸`, `⏭`) e cronômetro ao vivo.
pub fn quicklook_minimized_pill<'a>(
    app: &'a App,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    if let Some(audio) = &app.quicklook_audio {
        let name = truncate_label(&sanitize_single_line(audio.title.as_str()), 24);
        let time_str = format!(
            "{} / {}",
            fm_preview::format_audio_time(audio.position_secs),
            if audio.duration_secs > 0.0 {
                fm_preview::format_audio_time(audio.duration_secs)
            } else {
                "--:--".to_owned()
            }
        );
        let play_ic = if audio.is_playing {
            icon_pause().size(11).color(palette.accent_primary)
        } else {
            icon_play().size(11).color(palette.accent_primary)
        };
        let mut r = row![
            icon_music().size(12).color(palette.accent_primary),
            text(format!("{name} · {time_str}"))
                .size(11)
                .font(FONT_MONO)
                .color(palette.text_primary),
        ]
        .spacing(6)
        .align_y(Center);

        if audio.playlist.len() > 1 || audio.position_secs > 3.0 {
            r = r.push(
                button(icon_skip_back().size(11).color(palette.text_primary))
                    .padding([2, 4])
                    .style(styles::ghost_button(palette, 4.0))
                    .on_press(Message::QuickLookAudioPrevTrack),
            );
        }
        if audio.player.is_some() {
            r = r.push(
                button(play_ic)
                    .padding([2, 4])
                    .style(styles::ghost_button(palette, 4.0))
                    .on_press(Message::QuickLookAudioTogglePlayPause),
            );
        }
        if audio.current_index + 1 < audio.playlist.len() {
            r = r.push(
                button(icon_skip_forward().size(11).color(palette.text_primary))
                    .padding([2, 4])
                    .style(styles::ghost_button(palette, 4.0))
                    .on_press(Message::QuickLookAudioNextTrack),
            );
        }
        r = r
            .push(
                button(icon_maximize_2().size(11).color(palette.accent_primary))
                    .padding([2, 4])
                    .style(styles::ghost_button(palette, 4.0))
                    .on_press(Message::RestoreQuickLook),
            )
            .push(
                button(icon_x().size(11).color(palette.status_error))
                    .padding([2, 4])
                    .style(styles::ghost_button(palette, 4.0))
                    .on_press(Message::CloseQuickLook),
            );

        return container(r)
            .padding([2, 8])
            .style(move |_| {
                styles::panel_surface(palette.accent_surface, palette.accent_border, 6.0)
            })
            .into();
    }

    if let Some(video) = &app.quicklook_video {
        let name = truncate_label(&sanitize_single_line(video.title.as_str()), 22);
        let time_str = format!(
            "{} / {}",
            fm_preview::format_audio_time(video.position_secs),
            if video.duration_secs > 0.0 {
                fm_preview::format_audio_time(video.duration_secs)
            } else {
                "--:--".to_owned()
            }
        );
        let play_ic = if video.is_playing {
            icon_pause().size(11).color(palette.accent_primary)
        } else {
            icon_play().size(11).color(palette.accent_primary)
        };
        let mut r = row![
            icon_film().size(12).color(palette.accent_primary),
            text(format!("{name} · {time_str}"))
                .size(11)
                .font(FONT_MONO)
                .color(palette.text_primary),
        ]
        .spacing(6)
        .align_y(Center);

        if video.playlist.len() > 1 || video.position_secs > 3.0 {
            r = r.push(
                button(icon_skip_back().size(11).color(palette.text_primary))
                    .padding([2, 4])
                    .style(styles::ghost_button(palette, 4.0))
                    .on_press(Message::QuickLookVideoPrevClip),
            );
        }
        if video.player.is_some() {
            r = r.push(
                button(play_ic)
                    .padding([2, 4])
                    .style(styles::ghost_button(palette, 4.0))
                    .on_press(Message::QuickLookVideoTogglePlayPause),
            );
        }
        if video.playlist.len() > 1 {
            r = r.push(
                button(icon_skip_forward().size(11).color(palette.text_primary))
                    .padding([2, 4])
                    .style(styles::ghost_button(palette, 4.0))
                    .on_press(Message::QuickLookVideoNextClip),
            );
        }
        r = r
            .push(
                button(icon_maximize_2().size(11).color(palette.accent_primary))
                    .padding([2, 4])
                    .style(styles::ghost_button(palette, 4.0))
                    .on_press(Message::RestoreQuickLook),
            )
            .push(
                button(icon_x().size(11).color(palette.status_error))
                    .padding([2, 4])
                    .style(styles::ghost_button(palette, 4.0))
                    .on_press(Message::CloseQuickLook),
            );

        return container(r)
            .padding([2, 8])
            .style(move |_| {
                styles::panel_surface(palette.accent_surface, palette.accent_border, 6.0)
            })
            .into();
    }

    let (icon_el, label, highlight): (Element<'a, Message>, String, bool) =
        if let Some(txt) = &app.quicklook_text {
            let clean = truncate_label(&sanitize_single_line(txt.title.as_str()), 24);
            let lbl = if txt.dirty {
                format!("• {clean}")
            } else {
                clean
            };
            (
                icon_file_text()
                    .size(12)
                    .color(if txt.dirty {
                        palette.accent_primary
                    } else {
                        palette.text_secondary
                    })
                    .into(),
                lbl,
                txt.dirty,
            )
        } else if let Some(img) = &app.quicklook_image_view {
            let clean = truncate_label(&sanitize_single_line(img.title.as_str()), 22);
            let lbl = if img.playlist.len() > 1 {
                format!("{clean} ({}/{})", img.current_index + 1, img.playlist.len())
            } else {
                clean
            };
            (
                icon_image().size(12).color(palette.accent_primary).into(),
                lbl,
                false,
            )
        } else if let Some(pdf) = &app.quicklook_pdf {
            let name = pdf
                .path
                .file_name()
                .map(|n| truncate_label(&sanitize_single_line(&n.to_string_lossy()), 20))
                .unwrap_or_else(|| "PDF".to_owned());
            let lbl = if pdf.total_pages > 1 {
                format!("{name} ({}/{})", pdf.current_page + 1, pdf.total_pages)
            } else {
                name
            };
            (
                icon_file_text()
                    .size(12)
                    .color(palette.accent_primary)
                    .into(),
                lbl,
                false,
            )
        } else {
            (
                icon_file_text()
                    .size(12)
                    .color(palette.text_secondary)
                    .into(),
                strings.quicklook_title.to_owned(),
                false,
            )
        };

    container(
        row![
            icon_el,
            text(label).size(11).font(FONT_MONO).color(if highlight {
                palette.accent_primary
            } else {
                palette.text_primary
            }),
            button(
                row![
                    icon_maximize_2().size(11).color(palette.accent_primary),
                    text(strings.quicklook_restore)
                        .size(11)
                        .font(FONT_UI)
                        .color(palette.accent_primary),
                ]
                .spacing(4)
                .align_y(Center),
            )
            .padding([2, 6])
            .style(styles::ghost_button(palette, 4.0))
            .on_press(Message::RestoreQuickLook),
            button(icon_x().size(11).color(palette.status_error))
                .padding([2, 4])
                .style(styles::ghost_button(palette, 4.0))
                .on_press(Message::CloseQuickLook),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .padding([2, 8])
    .style(move |_| {
        if highlight {
            styles::panel_surface(palette.accent_surface, palette.accent_border, 6.0)
        } else {
            styles::panel_surface(palette.surface_low, palette.border, 6.0)
        }
    })
    .into()
}

fn truncate_label(raw: &str, max_chars: usize) -> String {
    let count = raw.chars().count();
    if count <= max_chars {
        raw.to_owned()
    } else {
        let mut s: String = raw.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SearchOption<T: Copy + PartialEq> {
    value: T,
    label: &'static str,
}

impl<T: Copy + PartialEq> std::fmt::Display for SearchOption<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label)
    }
}

fn toggle_chip<'a>(
    label: &'a str,
    active: bool,
    msg: Message,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let fg = if active {
        palette.accent_primary
    } else {
        palette.text_muted
    };
    let bg = if active {
        palette.accent_surface
    } else {
        palette.surface_lowest
    };
    let border = if active {
        palette.accent_border
    } else {
        palette.border_strong
    };

    button(text(label).size(11).font(FONT_MONO_BOLD).color(fg))
        .padding([4, 8])
        .style(move |_, _| iced::widget::button::Style {
            background: Some(iced::Background::Color(bg)),
            border: iced::Border {
                color: border,
                width: 1.0,
                radius: 6.0.into(),
            },
            text_color: fg,
            ..Default::default()
        })
        .on_press(msg)
        .into()
}

struct ProgressRingProgram {
    phase: f32,
    track_color: iced::Color,
    arc_color: iced::Color,
}

impl canvas::Program<Message> for ProgressRingProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let radius = (bounds.width.min(bounds.height) / 2.0 - 3.0).max(4.0);

        let track = Path::circle(center, radius);
        frame.stroke(
            &track,
            Stroke::default()
                .with_color(self.track_color)
                .with_width(3.0),
        );

        let arc = Path::new(|b| {
            b.arc(canvas::path::Arc {
                center,
                radius,
                start_angle: Radians(self.phase),
                end_angle: Radians(self.phase + std::f32::consts::PI * 1.25),
            });
        });
        frame.stroke(
            &arc,
            Stroke::default()
                .with_color(self.arc_color)
                .with_width(3.0)
                .with_line_cap(stroke::LineCap::Round),
        );

        vec![frame.into_geometry()]
    }
}

pub fn deep_search_modal<'a>(
    app: &'a App,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let query_row = container(
        row![
            icon_search().size(15).color(palette.accent_primary),
            text(strings.search_name_label)
                .size(11)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_muted)
                .width(Length::Fixed(116.0)),
            wrap_text_input_context_menu(
                text_input(strings.search_placeholder, &app.deep_search_query)
                    .id(deep_search_input_id())
                    .on_input(Message::DeepSearchQueryChanged)
                    .size(13)
                    .padding([6, 8])
                    .style(styles::search_input_style(palette))
                    .into(),
                app.main_window_id,
                TextInputTarget::DeepSearchInput,
                app.deep_search_query.clone(),
            ),
            toggle_chip(
                ".*",
                app.deep_search_name_regex,
                Message::DeepSearchToggleNameRegex,
                palette,
            ),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .padding([4, 12])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.accent_border, 10.0));

    let content_row = container(
        row![
            icon_file_text().size(15).color(palette.accent_primary),
            text(strings.search_containing_label)
                .size(11)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.accent_primary)
                .width(Length::Fixed(116.0)),
            wrap_text_input_context_menu(
                text_input(
                    strings.search_containing_placeholder,
                    &app.deep_search_content_query,
                )
                .id(deep_search_content_input_id())
                .on_input(Message::DeepSearchContentQueryChanged)
                .size(13)
                .padding([6, 8])
                .style(styles::search_input_style(palette))
                .into(),
                app.main_window_id,
                TextInputTarget::DeepSearchContentInput,
                app.deep_search_content_query.clone(),
            ),
            toggle_chip(
                "Aa",
                app.deep_search_content_case_sensitive,
                Message::DeepSearchToggleContentCase,
                palette,
            ),
            toggle_chip(
                ".*",
                app.deep_search_content_regex,
                Message::DeepSearchToggleContentRegex,
                palette,
            ),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .padding([4, 12])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border_strong, 10.0));

    let size_options = vec![
        SearchOption {
            value: SizeFilter::Any,
            label: strings.search_any,
        },
        SearchOption {
            value: SizeFilter::Gt(1024 * 1024),
            label: "> 1 MB",
        },
        SearchOption {
            value: SizeFilter::Gt(10 * 1024 * 1024),
            label: "> 10 MB",
        },
        SearchOption {
            value: SizeFilter::Lt(100 * 1024),
            label: "< 100 KB",
        },
    ];
    let selected_size = size_options
        .iter()
        .find(|o| o.value == app.deep_search_size_filter)
        .copied();

    let date_options = vec![
        SearchOption {
            value: DateFilter::Any,
            label: strings.search_any,
        },
        SearchOption {
            value: DateFilter::Today,
            label: strings.search_today,
        },
        SearchOption {
            value: DateFilter::Last7Days,
            label: strings.search_last_7d,
        },
        SearchOption {
            value: DateFilter::Last30Days,
            label: strings.search_last_30d,
        },
    ];
    let selected_date = date_options
        .iter()
        .find(|o| o.value == app.deep_search_date_filter)
        .copied();

    let type_options = vec![
        SearchOption {
            value: FileTypeFilter::Any,
            label: strings.search_any,
        },
        SearchOption {
            value: FileTypeFilter::Code,
            label: strings.search_type_code,
        },
        SearchOption {
            value: FileTypeFilter::Documents,
            label: strings.search_type_docs,
        },
        SearchOption {
            value: FileTypeFilter::Images,
            label: strings.search_type_images,
        },
        SearchOption {
            value: FileTypeFilter::Audio,
            label: strings.search_type_audio,
        },
        SearchOption {
            value: FileTypeFilter::Video,
            label: strings.search_type_video,
        },
        SearchOption {
            value: FileTypeFilter::Archives,
            label: strings.search_type_archives,
        },
    ];
    let selected_type = type_options
        .iter()
        .find(|o| o.value == app.deep_search_type_filter)
        .copied();

    let filters_row = row![
        text(strings.search_size_label)
            .size(11)
            .color(palette.text_muted),
        pick_list(size_options, selected_size, |opt| {
            Message::DeepSearchSetSizeFilter(opt.value)
        })
        .text_size(11)
        .padding([4, 8])
        .style(styles::pick_list_style(palette)),
        text(strings.search_date_label)
            .size(11)
            .color(palette.text_muted),
        pick_list(date_options, selected_date, |opt| {
            Message::DeepSearchSetDateFilter(opt.value)
        })
        .text_size(11)
        .padding([4, 8])
        .style(styles::pick_list_style(palette)),
        text(strings.search_type_label)
            .size(11)
            .color(palette.text_muted),
        pick_list(type_options, selected_type, |opt| {
            Message::DeepSearchSetTypeFilter(opt.value)
        })
        .text_size(11)
        .padding([4, 8])
        .style(styles::pick_list_style(palette)),
        space::horizontal(),
        toggle_chip(
            strings.search_hidden_label,
            app.deep_search_include_hidden,
            Message::DeepSearchToggleIncludeHidden,
            palette,
        ),
    ]
    .spacing(8)
    .align_y(Center);

    let results_body: Element<'a, Message> = if app.deep_search_loading {
        container(
            column![
                text(strings.searching)
                    .size(12)
                    .font(FONT_MONO)
                    .color(palette.text_secondary),
                canvas::Canvas::new(ProgressRingProgram {
                    phase: app.deep_search_spinner_phase,
                    track_color: palette.border_strong,
                    arc_color: palette.accent_primary,
                })
                .width(Length::Fixed(32.0))
                .height(Length::Fixed(32.0)),
            ]
            .spacing(12)
            .align_x(Center),
        )
        .width(Length::Fill)
        .height(Length::Fixed(300.0))
        .align_x(Center)
        .align_y(Center)
        .into()
    } else if app.deep_search_results.is_empty() {
        container(
            text(strings.deep_search_empty)
                .size(12)
                .font(FONT_UI)
                .color(palette.text_muted),
        )
        .width(Length::Fill)
        .height(Length::Fixed(300.0))
        .align_x(Center)
        .align_y(Center)
        .into()
    } else {
        let mut list = column![]
            .spacing(4)
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 12.0,
                bottom: 0.0,
                left: 0.0,
            });
        for hit in &app.deep_search_results {
            let icon = if hit.is_dir {
                icon_folder().size(15).color(palette.accent_primary)
            } else {
                icon_file_text().size(15).color(palette.text_secondary)
            };
            let size_label = if hit.is_dir {
                String::new()
            } else {
                hit.size_bytes
                    .map(format_bytes)
                    .unwrap_or_default()
                    .to_string()
            };
            let hit_header = row![
                icon,
                container(
                    column![
                        text(sanitize_single_line(hit.name.as_str()))
                            .size(13)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_primary)
                            .wrapping(text::Wrapping::None),
                        text(sanitize_single_line(hit.relative_path.as_str()))
                            .size(11)
                            .font(FONT_MONO)
                            .color(palette.text_muted)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(1),
                )
                .width(Length::Fill)
                .clip(true),
                text(size_label)
                    .size(10)
                    .font(FONT_MONO)
                    .color(palette.text_secondary)
                    .wrapping(text::Wrapping::None),
                text(format!("#{}", hit.score))
                    .size(10)
                    .font(FONT_MONO)
                    .color(palette.accent_primary)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(10)
            .align_y(Center);

            let mut hit_col = column![hit_header].spacing(4);
            if !hit.content_matches.is_empty() {
                let mut snippets_col = column![].spacing(2).padding(Padding {
                    top: 2.0,
                    right: 0.0,
                    bottom: 0.0,
                    left: 25.0,
                });
                for snippet in &hit.content_matches {
                    snippets_col = snippets_col.push(
                        row![
                            text(format!("L{}", snippet.line_number))
                                .size(11)
                                .font(FONT_MONO_BOLD)
                                .color(palette.accent_primary)
                                .width(Length::Fixed(42.0)),
                            text(sanitize_single_line(snippet.line_text.as_str()))
                                .size(11)
                                .font(FONT_MONO)
                                .color(palette.text_secondary)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(6)
                        .align_y(Center),
                    );
                }
                hit_col = hit_col.push(snippets_col);
            }

            list = list.push(
                button(hit_col)
                    .width(Length::Fill)
                    .padding([8, 10])
                    .style(styles::ghost_button(palette, 8.0))
                    .on_press(Message::OpenSearchHit(hit.path.clone())),
            );
        }
        scrollable(list).height(Length::Fixed(320.0)).into()
    };

    let root_path_display = app
        .deep_search_root_override
        .as_ref()
        .map(|p| sanitize_single_line(&p.to_string_lossy()))
        .or_else(|| {
            app.current_tab()
                .map(|t| sanitize_single_line(&t.current_path.to_string_lossy()))
        })
        .unwrap_or_default();

    let status_bar = row![
        text(format!("{} resultados", app.deep_search_results.len()))
            .size(11)
            .font(FONT_MONO)
            .color(palette.text_muted),
        space::horizontal(),
        text(strings.search_streaming_hint)
            .size(11)
            .color(palette.status_success),
    ]
    .align_y(Center);

    let card = container(
        column![
            row![
                column![
                    text(strings.deep_search_title)
                        .size(14)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    text(root_path_display)
                        .size(11)
                        .font(FONT_MONO)
                        .color(palette.text_muted)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(2),
                space::horizontal(),
                button(text(strings.arch_minimize).size(12))
                    .padding([4, 10])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::MinimizeDeepSearch),
                button(
                    row![icon_x().size(14), text(strings.close).size(12)]
                        .spacing(4)
                        .align_y(Center),
                )
                .padding([4, 10])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::CloseDeepSearch),
            ]
            .spacing(8)
            .align_y(Center),
            query_row,
            content_row,
            filters_row,
            status_bar,
            results_body,
        ]
        .spacing(10)
        .width(Length::Fixed(720.0)),
    )
    .padding(20)
    .style(styles::modal_card(palette));

    modal_overlay_backdrop(card)
}

pub fn command_palette_modal<'a>(
    app: &'a App,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let filtered = crate::command_palette::filter_commands(
        crate::command_palette::build_catalog(app, strings),
        &app.command_palette_query,
        &app.command_palette_recent,
    );
    let selected_idx = if filtered.is_empty() {
        0
    } else {
        app.command_palette_selected.min(filtered.len() - 1)
    };

    let query_row = container(
        row![
            text(">_")
                .size(13)
                .font(FONT_MONO_BOLD)
                .color(palette.accent_primary),
            wrap_text_input_context_menu(
                text_input(strings.cmd_palette_placeholder, &app.command_palette_query)
                    .id(command_palette_input_id())
                    .on_input(Message::CommandPaletteQueryChanged)
                    .on_submit(Message::CommandPaletteExecuteSelected)
                    .size(13)
                    .padding([6, 8])
                    .style(styles::search_input_style(palette))
                    .into(),
                app.main_window_id,
                TextInputTarget::CommandPaletteInput,
                app.command_palette_query.clone(),
            ),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .padding([4, 12])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.accent_border, 10.0));

    let body: Element<'a, Message> = if filtered.is_empty() {
        container(
            text(strings.cmd_palette_empty)
                .size(12)
                .font(FONT_UI)
                .color(palette.text_muted),
        )
        .width(Length::Fill)
        .height(Length::Fixed(260.0))
        .align_x(Center)
        .align_y(Center)
        .into()
    } else {
        let mut list = column![].spacing(4).width(Length::Fill).padding(Padding {
            top: 0.0,
            right: 10.0,
            bottom: 0.0,
            left: 0.0,
        });

        for (idx, entry) in filtered.into_iter().take(50).enumerate() {
            let is_selected = idx == selected_idx;
            let title_color = if !entry.enabled {
                palette.text_muted
            } else if is_selected {
                palette.accent_primary
            } else {
                palette.text_primary
            };

            let cat_badge = container(text(entry.category).size(10).font(FONT_MONO_BOLD).color(
                if is_selected {
                    palette.accent_primary
                } else {
                    palette.text_secondary
                },
            ))
            .padding([2, 7])
            .style(move |_| {
                styles::panel_surface(
                    if is_selected {
                        palette.accent_surface
                    } else {
                        palette.surface_high
                    },
                    if is_selected {
                        palette.accent_border
                    } else {
                        palette.border
                    },
                    5.0,
                )
            });

            let mut row_content = row![
                cat_badge,
                text(entry.title)
                    .size(13)
                    .font(if is_selected {
                        FONT_UI_SEMIBOLD
                    } else {
                        FONT_UI
                    })
                    .color(title_color)
                    .width(Length::Fill),
            ]
            .spacing(10)
            .align_y(Center);

            if !entry.shortcut.is_empty() {
                row_content = row_content.push(
                    container(
                        text(entry.shortcut)
                            .size(10)
                            .font(FONT_MONO)
                            .color(palette.text_muted),
                    )
                    .padding([2, 6])
                    .style(move |_| {
                        styles::panel_surface(palette.surface_low, palette.border_strong, 5.0)
                    }),
                );
            }

            let btn = button(row_content)
                .width(Length::Fill)
                .padding([8, 10])
                .style(move |theme, status| {
                    if is_selected {
                        iced::widget::button::Style {
                            background: Some(iced::Background::Color(palette.accent_surface)),
                            border: iced::Border {
                                color: palette.accent_border,
                                width: 1.0,
                                radius: 8.0.into(),
                            },
                            text_color: title_color,
                            ..Default::default()
                        }
                    } else {
                        styles::ghost_button(palette, 8.0)(theme, status)
                    }
                });

            let btn = if entry.enabled {
                btn.on_press(Message::CommandPaletteExecute(entry.id))
            } else {
                btn
            };

            list = list.push(btn);
        }

        scrollable(list).height(Length::Fixed(320.0)).into()
    };

    let card = container(
        column![
            row![
                text(strings.cmd_palette_title)
                    .size(14)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                space::horizontal(),
                container(
                    text("Ctrl+Shift+P")
                        .size(10)
                        .font(FONT_MONO)
                        .color(palette.text_muted),
                )
                .padding([3, 7])
                .style(move |_| {
                    styles::panel_surface(palette.surface_low, palette.border_strong, 5.0)
                }),
                button(
                    row![icon_x().size(14), text(strings.close).size(12)]
                        .spacing(4)
                        .align_y(Center),
                )
                .padding([4, 10])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::CloseCommandPalette),
            ]
            .spacing(8)
            .align_y(Center),
            query_row,
            body,
            row![
                text(strings.cmd_palette_hint)
                    .size(11)
                    .font(FONT_MONO)
                    .color(palette.text_muted),
            ]
            .align_y(Center),
        ]
        .spacing(10)
        .width(Length::Fixed(620.0)),
    )
    .padding(18)
    .style(styles::modal_card(palette));

    modal_overlay_backdrop(card)
}

pub fn quick_jump_modal<'a>(
    app: &'a App,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let selected_idx = if app.quick_jump_items.is_empty() {
        0
    } else {
        app.quick_jump_selected.min(app.quick_jump_items.len() - 1)
    };

    let query_row = container(
        row![
            icon_folder().size(15).color(palette.accent_primary),
            wrap_text_input_context_menu(
                text_input(strings.quick_jump_placeholder, &app.quick_jump_query)
                    .id(quick_jump_input_id())
                    .on_input(Message::QuickJumpQueryChanged)
                    .on_submit(Message::QuickJumpOpenSelected { new_tab: false })
                    .size(13)
                    .padding([6, 8])
                    .style(styles::search_input_style(palette))
                    .into(),
                app.main_window_id,
                TextInputTarget::QuickJumpInput,
                app.quick_jump_query.clone(),
            ),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .padding([4, 12])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.accent_border, 10.0));

    let body: Element<'a, Message> = if app.quick_jump_items.is_empty() {
        container(
            text(strings.quick_jump_empty)
                .size(12)
                .font(FONT_UI)
                .color(palette.text_muted),
        )
        .width(Length::Fill)
        .height(Length::Fixed(260.0))
        .align_x(Center)
        .align_y(Center)
        .into()
    } else {
        let mut list = column![].spacing(4).width(Length::Fill).padding(Padding {
            top: 0.0,
            right: 10.0,
            bottom: 0.0,
            left: 0.0,
        });

        for (idx, item) in app.quick_jump_items.iter().enumerate() {
            let is_selected = idx == selected_idx;
            let title_color = if is_selected {
                palette.accent_primary
            } else {
                palette.text_primary
            };

            let src_badge = container(
                text(item.source.label(strings))
                    .size(10)
                    .font(FONT_MONO_BOLD)
                    .color(if is_selected {
                        palette.accent_primary
                    } else {
                        palette.text_secondary
                    }),
            )
            .padding([2, 7])
            .style(move |_| {
                styles::panel_surface(
                    if is_selected {
                        palette.accent_surface
                    } else {
                        palette.surface_high
                    },
                    if is_selected {
                        palette.accent_border
                    } else {
                        palette.border
                    },
                    5.0,
                )
            });

            let main_btn = button(
                row![
                    icon_folder().size(15).color(if is_selected {
                        palette.accent_primary
                    } else {
                        palette.text_secondary
                    }),
                    container(
                        column![
                            text(sanitize_single_line(item.name.as_str()))
                                .size(13)
                                .font(if is_selected {
                                    FONT_UI_SEMIBOLD
                                } else {
                                    FONT_UI
                                })
                                .color(title_color)
                                .wrapping(text::Wrapping::None),
                            text(sanitize_single_line(item.display_path.as_str()))
                                .size(11)
                                .font(FONT_MONO)
                                .color(palette.text_muted)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(1),
                    )
                    .width(Length::Fill)
                    .clip(true),
                    src_badge,
                ]
                .spacing(10)
                .align_y(Center),
            )
            .width(Length::Fill)
            .padding([8, 10])
            .style(move |theme, status| {
                if is_selected {
                    iced::widget::button::Style {
                        background: Some(iced::Background::Color(palette.accent_surface)),
                        border: iced::Border {
                            color: palette.accent_border,
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        text_color: title_color,
                        ..Default::default()
                    }
                } else {
                    styles::ghost_button(palette, 8.0)(theme, status)
                }
            })
            .on_press(Message::QuickJumpOpenPath {
                path: item.path.clone(),
                new_tab: false,
            });

            let new_tab_btn = button(
                text(strings.quick_jump_new_tab)
                    .size(10)
                    .font(FONT_MONO)
                    .color(palette.text_secondary),
            )
            .padding([6, 8])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::QuickJumpOpenPath {
                path: item.path.clone(),
                new_tab: true,
            });

            list = list.push(row![main_btn, new_tab_btn].spacing(6).align_y(Center));
        }

        scrollable(list).height(Length::Fixed(320.0)).into()
    };

    let card = container(
        column![
            row![
                text(strings.quick_jump_title)
                    .size(14)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                space::horizontal(),
                container(
                    text("Ctrl+P")
                        .size(10)
                        .font(FONT_MONO)
                        .color(palette.text_muted),
                )
                .padding([3, 7])
                .style(move |_| {
                    styles::panel_surface(palette.surface_low, palette.border_strong, 5.0)
                }),
                button(
                    row![icon_x().size(14), text(strings.close).size(12)]
                        .spacing(4)
                        .align_y(Center),
                )
                .padding([4, 10])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::CloseQuickJump),
            ]
            .spacing(8)
            .align_y(Center),
            query_row,
            body,
            row![
                text(strings.quick_jump_hint)
                    .size(11)
                    .font(FONT_MONO)
                    .color(palette.text_muted),
            ]
            .align_y(Center),
        ]
        .spacing(10)
        .width(Length::Fixed(640.0)),
    )
    .padding(18)
    .style(styles::modal_card(palette));

    modal_overlay_backdrop(card)
}

pub fn deep_search_minimized_pill<'a>(
    app: &'a App,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let label = if app.deep_search_loading {
        strings.searching.to_owned()
    } else {
        format!(
            "{} ({})",
            strings.deep_search_title,
            app.deep_search_results.len()
        )
    };

    button(
        row![
            icon_search().size(13).color(palette.accent_primary),
            text(label)
                .size(11)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .padding([4, 10])
    .style(styles::pill_secondary_button(palette))
    .on_press(Message::RestoreDeepSearch)
    .into()
}
