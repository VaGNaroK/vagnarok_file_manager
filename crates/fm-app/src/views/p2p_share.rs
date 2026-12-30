use fm_core::{DriveKind, Strings, format_bytes};
use fm_p2p::{
    P2pConnectionRoute, P2pDirection, P2pHistoryStatus, P2pQrMatrix, P2pTransferSnapshot,
};
use fm_theme::{FONT_MONO, FONT_UI, FONT_UI_BOLD, FONT_UI_SEMIBOLD, ThemePalette, styles};
use iced::Alignment::Center;
use iced::widget::canvas::{self, Frame, Geometry, Path as CanvasPath};
use iced::widget::{Space, button, column, container, row, scrollable, space, text, text_input};
use iced::{Color, Element, Length, Padding, Point, Rectangle, Size};
use lucide_icons::iced::{
    icon_arrow_left_right, icon_check, icon_clock, icon_copy, icon_download, icon_file,
    icon_folder, icon_folder_open, icon_globe, icon_hard_drive, icon_laptop, icon_link,
    icon_log_out, icon_maximize_2, icon_monitor, icon_qr_code, icon_radio, icon_refresh_cw,
    icon_send, icon_settings, icon_shield_check, icon_trash_2, icon_upload, icon_wifi, icon_x,
};

use crate::app::{App, Message};
use crate::p2p_share::{P2pSection, P2pShareMsg, P2pShareState};
use crate::views::sanitize_single_line;

/// Renderiza a aba virtual completa `Rede & P2P` (`p2p://...`), no mesmo padrão do Telegram Drive.
pub fn view<'a>(app: &'a App, palette: ThemePalette, strings: Strings) -> Element<'a, Message> {
    let state = &app.p2p_share;
    let is_split = app.split_view.is_some();

    let mut content = column![].spacing(14).width(Length::Fill);

    // 1. Cabeçalho / Hero Card compacto
    content = content.push(hero_bar(state, palette, strings));

    // 2. Painel de configurações rápidas (expansível)
    if state.settings_expanded {
        content = content.push(network_settings_card(state, palette));
    }

    // 3. Banners de erro / status / solicitação recebida
    if let Some(err) = &state.last_error {
        let danger_bg = Color::from_rgba(
            palette.status_error.r,
            palette.status_error.g,
            palette.status_error.b,
            0.12,
        );
        content = content.push(feedback_banner(
            err,
            palette.status_error,
            danger_bg,
            palette.status_error,
            palette,
        ));
    } else if let Some(info) = &state.last_info {
        content = content.push(feedback_banner(
            info,
            palette.status_success,
            palette.accent_surface,
            palette.accent_border,
            palette,
        ));
    }

    if let Some(connecting) = &state.connecting_status {
        content = content.push(
            container(
                row![
                    icon_refresh_cw().size(14).color(palette.accent_primary),
                    text(connecting.as_str())
                        .size(12)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.accent_primary),
                ]
                .spacing(8)
                .align_y(Center),
            )
            .width(Length::Fill)
            .padding([10, 14])
            .style(move |_| {
                styles::panel_surface(palette.accent_surface, palette.accent_border, 10.0)
            }),
        );
    }

    if let Some(req) = &state.incoming_request {
        content = content.push(incoming_request_banner(req, palette, strings));
    }

    // 4. Barra de chips de subseções (`Rede Local`, `Via Código`, `Sessão Ativa`, `Recentes`)
    content = content.push(subnav_bar(state, palette, strings));

    // 5. Corpo da subseção selecionada
    let section_body: Element<'a, Message> = match state.section {
        P2pSection::Lan => lan_section(app, state, palette, strings),
        P2pSection::Code => code_section(state, is_split, palette, strings),
        P2pSection::Session => session_section(state, palette, strings),
        P2pSection::History => history_section(state, palette, strings),
    };
    content = content.push(section_body);

    let scroll = scrollable(
        container(content)
            .padding(Padding::from([16, 20]))
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill);

    container(scroll)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(styles::canvas_container(palette))
        .into()
}

