use std::path::{Path, PathBuf};

use fm_core::{Strings, VaultAutoLock, evaluate_password_strength};
use fm_theme::{
    FONT_MONO, FONT_MONO_BOLD, FONT_UI, FONT_UI_BOLD, FONT_UI_SEMIBOLD, ThemePalette, styles,
};
use iced::Alignment::Center;
use iced::widget::{
    Space, button, checkbox, column, container, mouse_area, opaque, row, text, text_input,
};
use iced::{Border, Color, Element, Length};
use lucide_icons::iced::{
    icon_arrow_left, icon_eye, icon_eye_off, icon_lock, icon_shield_check, icon_x,
};

use super::{sanitize_single_line, with_tooltip, wrap_text_input_context_menu};
use crate::app::{App, Message, SplitPane, TextInputTarget};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultModalKind {
    CreateNew { parent_dir: PathBuf },
    EncryptFolder { source_dir: PathBuf },
    ChangePassword { vault_root: PathBuf },
}

#[derive(Debug, Clone)]
pub enum VaultModalMsg {
    Close,
    NameChanged(String),
    CurrentPasswordChanged(String),
    PasswordChanged(String),
    ConfirmPasswordChanged(String),
    ToggleShowPasswords,
    SelectAutoLock(VaultAutoLock),
    ToggleRemoveSource(bool),
    Submit,
}

#[derive(Debug, Clone)]
pub struct VaultModalState {
    pub kind: VaultModalKind,
    pub vault_name: String,
    pub current_password: String,
    pub password: String,
    pub confirm_password: String,
    pub auto_lock: VaultAutoLock,
    pub remove_source: bool,
    pub show_passwords: bool,
    pub error_message: Option<String>,
    pub busy: bool,
}

impl VaultModalState {
    pub fn new_create(parent_dir: PathBuf) -> Self {
        Self {
            kind: VaultModalKind::CreateNew { parent_dir },
            vault_name: "Cofre_Privado.vault".to_owned(),
            current_password: String::new(),
            password: String::new(),
            confirm_password: String::new(),
            auto_lock: VaultAutoLock::Minutes5,
            remove_source: false,
            show_passwords: false,
            error_message: None,
            busy: false,
        }
    }

    pub fn new_encrypt_folder(source_dir: PathBuf) -> Self {
        let base_name = source_dir
            .file_name()
            .map(|n| format!("{}.vault", n.to_string_lossy()))
            .unwrap_or_else(|| "Cofre.vault".to_owned());
        Self {
            kind: VaultModalKind::EncryptFolder { source_dir },
            vault_name: base_name,
            current_password: String::new(),
            password: String::new(),
            confirm_password: String::new(),
            auto_lock: VaultAutoLock::Minutes5,
            remove_source: false,
            show_passwords: false,
            error_message: None,
            busy: false,
        }
    }

    pub fn new_change_password(vault_root: PathBuf) -> Self {
        let name = vault_root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Vault".to_owned());
        Self {
            kind: VaultModalKind::ChangePassword { vault_root },
            vault_name: name,
            current_password: String::new(),
            password: String::new(),
            confirm_password: String::new(),
            auto_lock: VaultAutoLock::Minutes5,
            remove_source: false,
            show_passwords: false,
            error_message: None,
            busy: false,
        }
    }
}

pub fn vault_unlock_input_id() -> iced::widget::Id {
    iced::widget::Id::new("vagnarok-vault-unlock-pw")
}

