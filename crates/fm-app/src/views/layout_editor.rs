//! Editor visual interativo de layout da GUI (renderização dinâmica de barras, paleta de itens,
//! alças de painéis estruturais e preview flutuante de drag & drop).

use compact_str::CompactString;
use fm_core::{
    ActionBarPosition, CopyMode, DIR_FILTER_SENTINEL, IconThemeMode, LayoutPanelId, SidePosition,
    SortDirection, Strings, TabBarPosition, TabState, ThemePreset, ToolbarItemId, ToolbarZone,
    ViewMode,
};
use fm_theme::{FONT_MONO, FONT_MONO_BOLD, FONT_UI_BOLD, FONT_UI_SEMIBOLD, ThemePalette, styles};
use iced::Alignment::Center;
use iced::widget::{
    Space, button, column, container, mouse_area, opaque, row, scrollable, space, text, text_input,
    tooltip,
};
use iced::{Background, Border, Color, Element, Length, Padding, mouse};
use lucide_icons::iced::{
    icon_arrow_down, icon_arrow_left, icon_arrow_right, icon_arrow_up, icon_arrow_up_down,
    icon_check, icon_chevron_down, icon_clipboard_paste, icon_columns_2, icon_contrast, icon_copy,
    icon_eye, icon_eye_off, icon_filter, icon_folder, icon_globe, icon_grip_vertical, icon_info,
    icon_layout_grid, icon_list, icon_moon, icon_move_horizontal, icon_panel_left, icon_pencil,
    icon_pie_chart, icon_plus, icon_refresh_cw, icon_rotate_ccw, icon_scissors, icon_search,
    icon_shapes, icon_shield_alert, icon_sliders_horizontal, icon_star, icon_sun, icon_terminal,
    icon_trash_2,
};

use crate::app::{App, ContextMenuKind, Message, TextInputTarget, search_input_id};
use crate::disk_analyzer::DiskAnalyzerMsg;
use crate::views::{with_tooltip, wrap_text_input_context_menu};

/// Carga útil de um arraste ativo no modo de edição de layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutDragPayload {
    Item {
        item: ToolbarItemId,
        from: Option<(ToolbarZone, usize)>,
    },
    Panel(LayoutPanelId),
}

/// Estado transitório de arraste durante o modo de edição de layout.
#[derive(Debug, Clone)]
pub struct LayoutDragState {
    pub payload: LayoutDragPayload,
    pub label: CompactString,
}

/// Destino sob o cursor durante um arraste de layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutDropTarget {
    InsertAt { zone: ToolbarZone, index: usize },
    PaletteTray,
    DockSidebar(SidePosition),
    DockInspector(SidePosition),
    DockTabBar(TabBarPosition),
    DockActionBar(ActionBarPosition),
}

/// Rótulo amigável de um item de barra de ferramentas na paleta e no preview de arraste.
pub fn toolbar_item_label(item: ToolbarItemId, strings: Strings) -> &'static str {
    match item {
        ToolbarItemId::NavBackForward => "← →",
        ToolbarItemId::NavRefresh => strings.tip_refresh,
        ToolbarItemId::SidebarToggle => strings.layout_panel_sidebar,
        ToolbarItemId::NavUp => strings.tip_up,
        ToolbarItemId::Breadcrumb => "Caminho",
        ToolbarItemId::SearchBox => strings.search_placeholder,
        ToolbarItemId::ViewSwitcher => strings.view_popover_layout,
        ToolbarItemId::SplitViewToggle => strings.tip_split_view,
        ToolbarItemId::InspectorToggle => strings.inspector_title,
        ToolbarItemId::NewItem => strings.new_item,
        ToolbarItemId::ClipboardOps => strings.copy,
        ToolbarItemId::SortPopover => strings.sort,
        ToolbarItemId::FilterExt => strings.filter_ext,
        ToolbarItemId::OpenTerminal => strings.open_terminal,
        ToolbarItemId::SystemIconsToggle => strings.view_popover_system_icons,
        ToolbarItemId::FavoriteToggle => strings.tip_favorite,
        ToolbarItemId::ThemeToggle => strings.theme_label,
        ToolbarItemId::LanguagePicker => strings.lang_label,
        ToolbarItemId::FlexSpacer => strings.layout_spacer,
    }
}

/// Rótulo curto para chips no modo de edição.
fn compact_item_label(item: ToolbarItemId, strings: Strings) -> &'static str {
    match item {
        ToolbarItemId::NavBackForward => "← →",
        ToolbarItemId::NavRefresh => "↻",
        ToolbarItemId::SidebarToggle => strings.layout_panel_sidebar,
        ToolbarItemId::NavUp => "↑",
        ToolbarItemId::Breadcrumb => "/ Caminho",
        ToolbarItemId::SearchBox => "Busca",
        ToolbarItemId::ViewSwitcher => strings.view_popover_layout,
        ToolbarItemId::SplitViewToggle => "Dual-Pane",
        ToolbarItemId::InspectorToggle => strings.inspector_title,
        ToolbarItemId::NewItem => strings.new_item,
        ToolbarItemId::ClipboardOps => "Ações",
        ToolbarItemId::SortPopover => strings.sort,
        ToolbarItemId::FilterExt => strings.filter_ext,
        ToolbarItemId::OpenTerminal => strings.open_terminal,
        ToolbarItemId::SystemIconsToggle => "Ícones",
        ToolbarItemId::FavoriteToggle => "Favorito",
        ToolbarItemId::ThemeToggle => strings.theme_label,
        ToolbarItemId::LanguagePicker => strings.lang_label,
        ToolbarItemId::FlexSpacer => strings.layout_spacer,
    }
}

