//! The `Encoder` trait, embedding helpers, and a model-free test encoder.

use crate::preprocess::{INPUT_SIZE, TENSOR_LEN};
use crate::{Error, Result};

pub const EMBED_DIM: usize = 384;
pub type Embedding = [f32; EMBED_DIM];

/// Turns preprocessed tensors (each [`crate::preprocess::TENSOR_LEN`] long)
/// into L2-normalized embeddings.
pub trait Encoder: Send {
    fn model_id(&self) -> &str;
    fn encode_batch(&mut self, inputs: &[Vec<f32>]) -> Result<Vec<Embedding>>;
}

/// Scale `v` to unit length; a zero vector stays zero.
pub fn l2_normalize(v: &mut [f32]) {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        v.iter_mut().for_each(|x| *x /= norm);
    }
}

/// Cosine similarity of two already-normalized embeddings (their dot product).
pub fn cosine(a: &Embedding, b: &Embedding) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

const GRID_ROWS: usize = 8;
const GRID_COLS: usize = 16;

/// Model-free stand-in for tests: per-channel-centred means of an 8×16 grid
/// of cells, L2-normalized. Model id `grid-v1`.
#[derive(Debug, Clone, Copy, Default)]
pub struct GridEncoder;

impl Encoder for GridEncoder {
    fn model_id(&self) -> &str {
        "grid-v1"
    }

    fn encode_batch(&mut self, inputs: &[Vec<f32>]) -> Result<Vec<Embedding>> {
        inputs.iter().map(|t| grid_embedding(t)).collect()
    }
}

fn grid_embedding(tensor: &[f32]) -> Result<Embedding> {
    if tensor.len() != TENSOR_LEN {
        return Err(Error::Model(format!(
            "expected {TENSOR_LEN} values, got {}",
            tensor.len()
        )));
    }
    let side = INPUT_SIZE as usize;
    let (cell_h, cell_w) = (side / GRID_ROWS, side / GRID_COLS);
    let cells = GRID_ROWS * GRID_COLS;
    let mut out = [0.0f32; EMBED_DIM];
    for c in 0..3 {
        let plane = &tensor[c * side * side..(c + 1) * side * side];
        for row in 0..GRID_ROWS {
            for col in 0..GRID_COLS {
                let mut sum = 0.0f32;
                for y in row * cell_h..(row + 1) * cell_h {
                    sum += plane[y * side + col * cell_w..y * side + (col + 1) * cell_w]
                        .iter()
                        .sum::<f32>();
                }
                out[c * cells + row * GRID_COLS + col] = sum / (cell_h * cell_w) as f32;
            }
        }
        let channel = &mut out[c * cells..(c + 1) * cells];
        let mean = channel.iter().sum::<f32>() / cells as f32;
        channel.iter_mut().for_each(|v| *v -= mean);
    }
    l2_normalize(&mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preprocess::to_input_tensor;
    use crate::test_util::scene;

    #[test]
    fn l2_normalize_unit_and_zero() {
        let mut v = [3.0f32, 4.0];
        l2_normalize(&mut v);
        assert!((v[0] - 0.6).abs() < 1e-6 && (v[1] - 0.8).abs() < 1e-6);
        let mut z = [0.0f32; 4];
        l2_normalize(&mut z);
        assert_eq!(z, [0.0; 4]);
    }

    #[test]
    fn grid_encoder_is_deterministic_unit_and_discriminative() {
        let a = to_input_tensor(&scene(320, 240));
        let b = to_input_tensor(&image::imageops::flip_horizontal(&scene(320, 240)));
        let mut enc = GridEncoder;
        let out = enc.encode_batch(&[a.clone(), a, b]).unwrap();
        assert_eq!(out.len(), 3);
        assert!((cosine(&out[0], &out[0]) - 1.0).abs() < 1e-5);
        assert!(cosine(&out[0], &out[1]) > 0.9999);
        assert!(cosine(&out[0], &out[2]) < 0.9);
        assert_eq!(enc.model_id(), "grid-v1");
        assert!(enc.encode_batch(&[vec![0.0; 10]]).is_err());
    }
}
