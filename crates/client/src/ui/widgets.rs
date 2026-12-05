//! Reusable components of the design system.

use crate::theme::{
    self, CONTROL_H, FS_BODY, FS_SMALL, Palette, R_CARD, R_CONTROL, SP_M, SP_S, font, font_bold,
    palette,
};
use egui::{
    Align2, Color32, CornerRadius, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, vec2,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

fn colors(p: &Palette, kind: Kind, hovered: bool, enabled: bool) -> (Color32, Color32) {
    let (bg, fg) = match kind {
        Kind::Primary => (if hovered { p.accent_hover } else { p.accent }, p.on_accent),
        Kind::Secondary => (if hovered { p.border } else { p.surface_alt }, p.text),
        Kind::Ghost => (
            if hovered {
                p.surface_alt
            } else {
                Color32::TRANSPARENT
            },
            p.text,
        ),
        Kind::Danger => (
            if hovered {
                p.danger.gamma_multiply(0.9)
            } else {
                p.danger
            },
            Color32::WHITE,
        ),
    };
    if enabled {
        (bg, fg)
    } else {
        (bg.gamma_multiply(0.5), fg.gamma_multiply(0.5))
    }
}

/// Button with optional leading icon. `width` = None → fit content.
/// If the label does not fit, only the icon is shown (the caller adds a tooltip).
pub fn button_ex(
    ui: &mut Ui,
    kind: Kind,
    icon: Option<&str>,
    text: &str,
    width: Option<f32>,
    enabled: bool,
) -> Response {
    let p = palette(ui.ctx());
    let f = if kind == Kind::Primary {
        font_bold(FS_BODY)
    } else {
        font(FS_BODY)
    };
    let ifont = theme::icon_font(16.0);
    let text_w = if text.is_empty() {
        0.0
    } else {
        ui.painter()
            .layout_no_wrap(text.to_string(), f.clone(), Color32::WHITE)
            .size()
            .x
    };
    let icon_w = if icon.is_some() { 16.0 } else { 0.0 };
    let gap = if icon.is_some() && !text.is_empty() {
        8.0
    } else {
        0.0
    };
    let content_w = icon_w + gap + text_w;
    let w = width.unwrap_or(content_w + 2.0 * SP_M).max(CONTROL_H);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, CONTROL_H),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let a11y = if text.is_empty() {
        icon.unwrap_or_default()
    } else {
        text
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, a11y));
    if ui.is_rect_visible(rect) {
        let hovered = enabled && resp.hovered();
        let (bg, fg) = colors(p, kind, hovered, enabled);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(R_CONTROL), bg);
        let avail = rect.width() - 2.0 * SP_S;
        let cy = rect.center().y;
        if icon.is_some() && content_w > avail {
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                icon.unwrap_or_default(),
                ifont,
                fg,
            );
        } else {
            let shown_w = content_w.min(avail);
            let mut x = rect.center().x - shown_w / 2.0;
            if let Some(i) = icon {
                ui.painter()
                    .text(egui::pos2(x + 8.0, cy), Align2::CENTER_CENTER, i, ifont, fg);
                x += icon_w + gap;
            }
            if !text.is_empty() {
                let t = if text_w > avail - icon_w - gap {
                    elide(ui, text, f.clone(), avail - icon_w - gap)
                } else {
                    text.to_string()
                };
                ui.painter()
                    .text(egui::pos2(x, cy), Align2::LEFT_CENTER, t, f, fg);
            }
        }
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn primary(ui: &mut Ui, text: &str) -> Response {
    button_ex(ui, Kind::Primary, None, text, None, true)
}
pub fn secondary(ui: &mut Ui, text: &str) -> Response {
    button_ex(ui, Kind::Secondary, None, text, None, true)
}

/// Square icon-only button with tooltip.
pub fn icon_button(ui: &mut Ui, icon: &str, tooltip: &str) -> Response {
    icon_button_sized(ui, icon, tooltip, CONTROL_H, false)
}

pub fn icon_button_sized(
    ui: &mut Ui,
    icon: &str,
    tooltip: &str,
    size: f32,
    active: bool,
) -> Response {
    let p = palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip));
    if ui.is_rect_visible(rect) {
        let bg = if active {
            p.accent_soft
        } else if resp.hovered() {
            p.surface_alt
        } else {
            Color32::TRANSPARENT
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(R_CONTROL), bg);
        let fg = if active {
            p.accent
        } else if resp.hovered() {
            p.text
        } else {
            p.muted
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            icon,
            theme::icon_font(size * 0.55),
            fg,
        );
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = palette(ui.ctx());
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(R_CARD))
        .inner_margin(egui::Margin::same(SP_M as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Muted uppercase-ish section label.
pub fn section(ui: &mut Ui, text: &str) {
    let p = palette(ui.ctx());
    ui.add_space(2.0);
    ui.label(RichText::new(text).font(font_bold(FS_SMALL)).color(p.muted));
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(font_bold(theme::FS_HEADING)));
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(font_bold(theme::FS_TITLE)));
}