fn item_preview_icon<'a>(item: ToolbarItemId, color: Color) -> Element<'a, Message> {
    match item {
        ToolbarItemId::NavBackForward => icon_arrow_left().size(13).color(color).into(),
        ToolbarItemId::NavRefresh => icon_refresh_cw().size(13).color(color).into(),
        ToolbarItemId::SidebarToggle => icon_panel_left().size(13).color(color).into(),
        ToolbarItemId::NavUp => icon_arrow_up().size(13).color(color).into(),
        ToolbarItemId::Breadcrumb => icon_folder().size(13).color(color).into(),
        ToolbarItemId::SearchBox => icon_search().size(13).color(color).into(),
        ToolbarItemId::ViewSwitcher => icon_layout_grid().size(13).color(color).into(),
        ToolbarItemId::SplitViewToggle => icon_columns_2().size(13).color(color).into(),
        ToolbarItemId::InspectorToggle => icon_info().size(13).color(color).into(),
        ToolbarItemId::NewItem => icon_plus().size(13).color(color).into(),
        ToolbarItemId::ClipboardOps => icon_copy().size(13).color(color).into(),
        ToolbarItemId::SortPopover => icon_arrow_up_down().size(13).color(color).into(),
        ToolbarItemId::FilterExt => icon_filter().size(13).color(color).into(),
        ToolbarItemId::OpenTerminal => icon_terminal().size(13).color(color).into(),
        ToolbarItemId::SystemIconsToggle => icon_shapes().size(13).color(color).into(),
        ToolbarItemId::FavoriteToggle => icon_star().size(13).color(color).into(),
        ToolbarItemId::ThemeToggle => icon_sun().size(13).color(color).into(),
        ToolbarItemId::LanguagePicker => icon_globe().size(13).color(color).into(),
        ToolbarItemId::FlexSpacer => icon_move_horizontal().size(13).color(color).into(),
    }
}

/// Botão fixo na barra superior esquerda para entrar/sair do modo de edição de layout.
pub fn edit_layout_button<'a>(
    app: &'a App,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let active = app.is_layout_editing();
    with_tooltip(
        button(icon_sliders_horizontal().size(15).color(if active {
            palette.accent_primary
        } else {
            palette.text_secondary
        }))
        .padding([6, 8])
        .style(move |theme, status| {
            if active {
                styles::tab_button(palette, true)(theme, status)
            } else {
                styles::ghost_button(palette, 8.0)(theme, status)
            }
        })
        .on_press(if active {
            Message::ConfirmLayoutEdit
        } else {
            Message::EnterLayoutEditMode
        }),
        strings.layout_edit_tip,
        tooltip::Position::Bottom,
        palette,
    )
}

/// Banner superior do modo de edição de layout + paleta de itens disponíveis/ocultos.
pub fn edit_mode_header<'a>(
    app: &'a App,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let layout = app.active_layout();
    let show_hero = app.config.show_hero_card;
    let show_footer = layout.show_footer;

    let hero_toggle = button(
        row![
            if show_hero {
                icon_eye().size(12).color(palette.accent_primary)
            } else {
                icon_eye_off().size(12).color(palette.text_muted)
            },
            text("Hero").size(11).color(if show_hero {
                palette.text_primary
            } else {
                palette.text_muted
            }),
        ]
        .spacing(4)
        .align_y(Center),
    )
    .padding([4, 8])
    .style(styles::tab_button(palette, show_hero))
    .on_press(Message::ToggleHeroCard);

    let footer_toggle = button(
        row![
            if show_footer {
                icon_eye().size(12).color(palette.accent_primary)
            } else {
                icon_eye_off().size(12).color(palette.text_muted)
            },
            text(strings.layout_toggle_footer)
                .size(11)
                .color(if show_footer {
                    palette.text_primary
                } else {
                    palette.text_muted
                }),
        ]
        .spacing(4)
        .align_y(Center),
    )
    .padding([4, 8])
    .style(styles::tab_button(palette, show_footer))
    .on_press(Message::LayoutToggleFooter);

    let banner = container(
        row![
            icon_sliders_horizontal()
                .size(15)
                .color(palette.accent_primary),
            text(strings.layout_edit_banner)
                .size(12)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary),
            space::horizontal(),
            hero_toggle,
            footer_toggle,
            button(
                row![
                    icon_rotate_ccw().size(12),
                    text(strings.layout_edit_reset).size(11.5),
                ]
                .spacing(4)
                .align_y(Center),
            )
            .padding([5, 10])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::ResetLayoutEditDraft),
            button(text(strings.cancel).size(11.5))
                .padding([5, 12])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::CancelLayoutEdit),
            button(
                row![
                    icon_check().size(13),
                    text(strings.layout_edit_confirm)
                        .size(11.5)
                        .font(FONT_UI_BOLD),
                ]
                .spacing(4)
                .align_y(Center),
            )
            .padding([5, 14])
            .style(styles::pill_primary_button(palette))
            .on_press(Message::ConfirmLayoutEdit),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding([7, 14])
    .style(move |_| styles::panel_surface(palette.accent_surface, palette.accent_border, 0.0));

    // Paleta de itens disponíveis + zona de soltar para ocultar
    let dragging_from_bar = matches!(
        app.layout_drag.as_ref().map(|d| &d.payload),
        Some(LayoutDragPayload::Item { from: Some(_), .. })
    );
    let tray_hovered = matches!(app.layout_drop_target, Some(LayoutDropTarget::PaletteTray));

    let mut chips = row![draggable_palette_chip(
        ToolbarItemId::FlexSpacer,
        palette,
        strings
    ),]
    .spacing(6)
    .align_y(Center);

    for item in layout.hidden_items() {
        chips = chips.push(draggable_palette_chip(item, palette, strings));
    }

    let tray_header_text = if dragging_from_bar && tray_hovered {
        text(strings.layout_edit_drop_remove)
            .size(11.5)
            .font(FONT_UI_BOLD)
            .color(palette.status_error)
    } else {
        text(strings.layout_edit_palette)
            .size(11)
            .font(FONT_UI_SEMIBOLD)
            .color(palette.text_secondary)
    };

    let tray_bg = if dragging_from_bar && tray_hovered {
        Color {
            a: 0.14,
            ..palette.status_error
        }
    } else {
        palette.surface_low
    };
    let tray_border = if dragging_from_bar && tray_hovered {
        palette.status_error
    } else {
        palette.border
    };

    let tray_inner = container(
        row![
            tray_header_text,
            scrollable(chips)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new()
                        .width(3)
                        .scroller_width(3)
                        .margin(0)
                        .spacing(1),
                ))
                .width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding([6, 14])
    .style(move |_| styles::panel_surface(tray_bg, tray_border, 0.0));

    let tray: Element<'a, Message> = if dragging_from_bar {
        mouse_area(tray_inner)
            .on_enter(Message::LayoutDropTargetEnter(
                LayoutDropTarget::PaletteTray,
            ))
            .on_exit(Message::LayoutDropTargetExit(LayoutDropTarget::PaletteTray))
            .into()
    } else {
        tray_inner.into()
    };

    column![banner, tray].spacing(0).width(Length::Fill).into()
}

