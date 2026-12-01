//! The app's state between commands: the last scan, the plan being reviewed, and the scan flags. No Tauri types.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tampi_core::actions::{self, SkipReason, UndoSkipReason};
use tampi_core::keeper::KeepRule;
use tampi_core::pipeline::Extracted;
use tampi_core::plan::Plan;
use tampi_core::presets::Sensitivity;
use tampi_core::{Error, Result};

use crate::review::{Review, RowView};

#[derive(Default)]
pub struct Session {
    pub scanning: AtomicBool,
    pub cancel: Arc<AtomicBool>,
    pub pause: Arc<AtomicBool>,
    pub extracted: Mutex<Option<Arc<Extracted>>>,
    pub review: Mutex<Option<Review>>,
}

/// Resets `scanning` when dropped.
pub struct ScanGuard<'a>(&'a AtomicBool);

impl Drop for ScanGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Skip {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct ReviewData {
    pub root: String,
    pub dest: String,
    pub groups: usize,
    pub t_hash: u32,
    pub rows: Vec<RowView>,
}

#[derive(Debug, Serialize)]
pub struct ApplyResult {
    pub moved: usize,
    pub skipped: Vec<Skip>,
    pub dest: String,
    pub images_left: usize,
    pub warning: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UndoResult {
    pub restored: usize,
    pub skipped: Vec<Skip>,
}

pub fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Session {
    pub fn begin_scan(&self) -> Result<ScanGuard<'_>> {
        if self.scanning.swap(true, Ordering::SeqCst) {
            return Err(Error::Cleanup("a scan is already running".into()));
        }
        self.cancel.store(false, Ordering::SeqCst);
        self.pause.store(false, Ordering::SeqCst);
        Ok(ScanGuard(&self.scanning))
    }

    pub fn review(&self, s: Sensitivity, rule: KeepRule, dest: &Path) -> Result<ReviewData> {
        let extracted = lock(&self.extracted).clone().ok_or_else(|| Error::Cleanup("scan a folder first".into()))?;
        // The lock is not held here: a report can take seconds.
        let report = extracted.report(s.thresholds(), false, &|_| {})?;
        let review = Review::new(report, &extracted.root, dest, rule)?;
        let data = ReviewData {
            root: extracted.root.to_string_lossy().into_owned(),
            dest: dest.to_string_lossy().into_owned(),
            groups: review.groups(),
            t_hash: review.t_hash(),
            rows: review.rows(),
        };
        *lock(&self.review) = Some(review);
        Ok(data)
    }

    pub fn take_plan(&self) -> Result<Plan> {
        lock(&self.review)
            .take()
            .map(Review::into_plan)
            .ok_or_else(|| Error::Cleanup("nothing to move; the plan was already applied".into()))
    }

    pub fn apply_plan(plan: Plan, total_images: usize) -> Result<ApplyResult> {
        let out = actions::apply(&plan)?;
        let warning = out.log_path.as_deref().and_then(|log| write_plan_record(&plan, log).err());
        let skipped = out
            .skipped
            .into_iter()
            .map(|s| Skip {
                path: s.rel_path,
                reason: match s.reason {
                    SkipReason::SourceMissing => "no longer in the dataset".into(),
                    SkipReason::SizeChanged { .. } => "changed since the scan".into(),
                    SkipReason::KeeperMissing => "its kept photo is gone".into(),
                    SkipReason::RenameFailed(m) => format!("could not be moved: {m}"),
                },
            })
            .collect();
        Ok(ApplyResult {
            moved: out.moved,
            skipped,
            dest: plan.dest.to_string_lossy().into_owned(),
            images_left: total_images.saturating_sub(out.moved),
            warning,
        })
    }

