use chrono::{DateTime, Local};
use fm_core::{Strings, format_bytes};
use fm_telegram::{
    CloudEntry, QrLoginPayload, TelegramSection, TelegramSizeFilter, TelegramSortField,
    TelegramSyncStatus, TelegramTimeFilter, TelegramTypeFilter, classify_entry_type,
};
use fm_theme::{FONT_MONO, FONT_UI, FONT_UI_BOLD, FONT_UI_SEMIBOLD, ThemePalette, styles};
use iced::Alignment::Center;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay};
use iced::widget::canvas::{self, Frame, Geometry, Path};
use iced::widget::{
    Space, button, column, container, image, mouse_area, responsive, row, scrollable, space, text,
    text_input, tooltip,
};
use iced::{
    Background, Border, Color, ContentFit, Element, Event, Length, Padding, Point, Rectangle,
    Shadow, Size, Vector, keyboard, mouse,
};
use lucide_icons::iced::{
    icon_archive, icon_arrow_up_down, icon_calendar, icon_check, icon_chevron_right,
    icon_clipboard_paste, icon_clock, icon_cloud, icon_copy, icon_download, icon_external_link,
    icon_file, icon_file_text, icon_folder, icon_folder_plus, icon_hard_drive, icon_image,
    icon_info, icon_key_round, icon_layout_grid, icon_list, icon_lock, icon_lock_open,
    icon_log_out, icon_music, icon_pencil, icon_play, icon_plus, icon_qr_code, icon_refresh_cw,
    icon_rotate_ccw, icon_scissors, icon_search, icon_send, icon_shield, icon_shield_check,
    icon_smartphone, icon_star, icon_trash_2, icon_upload, icon_video, icon_x,
};

use crate::app::{App, Message};
use crate::telegram_drive::{
    PhoneLoginStep, TG_GRID_CARD_H, TG_GRID_CARD_W, TG_GRID_COL_GAP, TG_GRID_ROW_GAP,
    TG_LIST_HEADER_H, TG_LIST_ROW_GAP, TG_LIST_ROW_H, TelegramClipboardMode, TelegramDriveMsg,
    TelegramDriveState, TelegramInlineDialog, TelegramLoginMethod, TelegramPhase,
};
use crate::views::{sanitize_single_line, with_tooltip};

/// Renderiza a aba completa do Vagnarok Telegram Drive (`telegram://...`).
pub fn view<'a>(app: &'a App, palette: ThemePalette, strings: Strings) -> Element<'a, Message> {
    let state = &app.telegram_drive;
    let is_split = app.split_view.is_some();

    let body: Element<'a, Message> = match state.phase {
        TelegramPhase::Uninitialized | TelegramPhase::Bootstrapping => {
            loading_view(palette, strings)
        }
        TelegramPhase::NeedsCredentials | TelegramPhase::NeedsLogin => {
            auth_view(state, palette, strings)
        }
        TelegramPhase::Ready => ready_drive_view(app, is_split, palette, strings),
    };

    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(styles::canvas_container(palette))
        .into()
}

fn loading_view<'a>(palette: ThemePalette, strings: Strings) -> Element<'a, Message> {
    let card = container(
        column![
            icon_cloud().size(38).color(palette.accent_primary),
            text(strings.tg_drive_title)
                .size(18)
                .font(FONT_UI_BOLD)
                .color(palette.text_primary),
            text(strings.loading).size(13).color(palette.text_muted),
        ]
        .spacing(10)
        .align_x(Center),
    )
    .padding(32)
    .style(card_container_style(palette, 16.0));

    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Center)
        .align_y(Center)
        .into()
}

/// Tela de autenticação unificada no estilo TeleDrive:
/// abre direto no card com alternador `Telefone | Código QR`, priorizando Login Rápido com QR.
fn auth_view<'a>(
    state: &'a TelegramDriveState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let needs_creds = state.phase == TelegramPhase::NeedsCredentials;
    let qr_active = state.login_method == TelegramLoginMethod::QrCode;

    // Cabeçalho da marca acima do card (como no conceito TeleDrive enviado)
    let brand_header = row![
        container(icon_cloud().size(20).color(palette.on_accent))
            .width(Length::Fixed(34.0))
            .height(Length::Fixed(34.0))
            .align_x(Center)
            .align_y(Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(palette.accent_primary)),
                border: Border {
                    radius: 10.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        text("Vagnarok Drive")
            .size(22)
            .font(FONT_UI_BOLD)
            .color(palette.text_primary),
    ]
    .spacing(10)
    .align_y(Center);

    // Alternador segmentado estilo pill: [ Telefone | Código QR ]
    let segmented_switcher = container(
        row![
            button(
                row![
                    icon_smartphone().size(14).color(if !qr_active {
                        palette.text_primary
                    } else {
                        palette.text_muted
                    }),
                    text(strings.tg_login_phone_tab)
                        .size(13)
                        .font(if !qr_active {
                            FONT_UI_SEMIBOLD
                        } else {
                            FONT_UI
                        })
                        .color(if !qr_active {
                            palette.text_primary
                        } else {
                            palette.text_muted
                        }),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .width(Length::FillPortion(1))
            .padding([8, 12])
            .style(segmented_tab_style(palette, !qr_active))
            .on_press(Message::Telegram(TelegramDriveMsg::SelectLoginMethod(
                TelegramLoginMethod::Phone,
            ))),
            button(
                row![
                    icon_qr_code().size(14).color(if qr_active {
                        palette.text_primary
                    } else {
                        palette.text_muted
                    }),
                    text(strings.tg_login_qr_tab)
                        .size(13)
                        .font(if qr_active { FONT_UI_SEMIBOLD } else { FONT_UI })
                        .color(if qr_active {
                            palette.text_primary
                        } else {
                            palette.text_muted
                        }),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .width(Length::FillPortion(1))
            .padding([8, 12])
            .style(segmented_tab_style(palette, qr_active))
            .on_press(Message::Telegram(TelegramDriveMsg::SelectLoginMethod(
                TelegramLoginMethod::QrCode,
            ))),
        ]
        .spacing(4)
        .align_y(Center),
    )
    .padding(4)
    .width(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(palette.surface_low)),
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    });

    let mut card_col = column![segmented_switcher]
        .spacing(16)
        .align_x(Center)
        .width(Length::Fill);

    if let PhoneLoginStep::Password { hint } = &state.phone_step {
        let hint_text = hint
            .as_deref()
            .filter(|h| !h.trim().is_empty())
            .map(|h| format!("Dica 2FA: {h}"));
        let pw_input = text_input(strings.tg_login_2fa_placeholder, &state.password_input)
            .on_input(|v| Message::Telegram(TelegramDriveMsg::PasswordChanged(v)))
            .on_submit(Message::Telegram(TelegramDriveMsg::SubmitPassword))
            .secure(true)
            .padding([11, 14])
            .size(13)
            .style(styles::search_input_style(palette));
        let submit = button(
            container(
                text(strings.tg_login_verify)
                    .size(14)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.on_accent),
            )
            .width(Length::Fill)
            .align_x(Center),
        )
        .width(Length::Fill)
        .padding([11, 16])
        .style(styles::pill_primary_button(palette))
        .on_press_maybe(
            (!state.auth_busy).then_some(Message::Telegram(TelegramDriveMsg::SubmitPassword)),
        );

        let mut pw_col = column![
            text("Verificação em duas etapas")
                .size(19)
                .font(FONT_UI_BOLD)
                .color(palette.text_primary),
            pw_input,
        ]
        .spacing(10)
        .align_x(Center)
        .width(Length::Fill);
        if let Some(h) = hint_text {
            pw_col = pw_col.push(text(h).size(12).color(palette.text_muted));
        }
        pw_col = pw_col.push(submit);
        card_col = card_col.push(pw_col);
    } else if qr_active {
        card_col = card_col.push(
            column![
                text("Login Rápido com QR")
                    .size(20)
                    .font(FONT_UI_BOLD)
                    .color(palette.text_primary),
                text("Escaneie com seu celular ou abra o aplicativo do Telegram")
                    .size(12)
                    .color(palette.text_secondary),
            ]
            .spacing(4)
            .align_x(Center),
        );

        if needs_creds {
            let notice = container(
                column![
                    row![
                        icon_info().size(15).color(palette.accent_primary),
                        text("Conexão MTProto requer o API ID/Hash do app (1x)")
                            .size(12)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_primary),
                    ]
                    .spacing(6)
                    .align_y(Center),
                    text(
                        "O protocolo do Telegram exige um API ID e API Hash (ou variáveis VAGNAROK_TELEGRAM_API_ID / VAGNAROK_TELEGRAM_API_HASH no build) para gerar o QR Code. Informe abaixo uma única vez para ativar o login instantâneo por QR."
                    )
                    .size(11)
                    .color(palette.text_secondary),
                ]
                .spacing(6),
            )
            .padding(12)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(palette.accent_surface)),
                border: Border {
                    color: palette.accent_border,
                    width: 1.0,
                    radius: 12.0.into(),
                },
                ..Default::default()
            });
            card_col = card_col.push(notice);
        } else {
            let qr_widget: Element<'a, Message> = if let Some(payload) = &state.qr_payload {
                let canvas_el: Element<'a, Message> = canvas::Canvas::new(QrCanvas {
                    payload: payload.clone(),
                })
                .width(Length::Fixed(210.0))
                .height(Length::Fixed(210.0))
                .into();
                container(canvas_el)
                    .padding(14)
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::WHITE)),
                        border: Border {
                            color: Color::from_rgb8(0xE2, 0xE8, 0xF0),
                            width: 1.0,
                            radius: 16.0.into(),
                        },
                        shadow: Shadow {
                            color: Color::from_rgba(0.0, 0.0, 0.0, 0.06),
                            offset: Vector::new(0.0, 4.0),
                            blur_radius: 14.0,
                        },
                        ..Default::default()
                    })
                    .into()
            } else {
                container(
                    column![
                        icon_qr_code().size(32).color(palette.text_muted),
                        text(strings.loading).size(12).color(palette.text_muted),
                    ]
                    .spacing(8)
                    .align_x(Center),
                )
                .width(Length::Fixed(238.0))
                .height(Length::Fixed(238.0))
                .align_x(Center)
                .align_y(Center)
                .style(card_container_style(palette, 16.0))
                .into()
            };

            let open_tg_app_btn = button(
                container(
                    row![
                        icon_send().size(15).color(palette.on_accent),
                        text("Entrar com o aplicativo Telegram")
                            .size(13)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.on_accent),
                        icon_external_link().size(13).color(palette.on_accent),
                    ]
                    .spacing(8)
                    .align_y(Center),
                )
                .width(Length::Fill)
                .align_x(Center),
            )
            .width(Length::Fill)
            .padding([11, 16])
            .style(styles::pill_primary_button(palette))
            .on_press_maybe(
                state
                    .qr_payload
                    .is_some()
                    .then_some(Message::Telegram(TelegramDriveMsg::OpenTelegramDeepLink)),
            );

            let copy_label = if state.qr_link_copied {
                "Link de login copiado!"
            } else {
                "Copiar link de login"
            };
            let copy_link_btn = button(
                row![
                    icon_copy().size(13).color(palette.text_muted),
                    text(copy_label).size(12).color(palette.text_muted),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([5, 10])
            .style(styles::ghost_button(palette, 8.0))
            .on_press_maybe(
                state
                    .qr_payload
                    .is_some()
                    .then_some(Message::Telegram(TelegramDriveMsg::CopyQrLoginLink)),
            );

            card_col = card_col.push(qr_widget);
            card_col = card_col.push(
                row![
                    icon_smartphone().size(14).color(palette.accent_primary),
                    text(strings.tg_login_qr_hint)
                        .size(11)
                        .color(palette.text_secondary),
                ]
                .spacing(8)
                .align_y(Center),
            );
            card_col = card_col.push(open_tg_app_btn);
            card_col = card_col.push(copy_link_btn);
        }
    } else {
        // Aba Telefone (exatamente como o 1º print do TeleDrive)
        card_col = card_col.push(
            column![
                text("Entrar")
                    .size(20)
                    .font(FONT_UI_BOLD)
                    .color(palette.text_primary),
                text("Use sua conta do Telegram para continuar")
                    .size(12)
                    .color(palette.text_secondary),
            ]
            .spacing(4)
            .align_x(Center),
        );

        let phone_input = text_input("+55 11 98765-4321", &state.phone_input)
            .on_input(|v| Message::Telegram(TelegramDriveMsg::PhoneChanged(v)))
            .on_submit(Message::Telegram(TelegramDriveMsg::SendPhoneCode))
            .padding([11, 14])
            .size(14)
            .width(Length::Fill)
            .style(styles::search_input_style(palette));

        let send_btn = button(
            container(
                text("Avançar")
                    .size(14)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.on_accent),
            )
            .width(Length::Fill)
            .align_x(Center),
        )
        .width(Length::Fill)
        .padding([11, 16])
        .style(styles::pill_primary_button(palette))
        .on_press_maybe(
            (!state.auth_busy && !needs_creds)
                .then_some(Message::Telegram(TelegramDriveMsg::SendPhoneCode)),
        );

        card_col = card_col.push(
            column![
                text("Número de telefone (+código do país)")
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.accent_primary),
                phone_input,
                row![
                    icon_info().size(14).color(palette.accent_primary),
                    text(
                        "O Telegram entrega o código primeiro em seu aplicativo. SMS ou chamada só são oferecidos quando o Telegram permitir."
                    )
                    .size(11)
                    .color(palette.text_secondary),
                ]
                .spacing(6)
                .align_y(Center),
                send_btn,
            ]
            .spacing(10)
            .width(Length::Fill),
        );

        if matches!(state.phone_step, PhoneLoginStep::Code) {
            let code_input = text_input(strings.tg_login_code_placeholder, &state.code_input)
                .on_input(|v| Message::Telegram(TelegramDriveMsg::CodeChanged(v)))
                .on_submit(Message::Telegram(TelegramDriveMsg::SubmitPhoneCode))
                .padding([10, 12])
                .size(13)
                .style(styles::search_input_style(palette));
            let verify_btn = button(
                text(strings.tg_login_verify)
                    .size(13)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.on_accent),
            )
            .padding([10, 16])
            .style(styles::pill_primary_button(palette))
            .on_press_maybe(
                (!state.auth_busy).then_some(Message::Telegram(TelegramDriveMsg::SubmitPhoneCode)),
            );
            card_col = card_col.push(row![code_input, verify_btn].spacing(8).align_y(Center));
        }
    }

    // Painel de credenciais API ID / API Hash: exibido automaticamente apenas se faltarem credenciais,
    // ou sob demanda via link discreto "Credenciais da API (avançado)".
    if needs_creds || state.advanced_api_open {
        let open_portal_btn = button(
            row![
                icon_external_link().size(12).color(palette.accent_primary),
                text(strings.tg_open_my_telegram)
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.accent_primary),
            ]
            .spacing(5)
            .align_y(Center),
        )
        .padding([4, 8])
        .style(styles::ghost_button(palette, 6.0))
        .on_press(Message::Telegram(TelegramDriveMsg::OpenMyTelegramPortal));

        let api_id_input = text_input("API ID (ex.: 12345678)", &state.api_id_input)
            .on_input(|v| Message::Telegram(TelegramDriveMsg::ApiIdChanged(v)))
            .padding([9, 12])
            .size(13)
            .style(styles::search_input_style(palette));

        let api_hash_input = text_input("API Hash (32 hex chars)", &state.api_hash_input)
            .on_input(|v| Message::Telegram(TelegramDriveMsg::ApiHashChanged(v)))
            .on_submit(Message::Telegram(TelegramDriveMsg::SaveCredentials))
            .secure(true)
            .padding([9, 12])
            .size(13)
            .style(styles::search_input_style(palette));

        let save_btn = button(
            container(
                row![
                    icon_key_round().size(13).color(palette.on_accent),
                    text(strings.tg_save_credentials)
                        .size(13)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.on_accent),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .width(Length::Fill)
            .align_x(Center),
        )
        .width(Length::Fill)
        .padding([9, 14])
        .style(styles::pill_primary_button(palette))
        .on_press_maybe(
            (!state.auth_busy).then_some(Message::Telegram(TelegramDriveMsg::SaveCredentials)),
        );

        let api_box = container(
            column![
                row![
                    text("Credenciais da API do Telegram")
                        .size(12)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_secondary),
                    space::horizontal(),
                    open_portal_btn,
                ]
                .align_y(Center),
                api_id_input,
                api_hash_input,
                save_btn,
            ]
            .spacing(8)
            .width(Length::Fill),
        )
        .padding(12)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(palette.canvas)),
            border: Border {
                color: palette.border,
                width: 1.0,
                radius: 12.0.into(),
            },
            ..Default::default()
        });
        card_col = card_col.push(api_box);
    } else {
        card_col = card_col.push(
            button(
                row![
                    icon_key_round().size(12).color(palette.text_muted),
                    text(strings.tg_change_credentials)
                        .size(11)
                        .color(palette.text_muted),
                ]
                .spacing(5)
                .align_y(Center),
            )
            .padding([4, 8])
            .style(styles::ghost_button(palette, 6.0))
            .on_press(Message::Telegram(TelegramDriveMsg::ToggleAdvancedApiPanel)),
        );
    }

    if let Some(err) = &state.auth_error {
        card_col = card_col.push(error_pill(err, palette));
    }

    let card = container(card_col)
        .width(Length::Fixed(440.0))
        .padding(Padding::from([24, 28]))
        .style(move |_| container::Style {
            background: Some(Background::Color(palette.surface_lowest)),
            border: Border {
                color: palette.border,
                width: 1.0,
                radius: 22.0.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.08),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 24.0,
            },
            ..Default::default()
        });

    container(scrollable(
        container(column![brand_header, card].spacing(18).align_x(Center))
            .width(Length::Fill)
            .padding(24)
            .align_x(Center),
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Center)
    .align_y(Center)
    .into()
}

