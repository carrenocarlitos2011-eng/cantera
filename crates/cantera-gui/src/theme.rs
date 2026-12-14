//! The brand look: palettes from the logo, egui style, fonts. Applied once at
//! startup and again only when the mode changes.

use cantera_world::IssueKind;
use eframe::egui::{self, Color32};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 2] = [ThemeMode::Dark, ThemeMode::Light];

    pub fn palette(self) -> Palette {
        match self {
            ThemeMode::Dark => Palette::dark(),
            ThemeMode::Light => Palette::light(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub widget: Color32,
    pub widget_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_weak: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    /// Text on an `accent` fill.
    pub accent_text: Color32,
    pub viewport_top: Color32,
    pub viewport_bottom: Color32,
    pub hover_outline: Color32,
    pub selection: Color32,
    pub danger: Color32,
    pub warning: Color32,
}

/// Color of a check issue's mark, as `highlight_issues` in AGENTS.md: red for
/// structure and physics, cyan for loose fluid, amber for the rest.
pub fn issue_color(kind: IssueKind, pal: &Palette) -> Color32 {
    match kind {
        IssueKind::LooseFluid => Color32::from_rgb(0x3f, 0xb8, 0xc4),
        IssueKind::Floating | IssueKind::TooNew | IssueKind::BlockedAccess => pal.warning,
        _ => pal.danger,
    }
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            bg: hex(0x16130f),
            panel: hex(0x1e1a16),
            widget: hex(0x2a251f),
            widget_hover: hex(0x342e27),
            border: hex(0x3a332b),
            text: hex(0xeae5dc),
            text_weak: hex(0x9c948a),
            accent: hex(0xd97742),
            accent_hover: hex(0xe8895a),
            accent_text: hex(0x16130f),
            viewport_top: hex(0x2a241e),
            viewport_bottom: hex(0x121010),
            hover_outline: hex(0xeae5dc),
            selection: hex(0xd97742),
            danger: hex(0xc4553f),
            warning: hex(0xd9a441),
        }
    }

    pub fn light() -> Self {
        Self {
            bg: hex(0xeae5dc),
            panel: hex(0xf3efe8),
            widget: hex(0xe2dcd2),
            widget_hover: hex(0xd8d0c4),
            border: hex(0xcfc6b8),
            text: hex(0x1e1a16),
            text_weak: hex(0x6b6259),
            accent: hex(0xd97742),
            accent_hover: hex(0xc4662f),
            accent_text: hex(0x16130f),
            viewport_top: hex(0xf3efe8),
            viewport_bottom: hex(0xd9d1c4),
            hover_outline: hex(0x1e1a16),
            selection: hex(0xd97742),
            danger: hex(0xb3412c),
            warning: hex(0xa8731a),
        }
    }
}

/// Font family for headings and emphasis.
pub const SEMIBOLD: &str = "semibold";
/// Font family for icon glyphs: Phosphor first, then the text fonts.
pub const ICONS: &str = "icons";

/// Inter for text, Phosphor as the icon fallback, and a semibold family that
/// falls back to the same chain.
pub fn font_definitions() -> egui::FontDefinitions {
    use egui::{FontData, FontFamily};
    use std::sync::Arc;

    let mut defs = egui::FontDefinitions::default();
    for (name, bytes) in [
        (
            "Inter-Regular",
            &include_bytes!("../assets/fonts/Inter-Regular.ttf")[..],
        ),
        (
            "Inter-SemiBold",
            &include_bytes!("../assets/fonts/Inter-SemiBold.ttf")[..],
        ),
    ] {
        defs.font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    let prop = defs.families.entry(FontFamily::Proportional).or_default();
    prop.insert(0, "Inter-Regular".into());
    egui_phosphor::add_to_fonts(&mut defs, egui_phosphor::Variant::Regular);
    let mut semi = vec!["Inter-SemiBold".to_owned()];
    semi.extend(defs.families[&FontFamily::Proportional].iter().cloned());
    defs.families
        .insert(FontFamily::Name(SEMIBOLD.into()), semi);
    let mut icons = vec!["phosphor".to_owned()];
    icons.extend(defs.families[&FontFamily::Proportional].iter().cloned());
    defs.families.insert(FontFamily::Name(ICONS.into()), icons);
    defs
}

pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions());
}

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// Builds the egui style for `mode` and makes it current. Called at startup
/// and when the mode changes, never every frame.
pub fn apply(ctx: &egui::Context, mode: ThemeMode) {
    use egui::{CornerRadius, FontFamily, FontId, Stroke, TextStyle};

    let p = mode.palette();
    let (theme, mut v) = match mode {
        ThemeMode::Dark => (egui::Theme::Dark, egui::Visuals::dark()),
        ThemeMode::Light => (egui::Theme::Light, egui::Visuals::light()),
    };
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.extreme_bg_color = p.bg;
    v.faint_bg_color = p.widget;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.override_text_color = Some(p.text);
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0, p.accent_text);
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    let w = &mut v.widgets;
    for (state, fill, stroke) in [
        (&mut w.noninteractive, p.panel, p.border),
        (&mut w.inactive, p.widget, p.border),
        (&mut w.hovered, p.widget_hover, p.accent),
        (&mut w.active, p.accent, p.accent),
        (&mut w.open, p.widget_hover, p.border),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke.color = stroke;
        state.corner_radius = CornerRadius::same(6);
    }
    w.active.fg_stroke.color = p.accent_text;

    ctx.set_theme(theme);
    ctx.style_mut_of(theme, |style| {
        style.visuals = v;
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(16.0, FontFamily::Name(SEMIBOLD.into())),
            ),
            (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(13.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(11.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(12.5, FontFamily::Monospace),
            ),
        ]
        .into();
    });
}

