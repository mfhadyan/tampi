//! Where the encoder model lives.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use tauri::{Manager, path::BaseDirectory};

/// The model's resource path inside the installed app.
pub const BUNDLED_MODEL: &str = "models/dinov3-vits16.onnx";

/// The env path if set, else the bundled copy if it exists, else (debug builds)
/// `models/dinov3-vits16.onnx` in the workspace; a release build reports the bundled path.
pub fn model_path_from(env: Option<OsString>, bundled: Option<PathBuf>, debug: bool) -> PathBuf {
    if let Some(p) = env {
        return PathBuf::from(p);
    }
    if let Some(b) = bundled.as_ref().filter(|b| b.is_file()) {
        return b.clone();
    }
    let workspace = || {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap_or(Path::new("."))
            .join("models")
            .join("dinov3-vits16.onnx")
    };
    if debug { workspace() } else { bundled.unwrap_or_else(workspace) }
}

pub fn model_path(app: &tauri::AppHandle) -> PathBuf {
    model_path_from(
        std::env::var_os("TAMPI_MODEL"),
        app.path().resolve(BUNDLED_MODEL, BaseDirectory::Resource).ok(),
        cfg!(debug_assertions),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("m.onnx");
        std::fs::write(&file, b"x").unwrap();
        (dir, file)
    }

    #[test]
    fn env_path_wins_even_when_missing() {
        let (_d, file) = bundled();
        assert_eq!(model_path_from(Some("/nope/m.onnx".into()), Some(file), false), PathBuf::from("/nope/m.onnx"));
    }

    #[test]
    fn bundled_file_used_without_env() {
        let (_d, file) = bundled();
        assert_eq!(model_path_from(None, Some(file.clone()), false), file);
    }

    #[test]
    fn debug_falls_back_to_workspace_when_bundle_missing() {
        let (d, _file) = bundled();
        let absent = d.path().join("absent.onnx");
        let got = model_path_from(None, Some(absent.clone()), true);
        assert!(got.ends_with("models/dinov3-vits16.onnx"));
        assert_ne!(got, absent);
    }

    #[test]
    fn release_reports_bundled_path_when_missing() {
        let (d, _file) = bundled();
        let absent = d.path().join("absent.onnx");
        assert_eq!(model_path_from(None, Some(absent.clone()), false), absent);
    }
}
