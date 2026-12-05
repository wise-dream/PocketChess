//! Interactive chess board widget (custom painted).

use crate::pieces::PieceSet;
use crate::store::Anim;
use crate::theme::BoardColors;
use chess_core::{Color, Game, PieceKind, Sq, UciMove};
use egui::{
    Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2,
};

pub const ANIM_SECS: f64 = 0.16;

pub struct BoardInput<'a> {
    pub id: egui::Id,
    pub game: &'a Game,
    /// Ply to display (0 = start position).
    pub ply: usize,
    /// Side shown at the bottom.
    pub orientation: Color,
    /// Colour the user may move right now (only for the live position).
    pub movable: Option<Color>,
    pub colors: BoardColors,
    pub show_coords: bool,
    pub show_legal: bool,
    pub show_last_move: bool,
    pub anim: Option<Anim>,
}

#[derive(Clone, Default)]
struct Mem {
    selected: Option<Sq>,
    drag_from: Option<Sq>,
    /// Last pointer position during a drag. On touch screens the pointer is gone by the
    /// frame the drag stops, so the drop square comes from here.
    drag_pos: Option<egui::Pos2>,
    promo: Option<(Sq, Sq)>,
}

pub struct BoardOutput {
    pub mv: Option<UciMove>,
    /// The move was made by dragging (no slide animation needed).
    pub dragged: bool,
}

fn file_rank(sq: Sq) -> (u8, u8) {
    (sq % 8, sq / 8)
}

/// Screen rect of a square.
fn sq_rect(board: Rect, sq: Sq, o: Color) -> Rect {
    let s = board.width() / 8.0;
    let (f, r) = file_rank(sq);
    let (col, row) = match o {
        Color::White => (f, 7 - r),
        Color::Black => (7 - f, r),
    };
    Rect::from_min_size(
        pos2(board.min.x + col as f32 * s, board.min.y + row as f32 * s),
        Vec2::splat(s),
    )
}

fn sq_at(board: Rect, p: Pos2, o: Color) -> Option<Sq> {
    if !board.contains(p) {
        return None;
    }
    let s = board.width() / 8.0;
    let col = (((p.x - board.min.x) / s) as i32).clamp(0, 7) as u8;
    let row = (((p.y - board.min.y) / s) as i32).clamp(0, 7) as u8;
    let (f, r) = match o {
        Color::White => (col, 7 - row),
        Color::Black => (7 - col, row),
    };
    Some(r * 8 + f)
}

/// Largest pixel-aligned square board that fits `avail`, centred.
pub fn fit_board(avail: Rect, ppp: f32) -> Rect {
    let side = avail.width().min(avail.height()).max(64.0);
    let sq_px = ((side * ppp) / 8.0).floor().max(4.0);
    let side = sq_px * 8.0 / ppp;
    let min = avail.center() - Vec2::splat(side / 2.0);
    let min = pos2((min.x * ppp).round() / ppp, (min.y * ppp).round() / ppp);
    Rect::from_min_size(min, Vec2::splat(side))
}