/// Tela de autenticação exibida diretamente no canvas quando o usuário acessa um cofre bloqueado.
pub fn vault_locked_canvas_view<'a>(
    app: &'a App,
    pane: SplitPane,
    vault_root: &'a Path,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let vault_name = vault_root
        .file_name()
        .map(|n| sanitize_single_line(&n.to_string_lossy()))
        .unwrap_or_else(|| "Vault".to_owned());
    let pw_val = app
        .vault_unlock_drafts
        .get(vault_root)
        .map(String::as_str)
        .unwrap_or("");
    let is_invalid = app.vault_unlock_error.as_deref() == Some(vault_root);
    let root_owned = vault_root.to_path_buf();
    let root_submit = vault_root.to_path_buf();
    let amber = Color::from_rgb8(217, 119, 6);
    let amber_bg = Color { a: 0.12, ..amber };
    let amber_border = Color { a: 0.35, ..amber };

    let header = column![
        container(icon_lock().size(24).color(amber))
            .width(54)
            .height(54)
            .align_x(Center)
            .align_y(Center)
            .style(move |_| styles::panel_surface(amber_bg, amber_border, 14.0)),
        text(strings.vault_locked_label)
            .size(17)
            .font(FONT_UI_BOLD)
            .color(palette.text_primary),
        container(
            text(sanitize_single_line(&vault_name))
                .size(12)
                .font(FONT_MONO_BOLD)
                .color(palette.text_secondary),
        )
        .padding([3, 10])
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 9999.0)),
        text(strings.vault_unlock_hint)
            .size(12)
            .font(FONT_UI)
            .color(palette.text_secondary)
            .align_x(Center),
    ]
    .spacing(8)
    .align_x(Center);

    let pw_input = wrap_text_input_context_menu(
        text_input(strings.vault_password_placeholder, pw_val)
            .id(vault_unlock_input_id())
            .secure(!app.vault_unlock_show_pw)
            .on_input(move |v| Message::VaultUnlockDraftChanged {
                vault_root: root_owned.clone(),
                value: v,
            })
            .on_submit(Message::VaultUnlockSubmit(root_submit.clone()))
            .size(13)
            .font(FONT_UI)
            .padding([8, 10])
            .style(styles::search_input_style(palette))
            .into(),
        app.main_window_id,
        TextInputTarget::VaultUnlockInput(vault_root.to_path_buf()),
        pw_val.to_owned(),
    );

    let eye_btn = button(if app.vault_unlock_show_pw {
        icon_eye_off().size(15).color(palette.text_secondary)
    } else {
        icon_eye().size(15).color(palette.text_secondary)
    })
    .padding([6, 8])
    .style(styles::ghost_button(palette, 8.0))
    .on_press(Message::VaultUnlockToggleShowPw);

    let pw_box = container(row![pw_input, eye_btn].spacing(4).align_y(Center))
        .padding([2, 4])
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 9.0));

    let mut card_col = column![header, pw_box].spacing(14);

    if is_invalid {
        card_col = card_col.push(
            container(
                text(strings.vault_invalid_password)
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.status_error),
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
            }),
        );
    }

    let autolock_row = row![
        text(strings.vault_autolock_label)
            .size(12)
            .font(FONT_UI)
            .color(palette.text_secondary),
        Space::new().width(Length::Fill),
        autolock_chip(
            strings.vault_autolock_5m,
            VaultAutoLock::Minutes5,
            app.vault_unlock_autolock,
            palette,
            Message::VaultUnlockSelectAutoLock(VaultAutoLock::Minutes5),
        ),
        autolock_chip(
            strings.vault_autolock_15m,
            VaultAutoLock::Minutes15,
            app.vault_unlock_autolock,
            palette,
            Message::VaultUnlockSelectAutoLock(VaultAutoLock::Minutes15),
        ),
        autolock_chip(
            strings.vault_autolock_close,
            VaultAutoLock::OnClose,
            app.vault_unlock_autolock,
            palette,
            Message::VaultUnlockSelectAutoLock(VaultAutoLock::OnClose),
        ),
    ]
    .spacing(5)
    .align_y(Center);

    let parent_fallback = vault_root
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| app.places.home.clone());

    let actions = row![
        button(
            row![
                icon_arrow_left().size(14).color(palette.text_secondary),
                text(strings.go_back).size(12.5).font(FONT_UI_SEMIBOLD),
            ]
            .spacing(6)
            .align_y(Center),
        )
        .padding([9, 14])
        .style(styles::pill_secondary_button(palette))
        .on_press(Message::NavigateTo(parent_fallback)),
        button(
            text(strings.vault_unlock_btn)
                .size(12.5)
                .font(FONT_UI_BOLD)
                .align_x(Center),
        )
        .width(Length::Fill)
        .padding([9, 14])
        .style(styles::pill_primary_button(palette))
        .on_press(Message::VaultUnlockSubmit(vault_root.to_path_buf())),
    ]
    .spacing(8)
    .align_y(Center);

    card_col = card_col.push(autolock_row).push(actions);

    let card = container(card_col)
        .width(Length::Fixed(410.0))
        .padding(24)
        .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 16.0));

    mouse_area(
        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Center)
            .align_y(Center),
    )
    .on_press(Message::FocusSplitPane(pane))
    .into()
}