fn segmented_tab_style(
    palette: ThemePalette,
    active: bool,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if active {
            Some(Background::Color(palette.surface_lowest))
        } else if matches!(status, button::Status::Hovered) {
            Some(Background::Color(Color {
                a: 0.5,
                ..palette.surface_lowest
            }))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: if active {
                palette.text_primary
            } else {
                palette.text_muted
            },
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            shadow: if active {
                Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.06),
                    offset: Vector::new(0.0, 1.0),
                    blur_radius: 4.0,
                }
            } else {
                Shadow::default()
            },
            ..Default::default()
        }
    }
}

/// Layout principal do Telegram Drive quando conectado (fiel ao conceito visual enviado).
fn ready_drive_view<'a>(
    app: &'a App,
    is_split: bool,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let state = &app.telegram_drive;
    let main_area = drive_main_panel(app, is_split, palette, strings);

    if is_split {
        return main_area;
    }

    let sub_sidebar = drive_sub_sidebar(state, palette, strings);
    row![sub_sidebar, main_area]
        .spacing(12)
        .padding(Padding::from([12, 14]))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn drive_sub_sidebar<'a>(
    state: &'a TelegramDriveState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    // Botão "+ Novo" em destaque estilo Drive (elevação suave)
    let new_btn = button(
        row![
            icon_plus().size(17).color(palette.accent_primary),
            text(strings.tg_new_btn)
                .size(14)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary),
        ]
        .spacing(10)
        .align_y(Center),
    )
    .padding([10, 20])
    .style(new_drive_button_style(palette))
    .on_press(Message::Telegram(TelegramDriveMsg::ToggleNewMenu));

    let mut top_col = column![new_btn].spacing(6);

    if state.new_menu_open {
        let menu = container(
            column![
                button(
                    row![
                        icon_upload().size(14).color(palette.text_secondary),
                        text(strings.tg_upload_file)
                            .size(12)
                            .color(palette.text_primary),
                    ]
                    .spacing(8)
                    .align_y(Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(styles::ghost_button(palette, 8.0))
                .on_press(Message::Telegram(TelegramDriveMsg::PickLocalFileForUpload)),
                button(
                    row![
                        icon_folder_plus().size(14).color(palette.text_secondary),
                        text(strings.tg_new_folder)
                            .size(12)
                            .color(palette.text_primary),
                    ]
                    .spacing(8)
                    .align_y(Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(styles::ghost_button(palette, 8.0))
                .on_press(Message::Telegram(TelegramDriveMsg::OpenNewFolderDialog)),
                button(
                    row![
                        icon_file().size(14).color(palette.text_secondary),
                        text("Enviar por caminho...")
                            .size(12)
                            .color(palette.text_primary),
                    ]
                    .spacing(8)
                    .align_y(Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(styles::ghost_button(palette, 8.0))
                .on_press(Message::Telegram(TelegramDriveMsg::OpenManualUploadDialog)),
            ]
            .spacing(2),
        )
        .padding(6)
        .width(Length::Fill)
        .style(card_container_style(palette, 12.0));
        top_col = top_col.push(menu);
    }

    let drive_count = state.catalog.active_drive_count();
    let starred_count = state.catalog.starred_count();
    let archived_count = state.catalog.archived_count();
    let trashed_count = state.catalog.trashed_count();

    let nav_items: [(TelegramSection, Element<'a, Message>, &str, Option<usize>); 6] = [
        (
            TelegramSection::MyDrive,
            icon_hard_drive().size(15).into(),
            strings.tg_my_drive,
            (drive_count > 0).then_some(drive_count),
        ),
        (
            TelegramSection::Recent,
            icon_clock().size(15).into(),
            strings.tg_recent,
            None,
        ),
        (
            TelegramSection::Starred,
            icon_star().size(15).into(),
            strings.tg_starred,
            (starred_count > 0).then_some(starred_count),
        ),
        (
            TelegramSection::Archived,
            icon_archive().size(15).into(),
            strings.tg_archived,
            (archived_count > 0).then_some(archived_count),
        ),
        (
            TelegramSection::Trash,
            icon_trash_2().size(15).into(),
            strings.tg_trash,
            (trashed_count > 0).then_some(trashed_count),
        ),
        (
            TelegramSection::Backups,
            icon_shield().size(15).into(),
            strings.tg_backups,
            (!state.backup_folders.is_empty()).then_some(state.backup_folders.len()),
        ),
    ];

    let mut nav_col = column![].spacing(4);
    for (sec, icon, label, badge) in nav_items {
        let active = state.section == sec;
        let mut r = row![
            icon,
            text(label)
                .size(13)
                .font(if active { FONT_UI_SEMIBOLD } else { FONT_UI })
                .color(if active {
                    palette.accent_primary
                } else {
                    palette.text_primary
                }),
            space::horizontal(),
        ]
        .spacing(10)
        .align_y(Center);
        if let Some(count) = badge {
            r = r.push(
                text(count.to_string())
                    .size(11)
                    .font(FONT_MONO)
                    .color(if active {
                        palette.accent_primary
                    } else {
                        palette.text_muted
                    }),
            );
        }
        nav_col = nav_col.push(
            button(r)
                .width(Length::Fill)
                .padding([8, 12])
                .style(drive_nav_pill_style(palette, active))
                .on_press(Message::Telegram(TelegramDriveMsg::SelectSection(sec))),
        );
    }

    // Rodapé de Armazenamento (igual ao canto inferior esquerdo da imagem)
    let used_bytes = state.catalog.total_used_bytes();
    let used_fmt = format_bytes(used_bytes);
    let storage_card = container(
        column![
            row![
                icon_cloud().size(15).color(palette.accent_primary),
                text(strings.tg_storage_label)
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
            ]
            .spacing(6)
            .align_y(Center),
            // Barra de progresso visual minimalista
            container(
                container(
                    Space::new()
                        .width(Length::Fixed(28.0))
                        .height(Length::Fixed(4.0))
                )
                .style(move |_| container::Style {
                    background: Some(Background::Color(palette.accent_primary)),
                    border: Border {
                        radius: 999.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            )
            .width(Length::Fill)
            .height(Length::Fixed(4.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(palette.border)),
                border: Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
            text(format!("{used_fmt} {}", strings.tg_used_of_unlimited))
                .size(11)
                .color(palette.text_secondary),
            text(strings.tg_storage_sub)
                .size(11)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.accent_primary),
        ]
        .spacing(6),
    )
    .padding([10, 10])
    .width(Length::Fill);

    container(
        column![
            top_col,
            Space::new().height(Length::Fixed(10.0)),
            nav_col,
            space::vertical(),
            storage_card,
        ]
        .spacing(4)
        .height(Length::Fill),
    )
    .width(Length::Fixed(214.0))
    .height(Length::Fill)
    .padding(Padding::from([4, 6]))
    .into()
}

fn drive_main_panel<'a>(
    app: &'a App,
    is_split: bool,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let state = &app.telegram_drive;
    let ctrl_held = app.current_modifiers.control();
    let shift_held = app.current_modifiers.shift();
    let marquee_enabled =
        app.context_menu.is_none() && app.active_dialog.is_none() && state.inline_dialog.is_none();
    // 1. Barra de pesquisa central + botões de sync e conta
    let mut search_row = row![
        icon_search().size(15).color(palette.text_muted),
        text_input(strings.tg_search_placeholder, &state.search_query)
            .id(crate::app::telegram_search_input_id())
            .on_input(|v| Message::Telegram(TelegramDriveMsg::SearchChanged(v)))
            .padding([6, 4])
            .size(13)
            .width(Length::Fill)
            .style(borderless_input_style(palette)),
    ]
    .spacing(8)
    .align_y(Center);
    if !state.search_query.is_empty() {
        search_row = search_row.push(
            button(icon_x().size(13).color(palette.text_muted))
                .padding([3, 5])
                .style(styles::ghost_button(palette, 6.0))
                .on_press(Message::Telegram(TelegramDriveMsg::SearchChanged(
                    String::new(),
                ))),
        );
    }
    let search_box = container(search_row)
        .padding([4, 14])
        .width(Length::FillPortion(3))
        .style(search_pill_style(palette));

    let sync_pill: Element<'a, Message> = match &state.sync_status {
        TelegramSyncStatus::Idle => Space::new().width(Length::Fixed(0.0)).into(),
        TelegramSyncStatus::Connecting => {
            status_badge("Conectando...", palette.accent_primary, palette)
        }
        TelegramSyncStatus::Syncing => {
            status_badge("Sincronizando...", palette.accent_primary, palette)
        }
        TelegramSyncStatus::Saving => status_badge("Salvando...", palette.accent_primary, palette),
        TelegramSyncStatus::FloodWait { seconds } => status_badge(
            &format!("FLOOD_WAIT {seconds}s"),
            palette.status_warning,
            palette,
        ),
        TelegramSyncStatus::Error(_) => status_badge("Erro de sync", palette.status_error, palette),
    };

    let refresh_btn = with_tooltip(
        button(icon_refresh_cw().size(15).color(palette.text_secondary))
            .padding([7, 9])
            .style(styles::ghost_button(palette, 8.0))
            .on_press(Message::Telegram(TelegramDriveMsg::RefreshCatalog)),
        strings.tg_refresh,
        tooltip::Position::Bottom,
        palette,
    );

    let initials = state
        .account
        .as_ref()
        .map(fm_telegram::TelegramAccountInfo::initials)
        .unwrap_or_else(|| "TG".to_owned());

    let account_btn = button(
        text(initials)
            .size(12)
            .font(FONT_UI_BOLD)
            .color(palette.on_accent),
    )
    .width(Length::Fixed(32.0))
    .height(Length::Fixed(32.0))
    .style(styles::pill_primary_button(palette))
    .on_press(Message::Telegram(TelegramDriveMsg::ToggleAccountMenu));

    // Botão de status E2EE (Argon2id + XChaCha20-Poly1305) na barra superior
    let (e2ee_label, e2ee_color, e2ee_icon): (&str, Color, Element<'a, Message>) =
        match (&state.catalog.e2ee, state.e2ee_unlocked) {
            (None, _) => (
                "E2EE",
                palette.text_muted,
                icon_shield().size(14).color(palette.text_muted).into(),
            ),
            (Some(_), false) => (
                "E2EE Bloqueado",
                palette.status_warning,
                icon_lock().size(14).color(palette.status_warning).into(),
            ),
            (Some(cfg), true) => (
                if cfg.encrypt_new_uploads {
                    "E2EE Ativo"
                } else {
                    "E2EE (somente leitura)"
                },
                palette.status_success,
                icon_shield_check()
                    .size(14)
                    .color(palette.status_success)
                    .into(),
            ),
        };

    let e2ee_btn = button(
        row![
            e2ee_icon,
            text(e2ee_label)
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(e2ee_color),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .padding([6, 11])
    .style(filter_chip_style(
        palette,
        state.catalog.e2ee.is_some() || state.e2ee_panel_open,
    ))
    .on_press(Message::Telegram(TelegramDriveMsg::ToggleE2eePanel));

    let mut top_bar = row![
        search_box,
        space::horizontal(),
        sync_pill,
        e2ee_btn,
        refresh_btn,
        account_btn
    ]
    .spacing(8)
    .align_y(Center)
    .width(Length::Fill);

    if is_split {
        let quick_upload = button(
            row![
                icon_plus().size(14).color(palette.on_accent),
                text(strings.tg_new_btn)
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.on_accent),
            ]
            .spacing(4)
            .align_y(Center),
        )
        .padding([6, 10])
        .style(styles::pill_primary_button(palette))
        .on_press(Message::Telegram(TelegramDriveMsg::PickLocalFileForUpload));
        top_bar = row![quick_upload, top_bar].spacing(8).align_y(Center);
    }

    let mut content_col = column![top_bar].spacing(12).width(Length::Fill);

    // Painel inline de Criptografia Zero-Knowledge E2EE (`VGE1`)
    if state.e2ee_panel_open {
        content_col = content_col.push(e2ee_control_panel(state, palette));
    }

    // Menu de conta compacto quando aberto
    if state.account_menu_open {
        let name = state
            .account
            .as_ref()
            .map(fm_telegram::TelegramAccountInfo::display_name)
            .unwrap_or_else(|| "Telegram".to_owned());
        let user_tag = state
            .account
            .as_ref()
            .and_then(|a| a.username.as_deref())
            .map(|u| format!("@{u}"))
            .unwrap_or_default();
        let account_bar = container(
            row![
                column![
                    text(name)
                        .size(13)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    text(user_tag).size(11).color(palette.text_muted),
                ]
                .spacing(2),
                space::horizontal(),
                button(
                    row![
                        icon_shield().size(13).color(if state.proxy_enabled {
                            palette.accent_primary
                        } else {
                            palette.text_secondary
                        }),
                        text(if state.proxy_enabled {
                            "Proxy SOCKS5 (ativo)"
                        } else {
                            "Proxy SOCKS5"
                        })
                        .size(12)
                        .color(if state.proxy_enabled {
                            palette.accent_primary
                        } else {
                            palette.text_secondary
                        }),
                    ]
                    .spacing(5)
                    .align_y(Center),
                )
                .padding([6, 10])
                .style(styles::ghost_button(palette, 8.0))
                .on_press(Message::Telegram(TelegramDriveMsg::ToggleProxyPanel)),
                button(
                    row![
                        icon_key_round().size(13).color(palette.text_secondary),
                        text(strings.tg_change_credentials)
                            .size(12)
                            .color(palette.text_secondary),
                    ]
                    .spacing(6)
                    .align_y(Center),
                )
                .padding([6, 10])
                .style(styles::ghost_button(palette, 8.0))
                .on_press(Message::Telegram(TelegramDriveMsg::EditCredentials)),
                button(
                    row![
                        icon_trash_2().size(13).color(palette.text_muted),
                        text("Limpar API").size(12).color(palette.text_muted),
                    ]
                    .spacing(5)
                    .align_y(Center),
                )
                .padding([6, 10])
                .style(styles::ghost_button(palette, 8.0))
                .on_press(Message::Telegram(TelegramDriveMsg::ClearCredentials)),
                button(
                    row![
                        icon_log_out().size(13).color(palette.status_error),
                        text(strings.tg_sign_out)
                            .size(12)
                            .color(palette.status_error),
                    ]
                    .spacing(6)
                    .align_y(Center),
                )
                .padding([6, 10])
                .style(styles::ghost_button(palette, 8.0))
                .on_press(Message::Telegram(TelegramDriveMsg::SignOut)),
            ]
            .spacing(8)
            .align_y(Center),
        )
        .padding([10, 14])
        .width(Length::Fill)
        .style(card_container_style(palette, 12.0));
        content_col = content_col.push(account_bar);

        if state.proxy_panel_open {
            let proxy_box = container(
                row![
                    button(
                        row![
                            icon_check().size(12).color(if state.proxy_enabled {
                                palette.accent_primary
                            } else {
                                palette.text_muted
                            }),
                            text(if state.proxy_enabled {
                                "Ativo"
                            } else {
                                "Inativo"
                            })
                            .size(12)
                            .color(palette.text_primary),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([6, 10])
                    .style(filter_chip_style(palette, state.proxy_enabled))
                    .on_press(Message::Telegram(TelegramDriveMsg::ToggleProxyEnabled)),
                    text_input("socks5://127.0.0.1:1080", &state.proxy_url_input)
                        .on_input(|v| Message::Telegram(TelegramDriveMsg::ProxyUrlChanged(v)))
                        .on_submit(Message::Telegram(TelegramDriveMsg::SaveProxyConfig))
                        .padding([7, 10])
                        .size(12)
                        .width(Length::Fill)
                        .style(styles::search_input_style(palette)),
                    button(text("Salvar").size(12).color(palette.on_accent))
                        .padding([7, 12])
                        .style(styles::pill_primary_button(palette))
                        .on_press(Message::Telegram(TelegramDriveMsg::SaveProxyConfig)),
                ]
                .spacing(8)
                .align_y(Center),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(card_container_style(palette, 10.0));
            content_col = content_col.push(proxy_box);
        }
    }

    // Em Split View, exibe barra compacta de seções no topo
    if is_split {
        let sec_chips = row![
            section_mini_chip(
                state,
                TelegramSection::MyDrive,
                strings.tg_my_drive,
                palette
            ),
            section_mini_chip(state, TelegramSection::Recent, strings.tg_recent, palette),
            section_mini_chip(state, TelegramSection::Starred, strings.tg_starred, palette),
            section_mini_chip(
                state,
                TelegramSection::Archived,
                strings.tg_archived,
                palette
            ),
            section_mini_chip(state, TelegramSection::Trash, strings.tg_trash, palette),
        ]
        .spacing(6);
        content_col = content_col.push(sec_chips);
    }

    // 2. Cabeçalho da seção (título + breadcrumbs + botão esvaziar lixeira / alternar Grid/Lista)
    let section_title = match state.section {
        TelegramSection::MyDrive => strings.tg_my_drive,
        TelegramSection::Recent => strings.tg_recent,
        TelegramSection::Starred => strings.tg_starred,
        TelegramSection::Archived => strings.tg_archived,
        TelegramSection::Trash => strings.tg_trash,
        TelegramSection::Backups => strings.tg_backups,
    };

    let mut heading_row = row![
        button(
            text(section_title)
                .size(20)
                .font(FONT_UI_BOLD)
                .color(palette.text_primary),
        )
        .padding([2, 4])
        .style(styles::ghost_button(palette, 6.0))
        .on_press(Message::Telegram(TelegramDriveMsg::OpenFolder(
            "/".to_owned(),
        ))),
    ]
    .spacing(4)
    .align_y(Center);

    if state.section == TelegramSection::MyDrive && state.current_folder != "/" {
        heading_row = heading_row.push(
            button(
                row![
                    icon_rotate_ccw().size(13).color(palette.text_secondary),
                    text("..")
                        .size(12)
                        .font(FONT_MONO)
                        .color(palette.text_secondary),
                ]
                .spacing(4)
                .align_y(Center),
            )
            .padding([3, 7])
            .style(styles::ghost_button(palette, 6.0))
            .on_press(Message::Telegram(TelegramDriveMsg::NavigateParentFolder)),
        );
        let mut accum = String::new();
        for seg in state.current_folder.trim_start_matches('/').split('/') {
            if seg.is_empty() {
                continue;
            }
            accum.push('/');
            accum.push_str(seg);
            let target = accum.clone();
            heading_row = heading_row
                .push(icon_chevron_right().size(15).color(palette.text_muted))
                .push(
                    button(
                        text(sanitize_single_line(seg))
                            .size(15)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_primary),
                    )
                    .padding([3, 8])
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::OpenFolder(target))),
                );
        }
    }

    heading_row = heading_row.push(space::horizontal());

    if state.section == TelegramSection::Trash && state.catalog.trashed_count() > 0 {
        heading_row = heading_row.push(
            button(
                row![
                    icon_trash_2().size(13).color(palette.status_error),
                    text(strings.tg_empty_trash)
                        .size(12)
                        .color(palette.status_error),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([6, 12])
            .style(styles::ghost_button(palette, 8.0))
            .on_press(Message::Telegram(TelegramDriveMsg::EmptyTrash)),
        );
    }

    let toggle_view_btn = button(if state.grid_mode {
        icon_list().size(16).color(palette.text_secondary)
    } else {
        icon_layout_grid().size(16).color(palette.text_secondary)
    })
    .padding([6, 8])
    .style(styles::ghost_button(palette, 8.0))
    .on_press(Message::Telegram(TelegramDriveMsg::ToggleViewMode));

    heading_row = heading_row.push(toggle_view_btn);
    content_col = content_col.push(heading_row);

    // 3. Linha de chips de filtro + botão Ordenar (exatamente como no conceito enviado)
    if state.section != TelegramSection::Backups {
        let time_label = match state.time_filter {
            TelegramTimeFilter::AnyTime => strings.tg_filter_any_time,
            TelegramTimeFilter::Today => strings.search_today,
            TelegramTimeFilter::Last7Days => strings.search_last_7d,
            TelegramTimeFilter::Last30Days => strings.search_last_30d,
            TelegramTimeFilter::LastYear => "1 ano",
        };
        let size_label = match state.size_filter {
            TelegramSizeFilter::AnySize => strings.tg_filter_any_size,
            TelegramSizeFilter::Under10Mb => "< 10 MB",
            TelegramSizeFilter::Between10And100Mb => "10–100 MB",
            TelegramSizeFilter::Over100Mb => "> 100 MB",
        };
        let sort_label = match (state.sort_field, state.sort_ascending) {
            (TelegramSortField::Name, true) => "Ordenar: Nome (A-Z)",
            (TelegramSortField::Name, false) => "Ordenar: Nome (Z-A)",
            (TelegramSortField::UploadedAt, _) => "Ordenar: Data",
            (TelegramSortField::Size, _) => "Ordenar: Tamanho",
            (TelegramSortField::Type, _) => "Ordenar: Tipo",
        };

        let chips_row = row![
            type_filter_chip(
                state,
                TelegramTypeFilter::All,
                strings.tg_filter_all,
                palette
            ),
            type_filter_chip(
                state,
                TelegramTypeFilter::Documents,
                strings.tg_filter_docs,
                palette,
            ),
            type_filter_chip(
                state,
                TelegramTypeFilter::Images,
                strings.tg_filter_images,
                palette,
            ),
            type_filter_chip(
                state,
                TelegramTypeFilter::Videos,
                strings.tg_filter_videos,
                palette,
            ),
            type_filter_chip(
                state,
                TelegramTypeFilter::Audio,
                strings.tg_filter_audio,
                palette,
            ),
            button(
                row![
                    icon_calendar().size(12).color(palette.text_muted),
                    text(time_label).size(12).color(palette.text_primary),
                ]
                .spacing(5)
                .align_y(Center),
            )
            .padding([5, 11])
            .style(filter_chip_style(
                palette,
                state.time_filter != TelegramTimeFilter::AnyTime,
            ))
            .on_press(Message::Telegram(TelegramDriveMsg::CycleTimeFilter)),
            button(
                row![
                    icon_hard_drive().size(12).color(palette.text_muted),
                    text(size_label).size(12).color(palette.text_primary),
                ]
                .spacing(5)
                .align_y(Center),
            )
            .padding([5, 11])
            .style(filter_chip_style(
                palette,
                state.size_filter != TelegramSizeFilter::AnySize,
            ))
            .on_press(Message::Telegram(TelegramDriveMsg::CycleSizeFilter)),
            space::horizontal(),
            button(
                row![
                    icon_arrow_up_down().size(12).color(palette.text_secondary),
                    text(sort_label).size(12).color(palette.text_primary),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([5, 12])
            .style(filter_chip_style(palette, false))
            .on_press(Message::Telegram(TelegramDriveMsg::CycleSort)),
        ]
        .spacing(6)
        .align_y(Center)
        .width(Length::Fill);

        content_col = content_col.push(chips_row);
    }

    // 4. Banners opcionais: diálogo inline, transferência ativa, erro ou aviso
    if let Some(dialog) = &state.inline_dialog {
        content_col = content_col.push(inline_dialog_banner(dialog, palette, strings));
    }
    if let Some(xfer) = &state.active_transfer {
        let dir_label = if xfer.is_upload {
            "Enviando"
        } else {
            "Baixando"
        };
        let pct = (xfer.fraction() * 100.0).round() as u32;
        let speed_txt = if xfer.speed_bps > 1.0 {
            format!(" • {}/s", format_bytes(xfer.speed_bps as u64))
        } else {
            String::new()
        };
        let seg_txt = if xfer.segment_total > 1 {
            format!(" • Parte {}/{}", xfer.segment_index + 1, xfer.segment_total)
        } else {
            String::new()
        };
        let wait_txt = xfer
            .flood_wait_secs
            .map(|s| format!(" • FLOOD_WAIT {s}s"))
            .unwrap_or_default();
        let fill_portion = ((xfer.fraction() * 1000.0).round() as u16).clamp(1, 1000);
        let rem_portion = 1000u16.saturating_sub(fill_portion);

        let progress_track = if rem_portion == 0 {
            container(Space::new().width(Length::Fill).height(Length::Fixed(5.0)))
                .width(Length::Fill)
                .height(Length::Fixed(5.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(palette.accent_primary)),
                    border: Border {
                        radius: 999.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
        } else {
            container(row![
                container(Space::new().height(Length::Fixed(5.0)))
                    .width(Length::FillPortion(fill_portion))
                    .height(Length::Fixed(5.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(palette.accent_primary)),
                        border: Border {
                            radius: 999.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                Space::new()
                    .width(Length::FillPortion(rem_portion))
                    .height(Length::Fixed(5.0)),
            ])
            .width(Length::Fill)
            .height(Length::Fixed(5.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(palette.border)),
                border: Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
        };

        let banner = container(
            column![
                row![
                    if xfer.is_upload {
                        icon_upload().size(15).color(palette.accent_primary)
                    } else {
                        icon_download().size(15).color(palette.accent_primary)
                    },
                    text(format!(
                        "{dir_label}: {} ({} / {} — {pct}%{speed_txt}{seg_txt}{wait_txt})",
                        sanitize_single_line(&xfer.name),
                        format_bytes(xfer.transferred_bytes),
                        format_bytes(xfer.total_bytes),
                    ))
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                    space::horizontal(),
                    button(icon_x().size(13).color(palette.status_error))
                        .padding([4, 6])
                        .style(styles::ghost_button(palette, 6.0))
                        .on_press(Message::Telegram(TelegramDriveMsg::CancelActiveTransfer)),
                ]
                .spacing(8)
                .align_y(Center),
                progress_track,
            ]
            .spacing(6),
        )
        .padding([8, 12])
        .width(Length::Fill)
        .style(card_container_style(palette, 10.0));
        content_col = content_col.push(banner);
    }
    if let Some(err) = &state.error_banner {
        content_col = content_col.push(
            row![
                error_pill(err, palette),
                button(icon_x().size(13).color(palette.text_muted))
                    .padding([4, 6])
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::DismissNotice)),
            ]
            .spacing(6)
            .align_y(Center),
        );
    } else if let Some(notice) = &state.notice {
        let pill = container(
            row![
                icon_check().size(13).color(palette.status_success),
                text(notice).size(12).color(palette.text_primary),
                space::horizontal(),
                button(icon_x().size(12).color(palette.text_muted))
                    .padding([2, 4])
                    .style(styles::ghost_button(palette, 4.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::DismissNotice)),
            ]
            .spacing(8)
            .align_y(Center),
        )
        .padding([7, 12])
        .width(Length::Fill)
        .style(card_container_style(palette, 10.0));
        content_col = content_col.push(pill);
    }

    // Painel de histórico de versões retidas (quando inspecionando um arquivo de backup)
    if let Some((entry_name, versions)) = &state.version_history {
        content_col = content_col.push(version_history_panel(entry_name, versions, palette));
    }

    // 5. Corpo principal (Backups / Grade de cards / Tabela de detalhes) com seleção em caixa (marquee)
    // e menu de contexto. `top_chrome` fica encapsulado no índice 0 e `body` SEMPRE no índice 1,
    // preservando o estado interno do `TelegramMarqueeSelect` durante todo o arraste!
    let body: Element<'a, Message> = if state.section == TelegramSection::Backups {
        backups_section_view(state, palette, strings)
    } else {
        let entries = state.visible_entries();
        if entries.is_empty() {
            let empty_view = container(
                column![
                    icon_cloud().size(40).color(palette.text_muted),
                    text(strings.tg_empty_state)
                        .size(13)
                        .color(palette.text_muted),
                    button(
                        row![
                            icon_upload().size(14).color(palette.on_accent),
                            text(strings.tg_upload_file)
                                .size(13)
                                .font(FONT_UI_SEMIBOLD)
                                .color(palette.on_accent),
                        ]
                        .spacing(8)
                        .align_y(Center),
                    )
                    .padding([9, 16])
                    .style(styles::pill_primary_button(palette))
                    .on_press(Message::Telegram(TelegramDriveMsg::PickLocalFileForUpload)),
                ]
                .spacing(12)
                .align_x(Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Center)
            .align_y(Center);
            mouse_area(empty_view)
                .on_right_press(Message::OpenTelegramBackgroundContextMenu)
                .into()
        } else if state.grid_mode {
            let thumbs = state.thumbnails.clone();
            let selected_snapshot = state.selected_ids.clone();
            let cut_ids: std::collections::HashSet<String> = state
                .clipboard
                .as_ref()
                .filter(|c| c.mode == TelegramClipboardMode::Cut)
                .map(|c| c.entry_ids.iter().cloned().collect())
                .unwrap_or_default();
            let in_trash = state.section == TelegramSection::Trash;
            let scroll = scrollable(
                responsive(move |size| {
                    let cols = ((size.width + TG_GRID_COL_GAP) / (TG_GRID_CARD_W + TG_GRID_COL_GAP))
                        .floor()
                        .max(1.0) as usize;
                    let mut grid_col = column![
                        text(strings.files)
                            .size(12)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_muted),
                    ]
                    .spacing(TG_GRID_ROW_GAP)
                    .width(Length::Fill);

                    for chunk in entries.chunks(cols) {
                        let mut r = row![].spacing(TG_GRID_COL_GAP);
                        for entry in chunk {
                            let is_selected = selected_snapshot.contains(&entry.id);
                            let is_cut = cut_ids.contains(&entry.id);
                            r = r.push(drive_file_card(
                                entry,
                                thumbs.get(&entry.message_id).cloned(),
                                in_trash,
                                is_selected,
                                is_cut,
                                ctrl_held,
                                shift_held,
                                palette,
                                strings,
                            ));
                        }
                        grid_col = grid_col.push(r);
                    }
                    // Área de respiro abaixo dos cards para facilitar clique/arraste de marquee no final
                    grid_col = grid_col.push(Space::new().height(Length::Fixed(64.0)));
                    grid_col.into()
                })
                .width(Length::Fill),
            )
            .on_scroll(|vp| {
                Message::Telegram(TelegramDriveMsg::ContentScrolled(vp.absolute_offset().y))
            })
            .width(Length::Fill)
            .height(Length::Fill);

            Element::new(TelegramMarqueeSelect {
                content: scroll.into(),
                enabled: marquee_enabled,
                scroll_y: state.scroll_y,
                accent: palette.accent_primary,
            })
        } else {
            let in_trash = state.section == TelegramSection::Trash;
            let table_header = container(
                row![
                    text(strings.col_name)
                        .size(11)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_muted),
                    space::horizontal(),
                    text(strings.col_size)
                        .size(11)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_muted),
                    Space::new().width(Length::Fixed(24.0)),
                    text(strings.col_modified)
                        .size(11)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_muted),
                    Space::new().width(Length::Fixed(96.0)),
                ]
                .spacing(8)
                .align_y(Center),
            )
            .padding([0, 12])
            .width(Length::Fill)
            .height(Length::Fixed(TG_LIST_HEADER_H))
            .align_y(Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(palette.surface_low)),
                border: Border {
                    color: palette.border,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            });

            let mut list_col = column![table_header]
                .spacing(TG_LIST_ROW_GAP)
                .width(Length::Fill);
            for entry in entries {
                let is_selected = state.selected_ids.contains(&entry.id);
                let is_cut = state.is_entry_cut(&entry.id);
                list_col = list_col.push(drive_list_row(
                    &entry,
                    in_trash,
                    is_selected,
                    is_cut,
                    ctrl_held,
                    shift_held,
                    palette,
                    strings,
                ));
            }
            list_col = list_col.push(Space::new().height(Length::Fixed(64.0)));
            let scroll = scrollable(list_col)
                .on_scroll(|vp| {
                    Message::Telegram(TelegramDriveMsg::ContentScrolled(vp.absolute_offset().y))
                })
                .width(Length::Fill)
                .height(Length::Fill);

            Element::new(TelegramMarqueeSelect {
                content: scroll.into(),
                enabled: marquee_enabled,
                scroll_y: state.scroll_y,
                accent: palette.accent_primary,
            })
        }
    };

    // Barra contextual de seleção múltipla / área de transferência renderizada ABAIXO do corpo
    // (índice fixo 2) para nunca deslocar o índice nem a coordenada Y do marquee durante o arraste!
    let bottom_bar: Element<'a, Message> = if state.section != TelegramSection::Backups
        && (!state.selected_ids.is_empty() || state.clipboard.is_some())
    {
        selection_action_bar(state, palette, strings)
    } else {
        Space::new().height(Length::Fixed(0.0)).into()
    };

    let layout_col = column![content_col, body, bottom_bar]
        .spacing(10)
        .width(Length::Fill)
        .height(Length::Fill);

    container(layout_col)
        .padding(Padding::from([16, 20]))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(drive_surface_card_style(palette))
        .into()
}

/// Painel de controle da criptografia cliente Zero-Knowledge (Argon2id + XChaCha20-Poly1305).
fn e2ee_control_panel<'a>(
    state: &'a TelegramDriveState,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let body: Element<'a, Message> = match (&state.catalog.e2ee, state.e2ee_unlocked) {
        (None, _) => {
            let pw = text_input(
                "Crie uma frase-secreta E2EE (mín. 6 chars)",
                &state.e2ee_passphrase,
            )
            .on_input(|v| Message::Telegram(TelegramDriveMsg::E2eePassphraseChanged(v)))
            .secure(true)
            .padding([8, 10])
            .size(12)
            .width(Length::FillPortion(1))
            .style(styles::search_input_style(palette));
            let confirm = text_input("Confirmar frase-secreta", &state.e2ee_confirm)
                .on_input(|v| Message::Telegram(TelegramDriveMsg::E2eeConfirmChanged(v)))
                .on_submit(Message::Telegram(TelegramDriveMsg::SetupE2ee))
                .secure(true)
                .padding([8, 10])
                .size(12)
                .width(Length::FillPortion(1))
                .style(styles::search_input_style(palette));
            let enable_btn = button(
                row![
                    icon_lock().size(13).color(palette.on_accent),
                    text("Ativar E2EE (VGE1)")
                        .size(12)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.on_accent),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([8, 14])
            .style(styles::pill_primary_button(palette))
            .on_press_maybe(
                (!state.e2ee_busy).then_some(Message::Telegram(TelegramDriveMsg::SetupE2ee)),
            );

            column![
                row![
                    icon_shield().size(15).color(palette.accent_primary),
                    text("Criptografia Zero-Knowledge (Argon2id + XChaCha20-Poly1305 em blocos de 512 KiB)")
                        .size(12)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                ]
                .spacing(6)
                .align_y(Center),
                text("A frase-secreta nunca sai do seu dispositivo. Se perdê-la, arquivos criptografados não poderão ser recuperados.")
                    .size(11)
                    .color(palette.text_muted),
                row![pw, confirm, enable_btn].spacing(8).align_y(Center),
            ]
            .spacing(8)
            .into()
        }
        (Some(_), false) => {
            let pw = text_input(
                "Digite sua frase-secreta E2EE para desbloquear...",
                &state.e2ee_passphrase,
            )
            .on_input(|v| Message::Telegram(TelegramDriveMsg::E2eePassphraseChanged(v)))
            .on_submit(Message::Telegram(TelegramDriveMsg::UnlockE2ee))
            .secure(true)
            .padding([8, 10])
            .size(12)
            .width(Length::Fill)
            .style(styles::search_input_style(palette));
            let unlock_btn = button(
                row![
                    icon_lock_open().size(13).color(palette.on_accent),
                    text("Desbloquear E2EE")
                        .size(12)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.on_accent),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([8, 14])
            .style(styles::pill_primary_button(palette))
            .on_press_maybe(
                (!state.e2ee_busy).then_some(Message::Telegram(TelegramDriveMsg::UnlockE2ee)),
            );
            row![
                icon_lock().size(15).color(palette.status_warning),
                pw,
                unlock_btn,
            ]
            .spacing(8)
            .align_y(Center)
            .into()
        }
        (Some(cfg), true) => {
            let enc_on = cfg.encrypt_new_uploads;
            row![
                icon_shield_check().size(16).color(palette.status_success),
                text("E2EE desbloqueada em RAM (VGE1 • Argon2id + XChaCha20-Poly1305)")
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                space::horizontal(),
                button(
                    row![
                        icon_check().size(12).color(if enc_on {
                            palette.status_success
                        } else {
                            palette.text_muted
                        }),
                        text(if enc_on {
                            "Cifrar novos uploads: ON"
                        } else {
                            "Cifrar novos uploads: OFF"
                        })
                        .size(12)
                        .color(palette.text_primary),
                    ]
                    .spacing(5)
                    .align_y(Center),
                )
                .padding([6, 10])
                .style(filter_chip_style(palette, enc_on))
                .on_press(Message::Telegram(TelegramDriveMsg::ToggleEncryptNewUploads)),
                button(
                    row![
                        icon_lock().size(13).color(palette.status_warning),
                        text("Bloquear agora")
                            .size(12)
                            .color(palette.status_warning),
                    ]
                    .spacing(5)
                    .align_y(Center),
                )
                .padding([6, 10])
                .style(styles::ghost_button(palette, 8.0))
                .on_press(Message::Telegram(TelegramDriveMsg::LockE2ee)),
            ]
            .spacing(8)
            .align_y(Center)
            .into()
        }
    };

    container(body)
        .padding([10, 14])
        .width(Length::Fill)
        .style(card_container_style(palette, 12.0))
        .into()
}

/// View funcional completa da aba `Backups` (Fase 3: watcher `notify`, manifesto `redb`, retenção de 5 versões).
fn backups_section_view<'a>(
    state: &'a TelegramDriveState,
    palette: ThemePalette,
    _strings: Strings,
) -> Element<'a, Message> {
    let add_folder_btn = button(
        row![
            icon_folder_plus().size(14).color(palette.on_accent),
            text("Adicionar pasta...")
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.on_accent),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .padding([8, 14])
    .style(styles::pill_primary_button(palette))
    .on_press(Message::Telegram(TelegramDriveMsg::PickBackupFolder));

    let run_all_btn = button(
        row![
            icon_play().size(13).color(palette.accent_primary),
            text("Executar backups agora")
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.accent_primary),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .padding([8, 14])
    .style(filter_chip_style(palette, false))
    .on_press_maybe(
        (!state.backup_folders.is_empty() && state.active_backup.is_none())
            .then_some(Message::Telegram(TelegramDriveMsg::RunAllBackups)),
    );

    let manual_input = text_input(
        "Ou informe o caminho da pasta local (ex.: /home/user/Documentos)",
        &state.backup_manual_path,
    )
    .on_input(|v| Message::Telegram(TelegramDriveMsg::BackupManualPathChanged(v)))
    .on_submit(Message::Telegram(TelegramDriveMsg::AddBackupFolderManual))
    .padding([8, 10])
    .size(12)
    .width(Length::Fill)
    .style(styles::search_input_style(palette));

    let manual_add_btn = button(text("Adicionar").size(12).color(palette.text_primary))
        .padding([8, 12])
        .style(filter_chip_style(palette, false))
        .on_press(Message::Telegram(TelegramDriveMsg::AddBackupFolderManual));

    let mut col = column![
        row![add_folder_btn, run_all_btn, space::horizontal()]
            .spacing(8)
            .align_y(Center),
        row![manual_input, manual_add_btn]
            .spacing(8)
            .align_y(Center),
    ]
    .spacing(12)
    .width(Length::Fill);

    if let Some(prog) = &state.active_backup {
        let banner = container(
            row![
                icon_refresh_cw().size(15).color(palette.accent_primary),
                column![
                    text(format!(
                        "Backup em andamento: {} ({} enviados, {} sem alteração de {} arquivos)",
                        sanitize_single_line(&prog.folder_name),
                        prog.uploaded_files,
                        prog.skipped_files,
                        prog.scanned_files
                    ))
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                    text(sanitize_single_line(&prog.current_file))
                        .size(11)
                        .font(FONT_MONO)
                        .color(palette.text_muted),
                ]
                .spacing(2),
                space::horizontal(),
                button(icon_x().size(14).color(palette.status_error))
                    .padding([5, 7])
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::CancelActiveBackup)),
            ]
            .spacing(10)
            .align_y(Center),
        )
        .padding([10, 14])
        .width(Length::Fill)
        .style(card_container_style(palette, 12.0));
        col = col.push(banner);
    }

    if state.backup_folders.is_empty() {
        col = col.push(
            container(
                column![
                    icon_shield().size(38).color(palette.accent_primary),
                    text("Nenhuma pasta de backup configurada")
                        .size(14)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_primary),
                    text("Adicione pastas locais para sincronização incremental automática via watcher nativo (notify), manifesto journaled em redb e retenção das últimas 5 versões por arquivo.")
                        .size(12)
                        .color(palette.text_muted),
                ]
                .spacing(8)
                .align_x(Center),
            )
            .padding(28)
            .width(Length::Fill)
            .align_x(Center)
            .style(card_container_style(palette, 14.0)),
        );
    } else {
        for folder in &state.backup_folders {
            let fid = folder.id.clone();
            let last_info = match (&folder.last_run_at, &folder.last_status) {
                (Some(ts), Some(st)) => format!(
                    "Último backup: {} • {} ({} arquivos • até {} versões)",
                    format_short_date(*ts),
                    st,
                    folder.last_file_count,
                    folder.max_versions
                ),
                _ => format!(
                    "Aguardando primeira execução • retém até {} versões por arquivo",
                    folder.max_versions
                ),
            };
            let card = container(
                row![
                    icon_folder().size(22).color(palette.accent_primary),
                    column![
                        text(sanitize_single_line(&folder.local_path.to_string_lossy()))
                            .size(13)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_primary),
                        text(format!("Destino na nuvem: {}", folder.cloud_root))
                            .size(11)
                            .font(FONT_MONO)
                            .color(palette.accent_primary),
                        text(last_info).size(11).color(palette.text_muted),
                    ]
                    .spacing(3),
                    space::horizontal(),
                    button(
                        row![
                            icon_check().size(12).color(if folder.watch_changes {
                                palette.status_success
                            } else {
                                palette.text_muted
                            }),
                            text(if folder.watch_changes {
                                "Monitorar: ON"
                            } else {
                                "Monitorar: OFF"
                            })
                            .size(11)
                            .color(palette.text_primary),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([6, 10])
                    .style(filter_chip_style(palette, folder.watch_changes))
                    .on_press(Message::Telegram(
                        TelegramDriveMsg::ToggleBackupWatch(fid.clone(),)
                    )),
                    button(
                        row![
                            icon_play().size(12).color(palette.on_accent),
                            text("Backup agora")
                                .size(11)
                                .font(FONT_UI_SEMIBOLD)
                                .color(palette.on_accent),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([6, 11])
                    .style(styles::pill_primary_button(palette))
                    .on_press_maybe(state.active_backup.is_none().then_some(Message::Telegram(
                        TelegramDriveMsg::RunBackupFolder(fid.clone()),
                    ))),
                    button(icon_trash_2().size(14).color(palette.status_error))
                        .padding([6, 8])
                        .style(styles::ghost_button(palette, 6.0))
                        .on_press(Message::Telegram(TelegramDriveMsg::RemoveBackupFolder(fid))),
                ]
                .spacing(10)
                .align_y(Center),
            )
            .padding([12, 14])
            .width(Length::Fill)
            .style(card_container_style(palette, 12.0));
            col = col.push(card);
        }
    }

    scrollable(col)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Painel inline exibindo as versões históricas retidas de um arquivo de backup.
fn version_history_panel<'a>(
    entry_name: &str,
    versions: &[fm_telegram::BackupVersion],
    palette: ThemePalette,
) -> Element<'a, Message> {
    let mut rows_col = column![
        row![
            icon_clock().size(15).color(palette.accent_primary),
            text(format!(
                "Histórico de versões — {} ({} retidas)",
                sanitize_single_line(entry_name),
                versions.len()
            ))
            .size(12)
            .font(FONT_UI_SEMIBOLD)
            .color(palette.text_primary),
            space::horizontal(),
            button(icon_x().size(13).color(palette.text_muted))
                .padding([3, 5])
                .style(styles::ghost_button(palette, 5.0))
                .on_press(Message::Telegram(TelegramDriveMsg::DismissVersionHistory)),
        ]
        .spacing(8)
        .align_y(Center),
    ]
    .spacing(6);

    for (idx, ver) in versions.iter().enumerate() {
        let ver_clone = ver.clone();
        let name_clone = entry_name.to_owned();
        let tag = if ver.encrypted { " • E2EE" } else { "" };
        rows_col = rows_col.push(
            row![
                text(format!("v{}", versions.len() - idx))
                    .size(11)
                    .font(FONT_MONO)
                    .color(palette.accent_primary),
                text(format!(
                    "{} • {}{tag}",
                    format_short_date(ver.uploaded_at),
                    format_bytes(ver.size_bytes)
                ))
                .size(12)
                .color(palette.text_secondary),
                space::horizontal(),
                button(
                    row![
                        icon_download().size(12).color(palette.accent_primary),
                        text("Baixar versão").size(11).color(palette.accent_primary),
                    ]
                    .spacing(5)
                    .align_y(Center),
                )
                .padding([4, 9])
                .style(filter_chip_style(palette, false))
                .on_press(Message::Telegram(
                    TelegramDriveMsg::DownloadBackupVersion {
                        entry_name: name_clone,
                        version: ver_clone,
                    },
                )),
            ]
            .spacing(10)
            .align_y(Center),
        );
    }

    container(rows_col)
        .padding([10, 14])
        .width(Length::Fill)
        .style(card_container_style(palette, 12.0))
        .into()
}

/// Barra compacta de ações em lote (aparece quando há seleção múltipla ou itens copiados/recortados).
fn selection_action_bar<'a>(
    state: &'a TelegramDriveState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let sel_count = state.selected_ids.len();
    let in_trash = state.section == TelegramSection::Trash;

    let mut bar = row![].spacing(6).align_y(Center);

    if sel_count > 0 {
        let label = if sel_count == 1 {
            "1 selecionado".to_owned()
        } else {
            format!("{sel_count} selecionados")
        };
        bar = bar.push(
            text(label)
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.accent_primary),
        );

        if in_trash {
            bar = bar
                .push(
                    button(
                        row![
                            icon_rotate_ccw().size(12).color(palette.accent_primary),
                            text(strings.tg_restore)
                                .size(11)
                                .color(palette.text_primary),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([5, 9])
                    .style(filter_chip_style(palette, false))
                    .on_press(Message::Telegram(TelegramDriveMsg::RestoreSelected)),
                )
                .push(
                    button(
                        row![
                            icon_trash_2().size(12).color(palette.status_error),
                            text(strings.delete_permanent)
                                .size(11)
                                .color(palette.status_error),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([5, 9])
                    .style(filter_chip_style(palette, false))
                    .on_press(Message::Telegram(
                        TelegramDriveMsg::RequestDeleteSelectedPermanent,
                    )),
                );
        } else {
            bar = bar
                .push(
                    button(
                        row![
                            icon_copy().size(12).color(palette.text_secondary),
                            text(strings.copy).size(11).color(palette.text_primary),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([5, 9])
                    .style(filter_chip_style(palette, false))
                    .on_press(Message::Telegram(TelegramDriveMsg::CopySelected)),
                )
                .push(
                    button(
                        row![
                            icon_scissors().size(12).color(palette.text_secondary),
                            text(strings.cut).size(11).color(palette.text_primary),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([5, 9])
                    .style(filter_chip_style(palette, false))
                    .on_press(Message::Telegram(TelegramDriveMsg::CutSelected)),
                )
                .push(
                    button(
                        row![
                            icon_download().size(12).color(palette.accent_primary),
                            text(strings.tg_download)
                                .size(11)
                                .color(palette.text_primary),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([5, 9])
                    .style(filter_chip_style(palette, false))
                    .on_press(Message::Telegram(TelegramDriveMsg::DownloadSelected)),
                )
                .push(
                    button(
                        row![
                            icon_archive().size(12).color(palette.text_secondary),
                            text(if state.section == TelegramSection::Archived {
                                strings.tg_unarchive
                            } else {
                                strings.tg_archive
                            })
                            .size(11)
                            .color(palette.text_primary),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([5, 9])
                    .style(filter_chip_style(palette, false))
                    .on_press(Message::Telegram(
                        TelegramDriveMsg::SetArchiveSelected(
                            state.section != TelegramSection::Archived,
                        ),
                    )),
                )
                .push(
                    button(
                        row![
                            icon_trash_2().size(12).color(palette.status_error),
                            text(strings.move_to_trash)
                                .size(11)
                                .color(palette.status_error),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([5, 9])
                    .style(filter_chip_style(palette, false))
                    .on_press(Message::Telegram(TelegramDriveMsg::TrashSelected)),
                );
        }
    }

    bar = bar.push(space::horizontal());

    if let Some(cb) = &state.clipboard
        && !cb.entry_ids.is_empty()
        && !in_trash
    {
        let paste_label = match cb.mode {
            TelegramClipboardMode::Copy => format!("{} ({})", strings.paste, cb.entry_ids.len()),
            TelegramClipboardMode::Cut => {
                format!("Mover aqui ({})", cb.entry_ids.len())
            }
        };
        bar = bar.push(
            button(
                row![
                    icon_clipboard_paste().size(12).color(palette.on_accent),
                    text(paste_label)
                        .size(11)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.on_accent),
                ]
                .spacing(5)
                .align_y(Center),
            )
            .padding([5, 11])
            .style(styles::pill_primary_button(palette))
            .on_press(Message::Telegram(TelegramDriveMsg::PasteTelegramClipboard)),
        );
    }

    if sel_count > 0 {
        bar = bar.push(
            button(icon_x().size(13).color(palette.text_muted))
                .padding([4, 6])
                .style(styles::ghost_button(palette, 6.0))
                .on_press(Message::Telegram(TelegramDriveMsg::ClearSelection)),
        );
    }

    container(bar)
        .padding([6, 12])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                a: 0.08,
                ..palette.accent_primary
            })),
            border: Border {
                color: Color {
                    a: 0.32,
                    ..palette.accent_primary
                },
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        })
        .into()
}

#[allow(clippy::too_many_arguments)]
fn drive_file_card<'a>(
    entry: &CloudEntry,
    thumb: Option<image::Handle>,
    in_trash: bool,
    is_selected: bool,
    is_cut: bool,
    ctrl_held: bool,
    shift_held: bool,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let entry_id = entry.id.clone();
    let entry_name = sanitize_single_line(&entry.name);
    let is_folder = entry.is_folder();

    let (type_icon, type_color): (Element<'a, Message>, Color) =
        entry_type_icon(entry, 15.0, palette);

    let star_btn = button(icon_star().size(13).color(if entry.starred {
        Color::from_rgb8(0xF5, 0x9E, 0x0B)
    } else {
        palette.text_muted
    }))
    .padding([3, 4])
    .style(styles::ghost_button(palette, 6.0))
    .on_press(Message::Telegram(TelegramDriveMsg::ToggleStar(
        entry_id.clone(),
    )));

    let mut top_row = row![].spacing(5).align_y(Center);
    if is_selected {
        top_row = top_row.push(
            container(icon_check().size(10).color(palette.on_accent))
                .width(Length::Fixed(16.0))
                .height(Length::Fixed(16.0))
                .align_x(Center)
                .align_y(Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(palette.accent_primary)),
                    border: Border {
                        radius: 999.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
    }
    top_row = top_row
        .push(type_icon)
        .push(
            text(truncate_label(
                &entry_name,
                if is_selected { 14 } else { 17 },
            ))
            .size(12)
            .font(FONT_UI_SEMIBOLD)
            .color(if is_cut {
                palette.text_muted
            } else {
                palette.text_primary
            })
            .wrapping(text::Wrapping::None),
        )
        .push(space::horizontal());
    if entry.enc.is_some() {
        top_row = top_row.push(with_tooltip(
            icon_lock().size(12).color(palette.status_success),
            "Criptografado ponta-a-ponta (E2EE VGE1)",
            tooltip::Position::Top,
            palette,
        ));
    }
    top_row = top_row.push(star_btn);

    let preview_box: Element<'a, Message> = if let Some(handle) = thumb {
        container(
            image(handle)
                .width(Length::Fill)
                .height(Length::Fixed(116.0))
                .content_fit(ContentFit::Cover),
        )
        .width(Length::Fill)
        .height(Length::Fixed(116.0))
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(palette.canvas)),
            border: Border {
                color: palette.border,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        })
        .into()
    } else {
        let big_icon: Element<'a, Message> = if is_folder {
            icon_folder().size(42).color(palette.accent_primary).into()
        } else {
            entry_type_icon(entry, 38.0, palette).0
        };
        container(big_icon)
            .width(Length::Fill)
            .height(Length::Fixed(116.0))
            .align_x(Center)
            .align_y(Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(Color {
                    a: 0.08,
                    ..type_color
                })),
                border: Border {
                    color: palette.border,
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..Default::default()
            })
            .into()
    };

    let size_txt = if is_folder {
        strings.dir_badge.to_owned()
    } else {
        format_bytes(entry.size_bytes).to_string()
    };
    let date_txt = format_short_date(entry.uploaded_at);

    let mut actions = row![].spacing(2).align_y(Center);
    if in_trash {
        actions = actions
            .push(with_tooltip(
                button(icon_rotate_ccw().size(12).color(palette.accent_primary))
                    .padding([3, 5])
                    .style(styles::ghost_button(palette, 5.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::RestoreFromTrash(
                        entry_id.clone(),
                    ))),
                strings.tg_restore,
                tooltip::Position::Top,
                palette,
            ))
            .push(with_tooltip(
                button(icon_trash_2().size(12).color(palette.status_error))
                    .padding([3, 5])
                    .style(styles::ghost_button(palette, 5.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::RequestDeletePermanent(
                        entry_id.clone(),
                        entry_name.clone(),
                    ))),
                strings.delete_permanent,
                tooltip::Position::Top,
                palette,
            ));
    } else {
        if !is_folder {
            actions = actions.push(with_tooltip(
                button(icon_download().size(12).color(palette.accent_primary))
                    .padding([3, 5])
                    .style(styles::ghost_button(palette, 5.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::DownloadEntry(
                        entry_id.clone(),
                    ))),
                strings.tg_download,
                tooltip::Position::Top,
                palette,
            ));
            if entry.folder_path.starts_with("/Backups") {
                actions = actions.push(with_tooltip(
                    button(icon_clock().size(12).color(palette.text_muted))
                        .padding([3, 5])
                        .style(styles::ghost_button(palette, 5.0))
                        .on_press(Message::Telegram(TelegramDriveMsg::InspectEntryVersions {
                            entry_id: entry_id.clone(),
                            entry_name: entry_name.clone(),
                        })),
                    "Versões anteriores",
                    tooltip::Position::Top,
                    palette,
                ));
            }
        }
        actions = actions
            .push(with_tooltip(
                button(icon_pencil().size(12).color(palette.text_muted))
                    .padding([3, 5])
                    .style(styles::ghost_button(palette, 5.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::OpenRenameDialog(
                        entry_id.clone(),
                        entry_name.clone(),
                    ))),
                strings.rename,
                tooltip::Position::Top,
                palette,
            ))
            .push(with_tooltip(
                button(icon_archive().size(12).color(palette.text_muted))
                    .padding([3, 5])
                    .style(styles::ghost_button(palette, 5.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::ToggleArchive(
                        entry_id.clone(),
                    ))),
                if entry.archived {
                    strings.tg_unarchive
                } else {
                    strings.tg_archive
                },
                tooltip::Position::Top,
                palette,
            ))
            .push(with_tooltip(
                button(icon_trash_2().size(12).color(palette.text_muted))
                    .padding([3, 5])
                    .style(styles::ghost_button(palette, 5.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::MoveToTrash(
                        entry_id.clone(),
                    ))),
                strings.move_to_trash,
                tooltip::Position::Top,
                palette,
            ));
    }

    let footer = row![
        text(size_txt).size(11).color(palette.text_muted),
        space::horizontal(),
        text(date_txt).size(11).color(palette.text_muted),
    ]
    .align_y(Center);

    let card_inner = column![
        top_row,
        preview_box,
        footer,
        row![space::horizontal(), actions],
    ]
    .spacing(8);

    let card_box = container(card_inner)
        .width(Length::Fixed(TG_GRID_CARD_W))
        .height(Length::Fixed(TG_GRID_CARD_H))
        .padding(10)
        .style(move |_| {
            let bg = if is_selected {
                Color {
                    a: 0.11,
                    ..palette.accent_primary
                }
            } else if is_cut {
                Color {
                    a: 0.55,
                    ..palette.surface_lowest
                }
            } else {
                palette.surface_lowest
            };
            container::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    color: if is_selected {
                        palette.accent_primary
                    } else if is_cut {
                        palette.text_muted
                    } else {
                        palette.border
                    },
                    width: if is_selected { 2.0 } else { 1.0 },
                    radius: 14.0.into(),
                },
                shadow: Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.04),
                    offset: Vector::new(0.0, 2.0),
                    blur_radius: 8.0,
                },
                ..Default::default()
            }
        });

    let click_id = entry_id.clone();
    mouse_area(card_box)
        .on_press(Message::Telegram(TelegramDriveMsg::EntryClicked {
            entry_id: click_id,
            ctrl: ctrl_held,
            shift: shift_held,
        }))
        .on_right_press(Message::OpenTelegramEntryContextMenu(entry_id))
        .into()
}

#[allow(clippy::too_many_arguments)]
fn drive_list_row<'a>(
    entry: &CloudEntry,
    in_trash: bool,
    is_selected: bool,
    is_cut: bool,
    ctrl_held: bool,
    shift_held: bool,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let entry_id = entry.id.clone();
    let name = sanitize_single_line(&entry.name);
    let is_folder = entry.is_folder();
    let (icon, _) = entry_type_icon(entry, 16.0, palette);

    let size_txt = if is_folder {
        "—".to_owned()
    } else {
        format_bytes(entry.size_bytes).to_string()
    };

    let mut r = row![].spacing(8).align_y(Center);
    if is_selected {
        r = r.push(
            container(icon_check().size(10).color(palette.on_accent))
                .width(Length::Fixed(16.0))
                .height(Length::Fixed(16.0))
                .align_x(Center)
                .align_y(Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(palette.accent_primary)),
                    border: Border {
                        radius: 999.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
    }
    r = r
        .push(icon)
        .push(
            text(name.clone())
                .size(13)
                .font(FONT_UI_SEMIBOLD)
                .color(if is_cut {
                    palette.text_muted
                } else {
                    palette.text_primary
                }),
        )
        .push(space::horizontal())
        .push(
            text(size_txt)
                .size(12)
                .font(FONT_MONO)
                .color(palette.text_muted),
        )
        .push(Space::new().width(Length::Fixed(14.0)))
        .push(
            text(format_short_date(entry.uploaded_at))
                .size(12)
                .color(palette.text_muted),
        )
        .push(Space::new().width(Length::Fixed(10.0)));

    if in_trash {
        r = r
            .push(
                button(
                    text(strings.tg_restore)
                        .size(11)
                        .color(palette.accent_primary),
                )
                .padding([4, 8])
                .style(styles::ghost_button(palette, 6.0))
                .on_press(Message::Telegram(TelegramDriveMsg::RestoreFromTrash(
                    entry_id.clone(),
                ))),
            )
            .push(
                button(icon_trash_2().size(13).color(palette.status_error))
                    .padding([4, 6])
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::RequestDeletePermanent(
                        entry_id.clone(),
                        name,
                    ))),
            );
    } else {
        if !is_folder {
            r = r.push(
                button(icon_download().size(14).color(palette.accent_primary))
                    .padding([4, 6])
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::DownloadEntry(
                        entry_id.clone(),
                    ))),
            );
        }
        r = r
            .push(
                button(icon_star().size(14).color(if entry.starred {
                    Color::from_rgb8(0xF5, 0x9E, 0x0B)
                } else {
                    palette.text_muted
                }))
                .padding([4, 6])
                .style(styles::ghost_button(palette, 6.0))
                .on_press(Message::Telegram(TelegramDriveMsg::ToggleStar(
                    entry_id.clone(),
                ))),
            )
            .push(
                button(icon_trash_2().size(14).color(palette.text_muted))
                    .padding([4, 6])
                    .style(styles::ghost_button(palette, 6.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::MoveToTrash(
                        entry_id.clone(),
                    ))),
            );
    }

    let row_box = container(r)
        .padding([7, 12])
        .width(Length::Fill)
        .height(Length::Fixed(TG_LIST_ROW_H))
        .align_y(Center)
        .style(move |_| {
            let bg = if is_selected {
                Color {
                    a: 0.11,
                    ..palette.accent_primary
                }
            } else if is_cut {
                Color {
                    a: 0.55,
                    ..palette.surface_lowest
                }
            } else {
                palette.surface_lowest
            };
            container::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    color: if is_selected {
                        palette.accent_primary
                    } else if is_cut {
                        palette.text_muted
                    } else {
                        palette.border
                    },
                    width: if is_selected { 1.5 } else { 1.0 },
                    radius: 10.0.into(),
                },
                ..Default::default()
            }
        });

    let click_id = entry_id.clone();
    mouse_area(row_box)
        .on_press(Message::Telegram(TelegramDriveMsg::EntryClicked {
            entry_id: click_id,
            ctrl: ctrl_held,
            shift: shift_held,
        }))
        .on_right_press(Message::OpenTelegramEntryContextMenu(entry_id))
        .into()
}

fn inline_dialog_banner<'a>(
    dialog: &'a TelegramInlineDialog,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    match dialog {
        TelegramInlineDialog::NewFolder { name } => {
            let input = text_input(strings.tg_new_folder, name)
                .on_input(|v| Message::Telegram(TelegramDriveMsg::DialogInputChanged(v)))
                .on_submit(Message::Telegram(TelegramDriveMsg::ConfirmInlineDialog))
                .padding([7, 10])
                .size(13)
                .width(Length::Fill)
                .style(styles::search_input_style(palette));
            container(
                row![
                    icon_folder_plus().size(16).color(palette.accent_primary),
                    input,
                    button(text(strings.create).size(12).color(palette.on_accent))
                        .padding([7, 14])
                        .style(styles::pill_primary_button(palette))
                        .on_press(Message::Telegram(TelegramDriveMsg::ConfirmInlineDialog)),
                    button(text(strings.cancel).size(12).color(palette.text_secondary))
                        .padding([7, 10])
                        .style(styles::ghost_button(palette, 8.0))
                        .on_press(Message::Telegram(TelegramDriveMsg::DismissInlineDialog)),
                ]
                .spacing(8)
                .align_y(Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(card_container_style(palette, 10.0))
            .into()
        }
        TelegramInlineDialog::Rename { name, .. } => {
            let input = text_input(strings.rename, name)
                .on_input(|v| Message::Telegram(TelegramDriveMsg::DialogInputChanged(v)))
                .on_submit(Message::Telegram(TelegramDriveMsg::ConfirmInlineDialog))
                .padding([7, 10])
                .size(13)
                .width(Length::Fill)
                .style(styles::search_input_style(palette));
            container(
                row![
                    icon_pencil().size(15).color(palette.accent_primary),
                    input,
                    button(text(strings.confirm).size(12).color(palette.on_accent))
                        .padding([7, 14])
                        .style(styles::pill_primary_button(palette))
                        .on_press(Message::Telegram(TelegramDriveMsg::ConfirmInlineDialog)),
                    button(text(strings.cancel).size(12).color(palette.text_secondary))
                        .padding([7, 10])
                        .style(styles::ghost_button(palette, 8.0))
                        .on_press(Message::Telegram(TelegramDriveMsg::DismissInlineDialog)),
                ]
                .spacing(8)
                .align_y(Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(card_container_style(palette, 10.0))
            .into()
        }
        TelegramInlineDialog::ManualUpload { path } => {
            let input = text_input("/caminho/completo/do/arquivo.ext", path)
                .on_input(|v| Message::Telegram(TelegramDriveMsg::DialogInputChanged(v)))
                .on_submit(Message::Telegram(TelegramDriveMsg::ConfirmInlineDialog))
                .padding([7, 10])
                .size(13)
                .width(Length::Fill)
                .style(styles::search_input_style(palette));
            container(
                row![
                    icon_upload().size(15).color(palette.accent_primary),
                    input,
                    button(text("Enviar").size(12).color(palette.on_accent))
                        .padding([7, 14])
                        .style(styles::pill_primary_button(palette))
                        .on_press(Message::Telegram(TelegramDriveMsg::ConfirmInlineDialog)),
                    button(text(strings.cancel).size(12).color(palette.text_secondary))
                        .padding([7, 10])
                        .style(styles::ghost_button(palette, 8.0))
                        .on_press(Message::Telegram(TelegramDriveMsg::DismissInlineDialog)),
                ]
                .spacing(8)
                .align_y(Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(card_container_style(palette, 10.0))
            .into()
        }
        TelegramInlineDialog::ConfirmDelete { name, .. } => container(
            row![
                icon_trash_2().size(16).color(palette.status_error),
                text(format!("Excluir permanentemente \"{name}\" do Telegram?"))
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                space::horizontal(),
                button(text(strings.delete_permanent).size(12).color(Color::WHITE))
                    .padding([7, 12])
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(palette.status_error)),
                        text_color: Color::WHITE,
                        border: Border {
                            radius: 8.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_press(Message::Telegram(TelegramDriveMsg::ConfirmDeletePermanent)),
                button(text(strings.cancel).size(12).color(palette.text_secondary))
                    .padding([7, 10])
                    .style(styles::ghost_button(palette, 8.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::DismissInlineDialog)),
            ]
            .spacing(8)
            .align_y(Center),
        )
        .padding([10, 12])
        .width(Length::Fill)
        .style(card_container_style(palette, 10.0))
        .into(),
        TelegramInlineDialog::ConfirmDeleteMany { entry_ids } => container(
            row![
                icon_trash_2().size(16).color(palette.status_error),
                text(format!(
                    "Excluir permanentemente {} itens selecionados do Telegram?",
                    entry_ids.len()
                ))
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary),
                space::horizontal(),
                button(text(strings.delete_permanent).size(12).color(Color::WHITE))
                    .padding([7, 12])
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(palette.status_error)),
                        text_color: Color::WHITE,
                        border: Border {
                            radius: 8.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_press(Message::Telegram(TelegramDriveMsg::ConfirmDeletePermanent)),
                button(text(strings.cancel).size(12).color(palette.text_secondary))
                    .padding([7, 10])
                    .style(styles::ghost_button(palette, 8.0))
                    .on_press(Message::Telegram(TelegramDriveMsg::DismissInlineDialog)),
            ]
            .spacing(8)
            .align_y(Center),
        )
        .padding([10, 12])
        .width(Length::Fill)
        .style(card_container_style(palette, 10.0))
        .into(),
    }
}

fn type_filter_chip<'a>(
    state: &'a TelegramDriveState,
    kind: TelegramTypeFilter,
    label: &'a str,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let active = state.type_filter == kind;
    let mut r = row![].spacing(5).align_y(Center);
    if active {
        r = r.push(icon_check().size(12).color(palette.accent_primary));
    }
    r = r.push(
        text(label)
            .size(12)
            .font(if active { FONT_UI_SEMIBOLD } else { FONT_UI })
            .color(if active {
                palette.accent_primary
            } else {
                palette.text_primary
            }),
    );
    button(r)
        .padding([5, 12])
        .style(filter_chip_style(palette, active))
        .on_press(Message::Telegram(TelegramDriveMsg::SelectTypeFilter(kind)))
        .into()
}

fn section_mini_chip<'a>(
    state: &'a TelegramDriveState,
    sec: TelegramSection,
    label: &'a str,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let active = state.section == sec;
    button(
        text(label)
            .size(11)
            .font(if active { FONT_UI_SEMIBOLD } else { FONT_UI })
            .color(if active {
                palette.accent_primary
            } else {
                palette.text_secondary
            }),
    )
    .padding([4, 9])
    .style(filter_chip_style(palette, active))
    .on_press(Message::Telegram(TelegramDriveMsg::SelectSection(sec)))
    .into()
}

fn entry_type_icon<'a>(
    entry: &CloudEntry,
    size: f32,
    palette: ThemePalette,
) -> (Element<'a, Message>, Color) {
    if entry.is_folder() {
        return (
            icon_folder()
                .size(size)
                .color(palette.accent_primary)
                .into(),
            palette.accent_primary,
        );
    }
    match classify_entry_type(entry) {
        TelegramTypeFilter::Images => {
            let c = Color::from_rgb8(0xE1, 0x1D, 0x48);
            (icon_image().size(size).color(c).into(), c)
        }
        TelegramTypeFilter::Videos => {
            let c = Color::from_rgb8(0xDC, 0x26, 0x26);
            (icon_video().size(size).color(c).into(), c)
        }
        TelegramTypeFilter::Audio => {
            let c = Color::from_rgb8(0x7C, 0x3A, 0xED);
            (icon_music().size(size).color(c).into(), c)
        }
        TelegramTypeFilter::Documents => {
            let c = Color::from_rgb8(0x25, 0x63, 0xEB);
            (icon_file_text().size(size).color(c).into(), c)
        }
        TelegramTypeFilter::All => (
            icon_file().size(size).color(palette.text_secondary).into(),
            palette.text_secondary,
        ),
    }
}

fn format_short_date(ts: i64) -> String {
    DateTime::from_timestamp(ts, 0)
        .map(|utc| utc.with_timezone(&Local).format("%d/%m/%Y").to_string())
        .unwrap_or_else(|| "—".to_owned())
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

fn error_pill<'a>(msg: &str, palette: ThemePalette) -> Element<'a, Message> {
    container(text(msg.to_owned()).size(12).color(palette.status_error))
        .padding([8, 12])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                a: 0.12,
                ..palette.status_error
            })),
            border: Border {
                color: palette.status_error,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        })
        .into()
}

fn status_badge<'a>(label: &str, color: Color, _palette: ThemePalette) -> Element<'a, Message> {
    container(text(label.to_owned()).size(11).font(FONT_MONO).color(color))
        .padding([4, 10])
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.12, ..color })),
            border: Border {
                color: Color { a: 0.4, ..color },
                width: 1.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        })
        .into()
}

