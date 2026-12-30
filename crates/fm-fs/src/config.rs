//! Persistência de preferências do usuário em formato TOML.

use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use fm_core::{AppConfig, FsError};

use crate::map_io_err;

/// Resolve o caminho padrão de `config.toml` conforme convenções XDG (Linux) e AppData (Windows).
pub fn config_file_path() -> Option<PathBuf> {
    ProjectDirs::from("dev", "vagnarok", "vagnarok_file_manager")
        .map(|dirs| dirs.config_dir().join("config.toml"))
}

/// Carrega `AppConfig` do caminho padrão do sistema ou retorna padrões seguros.
pub fn load_config() -> AppConfig {
    let Some(path) = config_file_path() else {
        return AppConfig::default();
    };
    load_config_from(&path)
}

/// Persiste `AppConfig` no caminho padrão do sistema de forma atômica.
pub async fn save_config(config: AppConfig) -> Result<(), FsError> {
    let Some(path) = config_file_path() else {
        return Ok(());
    };
    tokio::task::spawn_blocking(move || save_config_to(&path, &config))
        .await
        .map_err(|err| FsError::Io {
            path: PathBuf::new(),
            message: format!("falha ao salvar configuração: {err}"),
        })?
}

/// Persiste `AppConfig` de forma síncrona/atômica no encerramento da janela principal.
pub fn save_config_blocking(config: &AppConfig) -> Result<(), FsError> {
    let Some(path) = config_file_path() else {
        return Ok(());
    };
    save_config_to(&path, config)
}

/// Carrega configuração a partir de um arquivo TOML específico.
pub fn load_config_from(path: &Path) -> AppConfig {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return AppConfig::default();
    };
    toml::from_str::<AppConfig>(&raw).unwrap_or_default()
}

