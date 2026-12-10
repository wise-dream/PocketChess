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
    /// My colour while the opponent is to move: moves made now are queued as premoves.
    pub premove_color: Option<Color>,
    /// Queued premoves, drawn on top of the live position.
    pub premoves: &'a [UciMove],
    /// Touch screens have no right button: the primary pointer draws marks instead.
    pub draw_mode: bool,
}

/// Colour of a square mark or arrow: plain right button, or with Shift / Ctrl / Alt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkColor {
    Orange,
    Green,
    Blue,
    Red,
}

impl MarkColor {
    fn from_modifiers(m: egui::Modifiers) -> MarkColor {
        if m.shift {
            MarkColor::Green
        } else if m.ctrl || m.command {
            MarkColor::Blue
        } else if m.alt {
            MarkColor::Red
        } else {
            MarkColor::Orange
        }
    }

    fn color(self, alpha: u8) -> Color32 {
        let (r, g, b) = match self {
            MarkColor::Orange => (255, 145, 20),
            MarkColor::Green => (40, 170, 70),
            MarkColor::Blue => (40, 125, 235),
            MarkColor::Red => (230, 50, 50),
        };
        Color32::from_rgba_unmultiplied(r, g, b, alpha)
    }
}

/// A user drawing on the board (for showing ideas; not sent anywhere).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Square(Sq, MarkColor),
    Arrow(Sq, Sq, MarkColor),
}

impl Mark {
    fn same_place(&self, other: &Mark) -> bool {
        match (self, other) {
            (Mark::Square(a, _), Mark::Square(b, _)) => a == b,
            (Mark::Arrow(a, b, _), Mark::Arrow(c, d, _)) => a == c && b == d,
            _ => false,
        }
    }
}

/// Adds a mark; the same mark again removes it, another colour replaces it.
fn toggle_mark(marks: &mut Vec<Mark>, m: Mark) {
    if let Some(i) = marks.iter().position(|x| x.same_place(&m)) {
        let old = marks.remove(i);
        if old == m {
            return;
        }
    }
    marks.push(m);
}

type Position = [Option<(Color, PieceKind)>; 64];

/// Plays a premove on a position where nobody checks legality (the opponent "passes").
fn apply_virtual(pos: &mut Position, m: UciMove) {
    let Some((c, kind)) = pos[m.from as usize].take() else {
        return;
    };
    let (ff, fr) = file_rank(m.from);
    let (tf, _) = file_rank(m.to);
    if kind == PieceKind::King && ff.abs_diff(tf) == 2 {
        // Castling: move the rook too.
        let (rook_from, rook_to) = if tf > ff { (7, 5) } else { (0, 3) };
        if let Some(rook) = pos[(fr * 8 + rook_from) as usize].take() {
            pos[(fr * 8 + rook_to) as usize] = Some(rook);
        }
    }
    let promo_rank = if c == Color::White { 7 } else { 0 };
    let kind = if kind == PieceKind::Pawn && m.to / 8 == promo_rank {
        m.promotion.unwrap_or(PieceKind::Queen)
    } else {
        kind
    };
    pos[m.to as usize] = Some((c, kind));
}

/// Squares a piece could reach once the opponent has moved. Blockers are ignored (the
/// opponent's move may clear the way); whether it is really legal is checked when the
/// premove is played.
pub fn premove_targets(pos: &Position, from: Sq, color: Color) -> Vec<Sq> {
    let Some((c, kind)) = pos[from as usize] else {
        return Vec::new();
    };
    if c != color {
        return Vec::new();
    }
    let (f, r) = (
        i8::try_from(from % 8).unwrap_or(0),
        i8::try_from(from / 8).unwrap_or(0),
    );
    let mut out = Vec::new();
    let mut add = |df: i8, dr: i8| {
        let (nf, nr) = (f + df, r + dr);
        if (0..8).contains(&nf) && (0..8).contains(&nr) {
            // Squares of own pieces count too: the opponent may capture there first and
            // the premove recaptures.
            out.push((nr * 8 + nf) as Sq);
        }
    };
    let slide = |dirs: &[(i8, i8)], add: &mut dyn FnMut(i8, i8)| {
        for &(df, dr) in dirs {
            for k in 1..8 {
                add(df * k, dr * k);
            }
        }
    };
    const ROOK: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    const BISHOP: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
    match kind {
        PieceKind::Pawn => {
            let dir = if color == Color::White { 1 } else { -1 };
            let start = if color == Color::White { 1 } else { 6 };
            add(0, dir);
            if r == start {
                add(0, 2 * dir);
            }
            add(1, dir);
            add(-1, dir);
        }
        PieceKind::Knight => {
            for (df, dr) in [
                (1, 2),
                (2, 1),
                (2, -1),
                (1, -2),
                (-1, -2),
                (-2, -1),
                (-2, 1),
                (-1, 2),
            ] {
                add(df, dr);
            }
        }
        PieceKind::Bishop => slide(&BISHOP, &mut add),
        PieceKind::Rook => slide(&ROOK, &mut add),
        PieceKind::Queen => {
            slide(&ROOK, &mut add);
            slide(&BISHOP, &mut add);
        }
        PieceKind::King => {
            for (df, dr) in ROOK.iter().chain(BISHOP.iter()) {
                add(*df, *dr);
            }
            let home = if color == Color::White { 0 } else { 7 };
            if r == home && f == 4 {
                for (rook_file, df) in [(7, 2), (0, -2)] {
                    if pos[(home * 8 + rook_file) as usize] == Some((color, PieceKind::Rook)) {
                        add(df, 0);
                    }
                }
            }
        }
    }
    out
}