fn draggable_palette_chip<'a>(
    item: ToolbarItemId,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let label = compact_item_label(item, strings);
    let chip = container(
        row![
            icon_grip_vertical().size(11).color(palette.text_muted),
            item_preview_icon(item, palette.accent_primary),
            text(label)
                .size(11)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(5)
        .align_y(Center),
    )
    .padding([4, 9])
    .style(move |_| styles::panel_surface(palette.surface_lowest, palette.border_strong, 8.0));

    let drag_state = LayoutDragState {
        payload: LayoutDragPayload::Item { item, from: None },
        label: CompactString::from(toolbar_item_label(item, strings)),
    };

    mouse_area(chip)
        .interaction(mouse::Interaction::Grab)
        .on_press(Message::LayoutDragStart(drag_state))
        .into()
}

/// Faixa de alça arrastável exibida no topo de um painel estrutural durante o modo de edição.
pub fn panel_edit_handle<'a>(
    app: &'a App,
    panel: LayoutPanelId,
    title: &'a str,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let is_dragging_this = matches!(
        app.layout_drag.as_ref().map(|d| &d.payload),
        Some(LayoutDragPayload::Panel(p)) if *p == panel
    );
    let bg = if is_dragging_this {
        palette.accent_surface
    } else {
        palette.surface_high
    };
    let border = if is_dragging_this {
        palette.accent_primary
    } else {
        palette.border_strong
    };

    let bar = container(
        row![
            icon_grip_vertical().size(12).color(palette.accent_primary),
            text(title)
                .size(10.5)
                .font(FONT_MONO_BOLD)
                .color(palette.text_primary)
                .wrapping(text::Wrapping::None),
            space::horizontal(),
        ]
        .spacing(5)
        .align_y(Center),
    )
    .width(Length::Fill)
    .padding([4, 8])
    .style(move |_| styles::panel_surface(bg, border, 6.0));

    let drag_state = LayoutDragState {
        payload: LayoutDragPayload::Panel(panel),
        label: CompactString::from(title),
    };

    mouse_area(bar)
        .interaction(if is_dragging_this {
            mouse::Interaction::Grabbing
        } else {
            mouse::Interaction::Grab
        })
        .on_press(Message::LayoutDragStart(drag_state))
        .into()
}

/// Zonas translúcidas de encaixe lateral exibidas quando o usuário arrasta a Barra Lateral ou Inspetor.
pub fn side_panel_dock_overlay<'a>(
    app: &'a App,
    palette: ThemePalette,
    strings: Strings,
) -> Option<Element<'a, Message>> {
    let panel = match app.layout_drag.as_ref()?.payload {
        LayoutDragPayload::Panel(p @ (LayoutPanelId::Sidebar | LayoutPanelId::Inspector)) => p,
        _ => return None,
    };

    let (left_target, right_target) = match panel {
        LayoutPanelId::Sidebar => (
            LayoutDropTarget::DockSidebar(SidePosition::Left),
            LayoutDropTarget::DockSidebar(SidePosition::Right),
        ),
        LayoutPanelId::Inspector => (
            LayoutDropTarget::DockInspector(SidePosition::Left),
            LayoutDropTarget::DockInspector(SidePosition::Right),
        ),
        _ => return None,
    };

    let dock_zone = |target: LayoutDropTarget, label: &'a str| -> Element<'a, Message> {
        let hovered = app.layout_drop_target.as_ref() == Some(&target);
        let bg = if hovered {
            Color {
                a: 0.28,
                ..palette.accent_primary
            }
        } else {
            Color {
                a: 0.12,
                ..palette.accent_primary
            }
        };
        let border = if hovered {
            palette.accent_primary
        } else {
            palette.accent_border
        };
        let box_ui = container(
            container(
                text(label)
                    .size(13)
                    .font(FONT_UI_BOLD)
                    .color(palette.text_primary),
            )
            .padding([8, 14])
            .style(move |_| styles::panel_surface(palette.surface_lowest, border, 10.0)),
        )
        .width(Length::Fixed(180.0))
        .height(Length::Fill)
        .align_x(Center)
        .align_y(Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border,
                width: if hovered { 2.5 } else { 1.5 },
                radius: 12.0.into(),
            },
            ..Default::default()
        });

        mouse_area(box_ui)
            .on_enter(Message::LayoutDropTargetEnter(target.clone()))
            .on_exit(Message::LayoutDropTargetExit(target))
            .into()
    };

    Some(
        container(
            row![
                dock_zone(left_target, strings.layout_dock_left),
                space::horizontal(),
                dock_zone(right_target, strings.layout_dock_right),
            ]
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(12)
        .into(),
    )
}