fn hero_bar<'a>(
    state: &'a P2pShareState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let avatar = container(icon_radio().size(20).color(palette.accent_primary))
        .width(Length::Fixed(40.0))
        .height(Length::Fixed(40.0))
        .align_x(Center)
        .align_y(Center)
        .style(move |_| styles::panel_surface(palette.accent_surface, palette.accent_border, 10.0));

    let quic_pill = container(
        text("QUIC · TLS 1.3 · E2EE")
            .size(10)
            .font(FONT_MONO)
            .color(palette.accent_primary),
    )
    .padding([2, 8])
    .style(move |_| styles::panel_surface(palette.accent_surface, palette.accent_border, 999.0));

    let title_row = row![
        text(strings.p2p_title)
            .size(15)
            .font(FONT_UI_BOLD)
            .color(palette.text_primary),
        quic_pill,
    ]
    .spacing(8)
    .align_y(Center);

    let subtitle = format!(
        "Dispositivo: {}  •  rust-libp2p (LAN + Internet)",
        sanitize_single_line(&state.device_name)
    );

    let lan_badge_color = if state.lan_discoverable {
        palette.status_success
    } else {
        palette.text_muted
    };
    let lan_badge = container(
        row![
            icon_wifi().size(12).color(lan_badge_color),
            text(if state.lan_discoverable {
                "LAN mDNS"
            } else {
                "LAN oculto"
            })
            .size(11)
            .font(FONT_UI_SEMIBOLD)
            .color(lan_badge_color),
        ]
        .spacing(5)
        .align_y(Center),
    )
    .padding([4, 10])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 999.0));

    let inet_color = if state.network_status.relay_connected {
        palette.status_success
    } else if state.internet_enabled {
        palette.accent_primary
    } else {
        palette.text_muted
    };
    let inet_label = if !state.internet_enabled {
        "Internet desligada"
    } else if state.network_status.relay_connected {
        "Internet Relay + P2P"
    } else {
        "Internet P2P (DHT)"
    };
    let inet_badge = container(
        row![
            icon_globe().size(12).color(inet_color),
            text(inet_label)
                .size(11)
                .font(FONT_UI_SEMIBOLD)
                .color(inet_color),
        ]
        .spacing(5)
        .align_y(Center),
    )
    .padding([4, 10])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 999.0));

    let settings_btn = button(
        row![
            icon_settings().size(13).color(palette.text_secondary),
            text("Rede")
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary),
        ]
        .spacing(5)
        .align_y(Center),
    )
    .padding([6, 10])
    .style(styles::ghost_button(palette, 8.0))
    .on_press(Message::P2p(P2pShareMsg::ToggleSettingsPanel));

    container(
        row![
            avatar,
            column![
                title_row,
                text(subtitle)
                    .size(12)
                    .font(FONT_UI)
                    .color(palette.text_secondary),
            ]
            .spacing(3),
            space::horizontal(),
            lan_badge,
            inet_badge,
            settings_btn,
        ]
        .spacing(10)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding([12, 16])
    .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 12.0))
    .into()
}