/// Canvas nativo Iced para desenhar o QR Code de login do Telegram com nitidez perfeita.
struct QrCanvas {
    payload: QrLoginPayload,
}

impl canvas::Program<Message> for QrCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color::WHITE);

        let n = self.payload.width;
        if n == 0 {
            return vec![frame.into_geometry()];
        }
        let side = bounds.width.min(bounds.height);
        let cell = side / n as f32;
        let offset_x = (bounds.width - side) * 0.5;
        let offset_y = (bounds.height - side) * 0.5;

        for y in 0..n {
            for x in 0..n {
                if self
                    .payload
                    .modules
                    .get(y * n + x)
                    .copied()
                    .unwrap_or(false)
                {
                    let rect = Path::rectangle(
                        Point::new(offset_x + x as f32 * cell, offset_y + y as f32 * cell),
                        Size::new(cell.ceil(), cell.ceil()),
                    );
                    frame.fill(&rect, Color::from_rgb8(0x0F, 0x17, 0x2A));
                }
            }
        }
        vec![frame.into_geometry()]
    }
}

fn card_container_style(
    palette: ThemePalette,
    radius: f32,
) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(palette.surface_lowest)),
        border: Border {
            color: palette.border,
            width: 1.0,
            radius: radius.into(),
        },
        ..Default::default()
    }
}