#[derive(Clone, Default)]
struct Mem {
    selected: Option<Sq>,
    drag_from: Option<Sq>,
    /// Last pointer position during a drag. On touch screens the pointer is gone by the
    /// frame the drag stops, so the drop square comes from here.
    drag_pos: Option<egui::Pos2>,
    promo: Option<(Sq, Sq)>,
    marks: Vec<Mark>,
    /// Ply the marks belong to: they are cleared when the position changes.
    marks_ply: usize,
    /// Square where a right-button (or draw-mode) drag started.
    draw_from: Option<Sq>,
    draw_pos: Option<egui::Pos2>,
}

pub struct BoardOutput {
    pub mv: Option<UciMove>,
    /// The move was made by dragging (no slide animation needed).
    pub dragged: bool,
    /// A premove to add to the queue.
    pub premove: Option<UciMove>,
    pub cancel_premoves: bool,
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

/// Widget id of a game's board (its selection and drawings live in egui memory under it).
pub fn board_id(game_id: &str) -> egui::Id {
    egui::Id::unique(("board", game_id))
}

/// Marks and arrows currently drawn on a board.
pub fn marks(ctx: &egui::Context, board: egui::Id) -> Vec<Mark> {
    ctx.data(|d| d.get_temp::<Mem>(board))
        .map(|m| m.marks)
        .unwrap_or_default()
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
    let premove_color = if live && movable.is_none() {
        inp.premove_color
    } else {
        None
    };
    // Who the pointer moves pieces for: me on my turn, or my premoves on the opponent's.
    let mover = movable.or(premove_color);
    if mover.is_none() {
        mem.selected = None;
        mem.drag_from = None;
    }
    if movable.is_none() {
        mem.promo = None;
    }
    if mem.marks_ply != inp.ply {
        mem.marks.clear();
        mem.marks_ply = inp.ply;
    }
    // Position shown: the real one plus queued premoves.
    let premoves: &[UciMove] = if premove_color.is_some() {
        inp.premoves
    } else {
        &[]
    };
    let mut pos: Position = std::array::from_fn(|s| inp.game.piece_at(inp.ply, s as Sq));
    for m in premoves {
        apply_virtual(&mut pos, *m);
    }
    let pos = pos;
    let o = inp.orientation;
    let sq = rect.width() / 8.0;
    let resp = ui.interact(rect, inp.id.with("area"), Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, "Chessboard"));
    let painter = ui.painter_at(rect.expand(2.0));
    let c = inp.colors;
    let mut out = BoardOutput {
        mv: None,
        dragged: false,
        premove: None,
        cancel_premoves: false,
    };