fn network_settings_card<'a>(
    state: &'a P2pShareState,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let device_input = text_input("Nome deste computador na LAN", &state.device_name)
        .on_input(|s| Message::P2p(P2pShareMsg::DeviceNameChanged(s)))
        .padding([7, 10])
        .size(12);

    let relay_input = text_input(
        "Opcional: /ip4/<IP>/udp/4001/quic-v1/p2p/<PeerId> (fm-p2p-relay)",
        &state.relay_addr_input,
    )
    .on_input(|s| Message::P2p(P2pShareMsg::RelayAddrChanged(s)))
    .padding([7, 10])
    .size(12);

    let inet_enabled = state.internet_enabled;
    let inet_toggle = button(
        row![
            icon_globe().size(13).color(if inet_enabled {
                Color::WHITE
            } else {
                palette.text_secondary
            }),
            text(if inet_enabled {
                "Internet P2P ativada"
            } else {
                "Apenas rede local (LAN)"
            })
            .size(12)
            .font(FONT_UI_SEMIBOLD)
            .color(if inet_enabled {
                Color::WHITE
            } else {
                palette.text_primary
            }),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .padding([6, 12])
    .style(move |theme, status| {
        if inet_enabled {
            styles::pill_primary_button(palette)(theme, status)
        } else {
            styles::ghost_button(palette, 8.0)(theme, status)
        }
    })
    .on_press(Message::P2p(P2pShareMsg::ToggleInternetEnabled));

    let save_btn = button(
        row![
            icon_check().size(13).color(Color::WHITE),
            text("Aplicar")
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(Color::WHITE),
        ]
        .spacing(5)
        .align_y(Center),
    )
    .padding([6, 14])
    .style(styles::pill_primary_button(palette))
    .on_press(Message::P2p(P2pShareMsg::SaveNetworkSettings));

    container(
        column![
            text("Configurações de Rede & P2P")
                .size(13)
                .font(FONT_UI_BOLD)
                .color(palette.text_primary),
            row![
                column![
                    text("Nome do dispositivo")
                        .size(11)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_secondary),
                    device_input,
                ]
                .spacing(4)
                .width(Length::FillPortion(2)),
                column![
                    text("Servidor Relay / Rendezvous (opcional para CGNAT)")
                        .size(11)
                        .font(FONT_UI_SEMIBOLD)
                        .color(palette.text_secondary),
                    relay_input,
                ]
                .spacing(4)
                .width(Length::FillPortion(4)),
            ]
            .spacing(12),
            row![inet_toggle, space::horizontal(), save_btn].align_y(Center),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding([12, 16])
    .style(move |_| styles::panel_surface(palette.surface_lowest, palette.accent_border, 12.0))
    .into()
}

fn feedback_banner<'a>(
    msg: &'a str,
    fg: Color,
    bg: Color,
    border: Color,
    palette: ThemePalette,
) -> Element<'a, Message> {
    container(
        row![
            text(msg).size(12).font(FONT_UI_SEMIBOLD).color(fg),
            space::horizontal(),
            button(icon_x().size(12).color(fg))
                .padding([3, 6])
                .style(styles::ghost_button(palette, 6.0))
                .on_press(Message::P2p(P2pShareMsg::DismissBanner)),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding([8, 12])
    .style(move |_| styles::panel_surface(bg, border, 10.0))
    .into()
}

fn incoming_request_banner<'a>(
    req: &'a fm_p2p::IncomingTransferRequest,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let headline = if req.is_session_only {
        format!(
            "{} ({}) quer abrir uma sessão bidirecional P2P ({})",
            req.sender_device,
            req.sender_os,
            route_label(req.route)
        )
    } else {
        format!(
            "{} ({}) quer enviar {} arquivo(s) — {} ({})",
            req.sender_device,
            req.sender_os,
            req.summary.file_count,
            format_bytes(req.summary.total_bytes),
            route_label(req.route)
        )
    };
    let preview = if req.summary.preview_names.is_empty() {
        format!("Destino: {}", req.suggested_save_dir.to_string_lossy())
    } else {
        format!(
            "Itens: {}  •  Destino: {}",
            req.summary.preview_names.join(", "),
            req.suggested_save_dir.to_string_lossy()
        )
    };

    let accept_btn = button(
        row![
            icon_check().size(13).color(Color::WHITE),
            text(strings.p2p_accept_receive)
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(Color::WHITE),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .padding([7, 13])
    .style(styles::pill_primary_button(palette))
    .on_press(Message::P2p(P2pShareMsg::RespondIncoming {
        request_id: req.request_id,
        accept: true,
    }));

    let decline_btn = button(
        row![
            icon_x().size(13).color(palette.status_error),
            text(strings.p2p_decline)
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.status_error),
        ]
        .spacing(5)
        .align_y(Center),
    )
    .padding([7, 12])
    .style(styles::ghost_button(palette, 8.0))
    .on_press(Message::P2p(P2pShareMsg::RespondIncoming {
        request_id: req.request_id,
        accept: false,
    }));

    container(
        row![
            icon_download().size(20).color(palette.accent_primary),
            column![
                text(headline)
                    .size(13)
                    .font(FONT_UI_BOLD)
                    .color(palette.text_primary),
                text(preview)
                    .size(11.5)
                    .font(FONT_UI)
                    .color(palette.text_secondary),
            ]
            .spacing(3)
            .width(Length::Fill),
            accept_btn,
            decline_btn,
        ]
        .spacing(12)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding([12, 16])
    .style(move |_| styles::panel_surface(palette.accent_surface, palette.accent_border, 12.0))
    .into()
}

fn subnav_bar<'a>(
    state: &'a P2pShareState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let chip =
        |sec: P2pSection, label: &'a str, count: Option<usize>| -> Element<'a, Message> {
            let active = state.section == sec;
            let fg = if active {
                Color::WHITE
            } else {
                palette.text_primary
            };
            let mut r = row![text(label).size(12.5).font(FONT_UI_SEMIBOLD).color(fg)]
                .spacing(6)
                .align_y(Center);
            if let Some(n) = count
                && n > 0
            {
                r =
                    r.push(
                        container(text(n.to_string()).size(10.5).font(FONT_MONO).color(
                            if active {
                                Color::WHITE
                            } else {
                                palette.accent_primary
                            },
                        ))
                        .padding([1, 6])
                        .style(move |_| {
                            styles::panel_surface(
                                if active {
                                    Color::from_rgba(1.0, 1.0, 1.0, 0.22)
                                } else {
                                    palette.accent_surface
                                },
                                Color::TRANSPARENT,
                                999.0,
                            )
                        }),
                    );
            }
            button(r)
                .padding([7, 13])
                .style(move |theme, status| {
                    if active {
                        styles::pill_primary_button(palette)(theme, status)
                    } else {
                        styles::ghost_button(palette, 9.0)(theme, status)
                    }
                })
                .on_press(Message::P2p(P2pShareMsg::SelectSection(sec)))
                .into()
        };

    let session_count = if state.active_session.is_some() {
        Some(state.active_transfers.len().max(1))
    } else {
        None
    };

    let lan_toggle = button(
        row![
            icon_wifi().size(13).color(if state.lan_discoverable {
                palette.status_success
            } else {
                palette.text_muted
            }),
            text(strings.p2p_lan_visible)
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .padding([6, 11])
    .style(styles::ghost_button(palette, 8.0))
    .on_press(Message::P2p(P2pShareMsg::ToggleLanDiscoverable));

    row![
        chip(
            P2pSection::Lan,
            strings.p2p_tab_lan,
            Some(state.lan_peers.len())
        ),
        chip(P2pSection::Code, strings.p2p_tab_code, None),
        chip(P2pSection::Session, strings.p2p_tab_session, session_count),
        chip(
            P2pSection::History,
            strings.p2p_tab_history,
            Some(state.history.len())
        ),
        space::horizontal(),
        lan_toggle,
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

fn lan_section<'a>(
    app: &'a App,
    state: &'a P2pShareState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let mut col = column![].spacing(14).width(Length::Fill);

    // Resumo da fila de envio se o usuário já arrastou/enviou arquivos pelo menu de contexto.
    if !state.send_queue.is_empty() {
        col = col.push(send_queue_strip(state, palette));
    }

    col = col.push(
        text("DISPOSITIVOS NA MESMA REDE (mDNS AUTOMÁTICO)")
            .size(11)
            .font(FONT_UI_BOLD)
            .color(palette.text_muted),
    );

    if state.lan_peers.is_empty() {
        col = col.push(
            container(
                column![
                    icon_wifi().size(28).color(palette.text_muted),
                    text(strings.p2p_lan_no_peers)
                        .size(12.5)
                        .font(FONT_UI)
                        .color(palette.text_secondary),
                    button(
                        row![
                            icon_link().size(13).color(Color::WHITE),
                            text(strings.p2p_tab_code)
                                .size(12)
                                .font(FONT_UI_SEMIBOLD)
                                .color(Color::WHITE),
                        ]
                        .spacing(6)
                        .align_y(Center),
                    )
                    .padding([7, 14])
                    .style(styles::pill_primary_button(palette))
                    .on_press(Message::P2p(P2pShareMsg::SelectSection(P2pSection::Code))),
                ]
                .spacing(10)
                .align_x(Center),
            )
            .width(Length::Fill)
            .padding(24)
            .align_x(Center)
            .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 12.0)),
        );
    } else {
        let mut peers_col = column![].spacing(10).width(Length::Fill);
        for peer in &state.lan_peers {
            let os_icon = if peer.os_label.eq_ignore_ascii_case("Windows") {
                icon_monitor().size(18).color(palette.accent_primary)
            } else {
                icon_laptop().size(18).color(palette.accent_primary)
            };
            let peer_id_send = peer.peer_id.clone();
            let peer_id_sess = peer.peer_id.clone();
            let send_label = if state.send_queue.is_empty() {
                "Conectar e Enviar".to_owned()
            } else {
                format!("Enviar fila ({} item(ns))", state.send_queue.len())
            };

            let card = container(
                row![
                    container(os_icon)
                        .width(Length::Fixed(38.0))
                        .height(Length::Fixed(38.0))
                        .align_x(Center)
                        .align_y(Center)
                        .style(move |_| {
                            styles::panel_surface(palette.surface_low, palette.border, 10.0)
                        }),
                    column![
                        text(peer.device_name.as_str())
                            .size(13.5)
                            .font(FONT_UI_BOLD)
                            .color(palette.text_primary),
                        text(format!(
                            "{}  •  {}  •  Direto LAN (QUIC)",
                            peer.os_label, peer.address_hint
                        ))
                        .size(11.5)
                        .font(FONT_MONO)
                        .color(palette.text_muted),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    button(
                        row![
                            icon_send().size(13).color(Color::WHITE),
                            text(send_label)
                                .size(12)
                                .font(FONT_UI_SEMIBOLD)
                                .color(Color::WHITE),
                        ]
                        .spacing(6)
                        .align_y(Center),
                    )
                    .padding([7, 12])
                    .style(styles::pill_primary_button(palette))
                    .on_press(Message::P2p(P2pShareMsg::SendToLanPeer(peer_id_send))),
                    button(
                        row![
                            icon_arrow_left_right().size(13).color(palette.text_primary),
                            text("Sessão")
                                .size(12)
                                .font(FONT_UI_SEMIBOLD)
                                .color(palette.text_primary),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([7, 11])
                    .style(styles::ghost_button(palette, 8.0))
                    .on_press(Message::P2p(P2pShareMsg::OpenLanSession(peer_id_sess))),
                ]
                .spacing(12)
                .align_y(Center),
            )
            .width(Length::Fill)
            .padding([12, 14])
            .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 12.0));
            peers_col = peers_col.push(card);
        }
        col = col.push(peers_col);
    }

    // Atalhos rápidos para unidades de rede já montadas pelo sistema (SMB / NFS / UNC / GVFS).
    let net_drives: Vec<_> = app
        .drives
        .iter()
        .filter(|d| d.kind == DriveKind::Network && d.is_mounted)
        .collect();
    if !net_drives.is_empty() {
        col = col.push(
            text("COMPARTILHAMENTOS DE REDE MONTADOS NO SISTEMA (SMB / NFS / UNC)")
                .size(11)
                .font(FONT_UI_BOLD)
                .color(palette.text_muted),
        );
        let mut mounts_row = row![].spacing(8).align_y(Center);
        for drv in net_drives {
            let mount_path = drv.mount_path.clone();
            let fs_tag = drv.fs_type.as_deref().unwrap_or("rede");
            mounts_row = mounts_row.push(
                button(
                    row![
                        icon_hard_drive().size(13).color(palette.accent_primary),
                        text(sanitize_single_line(&drv.label))
                            .size(12)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_primary),
                        text(format!("({fs_tag})"))
                            .size(11)
                            .font(FONT_MONO)
                            .color(palette.text_muted),
                    ]
                    .spacing(6)
                    .align_y(Center),
                )
                .padding([7, 12])
                .style(styles::ghost_button(palette, 9.0))
                .on_press(Message::P2p(P2pShareMsg::OpenMountedShare(mount_path))),
            );
        }
        col = col.push(mounts_row);
    }

    col.into()
}

fn code_section<'a>(
    state: &'a P2pShareState,
    is_split: bool,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    // Card 1: Enviar com código curto + QR Code
    let mut send_card_col = column![
        row![
            icon_upload().size(16).color(palette.accent_primary),
            text(strings.p2p_send_code_title)
                .size(14)
                .font(FONT_UI_BOLD)
                .color(palette.text_primary),
        ]
        .spacing(8)
        .align_y(Center),
        text("Arraste arquivos/pastas para o ícone Rede & P2P na barra lateral (ou use o menu de contexto) e gere um código curto de uso único.")
            .size(12)
            .font(FONT_UI)
            .color(palette.text_secondary),
    ]
    .spacing(10);

    if state.send_queue.is_empty() {
        send_card_col = send_card_col.push(
            container(
                text("Nenhum item na fila ainda — você também pode gerar um código vazio para abrir uma sessão bidirecional e arrastar arquivos depois.")
                    .size(11.5)
                    .font(FONT_UI)
                    .color(palette.text_muted),
            )
            .width(Length::Fill)
            .padding([10, 12])
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 9.0)),
        );
    } else {
        send_card_col = send_card_col.push(send_queue_strip(state, palette));
    }

    if let Some((code, qr, summary)) = &state.active_code {
        let qr_widget = canvas::Canvas::new(QrCanvas { matrix: qr.clone() })
            .width(Length::Fixed(86.0))
            .height(Length::Fixed(86.0));

        let code_box = container(
            row![
                column![
                    text("CÓDIGO DE PAREAMENTO SPAKE2 (USO ÚNICO)")
                        .size(10)
                        .font(FONT_UI_BOLD)
                        .color(palette.text_muted),
                    text(code.as_str())
                        .size(20)
                        .font(FONT_MONO)
                        .color(palette.accent_primary),
                    text(if summary.file_count == 0 {
                        "Aguardando conexão para sessão bidirecional…".to_owned()
                    } else {
                        format!(
                            "Aguardando receptor • {} arquivo(s) ({})",
                            summary.file_count,
                            format_bytes(summary.total_bytes)
                        )
                    })
                    .size(11)
                    .font(FONT_UI)
                    .color(palette.text_secondary),
                    row![
                        button(
                            row![
                                icon_copy().size(12).color(Color::WHITE),
                                text(strings.p2p_copy_code)
                                    .size(12)
                                    .font(FONT_UI_SEMIBOLD)
                                    .color(Color::WHITE),
                            ]
                            .spacing(5)
                            .align_y(Center),
                        )
                        .padding([6, 11])
                        .style(styles::pill_primary_button(palette))
                        .on_press(Message::P2p(P2pShareMsg::CopyShareCode)),
                        button(
                            row![
                                icon_refresh_cw().size(12).color(palette.text_primary),
                                text("Novo")
                                    .size(12)
                                    .font(FONT_UI_SEMIBOLD)
                                    .color(palette.text_primary),
                            ]
                            .spacing(5)
                            .align_y(Center),
                        )
                        .padding([6, 10])
                        .style(styles::ghost_button(palette, 8.0))
                        .on_press(Message::P2p(P2pShareMsg::StartCodeShare)),
                        button(icon_x().size(12).color(palette.status_error))
                            .padding([6, 8])
                            .style(styles::ghost_button(palette, 8.0))
                            .on_press(Message::P2p(P2pShareMsg::CancelCodeShare)),
                    ]
                    .spacing(6),
                ]
                .spacing(6)
                .width(Length::Fill),
                container(qr_widget)
                    .padding(6)
                    .style(move |_| styles::panel_surface(Color::WHITE, palette.border, 8.0)),
            ]
            .spacing(12)
            .align_y(Center),
        )
        .width(Length::Fill)
        .padding([12, 14])
        .style(move |_| styles::panel_surface(palette.surface_low, palette.accent_border, 10.0));

        send_card_col = send_card_col.push(code_box);
    } else {
        send_card_col = send_card_col.push(
            button(
                row![
                    icon_qr_code().size(14).color(Color::WHITE),
                    text(strings.p2p_generate_code)
                        .size(12.5)
                        .font(FONT_UI_SEMIBOLD)
                        .color(Color::WHITE),
                ]
                .spacing(7)
                .align_y(Center),
            )
            .padding([9, 16])
            .style(styles::pill_primary_button(palette))
            .on_press(Message::P2p(P2pShareMsg::StartCodeShare)),
        );
    }

    let send_card = container(send_card_col)
        .width(Length::Fill)
        .padding(16)
        .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 12.0));

    // Card 2: Receber com código curto
    let code_input = text_input("ex.: 7-tigre-azul-49", &state.receive_code_input)
        .on_input(|s| Message::P2p(P2pShareMsg::ReceiveCodeChanged(s)))
        .on_submit(Message::P2p(P2pShareMsg::ConnectWithCode))
        .padding([8, 11])
        .size(13);

    let dir_input = text_input("/caminho/para/Downloads", &state.save_dir_input)
        .on_input(|s| Message::P2p(P2pShareMsg::SaveDirInputChanged(s)))
        .padding([7, 10])
        .size(12);

    let receive_card = container(
        column![
            row![
                icon_download().size(16).color(palette.status_success),
                text(strings.p2p_receive_code_title)
                    .size(14)
                    .font(FONT_UI_BOLD)
                    .color(palette.text_primary),
            ]
            .spacing(8)
            .align_y(Center),
            text("Digite o código informado pela outra pessoa. Você sempre confirma os arquivos antes de gravar qualquer byte.")
                .size(12)
                .font(FONT_UI)
                .color(palette.text_secondary),
            column![
                text("Código de conexão")
                    .size(11)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_secondary),
                code_input,
            ]
            .spacing(4),
            column![
                text("Pasta de destino")
                    .size(11)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_secondary),
                dir_input,
            ]
            .spacing(4),
            container(
                row![
                    icon_shield_check().size(14).color(palette.status_success),
                    text("Zero-Trust: SPAKE2 sobre QUIC TLS 1.3 • Integridade BLAKE3 • Gravação atômica .part")
                        .size(11)
                        .font(FONT_UI)
                        .color(palette.text_secondary),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .width(Length::Fill)
            .padding([8, 10])
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 8.0)),
            button(
                row![
                    icon_link().size(14).color(Color::WHITE),
                    text(strings.p2p_connect_code)
                        .size(12.5)
                        .font(FONT_UI_SEMIBOLD)
                        .color(Color::WHITE),
                ]
                .spacing(7)
                .align_y(Center),
            )
            .padding([9, 16])
            .style(styles::pill_primary_button(palette))
            .on_press(Message::P2p(P2pShareMsg::ConnectWithCode)),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .padding(16)
    .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 12.0));

    if is_split {
        column![send_card, receive_card]
            .spacing(14)
            .width(Length::Fill)
            .into()
    } else {
        row![send_card, receive_card]
            .spacing(14)
            .width(Length::Fill)
            .into()
    }
}