fn drive_surface_card_style(palette: ThemePalette) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(palette.surface_lowest)),
        border: Border {
            color: palette.border,
            width: 1.0,
            radius: 16.0.into(),
        },
        ..Default::default()
    }
}

fn new_drive_button_style(
    palette: ThemePalette,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => palette.surface_high,
            _ => palette.surface_lowest,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: palette.text_primary,
            border: Border {
                color: palette.border,
                width: 1.0,
                radius: 14.0.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.08),
                offset: Vector::new(0.0, 2.0),
                blur_radius: 6.0,
            },
            ..Default::default()
        }
    }
}

fn drive_nav_pill_style(
    palette: ThemePalette,
    active: bool,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if active {
            Some(Background::Color(Color {
                a: 0.16,
                ..palette.accent_primary
            }))
        } else if matches!(status, button::Status::Hovered) {
            Some(Background::Color(palette.surface_high))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: if active {
                palette.accent_primary
            } else {
                palette.text_primary
            },
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

fn filter_chip_style(
    palette: ThemePalette,
    active: bool,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if active {
            Color {
                a: 0.16,
                ..palette.accent_primary
            }
        } else if matches!(status, button::Status::Hovered) {
            palette.surface_high
        } else {
            palette.surface_lowest
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active {
                palette.accent_primary
            } else {
                palette.text_primary
            },
            border: Border {
                color: if active {
                    Color {
                        a: 0.45,
                        ..palette.accent_primary
                    }
                } else {
                    palette.border
                },
                width: 1.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        }
    }
}

fn search_pill_style(palette: ThemePalette) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(palette.canvas)),
        border: Border {
            color: palette.border,
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

fn borderless_input_style(
    palette: ThemePalette,
) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, _| text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        icon: palette.text_muted,
        placeholder: palette.text_muted,
        value: palette.text_primary,
        selection: Color {
            a: 0.3,
            ..palette.accent_primary
        },
    }
}

