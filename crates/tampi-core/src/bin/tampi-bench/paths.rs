//! Path helpers shared by the `tampi-bench` commands.

use std::path::{Path, PathBuf};

pub use tampi_core::fsutil::is_inside;

/// The ONNX model path: `$TAMPI_MODEL`, then `models/dinov3-vits16.onnx`.
pub fn default_model() -> PathBuf {
    std::env::var_os("TAMPI_MODEL").map(PathBuf::from).unwrap_or_else(|| Path::new("models").join("dinov3-vits16.onnx"))
}