fn session_section<'a>(
    state: &'a P2pShareState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let Some(session) = &state.active_session else {
        return container(
            column![
                icon_arrow_left_right().size(28).color(palette.text_muted),
                text("Nenhuma sessão P2P ativa no momento.")
                    .size(13)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                text("Conecte-se a um dispositivo na aba Rede Local (LAN) ou pareie usando um código curto para iniciar trocas bidirecionais.")
                    .size(12)
                    .font(FONT_UI)
                    .color(palette.text_secondary),
                row![
                    button(text(strings.p2p_tab_lan).size(12).font(FONT_UI_SEMIBOLD).color(Color::WHITE))
                        .padding([7, 13])
                        .style(styles::pill_primary_button(palette))
                        .on_press(Message::P2p(P2pShareMsg::SelectSection(P2pSection::Lan))),
                    button(text(strings.p2p_tab_code).size(12).font(FONT_UI_SEMIBOLD).color(palette.text_primary))
                        .padding([7, 13])
                        .style(styles::ghost_button(palette, 8.0))
                        .on_press(Message::P2p(P2pShareMsg::SelectSection(P2pSection::Code))),
                ]
                .spacing(8),
            ]
            .spacing(10)
            .align_x(Center),
        )
        .width(Length::Fill)
        .padding(28)
        .align_x(Center)
        .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 12.0))
        .into();
    };

    let mut col = column![].spacing(12).width(Length::Fill);

    // Header da sessão ativa
    let route_badge = container(
        text(route_label(session.route))
            .size(11)
            .font(FONT_UI_SEMIBOLD)
            .color(palette.status_success),
    )
    .padding([3, 9])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 999.0));

    let disconnect_btn = button(
        row![
            icon_log_out().size(13).color(palette.status_error),
            text(strings.p2p_disconnect)
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.status_error),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .padding([6, 12])
    .style(styles::ghost_button(palette, 8.0))
    .on_press(Message::P2p(P2pShareMsg::DisconnectSession));

    col = col.push(
        row![
            column![
                text(format!(
                    "Pareado com {} ({})",
                    session.device_name, session.os_label
                ))
                .size(14.5)
                .font(FONT_UI_BOLD)
                .color(palette.text_primary),
                row![
                    route_badge,
                    text("Modo Bidirecional Ativo — ambos os lados podem enviar novos arquivos")
                        .size(11.5)
                        .font(FONT_UI)
                        .color(palette.text_secondary),
                ]
                .spacing(8)
                .align_y(Center),
            ]
            .spacing(5)
            .width(Length::Fill),
            disconnect_btn,
        ]
        .spacing(10)
        .align_y(Center),
    );

    // Transferências em andamento
    if state.active_transfers.is_empty() {
        col = col.push(
            container(
                text("Sessão pronta e ociosa. Arraste arquivos/pastas para o ícone Rede & P2P na barra lateral (ou na aba) para enviar instantaneamente.")
                    .size(12)
                    .font(FONT_UI)
                    .color(palette.text_secondary),
            )
            .width(Length::Fill)
            .padding([12, 14])
            .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0)),
        );
    } else {
        for snap in &state.active_transfers {
            col = col.push(transfer_progress_card(snap, palette));
        }
    }

    // Se houver itens na fila local, permite disparar o envio nesta sessão com 1 clique.
    if !state.send_queue.is_empty() {
        col = col.push(send_queue_strip(state, palette));
        col = col.push(
            button(
                row![
                    icon_send().size(13).color(Color::WHITE),
                    text(format!(
                        "Enviar {} item(ns) na sessão ativa",
                        state.send_queue.len()
                    ))
                    .size(12.5)
                    .font(FONT_UI_SEMIBOLD)
                    .color(Color::WHITE),
                ]
                .spacing(6)
                .align_y(Center),
            )
            .padding([8, 14])
            .style(styles::pill_primary_button(palette))
            .on_press(Message::P2p(P2pShareMsg::SendQueuedInSession)),
        );
    }

    container(col)
        .width(Length::Fill)
        .padding(16)
        .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 12.0))
        .into()
}

