//! Generates `assets/icon-256.png` and `assets/icon.ico` from the LUNAR UAV white SVG icon.
//!
//! Run manually with: `cargo run -p lunar-gcs --example gen_icons`

use std::error::Error;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use resvg::tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, SpreadMode,
    Transform,
};
use resvg::usvg::{Options, Tree};

const SIZES: &[u32] = &[16, 24, 32, 48, 64, 128, 256];

fn rounded_square_path(size: f32, radius: f32) -> Option<resvg::tiny_skia::Path> {
    let r = radius.min(size * 0.5);
    // Cubic Bezier approximation constant for a 90-degree circular arc.
    let k = r * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(r, 0.0);
    pb.line_to(size - r, 0.0);
    pb.cubic_to(size - r + k, 0.0, size, r - k, size, r);
    pb.line_to(size, size - r);
    pb.cubic_to(size, size - r + k, size - r + k, size, size - r, size);
    pb.line_to(r, size);
    pb.cubic_to(r - k, size, 0.0, size - r + k, 0.0, size - r);
    pb.line_to(0.0, r);
    pb.cubic_to(0.0, r - k, r - k, 0.0, r, 0.0);
    pb.close();
    pb.finish()
}

fn render_tile(tree: &Tree, size: u32) -> Result<Pixmap, Box<dyn Error>> {
    let mut pixmap = Pixmap::new(size, size).ok_or("Failed to allocate pixmap")?;
    let s = size as f32;
    let radius = s * 0.22;
    let tile_path = rounded_square_path(s, radius).ok_or("Failed to build tile path")?;

    let top_color = Color::from_rgba8(0x1A, 0x22, 0x36, 0xFF);
    let bottom_color = Color::from_rgba8(0x0B, 0x0F, 0x1A, 0xFF);
    let shader = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(0.0, s),
        vec![
            GradientStop::new(0.0, top_color),
            GradientStop::new(1.0, bottom_color),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .ok_or("Failed to create gradient shader")?;

    let paint = Paint {
        shader,
        anti_alias: true,
        ..Paint::default()
    };
    pixmap.fill_path(
        &tile_path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );

    let target = s * 0.68;
    let svg_size = tree.size();
    let scale = (target / svg_size.width()).min(target / svg_size.height());
    let draw_w = svg_size.width() * scale;
    let draw_h = svg_size.height() * scale;
    let tx = (s - draw_w) * 0.5;
    let ty = (s - draw_h) * 0.5;
    let transform = Transform::from_scale(scale, scale).post_translate(tx, ty);

    resvg::render(tree, transform, &mut pixmap.as_mut());
    Ok(pixmap)
}

fn premultiplied_to_straight_rgba(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let (chunks, _) = data.as_chunks::<4>();
    for &[r, g, b, a] in chunks {
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            out.extend_from_slice(&[r, g, b, 255]);
        } else {
            let a16 = u16::from(a);
            let unpremul = |c: u8| -> u8 { ((u16::from(c) * 255 + a16 / 2) / a16).min(255) as u8 };
            out.extend_from_slice(&[unpremul(r), unpremul(g), unpremul(b), a]);
        }
    }
    out
}

fn main() -> Result<(), Box<dyn Error>> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let svg_path = manifest_dir.join("assets/brand/lunar-uav-ikon-beyaz.svg");
    let svg_bytes = std::fs::read(&svg_path)?;
    let tree = Tree::from_data(&svg_bytes, &Options::default())?;

    let mut icon_dir = ico::IconDir::new(ico::ResourceType::Icon);
    for &size in SIZES {
        let pixmap = render_tile(&tree, size)?;
        if size == 256 {
            let png_path = manifest_dir.join("assets/icon-256.png");
            pixmap.save_png(&png_path)?;
        }
        let rgba = premultiplied_to_straight_rgba(pixmap.data());
        let icon_img = ico::IconImage::from_rgba_data(size, size, rgba);
        let entry = ico::IconDirEntry::encode(&icon_img)?;
        icon_dir.add_entry(entry);
    }

    let ico_path = manifest_dir.join("assets/icon.ico");
    let writer = BufWriter::new(File::create(ico_path)?);
    icon_dir.write(writer)?;
    Ok(())
}
