//! Thin `#[tauri::command]` wrappers over [`Session`]. Every error reaches the UI as one plain line.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};
use tampi_core::actions;
use tampi_core::fsutil::join_rel;
use tampi_core::keeper::KeepRule;
use tampi_core::onnx::OnnxEncoder;
use tampi_core::pipeline::{Mode, Phase, RunConfig, extract};
use tampi_core::presets::Sensitivity;
use tampi_core::{Error, Result};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::dataset::{Dataset, absolute, describe};
use crate::model::model_path;
use crate::recent::{self, Recent};
use crate::review::RowView;
use crate::session::{ApplyResult, ReviewData, Session, UndoResult, lock};

type CmdResult<T> = std::result::Result<T, String>;

fn plain<T>(r: Result<T>) -> CmdResult<T> {
    r.map_err(|e| e.to_string())
}

/// Runs `f` on a blocking thread with the session, so the window never freezes.
async fn blocking<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&Session) -> Result<T> + Send + 'static,
) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<Session>()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// Runs disk work off the main thread: a recent folder on a dead network share must not freeze the window.
async fn off_main<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[derive(Debug, Deserialize)]
pub struct ScanConfig {
    pub root: String,
    pub classes: Vec<String>,
    pub mode: Mode,
}

#[derive(Debug, Serialize)]
pub struct ScanProgress {
    pub phase: Phase,
    pub done: usize,
    pub total: usize,
    pub last: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ScanSummary {
    pub images: usize,
    pub skipped: usize,
}

#[derive(Debug, Serialize)]
pub struct ModelStatus {
    pub path: String,
    pub found: bool,
}

#[tauri::command(rename_all = "snake_case")]
pub async fn start_scan(
    app: AppHandle,
    config: ScanConfig,
    on_progress: Channel<ScanProgress>,
) -> CmdResult<ScanSummary> {
    let cache = app.path().app_local_data_dir().ok().map(|d| d.join("cache.db"));
    let model = model_path(&app);
    blocking(app, move |s| {
        let _guard = s.begin_scan()?;
        let root =
            std::path::absolute(&config.root).map_err(|source| Error::Io { path: config.root.into(), source })?;
        let mut encoder = OnnxEncoder::new(&model, config.mode.intra_threads())?;
        // The cache must never be written inside the folder being scanned.
        let cache = cache.filter(|c| !tampi_core::fsutil::is_inside(c, &root));
        let run = RunConfig {
            root: root.clone(),
            classes: Some(config.classes),
            thresholds: Sensitivity::default().thresholds(),
            cross_class: false,
            mode: config.mode,
            cache,
        };
        let report_progress = |p: tampi_core::pipeline::Progress| {
            let last = p.last.map(|rel| join_rel(&root, &rel).to_string_lossy().into_owned());
            let _ = on_progress.send(ScanProgress { phase: p.phase, done: p.done, total: p.total, last });
        };
        let extracted = extract(&run, &mut encoder, &report_progress, &s.cancel, &s.pause)?;
        let summary = ScanSummary { images: extracted.images.len(), skipped: extracted.skipped.len() };
        *lock(&s.extracted) = Some(Arc::new(extracted));
        // A new scan makes the old plan meaningless.
        *lock(&s.review) = None;
        Ok(summary)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub fn pause_scan(s: State<Session>) {
    s.pause.store(true, Ordering::SeqCst);
}

#[tauri::command(rename_all = "snake_case")]
pub fn resume_scan(s: State<Session>) {
    s.pause.store(false, Ordering::SeqCst);
}

#[tauri::command(rename_all = "snake_case")]
pub fn cancel_scan(s: State<Session>) {
    s.cancel.store(true, Ordering::SeqCst);
    // A paused scan only sees the cancel once it runs again.
    s.pause.store(false, Ordering::SeqCst);
}

#[tauri::command(rename_all = "snake_case")]
pub async fn review(app: AppHandle, sensitivity: Sensitivity, keep: KeepRule, dest: String) -> CmdResult<ReviewData> {
    blocking(app, move |s| s.review(sensitivity, keep, &PathBuf::from(dest))).await
}

#[tauri::command(rename_all = "snake_case")]
pub fn set_stays(s: State<Session>, rel_path: String, on: bool) -> CmdResult<RowView> {
    let mut guard = lock(&s.review);
    let review = guard.as_mut().ok_or("no review is open")?;
    plain(review.set_stays(&rel_path, on))
}

#[tauri::command(rename_all = "snake_case")]
pub fn swap(s: State<Session>, group_id: usize, new_keeper: String) -> CmdResult<Vec<RowView>> {
    let mut guard = lock(&s.review);
    let review = guard.as_mut().ok_or("no review is open")?;
    plain(review.swap(group_id, &new_keeper))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn apply(app: AppHandle) -> CmdResult<ApplyResult> {
    blocking(app, |s| {
        let total = lock(&s.extracted).as_ref().map_or(0, |e| e.classes.iter().map(|c| c.image_count).sum());
        Session::apply_plan(s.take_plan()?, total)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn undo(app: AppHandle, dest: String) -> CmdResult<UndoResult> {
    blocking(app, move |_| Session::undo_dest(&PathBuf::from(dest))).await
}

/// How many files Undo would put back from `dest`; 0 when there is nothing to undo.
#[tauri::command(rename_all = "snake_case")]
pub async fn last_move(dest: String) -> CmdResult<usize> {
    off_main(move || plain(actions::last_batch(&PathBuf::from(dest))).map(|b| b.map_or(0, |b| b.files))).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn model(app: AppHandle) -> CmdResult<ModelStatus> {
    off_main(move || {
        let path = model_path(&app);
        Ok(ModelStatus { found: path.is_file(), path: path.to_string_lossy().into_owned() })
    })
    .await
}

fn recent_file(app: &AppHandle) -> CmdResult<PathBuf> {
    Ok(app.path().app_config_dir().map_err(|e| e.to_string())?.join("recent.json"))
}

/// The asset scope only ever covers folders the user opened.
fn allow(app: &AppHandle, root: &str) {
    let _ = app.asset_protocol_scope().allow_directory(root, true);
}

#[tauri::command(rename_all = "snake_case")]
pub async fn open_dataset(app: AppHandle, root: String) -> CmdResult<Dataset> {
    tauri::async_runtime::spawn_blocking(move || {
        let ds = plain(describe(&PathBuf::from(root)))?;
        allow(&app, &ds.root);
        let file = recent_file(&app)?;
        let list = recent::remember(recent::load(&file), Recent::from(&ds));
        // The dataset is open either way; a recent list that cannot be saved is not worth failing for.
        let _ = recent::save(&file, &list);
        Ok(ds)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command(rename_all = "snake_case")]
pub async fn recent(app: AppHandle) -> CmdResult<Vec<Recent>> {
    off_main(move || {
        let list = recent::load(&recent_file(&app)?);
        list.iter().filter(|r| !r.missing).for_each(|r| allow(&app, &r.root));
        Ok(list)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn forget(app: AppHandle, root: String) -> CmdResult<Vec<Recent>> {
    off_main(move || {
        let file = recent_file(&app)?;
        let list = recent::forget(recent::load(&file), &root);
        recent::save(&file, &list).map_err(|e| format!("cannot save {}: {e}", file.display()))?;
        Ok(list)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn check_dest(root: String, dest: String) -> CmdResult<()> {
    off_main(move || {
        plain(
            absolute(&PathBuf::from(root))
                .and_then(|r| tampi_core::fsutil::check_destination(&r, &PathBuf::from(dest))),
        )
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn open_path(app: AppHandle, path: String) -> CmdResult<()> {
    off_main(move || {
        if !std::path::Path::new(&path).is_dir() {
            return Err(format!("{path} is not a folder"));
        }
        app.opener().open_path(&path, None::<&str>).map_err(|e| format!("cannot open {path}: {e}"))
    })
    .await
}

/// A plain file name: no separators, no drive prefix (`C:x`), no stream (`a:b`), not `..`.
#[cfg(debug_assertions)]
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name != ".."
        && std::path::Path::new(name).file_name() == Some(std::ffi::OsStr::new(name))
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// Debug builds only: the UI's evidence checks write their JSON to `<workspace>/target/ui-evidence/`.
/// The name must be a plain file name; nothing is ever deleted.
#[cfg(debug_assertions)]
#[tauri::command(rename_all = "snake_case")]
pub fn save_evidence(name: String, json: String) -> CmdResult<String> {
    if !plain_name(&name) {
        return Err(format!("{name:?} is not a plain file name"));
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("no workspace folder")?
        .join("target")
        .join("ui-evidence");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let file = dir.join(&name);
    std::fs::write(&file, json).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    Ok(file.to_string_lossy().into_owned())
}

#[cfg(all(test, debug_assertions))]
mod evidence_tests {
    use super::plain_name;

    #[test]
    fn refuses_names_that_are_paths() {
        for bad in ["", "..", "../x.json", "a/b.json", r"a\b.json", "C:x.json", "a.json:stream"] {
            assert!(!plain_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn accepts_a_plain_name() {
        assert!(plain_name("home-dark-1024x700-webview2.json"));
    }
}
