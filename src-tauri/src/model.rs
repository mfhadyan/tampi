//! Where the encoder model lives.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The env path if set, else `models/dinov3-vits16.onnx` in the workspace.
// shortcut: development builds read the model from the workspace; M5 bundles it.
pub fn model_path_from(env: Option<OsString>) -> PathBuf {
    match env {
        Some(p) => PathBuf::from(p),
        None => Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap_or(Path::new("."))
            .join("models")
            .join("dinov3-vits16.onnx"),
    }
}

pub fn model_path() -> PathBuf {
    model_path_from(std::env::var_os("TAMPI_MODEL"))
}