/// WCAG contrast ratio between two opaque colors (1 to 21).
pub fn contrast(a: Color32, b: Color32) -> f32 {
    fn luminance(c: Color32) -> f32 {
        let lin = |u: u8| {
            let s = u as f32 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_black_white_is_21() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(Color32::WHITE, Color32::BLACK) - 21.0).abs() < 0.01);
    }

    #[test]
    fn palettes_meet_contrast() {
        for p in [Palette::dark(), Palette::light()] {
            assert!(contrast(p.text, p.bg) >= 4.5, "{p:?}");
            assert!(contrast(p.text, p.panel) >= 4.5, "{p:?}");
            assert!(contrast(p.accent_text, p.accent) >= 4.5, "{p:?}");
            assert!(contrast(p.text_weak, p.panel) >= 3.0, "{p:?}");
        }
    }

    #[test]
    fn icons_family_puts_phosphor_before_inter() {
        // Inter has its own glyphs in the private use area that would
        // shadow Phosphor's (e.g. ARROWS_CLOCKWISE rendered as a dot).
        let defs = font_definitions();
        let icons = &defs.families[&egui::FontFamily::Name(ICONS.into())];
        assert_eq!(icons[0], "phosphor");
        assert!(icons.iter().any(|f| f == "Inter-Regular"));
    }

    #[test]
    fn fonts_have_inter_semibold_and_icons() {
        use egui::FontFamily;
        let defs = font_definitions();
        for name in ["Inter-Regular", "Inter-SemiBold", "phosphor"] {
            assert!(defs.font_data.contains_key(name), "{name}");
        }
        let prop = &defs.families[&FontFamily::Proportional];
        assert_eq!(prop[0], "Inter-Regular");
        assert!(prop.iter().any(|f| f == "phosphor"));
        let semi = &defs.families[&FontFamily::Name(SEMIBOLD.into())];
        assert_eq!(semi[0], "Inter-SemiBold");
        assert!(semi.iter().any(|f| f == "phosphor"));
    }

    #[test]
    fn dark_uses_brand_colors() {
        let p = Palette::dark();
        assert_eq!(p.text, Color32::from_rgb(0xea, 0xe5, 0xdc));
        assert_eq!(p.accent, Color32::from_rgb(0xd9, 0x77, 0x42));
    }

    #[test]
    fn issue_colors_follow_agents_md() {
        use cantera_world::IssueKind;
        for p in [Palette::dark(), Palette::light()] {
            let red = issue_color(IssueKind::BrokenDoor, &p);
            let cyan = issue_color(IssueKind::LooseFluid, &p);
            let amber = issue_color(IssueKind::Floating, &p);
            assert_eq!(red, p.danger);
            assert_eq!(amber, p.warning);
            assert!(red != cyan && cyan != amber && red != amber);
            assert_eq!(issue_color(IssueKind::TooNew, &p), amber);
            assert_eq!(issue_color(IssueKind::BlockedAccess, &p), amber);
            assert_eq!(issue_color(IssueKind::Unsupported, &p), red);
        }
    }
}
