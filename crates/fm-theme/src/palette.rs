use fm_core::{AccentColorPreset, DarkStylePreset, SurfaceTintPreset, ThemePreset};
use iced::Color;

/// Constantes de espaçamento e dimensões estruturais (base 4px/8px da Spec 02).
pub struct Spacing;

impl Spacing {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;

    pub const TITLEBAR_HEIGHT: f32 = 38.0;
    pub const NAVBAR_HEIGHT: f32 = 46.0;
    pub const SIDEBAR_WIDTH: f32 = 240.0;
    pub const SIDEBAR_COLLAPSED_WIDTH: f32 = 64.0;
    pub const INSPECTOR_WIDTH: f32 = 280.0;
    pub const FOOTER_HEIGHT: f32 = 30.0;
}

/// Paleta semântica completa para renderização consistente em tema claro e escuro.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub preset: ThemePreset,
    pub canvas: Color,
    pub header_bg: Color,
    pub sidebar_bg: Color,
    pub surface_lowest: Color,
    pub surface_low: Color,
    pub surface_high: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent_primary: Color,
    pub accent_primary_hover: Color,
    pub accent_surface: Color,
    pub accent_border: Color,
    pub accent_tertiary: Color,
    pub status_success: Color,
    pub status_success_bg: Color,
    pub status_warning: Color,
    pub status_error: Color,
    pub on_accent: Color,
}

impl ThemePalette {
    pub fn from_preset(preset: ThemePreset) -> Self {
        match preset {
            ThemePreset::AetherLight => Self::aether_light(),
            ThemePreset::SilverMist => Self::silver_mist(),
            ThemePreset::ObsidianFlow => Self::obsidian_flow(),
        }
    }