    let own_piece =
        |s: Sq| -> bool { mover.is_some_and(|m| pos[s as usize].is_some_and(|(pc, _)| pc == m)) };
    let targets_for = |s: Sq| -> Vec<Sq> {
        if movable.is_some() {
            inp.game.legal_targets(s)
        } else if let Some(c) = premove_color {
            premove_targets(&pos, s, c)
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
            if movable.is_none() {
                // Premove: promotions become a queen (no time to pick when it is played).
                let promo_rank = if premove_color == Some(Color::White) {
                    7
                } else {
                    0
                };
                let pawn = matches!(pos[from as usize], Some((_, PieceKind::Pawn)));
                out.premove = Some(UciMove {
                    from,
                    to,
                    promotion: (pawn && to / 8 == promo_rank).then_some(PieceKind::Queen),
                });
                mem.selected = None;
                return true;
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
    } else if mover.is_some() && !inp.draw_mode {
        // The square where the button went down: by the time a drag is recognised the
        // pointer may already be over the next square.
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(s) = ctx
                .input(|i| i.pointer.press_origin())
                .or(resp.interact_pointer_pos())
                .and_then(|p| sq_at(rect, p, o))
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
        if resp.drag_stopped_by(egui::PointerButton::Primary)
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
                // A click on another own piece selects it, even where a premove recapture
                // would be possible (that one is made by dragging).
                Some(sel)
                    if !(movable.is_none() && own_piece(s))
                        && try_move(&mut mem, sel, s, false, &mut out) => {}
                _ => {
                    // Clicking an empty or enemy square drops the queued premoves.
                    if selected.is_none() && !own_piece(s) && !premoves.is_empty() {
                        out.cancel_premoves = true;
                    }
                    mem.selected = if own_piece(s) { Some(s) } else { None };
                }
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            mem.selected = None;
            out.cancel_premoves = true;
        }
    }

    // ---------------------------------------------------------------- marks and arrows
    // Right button (or any touch in draw mode): click marks a square, drag draws an arrow.
    // A left click clears the drawing; a right click with premoves queued cancels them.
    if mem.promo.is_none() {
        let draw_button = if inp.draw_mode {
            egui::PointerButton::Primary
        } else {
            egui::PointerButton::Secondary
        };
        let mark_color = MarkColor::from_modifiers(ctx.input(|i| i.modifiers));
        if resp.drag_started_by(draw_button) {
            mem.draw_from = ctx
                .input(|i| i.pointer.press_origin())
                .and_then(|p| sq_at(rect, p, o));
        }
        if mem.draw_from.is_some()
            && let Some(p) = resp.interact_pointer_pos().or(ctx.pointer_latest_pos())
        {
            mem.draw_pos = Some(p);
        }
        if resp.drag_stopped_by(draw_button)
            && let Some(from) = mem.draw_from.take()
        {
            let to = ctx
                .pointer_latest_pos()
                .or(mem.draw_pos.take())
                .and_then(|p| sq_at(rect, p, o));
            match to {
                Some(to) if to != from => {
                    toggle_mark(&mut mem.marks, Mark::Arrow(from, to, mark_color))
                }
                Some(to) => toggle_mark(&mut mem.marks, Mark::Square(to, mark_color)),
                None => {}
            }
        }
        let draw_click = if inp.draw_mode {
            resp.clicked()
        } else {
            resp.secondary_clicked()
        };
        if draw_click && let Some(s) = resp.interact_pointer_pos().and_then(|p| sq_at(rect, p, o)) {
            if !inp.draw_mode && !premoves.is_empty() {
                out.cancel_premoves = true;
                mem.selected = None;
            } else {
                toggle_mark(&mut mem.marks, Mark::Square(s, mark_color));
            }
        }
        if !inp.draw_mode && (resp.clicked() || resp.drag_started_by(egui::PointerButton::Primary))
        {
            mem.marks.clear();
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
    for m in premoves {
        for s in [m.from, m.to] {
            let r_ = sq_rect(rect, s, o);
            painter.rect_filled(r_, corner_for(rect, r_), PREMOVE);
        }
    }
    if let Some(sel) = mem.selected {
        let r_ = sq_rect(rect, sel, o);
        let fill = if movable.is_none() {
            PREMOVE
        } else {
            c.selected
        };
        painter.rect_filled(r_, corner_for(rect, r_), fill);
    }
    for m in &mem.marks {
        if let Mark::Square(s, mc) = m {
            let r_ = sq_rect(rect, *s, o);
            painter.rect_filled(r_, corner_for(rect, r_), mc.color(150));
        }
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
            if pos[t as usize].is_some() {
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
        let Some((pc, kind)) = pos[s as usize] else {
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
    // ---------------------------------------------------------------- arrows (over pieces)
    for m in &mem.marks {
        if let Mark::Arrow(a, b, mc) = m {
            draw_arrow(&painter, rect, o, *a, *b, mc.color(190));
        }
    }
    if let Some(from) = mem.draw_from
        && let Some(to) = ctx.pointer_latest_pos().and_then(|p| sq_at(rect, p, o))
    {
        let preview = MarkColor::from_modifiers(ctx.input(|i| i.modifiers)).color(120);
        if to != from {
            draw_arrow(&painter, rect, o, from, to, preview);
        } else {
            let r_ = sq_rect(rect, to, o);
            painter.rect_filled(r_, corner_for(rect, r_), preview);
        }
    }

    if let Some(from) = dragging
        && let Some((pc, kind)) = pos[from as usize]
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

/// Premove squares: a dark slate tint, unlike any mark colour or the last-move highlight.
const PREMOVE: Color32 = Color32::from_rgba_premultiplied(14, 22, 66, 115);

/// Arrow between square centres; knight moves bend (long leg first).
fn draw_arrow(painter: &egui::Painter, board: Rect, o: Color, from: Sq, to: Sq, color: Color32) {
    let sq = board.width() / 8.0;
    let a = sq_rect(board, from, o).center();
    let b = sq_rect(board, to, o).center();
    let (ff, fr) = file_rank(from);
    let (tf, tr) = file_rank(to);
    let (df, dr) = (ff.abs_diff(tf), fr.abs_diff(tr));
    let knight = (df == 1 && dr == 2) || (df == 2 && dr == 1);
    let mut pts = vec![a];
    if knight {
        // Corner: travel the two-square leg first.
        let corner = if (b.x - a.x).abs() > (b.y - a.y).abs() {
            pos2(b.x, a.y)
        } else {
            pos2(a.x, b.y)
        };
        pts.push(corner);
    }
    let last = *pts.last().unwrap_or(&a);
    let dir = (b - last).normalized();
    let head_len = sq * 0.42;
    let head_w = sq * 0.48;
    let tip = b + dir * (sq * 0.1);
    let head_base = tip - dir * head_len;
    pts.push(head_base);
    painter.add(egui::Shape::line(pts, Stroke::new(sq * 0.18, color)));
    let n = vec2(-dir.y, dir.x) * (head_w / 2.0);
    painter.add(egui::Shape::convex_polygon(
        vec![tip, head_base + n, head_base - n],
        color,
        Stroke::NONE,
    ));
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

    fn start() -> Position {
        let g = Game::new();
        std::array::from_fn(|s| g.piece_at(0, s as Sq))
    }

    fn sq(name: &str) -> Sq {
        chess_core::parse_sq(name).unwrap()
    }

    #[test]
    fn premove_targets_ignore_blockers() {
        let pos = start();
        let mut t = premove_targets(&pos, sq("f1"), Color::White);
        t.sort_unstable();
        // Bishop f1: both diagonals to the edge, through its own pawns.
        let mut want: Vec<Sq> = ["e2", "d3", "c4", "b5", "a6", "g2", "h3"].map(sq).to_vec();
        want.sort_unstable();
        assert_eq!(t, want);
        // Pawn e2: one, two, and both captures.
        let mut t = premove_targets(&pos, sq("e2"), Color::White);
        t.sort_unstable();
        let mut want: Vec<Sq> = ["e3", "e4", "d3", "f3"].map(sq).to_vec();
        want.sort_unstable();
        assert_eq!(t, want);
        // Not my piece: nothing.
        assert!(premove_targets(&pos, sq("e7"), Color::White).is_empty());
        // King on its home square with both rooks: castling squares included.
        let t = premove_targets(&pos, sq("e1"), Color::White);
        assert!(t.contains(&sq("g1")) && t.contains(&sq("c1")));
    }

    #[test]
    fn virtual_position_castles_and_promotes() {
        let mut pos = [None; 64];
        pos[sq("e1") as usize] = Some((Color::White, PieceKind::King));
        pos[sq("h1") as usize] = Some((Color::White, PieceKind::Rook));
        pos[sq("b7") as usize] = Some((Color::White, PieceKind::Pawn));
        apply_virtual(&mut pos, UciMove::parse("e1g1").unwrap());
        assert_eq!(
            pos[sq("g1") as usize],
            Some((Color::White, PieceKind::King))
        );
        assert_eq!(
            pos[sq("f1") as usize],
            Some((Color::White, PieceKind::Rook))
        );
        assert_eq!(pos[sq("h1") as usize], None);
        apply_virtual(&mut pos, UciMove::parse("b7a8").unwrap());
        assert_eq!(
            pos[sq("a8") as usize],
            Some((Color::White, PieceKind::Queen))
        );
    }

    #[test]
    fn marks_toggle_and_recolor() {
        let mut m = Vec::new();
        toggle_mark(&mut m, Mark::Arrow(1, 18, MarkColor::Orange));
        toggle_mark(&mut m, Mark::Square(5, MarkColor::Green));
        assert_eq!(m.len(), 2);
        toggle_mark(&mut m, Mark::Arrow(1, 18, MarkColor::Blue));
        assert_eq!(m.len(), 2);
        assert!(m.contains(&Mark::Arrow(1, 18, MarkColor::Blue)));
        toggle_mark(&mut m, Mark::Arrow(1, 18, MarkColor::Blue));
        assert_eq!(m, vec![Mark::Square(5, MarkColor::Green)]);
    }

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