    pub fn undo_dest(dest: &Path) -> Result<UndoResult> {
        let out = actions::undo(dest)?;
        let skipped = out
            .skipped
            .into_iter()
            .map(|s| Skip {
                path: s.original_path.to_string_lossy().into_owned(),
                reason: match s.reason {
                    UndoSkipReason::MovedFileMissing => "no longer in the duplicates folder".into(),
                    UndoSkipReason::AtOriginal => "already back in the dataset".into(),
                    UndoSkipReason::OriginalTaken => "another file has its name".into(),
                    UndoSkipReason::RenameFailed(m) => format!("could not be moved back: {m}"),
                },
            })
            .collect();
        Ok(UndoResult { restored: out.restored, skipped })
    }
}

/// `plan-<stamp>.json` beside `log-<stamp>.csv`; the error is the one-line warning for the UI.
fn write_plan_record(plan: &Plan, log: &Path) -> std::result::Result<(), String> {
    let stamp = log
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("log-"))
        .ok_or("the plan was not saved: unexpected log name")?;
    let path: PathBuf = log.with_file_name(format!("plan-{stamp}.json"));
    let fail = |e: &dyn std::fmt::Display| format!("the plan was not saved to {}: {e}", path.display());
    let file = std::fs::File::create_new(&path).map_err(|e| fail(&e))?;
    serde_json::to_writer_pretty(file, plan).map_err(|e| fail(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::model_path_from;
    use crate::review::test_fixture::fixture;

    /// Real files with the sizes the fixture recorded: a 900, b 100, c 50.
    fn write_files(root: &Path) {
        for (rel, n) in [("cat/a.jpg", 900), ("cat/b.jpg", 100), ("cat/c.jpg", 50)] {
            std::fs::write(root.join(rel), vec![0u8; n]).unwrap();
        }
    }

    fn session_with(review: Review) -> Session {
        let s = Session::default();
        *lock(&s.review) = Some(review);
        s
    }

    #[test]
    fn apply_moves_files_and_records_the_plan_beside_the_log() {
        let f = fixture();
        write_files(&f.root);
        let s = session_with(f.review);
        let plan = s.take_plan().unwrap();
        let r = Session::apply_plan(plan.clone(), 3).unwrap();
        assert_eq!((r.moved, r.images_left, r.warning), (1, 2, None));
        assert!(!f.root.join("cat/b.jpg").exists());
        let tampi = f.dest.join(".tampi");
        let names: Vec<String> =
            std::fs::read_dir(&tampi).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        let log = names.iter().find(|n| n.starts_with("log-") && n.ends_with(".csv")).unwrap();
        let stamp = log.strip_prefix("log-").unwrap().strip_suffix(".csv").unwrap();
        let saved: Plan =
            serde_json::from_slice(&std::fs::read(tampi.join(format!("plan-{stamp}.json"))).unwrap()).unwrap();
        assert_eq!(saved.rows, plan.rows);
    }

    #[test]
    fn second_apply_is_refused() {
        let f = fixture();
        let s = session_with(f.review);
        s.take_plan().unwrap();
        assert!(s.take_plan().unwrap_err().to_string().contains("already applied"));
    }

    #[test]
    fn apply_reports_files_changed_since_the_scan() {
        let f = fixture();
        write_files(&f.root);
        std::fs::write(f.root.join("cat/b.jpg"), vec![0u8; 7]).unwrap();
        let plan = session_with(f.review).take_plan().unwrap();
        let r = Session::apply_plan(plan, 3).unwrap();
        assert_eq!(r.moved, 0);
        assert_eq!(r.skipped, [Skip { path: "cat/b.jpg".into(), reason: "changed since the scan".into() }]);
    }

    #[test]
    fn a_second_scan_is_refused_while_one_runs() {
        let s = Session::default();
        let g = s.begin_scan().unwrap();
        assert!(s.begin_scan().is_err());
        drop(g);
        assert!(s.begin_scan().is_ok());
    }

    #[test]
    fn review_before_a_scan_is_refused() {
        let err = Session::default().review(Sensitivity::Balanced, KeepRule::Resolution, Path::new("d")).unwrap_err();
        assert!(err.to_string().contains("scan a folder first"));
    }

    #[test]
    fn model_path_prefers_the_environment() {
        assert_eq!(model_path_from(Some("x.onnx".into())), PathBuf::from("x.onnx"));
        assert!(model_path_from(None).ends_with("models/dinov3-vits16.onnx"));
    }
}