pub fn muted(ui: &mut Ui, text: &str) -> Response {
    let p = palette(ui.ctx());
    ui.add(egui::Label::new(RichText::new(text).color(p.muted)).wrap())
}

pub fn small(ui: &mut Ui, text: &str) -> Response {
    let p = palette(ui.ctx());
    ui.add(egui::Label::new(RichText::new(text).size(FS_SMALL).color(p.muted)).truncate())
}

/// Single-line text input with consistent styling.
pub fn text_input(ui: &mut Ui, value: &mut String, hint: &str, width: f32) -> Response {
    let p = palette(ui.ctx());
    let resp = egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(R_CONTROL))
        .inner_margin(egui::Margin::symmetric(8, 0))
        .show(ui, |ui| {
            // egui text fields have no long-press paste menu on Android: add a paste button.
            let paste_w = if crate::MOBILE { 30.0 } else { 0.0 };
            let edit_w = width - 16.0 - paste_w;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let mut resp = ui.add(
                    egui::TextEdit::singleline(value)
                        .hint_text(RichText::new(hint).color(p.faint))
                        .frame(egui::Frame::NONE)
                        .desired_width(edit_w)
                        .min_size(vec2(edit_w, CONTROL_H - 2.0))
                        .align(egui::Align2::LEFT_CENTER)
                        .margin(egui::Margin::ZERO)
                        .char_limit(64),
                );
                if crate::MOBILE {
                    let paste = tr_paste(ui);
                    if icon_button_sized(
                        ui,
                        egui_phosphor::regular::CLIPBOARD_TEXT,
                        paste,
                        28.0,
                        false,
                    )
                    .clicked()
                        && let Some(text) = crate::clipboard::get()
                    {
                        // Up to 256 chars so a whole pasted invite survives; screens extract what they need.
                        *value = text.trim().chars().take(256).collect();
                        resp.mark_changed();
                    }
                }
                resp
            })
            .inner
        })
        .inner;
    // The hint doubles as the field's accessible name (there is no separate label).
    if !hint.is_empty() {
        let label = hint.to_string();
        ui.ctx()
            .accesskit_node_builder(resp.id, |n| n.set_label(label));
    }
    resp
}

/// "Paste" in the UI language (widgets do not know the app; the language is in egui memory).
fn tr_paste(ui: &Ui) -> &'static str {
    let lang = ui
        .ctx()
        .data(|d| d.get_temp::<crate::i18n::Lang>(egui::Id::NULL.with("lang")))
        .unwrap_or(crate::i18n::Lang::En);
    crate::i18n::tr(lang, crate::i18n::T::Paste)
}

/// Segmented control. Returns true if changed.
pub fn segmented<V: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut V,
    options: &[(V, &str)],
    width: f32,
) -> bool {
    let p = palette(ui.ctx());
    let n = options.len().max(1) as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(width, CONTROL_H), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(R_CONTROL), p.surface_alt);
    let seg_w = rect.width() / n;
    let mut changed = false;
    for (i, (v, label)) in options.iter().enumerate() {
        let r = egui::Rect::from_min_size(
            rect.min + vec2(seg_w * i as f32, 0.0),
            vec2(seg_w, CONTROL_H),
        )
        .shrink(3.0);
        let resp = ui.interact(
            r,
            ui.scope_id()
                .with(("seg", i, rect.min.x as i32, rect.min.y as i32)),
            Sense::click(),
        );
        let selected = *value == *v;
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, *label)
        });
        if selected {
            ui.painter()
                .rect_filled(r, CornerRadius::same(R_CONTROL - 2), p.surface);
            ui.painter().rect_stroke(
                r,
                CornerRadius::same(R_CONTROL - 2),
                Stroke::new(1.0, p.border),
                StrokeKind::Inside,
            );
        } else if resp.hovered() {
            ui.painter().rect_filled(
                r,
                CornerRadius::same(R_CONTROL - 2),
                p.border.gamma_multiply(0.5),
            );
        }
        let f = if selected {
            font_bold(FS_SMALL + 1.0)
        } else {
            font(FS_SMALL + 1.0)
        };
        let text = elide(ui, label, f.clone(), r.width() - 6.0);
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            text,
            f,
            if selected { p.text } else { p.muted },
        );
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
            && !selected
        {
            *value = *v;
            changed = true;
        }
    }
    changed
}

