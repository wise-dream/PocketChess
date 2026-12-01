//! Design tokens (colours, spacing, typography) and their application to egui.
//! See docs/DESIGN_SYSTEM.md.

use crate::settings::BoardTheme;
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, Style,
    TextStyle, Visuals,
};
use std::sync::Arc;

pub const SP_XS: f32 = 4.0;
pub const SP_S: f32 = 8.0;
pub const SP_M: f32 = 12.0;
pub const SP_L: f32 = 16.0;
pub const SP_XL: f32 = 24.0;

pub const R_CONTROL: u8 = 6;
pub const R_CARD: u8 = 10;

pub const FS_SMALL: f32 = 12.0;
pub const FS_BODY: f32 = 14.0;
pub const FS_TITLE: f32 = 16.0;
pub const FS_HEADING: f32 = 20.0;

pub const CONTROL_H: f32 = 32.0;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_soft: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub success: Color32,
}

pub const LIGHT: Palette = Palette {
    dark: false,
    bg: Color32::from_rgb(0xF4, 0xF3, 0xEF),
    surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    surface_alt: Color32::from_rgb(0xEC, 0xEA, 0xE4),
    border: Color32::from_rgb(0xDE, 0xDB, 0xD3),
    text: Color32::from_rgb(0x1E, 0x1D, 0x1B),
    muted: Color32::from_rgb(0x6B, 0x67, 0x60),
    faint: Color32::from_rgb(0x9C, 0x98, 0x90),
    accent: Color32::from_rgb(0x2E, 0x6B, 0x5A),
    accent_hover: Color32::from_rgb(0x25, 0x59, 0x4B),
    accent_soft: Color32::from_rgb(0xDD, 0xEB, 0xE5),
    on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    danger: Color32::from_rgb(0xB9, 0x3B, 0x2A),
    warning: Color32::from_rgb(0xB0, 0x74, 0x12),
    success: Color32::from_rgb(0x2F, 0x85, 0x5A),
};

pub const DARK: Palette = Palette {
    dark: true,
    bg: Color32::from_rgb(0x16, 0x17, 0x19),
    surface: Color32::from_rgb(0x20, 0x21, 0x24),
    surface_alt: Color32::from_rgb(0x2A, 0x2C, 0x30),
    border: Color32::from_rgb(0x35, 0x38, 0x3D),
    text: Color32::from_rgb(0xEC, 0xEA, 0xE6),
    muted: Color32::from_rgb(0xA3, 0x9F, 0x98),
    faint: Color32::from_rgb(0x74, 0x71, 0x6B),
    accent: Color32::from_rgb(0x5C, 0xB0, 0x96),
    accent_hover: Color32::from_rgb(0x6F, 0xC2, 0xA8),
    accent_soft: Color32::from_rgb(0x1F, 0x36, 0x30),
    on_accent: Color32::from_rgb(0x0E, 0x1A, 0x16),
    danger: Color32::from_rgb(0xE2, 0x6A, 0x55),
    warning: Color32::from_rgb(0xE0, 0xA8, 0x3E),
    success: Color32::from_rgb(0x5C, 0xB8, 0x7F),
};

pub fn palette(ctx: &egui::Context) -> &'static Palette {
    if ctx.global_style().visuals.dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BoardColors {
    pub light: Color32,
    pub dark: Color32,
    pub last_move: Color32,
    pub selected: Color32,
    pub hint: Color32,
    pub check: Color32,
    pub coord_on_light: Color32,
    pub coord_on_dark: Color32,
}

