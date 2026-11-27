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
/// [`SMALL_MAX_SIDE`] (no upscaling).
pub fn decode_bytes(bytes: &[u8]) -> Result<Decoded> {
    let rgb = load_rgb(bytes)?;
    let (width, height) = rgb.dimensions();
    let (w, h) = fit_within(width, height, SMALL_MAX_SIDE);
    let small = if (w, h) == (width, height) { rgb } else { imageops::resize(&rgb, w, h, FilterType::Triangle) };
    Ok(Decoded { width, height, small })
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

    #[test]
    fn reads_unicode_path() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("daun_é_叶.jpg");
        std::fs::write(&p, edge("gray.jpg")).unwrap();
        assert!(decode_bytes(&read_file(&p).unwrap()).is_ok());
    }
}