/// iOS-style switch with label on the left. Returns true if toggled.
pub fn toggle(ui: &mut Ui, value: &mut bool, label: &str) -> bool {
    let p = palette(ui.ctx());
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *value, label));
    let sw = egui::Rect::from_min_size(
        egui::pos2(rect.right() - 36.0, rect.center().y - 10.0),
        vec2(36.0, 20.0),
    );
    let t = ui.ctx().animate_bool(resp.id, *value);
    let track = if *value { p.accent } else { p.border };
    ui.painter().rect_filled(sw, CornerRadius::same(10), track);
    let knob_x = egui::lerp(sw.left() + 10.0..=sw.right() - 10.0, t);
    ui.painter()
        .circle_filled(egui::pos2(knob_x, sw.center().y), 8.0, Color32::WHITE);
    let text_w = rect.width() - 48.0;
    let text = elide(ui, label, font(FS_BODY), text_w);
    ui.painter().text(
        egui::pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font(FS_BODY),
        p.text,
    );
    if resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        *value = !*value;
        return true;
    }
    false
}

/// Truncates text with an ellipsis to fit `max_w`.
pub fn elide(ui: &Ui, text: &str, f: egui::FontId, max_w: f32) -> String {
    let fits = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_string(), f.clone(), Color32::WHITE)
            .size()
            .x
            <= max_w
    };
    if fits(text) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let s: String = chars[..mid].iter().collect::<String>() + "…";
        if fits(&s) { lo = mid } else { hi = mid - 1 }
    }
    if lo == 0 {
        "…".into()
    } else {
        chars[..lo].iter().collect::<String>() + "…"
    }
}

pub fn avatar_color(name: &str) -> Color32 {
    let h = name
        .bytes()
        .fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    const HUES: [Color32; 8] = [
        Color32::from_rgb(0x4C, 0x7A, 0xA8),
        Color32::from_rgb(0x8E, 0x5E, 0xA2),
        Color32::from_rgb(0x3E, 0x8E, 0x7E),
        Color32::from_rgb(0xB0, 0x6A, 0x3B),
        Color32::from_rgb(0xA8, 0x4B, 0x5C),
        Color32::from_rgb(0x5E, 0x7F, 0x3A),
        Color32::from_rgb(0x6B, 0x6E, 0xB0),
        Color32::from_rgb(0x9A, 0x7B, 0x2F),
    ];
    HUES[(h % 8) as usize]
}

/// Circle with the first letter of the name, plus an optional presence dot.
pub fn avatar(ui: &mut Ui, name: &str, size: f32, online: Option<bool>) -> Response {
    let p = palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let c = rect.center();
    ui.painter()
        .circle_filled(c, size / 2.0, avatar_color(name));
    let initial = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default();
    ui.painter().text(
        c,
        Align2::CENTER_CENTER,
        initial,
        font_bold(size * 0.48),
        Color32::WHITE,
    );
    if let Some(on) = online {
        let r = (size * 0.16).max(3.5);
        let dc = c + vec2(size * 0.36, size * 0.36);
        ui.painter().circle_filled(dc, r + 1.5, p.surface);
        ui.painter()
            .circle_filled(dc, r, if on { p.success } else { p.faint });
    }
    resp
}

pub fn dot(ui: &mut Ui, color: Color32, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().circle_filled(rect.center(), size / 2.0, color);
    resp
}

/// Pill-shaped badge.
pub fn badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    let f = font_bold(FS_SMALL - 1.0);
    let g = ui.painter().layout_no_wrap(text.to_string(), f.clone(), fg);
    let size = vec2(g.size().x + 12.0, 20.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, f, fg);
}

/// A clickable full-width row with hover highlight. Content is laid out horizontally.
pub fn list_row<R>(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug + Send + Sync + 'static,
    height: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let p = palette(ui.ctx());
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(R_CONTROL), p.surface_alt);
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(SP_S, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let r = add(&mut child);
    (resp.on_hover_cursor(egui::CursorIcon::PointingHand), r)
}

pub fn format_clock(ms: u64) -> String {
    let total = ms / 1000;
    let (h, m, s) = (total / 3600, (total / 60) % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else if ms < 10_000 {
        format!("{m}:{s:02}.{}", (ms % 1000) / 100)
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn format_date(ms: i64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_millis_opt(ms).single() {
        Some(t) => t.format("%d.%m.%Y %H:%M").to_string(),
        None => String::new(),
    }
}

pub fn format_date_pgn(ms: i64) -> String {
    let (y, mo, d) = civil_from_days(ms.div_euclid(1000).div_euclid(86400));
    format!("{y:04}.{mo:02}.{d:02}")
}

/// Days since 1970-01-01 → (year, month, day). Howard Hinnant's algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_format() {
        assert_eq!(format_clock(300_000), "5:00");
        assert_eq!(format_clock(9_400), "0:09.4");
        assert_eq!(format_clock(3_725_000), "1:02:05");
    }

    #[test]
    fn dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(format_date_pgn(1_765_238_400_000), "2025.12.09");
    }
}