pub fn board_colors(t: BoardTheme) -> BoardColors {
    let (light, dark) = match t {
        BoardTheme::Walnut => (
            Color32::from_rgb(0xEE, 0xD9, 0xB6),
            Color32::from_rgb(0xB5, 0x88, 0x63),
        ),
        BoardTheme::Forest => (
            Color32::from_rgb(0xEB, 0xEC, 0xD0),
            Color32::from_rgb(0x77, 0x95, 0x56),
        ),
        BoardTheme::Ocean => (
            Color32::from_rgb(0xDE, 0xE3, 0xE6),
            Color32::from_rgb(0x8C, 0xA2, 0xAD),
        ),
        BoardTheme::Slate => (
            Color32::from_rgb(0xD9, 0xD9, 0xD9),
            Color32::from_rgb(0x8B, 0x8B, 0x8B),
        ),
    };
    BoardColors {
        light,
        dark,
        last_move: Color32::from_rgba_unmultiplied(0xF5, 0xD4, 0x3C, 110),
        selected: Color32::from_rgba_unmultiplied(0x3C, 0x8C, 0x6E, 120),
        hint: Color32::from_rgba_unmultiplied(0x1E, 0x32, 0x28, 70),
        check: Color32::from_rgba_unmultiplied(0xE0, 0x2A, 0x1A, 200),
        coord_on_light: dark,
        coord_on_dark: light,
    }
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn icons() -> FontFamily {
    FontFamily::Name("icons".into())
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, icons())
}

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, semibold())
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "inter".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../assets/fonts/Inter-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "inter-semibold".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../../assets/fonts/Inter-SemiBold.ttf"
        ))),
    );
    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
    prop.insert(0, "inter".into());
    let fallbacks: Vec<String> = prop.iter().skip(1).cloned().collect();
    let mut bold = vec!["inter-semibold".to_string()];
    bold.extend(fallbacks);
    fonts.families.insert(semibold(), bold);
    // Icons get their own family: Inter has glyphs in the Private Use Area (where
    // Phosphor keeps its icons) and Phosphor has Latin glyphs, so they cannot share one.
    fonts.font_data.insert(
        "phosphor".into(),
        Arc::new(
            FontData::from_static(egui_phosphor::Variant::Regular.font_bytes()).tweak(
                egui::FontTweak {
                    y_offset_factor: -0.05,
                    ..Default::default()
                },
            ),
        ),
    );
    fonts.families.insert(icons(), vec!["phosphor".into()]);
    ctx.set_fonts(fonts);
}

fn visuals_for(p: &Palette) -> Visuals {
    let mut v = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.extreme_bg_color = p.surface;
    v.faint_bg_color = p.surface_alt;
    v.hyperlink_color = p.accent;
    v.override_text_color = Some(p.text);
    v.weak_text_color = Some(p.muted);
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(R_CARD);
    v.menu_corner_radius = CornerRadius::same(R_CARD);
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 90 } else { 30 }),
    };
    v.popup_shadow = v.window_shadow;
    v.text_cursor.stroke = Stroke::new(2.0, p.accent);
    let r = CornerRadius::same(R_CONTROL);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.surface;
    w.noninteractive.weak_bg_fill = p.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = r;
    w.inactive.bg_fill = p.surface_alt;
    w.inactive.weak_bg_fill = p.surface_alt;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.corner_radius = r;
    w.inactive.expansion = 0.0;
    w.hovered.bg_fill = p.border;
    w.hovered.weak_bg_fill = p.border;
    w.hovered.bg_stroke = Stroke::NONE;
    w.hovered.fg_stroke = Stroke::new(1.0, p.text);
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;
    w.active.bg_fill = p.accent;
    w.active.weak_bg_fill = p.accent_soft;
    w.active.bg_stroke = Stroke::NONE;
    w.active.fg_stroke = Stroke::new(1.0, p.text);
    w.active.corner_radius = r;
    w.active.expansion = 0.0;
    w.open = w.hovered;
    v
}

fn style_for(p: &Palette) -> Style {
    let mut s = Style {
        visuals: visuals_for(p),
        ..Style::default()
    };
    s.text_styles = [
        (TextStyle::Small, font(FS_SMALL)),
        (TextStyle::Body, font(FS_BODY)),
        (TextStyle::Button, font(FS_BODY)),
        (TextStyle::Heading, font_bold(FS_HEADING)),
        (TextStyle::Monospace, FontId::monospace(13.0)),
    ]
    .into();
    s.spacing.item_spacing = egui::vec2(SP_S, SP_S);
    s.spacing.button_padding = egui::vec2(SP_M, 6.0);
    s.spacing.interact_size = egui::vec2(32.0, 28.0);
    s.spacing.window_margin = Margin::same(SP_L as i8);
    s.spacing.menu_margin = Margin::same(6);
    s.spacing.combo_width = 160.0;
    s.spacing.text_edit_width = 220.0;
    s.spacing.scroll.bar_width = 6.0;
    s.spacing.scroll.floating = true;
    s.interaction.selectable_labels = false;
    s.animation_time = 0.12;
    s
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_style_of(egui::Theme::Light, style_for(&LIGHT));
    ctx.set_style_of(egui::Theme::Dark, style_for(&DARK));
}