#[derive(Debug, Clone, Copy)]
struct TgMarqueeDrag {
    anchor_screen: Point,
    last_screen: Point,
    anchor_content_x: f32,
    anchor_content_y: f32,
    current_content_x: f32,
    current_content_y: f32,
    additive: bool,
    activated: bool,
}

#[derive(Default)]
struct TgMarqueeState {
    drag: Option<TgMarqueeDrag>,
    ctrl_held: bool,
    shift_held: bool,
}

/// Wrapper que captura arraste com botão esquerdo em área vazia do Telegram Drive para seleção em caixa
/// (marquee) e clique direito em área vazia para abrir o menu de contexto do fundo.
struct TelegramMarqueeSelect<'a> {
    content: Element<'a, Message>,
    enabled: bool,
    scroll_y: f32,
    accent: Color,
}

impl Widget<Message, iced::Theme, iced::Renderer> for TelegramMarqueeSelect<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<TgMarqueeState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(TgMarqueeState::default())
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );

        let state = tree.state.downcast_ref::<TgMarqueeState>();
        if let Some(drag) = state.drag
            && drag.activated
        {
            let bounds = layout.bounds();
            let current_content_y = ((drag.last_screen.y - bounds.y) + self.scroll_y).max(0.0);
            let x0 = bounds.x + drag.anchor_content_x;
            let x1 = bounds.x + drag.current_content_x;
            let y0 = bounds.y + drag.anchor_content_y - self.scroll_y;
            let y1 = bounds.y + current_content_y - self.scroll_y;
            let raw_rect = Rectangle {
                x: x0.min(x1),
                y: y0.min(y1),
                width: (x1 - x0).abs().max(1.0),
                height: (y1 - y0).abs().max(1.0),
            };
            if let Some(visible_rect) = raw_rect.intersection(&bounds) {
                renderer.with_layer(bounds, |renderer| {
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: visible_rect,
                            border: Border {
                                color: self.accent,
                                width: 1.5,
                                radius: 3.0.into(),
                            },
                            ..renderer::Quad::default()
                        },
                        Background::Color(Color {
                            a: 0.14,
                            ..self.accent
                        }),
                    );
                });
            }
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<TgMarqueeState>();
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) => {
                state.ctrl_held = mods.control();
                state.shift_held = mods.shift();
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                if matches!(key, keyboard::Key::Named(keyboard::key::Named::Control))
                    || modifiers.control()
                {
                    state.ctrl_held = true;
                }
                if matches!(key, keyboard::Key::Named(keyboard::key::Named::Shift))
                    || modifiers.shift()
                {
                    state.shift_held = true;
                }
            }
            Event::Keyboard(keyboard::Event::KeyReleased { key, modifiers, .. }) => {
                state.ctrl_held =
                    if matches!(key, keyboard::Key::Named(keyboard::key::Named::Control)) {
                        false
                    } else {
                        modifiers.control()
                    };
                state.shift_held =
                    if matches!(key, keyboard::Key::Named(keyboard::key::Named::Shift)) {
                        false
                    } else {
                        modifiers.shift()
                    };
            }
            Event::Window(iced::window::Event::Unfocused) => {
                state.ctrl_held = false;
                state.shift_held = false;
                state.drag = None;
            }
            _ => {}
        }

        let was_captured = shell.is_event_captured();
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let child_captured = !was_captured && shell.is_event_captured();

        if !self.enabled {
            state.drag = None;
            return;
        }

        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if !child_captured
                    && !shell.is_event_captured()
                    && cursor.position_over(bounds).is_some()
                {
                    shell.publish(Message::OpenTelegramBackgroundContextMenu);
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if !child_captured
                    && !shell.is_event_captured()
                    && let Some(pos) = cursor.position_over(bounds)
                {
                    let content_x = (pos.x - bounds.x).clamp(0.0, bounds.width);
                    let content_y = ((pos.y - bounds.y) + self.scroll_y).max(0.0);
                    state.drag = Some(TgMarqueeDrag {
                        anchor_screen: pos,
                        last_screen: pos,
                        anchor_content_x: content_x,
                        anchor_content_y: content_y,
                        current_content_x: content_x,
                        current_content_y: content_y,
                        additive: state.ctrl_held || state.shift_held,
                        activated: false,
                    });
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(drag) = state.drag.as_mut() {
                    let content_x = (position.x - bounds.x).clamp(0.0, bounds.width);
                    let content_y = ((position.y - bounds.y) + self.scroll_y).max(0.0);
                    drag.last_screen = *position;
                    drag.current_content_x = content_x;
                    drag.current_content_y = content_y;
                    let dist = (position.x - drag.anchor_screen.x)
                        .hypot(position.y - drag.anchor_screen.y);
                    if drag.activated || dist >= 4.0 {
                        let is_initial = !drag.activated;
                        drag.activated = true;
                        let x0 = drag.anchor_content_x.min(drag.current_content_x);
                        let y0 = drag.anchor_content_y.min(drag.current_content_y);
                        let w = (drag.current_content_x - drag.anchor_content_x)
                            .abs()
                            .max(1.0);
                        let h = (drag.current_content_y - drag.anchor_content_y)
                            .abs()
                            .max(1.0);
                        shell.publish(Message::Telegram(TelegramDriveMsg::MarqueeSelect {
                            rect_x: x0,
                            rect_y: y0,
                            rect_w: w,
                            rect_h: h,
                            viewport_width: bounds.width,
                            additive: drag.additive,
                            is_initial,
                        }));
                        shell.request_redraw();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(drag) = state.drag.take() {
                    if drag.activated {
                        shell.publish(Message::Telegram(TelegramDriveMsg::MarqueeFinished));
                    } else if !drag.additive {
                        shell.publish(Message::Telegram(TelegramDriveMsg::ClearSelection));
                    }
                    shell.request_redraw();
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<TgMarqueeState>();
        if state.drag.is_some_and(|d| d.activated) {
            return mouse::Interaction::Crosshair;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