/// Banner exibido no topo do painel quando navegando dentro de um cofre desbloqueado.
pub fn vault_unlocked_banner<'a>(
    app: &'a App,
    vault_root: &Path,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let green = Color::from_rgb8(16, 185, 129);
    let green_bg = Color { a: 0.11, ..green };
    let green_border = Color { a: 0.30, ..green };
    let vault_name = vault_root
        .file_name()
        .map(|n| sanitize_single_line(&n.to_string_lossy()))
        .unwrap_or_else(|| "Vault".to_owned());

    let countdown_str = app
        .vault_unlocked_summaries
        .iter()
        .find(|s| s.root == vault_root)
        .and_then(|s| s.remaining_secs)
        .map(|secs| {
            let mins = secs / 60;
            let rem = secs % 60;
            format!("{}: {mins:02}:{rem:02}", strings.vault_autolock_label)
        })
        .unwrap_or_else(|| {
            format!(
                "{}: {}",
                strings.vault_autolock_label, strings.vault_autolock_close
            )
        });

    let root_for_lock = vault_root.to_path_buf();
    let lock_btn = with_tooltip(
        button(
            row![
                icon_lock().size(13).color(green),
                text(strings.vault_lock_now)
                    .size(11.5)
                    .font(FONT_UI_BOLD)
                    .color(green),
            ]
            .spacing(5)
            .align_y(Center),
        )
        .padding([4, 10])
        .style(move |_, status| {
            let hover = matches!(
                status,
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
            );
            iced::widget::button::Style {
                background: Some(iced::Background::Color(if hover {
                    Color { a: 0.18, ..green }
                } else {
                    palette.surface_lowest
                })),
                border: Border {
                    color: green_border,
                    width: 1.0,
                    radius: 7.0.into(),
                },
                text_color: green,
                ..Default::default()
            }
        })
        .on_press(Message::LockVault(root_for_lock)),
        "Ctrl+Shift+L",
        iced::widget::tooltip::Position::Bottom,
        palette,
    );

    container(
        row![
            icon_shield_check().size(15).color(green),
            text(format!("{} — {vault_name}", strings.vault_unlocked_label))
                .size(12)
                .font(FONT_UI_BOLD)
                .color(green),
            text(countdown_str)
                .size(11)
                .font(FONT_MONO)
                .color(palette.text_secondary),
            Space::new().width(Length::Fill),
            lock_btn,
        ]
        .spacing(10)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding([7, 14])
    .style(move |_| styles::panel_surface(green_bg, green_border, 0.0))
    .into()
}