    /// Resolve a paleta completa combinando tema, estilo escuro, cor de destaque e matiz de superfície.
    pub fn resolve(
        preset: ThemePreset,
        dark_style: DarkStylePreset,
        accent: AccentColorPreset,
        tint: SurfaceTintPreset,
    ) -> Self {
        let mut palette = Self::from_preset(preset);
        let is_dark = preset == ThemePreset::ObsidianFlow;

        if is_dark {
            match dark_style {
                DarkStylePreset::Obsidian => {}
                DarkStylePreset::Midnight => {
                    palette.canvas = hex(0x0B1120);
                    palette.header_bg = rgba(0x13, 0x1B, 0x2E, 0.94);
                    palette.sidebar_bg = rgba(0x0D, 0x14, 0x24, 0.96);
                    palette.surface_lowest = hex(0x131B2E);
                    palette.surface_low = hex(0x182238);
                    palette.surface_high = hex(0x22304C);
                    palette.border = hex(0x253552);
                    palette.border_strong = hex(0x3B4F73);
                }
                DarkStylePreset::Oled => {
                    palette.canvas = hex(0x050608);
                    palette.header_bg = rgba(0x0C, 0x0D, 0x10, 0.96);
                    palette.sidebar_bg = rgba(0x08, 0x09, 0x0C, 0.98);
                    palette.surface_lowest = hex(0x0E1014);
                    palette.surface_low = hex(0x14171D);
                    palette.surface_high = hex(0x1E222B);
                    palette.border = hex(0x232732);
                    palette.border_strong = hex(0x383E4E);
                }
            }
        }

        let (primary, hover, border_light) = match (accent, is_dark) {
            (AccentColorPreset::Cobalt, false) => (hex(0x2563EB), hex(0x1D4ED8), hex(0x93C5FD)),
            (AccentColorPreset::Cobalt, true) => (hex(0x3B82F6), hex(0x60A5FA), hex(0x60A5FA)),
            (AccentColorPreset::Orange, false) => (hex(0xC2410C), hex(0x9A3412), hex(0xFDBA74)),
            (AccentColorPreset::Orange, true) => (hex(0xEA580C), hex(0xF97316), hex(0xFB923C)),
            (AccentColorPreset::Indigo, false) => (hex(0x4F46E5), hex(0x4338CA), hex(0xA5B4FC)),
            (AccentColorPreset::Indigo, true) => (hex(0x6366F1), hex(0x818CF8), hex(0x818CF8)),
            (AccentColorPreset::Purple, false) => (hex(0x7C3AED), hex(0x6D28D9), hex(0xC4B5FD)),
            (AccentColorPreset::Purple, true) => (hex(0x8B5CF6), hex(0xA78BFA), hex(0xA78BFA)),
            (AccentColorPreset::Magenta, false) => (hex(0xBE185D), hex(0x9D174D), hex(0xF9A8D4)),
            (AccentColorPreset::Magenta, true) => (hex(0xDB2777), hex(0xEC4899), hex(0xF472B6)),
            (AccentColorPreset::Crimson, false) => (hex(0xDC2626), hex(0xB91C1C), hex(0xFCA5A5)),
            (AccentColorPreset::Crimson, true) => (hex(0xEF4444), hex(0xF87171), hex(0xF87171)),
            (AccentColorPreset::Amber, false) => (hex(0xB45309), hex(0x92400E), hex(0xFCD34D)),
            (AccentColorPreset::Amber, true) => (hex(0xD97706), hex(0xF59E0B), hex(0xFBBF24)),
            (AccentColorPreset::Emerald, false) => (hex(0x047857), hex(0x065F46), hex(0x6EE7B7)),
            (AccentColorPreset::Emerald, true) => (hex(0x059669), hex(0x10B981), hex(0x34D399)),
            (AccentColorPreset::Teal, false) => (hex(0x0F766E), hex(0x115E59), hex(0x5EEAD4)),
            (AccentColorPreset::Teal, true) => (hex(0x0D9488), hex(0x14B8A6), hex(0x2DD4BF)),
            (AccentColorPreset::Slate, false) => (hex(0x475569), hex(0x334155), hex(0xCBD5E1)),
            (AccentColorPreset::Slate, true) => (hex(0x64748B), hex(0x94A3B8), hex(0x94A3B8)),
        };

        palette.accent_primary = primary;
        palette.accent_primary_hover = hover;
        palette.accent_surface = Color {
            a: if is_dark { 0.17 } else { 0.11 },
            ..primary
        };
        palette.accent_border = if is_dark {
            Color {
                a: 0.45,
                ..border_light
            }
        } else {
            border_light
        };

        match tint {
            SurfaceTintPreset::Default => {}
            SurfaceTintPreset::Neutral => {
                if is_dark {
                    palette.header_bg = blend(palette.header_bg, hex(0x18181B), 0.55);
                    palette.sidebar_bg = blend(palette.sidebar_bg, hex(0x121215), 0.55);
                } else {
                    palette.header_bg = blend(palette.header_bg, hex(0xF5F5F5), 0.45);
                    palette.sidebar_bg = blend(palette.sidebar_bg, hex(0xECECEC), 0.45);
                }
            }
            SurfaceTintPreset::AccentTint => {
                let factor = if is_dark { 0.11 } else { 0.08 };
                palette.header_bg = blend(palette.header_bg, primary, factor * 0.75);
                palette.sidebar_bg = blend(palette.sidebar_bg, primary, factor);
            }
            SurfaceTintPreset::HighContrast => {
                if is_dark {
                    palette.border = blend(palette.border, hex(0xFFFFFF), 0.16);
                    palette.border_strong = blend(palette.border_strong, hex(0xFFFFFF), 0.22);
                    palette.sidebar_bg = blend(palette.sidebar_bg, hex(0x000000), 0.25);
                } else {
                    palette.border = blend(palette.border, hex(0x0F172A), 0.16);
                    palette.border_strong = blend(palette.border_strong, hex(0x0F172A), 0.24);
                    palette.sidebar_bg = blend(palette.sidebar_bg, hex(0xCBD5E1), 0.22);
                }
            }
        }

        palette
    }

