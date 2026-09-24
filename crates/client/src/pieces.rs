//! Chess piece graphics: SVG files rasterised with resvg at the exact on-screen size,
//! so pieces stay crisp at every board size and DPI.

use chess_core::{Color, PieceKind};
use egui::{ColorImage, TextureHandle, TextureOptions};
use resvg::{tiny_skia, usvg};

const SVGS: [&[u8]; 12] = [
    include_bytes!("../../../assets/pieces/cburnett/wP.svg"),
    include_bytes!("../../../assets/pieces/cburnett/wN.svg"),
    include_bytes!("../../../assets/pieces/cburnett/wB.svg"),
    include_bytes!("../../../assets/pieces/cburnett/wR.svg"),
    include_bytes!("../../../assets/pieces/cburnett/wQ.svg"),
    include_bytes!("../../../assets/pieces/cburnett/wK.svg"),
    include_bytes!("../../../assets/pieces/cburnett/bP.svg"),
    include_bytes!("../../../assets/pieces/cburnett/bN.svg"),
    include_bytes!("../../../assets/pieces/cburnett/bB.svg"),
    include_bytes!("../../../assets/pieces/cburnett/bR.svg"),
    include_bytes!("../../../assets/pieces/cburnett/bQ.svg"),
    include_bytes!("../../../assets/pieces/cburnett/bK.svg"),
];

fn index(color: Color, kind: PieceKind) -> usize {
    let k = match kind {
        PieceKind::Pawn => 0,
        PieceKind::Knight => 1,
        PieceKind::Bishop => 2,
        PieceKind::Rook => 3,
        PieceKind::Queen => 4,
        PieceKind::King => 5,
    };
    k + if color == Color::Black { 6 } else { 0 }
}

pub struct PieceSet {
    trees: Vec<usvg::Tree>,
    px: u32,
    textures: Vec<TextureHandle>,
}

impl Default for PieceSet {
    fn default() -> Self {
        Self::new()
    }
}

impl PieceSet {
    pub fn new() -> PieceSet {
        let opts = usvg::Options::default();
        let trees = SVGS
            .iter()
            .map(|d| {
                usvg::Tree::from_data(d, &opts, &usvg::Resolvers::default())
                    .expect("bundled piece SVG is valid")
            })
            .collect();
        PieceSet {
            trees,
            px: 0,
            textures: Vec::new(),
        }
    }

    /// Quantised raster size: avoids re-rendering on every pixel of a window resize.
    fn quantize(px: f32) -> u32 {
        let px = px.max(8.0).ceil() as u32;
        if px <= 48 { px } else { px.div_ceil(8) * 8 }
    }

    /// Texture for a piece rendered for a square of `px` physical pixels.
    pub fn texture(
        &mut self,
        ctx: &egui::Context,
        color: Color,
        kind: PieceKind,
        px: f32,
    ) -> egui::TextureId {
        let q = Self::quantize(px);
        if q != self.px || self.textures.is_empty() {
            self.px = q;
            self.textures = self
                .trees
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    ctx.load_texture(
                        format!("piece-{i}"),
                        render(t, q, q),
                        TextureOptions::LINEAR,
                    )
                })
                .collect();
        }
        self.textures[index(color, kind)].id()
    }
}

fn render(tree: &usvg::Tree, w: u32, h: u32) -> ColorImage {
    let mut pixmap = tiny_skia::Pixmap::new(w, h).expect("non-zero size");
    let size = tree.size();
    let tf = tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(tree, tf, &mut pixmap.as_mut());
    ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixmap.data())
}

/// Application icon: white knight on an accent-coloured rounded square.
/// Returns straight (non-premultiplied) RGBA.
pub fn app_icon_rgba(size: u32) -> Vec<u8> {
    let mut pixmap = tiny_skia::Pixmap::new(size, size).expect("icon size");
    let s = size as f32;
    let r = s * 0.22;
    let m = s * 0.04;
    let mut pb = tiny_skia::PathBuilder::new();
    let (x0, y0, x1, y1) = (m, m, s - m, s - m);
    pb.move_to(x0 + r, y0);
    pb.line_to(x1 - r, y0);
    pb.quad_to(x1, y0, x1, y0 + r);
    pb.line_to(x1, y1 - r);
    pb.quad_to(x1, y1, x1 - r, y1);
    pb.line_to(x0 + r, y1);
    pb.quad_to(x0, y1, x0, y1 - r);
    pb.line_to(x0, y0 + r);
    pb.quad_to(x0, y0, x0 + r, y0);
    pb.close();
    let path = pb.finish().expect("icon path");
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(0x2E, 0x6B, 0x5A, 0xFF);
    paint.anti_alias = true;
    pixmap.fill_path(
        &path,
        &paint,
        tiny_skia::FillRule::Winding,
        tiny_skia::Transform::identity(),
        None,
    );
    let tree = usvg::Tree::from_data(
        SVGS[1],
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )
    .expect("knight svg");
    let k = s * 0.80 / tree.size().width();
    let off = s * 0.10;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_row(k, 0.0, 0.0, k, off, off - s * 0.01),
        &mut pixmap.as_mut(),
    );
    // Un-premultiply.
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for p in pixmap.pixels() {
        let c = p.demultiply();
        out.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    out
}
