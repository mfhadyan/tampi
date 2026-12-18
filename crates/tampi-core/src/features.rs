//! Per-image features: PHash, sharpness, timestamp.

use std::io::Cursor;
use std::time::{SystemTime, UNIX_EPOCH};

use image::{RgbImage, imageops};
use image_hasher::{HashAlg, HasherConfig};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimestampSource {
    Exif,
    Mtime,
}

/// 64-bit perceptual hash (`image_hasher` DCT preprocessing, median, 8×8): the
/// classic PHash, keeping only coarse structure. It replaced dHash in features v2:
/// at the same accuracy on the labelled pairs it links many more shifted, cropped
/// and rotated copies (docs/benchmarks.md). Bit packing differs from imagededup's
/// PHash, so hex values from the two tools are not comparable.
pub fn phash(img: &RgbImage) -> u64 {
    let hasher = HasherConfig::new().hash_alg(HashAlg::Median).preproc_dct().hash_size(8, 8).to_hasher();
    let hash = hasher.hash_image(img);
    let bytes: [u8; 8] = hash.as_bytes().try_into().expect("an 8x8 hash is 8 bytes");
    u64::from_be_bytes(bytes)
}

pub fn hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// Population variance of the 4-neighbour Laplacian of the grayscale image,
/// over interior pixels. Images under 3 px on either side return 0.
pub fn sharpness(img: &RgbImage) -> f32 {
    let gray = imageops::grayscale(img);
    let (w, h) = gray.dimensions();
    if w < 3 || h < 3 {
        return 0.0;
    }
    let at = |x: u32, y: u32| gray.get_pixel(x, y).0[0] as f64;
    let (mut sum, mut sum_sq, mut n) = (0.0f64, 0.0f64, 0.0f64);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let lap = at(x, y - 1) + at(x, y + 1) + at(x - 1, y) + at(x + 1, y) - 4.0 * at(x, y);
            sum += lap;
            sum_sq += lap * lap;
            n += 1.0;
        }
    }
    let mean = sum / n;
    (sum_sq / n - mean * mean).max(0.0) as f32
}

/// EXIF `DateTimeOriginal` as unix seconds, reading the wall-clock value as UTC.
pub fn exif_timestamp(bytes: &[u8]) -> Option<i64> {
    let exif = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)).ok()?;
    let field = exif.get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)?;
    let exif::Value::Ascii(ref parts) = field.value else {
        return None;
    };
    let dt = exif::DateTime::from_ascii(parts.first()?).ok()?;
    let date = chrono::NaiveDate::from_ymd_opt(dt.year as i32, dt.month as u32, dt.day as u32)?;
    let time = date.and_hms_opt(dt.hour as u32, dt.minute as u32, dt.second as u32)?;
    Some(time.and_utc().timestamp())
}

/// EXIF `DateTimeOriginal` if present, otherwise the file's mtime.
pub fn timestamp(bytes: &[u8], mtime: SystemTime) -> (i64, TimestampSource) {
    if let Some(t) = exif_timestamp(bytes) {
        return (t, TimestampSource::Exif);
    }
    let secs = match mtime.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    };
    (secs, TimestampSource::Mtime)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decode::load_rgb, test_util::*};
    use image::Rgb;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn phash_identical_is_zero() {
        let a = scene(256, 256);
        assert_eq!(hamming(phash(&a), phash(&a.clone())), 0);
    }

    #[test]
    fn phash_survives_jpeg_reencode() {
        let a = scene(256, 256);
        let b = load_rgb(&jpeg_bytes(&a, 70)).unwrap();
        assert!(hamming(phash(&a), phash(&b)) <= 4);
    }

    #[test]
    fn phash_detects_mirror() {
        let a = scene(256, 256);
        assert!(hamming(phash(&a), phash(&image::imageops::flip_horizontal(&a))) >= 20);
    }

    #[test]
    fn hamming_counts_bits() {
        assert_eq!(hamming(0, 0xF), 4);
        assert_eq!(hamming(u64::MAX, 0), 64);
    }

    #[test]
    fn sharpness_flat_is_zero_and_blur_lowers_it() {
        assert_eq!(sharpness(&RgbImage::from_pixel(64, 64, Rgb([128, 128, 128]))), 0.0);
        let c = checker(128, 128, 8);
        assert!(sharpness(&c) > 2.0 * sharpness(&image::imageops::blur(&c, 2.0)));
    }

    #[test]
    fn exif_datetime_original_is_read() {
        assert_eq!(exif_timestamp(&edge("exif_datetime.jpg")), Some(1_710_491_400));
        assert_eq!(exif_timestamp(&edge("gray.jpg")), None);
    }

    #[test]
    fn timestamp_falls_back_to_mtime() {
        let mtime = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        assert_eq!(timestamp(&edge("gray.jpg"), mtime), (1_700_000_000, TimestampSource::Mtime));
        assert_eq!(timestamp(&edge("exif_datetime.jpg"), mtime), (1_710_491_400, TimestampSource::Exif));
    }
}
