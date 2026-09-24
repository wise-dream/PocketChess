//! Writes the application icon as PNGs for packaging:
//!     cargo run -p pocket-chess --example gen_icons -- packaging/icons
fn main() {
    let dir = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "packaging/icons".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    for size in [32u32, 64, 128, 256, 512, 1024] {
        let rgba = client::pieces::app_icon_rgba(size);
        let img = image::RgbaImage::from_raw(size, size, rgba).unwrap();
        img.save(dir.join(format!("pocket-chess-{size}.png")))
            .unwrap();
    }
}
