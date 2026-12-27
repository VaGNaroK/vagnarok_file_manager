//! Modelo de dados puro e operações transacionais do Editor Visual de Layout da GUI.

use serde::{Deserialize, Serialize};

/// Lado de encaixe de um painel lateral (Acesso Rápido ou Inspetor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SidePosition {
    #[default]
    Left,
    Right,
}

/// Posição vertical da barra de abas no cabeçalho.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TabBarPosition {
    #[default]
    Top,
    BelowNavbar,
}

/// Posição vertical da barra de ações/caminho dentro do canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ActionBarPosition {
    #[default]
    TopOfCanvas,
    BottomOfCanvas,
    Hidden,
}

/// Zonas de barra de ferramentas que aceitam widgets arrastáveis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolbarZone {
    TopNavbar,
    CanvasActionBar,
}

/// Painéis estruturais reposicionáveis no modo de edição de layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayoutPanelId {
    Sidebar,
    Inspector,
    TabBar,
    ActionBar,
}

/// Identificador de cada bloco/ícone movível nas barras de ferramentas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolbarItemId {
    NavBackForward,
    NavRefresh,
    SidebarToggle,
    NavUp,
    Breadcrumb,
    SearchBox,
    ViewSwitcher,
    SplitViewToggle,
    InspectorToggle,
    NewItem,
    ClipboardOps,
    SortPopover,
    FilterExt,
    OpenTerminal,
    SystemIconsToggle,
    FavoriteToggle,
    ThemeToggle,
    LanguagePicker,
    FlexSpacer,
}

impl ToolbarItemId {
    /// Todos os itens únicos (não repetíveis) disponíveis para as barras.
    pub const ALL_UNIQUE: [Self; 18] = [
        Self::NavBackForward,
        Self::NavRefresh,
        Self::SidebarToggle,
        Self::NavUp,
        Self::Breadcrumb,
        Self::SearchBox,
        Self::ViewSwitcher,
        Self::SplitViewToggle,
        Self::InspectorToggle,
        Self::NewItem,
        Self::ClipboardOps,
        Self::SortPopover,
        Self::FilterExt,
        Self::OpenTerminal,
        Self::SystemIconsToggle,
        Self::FavoriteToggle,
        Self::ThemeToggle,
        Self::LanguagePicker,
    ];

    /// Retorna `true` se o item pode ser instanciado múltiplas vezes (espaçador flexível).
    #[must_use]
    pub const fn is_repeatable(self) -> bool {
        matches!(self, Self::FlexSpacer)
    }
}

/// Configuração completa e persistível do layout da GUI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiLayoutConfig {
    pub sidebar_side: SidePosition,
    pub inspector_side: SidePosition,
    pub tab_bar_position: TabBarPosition,
    pub action_bar_position: ActionBarPosition,
    pub show_footer: bool,
    pub top_navbar_items: Vec<ToolbarItemId>,
    pub canvas_action_items: Vec<ToolbarItemId>,
}

impl Default for UiLayoutConfig {
    fn default() -> Self {
        Self {
            sidebar_side: SidePosition::Left,
            inspector_side: SidePosition::Right,
            tab_bar_position: TabBarPosition::Top,
            action_bar_position: ActionBarPosition::TopOfCanvas,
            show_footer: true,
            top_navbar_items: vec![
                ToolbarItemId::NavBackForward,
                ToolbarItemId::NavRefresh,
                ToolbarItemId::SidebarToggle,
                ToolbarItemId::FlexSpacer,
                ToolbarItemId::SearchBox,
                ToolbarItemId::FlexSpacer,
                ToolbarItemId::ViewSwitcher,
                ToolbarItemId::SplitViewToggle,
                ToolbarItemId::InspectorToggle,
            ],
            canvas_action_items: vec![
                ToolbarItemId::NavUp,
                ToolbarItemId::Breadcrumb,
                ToolbarItemId::NewItem,
                ToolbarItemId::ClipboardOps,
                ToolbarItemId::SortPopover,
                ToolbarItemId::FilterExt,
                ToolbarItemId::OpenTerminal,
                ToolbarItemId::SystemIconsToggle,
                ToolbarItemId::FavoriteToggle,
            ],
        }
    }
}

impl UiLayoutConfig {
    /// Retorna os itens da zona informada.
    #[must_use]
    pub fn items(&self, zone: ToolbarZone) -> &[ToolbarItemId] {
        match zone {
            ToolbarZone::TopNavbar => &self.top_navbar_items,
            ToolbarZone::CanvasActionBar => &self.canvas_action_items,
        }
    }

    /// Retorna referência mutável para os itens da zona informada.
    pub fn items_mut(&mut self, zone: ToolbarZone) -> &mut Vec<ToolbarItemId> {
        match zone {
            ToolbarZone::TopNavbar => &mut self.top_navbar_items,
            ToolbarZone::CanvasActionBar => &mut self.canvas_action_items,
        }
    }

    /// Verifica se um item está presente em qualquer barra de ferramentas.
    #[must_use]
    pub fn contains_item(&self, item: ToolbarItemId) -> bool {
        self.top_navbar_items.contains(&item) || self.canvas_action_items.contains(&item)
    }