/// Zonas de encaixe vertical quando o usuário arrasta a Barra de Abas ou a Barra de Ações.
pub fn horizontal_bar_dock_overlay<'a>(
    app: &'a App,
    palette: ThemePalette,
    strings: Strings,
) -> Option<Element<'a, Message>> {
    let panel = match app.layout_drag.as_ref()?.payload {
        LayoutDragPayload::Panel(p @ (LayoutPanelId::TabBar | LayoutPanelId::ActionBar)) => p,
        _ => return None,
    };

    let targets: Vec<(LayoutDropTarget, &'a str)> = match panel {
        LayoutPanelId::TabBar => vec![
            (
                LayoutDropTarget::DockTabBar(TabBarPosition::Top),
                strings.layout_dock_top,
            ),
            (
                LayoutDropTarget::DockTabBar(TabBarPosition::BelowNavbar),
                strings.layout_dock_bottom,
            ),
        ],
        LayoutPanelId::ActionBar => vec![
            (
                LayoutDropTarget::DockActionBar(ActionBarPosition::TopOfCanvas),
                strings.layout_dock_top,
            ),
            (
                LayoutDropTarget::DockActionBar(ActionBarPosition::BottomOfCanvas),
                strings.layout_dock_bottom,
            ),
            (
                LayoutDropTarget::DockActionBar(ActionBarPosition::Hidden),
                strings.layout_dock_hide,
            ),
        ],
        _ => return None,
    };

    let mut zones = row![].spacing(12).align_y(Center);
    for (target, label) in targets {
        let hovered = app.layout_drop_target.as_ref() == Some(&target);
        let bg = if hovered {
            Color {
                a: 0.28,
                ..palette.accent_primary
            }
        } else {
            Color {
                a: 0.14,
                ..palette.accent_primary
            }
        };
        let border = if hovered {
            palette.accent_primary
        } else {
            palette.accent_border
        };
        let card = container(
            text(label)
                .size(12.5)
                .font(FONT_UI_BOLD)
                .color(palette.text_primary),
        )
        .width(Length::Fill)
        .height(Length::Fixed(54.0))
        .align_x(Center)
        .align_y(Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border,
                width: if hovered { 2.5 } else { 1.5 },
                radius: 10.0.into(),
            },
            ..Default::default()
        });
        zones = zones.push(
            mouse_area(card)
                .on_enter(Message::LayoutDropTargetEnter(target.clone()))
                .on_exit(Message::LayoutDropTargetExit(target)),
        );
    }

    Some(
        container(zones.width(Length::Fill))
            .width(Length::Fill)
            .padding([8, 24])
            .into(),
    )
}

/// Preview flutuante que acompanha o cursor enquanto o usuário arrasta um item ou painel no modo de edição.
pub fn layout_drag_preview_overlay<'a>(
    app: &'a App,
    drag: &'a LayoutDragState,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let icon: Element<'a, Message> = match &drag.payload {
        LayoutDragPayload::Item { item, .. } => item_preview_icon(*item, palette.accent_primary),
        LayoutDragPayload::Panel(_) => icon_sliders_horizontal()
            .size(14)
            .color(palette.accent_primary)
            .into(),
    };

    let pill = opaque(
        container(
            row![
                icon_grip_vertical().size(12).color(palette.text_muted),
                icon,
                text(drag.label.as_str())
                    .size(12)
                    .font(FONT_UI_SEMIBOLD)
                    .color(palette.text_primary)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(6)
            .align_y(Center),
        )
        .padding([6, 12])
        .style(move |_| {
            styles::panel_surface(palette.surface_lowest, palette.accent_primary, 10.0)
        }),
    );

    let max_x = (app.window_size.width - 220.0).max(8.0);
    let max_y = (app.window_size.height - 44.0).max(8.0);
    let x = (app.cursor_position.x + 14.0).clamp(8.0, max_x);
    let y = (app.cursor_position.y + 14.0).clamp(8.0, max_y);

    container(pill)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: y,
            right: 0.0,
            bottom: 0.0,
            left: x,
        })
        .into()
}

/// Renderiza uma zona de barra de ferramentas no modo de edição com chips arrastáveis e slots de inserção.
pub fn render_editable_toolbar_zone<'a>(
    app: &'a App,
    zone: ToolbarZone,
    palette: ThemePalette,
    strings: Strings,
    leading_extra: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let items = app.active_layout().items(zone);
    let dragging_item = matches!(
        app.layout_drag.as_ref().map(|d| &d.payload),
        Some(LayoutDragPayload::Item { .. })
    );

    let mut content = row![].spacing(2).align_y(Center).width(Length::Fill);
    if let Some(extra) = leading_extra {
        content = content.push(extra);
    }

    if items.is_empty() {
        let target = LayoutDropTarget::InsertAt { zone, index: 0 };
        let hovered = app.layout_drop_target.as_ref() == Some(&target);
        let empty_box = container(text("+ Soltar item aqui").size(11).font(FONT_MONO).color(
            if hovered {
                palette.accent_primary
            } else {
                palette.text_muted
            },
        ))
        .width(Length::Fill)
        .height(Length::Fixed(30.0))
        .align_x(Center)
        .align_y(Center)
        .style(move |_| {
            styles::panel_surface(
                if hovered {
                    palette.accent_surface
                } else {
                    palette.surface_low
                },
                if hovered {
                    palette.accent_primary
                } else {
                    palette.border_strong
                },
                8.0,
            )
        });
        let slot: Element<'a, Message> = if dragging_item {
            mouse_area(empty_box)
                .on_enter(Message::LayoutDropTargetEnter(target.clone()))
                .on_exit(Message::LayoutDropTargetExit(target))
                .into()
        } else {
            empty_box.into()
        };
        content = content.push(slot);
        return content.into();
    }

    for (idx, &item) in items.iter().enumerate() {
        content = content.push(insertion_slot(app, zone, idx, dragging_item, palette));
        content = content.push(editable_toolbar_item_chip(
            app, zone, idx, item, palette, strings,
        ));
    }
    content = content.push(insertion_slot(
        app,
        zone,
        items.len(),
        dragging_item,
        palette,
    ));

    content.into()
}

