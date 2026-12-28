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
use tampi_core::scan::{self, SkippedFile};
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
    /// Images the scan could not read, so nothing was compared with them.
    pub unreadable: Vec<Skip>,
}

#[derive(Debug, Serialize)]
pub struct ApplyResult {
    pub moved: usize,
    pub skipped: Vec<Skip>,
    pub dest: String,
    pub images_left: usize,
    pub warning: Option<String>,
    /// Why the run stopped early; `moved` then counts the files moved before that.
    pub error: Option<String>,
    /// Whether this run moved files that Undo can put back. An earlier run's files do not count.
    pub can_undo: bool,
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
            unreadable: unreadable(&extracted.skipped),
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
        // Undo takes the newest open log, which is this run's only if it was not there before.
        let before = actions::latest_log(&plan.dest)?;
        let applied = actions::apply(&plan);
        let batch =
            actions::last_batch(&plan.dest).ok().flatten().filter(|b| b.files > 0 && before.as_ref() != Some(&b.log));
        let can_undo = batch.is_some();
        let dest = plan.dest.to_string_lossy().into_owned();
        let out = match applied {
            Ok(out) => out,
            Err(e) => {
                let moved = batch.map_or(0, |b| b.files);
                return Ok(ApplyResult {
                    moved,
                    skipped: Vec::new(),
                    dest,
                    images_left: total_images.saturating_sub(moved),
                    warning: None,
                    error: Some(match e {
                        Error::Interrupted { cause, .. } => cause,
                        e => e.to_string(),
                    }),
                    can_undo,
                });
            }
        };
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
            dest,
            images_left: total_images.saturating_sub(out.moved),
            warning,
            error: None,
            can_undo,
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

/// The scanned files that look like images but could not be read. Other skips (labels, symlinks) are not listed.
fn unreadable(skipped: &[SkippedFile]) -> Vec<Skip> {
    let reason = |s: &SkippedFile| match &s.reason {
        scan::SkipReason::Unreadable(m) => Some(format!("could not be opened: {m}")),
        scan::SkipReason::DecodeFailed(m) => Some(format!("not a usable image: {m}")),
        _ => None,
    };
    skipped.iter().filter_map(|s| Some(Skip { path: s.rel_path.clone(), reason: reason(s)? })).collect()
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
    fn a_run_that_moves_nothing_does_not_offer_to_undo_the_run_before_it() {
        let f = fixture();
        write_files(&f.root);
        let plan = session_with(f.review).take_plan().unwrap();
        let first = Session::apply_plan(plan.clone(), 3).unwrap();
        assert_eq!((first.moved, first.can_undo), (1, true));
        let second = Session::apply_plan(plan, 2).unwrap(); // b is already gone
        assert_eq!((second.moved, second.can_undo), (0, false));
        // The first run is still there to undo, from Setup.
        assert_eq!(actions::last_batch(&f.dest).unwrap().unwrap().files, 1);
    }

    #[test]
    fn a_failed_run_says_what_it_moved_and_whether_undo_can_help() {
        let f = fixture();
        write_files(&f.root);
        std::fs::create_dir_all(&f.dest).unwrap();
        std::fs::write(f.dest.join("cat"), b"a file where the class folder should be").unwrap();
        let r = Session::apply_plan(session_with(f.review).take_plan().unwrap(), 3).unwrap();
        assert!(r.error.is_some());
        assert_eq!((r.moved, r.images_left, r.can_undo), (0, 3, false));
    }

    #[test]
    fn a_run_that_fails_part_way_can_be_undone() {
        let f = fixture();
        write_files(&f.root);
        std::fs::create_dir_all(f.root.join("dog")).unwrap();
        std::fs::write(f.root.join("dog/d.jpg"), vec![0u8; 10]).unwrap();
        std::fs::create_dir_all(&f.dest).unwrap();
        std::fs::write(f.dest.join("dog"), b"a file where the class folder should be").unwrap();
        let mut plan = session_with(f.review).take_plan().unwrap();
        let mut dog = plan.rows.iter().find(|r| r.rel_path == "cat/b.jpg").unwrap().clone();
        (dog.rel_path, dog.file_size) = ("dog/d.jpg".into(), 10);
        plan.rows.push(dog);
        let r = Session::apply_plan(plan, 4).unwrap();
        // Done shows the count and has its own Undo, so the command-line advice does not belong here.
        let error = r.error.unwrap();
        assert!(!error.contains("tampi-bench") && !error.contains("were moved"), "{error}");
        assert_eq!((r.moved, r.images_left, r.can_undo), (1, 3, true));
        assert_eq!(Session::undo_dest(&f.dest).unwrap().restored, 1);
        assert!(f.root.join("cat/b.jpg").exists());
    }

    #[test]
    fn unreadable_lists_broken_images_and_not_other_files() {
        let skip = |rel: &str, reason| SkippedFile { rel_path: rel.into(), reason };
        let list = unreadable(&[
            skip("cat/bad.jpg", scan::SkipReason::DecodeFailed("truncated".into())),
            skip("cat/labels.txt", scan::SkipReason::UnsupportedExtension),
            skip("cat/link.jpg", scan::SkipReason::Symlink),
            skip("cat/locked.jpg", scan::SkipReason::Unreadable("denied".into())),
        ]);
        let paths: Vec<_> = list.iter().map(|s| s.path.as_str()).collect();
        assert_eq!(paths, ["cat/bad.jpg", "cat/locked.jpg"]);
        assert!(list[0].reason.contains("truncated") && list[1].reason.contains("denied"));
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
}