/// Salva configuração em um arquivo específico via escrita temporária + rename atômico.
pub fn save_config_to(path: &Path, config: &AppConfig) -> Result<(), FsError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| map_io_err(parent, e))?;
    }
    let serialized = toml::to_string_pretty(config).map_err(|err| FsError::Io {
        path: path.to_path_buf(),
        message: format!("erro ao serializar TOML: {err}"),
    })?;

    let tmp_path = path.with_extension("toml.tmp");
    std::fs::write(&tmp_path, serialized).map_err(|e| map_io_err(&tmp_path, e))?;
    std::fs::rename(&tmp_path, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        map_io_err(path, e)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fm_core::{Language, ThemePreset, ViewMode, WindowDecorationsMode};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn saves_and_loads_toml_config_roundtrip() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("vagnarok_cfg_test_{nanos}"));
        let path = dir.join("config.toml");

        let mut open_with_defaults = std::collections::BTreeMap::new();
        open_with_defaults.insert(
            "video/mp4".to_owned(),
            fm_core::OpenWithAssociation {
                app_id: "vlc.desktop".to_owned(),
                display_name: "VLC".to_owned(),
                exec: "/usr/bin/vlc %U".to_owned(),
                icon_hint: Some("vlc".to_owned()),
                runs_in_terminal: false,
            },
        );
        let cfg = AppConfig {
            theme: ThemePreset::ObsidianFlow,
            theme_customized: true,
            notes_storage_mode: fm_core::NotesStorageMode::Sidecar,
            language: Language::EsEs,
            language_customized: true,
            show_hero_card: false,
            show_inspector: true,
            sidebar_collapsed: true,
            sidebar_width: Some(312.0),
            inspector_width: Some(340.0),
            context_menu_width: Some(264.0),
            dark_style: fm_core::DarkStylePreset::Oled,
            accent_color: fm_core::AccentColorPreset::Orange,
            surface_tint: fm_core::SurfaceTintPreset::AccentTint,
            ui_font: fm_core::UiFontPreset::JetBrainsMono,
            ui_scale: 1.1,
            list_density: fm_core::ListDensity::Compact,
            canvas_wallpaper_path: Some(PathBuf::from("/tmp/bg.png")),
            canvas_wallpaper_scrim: 0.78,
            ui_layout: fm_core::UiLayoutConfig {
                sidebar_side: fm_core::SidePosition::Right,
                ..fm_core::UiLayoutConfig::default()
            },
            window_decorations: WindowDecorationsMode::IntegratedCsd,
            default_view_mode: ViewMode::DetailTable,
            grid_group_folders: false,
            grid_center_items: true,
            grid_card_width: 172.0,
            detail_icon_size: 96.0,
            dirs_first: false,
            show_file_extensions: false,
            icon_theme_mode: fm_core::IconThemeMode::HostSystem,
            favorites: vec![PathBuf::from("/tmp/work")],
            open_with_defaults,
            open_with_custom_apps: std::collections::BTreeMap::new(),
            check_updates_on_startup: false,
            dismissed_update_tag: Some("v1.0.0".to_owned()),
            last_update_check_unix: Some(1_700_000_000),
            show_recent_files: false,
            recent_files: vec![PathBuf::from("/tmp/recent.txt")],
            startup_location: fm_core::StartupLocation::LastVisited,
            last_visited_dir: Some(PathBuf::from("/tmp/last")),
            session_tabs: vec![PathBuf::from("/tmp/last")],
            session_active_tab: 0,
            session_split_right_dir: None,
            p2p_device_name: Some("Desktop-VaGNaroK".to_owned()),
            p2p_lan_discoverable: false,
            p2p_internet_enabled: true,
            p2p_relay_addr: Some("/ip4/1.2.3.4/udp/4001/quic-v1".to_owned()),
        };

        save_config_to(&path, &cfg).expect("save config ok");
        let loaded = load_config_from(&path);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(loaded.theme, ThemePreset::ObsidianFlow);
        assert_eq!(loaded.p2p_device_name.as_deref(), Some("Desktop-VaGNaroK"));
        assert!(!loaded.p2p_lan_discoverable);
        assert!(loaded.p2p_internet_enabled);
        assert_eq!(
            loaded.p2p_relay_addr.as_deref(),
            Some("/ip4/1.2.3.4/udp/4001/quic-v1")
        );
        assert!(!loaded.check_updates_on_startup);
        assert_eq!(loaded.dismissed_update_tag.as_deref(), Some("v1.0.0"));
        assert_eq!(loaded.last_update_check_unix, Some(1_700_000_000));
        assert_eq!(loaded.language, Language::EsEs);
        assert!(loaded.language_customized);
        assert!(!loaded.show_hero_card);
        assert!(loaded.show_inspector);
        assert!(loaded.sidebar_collapsed);
        assert_eq!(loaded.sidebar_width, Some(312.0));
        assert_eq!(loaded.inspector_width, Some(340.0));
        assert_eq!(loaded.context_menu_width, Some(264.0));
        assert_eq!(loaded.dark_style, fm_core::DarkStylePreset::Oled);
        assert_eq!(loaded.accent_color, fm_core::AccentColorPreset::Orange);
        assert_eq!(loaded.surface_tint, fm_core::SurfaceTintPreset::AccentTint);
        assert_eq!(loaded.ui_font, fm_core::UiFontPreset::JetBrainsMono);
        assert!((loaded.ui_scale - 1.1).abs() < 0.001);
        assert_eq!(loaded.list_density, fm_core::ListDensity::Compact);
        assert_eq!(
            loaded.canvas_wallpaper_path,
            Some(PathBuf::from("/tmp/bg.png"))
        );
        assert!((loaded.canvas_wallpaper_scrim - 0.78).abs() < 0.001);
        assert_eq!(loaded.ui_layout.sidebar_side, fm_core::SidePosition::Right);
        assert_eq!(
            loaded.window_decorations,
            WindowDecorationsMode::IntegratedCsd
        );
        assert_eq!(loaded.default_view_mode, ViewMode::DetailTable);
        assert!(!loaded.grid_group_folders);
        assert!(loaded.grid_center_items);
        assert!((loaded.detail_icon_size - 96.0).abs() < 0.001);
        assert!(!loaded.dirs_first);
        assert_eq!(loaded.icon_theme_mode, fm_core::IconThemeMode::HostSystem);
        assert_eq!(loaded.favorites, vec![PathBuf::from("/tmp/work")]);
        assert_eq!(
            loaded
                .open_with_defaults
                .get("video/mp4")
                .map(|a| a.app_id.as_str()),
            Some("vlc.desktop")
        );
    }

    #[test]
    fn deserializes_legacy_config_without_theme_customized() {
        let legacy_toml = r#"
theme = "AetherLight"
language = "PtBr"
show_hero_card = true
show_inspector = false
sidebar_collapsed = false
window_decorations = "NativeWm"
default_view_mode = "Grid"
favorites = []
"#;
        let parsed: AppConfig = toml::from_str(legacy_toml).expect("legacy config parses");
        assert_eq!(parsed.theme, ThemePreset::AetherLight);
        assert!(!parsed.theme_customized);
        assert_eq!(parsed.sidebar_width, None);
        assert_eq!(parsed.inspector_width, None);
        assert_eq!(parsed.context_menu_width, None);
        assert_eq!(parsed.dark_style, fm_core::DarkStylePreset::Obsidian);
        assert_eq!(parsed.accent_color, fm_core::AccentColorPreset::Cobalt);
        assert_eq!(parsed.surface_tint, fm_core::SurfaceTintPreset::Default);
        assert_eq!(parsed.ui_font, fm_core::UiFontPreset::Inter);
        assert!((parsed.ui_scale - 1.0).abs() < 0.001);
        assert_eq!(parsed.list_density, fm_core::ListDensity::Standard);
        assert_eq!(parsed.canvas_wallpaper_path, None);
        assert!((parsed.canvas_wallpaper_scrim - 0.84).abs() < 0.001);
        assert!(parsed.ui_layout.is_default());
        assert!(parsed.grid_group_folders);
        assert!(!parsed.grid_center_items);
        assert!((parsed.detail_icon_size - 18.0).abs() < 0.001);
        assert!(parsed.dirs_first);
        assert_eq!(parsed.icon_theme_mode, fm_core::IconThemeMode::Bundled);
    }

    #[test]
    fn deserializes_legacy_columns_view_mode_as_grid() {
        let legacy_toml = r#"
theme = "AetherLight"
language = "PtBr"
show_hero_card = true
show_inspector = false
sidebar_collapsed = false
window_decorations = "NativeWm"
default_view_mode = "Columns"
favorites = []
"#;
        let parsed: AppConfig = toml::from_str(legacy_toml).expect("legacy Columns config parses");
        assert_eq!(parsed.default_view_mode, ViewMode::Grid);
    }
}