fn history_section<'a>(
    state: &'a P2pShareState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    if state.history.is_empty() {
        return container(
            column![
                icon_clock().size(26).color(palette.text_muted),
                text("Nenhuma transferência concluída nesta sessão ainda.")
                    .size(12.5)
                    .font(FONT_UI)
                    .color(palette.text_secondary),
            ]
            .spacing(8)
            .align_x(Center),
        )
        .width(Length::Fill)
        .padding(24)
        .align_x(Center)
        .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 12.0))
        .into();
    }

    let mut list = column![].spacing(8).width(Length::Fill);
    for rec in &state.history {
        let dir_icon = match rec.direction {
            P2pDirection::Send => icon_upload().size(14).color(palette.accent_primary),
            P2pDirection::Receive => icon_download().size(14).color(palette.status_success),
        };
        let dir_text = match rec.direction {
            P2pDirection::Send => format!("para {}", rec.peer_name),
            P2pDirection::Receive => format!("de {}", rec.peer_name),
        };
        let (status_label, status_color) = match rec.status {
            P2pHistoryStatus::Completed => ("Concluído", palette.status_success),
            P2pHistoryStatus::Cancelled => ("Cancelado", palette.text_muted),
            P2pHistoryStatus::Rejected => ("Recusado", palette.status_error),
            P2pHistoryStatus::Failed => ("Falha", palette.status_error),
        };

        let mut r = row![
            dir_icon,
            column![
                text(sanitize_single_line(&rec.title))
                    .size(12.5)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary),
                text(format!(
                    "{}  •  {}  •  {}  •  {}",
                    rec.timestamp_label,
                    dir_text,
                    format_bytes(rec.total_bytes),
                    route_label(rec.route)
                ))
                .size(11)
                .font(FONT_MONO)
                .color(palette.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
            text(status_label)
                .size(11.5)
                .font(FONT_UI_SEMIBOLD)
                .color(status_color),
        ]
        .spacing(10)
        .align_y(Center);

        if rec.status == P2pHistoryStatus::Completed
            && let Some(dir) = &rec.save_dir
        {
            r = r.push(
                button(
                    row![
                        icon_folder_open().size(12).color(palette.text_primary),
                        text(strings.p2p_show_in_folder)
                            .size(11.5)
                            .font(FONT_UI_SEMIBOLD)
                            .color(palette.text_primary),
                    ]
                    .spacing(5)
                    .align_y(Center),
                )
                .padding([5, 10])
                .style(styles::ghost_button(palette, 7.0))
                .on_press(Message::P2p(P2pShareMsg::OpenSavedFolder {
                    dir: dir.clone(),
                    highlight: rec.saved_paths.clone(),
                })),
            );
        }

        list = list.push(
            container(r)
                .width(Length::Fill)
                .padding([9, 12])
                .style(move |_| {
                    styles::panel_surface(palette.surface_lowest, palette.border, 10.0)
                }),
        );
    }
    list.into()
}

