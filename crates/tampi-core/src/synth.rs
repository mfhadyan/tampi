//! Synthetic near-duplicate families for SPEC §9.1.

use std::ffi::{OsStr, OsString};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder, Rgb, RgbImage, imageops};
use imageproc::geometric_transformations::{Border, Interpolation, rotate_about_center};

use crate::decode::{load_rgb, read_file};
use crate::scan::SUPPORTED_EXTENSIONS;
use crate::{Error, Result};

/// Separates a family's stem from a variant tag in file names.
pub const FAMILY_SEP: &str = "__";

#[derive(Debug, Clone, PartialEq)]
pub enum Variant {
    Translate { dx_pct: f32 },
    Crop { pct: f32 },
    Jpeg { quality: u8 },
    Brightness { pct: f32 },
    Rotate { deg: f32 },
    ExactCopy,
}

fn signed_tag(prefix: &str, value: f32) -> String {
    let sign = if value < 0.0 { "m" } else { "p" };
    format!("{prefix}_{sign}{}", value.abs().round() as u32)
}

impl Variant {
    /// File-name tag, e.g. `translate5`, `bright_m10`, `rot_p3`, `copy`.
    pub fn tag(&self) -> String {
        match *self {
            Variant::Translate { dx_pct } => format!("translate{}", (dx_pct * 100.0).round() as u32),
            Variant::Crop { pct } => format!("crop{}", (pct * 100.0).round() as u32),
            Variant::Jpeg { quality } => format!("jpeg{quality}"),
            Variant::Brightness { pct } => signed_tag("bright", pct * 100.0),
            Variant::Rotate { deg } => signed_tag("rot", deg),
            Variant::ExactCopy => "copy".to_string(),
        }
    }
}

/// The extreme values of SPEC §9.1's ranges, in a fixed order.
pub fn standard_variants() -> Vec<Variant> {
    vec![
        Variant::Translate { dx_pct: 0.05 },
        Variant::Crop { pct: 0.08 },
        Variant::Jpeg { quality: 70 },
        Variant::Brightness { pct: 0.10 },
        Variant::Brightness { pct: -0.10 },
        Variant::Rotate { deg: 3.0 },
        Variant::Rotate { deg: -3.0 },
        Variant::ExactCopy,
    ]
}

/// Apply a pixel-space variant. `Jpeg` and `ExactCopy` return a clone; their
/// effect happens when the file is written.
pub fn apply(img: &RgbImage, v: &Variant) -> RgbImage {
    let (w, h) = img.dimensions();
    match *v {
        Variant::Translate { dx_pct } => {
            let shift = ((dx_pct * w as f32).round() as u32).min(w);
            RgbImage::from_fn(w, h, |x, y| *img.get_pixel(x.saturating_sub(shift), y))
        }
        Variant::Crop { pct } => {
            let cx = ((w as f32 * pct / 2.0).round() as u32).min(w.saturating_sub(1) / 2);
            let cy = ((h as f32 * pct / 2.0).round() as u32).min(h.saturating_sub(1) / 2);
            imageops::crop_imm(img, cx, cy, w - 2 * cx, h - 2 * cy).to_image()
        }
        Variant::Brightness { pct } => {
            let mut out = img.clone();
            for p in out.pixels_mut() {
                for c in p.0.iter_mut() {
                    *c = (*c as f32 * (1.0 + pct)).round().clamp(0.0, 255.0) as u8;
                }
            }
            out
        }
        Variant::Rotate { deg } => {
            rotate_about_center(img, deg.to_radians(), Interpolation::Bilinear, Border::Constant(Rgb([0, 0, 0])))
        }
        Variant::Jpeg { .. } | Variant::ExactCopy => img.clone(),
    }
}

fn jpeg(img: &RgbImage, quality: u8) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality)
        .write_image(img.as_raw(), img.width(), img.height(), ExtendedColorType::Rgb8)
        .map_err(|e| Error::Decode(format!("jpeg encode failed: {e}")))?;
    Ok(out)
}

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io { path: path.to_path_buf(), source }
}

fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(path).map_err(io_err(path))?;
    f.write_all(data).map_err(io_err(path))
}

