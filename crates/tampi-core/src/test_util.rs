//! Test-only image builders and fixture loader.
#![allow(dead_code)] // helpers are shared by tests in several modules

use std::path::{Path, PathBuf};

use image::{ImageEncoder, Rgb, RgbImage};

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// Bytes of `<workspace>/fixtures/edge/<name>`.
pub fn edge(name: &str) -> Vec<u8> {
    let p = workspace().join("fixtures").join("edge").join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("missing fixture {}: {e}", p.display()))
}

/// A gradient with a dark rectangle in the upper-left quadrant. Pinned: many
/// tests depend on these exact pixels.
pub fn scene(w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| {
        if x >= w / 4 && x < w / 2 && y >= h / 4 && y < h / 2 {
            Rgb([20, 20, 20])
        } else {
            Rgb([(x * 255 / w) as u8, (y * 255 / h) as u8, 128])
        }
    })
}

/// Black/white squares of `cell` px; the top-left square is white.
pub fn checker(w: u32, h: u32, cell: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| {
        if ((x / cell) + (y / cell)).is_multiple_of(2) {
            Rgb([255, 255, 255])
        } else {
            Rgb([0, 0, 0])
        }
    })
}

pub fn png_bytes(img: &RgbImage) -> Vec<u8> {
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgb8)
        .unwrap();
    out
}

pub fn jpeg_bytes(img: &RgbImage, quality: u8) -> Vec<u8> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgb8)
        .unwrap();
    out
}

/// Write `img` as PNG at `root/rel`, creating parent directories.
pub fn write_png(root: &Path, rel: &str, img: &RgbImage) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, png_bytes(img)).unwrap();
}
