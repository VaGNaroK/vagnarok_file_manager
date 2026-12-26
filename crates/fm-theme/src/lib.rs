//! Design system do Vagnarok File Manager (`AetherLight` e `ObsidianFlow`).
//!
//! Centraliza paletas semânticas, fontes embutidas (`Inter` e `JetBrains Mono`) e estilos Iced.

pub mod fonts;
pub mod palette;
pub mod styles;

pub use fonts::{
    FONT_MONO, FONT_MONO_BOLD, FONT_UI, FONT_UI_BOLD, FONT_UI_SEMIBOLD, embedded_fonts,
};
pub use palette::{Spacing, ThemePalette, accent_swatch_color};

/// Resolve a fonte principal do aplicativo a partir do preset configurado pelo usuário.
pub fn font_for_ui_preset(preset: fm_core::UiFontPreset) -> iced::Font {
    match preset {
        fm_core::UiFontPreset::Inter => FONT_UI,
        fm_core::UiFontPreset::SystemSans => iced::Font::DEFAULT,
        fm_core::UiFontPreset::JetBrainsMono => FONT_MONO,
    }
}
