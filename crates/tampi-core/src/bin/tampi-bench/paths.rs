//! Path helpers shared by the `tampi-bench` commands.

use std::path::{Path, PathBuf};

/// Canonical form of `p`, which may not exist yet: its nearest existing
/// ancestor is canonicalized and the missing components are appended.
pub fn resolve(p: &Path) -> Option<PathBuf> {
    let abs = std::path::absolute(p).ok()?;
    let mut existing = abs.as_path();
    let mut missing = Vec::new();
    while !existing.exists() {
        missing.push(existing.file_name()?);
        existing = existing.parent()?;
    }
    let mut resolved = std::fs::canonicalize(existing).ok()?;
    resolved.extend(missing.iter().rev());
    Some(resolved)
}

/// Whether `path` is `root` or lies under it.
pub fn is_inside(path: &Path, root: &Path) -> bool {
    match (resolve(path), std::fs::canonicalize(root)) {
        (Some(p), Ok(r)) => p.starts_with(r),
        _ => false,
    }
}

/// The ONNX model path: `$TAMPI_MODEL`, then `models/dinov3-vits16.onnx`.
pub fn default_model() -> PathBuf {
    std::env::var_os("TAMPI_MODEL").map(PathBuf::from).unwrap_or_else(|| Path::new("models").join("dinov3-vits16.onnx"))
}
