//! Bytes → oriented RGB8 → a copy that fits within 512 px.

use std::io::Cursor;
use std::panic::AssertUnwindSafe;
use std::path::Path;

use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Rgb, RgbImage};

use crate::{Error, Result};

pub const SMALL_MAX_SIDE: u32 = 512;

/// A decoded image. `width`/`height` are the full size in displayed
/// orientation; `small` fits within [`SMALL_MAX_SIDE`].
#[derive(Debug, Clone, PartialEq)]
pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub small: RgbImage,
}

/// Size that fits within `max_side` keeping the aspect ratio; never upscales.
/// The long side becomes exactly `max_side` and the short side is
/// `max(1, floor(short * max_side / long + 0.5))`.
pub fn fit_within(w: u32, h: u32, max_side: u32) -> (u32, u32) {
    if w <= max_side && h <= max_side {
        return (w, h);
    }
    let (long, short) = (w.max(h) as u64, w.min(h) as u64);
    let scaled = ((2 * short * max_side as u64 + long) / (2 * long)).max(1) as u32;
    if w >= h { (max_side, scaled) } else { (scaled, max_side) }
}

/// Decode to full-size RGB8 in displayed orientation, with alpha flattened
/// onto white. Decoder errors and decoder panics both become
/// [`Error::Decode`].
pub fn load_rgb(bytes: &[u8]) -> Result<RgbImage> {
    // The JPEG decoder fills a cut-off scan with grey instead of failing, so an
    // interrupted copy would pass as a valid photo. Require the EOI marker.
    if image::guess_format(bytes).is_ok_and(|f| f == ImageFormat::Jpeg) && !jpeg_is_complete(bytes) {
        return Err(Error::Decode("truncated JPEG: no end-of-image marker".into()));
    }
    match std::panic::catch_unwind(AssertUnwindSafe(|| load_rgb_inner(bytes))) {
        Ok(Ok(img)) => Ok(img),
        Ok(Err(image::ImageError::Limits(_))) => {
            Err(Error::Decode("too large: it needs more than 512 MB of memory".into()))
        }
        Ok(Err(e)) => Err(Error::Decode(e.to_string())),
        Err(panic) => {
            let msg = panic
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "decoder panicked".to_string());
            Err(Error::Decode(format!("decoder panicked: {msg}")))
        }
    }
}

/// Walk the JPEG marker segments from SOI and report whether an EOI marker is
/// reached before the data ends. Entropy-coded data after each SOS is skipped
/// by its byte-stuffing rules (`FF 00`, `FF D0..D7` and fill `FF`s are not
/// markers), so bytes after EOI, such as camera trailers, are never examined.
fn jpeg_is_complete(bytes: &[u8]) -> bool {
    const SOS: u8 = 0xDA;
    const EOI: u8 = 0xD9;
    let len = bytes.len();
    if len < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return false;
    }
    let mut i = 2;
    loop {
        // Expect a marker: one or more 0xFF fill bytes, then the marker code.
        if i >= len || bytes[i] != 0xFF {
            return false;
        }
        while i < len && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= len {
            return false;
        }
        let marker = bytes[i];
        i += 1;
        match marker {
            EOI => return true,
            0x01 | 0xD0..=0xD8 => continue, // standalone markers carry no length
            _ => {
                if i + 2 > len {
                    return false;
                }
                let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
                if seg_len < 2 || i + seg_len > len {
                    return false;
                }
                i += seg_len;
                if marker == SOS {
                    // Skip entropy-coded data up to the next real marker.
                    loop {
                        if i + 1 >= len {
                            return false;
                        }
                        if bytes[i] == 0xFF {
                            match bytes[i + 1] {
                                0x00 | 0xD0..=0xD7 => i += 2,
                                0xFF => i += 1,
                                _ => break,
                            }
                        } else {
                            i += 1;
                        }
                    }
                }
            }
        }
    }
}

fn load_rgb_inner(bytes: &[u8]) -> image::ImageResult<RgbImage> {
    let mut decoder = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_decoder()?;
    let orientation = decoder.orientation()?;
    // `ImageReader::decode` checks this itself; `from_decoder` does not, and a small file can claim gigabytes.
    image::Limits::default().reserve(decoder.total_bytes())?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    if !img.color().has_alpha() {
        return Ok(img.to_rgb8());
    }
    let rgba = img.to_rgba8();
    Ok(RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let a = a as u32;
        let flat = |c: u8| ((c as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
        Rgb([flat(r), flat(g), flat(b)])
    }))
}