fn send_queue_strip<'a>(state: &'a P2pShareState, palette: ThemePalette) -> Element<'a, Message> {
    let mut rows = column![
        row![
            text(format!(
                "Fila de envio ({} item(ns))",
                state.send_queue.len()
            ))
            .size(11.5)
            .font(FONT_UI_BOLD)
            .color(palette.text_secondary),
            space::horizontal(),
            button(
                row![
                    icon_trash_2().size(11).color(palette.text_muted),
                    text("Limpar")
                        .size(11)
                        .font(FONT_UI)
                        .color(palette.text_muted),
                ]
                .spacing(4)
                .align_y(Center),
            )
            .padding([2, 6])
            .style(styles::ghost_button(palette, 6.0))
            .on_press(Message::P2p(P2pShareMsg::ClearQueue)),
        ]
        .align_y(Center),
    ]
    .spacing(5);

    for (idx, path) in state.send_queue.iter().take(6).enumerate() {
        let name = path
            .file_name()
            .map(|n| sanitize_single_line(&n.to_string_lossy()))
            .unwrap_or_else(|| sanitize_single_line(&path.to_string_lossy()));
        let ico = if path.is_dir() {
            icon_folder().size(13).color(palette.accent_primary)
        } else {
            icon_file().size(13).color(palette.text_secondary)
        };
        rows = rows.push(
            container(
                row![
                    ico,
                    text(name)
                        .size(12)
                        .font(FONT_UI)
                        .color(palette.text_primary)
                        .width(Length::Fill),
                    button(icon_x().size(11).color(palette.text_muted))
                        .padding([2, 5])
                        .style(styles::ghost_button(palette, 5.0))
                        .on_press(Message::P2p(P2pShareMsg::RemoveQueuedPath(idx))),
                ]
                .spacing(7)
                .align_y(Center),
            )
            .width(Length::Fill)
            .padding([5, 9])
            .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border, 7.0)),
        );
    }
    if state.send_queue.len() > 6 {
        rows = rows.push(
            text(format!(
                "+ {} item(ns) adicionais…",
                state.send_queue.len() - 6
            ))
            .size(11)
            .font(FONT_UI)
            .color(palette.text_muted),
        );
    }

    container(rows)
        .width(Length::Fill)
        .padding([9, 11])
        .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
        .into()
}