    /// Lista os itens únicos atualmente ocultos (disponíveis na paleta do modo de edição).
    #[must_use]
    pub fn hidden_items(&self) -> Vec<ToolbarItemId> {
        ToolbarItemId::ALL_UNIQUE
            .into_iter()
            .filter(|&item| !self.contains_item(item))
            .collect()
    }

    /// Remove duplicatas acidentais de itens únicos caso o `config.toml` tenha sido editado manualmente.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        let mut seen = std::collections::HashSet::new();
        self.top_navbar_items
            .retain(|&item| item.is_repeatable() || seen.insert(item));
        self.canvas_action_items
            .retain(|&item| item.is_repeatable() || seen.insert(item));
        self
    }

    /// Move um item existente (ou insere um item vindo da paleta) na posição `(to_zone, to_index)`.
    pub fn move_or_insert_item(
        &mut self,
        item: ToolbarItemId,
        from: Option<(ToolbarZone, usize)>,
        to_zone: ToolbarZone,
        mut to_index: usize,
    ) {
        if let Some((from_zone, from_idx)) = from {
            let src = self.items_mut(from_zone);
            if from_idx < src.len() && src[from_idx] == item {
                src.remove(from_idx);
                if from_zone == to_zone && from_idx < to_index {
                    to_index = to_index.saturating_sub(1);
                }
            }
        } else if !item.is_repeatable() {
            // Garante unicidade ao arrastar da paleta ou evitar duplicata.
            self.top_navbar_items.retain(|&x| x != item);
            self.canvas_action_items.retain(|&x| x != item);
        }

        let dst = self.items_mut(to_zone);
        let clamped = to_index.min(dst.len());
        dst.insert(clamped, item);
    }

    /// Remove um item de uma barra (enviando-o de volta para a paleta de itens disponíveis).
    pub fn remove_item(&mut self, zone: ToolbarZone, index: usize) {
        let list = self.items_mut(zone);
        if index < list.len() {
            list.remove(index);
        }
    }

    /// Retorna `true` se o layout atual é idêntico ao padrão de fábrica.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layout_has_no_duplicate_unique_items() {
        let layout = UiLayoutConfig::default();
        assert!(layout.is_default());
        assert_eq!(layout.clone().sanitized(), layout);
        // ThemeToggle e LanguagePicker começam no tab strip, logo aparecem como ocultos/disponíveis para as barras.
        let hidden = layout.hidden_items();
        assert!(hidden.contains(&ToolbarItemId::ThemeToggle));
        assert!(hidden.contains(&ToolbarItemId::LanguagePicker));
        assert!(!hidden.contains(&ToolbarItemId::Breadcrumb));
    }

    #[test]
    fn move_within_same_zone_and_across_zones_preserves_order() {
        let mut layout = UiLayoutConfig::default();

        // Mover SearchBox (idx 4) para início da TopNavbar (idx 0)
        layout.move_or_insert_item(
            ToolbarItemId::SearchBox,
            Some((ToolbarZone::TopNavbar, 4)),
            ToolbarZone::TopNavbar,
            0,
        );
        assert_eq!(layout.top_navbar_items[0], ToolbarItemId::SearchBox);

        // Mover Breadcrumb da CanvasActionBar (idx 1) para TopNavbar (idx 2)
        layout.move_or_insert_item(
            ToolbarItemId::Breadcrumb,
            Some((ToolbarZone::CanvasActionBar, 1)),
            ToolbarZone::TopNavbar,
            2,
        );
        assert!(
            !layout
                .canvas_action_items
                .contains(&ToolbarItemId::Breadcrumb)
        );
        assert_eq!(layout.top_navbar_items[2], ToolbarItemId::Breadcrumb);

        // Remover item para paleta e recolocá-lo depois
        let idx_terminal = layout
            .canvas_action_items
            .iter()
            .position(|&x| x == ToolbarItemId::OpenTerminal)
            .expect("terminal exists");
        layout.remove_item(ToolbarZone::CanvasActionBar, idx_terminal);
        assert!(layout.hidden_items().contains(&ToolbarItemId::OpenTerminal));

        layout.move_or_insert_item(ToolbarItemId::OpenTerminal, None, ToolbarZone::TopNavbar, 1);
        assert!(!layout.hidden_items().contains(&ToolbarItemId::OpenTerminal));
        assert_eq!(layout.top_navbar_items[1], ToolbarItemId::OpenTerminal);
    }

    #[test]
    fn sanitizer_removes_duplicate_unique_items_but_keeps_multiple_spacers() {
        let mut layout = UiLayoutConfig::default();
        layout.top_navbar_items.push(ToolbarItemId::FlexSpacer);
        layout.canvas_action_items.push(ToolbarItemId::SearchBox);
        let clean = layout.sanitized();

        assert_eq!(
            clean
                .top_navbar_items
                .iter()
                .filter(|&&i| i == ToolbarItemId::FlexSpacer)
                .count(),
            3
        );
        assert!(
            !clean
                .canvas_action_items
                .contains(&ToolbarItemId::SearchBox)
        );
    }
}