/// [`load_rgb`] plus a Triangle-filtered copy that fits within
/// [`SMALL_MAX_SIDE`] (no upscaling). Always the full-resolution decode.
pub fn decode_full(bytes: &[u8]) -> Result<Decoded> {
    let rgb = load_rgb(bytes)?;
    let (width, height) = rgb.dimensions();
    Ok(shrink(rgb, width, height))
}

fn shrink(rgb: RgbImage, width: u32, height: u32) -> Decoded {
    let (w, h) = fit_within(rgb.width(), rgb.height(), SMALL_MAX_SIDE);
    let small = if (w, h) == rgb.dimensions() { rgb } else { imageops::resize(&rgb, w, h, FilterType::Triangle) };
    Decoded { width, height, small }
}

/// [`decode_full`], but JPEGs of 1,024 px or more are decoded at a reduced DCT
/// scale first, which skips most of the work for camera photos.
pub fn decode_bytes(bytes: &[u8]) -> Result<Decoded> {
    if image::guess_format(bytes).is_ok_and(|f| f == ImageFormat::Jpeg) {
        if !jpeg_is_complete(bytes) {
            return Err(Error::Decode("truncated JPEG: no end-of-image marker".into()));
        }
        if let Some(d) = decode_jpeg_scaled(bytes) {
            return Ok(d);
        }
    }
    decode_full(bytes)
}

/// `None` means "use the full path": small image, CMYK or 16-bit, or any
/// decoder error or panic (the full path then reports the real error).
fn decode_jpeg_scaled(bytes: &[u8]) -> Option<Decoded> {
    std::panic::catch_unwind(AssertUnwindSafe(|| {
        let mut dec = jpeg_decoder::Decoder::new(bytes);
        dec.read_info().ok()?;
        let info = dec.info()?;
        if u32::from(info.width.max(info.height)) < 2 * SMALL_MAX_SIDE {
            return None;
        }
        // A progressive JPEG buffers its full size even when scaled. 1 GB still passes a 200 MP phone photo; a
        // larger one goes to the full path, which refuses it.
        if u64::from(info.width) * u64::from(info.height) * 3 > 1 << 30 {
            return None;
        }
        let (w, h) = dec.scale(SMALL_MAX_SIDE as u16, SMALL_MAX_SIDE as u16).ok()?;
        let (w, h) = (u32::from(w), u32::from(h));
        let pixels = dec.decode().ok()?;
        let rgb = match info.pixel_format {
            jpeg_decoder::PixelFormat::RGB24 => RgbImage::from_raw(w, h, pixels)?,
            jpeg_decoder::PixelFormat::L8 => {
                RgbImage::from_raw(w, h, pixels.iter().flat_map(|&v| [v, v, v]).collect())?
            }
            _ => return None,
        };
        let orientation = exif::Reader::new()
            .read_from_container(&mut Cursor::new(bytes))
            .ok()
            .and_then(|e| e.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?.value.get_uint(0))
            .and_then(|o| u8::try_from(o).ok())
            .and_then(image::metadata::Orientation::from_exif)
            .unwrap_or(image::metadata::Orientation::NoTransforms);
        use image::metadata::Orientation::{Rotate90, Rotate90FlipH, Rotate270, Rotate270FlipH};
        let mut img = DynamicImage::ImageRgb8(rgb);
        img.apply_orientation(orientation);
        let (width, height) = (u32::from(info.width), u32::from(info.height));
        let (width, height) = if matches!(orientation, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH) {
            (height, width)
        } else {
            (width, height)
        };
        Some(shrink(img.into_rgb8(), width, height))
    }))
    .ok()
    .flatten()
}

pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|source| Error::Io { path: path.to_path_buf(), source })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::*;
    use image::Rgb;

    fn px(img: &RgbImage, x: u32, y: u32) -> [u8; 3] {
        img.get_pixel(x, y).0
    }

    #[test]
    fn fit_within_keeps_small_and_scales_large() {
        assert_eq!(fit_within(300, 200, 512), (300, 200));
        assert_eq!(fit_within(512, 100, 512), (512, 100));
        assert_eq!(fit_within(4000, 3000, 512), (512, 384));
        assert_eq!(fit_within(3000, 4000, 512), (384, 512));
        assert_eq!(fit_within(1024, 5, 512), (512, 3)); // 2.5 rounds half up
        assert_eq!(fit_within(5000, 1, 512), (512, 1)); // never 0
    }

    /// A PNG that is only a header claiming `w` x `h` RGB pixels; `crc` is that header's checksum.
    fn png_header(w: u32, h: u32, crc: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend([w.to_be_bytes(), h.to_be_bytes()].concat());
        b.extend([8, 2, 0, 0, 0]);
        b.extend(crc.to_be_bytes());
        b.extend(b"\0\0\0\x10IDAT");
        b
    }

    #[test]
    fn refuses_an_image_too_large_for_memory_before_decoding_it() {
        // 14,000 x 14,000 RGB is 588 MB. 100 megapixels (300 MB) is a real camera size and must pass the check;
        // it then fails only because this file has no pixels.
        let err = |b: &[u8]| decode_bytes(b).unwrap_err().to_string();
        let big = err(&png_header(14_000, 14_000, 0x2bb9623e));
        assert!(big.contains("too large"), "{big}");
        let photo = err(&png_header(11_600, 8_700, 0x4b6f4497));
        assert!(!photo.contains("too large"), "{photo}");
    }

    #[test]
    fn applies_exif_orientation() {
        let img = load_rgb(&edge("orient6.jpg")).unwrap();
        assert_eq!(img.dimensions(), (40, 60));
        let red = px(&img, 35, 4);
        assert!(red[0] > 200 && red[1] < 80 && red[2] < 80, "{red:?}");
        assert!(px(&img, 4, 4).iter().all(|&c| c > 220));
    }

    #[test]
    fn converts_color_modes_to_rgb8() {
        let c = px(&load_rgb(&edge("cmyk.jpg")).unwrap(), 16, 16);
        assert!(c[0] > 200 && c[1] < 60 && c[2] < 60, "cmyk {c:?}");
        let a = load_rgb(&edge("rgba.png")).unwrap();
        assert_eq!(px(&a, 4, 16), [255, 255, 255]);
        assert_eq!(px(&a, 28, 16), [0, 0, 255]);
        assert!(px(&load_rgb(&edge("gray16.png")).unwrap(), 16, 16).iter().all(|&v| (127..=129).contains(&v)));
        let p = px(&load_rgb(&edge("palette.png")).unwrap(), 16, 16);
        assert!(p[0] <= 2 && p[1] >= 253 && p[2] <= 2, "palette {p:?}");
        let g = px(&load_rgb(&edge("gray.jpg")).unwrap(), 16, 16);
        assert!(g[0] == g[1] && g[1] == g[2] && (98..=102).contains(&g[0]), "gray {g:?}");
    }

    #[test]
    fn bad_bytes_are_errors_not_panics() {
        assert!(matches!(decode_bytes(&edge("not_an_image.jpg")), Err(Error::Decode(_))));
        assert!(matches!(decode_bytes(&edge("empty.jpg")), Err(Error::Decode(_))));
        let _ = decode_bytes(&edge("truncated.jpg")); // Ok or Err, but it must return
    }

    #[test]
    fn jpeg_cut_inside_the_scan_is_an_error() {
        // An interrupted copy: headers intact, image data cut at 60 %.
        let full = jpeg_bytes(&scene(256, 256), 90);
        let cut = &full[..full.len() * 6 / 10];
        assert!(matches!(decode_bytes(cut), Err(Error::Decode(m)) if m.contains("truncated")));
    }

    #[test]
    fn jpeg_with_data_after_the_end_marker_still_decodes() {
        // Some phones append a trailer after EOI; it may even contain marker-like bytes.
        let mut bytes = jpeg_bytes(&scene(64, 64), 90);
        bytes.extend_from_slice(b"\xFF\xDA\x00\x08trailer SEFT");
        assert!(decode_bytes(&bytes).is_ok());
    }

    #[test]
    fn decode_bytes_downscales_to_512_longest_side() {
        let d = decode_bytes(&png_bytes(&RgbImage::from_pixel(2000, 1000, Rgb([10, 20, 30])))).unwrap();
        assert_eq!((d.width, d.height), (2000, 1000));
        assert_eq!(d.small.dimensions(), (512, 256));
        let s = decode_bytes(&png_bytes(&RgbImage::from_pixel(300, 200, Rgb([1, 2, 3])))).unwrap();
        assert_eq!(s.small.dimensions(), (300, 200));
    }

    fn mean_abs_diff(a: &RgbImage, b: &RgbImage) -> f64 {
        assert_eq!(a.dimensions(), b.dimensions());
        let sum: u64 = a.as_raw().iter().zip(b.as_raw()).map(|(x, y)| x.abs_diff(*y) as u64).sum();
        sum as f64 / a.as_raw().len() as f64
    }

    #[test]
    fn scaled_decode_matches_full_decode() {
        let b = jpeg_bytes(&scene(2400, 1600), 90);
        assert!(decode_jpeg_scaled(&b).is_some());
        let (a, f) = (decode_bytes(&b).unwrap(), decode_full(&b).unwrap());
        assert_eq!((a.width, a.height), (2400, 1600));
        assert_eq!(a.small.dimensions(), (512, 341));
        assert_eq!(f.small.dimensions(), (512, 341));
        assert!(mean_abs_diff(&a.small, &f.small) <= 3.0);
        assert!(crate::features::hamming(crate::features::phash(&a.small), crate::features::phash(&f.small)) <= 4);
    }

    #[test]
    fn scaled_decode_reports_full_size_and_orientation() {
        let b = with_orientation(&jpeg_bytes(&scene(2400, 1600), 90), 6);
        let (a, f) = (decode_bytes(&b).unwrap(), decode_full(&b).unwrap());
        assert_eq!((a.width, a.height), (1600, 2400));
        assert_eq!(a.small.dimensions(), (341, 512));
        assert!(mean_abs_diff(&a.small, &f.small) <= 3.0);
    }

    #[test]
    fn small_jpeg_takes_the_full_path() {
        let b = jpeg_bytes(&scene(1000, 800), 90);
        assert!(decode_jpeg_scaled(&b).is_none());
        assert_eq!(decode_bytes(&b).unwrap(), decode_full(&b).unwrap());
    }

    #[test]
    fn large_truncated_jpeg_is_still_an_error() {
        let full = jpeg_bytes(&scene(2400, 1600), 90);
        let cut = &full[..full.len() * 6 / 10];
        assert!(matches!(decode_bytes(cut), Err(Error::Decode(m)) if m.contains("truncated")));
    }

    #[test]
    fn large_cmyk_jpeg_falls_back_to_full_decode() {
        let b = edge("cmyk_large.jpg");
        assert!(decode_jpeg_scaled(&b).is_none());
        let d = decode_bytes(&b).unwrap();
        assert_eq!((d.width, d.height), (1600, 1200));
        let c = px(&d.small, d.small.width() / 2, d.small.height() / 2);
        assert!(c[0] > 200 && c[1] < 60 && c[2] < 60, "cmyk {c:?}");
    }

    #[test]
    fn large_progressive_jpeg_decodes_scaled() {
        let b = edge("progressive_large.jpg");
        assert!(decode_jpeg_scaled(&b).is_some());
        let (a, f) = (decode_bytes(&b).unwrap(), decode_full(&b).unwrap());
        assert!(mean_abs_diff(&a.small, &f.small) <= 3.0);
        let red = px(&a.small, 20, 20);
        assert!(red[0] > 200 && red[1] < 80 && red[2] < 80, "{red:?}");
        assert!(px(&a.small, 400, 300).iter().all(|&c| c > 220));
    }

    /// Measurement tool, not a check: `TAMPI_DECODE_BENCH_DIR=<folder of JPEGs>`.
    #[test]
    #[ignore]
    fn bench_scaled_vs_full() {
        let Ok(dir) = std::env::var("TAMPI_DECODE_BENCH_DIR") else { return };
        let mut paths: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg")))
            .collect();
        paths.sort();
        let files: Vec<Vec<u8>> = paths.iter().take(30).map(|p| std::fs::read(p).unwrap()).collect();
        let time = |f: fn(&[u8]) -> Result<Decoded>| {
            let t = std::time::Instant::now();
            for b in &files {
                f(b).unwrap();
            }
            t.elapsed().as_secs_f64() * 1000.0 / files.len() as f64
        };
        let (full, scaled) = (time(decode_full), time(decode_bytes));
        println!("full {full:.1} ms, scaled {scaled:.1} ms per photo, gain {:.2}x", full / scaled);
    }

    #[test]
    fn reads_unicode_path() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("daun_é_叶.jpg");
        std::fs::write(&p, edge("gray.jpg")).unwrap();
        assert!(decode_bytes(&read_file(&p).unwrap()).is_ok());
    }
}