fn transfer_progress_card<'a>(
    snap: &'a P2pTransferSnapshot,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let frac = snap.progress_fraction();
    let pct = (frac * 100.0).round() as u32;
    let fill_p = (frac * 1000.0).round().clamp(1.0, 1000.0) as u16;
    let rem_p = 1000u16.saturating_sub(fill_p);
    let speed_str = format!(
        "{}/s",
        format_bytes(snap.speed_bytes_per_sec.max(0.0) as u64)
    );
    let dir_prefix = match snap.direction {
        P2pDirection::Send => "Enviando",
        P2pDirection::Receive => "Recebendo",
    };
    let bar_color = match snap.direction {
        P2pDirection::Send => palette.accent_primary,
        P2pDirection::Receive => palette.status_success,
    };

    let progress_bar = container(
        row![
            container(Space::new().width(Length::Fill).height(7.0))
                .width(Length::FillPortion(fill_p))
                .style(move |_| styles::panel_surface(bar_color, Color::TRANSPARENT, 999.0)),
            Space::new().width(Length::FillPortion(rem_p)).height(7.0),
        ]
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .style(move |_| styles::panel_surface(palette.surface_high, Color::TRANSPARENT, 999.0));

    let eta_str = snap
        .eta_secs
        .map(|s| format!(" • ~{s}s"))
        .unwrap_or_default();

    container(
        column![
            row![
                text(format!(
                    "{dir_prefix}: {}",
                    sanitize_single_line(&snap.current_file)
                ))
                .size(12.5)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary)
                .width(Length::Fill),
                text(format!("{pct}% • {speed_str}"))
                    .size(11.5)
                    .font(FONT_MONO)
                    .color(bar_color),
                button(icon_x().size(12).color(palette.status_error))
                    .padding([2, 5])
                    .style(styles::ghost_button(palette, 5.0))
                    .on_press(Message::P2p(P2pShareMsg::CancelTransfer(snap.transfer_id))),
            ]
            .spacing(8)
            .align_y(Center),
            progress_bar,
            text(format!(
                "{} de {}  •  {}/{} arquivo(s){eta_str}",
                format_bytes(snap.bytes_done),
                format_bytes(snap.bytes_total),
                snap.files_done,
                snap.files_total
            ))
            .size(11)
            .font(FONT_MONO)
            .color(palette.text_muted),
        ]
        .spacing(6),
    )
    .width(Length::Fill)
    .padding([10, 12])
    .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
    .into()
}

