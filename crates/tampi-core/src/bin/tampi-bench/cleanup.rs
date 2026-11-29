//! `tampi-bench plan`, `apply` and `undo`: the move-only cleanup of the duplicates in a run report.

use std::path::{Path, PathBuf};

use tampi_core::actions::{self, SkipReason, UndoSkipReason};
use tampi_core::fsutil::{default_dest, resolve};
use tampi_core::keeper::KeepRule;
use tampi_core::plan::{Plan, build_plan, summarize};
use tampi_core::report::RunReport;
use tampi_core::{Error, Result};

use crate::paths::is_inside;

/// Most paths printed per skip reason.
const MAX_LISTED: usize = 10;

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> Error {
    let path = path.to_path_buf();
    move |source| Error::Io { path, source }
}

fn absolute(path: &Path) -> Result<PathBuf> {
    std::path::absolute(path).map_err(io_err(path))
}

pub fn cmd_plan(
    report_path: PathBuf,
    out: PathBuf,
    root: Option<PathBuf>,
    to: Option<PathBuf>,
    keep: KeepRule,
) -> Result<()> {
    let bytes = std::fs::read(&report_path).map_err(io_err(&report_path))?;
    let report: RunReport = serde_json::from_slice(&bytes)
        .map_err(|e| Error::Cleanup(format!("{} is not a run report: {e}", report_path.display())))?;
    let root = absolute(&root.unwrap_or_else(|| PathBuf::from(&report.root)))?;
    if !root.is_dir() {
        return Err(Error::Cleanup(format!("dataset root {} not found; pass --root <folder>", root.display())));
    }
    let dest = match to {
        Some(to) => absolute(&to)?,
        None => default_dest(&root)?,
    };
    // Nothing writes inside a dataset root: a mistyped --out must never replace a photo.
    if is_inside(&out, &root) {
        return Err(Error::Io {
            path: out,
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "--out is inside the dataset root; write the plan elsewhere",
            ),
        });
    }
    // The duplicates folder holds the log; keep the plan out of it. It may not exist yet, so compare resolved paths.
    if let (Some(o), Some(d)) = (resolve(&out), resolve(&dest))
        && o.starts_with(&d)
    {
        return Err(Error::Io {
            path: out,
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "--out is inside the duplicates folder; write the plan elsewhere",
            ),
        });
    }
    let plan = build_plan(&report, &report_path.to_string_lossy(), &bytes, &root, &dest, keep)?;
    let json = serde_json::to_string_pretty(&plan).expect("a plan always serializes");
    std::fs::write(&out, json + "\n").map_err(io_err(&out))?;

    print_summary(&plan);
    println!("duplicates go to {}", plan.dest.display());
    println!("plan written to {}", out.display());
    Ok(())
}

fn print_summary(plan: &Plan) {
    let rows = summarize(plan);
    let width = rows.iter().map(|r| r.class.chars().count()).max().unwrap_or(0).max("class".len()).max("total".len());
    println!("{:<width$}  {:>6}  {:>6}  {:>6}  {:>6}  {:>9}", "class", "groups", "keep", "move", "check", "move MB");
    let line = |name: &str, groups: usize, keep: usize, moves: usize, check: usize, bytes: u64| {
        println!("{name:<width$}  {groups:>6}  {keep:>6}  {moves:>6}  {check:>6}  {:>9.1}", bytes as f64 / 1e6);
    };
    for r in &rows {
        line(&r.class, r.groups, r.keep, r.moves, r.check, r.move_bytes);
    }
    let sum = |f: fn(&tampi_core::plan::ClassSummary) -> usize| rows.iter().map(f).sum::<usize>();
    let check = sum(|r| r.check);
    line("total", sum(|r| r.groups), sum(|r| r.keep), sum(|r| r.moves), check, rows.iter().map(|r| r.move_bytes).sum());
    if check > 0 {
        println!("check: {check} files stay (they only match through another image)");
    }
}

pub fn cmd_apply(plan_path: PathBuf) -> Result<()> {
    let bytes = std::fs::read(&plan_path).map_err(io_err(&plan_path))?;
    let plan: Plan = serde_json::from_slice(&bytes)
        .map_err(|e| Error::Cleanup(format!("{} is not a plan: {e}", plan_path.display())))?;
    let outcome = actions::apply(&plan)?;

    if outcome.moved == 0 {
        println!("moved 0 files");
    } else {
        println!("moved {} files to {}", outcome.moved, plan.dest.display());
    }
    let skips = outcome.skipped.iter().map(|s| {
        let (reason, detail) = match &s.reason {
            SkipReason::SourceMissing => ("the file is no longer there", String::new()),
            SkipReason::SizeChanged { expected, found } => {
                ("the file changed since the scan", format!(" (was {expected} bytes, now {found})"))
            }
            SkipReason::KeeperMissing => ("the file it duplicates is gone", String::new()),
            SkipReason::RenameFailed(msg) => ("the move failed", format!(": {msg}")),
        };
        (reason, format!("{}{detail}", s.rel_path))
    });
    print_skips(skips);
    if let Some(log) = &outcome.log_path {
        println!("log: {}", log.display());
        println!("undo: tampi-bench undo \"{}\"", plan.dest.display());
    }
    Ok(())
}

pub fn cmd_undo(dest: PathBuf) -> Result<()> {
    let outcome = actions::undo(&dest)?;

    println!("restored {} files", outcome.restored);
    let skips = outcome.skipped.iter().map(|s| {
        let (reason, detail) = match &s.reason {
            UndoSkipReason::MovedFileMissing => ("the moved file is no longer in the duplicates folder", String::new()),
            UndoSkipReason::OriginalTaken => ("another file now sits at the original path", String::new()),
            UndoSkipReason::RenameFailed(msg) => ("the move back failed", format!(": {msg}")),
        };
        (reason, format!("{}{detail}", s.original_path.display()))
    });
    print_skips(skips);
    println!("record: {}", outcome.record_path.display());
    if !outcome.finished {
        println!("some files were not restored; fix the skipped paths, then run undo again");
    }
    Ok(())
}

/// Prints skips grouped by reason, in order of first appearance: a count, then up to ten paths.
fn print_skips(skips: impl Iterator<Item = (&'static str, String)>) {
    let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
    for (reason, path) in skips {
        match groups.iter_mut().find(|(r, _)| *r == reason) {
            Some((_, paths)) => paths.push(path),
            None => groups.push((reason, vec![path])),
        }
    }
    for (reason, paths) in groups {
        println!("skipped {}: {reason}", paths.len());
        for p in paths.iter().take(MAX_LISTED) {
            println!("  {p}");
        }
        if paths.len() > MAX_LISTED {
            println!("  ... and {} more", paths.len() - MAX_LISTED);
        }
    }
}