/// Modal para criar cofre, criptografar pasta existente ou alterar senha.
pub fn vault_modal_overlay<'a>(
    app: &'a App,
    modal: &'a VaultModalState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let amber = Color::from_rgb8(217, 119, 6);
    let title = match &modal.kind {
        VaultModalKind::CreateNew { .. } => strings.vault_new_title,
        VaultModalKind::EncryptFolder { .. } => strings.vault_encrypt_folder_action,
        VaultModalKind::ChangePassword { .. } => "Alterar senha do cofre",
    };

    let header = row![
        icon_shield_check().size(18).color(amber),
        text(title)
            .size(15)
            .font(FONT_UI_BOLD)
            .color(palette.text_primary),
        Space::new().width(Length::Fill),
        button(icon_x().size(15).color(palette.text_secondary))
            .padding([4, 6])
            .style(styles::ghost_button(palette, 6.0))
            .on_press(Message::VaultModal(VaultModalMsg::Close)),
    ]
    .spacing(8)
    .align_y(Center);

    let mut form = column![header].spacing(12);

    match &modal.kind {
        VaultModalKind::CreateNew { .. } | VaultModalKind::EncryptFolder { .. } => {
            let name_input = wrap_text_input_context_menu(
                text_input("", &modal.vault_name)
                    .on_input(|v| Message::VaultModal(VaultModalMsg::NameChanged(v)))
                    .size(13)
                    .font(FONT_UI)
                    .padding([8, 10])
                    .style(styles::search_input_style(palette))
                    .into(),
                app.main_window_id,
                TextInputTarget::VaultModalName,
                modal.vault_name.clone(),
            );
            form = form.push(
                column![
                    text(strings.vault_name_label)
                        .size(11.5)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_secondary),
                    container(name_input).style(move |_| {
                        styles::panel_surface(palette.surface_low, palette.border, 8.0)
                    }),
                ]
                .spacing(5),
            );
        }
        VaultModalKind::ChangePassword { .. } => {
            let cur_pw = wrap_text_input_context_menu(
                text_input(strings.vault_password_placeholder, &modal.current_password)
                    .secure(!modal.show_passwords)
                    .on_input(|v| Message::VaultModal(VaultModalMsg::CurrentPasswordChanged(v)))
                    .size(13)
                    .font(FONT_UI)
                    .padding([8, 10])
                    .style(styles::search_input_style(palette))
                    .into(),
                app.main_window_id,
                TextInputTarget::VaultModalCurrentPw,
                modal.current_password.clone(),
            );
            form = form.push(
                column![
                    text("Senha atual")
                        .size(11.5)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_secondary),
                    container(cur_pw).style(move |_| {
                        styles::panel_surface(palette.surface_low, palette.border, 8.0)
                    }),
                ]
                .spacing(5),
            );
        }
    }

    let pw_input = wrap_text_input_context_menu(
        text_input(strings.vault_password_placeholder, &modal.password)
            .secure(!modal.show_passwords)
            .on_input(|v| Message::VaultModal(VaultModalMsg::PasswordChanged(v)))
            .size(13)
            .font(FONT_UI)
            .padding([8, 10])
            .style(styles::search_input_style(palette))
            .into(),
        app.main_window_id,
        TextInputTarget::VaultModalPw,
        modal.password.clone(),
    );
    let eye_btn = button(if modal.show_passwords {
        icon_eye_off().size(15).color(palette.text_secondary)
    } else {
        icon_eye().size(15).color(palette.text_secondary)
    })
    .padding([6, 8])
    .style(styles::ghost_button(palette, 6.0))
    .on_press(Message::VaultModal(VaultModalMsg::ToggleShowPasswords));

    let strength = evaluate_password_strength(&modal.password);
    let strength_color = match strength {
        0 | 1 => palette.status_error,
        2 => amber,
        _ => Color::from_rgb8(16, 185, 129),
    };
    let strength_fill_pct = (f32::from(strength) / 4.0).max(0.06);

    form = form.push(
        column![
            text(strings.vault_password_placeholder)
                .size(11.5)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_secondary),
            container(row![pw_input, eye_btn].spacing(4).align_y(Center))
                .padding([1, 4])
                .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 8.0)),
            container(
                container(
                    Space::new()
                        .width(Length::FillPortion((strength_fill_pct * 100.0) as u16))
                        .height(4)
                )
                .style(move |_| styles::panel_surface(
                    strength_color,
                    Color::TRANSPARENT,
                    9999.0
                )),
            )
            .width(Length::Fill)
            .height(4)
            .style(move |_| styles::panel_surface(
                palette.surface_high,
                Color::TRANSPARENT,
                9999.0
            )),
        ]
        .spacing(5),
    );

    let confirm_input = wrap_text_input_context_menu(
        text_input(strings.vault_confirm_password, &modal.confirm_password)
            .secure(!modal.show_passwords)
            .on_input(|v| Message::VaultModal(VaultModalMsg::ConfirmPasswordChanged(v)))
            .on_submit(Message::VaultModal(VaultModalMsg::Submit))
            .size(13)
            .font(FONT_UI)
            .padding([8, 10])
            .style(styles::search_input_style(palette))
            .into(),
        app.main_window_id,
        TextInputTarget::VaultModalConfirmPw,
        modal.confirm_password.clone(),
    );
    form = form.push(
        column![
            text(strings.vault_confirm_password)
                .size(11.5)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_secondary),
            container(confirm_input).style(move |_| {
                styles::panel_surface(palette.surface_low, palette.border, 8.0)
            }),
        ]
        .spacing(5),
    );

    if !matches!(modal.kind, VaultModalKind::ChangePassword { .. }) {
        form = form.push(
            row![
                text(strings.vault_autolock_label)
                    .size(12)
                    .font(FONT_UI)
                    .color(palette.text_secondary),
                Space::new().width(Length::Fill),
                autolock_chip(
                    strings.vault_autolock_5m,
                    VaultAutoLock::Minutes5,
                    modal.auto_lock,
                    palette,
                    Message::VaultModal(VaultModalMsg::SelectAutoLock(VaultAutoLock::Minutes5)),
                ),
                autolock_chip(
                    strings.vault_autolock_15m,
                    VaultAutoLock::Minutes15,
                    modal.auto_lock,
                    palette,
                    Message::VaultModal(VaultModalMsg::SelectAutoLock(VaultAutoLock::Minutes15)),
                ),
                autolock_chip(
                    strings.vault_autolock_close,
                    VaultAutoLock::OnClose,
                    modal.auto_lock,
                    palette,
                    Message::VaultModal(VaultModalMsg::SelectAutoLock(VaultAutoLock::OnClose)),
                ),
            ]
            .spacing(5)
            .align_y(Center),
        );
    }

    if matches!(modal.kind, VaultModalKind::EncryptFolder { .. }) {
        form = form.push(
            checkbox(modal.remove_source)
                .label("Remover pasta original após criptografar com sucesso")
                .text_size(12)
                .on_toggle(|v| Message::VaultModal(VaultModalMsg::ToggleRemoveSource(v))),
        );
    }

    form = form.push(
        container(
            text(strings.vault_ram_session_note)
                .size(11.5)
                .font(FONT_UI)
                .color(palette.text_secondary),
        )
        .width(Length::Fill)
        .padding([8, 10])
        .style(move |_| {
            styles::panel_surface(Color { a: 0.10, ..amber }, Color { a: 0.28, ..amber }, 8.0)
        }),
    );

    if let Some(err) = &modal.error_message {
        form = form.push(
            container(
                text(err.as_str())
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.status_error),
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
            }),
        );
    }

    let submit_btn = if modal.busy {
        button(text(strings.loading).size(12.5).font(FONT_UI_BOLD))
            .padding([9, 14])
            .style(styles::pill_secondary_button(palette))
    } else {
        button(
            text(strings.vault_create_btn)
                .size(12.5)
                .font(FONT_UI_BOLD)
                .align_x(Center),
        )
        .padding([9, 14])
        .style(styles::pill_primary_button(palette))
        .on_press(Message::VaultModal(VaultModalMsg::Submit))
    };

    form = form.push(
        row![
            Space::new().width(Length::Fill),
            button(text(strings.cancel).size(12.5).font(FONT_UI_SEMIBOLD))
                .padding([9, 14])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::VaultModal(VaultModalMsg::Close)),
            submit_btn,
        ]
        .spacing(8)
        .align_y(Center),
    );

    let card = opaque(
        container(form)
            .width(Length::Fixed(450.0))
            .padding(20)
            .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 14.0)),
    );

    opaque(
        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Center)
            .align_y(Center)
            .style(move |_| {
                styles::panel_surface(
                    Color::from_rgba(0.0, 0.0, 0.0, 0.45),
                    Color::TRANSPARENT,
                    0.0,
                )
            }),
    )
}

fn autolock_chip<'a>(
    label: &'static str,
    value: VaultAutoLock,
    active: VaultAutoLock,
    palette: ThemePalette,
    on_press: Message,
) -> Element<'a, Message> {
    button(text(label).size(11).font(if value == active {
        FONT_UI_BOLD
    } else {
        FONT_UI
    }))
    .padding([3, 8])
    .style(styles::tab_button(palette, value == active))
    .on_press(on_press)
    .into()
}