/// Pill compacta exibida no rodapé (`footer.rs`) quando há atividade P2P enquanto o usuário está em outra aba.
pub fn p2p_footer_pill<'a>(
    state: &'a P2pShareState,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let label = if let Some(req) = &state.incoming_request {
        format!("P2P: {} enviando arquivos!", req.sender_device)
    } else if let Some(snap) = state.active_transfers.first() {
        let pct = (snap.progress_fraction() * 100.0).round() as u32;
        format!(
            "P2P • {} ({pct}% • {}/s)",
            snap.peer_name,
            format_bytes(snap.speed_bytes_per_sec.max(0.0) as u64)
        )
    } else if let Some(sess) = &state.active_session {
        format!("P2P • Conectado: {}", sess.device_name)
    } else if let Some((code, _, _)) = &state.active_code {
        format!("P2P • Código {code}")
    } else {
        strings.p2p_title.to_owned()
    };

    container(
        row![
            icon_radio().size(12).color(palette.accent_primary),
            text(label)
                .size(11)
                .font(FONT_MONO)
                .color(palette.accent_primary),
            button(
                row![
                    icon_maximize_2().size(11).color(palette.text_primary),
                    text(strings.p2p_footer_return)
                        .size(11)
                        .font(FONT_UI)
                        .color(palette.text_primary),
                ]
                .spacing(4)
                .align_y(Center),
            )
            .padding([2, 6])
            .style(styles::ghost_button(palette, 4.0))
            .on_press(Message::SelectSidebar(crate::app::SidebarTarget::P2pShare)),
        ]
        .spacing(6)
        .align_y(Center),
    )
    .padding([2, 8])
    .style(move |_| styles::panel_surface(palette.accent_surface, palette.accent_border, 6.0))
    .into()
}

fn route_label(route: P2pConnectionRoute) -> &'static str {
    match route {
        P2pConnectionRoute::DirectLan => "Direto LAN",
        P2pConnectionRoute::DirectInternet => "Direto Internet P2P",
        P2pConnectionRoute::RelayedE2ee => "Via Relay E2EE",
    }
}

/// Canvas vetorial minimalista para renderizar QR Code nítido sem alocação de textura PNG.
struct QrCanvas {
    matrix: P2pQrMatrix,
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
        if self.matrix.side == 0 {
            return vec![frame.into_geometry()];
        }
        let side = self.matrix.side as f32;
        let cell = (bounds.width.min(bounds.height) / side).max(1.0);
        let dark = Color::from_rgb8(0x0F, 0x17, 0x2A);
        for y in 0..self.matrix.side {
            for x in 0..self.matrix.side {
                if self.matrix.modules.get(y * self.matrix.side + x) == Some(&true) {
                    let rect = CanvasPath::rectangle(
                        Point::new(x as f32 * cell, y as f32 * cell),
                        Size::new(cell + 0.25, cell + 0.25),
                    );
                    frame.fill(&rect, dark);
                }
            }
        }
        vec![frame.into_geometry()]
    }
}