fn insertion_slot<'a>(
    app: &'a App,
    zone: ToolbarZone,
    index: usize,
    dragging_item: bool,
    palette: ThemePalette,
) -> Element<'a, Message> {
    let target = LayoutDropTarget::InsertAt { zone, index };
    let hovered = dragging_item && app.layout_drop_target.as_ref() == Some(&target);
    let slot_w = if hovered {
        16.0
    } else if dragging_item {
        10.0
    } else {
        4.0
    };
    let bar = container(
        container(
            Space::new()
                .width(if hovered { 3.5 } else { 0.0 })
                .height(Length::Fixed(26.0)),
        )
        .style(move |_| {
            styles::panel_surface(
                if hovered {
                    palette.accent_primary
                } else {
                    Color::TRANSPARENT
                },
                Color::TRANSPARENT,
                9999.0,
            )
        }),
    )
    .width(Length::Fixed(slot_w))
    .height(Length::Fixed(30.0))
    .align_x(Center)
    .align_y(Center);

    if dragging_item {
        mouse_area(bar)
            .on_enter(Message::LayoutDropTargetEnter(target.clone()))
            .on_exit(Message::LayoutDropTargetExit(target))
            .into()
    } else {
        bar.into()
    }
}

fn editable_toolbar_item_chip<'a>(
    app: &'a App,
    zone: ToolbarZone,
    index: usize,
    item: ToolbarItemId,
    palette: ThemePalette,
    strings: Strings,
) -> Element<'a, Message> {
    let is_dragging_this = matches!(
        app.layout_drag.as_ref().map(|d| &d.payload),
        Some(LayoutDragPayload::Item {
            from: Some((z, i)),
            ..
        }) if *z == zone && *i == index
    );

    let label = compact_item_label(item, strings);
    let bg = if is_dragging_this {
        palette.accent_surface
    } else if item == ToolbarItemId::FlexSpacer {
        palette.surface_low
    } else {
        palette.surface_lowest
    };
    let border = if is_dragging_this {
        palette.accent_primary
    } else {
        palette.accent_border
    };

    let width = match item {
        ToolbarItemId::FlexSpacer | ToolbarItemId::Breadcrumb => Length::Fill,
        _ => Length::Shrink,
    };

    let chip = container(
        row![
            icon_grip_vertical().size(11).color(palette.text_muted),
            item_preview_icon(item, palette.accent_primary),
            text(label)
                .size(11)
                .font(FONT_UI_SEMIBOLD)
                .color(palette.text_primary)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(5)
        .align_y(Center),
    )
    .width(width)
    .height(Length::Fixed(30.0))
    .padding([4, 9])
    .align_y(Center)
    .style(move |_| styles::panel_surface(bg, border, 8.0));

    let drag_state = LayoutDragState {
        payload: LayoutDragPayload::Item {
            item,
            from: Some((zone, index)),
        },
        label: CompactString::from(toolbar_item_label(item, strings)),
    };

    mouse_area(chip)
        .interaction(if is_dragging_this {
            mouse::Interaction::Grabbing
        } else {
            mouse::Interaction::Grab
        })
        .on_press(Message::LayoutDragStart(drag_state))
        .into()
}