pub fn show(
    ui: &mut egui::Ui,
    rect: Rect,
    pieces: &mut PieceSet,
    inp: BoardInput<'_>,
) -> BoardOutput {
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();
    let mut mem: Mem = ctx.data(|d| d.get_temp(inp.id)).unwrap_or_default();
    let live = inp.ply == inp.game.ply();
    let movable = if live { inp.movable } else { None };
    if movable.is_none() {
        mem = Mem::default();
    }
    let o = inp.orientation;
    let sq = rect.width() / 8.0;
    let resp = ui.interact(rect, inp.id.with("area"), Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, "Chessboard"));
    let painter = ui.painter_at(rect.expand(2.0));
    let c = inp.colors;
    let mut out = BoardOutput {
        mv: None,
        dragged: false,
    };

    let own_piece = |s: Sq| -> bool {
        movable.is_some_and(|m| inp.game.piece_at(inp.ply, s).is_some_and(|(pc, _)| pc == m))
    };
    let targets_for = |s: Sq| -> Vec<Sq> {
        if movable.is_some() {
            inp.game.legal_targets(s)
        } else {
            Vec::new()
        }
    };

    // ---------------------------------------------------------------- input
    let try_move =
        |mem: &mut Mem, from: Sq, to: Sq, dragged: bool, out: &mut BoardOutput| -> bool {
            if !targets_for(from).contains(&to) {
                return false;
            }
            if inp.game.is_promotion(from, to) {
                mem.promo = Some((from, to));
            } else {
                out.mv = Some(UciMove {
                    from,
                    to,
                    promotion: None,
                });
                out.dragged = dragged;
            }
            mem.selected = None;
            true
        };

    if let Some((from, to)) = mem.promo {
        // Promotion picker consumes the next click.
        if resp.clicked() {
            let picked = resp
                .interact_pointer_pos()
                .and_then(|p| promo_choice(rect, to, o, p));
            if let Some(kind) = picked {
                out.mv = Some(UciMove {
                    from,
                    to,
                    promotion: Some(kind),
                });
            }
            mem.promo = None;
        }
    } else if movable.is_some() {
        if resp.drag_started()
            && let Some(s) = resp.interact_pointer_pos().and_then(|p| sq_at(rect, p, o))
            && own_piece(s)
        {
            mem.drag_from = Some(s);
            mem.selected = Some(s);
        }
        if mem.drag_from.is_some()
            && let Some(p) = resp.interact_pointer_pos().or(ctx.pointer_latest_pos())
        {
            mem.drag_pos = Some(p);
        }
        if resp.drag_stopped()
            && let Some(from) = mem.drag_from.take()
        {
            let to = ctx
                .pointer_latest_pos()
                .or(mem.drag_pos.take())
                .and_then(|p| sq_at(rect, p, o));
            if let Some(to) = to
                && to != from
                && !try_move(&mut mem, from, to, true, &mut out)
            {
                mem.selected = None;
            }
        }
        if resp.clicked()
            && let Some(s) = resp.interact_pointer_pos().and_then(|p| sq_at(rect, p, o))
        {
            let selected = mem.selected;
            match selected {
                Some(sel) if sel == s => mem.selected = None,
                Some(sel) if try_move(&mut mem, sel, s, false, &mut out) => {}
                _ => mem.selected = if own_piece(s) { Some(s) } else { None },
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            mem.selected = None;
        }
    }
    if movable.is_some() && resp.hovered() {
        let hover_sq = ctx.pointer_hover_pos().and_then(|p| sq_at(rect, p, o));
        if mem.drag_from.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if hover_sq.is_some_and(|s| {
            own_piece(s)
                || mem
                    .selected
                    .is_some_and(|sel| targets_for(sel).contains(&s))
        }) {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    // ---------------------------------------------------------------- squares
    painter.rect_filled(rect, CornerRadius::same(3), c.dark);
    for s in 0..64u8 {
        let (f, r) = file_rank(s);
        let light = (f + r) % 2 == 1;
        let r_ = sq_rect(rect, s, o);
        if light {
            painter.rect_filled(r_, corner_for(rect, r_), c.light);
        }
    }
    if inp.show_last_move && inp.ply > 0 {
        let m = &inp.game.moves()[inp.ply - 1];
        for s in [m.from, m.to] {
            let r_ = sq_rect(rect, s, o);
            painter.rect_filled(r_, corner_for(rect, r_), c.last_move);
        }
    }
    if let Some(k) = inp.game.checked_king_at(inp.ply) {
        let r_ = sq_rect(rect, k, o);
        // Soft radial glow approximated by concentric circles.
        for i in 0..6 {
            let t = i as f32 / 6.0;
            painter.circle_filled(
                r_.center(),
                sq * (0.62 - t * 0.38),
                c.check.gamma_multiply(0.18 + t * 0.12),
            );
        }
    }
    if let Some(sel) = mem.selected {
        let r_ = sq_rect(rect, sel, o);
        painter.rect_filled(r_, corner_for(rect, r_), c.selected);
    }

    // ---------------------------------------------------------------- coordinates
    if inp.show_coords && sq >= 22.0 {
        let fs = (sq * 0.19).clamp(9.0, 14.0);
        let font = crate::theme::font_bold(fs);
        for i in 0..8u8 {
            // Files along the bottom row, ranks along the left column.
            let (bottom_sq, left_sq) = match o {
                Color::White => (i, i * 8),
                Color::Black => (7 - i + 56, (7 - i) * 8 + 7),
            };
            let br = sq_rect(rect, bottom_sq, o);
            let (bf, brk) = file_rank(bottom_sq);
            let col = if (bf + brk) % 2 == 1 {
                c.coord_on_light
            } else {
                c.coord_on_dark
            };
            painter.text(
                br.right_bottom() + vec2(-sq * 0.06, -sq * 0.02),
                Align2::RIGHT_BOTTOM,
                ((b'a' + bf) as char).to_string(),
                font.clone(),
                col,
            );
            let lr = sq_rect(rect, left_sq, o);
            let (lf, lrk) = file_rank(left_sq);
            let col = if (lf + lrk) % 2 == 1 {
                c.coord_on_light
            } else {
                c.coord_on_dark
            };
            painter.text(
                lr.left_top() + vec2(sq * 0.06, sq * 0.04),
                Align2::LEFT_TOP,
                ((b'1' + lrk) as char).to_string(),
                font.clone(),
                col,
            );
        }
    }

    // ---------------------------------------------------------------- legal move hints
    if inp.show_legal
        && let Some(sel) = mem.selected
    {
        for t in targets_for(sel) {
            let r_ = sq_rect(rect, t, o);
            if inp.game.piece_at(inp.ply, t).is_some() {
                painter.circle_stroke(r_.center(), sq * 0.43, Stroke::new(sq * 0.08, c.hint));
            } else {
                painter.circle_filled(r_.center(), sq * 0.15, c.hint);
            }
        }
    }

    // ---------------------------------------------------------------- pieces
    let now = ctx.input(|i| i.time);
    let anim = inp
        .anim
        .filter(|a| a.ply == inp.ply && now - a.start < ANIM_SECS && now >= a.start);
    let px = sq * ppp;
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let dragging = mem.drag_from.filter(|_| resp.dragged());
    for s in 0..64u8 {
        let Some((pc, kind)) = inp.game.piece_at(inp.ply, s) else {
            continue;
        };
        if dragging == Some(s) || anim.is_some_and(|a| a.to == s) {
            continue;
        }
        let tex = pieces.texture(&ctx, pc, kind, px);
        painter.image(tex, sq_rect(rect, s, o), uv, Color32::WHITE);
    }
    if let Some(a) = anim
        && let Some((pc, kind)) = inp.game.piece_at(inp.ply, a.to)
    {
        let t = ((now - a.start) / ANIM_SECS).clamp(0.0, 1.0) as f32;
        let e = 1.0 - (1.0 - t).powi(3);
        let from = sq_rect(rect, a.from, o).min;
        let to = sq_rect(rect, a.to, o).min;
        let p = from + (to - from) * e;
        let tex = pieces.texture(&ctx, pc, kind, px);
        painter.image(
            tex,
            Rect::from_min_size(p, Vec2::splat(sq)),
            uv,
            Color32::WHITE,
        );
        ctx.request_repaint();
    }
    if let Some(from) = dragging
        && let Some((pc, kind)) = inp.game.piece_at(inp.ply, from)
        && let Some(p) = ctx.pointer_latest_pos()
    {
        if let Some(t) = sq_at(rect, p, o) {
            let r_ = sq_rect(rect, t, o);
            painter.rect_stroke(
                r_.shrink(1.0),
                0.0,
                Stroke::new((sq * 0.05).max(2.0), Color32::from_white_alpha(170)),
                StrokeKind::Inside,
            );
        }
        let size = sq * 1.08;
        let tex = pieces.texture(&ctx, pc, kind, px);
        ui.painter()
            .clone()
            .with_layer_id(egui::LayerId::new(
                egui::Order::Tooltip,
                inp.id.with("drag"),
            ))
            .image(
                tex,
                Rect::from_center_size(p, Vec2::splat(size)),
                uv,
                Color32::WHITE,
            );
    }

    // ---------------------------------------------------------------- promotion picker
    if let Some((_, to)) = mem.promo {
        painter.rect_filled(rect, CornerRadius::same(3), Color32::from_black_alpha(110));
        let color = inp.game.side_to_move();
        for (i, kind) in PROMO.iter().enumerate() {
            let r_ = promo_rect(rect, to, o, i);
            let hovered = ctx.pointer_hover_pos().is_some_and(|p| r_.contains(p));
            painter.circle_filled(
                r_.center(),
                sq * 0.48,
                if hovered {
                    Color32::from_gray(250)
                } else {
                    Color32::from_gray(225)
                },
            );
            let tex = pieces.texture(&ctx, color, *kind, px);
            painter.image(tex, r_.shrink(sq * 0.06), uv, Color32::WHITE);
        }
    }

    ctx.data_mut(|d| d.insert_temp(inp.id, mem));
    out
}

const PROMO: [PieceKind; 4] = [
    PieceKind::Queen,
    PieceKind::Knight,
    PieceKind::Rook,
    PieceKind::Bishop,
];

fn promo_rect(board: Rect, to: Sq, o: Color, i: usize) -> Rect {
    let base = sq_rect(board, to, o);
    let s = board.width() / 8.0;
    // Stack towards the board centre.
    let down = base.center().y < board.center().y;
    let dy = if down { s } else { -s };
    base.translate(vec2(0.0, dy * i as f32))
}

fn promo_choice(board: Rect, to: Sq, o: Color, p: Pos2) -> Option<PieceKind> {
    (0..4)
        .find(|&i| promo_rect(board, to, o, i).contains(p))
        .map(|i| PROMO[i])
}

/// Rounded corners only on the board's outer corners.
fn corner_for(board: Rect, r: Rect) -> CornerRadius {
    let e = 0.5;
    let mut c = CornerRadius::ZERO;
    let left = (r.min.x - board.min.x).abs() < e;
    let right = (r.max.x - board.max.x).abs() < e;
    let top = (r.min.y - board.min.y).abs() < e;
    let bottom = (r.max.y - board.max.y).abs() < e;
    if left && top {
        c.nw = 3;
    }
    if right && top {
        c.ne = 3;
    }
    if left && bottom {
        c.sw = 3;
    }
    if right && bottom {
        c.se = 3;
    }
    c
}

/// Small non-interactive board for list thumbnails.
pub fn thumbnail(
    ui: &mut egui::Ui,
    rect: Rect,
    pieces: &mut PieceSet,
    fen: &str,
    colors: BoardColors,
    o: Color,
) {
    let painter = ui.painter_at(rect);
    let ctx = ui.ctx().clone();
    let Ok(game) = Game::from_fen(fen) else {
        return;
    };
    painter.rect_filled(rect, CornerRadius::same(2), colors.dark);
    let px = rect.width() / 8.0 * ctx.pixels_per_point();
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    for s in 0..64u8 {
        let (f, r) = file_rank(s);
        let r_ = sq_rect(rect, s, o);
        if (f + r) % 2 == 1 {
            painter.rect_filled(r_, corner_for(rect, r_), colors.light);
        }
        if let Some((pc, kind)) = game.piece_at(0, s) {
            let tex = pieces.texture(&ctx, pc, kind, px);
            painter.image(tex, r_, uv, Color32::WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_mapping_roundtrip() {
        let b = Rect::from_min_size(pos2(10.0, 20.0), Vec2::splat(400.0));
        for o in [Color::White, Color::Black] {
            for s in 0..64u8 {
                let r = sq_rect(b, s, o);
                assert_eq!(sq_at(b, r.center(), o), Some(s));
            }
        }
        // a1 is bottom-left for white, top-right for black.
        assert_eq!(sq_at(b, pos2(15.0, 415.0), Color::White), Some(0));
        assert_eq!(sq_at(b, pos2(405.0, 25.0), Color::Black), Some(0));
    }

    #[test]
    fn fit_is_square_and_pixel_aligned() {
        let r = fit_board(Rect::from_min_size(pos2(0.0, 0.0), vec2(301.0, 517.0)), 1.5);
        assert!((r.width() - r.height()).abs() < 1e-3);
        let sq_px = r.width() * 1.5 / 8.0;
        assert!((sq_px - sq_px.round()).abs() < 1e-3);
        assert!(r.width() <= 301.0);
    }
}
