//! ≤512 px copy → 224×224 CHW tensor, ImageNet-normalized.

use image::RgbImage;
use image::imageops::{self, FilterType};

pub const INPUT_SIZE: u32 = 224;
pub const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
pub const STD: [f32; 3] = [0.229, 0.224, 0.225];
pub const TENSOR_LEN: usize = 3 * 224 * 224;

/// Squash (no crop) to 224×224 with a Triangle filter, then lay out as CHW
/// with the R plane first, each value `(v / 255 - MEAN[c]) / STD[c]`.
pub fn to_input_tensor(small: &RgbImage) -> Vec<f32> {
    let resized = imageops::resize(small, INPUT_SIZE, INPUT_SIZE, FilterType::Triangle);
    let plane = (INPUT_SIZE * INPUT_SIZE) as usize;
    let mut out = vec![0.0f32; TENSOR_LEN];
    for (i, p) in resized.pixels().enumerate() {
        for c in 0..3 {
            out[c * plane + i] = (p.0[c] as f32 / 255.0 - MEAN[c]) / STD[c];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn tensor_is_chw_rgb_imagenet_normalized() {
        let t = to_input_tensor(&RgbImage::from_pixel(300, 200, Rgb([255, 0, 128])));
        let plane = 224 * 224;
        assert_eq!(t.len(), TENSOR_LEN);
        assert!((t[0] - 2.248_908).abs() < 1e-4); // (1.0 - 0.485) / 0.229
        assert!((t[plane] + 2.035_714).abs() < 1e-4); // (0.0 - 0.456) / 0.224
        assert!((t[3 * plane - 1] - 0.426_492).abs() < 1e-4); // (128/255 - 0.406) / 0.225
    }

    #[test]
    fn tensor_is_row_major_and_squashed() {
        let img = RgbImage::from_fn(448, 224, |x, _| if x < 224 { Rgb([0; 3]) } else { Rgb([255; 3]) });
        let t = to_input_tensor(&img);
        assert!(t[200] > 2.0); // R plane, y=0, x=200 → white
        assert!(t[100 * 224 + 20] < -2.0); // y=100, x=20 → black
    }
}