    /// Preset claro fiel ao `code.html` e `screen.png`.
    pub const fn aether_light() -> Self {
        Self {
            preset: ThemePreset::AetherLight,
            canvas: hex(0xF8FAFC),
            header_bg: rgba(0xFF, 0xFF, 0xFF, 0.92),
            sidebar_bg: rgba(0xF4, 0xF6, 0xFB, 0.96),
            surface_lowest: hex(0xFFFFFF),
            surface_low: hex(0xF1F5F9),
            surface_high: hex(0xE2E8F0),
            border: hex(0xE2E8F0),
            border_strong: hex(0xCBD5E1),
            text_primary: hex(0x0F172A),
            text_secondary: hex(0x334155),
            text_muted: hex(0x475569),
            accent_primary: hex(0x2563EB),
            accent_primary_hover: hex(0x1D4ED8),
            accent_surface: rgba(0x25, 0x63, 0xEB, 0.10),
            accent_border: hex(0x93C5FD),
            accent_tertiary: hex(0x6366F1),
            status_success: hex(0x10B981),
            status_success_bg: hex(0xECFDF5),
            status_warning: hex(0xF59E0B),
            status_error: hex(0xEF4444),
            on_accent: hex(0xFFFFFF),
        }
    }

    /// Preset cinza claro neutro suave (menos brilho que o branco puro, WCAG AA+).
    pub const fn silver_mist() -> Self {
        Self {
            preset: ThemePreset::SilverMist,
            canvas: hex(0xE5E7EB),
            header_bg: rgba(0xEC, 0xEE, 0xF2, 0.96),
            sidebar_bg: rgba(0xDC, 0xE0, 0xE6, 0.96),
            surface_lowest: hex(0xF3F4F6),
            surface_low: hex(0xE2E6EC),
            surface_high: hex(0xD1D5DB),
            border: hex(0xCBD2DC),
            border_strong: hex(0x9CA3AF),
            text_primary: hex(0x111827),
            text_secondary: hex(0x273244),
            text_muted: hex(0x3F4A59),
            accent_primary: hex(0x2563EB),
            accent_primary_hover: hex(0x1D4ED8),
            accent_surface: rgba(0x25, 0x63, 0xEB, 0.12),
            accent_border: hex(0x60A5FA),
            accent_tertiary: hex(0x4F46E5),
            status_success: hex(0x059669),
            status_success_bg: hex(0xD1FAE5),
            status_warning: hex(0xD97706),
            status_error: hex(0xDC2626),
            on_accent: hex(0xFFFFFF),
        }
    }

    /// Preset escuro reconciliado a partir de `DESIGN.md`.
    pub const fn obsidian_flow() -> Self {
        Self {
            preset: ThemePreset::ObsidianFlow,
            canvas: hex(0x0F1117),
            header_bg: rgba(0x19, 0x1B, 0x22, 0.90),
            sidebar_bg: rgba(0x11, 0x13, 0x19, 0.94),
            surface_lowest: hex(0x191B22),
            surface_low: hex(0x1E1F26),
            surface_high: hex(0x282A30),
            border: hex(0x2B303C),
            border_strong: hex(0x424754),
            text_primary: hex(0xE2E2EB),
            text_secondary: hex(0xC2C6D6),
            text_muted: hex(0x8C909F),
            accent_primary: hex(0x3B82F6),
            accent_primary_hover: hex(0x60A5FA),
            accent_surface: rgba(0x3B, 0x82, 0xF6, 0.16),
            accent_border: rgba(0x60, 0xA5, 0xFA, 0.45),
            accent_tertiary: hex(0x8B5CF6),
            status_success: hex(0x10B981),
            status_success_bg: rgba(0x10, 0xB9, 0x81, 0.14),
            status_warning: hex(0xF59E0B),
            status_error: hex(0xFFB4AB),
            on_accent: hex(0xFFFFFF),
        }
    }

    /// Converte para o `iced::Theme` customizado usado na raiz do aplicativo.
    pub fn to_iced_theme(self) -> iced::Theme {
        let name = match self.preset {
            ThemePreset::AetherLight => "Aether Light",
            ThemePreset::SilverMist => "Silver Mist",
            ThemePreset::ObsidianFlow => "Obsidian Flow",
        };
        iced::Theme::custom(
            name.to_owned(),
            iced::theme::Palette {
                background: self.canvas,
                text: self.text_primary,
                primary: self.accent_primary,
                success: self.status_success,
                warning: self.status_warning,
                danger: self.status_error,
            },
        )
    }
}

