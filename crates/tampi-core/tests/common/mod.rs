//! Helpers shared by the integration tests.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use image::{Rgb, RgbImage};

/// The repository root (`CARGO_MANIFEST_DIR/../..`).
pub fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// `$TAMPI_MODEL`, else `<workspace>/models/dinov3-vits16.onnx`, if it exists.
/// When it is missing: panics if `TAMPI_REQUIRE_MODEL=1`, otherwise prints
/// `SKIP` and returns `None`.
pub fn model_path() -> Option<PathBuf> {
    let p = std::env::var_os("TAMPI_MODEL")
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace().join("models").join("dinov3-vits16.onnx"));
    if p.is_file() {
        return Some(p);
    }
    if std::env::var("TAMPI_REQUIRE_MODEL").is_ok_and(|v| v == "1") {
        panic!("TAMPI_REQUIRE_MODEL=1 but the model is missing: {}", p.display());
    }
    eprintln!("SKIP: model not found at {}; run scripts/export_onnx.py", p.display());
    None
}

/// Same pixels as `test_util::scene(320, 240)`, optionally mirrored, as PNG.
pub fn write_scene_png(path: &Path, mirrored: bool) {
    let (w, h) = (320u32, 240u32);
    let img = RgbImage::from_fn(w, h, |x, y| {
        let x = if mirrored { w - 1 - x } else { x };
        if x >= w / 4 && x < w / 2 && y >= h / 4 && y < h / 2 {
            Rgb([20, 20, 20])
        } else {
            Rgb([(x * 255 / w) as u8, (y * 255 / h) as u8, 128])
        }
    });
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    img.save_with_format(path, image::ImageFormat::Png).unwrap();
}