/// Renderiza um item real (interativo, modo normal) para qualquer barra de ferramentas.
pub fn render_live_toolbar_item<'a>(
    app: &'a App,
    tab: Option<&'a TabState>,
    item: ToolbarItemId,
    palette: ThemePalette,
    strings: Strings,
) -> Option<Element<'a, Message>> {
    match item {
        ToolbarItemId::NavBackForward => {
            let can_back = tab.is_some_and(TabState::can_go_back);
            let can_fwd = tab.is_some_and(TabState::can_go_forward);

            let mut back_btn = button(icon_arrow_left().size(16))
                .padding([6, 8])
                .style(styles::ghost_button(palette, 8.0));
            if can_back {
                back_btn = back_btn.on_press(Message::NavigateBack);
            }

            let mut fwd_btn = button(icon_arrow_right().size(16))
                .padding([6, 8])
                .style(styles::ghost_button(palette, 8.0));
            if can_fwd {
                fwd_btn = fwd_btn.on_press(Message::NavigateForward);
            }

            Some(
                row![
                    with_tooltip(
                        back_btn,
                        strings.tip_back,
                        tooltip::Position::Bottom,
                        palette
                    ),
                    with_tooltip(
                        fwd_btn,
                        strings.tip_forward,
                        tooltip::Position::Bottom,
                        palette
                    ),
                ]
                .spacing(3)
                .align_y(Center)
                .into(),
            )
        }
        ToolbarItemId::NavRefresh => Some(with_tooltip(
            button(icon_refresh_cw().size(15))
                .padding([6, 8])
                .style(styles::ghost_button(palette, 8.0))
                .on_press(Message::RefreshActiveTab),
            strings.tip_refresh,
            tooltip::Position::Bottom,
            palette,
        )),
        ToolbarItemId::SidebarToggle => Some(with_tooltip(
            button(
                icon_panel_left()
                    .size(15)
                    .color(if app.config.sidebar_collapsed {
                        palette.accent_primary
                    } else {
                        palette.text_secondary
                    }),
            )
            .padding([6, 8])
            .style(styles::ghost_button(palette, 8.0))
            .on_press(Message::ToggleSidebar),
            strings.tip_toggle_sidebar,
            tooltip::Position::Bottom,
            palette,
        )),
        ToolbarItemId::NavUp => {
            let can_up = tab.is_some_and(|t| {
                !fm_core::is_virtual_readonly_dir(&t.current_path)
                    && t.current_path.parent().is_some()
            });
            let mut up_btn = button(icon_arrow_up().size(15))
                .padding([6, 8])
                .style(styles::ghost_button(palette, 8.0));
            if can_up {
                up_btn = up_btn.on_press(Message::NavigateUp);
            }
            Some(with_tooltip(
                up_btn,
                strings.tip_up,
                tooltip::Position::Bottom,
                palette,
            ))
        }
        ToolbarItemId::Breadcrumb => {
            let mut left = row![super::header::unified_breadcrumb(
                app, tab, palette, strings
            )]
            .spacing(6)
            .width(Length::Fill)
            .align_y(Center);

            if app.is_elevated {
                left = left.push(
                    container(
                        row![
                            icon_shield_alert().size(12).color(palette.status_error),
                            text(strings.root_mode_badge)
                                .size(11)
                                .font(FONT_UI_SEMIBOLD)
                                .color(palette.status_error),
                        ]
                        .spacing(6)
                        .align_y(Center),
                    )
                    .padding([3, 10])
                    .style(styles::badge_container(
                        Color {
                            a: 0.12,
                            ..palette.status_error
                        },
                        palette.status_error,
                        palette.status_error,
                        9999.0,
                    )),
                );
            }
            if let Some(branch) = tab.and_then(|t| t.telemetry.git_branch.as_deref()) {
                left = left.push(
                    container(
                        row![
                            container(Space::new().width(6).height(6)).style(move |_| {
                                styles::badge_container(
                                    palette.status_success,
                                    palette.status_success,
                                    Color::TRANSPARENT,
                                    9999.0,
                                )(&iced::Theme::Light)
                            }),
                            text(format!("git:({branch})"))
                                .size(11)
                                .font(FONT_MONO)
                                .color(palette.status_success),
                        ]
                        .spacing(6)
                        .align_y(Center),
                    )
                    .padding([3, 10])
                    .style(styles::badge_container(
                        palette.status_success_bg,
                        palette.status_success,
                        palette.status_success,
                        9999.0,
                    )),
                );
            }
            Some(container(left).width(Length::Fill).clip(true).into())
        }
        ToolbarItemId::SearchBox => {
            let query = tab.map(|t| t.filter_query.as_str()).unwrap_or("");
            let deep_btn = with_tooltip(
                button(
                    text(strings.deep_search)
                        .size(10)
                        .font(FONT_MONO)
                        .color(palette.accent_primary),
                )
                .padding([2, 6])
                .style(styles::ghost_button(palette, 6.0))
                .on_press(Message::OpenDeepSearch),
                strings.tip_deep_search,
                tooltip::Position::Bottom,
                palette,
            );
            Some(
                container(
                    row![
                        icon_search().size(14).color(palette.text_muted),
                        wrap_text_input_context_menu(
                            text_input(strings.search_placeholder, query)
                                .id(search_input_id())
                                .on_input(Message::FilterChanged)
                                .on_submit(Message::FilterSearchSubmit)
                                .size(12)
                                .padding([4, 6])
                                .style(styles::search_input_style(palette))
                                .into(),
                            app.main_window_id,
                            TextInputTarget::SearchBar,
                            query.to_owned(),
                        ),
                        deep_btn,
                        container(
                            text("Ctrl+K")
                                .size(10)
                                .font(FONT_MONO)
                                .color(palette.text_secondary),
                        )
                        .padding([2, 6])
                        .style(styles::badge_container(
                            palette.surface_high,
                            palette.text_secondary,
                            palette.border,
                            6.0,
                        )),
                    ]
                    .spacing(6)
                    .align_y(Center),
                )
                .width(Length::Fixed(340.0))
                .padding([2, 10])
                .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 9999.0))
                .into(),
            )
        }
        ToolbarItemId::ViewSwitcher => {
            let current_mode = tab.map(|t| t.view_mode).unwrap_or(ViewMode::Grid);
            let view_popover_open = matches!(
                app.context_menu.as_ref().map(|m| &m.kind),
                Some(ContextMenuKind::ViewPopover)
            );
            let mode_btn = |icon: iced::widget::Text<'a, iced::Theme>, mode: ViewMode| {
                let active = current_mode == mode;
                button(icon.color(if active {
                    palette.accent_primary
                } else {
                    palette.text_secondary
                }))
                .padding([4, 7])
                .style(styles::tab_button(palette, active))
                .on_press(Message::SetViewMode(mode))
            };
            let popover_btn = with_tooltip(
                button(icon_chevron_down().size(14).color(if view_popover_open {
                    palette.accent_primary
                } else {
                    palette.text_secondary
                }))
                .padding([4, 6])
                .style(styles::tab_button(palette, view_popover_open))
                .on_press(Message::ToggleViewPopover),
                strings.tip_view_options,
                tooltip::Position::Bottom,
                palette,
            );
            Some(
                container(
                    row![
                        with_tooltip(
                            mode_btn(icon_layout_grid().size(14), ViewMode::Grid),
                            strings.tip_view_grid,
                            tooltip::Position::Bottom,
                            palette,
                        ),
                        with_tooltip(
                            mode_btn(icon_list().size(14), ViewMode::DetailTable),
                            strings.tip_view_list,
                            tooltip::Position::Bottom,
                            palette,
                        ),
                        popover_btn,
                    ]
                    .spacing(2)
                    .align_y(Center),
                )
                .padding(2)
                .style(move |_| styles::panel_surface(palette.surface_low, palette.border, 10.0))
                .into(),
            )
        }
        ToolbarItemId::SplitViewToggle => {
            let split_active = app.split_view.is_some();
            Some(with_tooltip(
                button(icon_columns_2().size(14).color(if split_active {
                    palette.accent_primary
                } else {
                    palette.text_secondary
                }))
                .padding([5, 8])
                .style(styles::tab_button(palette, split_active))
                .on_press(Message::ToggleSplitView),
                strings.tip_split_view,
                tooltip::Position::Bottom,
                palette,
            ))
        }
        ToolbarItemId::InspectorToggle => Some(with_tooltip(
            button(icon_info().size(14).color(if app.config.show_inspector {
                palette.accent_primary
            } else {
                palette.text_secondary
            }))
            .padding([5, 8])
            .style(styles::tab_button(palette, app.config.show_inspector))
            .on_press(Message::ToggleInspector),
            strings.tip_inspector,
            tooltip::Position::Bottom,
            palette,
        )),
        ToolbarItemId::NewItem => {
            let tab = tab?;
            let is_in_trash = app.is_current_tab_trash();
            let is_in_recent = app.is_current_tab_recent();
            let is_inside_archive = fm_fs::archive::split_archive_path(&tab.current_path).is_some();
            if is_in_trash || is_in_recent || is_inside_archive {
                return None;
            }
            Some(with_tooltip(
                button(
                    row![
                        icon_plus().size(14),
                        text(strings.new_item).size(12).font(FONT_UI_SEMIBOLD),
                    ]
                    .spacing(4)
                    .align_y(Center),
                )
                .padding([6, 14])
                .style(styles::pill_primary_button(palette))
                .on_press(Message::OpenNewMenu),
                strings.tip_new_item,
                tooltip::Position::Bottom,
                palette,
            ))
        }
        ToolbarItemId::ClipboardOps => {
            let tab = tab?;
            let is_in_trash = app.is_current_tab_trash();
            let is_in_vault = app.is_current_tab_vault();
            let force_permanent_delete = is_in_trash || is_in_vault;
            let is_in_recent = app.is_current_tab_recent();
            let is_inside_archive = fm_fs::archive::split_archive_path(&tab.current_path).is_some();
            let sel_count = tab.selection.count();
            let mut ops_row = row![].spacing(4).align_y(Center);

            let selected_dirs: Vec<std::path::PathBuf> = tab
                .visible_entries
                .iter()
                .filter(|e| {
                    tab.selection.selected_ids.contains(&e.id)
                        && e.kind.is_dir_like()
                        && !fm_core::is_virtual_readonly_dir(&e.path)
                        && fm_fs::archive::split_archive_path(&e.path).is_none()
                })
                .map(|e| e.path.clone())
                .collect();
            if !selected_dirs.is_empty() && !is_in_trash && !is_in_recent && !is_inside_archive {
                ops_row = ops_row.push(with_tooltip(
                    button(
                        row![
                            icon_pie_chart().size(13).color(palette.accent_primary),
                            text(strings.analyze_space)
                                .size(12)
                                .font(FONT_UI_SEMIBOLD)
                                .color(palette.accent_primary),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([6, 11])
                    .style(move |_, _| button::Style {
                        background: Some(Background::Color(palette.accent_surface)),
                        text_color: palette.accent_primary,
                        border: Border {
                            color: palette.accent_border,
                            width: 1.0,
                            radius: 9999.0.into(),
                        },
                        ..Default::default()
                    })
                    .on_press(Message::DiskAnalyzer(
                        DiskAnalyzerMsg::OpenForPaths(selected_dirs),
                    )),
                    strings.tip_analyze_space,
                    tooltip::Position::Bottom,
                    palette,
                ));
            }
            if is_in_recent {
                ops_row = ops_row.push(
                    button(
                        row![
                            icon_trash_2().size(13).color(palette.status_error),
                            text(strings.clear_recent_files)
                                .size(12)
                                .color(palette.status_error),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([6, 10])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::ClearRecentFiles),
                );
            }
            if is_in_trash {
                if sel_count > 0 {
                    ops_row = ops_row.push(
                        button(
                            row![
                                icon_rotate_ccw().size(13).color(palette.accent_primary),
                                text(strings.restore_item)
                                    .size(12)
                                    .color(palette.accent_primary),
                            ]
                            .spacing(5)
                            .align_y(Center),
                        )
                        .padding([6, 10])
                        .style(styles::pill_secondary_button(palette))
                        .on_press(Message::RestoreFromTrash),
                    );
                }
                ops_row = ops_row.push(
                    button(
                        row![
                            icon_trash_2().size(13).color(palette.status_error),
                            text(strings.empty_trash)
                                .size(12)
                                .color(palette.status_error),
                        ]
                        .spacing(5)
                        .align_y(Center),
                    )
                    .padding([6, 10])
                    .style(styles::pill_secondary_button(palette))
                    .on_press(Message::RequestEmptyTrash),
                );
            }
            if sel_count > 0 {
                ops_row = ops_row
                    .push(with_tooltip(
                        button(icon_copy().size(14).color(palette.text_primary))
                            .padding([6, 8])
                            .style(styles::pill_secondary_button(palette))
                            .on_press(Message::CopySelected),
                        strings.copy,
                        tooltip::Position::Bottom,
                        palette,
                    ))
                    .push(with_tooltip(
                        button(icon_scissors().size(14).color(palette.text_primary))
                            .padding([6, 8])
                            .style(styles::pill_secondary_button(palette))
                            .on_press(Message::CutSelected),
                        strings.cut,
                        tooltip::Position::Bottom,
                        palette,
                    ));
            }
            if !is_in_trash && !is_in_recent && !is_inside_archive {
                let paste_btn: Element<'a, Message> = if let Some(clip) = &app.clipboard {
                    let tip = format!("{} ({})", strings.paste, clip.paths.len());
                    let paste_color = match clip.mode {
                        CopyMode::Copy => palette.accent_primary,
                        CopyMode::Move => palette.status_warning,
                    };
                    with_tooltip(
                        button(
                            row![
                                icon_clipboard_paste().size(14).color(paste_color),
                                text(clip.paths.len().to_string())
                                    .size(11)
                                    .font(FONT_MONO_BOLD)
                                    .color(paste_color),
                            ]
                            .spacing(4)
                            .align_y(Center),
                        )
                        .padding([6, 8])
                        .style(styles::pill_secondary_button(palette))
                        .on_press(Message::PasteClipboard),
                        tip,
                        tooltip::Position::Bottom,
                        palette,
                    )
                } else {
                    with_tooltip(
                        button(
                            icon_clipboard_paste()
                                .size(14)
                                .color(palette.text_secondary),
                        )
                        .padding([6, 8])
                        .style(styles::pill_secondary_button(palette))
                        .on_press(Message::PasteClipboard),
                        strings.paste,
                        tooltip::Position::Bottom,
                        palette,
                    )
                };
                ops_row = ops_row.push(paste_btn);
            }
            if sel_count > 0 {
                let rename_tip = if sel_count > 1 {
                    strings.br_title
                } else {
                    strings.rename
                };
                ops_row = ops_row
                    .push(with_tooltip(
                        button(icon_pencil().size(14).color(palette.text_primary))
                            .padding([6, 8])
                            .style(styles::pill_secondary_button(palette))
                            .on_press(Message::OpenRenameDialog),
                        rename_tip,
                        tooltip::Position::Bottom,
                        palette,
                    ))
                    .push(with_tooltip(
                        button(icon_trash_2().size(14).color(palette.status_error))
                            .padding([6, 8])
                            .style(styles::pill_secondary_button(palette))
                            .on_press(Message::RequestDelete(force_permanent_delete)),
                        if force_permanent_delete {
                            strings.delete_permanent
                        } else {
                            strings.move_to_trash
                        },
                        tooltip::Position::Bottom,
                        palette,
                    ));
            }
            Some(ops_row.into())
        }
        ToolbarItemId::SortPopover => {
            let tab = tab?;
            let sort_popover_open = matches!(
                app.context_menu.as_ref().map(|m| &m.kind),
                Some(ContextMenuKind::SortPopover)
            );
            let sort_dir_icon = match tab.sort.direction {
                SortDirection::Ascending => icon_arrow_up().size(12),
                SortDirection::Descending => icon_arrow_down().size(12),
            };
            Some(with_tooltip(
                button(
                    row![
                        icon_arrow_up_down().size(13).color(if sort_popover_open {
                            palette.accent_primary
                        } else {
                            palette.text_secondary
                        }),
                        sort_dir_icon.color(if sort_popover_open {
                            palette.accent_primary
                        } else {
                            palette.text_muted
                        }),
                    ]
                    .spacing(4)
                    .align_y(Center),
                )
                .padding([6, 10])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::ToggleSortPopover),
                strings.tip_sort,
                tooltip::Position::Bottom,
                palette,
            ))
        }
        ToolbarItemId::FilterExt => {
            let tab = tab?;
            let filter_label = match tab.extension_filter.as_deref() {
                None => strings.filter_ext.to_owned(),
                Some(DIR_FILTER_SENTINEL) => {
                    format!("{}: {}", strings.filter_ext, strings.directories_only)
                }
                Some(ext) => format!(
                    "{}: {}",
                    strings.filter_ext,
                    fm_core::format_extension_filter_badge(ext)
                ),
            };
            let filter_active = tab.extension_filter.is_some();
            Some(with_tooltip(
                button(
                    row![
                        icon_filter().size(13).color(if filter_active {
                            palette.accent_primary
                        } else {
                            palette.text_secondary
                        }),
                        text(filter_label).size(12).color(if filter_active {
                            palette.accent_primary
                        } else {
                            palette.text_primary
                        }),
                    ]
                    .spacing(5)
                    .align_y(Center),
                )
                .padding([6, 12])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::OpenFilterMenu),
                strings.tip_filter,
                tooltip::Position::Bottom,
                palette,
            ))
        }
        ToolbarItemId::OpenTerminal => Some(with_tooltip(
            button(
                row![
                    icon_terminal().size(13),
                    text(strings.open_terminal).size(12),
                ]
                .spacing(5)
                .align_y(Center),
            )
            .padding([6, 10])
            .style(styles::pill_secondary_button(palette))
            .on_press(Message::OpenTerminal),
            strings.tip_terminal,
            tooltip::Position::Bottom,
            palette,
        )),
        ToolbarItemId::SystemIconsToggle => {
            let sys_icons_active = app.config.icon_theme_mode == IconThemeMode::HostSystem;
            Some(with_tooltip(
                button(icon_shapes().size(14).color(if sys_icons_active {
                    palette.accent_primary
                } else {
                    palette.text_secondary
                }))
                .padding([6, 9])
                .style(styles::pill_secondary_button(palette))
                .on_press(Message::ToggleSystemIcons),
                strings.tip_system_icons,
                tooltip::Position::Bottom,
                palette,
            ))
        }
        ToolbarItemId::FavoriteToggle => {
            let tab = tab?;
            let is_fav = app.config.favorites.contains(&tab.current_path);
            Some(with_tooltip(
                button(icon_star().size(15).color(if is_fav {
                    palette.accent_tertiary
                } else {
                    palette.text_secondary
                }))
                .padding([6, 8])
                .style(styles::ghost_button(palette, 9999.0))
                .on_press(Message::ToggleFavoriteActive),
                strings.tip_favorite,
                tooltip::Position::Bottom,
                palette,
            ))
        }
        ToolbarItemId::ThemeToggle => {
            let theme_icon = match app.config.theme {
                ThemePreset::AetherLight => icon_sun().size(14),
                ThemePreset::SilverMist => icon_contrast().size(14),
                ThemePreset::ObsidianFlow => icon_moon().size(14),
            };
            Some(with_tooltip(
                button(theme_icon)
                    .padding([5, 8])
                    .style(styles::ghost_button(palette, 8.0))
                    .on_press(Message::ToggleTheme),
                strings.tip_theme,
                tooltip::Position::Bottom,
                palette,
            ))
        }
        ToolbarItemId::LanguagePicker => {
            let lang_label = app.config.language.short_code();
            Some(with_tooltip(
                button(text(lang_label).size(11).font(FONT_MONO))
                    .padding([4, 8])
                    .style(styles::ghost_button(palette, 8.0))
                    .on_press(Message::OpenLanguageMenu),
                strings.tip_language,
                tooltip::Position::Bottom,
                palette,
            ))
        }
        ToolbarItemId::FlexSpacer => Some(space::horizontal().into()),
    }
}