/// Cor representativa da bolinha de seleção de destaque na aba Aparência.
pub const fn accent_swatch_color(accent: AccentColorPreset) -> Color {
    match accent {
        AccentColorPreset::Cobalt => hex(0x2563EB),
        AccentColorPreset::Orange => hex(0xC2410C),
        AccentColorPreset::Indigo => hex(0x4F46E5),
        AccentColorPreset::Purple => hex(0x7C3AED),
        AccentColorPreset::Magenta => hex(0xBE185D),
        AccentColorPreset::Crimson => hex(0xDC2626),
        AccentColorPreset::Amber => hex(0xB45309),
        AccentColorPreset::Emerald => hex(0x047857),
        AccentColorPreset::Teal => hex(0x0F766E),
        AccentColorPreset::Slate => hex(0x475569),
    }
}

fn blend(base: Color, tint: Color, factor: f32) -> Color {
    let f = factor.clamp(0.0, 1.0);
    Color {
        r: base.r + (tint.r - base.r) * f,
        g: base.g + (tint.g - base.g) * f,
        b: base.b + (tint.b - base.b) * f,
        a: base.a,
    }
}

const fn hex(rgb: u32) -> Color {
    let r = ((rgb >> 16) & 0xFF) as f32 / 255.0;
    let g = ((rgb >> 8) & 0xFF) as f32 / 255.0;
    let b = (rgb & 0xFF) as f32 / 255.0;
    Color::from_rgb(r, g, b)
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_luminance(c: Color) -> f32 {
        fn linear(channel: f32) -> f32 {
            if channel <= 0.03928 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    }

    fn contrast_ratio(fg: Color, bg: Color) -> f32 {
        let l1 = relative_luminance(fg);
        let l2 = relative_luminance(bg);
        let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn palettes_have_distinct_backgrounds_and_valid_channels() {
        let light = ThemePalette::aether_light();
        let silver = ThemePalette::silver_mist();
        let dark = ThemePalette::obsidian_flow();
        assert_ne!(light.canvas, dark.canvas);
        assert_ne!(light.canvas, silver.canvas);
        assert_ne!(silver.canvas, dark.canvas);
        assert!(light.canvas.r > 0.9);
        assert!(silver.canvas.r > 0.85 && silver.canvas.r < 0.95);
        assert!(dark.canvas.r < 0.1);
    }

    #[test]
    fn text_tokens_meet_wcag_aa_contrast_on_surfaces() {
        let light = ThemePalette::aether_light();
        for surface in [light.canvas, light.surface_lowest, light.surface_low] {
            assert!(contrast_ratio(light.text_primary, surface) >= 10.0);
            assert!(contrast_ratio(light.text_secondary, surface) >= 7.0);
            assert!(contrast_ratio(light.text_muted, surface) >= 4.5);
        }

        let silver = ThemePalette::silver_mist();
        for surface in [silver.canvas, silver.surface_lowest, silver.surface_low] {
            assert!(contrast_ratio(silver.text_primary, surface) >= 10.0);
            assert!(contrast_ratio(silver.text_secondary, surface) >= 7.0);
            assert!(contrast_ratio(silver.text_muted, surface) >= 4.5);
        }

        let dark = ThemePalette::obsidian_flow();
        for surface in [dark.canvas, dark.surface_lowest, dark.surface_low] {
            assert!(contrast_ratio(dark.text_primary, surface) >= 10.0);
            assert!(contrast_ratio(dark.text_secondary, surface) >= 7.0);
            assert!(contrast_ratio(dark.text_muted, surface) >= 4.5);
        }
    }

    #[test]
    fn resolved_palettes_preserve_wcag_aa_across_all_accents_and_dark_styles() {
        for preset in [
            ThemePreset::AetherLight,
            ThemePreset::SilverMist,
            ThemePreset::ObsidianFlow,
        ] {
            for dark_style in DarkStylePreset::ALL {
                for accent in AccentColorPreset::ALL {
                    for tint in SurfaceTintPreset::ALL {
                        let p = ThemePalette::resolve(preset, dark_style, accent, tint);
                        assert!(
                            contrast_ratio(p.text_primary, p.canvas) >= 10.0,
                            "text_primary contrast failed for {preset:?}/{dark_style:?}/{accent:?}/{tint:?}"
                        );
                        assert!(
                            contrast_ratio(p.on_accent, p.accent_primary) >= 3.0,
                            "on_accent contrast failed for {preset:?}/{dark_style:?}/{accent:?}/{tint:?}"
                        );
                    }
                }
            }
        }
    }
}