/// Write `src`'s family into `out_dir`: `<stem>.<ext>` and `<stem>__copy.<ext>`
/// as byte copies, `<stem>__jpeg70.jpg` re-encoded from the decoded pixels, and
/// every other variant as JPEG q95 `<stem>__<tag>.jpg`. Never overwrites: if
/// any target exists, nothing is written and `Error::Io` is returned.
pub fn write_family(src: &Path, out_dir: &Path) -> Result<Vec<PathBuf>> {
    let bad_name = || Error::Io {
        path: src.to_path_buf(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidInput, "source needs a file stem and extension"),
    };
    let stem = src.file_stem().ok_or_else(bad_name)?;
    let ext = src.extension().ok_or_else(bad_name)?;
    let name = |suffix: &str, ext: &OsStr| {
        let mut s = OsString::from(stem);
        s.push(suffix);
        s.push(".");
        s.push(ext);
        out_dir.join(s)
    };
    let jpg = OsStr::new("jpg");
    let mut targets = vec![(name("", ext), None)];
    for v in standard_variants() {
        let suffix = format!("{FAMILY_SEP}{}", v.tag());
        let target = if v == Variant::ExactCopy { name(&suffix, ext) } else { name(&suffix, jpg) };
        targets.push((target, Some(v)));
    }
    if let Some((existing, _)) = targets.iter().find(|(p, _)| p.exists()) {
        return Err(Error::Io {
            path: existing.clone(),
            source: std::io::Error::new(std::io::ErrorKind::AlreadyExists, "refusing to overwrite"),
        });
    }

    let bytes = read_file(src)?;
    let img = load_rgb(&bytes)?;
    std::fs::create_dir_all(out_dir).map_err(io_err(out_dir))?;
    let mut written = Vec::with_capacity(targets.len());
    for (path, variant) in targets {
        match variant {
            None | Some(Variant::ExactCopy) => write_new(&path, &bytes)?,
            Some(Variant::Jpeg { quality }) => write_new(&path, &jpeg(&img, quality)?)?,
            Some(v) => write_new(&path, &jpeg(&apply(&img, &v), 95)?)?,
        }
        written.push(path);
    }
    Ok(written)
}

/// Write a family for every supported image directly in `input` (sorted by
/// name, not recursive). Returns the number of families.
pub fn synth_dir(input: &Path, output: &Path) -> Result<usize> {
    let mut sources: Vec<PathBuf> = std::fs::read_dir(input)
        .map_err(io_err(input))?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| {
            let hidden = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
            let supported = p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| SUPPORTED_EXTENSIONS.iter().any(|s| e.eq_ignore_ascii_case(s)));
            !hidden && supported
        })
        .collect();
    sources.sort();
    std::fs::create_dir_all(output).map_err(io_err(output))?;
    for src in &sources {
        write_family(src, output)?;
    }
    Ok(sources.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::*;
    use image::Rgb;

    #[test]
    fn standard_variants_are_spec_extremes() {
        let tags: Vec<String> = standard_variants().iter().map(|v| v.tag()).collect();
        assert_eq!(tags, ["translate5", "crop8", "jpeg70", "bright_p10", "bright_m10", "rot_p3", "rot_m3", "copy"]);
    }

    #[test]
    fn geometry_of_variants() {
        let img = scene(1000, 500);
        let t = apply(&img, &Variant::Translate { dx_pct: 0.05 });
        assert_eq!(t.dimensions(), (1000, 500));
        assert_eq!(t.get_pixel(50, 10), img.get_pixel(0, 10));
        assert_eq!(t.get_pixel(0, 10), img.get_pixel(0, 10));
        assert_eq!(apply(&img, &Variant::Crop { pct: 0.08 }).dimensions(), (920, 460));
        assert_eq!(apply(&img, &Variant::Rotate { deg: 3.0 }).dimensions(), (1000, 500));
    }

    #[test]
    fn brightness_scales_and_clamps() {
        let img = RgbImage::from_pixel(4, 4, Rgb([100, 200, 250]));
        assert_eq!(apply(&img, &Variant::Brightness { pct: 0.10 }).get_pixel(0, 0).0, [110, 220, 255]);
        assert_eq!(apply(&img, &Variant::Brightness { pct: -0.10 }).get_pixel(0, 0).0, [90, 180, 225]);
    }

    #[test]
    fn write_family_writes_nine_files_and_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("in/leaf.png");
        write_png(d.path(), "in/leaf.png", &scene(320, 240));
        let out = d.path().join("out");
        assert_eq!(write_family(&src, &out).unwrap().len(), 9);
        let original = std::fs::read(&src).unwrap();
        assert_eq!(std::fs::read(out.join("leaf.png")).unwrap(), original);
        assert_eq!(std::fs::read(out.join("leaf__copy.png")).unwrap(), original);
        assert!(out.join("leaf__rot_m3.jpg").exists());
        assert!(write_family(&src, &out).is_err());
    }
}
