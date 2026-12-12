//! DINOv3 ViT-S/16 CLS encoder on ONNX Runtime (CPU).

use std::path::Path;
use std::sync::OnceLock;

use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;

use crate::encoder::{EMBED_DIM, Embedding, Encoder, l2_normalize};
use crate::preprocess::{INPUT_SIZE, TENSOR_LEN};
use crate::{Error, Result};

/// The model id the export script writes and the M4 cache keys on.
pub const MODEL_ID: &str = "dinov3-vits16-cls-160-v1";
/// Custom ONNX metadata key holding the model id.
pub const MODEL_ID_KEY: &str = "tampi_model_id";
pub const INPUT_NAME: &str = "pixel_values";
pub const OUTPUT_NAME: &str = "cls";

fn model_err(e: impl std::fmt::Display) -> Error {
    Error::Model(e.to_string())
}

/// ONNX Runtime allows one environment per process; every session shares it.
fn environment() -> Result<&'static Environment> {
    static ENV: OnceLock<std::result::Result<Environment, String>> = OnceLock::new();
    ENV.get_or_init(|| ort::init().with_name("tampi").build().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|e| Error::Model(format!("cannot start ONNX Runtime: {e}")))
}

/// Encodes 160×160 tensors to L2-normalized 384-d CLS embeddings.
pub struct OnnxEncoder {
    session: Session,
    model_id: String,
}

fn check_model_id(found: &str) -> Result<()> {
    if found == MODEL_ID {
        return Ok(());
    }
    Err(Error::Model(format!("model is {found}, this build needs {MODEL_ID}; re-export with scripts/export_onnx.py")))
}

impl OnnxEncoder {
    /// Load the model with `intra_threads` ONNX Runtime threads. The model must
    /// carry `tampi_model_id` metadata (written by `scripts/export_onnx.py`).
    pub fn new(model_path: &Path, intra_threads: usize) -> Result<Self> {
        if !model_path.is_file() {
            return Err(Error::Model(format!("model not found: {}; run scripts/export_onnx.py", model_path.display())));
        }
        let mut builder = Session::builder(environment()?)
            .map_err(model_err)?
            .with_intra_threads(intra_threads.max(1))
            .map_err(model_err)?;
        let session = builder.commit_from_file(model_path).map_err(model_err)?;
        let model_id = session.metadata().map_err(model_err)?.custom(MODEL_ID_KEY).ok_or_else(|| {
            Error::Model("missing tampi_model_id metadata; re-export with scripts/export_onnx.py".into())
        })?;
        check_model_id(&model_id)?;
        Ok(OnnxEncoder { session, model_id })
    }
}

impl Encoder for OnnxEncoder {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn encode_batch(&mut self, inputs: &[Vec<f32>]) -> Result<Vec<Embedding>> {
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(bad) = inputs.iter().find(|t| t.len() != TENSOR_LEN) {
            return Err(Error::Model(format!("expected {TENSOR_LEN} values per input, got {}", bad.len())));
        }
        let n = inputs.len();
        let side = INPUT_SIZE as usize;
        let data: Vec<f32> = inputs.concat();
        let input = Tensor::from_array(([n, 3, side, side], data)).map_err(model_err)?;
        let outputs = self.session.run(ort::inputs![INPUT_NAME => input]).map_err(model_err)?;
        let (shape, values) = outputs[OUTPUT_NAME].try_extract_tensor::<f32>().map_err(model_err)?;
        if **shape != [n as i64, EMBED_DIM as i64] {
            return Err(Error::Model(format!("expected output shape [{n}, {EMBED_DIM}], got {:?}", &**shape)));
        }
        let (rows, _) = values.as_chunks::<EMBED_DIM>();
        Ok(rows
            .iter()
            .map(|row| {
                let mut e: Embedding = *row;
                l2_normalize(&mut e);
                e
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_model_ids_are_rejected() {
        assert!(check_model_id(MODEL_ID).is_ok());
        let Err(Error::Model(m)) = check_model_id("dinov3-vits16-cls-v1") else { panic!("expected Error::Model") };
        assert!(m.contains("dinov3-vits16-cls-v1") && m.contains("export_onnx.py"), "{m}");
    }
}
