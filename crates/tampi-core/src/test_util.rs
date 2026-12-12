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
        if ((x / cell) + (y / cell)).is_multiple_of(2) { Rgb([255, 255, 255]) } else { Rgb([0, 0, 0]) }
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

/// `jpeg` with a minimal EXIF APP1 segment (Orientation only) after the SOI.
pub fn with_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    let o = orientation.to_le_bytes();
    let app1 = [
        0xFF, 0xE1, 0x00, 0x22, b'E', b'x', b'i', b'f', 0, 0, // APP1, length 34
        b'I', b'I', 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00, // TIFF header, IFD0 at 8
        0x01, 0x00, // one entry
        0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, o[0], o[1], 0x00, 0x00, // Orientation
        0x00, 0x00, 0x00, 0x00, // no next IFD
    ];
    [&jpeg[..2], &app1[..], &jpeg[2..]].concat()
}

/// Write `img` as PNG at `root/rel`, creating parent directories.
pub fn write_png(root: &Path, rel: &str, img: &RgbImage) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, png_bytes(img)).unwrap();
}

/// An image record with the fields the cleanup rules look at; `dhash` is zero.
#[allow(clippy::too_many_arguments)]
pub fn record(
    id: usize,
    class: &str,
    rel: &str,
    w: u32,
    h: u32,
    sharpness: f32,
    timestamp: i64,
    file_size: u64,
) -> crate::report::ImageRecord {
    crate::report::ImageRecord {
        id,
        class: class.into(),
        rel_path: rel.into(),
        width: w,
        height: h,
        file_size,
        sharpness,
        timestamp,
        timestamp_source: crate::features::TimestampSource::Mtime,
        dhash: crate::report::dhash_hex(0),
    }
}

/// A run report over `images` and `groups` at the Balanced thresholds, same-class only.
pub fn test_report(
    root: &Path,
    images: Vec<crate::report::ImageRecord>,
    groups: Vec<crate::report::Group>,
) -> crate::report::RunReport {
    crate::report::RunReport {
        report_version: crate::report::REPORT_VERSION,
        tampi_version: "0.1.0".into(),
        model_id: "grid-v1".into(),
        root: root.to_string_lossy().into_owned(),
        settings: crate::report::RunSettings {
            thresholds: crate::presets::BALANCED,
            cross_class: false,
            mode: crate::pipeline::Mode::Background,
            classes: Vec::new(),
        },
        classes: Vec::new(),
        images,
        groups,
        skipped: Vec::new(),
        timings_ms: crate::report::Timings::default(),
    }
}
