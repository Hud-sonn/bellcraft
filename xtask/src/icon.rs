//! The app icon: renders the stable icon set from `assets/app-icon/bellcraft-master.png`, the
//! full-bleed 1024 px portrait crop (see `assets/app-icon/README.md`). Writes bellcraft-<size>.png
//! on the macOS grid, the hicolor theme, bellcraft.ico and the self-contained SVG wrappers. The
//! outputs are committed, so building and packaging never need to regenerate them.

use base64::Engine as _;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use std::error::Error;
use std::io::Cursor;
use std::path::Path;

const MASTER_SIZE: u32 = 1024;
const TILE_UNITS: f32 = 512.0;
const CORNER_RADIUS: f32 = 112.0;
const MAC_SIZE: u32 = 1024;
const MAC_TILE: u32 = 824;
const PNG_SIZES: [u32; 8] = [16, 32, 48, 64, 128, 256, 512, 1024];
const ICO_SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

fn resize(image: &RgbaImage, size: u32) -> RgbaImage {
    if image.width() == size && image.height() == size {
        image.clone()
    } else {
        image::imageops::resize(image, size, size, FilterType::Lanczos3)
    }
}

fn rounded_coverage(x: u32, y: u32) -> f32 {
    let unit = TILE_UNITS / MASTER_SIZE as f32;
    let half = TILE_UNITS / 2.0;
    let straight = half - CORNER_RADIUS;
    let px = (x as f32 + 0.5) * unit - half;
    let py = (y as f32 + 0.5) * unit - half;
    let qx = px.abs() - straight;
    let qy = py.abs() - straight;
    let distance = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - CORNER_RADIUS;
    (0.5 - distance / unit).clamp(0.0, 1.0)
}

fn rounded_tile(master: &RgbaImage) -> RgbaImage {
    let mut out = RgbaImage::new(MASTER_SIZE, MASTER_SIZE);
    for (x, y, pixel) in master.enumerate_pixels() {
        let [red, green, blue, alpha] = pixel.0;
        let alpha = (alpha as f32 * rounded_coverage(x, y)).round() as u8;
        out.put_pixel(x, y, Rgba([red, green, blue, alpha]));
    }
    out
}

fn mac_grid(tile: &RgbaImage, size: u32) -> RgbaImage {
    let composite = |canvas_size: u32, slot: &RgbaImage| {
        let mut out = RgbaImage::from_pixel(canvas_size, canvas_size, Rgba([0, 0, 0, 0]));
        let offset = (canvas_size - slot.width()) / 2;
        for (x, y, pixel) in slot.enumerate_pixels() {
            out.put_pixel(x + offset, y + offset, *pixel);
        }
        out
    };
    if size == MAC_SIZE {
        return composite(MAC_SIZE, &resize(tile, MAC_TILE));
    }
    let large = size * 8;
    let slot = resize(tile, (large as f64 * MAC_TILE as f64 / MAC_SIZE as f64).round() as u32);
    resize(&composite(large, &slot), size)
}

fn png_bytes(image: &RgbaImage) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut cursor = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(image.clone()).write_to(&mut cursor, ImageFormat::Png)?;
    Ok(cursor.into_inner())
}

fn save_png(image: &RgbaImage, path: &Path) -> Result<(), Box<dyn Error>> {
    DynamicImage::ImageRgba8(image.clone()).save(path)?;
    Ok(())
}

fn svg_wrapper(image: &RgbaImage) -> Result<String, Box<dyn Error>> {
    let data = base64::engine::general_purpose::STANDARD.encode(png_bytes(image)?);
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 512 512\"><image width=\"512\" height=\"512\" href=\"data:image/png;base64,{data}\" xlink:href=\"data:image/png;base64,{data}\"/></svg>\n"
    ))
}

fn inner(root: &Path) -> Result<(), Box<dyn Error>> {
    let dir = root.join("assets/app-icon");
    let master = image::open(dir.join("bellcraft-master.png"))?.to_rgba8();
    if master.dimensions() != (MASTER_SIZE, MASTER_SIZE) {
        return Err(format!("bellcraft-master.png must be {MASTER_SIZE}x{MASTER_SIZE}").into());
    }
    let tile = rounded_tile(&master);

    for size in PNG_SIZES {
        save_png(&mac_grid(&tile, size), &dir.join(format!("bellcraft-{size}.png")))?;
        if size <= 512 {
            let hicolor = dir.join(format!("hicolor/{size}x{size}/apps"));
            std::fs::create_dir_all(&hicolor)?;
            save_png(&resize(&tile, size), &hicolor.join("ai.storyteller.bellcraft.png"))?;
        }
    }

    let pngs: Vec<Vec<u8>> = ICO_SIZES.iter().map(|size| png_bytes(&resize(&tile, *size))).collect::<Result<_, _>>()?;
    let mut ico = vec![0, 0, 1, 0, pngs.len() as u8, 0];
    let mut offset = 6 + 16 * pngs.len() as u32;
    for (size, png) in ICO_SIZES.iter().zip(&pngs) {
        let dimension = if *size >= 256 { 0 } else { *size as u8 };
        ico.extend_from_slice(&[dimension, dimension, 0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for png in &pngs {
        ico.extend_from_slice(png);
    }
    std::fs::write(dir.join("bellcraft.ico"), ico)?;

    let small = resize(&tile, 512);
    std::fs::write(dir.join("bellcraft.svg"), svg_wrapper(&tile)?)?;
    std::fs::write(dir.join("bellcraft-small.svg"), svg_wrapper(&small)?)?;
    let scalable = dir.join("hicolor/scalable/apps");
    std::fs::create_dir_all(&scalable)?;
    std::fs::write(scalable.join("ai.storyteller.bellcraft.svg"), svg_wrapper(&small)?)?;
    Ok(())
}

pub fn generate(root: &Path) -> bool {
    match inner(root) {
        Ok(()) => {
            eprintln!("icon: wrote {}", root.join("assets/app-icon").display());
            true
        }
        Err(error) => {
            eprintln!("icon: {error}");
            false
        }
    }
}
