//! Applies a cleanup plan: moves the planned files into the duplicates folder and logs each move.

use std::collections::HashSet;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::csv::{parse_record, write_record};
use crate::fsutil::{join_rel, path_key, resolve};
use crate::plan::{Action, Plan, PlanRow};
use crate::{Error, Result};

/// Column names of the cleanup log, in order.
pub const LOG_HEADER: [&str; 7] =
    ["original_path", "new_path", "method", "group_id", "keeper_path", "similarity", "rule"];

/// The folder inside the destination that holds the logs: `dest/.tampi`.
pub fn state_dir(dest: &Path) -> PathBuf {
    dest.join(".tampi")
}

/// `p` if nothing exists there (a dangling symlink counts as something), otherwise the first free
/// `stem_1.ext`, `stem_2.ext`, ... beside it.
///
/// # Errors
/// Only "not found" counts as free. Any other error checking a name is returned, because it says nothing about
/// whether the name is free.
pub fn unique_path(p: &Path) -> Result<PathBuf> {
    unique_path_except(p, &HashSet::new())
}

/// [`unique_path`] that also treats the names in `reserved` (as [`path_key`]s) as taken.
fn unique_path_except(p: &Path, reserved: &HashSet<String>) -> Result<PathBuf> {
    let taken = |q: &Path| {
        let on_disk = exists(q).map_err(|source| Error::Io { path: q.to_path_buf(), source })?;
        Ok::<_, Error>(on_disk || reserved.contains(&path_key(&q.to_string_lossy())))
    };
    if !taken(p)? {
        return Ok(p.to_path_buf());
    }
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = p.extension().map(|e| e.to_string_lossy().into_owned());
    for n in 1u64.. {
        let q = match &ext {
            Some(ext) => p.with_file_name(format!("{stem}_{n}.{ext}")),
            None => p.with_file_name(format!("{stem}_{n}")),
        };
        if !taken(&q)? {
            return Ok(q);
        }
    }
    unreachable!("an unbounded counter finds a free name")
}

/// Why a planned move was not done.
#[derive(Debug, Clone, PartialEq)]
pub enum SkipReason {
    /// The file is no longer at its planned path.
    SourceMissing,
    /// The file's size differs from the one recorded at scan time, so it was edited since.
    SizeChanged { expected: u64, found: u64 },
    /// The keeper the row points to is gone.
    KeeperMissing,
    /// The rename failed; the message is the operating system's.
    RenameFailed(String),
}

/// A row that was left in place, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Skipped {
    pub rel_path: String,
    pub reason: SkipReason,
}

/// What [`apply`] did.
#[derive(Debug)]
pub struct ApplyOutcome {
    pub moved: usize,
    pub skipped: Vec<Skipped>,
    /// The log written for this run, or `None` when no row was logged (then nothing moved).
    pub log_path: Option<PathBuf>,
}

/// The log of a run in progress; created just before the first file moves.
struct Log {
    file: File,
    path: PathBuf,
}

/// Moves every `Move` row of `plan` into `plan.dest` and logs it.
///
/// The plan is validated first. A row is skipped, not moved, when its file is missing or has a different size
/// than at scan time, or when its keeper is missing. Files are only renamed, never copied or overwritten.
///
/// Each row is written to the log and synced to disk before its file is renamed, so neither a killed process nor a
/// power cut can leave a moved file out of the log (unless the drive itself ignores the flush). That costs about
/// 4 ms a row: 2,000 small files took 9 to 11 s on a Windows laptop instead of 1 to 3 s. A row whose rename fails, or never
/// happens because of a crash, stays in the log; [`undo`] finds its file still at `original_path` and reports it as
/// `at_original`.
///
/// # Errors
/// Returns an error for an invalid plan, or when a folder, the log or a log row cannot be written. The file of a
/// row that cannot be logged has not moved.
pub fn apply(plan: &Plan) -> Result<ApplyOutcome> {
    apply_with(plan, &mut |from, to| std::fs::rename(from, to))
}

/// [`apply`] with the rename passed in, so tests can watch it or make it fail.
fn apply_with(plan: &Plan, rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>) -> Result<ApplyOutcome> {
    plan.validate()?;
    let mut outcome = ApplyOutcome { moved: 0, skipped: Vec::new(), log_path: None };
    let mut log: Option<Log> = None;
    if let Err(e) = move_rows(plan, rename, &mut outcome, &mut log) {
        let failed = outcome.skipped.iter().any(|s| matches!(s.reason, SkipReason::RenameFailed(_)));
        return Err(match &log {
            Some(log) if outcome.moved > 0 || failed => interrupted(plan, &outcome, &log.path, &e),
            _ => e,
        });
    }
    outcome.log_path = log.map(|l| l.path);
    Ok(outcome)
}

/// Logs and moves each `Move` row, counting into `outcome`, then syncs the log to disk.
fn move_rows(
    plan: &Plan,
    rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
    outcome: &mut ApplyOutcome,
    log: &mut Option<Log>,
) -> Result<()> {
    // Every target handed out in this run, failed renames included: two log rows naming one file would let undo
    // put one file back under the other's name.
    let mut used = HashSet::new();
    for row in plan.rows.iter().filter(|r| r.action == Action::Move) {
        let from = join_rel(&plan.root, &row.rel_path);
        let keeper = join_rel(&plan.root, &row.keeper);
        if let Some(reason) = check_row(row, &from, &keeper) {
            outcome.skipped.push(Skipped { rel_path: row.rel_path.clone(), reason });
            continue;
        }
        let target = join_rel(&plan.dest, &row.rel_path);
        if let Some(parent) = target.parent() {
            create_dir(parent)?;
        }
        // Computed right before the rename: a rename silently replaces an existing target.
        let to = unique_path_except(&target, &used)?;
        used.insert(path_key(&to.to_string_lossy()));
        // Write-ahead: the row is on disk before the file moves.
        log_move(plan, row, &from, &to, &keeper, log)?;
        if let Err(e) = rename(&from, &to) {
            let reason = SkipReason::RenameFailed(e.to_string());
            outcome.skipped.push(Skipped { rel_path: row.rel_path.clone(), reason });
            continue;
        }
        outcome.moved += 1;
    }
    if let Some(log) = log {
        log.file.sync_all().map_err(|source| Error::Io { path: log.path.clone(), source })?;
    }
    Ok(())
}

/// The error for a run that stopped after logging moves: what went wrong, each move that failed before it (its
/// skip is never printed otherwise), and, if files moved, how many and how to put them back.
fn interrupted(plan: &Plan, outcome: &ApplyOutcome, log: &Path, e: &Error) -> Error {
    let mut msg = e.to_string();
    for s in &outcome.skipped {
        if let SkipReason::RenameFailed(why) = &s.reason {
            msg += &format!("; before this error, the move of {} failed and it stayed in place: {why}", s.rel_path);
        }
    }
    if outcome.moved > 0 {
        return Error::Interrupted {
            cause: msg,
            moved: outcome.moved,
            log: log.to_path_buf(),
            // Rebuilt from its components, which drops a trailing separator.
            dest: plan.dest.components().collect(),
        };
    }
    Error::Cleanup(msg)
}

/// The reason `row` cannot move now, if any.
fn check_row(row: &PlanRow, from: &Path, keeper: &Path) -> Option<SkipReason> {
    let Ok(meta) = std::fs::symlink_metadata(from) else {
        return Some(SkipReason::SourceMissing);
    };
    if meta.len() != row.file_size {
        return Some(SkipReason::SizeChanged { expected: row.file_size, found: meta.len() });
    }
    if std::fs::symlink_metadata(keeper).is_err() {
        return Some(SkipReason::KeeperMissing);
    }
    None
}

fn create_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|source| Error::Io { path: dir.to_path_buf(), source })
}

/// Appends the row for one move that is about to happen, creating the log (with its header) on the first call.
fn log_move(plan: &Plan, row: &PlanRow, from: &Path, to: &Path, keeper: &Path, log: &mut Option<Log>) -> Result<()> {
    if log.is_none() {
        let dir = state_dir(&plan.dest);
        create_dir(&dir)?;
        let path = unique_path(&dir.join(format!("log-{}.csv", timestamp_now())))?;
        let mut file = File::create_new(&path).map_err(|source| Error::Io { path: path.clone(), source })?;
        write_line(&mut file, &path, &write_record(&LOG_HEADER))?;
        *log = Some(Log { file, path });
    }
    let Some(log) = log else { unreachable!("the log was just created") };
    let group = row.group_id.to_string();
    let similarity = row.cosine.map(|c| format!("{c:.4}")).unwrap_or_default();
    let line = write_record(&[
        &from.to_string_lossy(),
        &to.to_string_lossy(),
        "move",
        &group,
        &keeper.to_string_lossy(),
        &similarity,
        plan.keep_rule.name(),
    ]);
    write_line(&mut log.file, &log.path, &line)?;
    // On disk, not just with the operating system, before the rename: a power cut may then lose the rename but
    // never the row.
    log.file.sync_data().map_err(|source| Error::Io { path: log.path.clone(), source })
}

/// Writes `line` and a newline straight to the file, so each row reaches the operating system at once.
fn write_line(file: &mut File, path: &Path, line: &str) -> Result<()> {
    writeln!(file, "{line}")
        .and_then(|()| file.flush())
        .map_err(|source| Error::Io { path: path.to_path_buf(), source })
}

/// The current UTC time as `YYYYMMDD-HHMMSS`.
fn timestamp_now() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    chrono::DateTime::from_timestamp(secs, 0).unwrap_or_default().format("%Y%m%d-%H%M%S").to_string()
}

/// Why a logged move was not undone.
#[derive(Debug, Clone, PartialEq)]
pub enum UndoSkipReason {
    /// The moved file is no longer where the log says it went, and nothing is at its original path either.
    MovedFileMissing,
    /// Nothing is where the log says the file went, but a file is at its original path: its rename never happened,
    /// or it was moved back by hand.
    AtOriginal,
    /// Something already sits at the original path, so putting the file back would replace it.
    OriginalTaken,
    /// The rename failed; the message is the operating system's.
    RenameFailed(String),
}

impl UndoSkipReason {
    /// The `status` the record file gives this reason.
    fn status(&self) -> &'static str {
        match self {
            Self::MovedFileMissing => "moved_file_missing",
            Self::AtOriginal => "at_original",
            Self::OriginalTaken => "original_taken",
            Self::RenameFailed(_) => "rename_failed",
        }
    }
}

/// A logged move that was left as it is, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct UndoSkipped {
    pub original_path: PathBuf,
    pub reason: UndoSkipReason,
}

/// What [`undo`] did.
#[derive(Debug)]
pub struct UndoOutcome {
    pub restored: usize,
    pub skipped: Vec<UndoSkipped>,
    /// The log that was undone.
    pub log_path: PathBuf,
    /// The record this undo wrote: `<log stem>.undone.csv` when the log is finished, else `undo-<log stem>-<time>.csv`.
    pub record_path: PathBuf,
    /// Whether the log is now marked done. It stays open while a row is blocked, so a later undo retries it.
    pub finished: bool,
}

/// Column names of the record an undo leaves beside its log.
const UNDONE_HEADER: [&str; 3] = ["original_path", "new_path", "status"];

/// One move read back from a log.
struct LoggedMove {
    original: PathBuf,
    new: PathBuf,
}

/// Puts back the files moved by the latest apply in `dest` that has not been undone yet, newest row first.
///
/// The whole log is read and checked before anything moves. A file is skipped, not moved, when it is no longer
/// where the log says or when something has taken its original place; nothing is ever replaced.
///
/// If every row ends as restored, missing or already at its original path, the record is `<log stem>.undone.csv`
/// beside the log, which marks the log as done. If a row is blocked (`original_taken`, `rename_failed`), the log
/// stays open and the record is `undo-<log stem>-<time>.csv` instead, so the next undo retries the same log once the
/// conflict is cleared.
///
/// # Errors
/// Returns an error when there is nothing to undo, when the log is malformed, when a logged move went into another
/// folder than `dest` (the duplicates folder was moved or renamed since), when no logged file is at either its new or
/// its original path, or when the record or a folder cannot be written.
pub fn undo(dest: &Path) -> Result<UndoOutcome> {
    let log_path = latest_log(dest)?.ok_or_else(|| Error::Cleanup(format!("nothing to undo in {}", dest.display())))?;
    let moves = read_log(&log_path)?;
    check_moves_inside(dest, &log_path, &moves)?;
    // `dest` can still be a parent of the logged folder, which check_moves_inside lets through. Then every file
    // looks gone, and going on would close the log for good.
    let gone = |p: &Path| matches!(exists(p), Ok(false));
    if let Some(mv) = moves.first()
        && moves.iter().all(|mv| gone(&mv.new) && gone(&mv.original))
    {
        return Err(Error::Cleanup(format!(
            "none of the {} files in {} is in the duplicates folder or back in the dataset; the log expects files such \
             as {}; if the duplicates folder was moved, put it back so that this path exists again, then run undo on it",
            moves.len(),
            log_path.display(),
            mv.new.display()
        )));
    }
    let dir = state_dir(dest);
    let stem = log_path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut record_path = unique_path(&dir.join(format!("undo-{stem}-{}.csv", timestamp_now())))?;
    let mut record =
        File::create_new(&record_path).map_err(|source| Error::Io { path: record_path.clone(), source })?;
    write_line(&mut record, &record_path, &write_record(&UNDONE_HEADER))?;
    let mut restored = 0;
    let mut skipped = Vec::new();
    for mv in moves.iter().rev() {
        let status = match restore(mv) {
            None => {
                restored += 1;
                "restored"
            }
            Some(reason) => {
                let status = reason.status();
                skipped.push(UndoSkipped { original_path: mv.original.clone(), reason });
                status
            }
        };
        let line = write_record(&[&mv.original.to_string_lossy(), &mv.new.to_string_lossy(), status]);
        if let Err(e) = write_line(&mut record, &record_path, &line) {
            if status == "restored" {
                return Err(revert_restore(mv, &e));
            }
            return Err(e);
        }
    }
    record.sync_all().map_err(|source| Error::Io { path: record_path.clone(), source })?;
    let finished =
        skipped.iter().all(|s| matches!(s.reason, UndoSkipReason::MovedFileMissing | UndoSkipReason::AtOriginal));
    if finished {
        let done = log_path.with_extension("undone.csv");
        // A rename replaces an existing target, so make sure there is none.
        if exists(&done).map_err(|source| Error::Io { path: done.clone(), source })? {
            return Err(Error::Cleanup(format!("{} already exists", done.display())));
        }
        std::fs::rename(&record_path, &done).map_err(|source| Error::Io { path: done.clone(), source })?;
        record_path = done;
    }
    Ok(UndoOutcome { restored, skipped, log_path, record_path, finished })
}

/// Moves a restored file back into the duplicates folder after its record row failed, so the record never misses
/// a restore, and returns the error to report. `mv.new` is only reused if nothing has appeared there since, so the
/// rename cannot replace anything.
fn revert_restore(mv: &LoggedMove, record_error: &Error) -> Error {
    let back = match exists(&mv.new) {
        Ok(false) => std::fs::rename(&mv.original, &mv.new).map_err(|e| e.to_string()),
        Ok(true) => Err(format!("{} is taken again", mv.new.display())),
        Err(e) => Err(e.to_string()),
    };
    match back {
        Ok(()) => Error::Cleanup(format!(
            "could not record the restore of {}, so it was moved back to {}: {record_error}",
            mv.original.display(),
            mv.new.display()
        )),
        Err(why) => Error::Cleanup(format!(
            "restored {} from {} but could not record it, and could not move it back ({why}): {record_error}",
            mv.original.display(),
            mv.new.display()
        )),
    }
}

/// The newest move that can still be undone in a duplicates folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    pub log: PathBuf,
    /// Logged files that are still in the duplicates folder and whose original place is free.
    pub files: usize,
}

/// The batch [`undo`] would put back, or `None` when no log is open.
///
/// # Errors
/// Returns an error when the logs cannot be listed or the newest one is malformed.
pub fn last_batch(dest: &Path) -> Result<Option<Batch>> {
    let Some(log) = latest_log(dest)? else { return Ok(None) };
    let back = |mv: &&LoggedMove| matches!((exists(&mv.new), exists(&mv.original)), (Ok(true), Ok(false)));
    let files = read_log(&log)?.iter().filter(back).count();
    Ok(Some(Batch { log, files }))
}

/// The newest log in `dest/.tampi` that has no record yet. Names sort in time order, and `log-X.csv` sorts
/// before `log-X_1.csv`. `None` when there is no such log.
pub fn latest_log(dest: &Path) -> Result<Option<PathBuf>> {
    let dir = state_dir(dest);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(Error::Io { path: dir, source }),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| Error::Io { path: dir.clone(), source })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("log-") && name.ends_with(".csv") && !name.ends_with(".undone.csv") {
            names.push(name);
        }
    }
    names.sort();
    for name in names.into_iter().rev() {
        let log = dir.join(name);
        let marker = log.with_extension("undone.csv");
        if !exists(&marker).map_err(|source| Error::Io { path: marker, source })? {
            return Ok(Some(log));
        }
    }
    Ok(None)
}

/// Reads and checks every row of `log`: the header, then 7 fields per row, method `move`, absolute paths.
/// Blank lines are skipped.
fn read_log(log: &Path) -> Result<Vec<LoggedMove>> {
    let text = std::fs::read_to_string(log).map_err(|source| Error::Io { path: log.to_path_buf(), source })?;
    let bad = |line: usize, why: &str| Error::Cleanup(format!("{} line {line}: {why}", log.display()));
    let mut lines = text.lines().enumerate().map(|(i, l)| (i + 1, l)).filter(|(_, l)| !l.trim().is_empty());
    let header = lines.next().map(|(n, l)| parse_record(l).map_err(|e| bad(n, &e.to_string()))).transpose()?;
    if header.as_deref() != Some(&LOG_HEADER.map(String::from)[..]) {
        return Err(Error::Cleanup(format!("{} is not a Tampi cleanup log (unexpected header)", log.display())));
    }
    let mut moves = Vec::new();
    for (n, line) in lines {
        let fields = parse_record(line).map_err(|e| bad(n, &e.to_string()))?;
        if fields.len() != LOG_HEADER.len() {
            return Err(bad(n, &format!("expected {} fields, found {}", LOG_HEADER.len(), fields.len())));
        }
        if fields[2] != "move" {
            return Err(bad(n, &format!("unknown method {:?}", fields[2])));
        }
        let (original, new) = (PathBuf::from(&fields[0]), PathBuf::from(&fields[1]));
        if !original.is_absolute() || !new.is_absolute() {
            return Err(bad(n, "paths must be absolute"));
        }
        moves.push(LoggedMove { original, new });
    }
    Ok(moves)
}

/// Refuses the whole undo when a logged move went into another folder than `dest`. That happens when the duplicates
/// folder was moved or renamed after the apply: every file would look missing, and the log would be closed for good.
/// A path that cannot be resolved counts as outside.
///
/// The message names a logged path rather than a folder: the log does not record which part of it is the duplicates
/// folder, and guessing can come out one level short.
fn check_moves_inside(dest: &Path, log: &Path, moves: &[LoggedMove]) -> Result<()> {
    let dest_dir = std::fs::canonicalize(dest).map_err(|source| Error::Io { path: dest.to_path_buf(), source })?;
    let Some(mv) = moves.iter().find(|mv| resolve(&mv.new).is_none_or(|p| !p.starts_with(&dest_dir))) else {
        return Ok(());
    };
    Err(Error::Cleanup(format!(
        "{} moved files outside {}, such as to {}; put the duplicates folder back so that this path exists again, \
         then run undo on it",
        log.display(),
        dest.display(),
        mv.new.display()
    )))
}

/// Whether anything (a dangling symlink included) exists at `p`. Only "not found" counts as absent; any other
/// error is returned, because it says nothing about whether the path is free.
fn exists(p: &Path) -> std::io::Result<bool> {
    match std::fs::symlink_metadata(p) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Renames one file back. `None` means it was restored. The parent folder is made first and the original path is
/// checked right before the rename, because a rename silently replaces an existing target. Anything unexpected
/// (a stat or folder error) blocks the row instead of guessing.
fn restore(mv: &LoggedMove) -> Option<UndoSkipReason> {
    let blocked = |e: std::io::Error| Some(UndoSkipReason::RenameFailed(e.to_string()));
    match exists(&mv.new) {
        Ok(true) => {}
        Ok(false) if matches!(exists(&mv.original), Ok(true)) => return Some(UndoSkipReason::AtOriginal),
        Ok(false) => return Some(UndoSkipReason::MovedFileMissing),
        Err(e) => return blocked(e),
    }
    if let Some(parent) = mv.original.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        return blocked(e);
    }
    match exists(&mv.original) {
        Ok(false) => {}
        Ok(true) => return Some(UndoSkipReason::OriginalTaken),
        Err(e) => return blocked(e),
    }
    std::fs::rename(&mv.new, &mv.original).err().and_then(blocked)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::csv::{parse_record, write_record};
    use crate::fsutil::join_rel;
    use crate::keeper::KeepRule;
    use crate::plan::{Action, Plan, build_plan};
    use crate::report::{Group, PairScore};
    use crate::test_util::{record, test_report};

    struct Fixture {
        tmp: tempfile::TempDir,
        plan: Plan,
    }

    impl Fixture {
        fn root(&self) -> PathBuf {
            self.tmp.path().join("ds")
        }
        fn dest(&self) -> PathBuf {
            self.tmp.path().join("ds_duplicates")
        }
    }

    const X: &[u8] = b"keeper bytes";
    const Y: &[u8] = b"move me";
    const Z: &[u8] = b"check me please";

    /// `ds/a/{x,y,z}.jpg`; x keeps, y moves (cosine 0.99), z is only checked (cosine 0.95, hamming 20).
    fn fixture_named(y_name: &str) -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ds");
        std::fs::create_dir_all(root.join("a")).unwrap();
        let (x, y, z) = ("a/x.jpg".to_string(), format!("a/{y_name}"), "a/z.jpg".to_string());
        for (rel, bytes) in [(&x, X), (&y, Y), (&z, Z)] {
            std::fs::write(join_rel(&root, rel), bytes).unwrap();
        }
        let images = vec![
            record(0, "a", &x, 4000, 3000, 5.0, 1, X.len() as u64),
            record(1, "a", &y, 2000, 1000, 5.0, 2, Y.len() as u64),
            record(2, "a", &z, 1000, 1000, 5.0, 3, Z.len() as u64),
        ];
        let pair = |a, b, cosine, hamming| PairScore { a, b, cosine, hamming };
        let groups = vec![Group {
            id: 0,
            cross_class: false,
            classes: vec!["a".into()],
            members: vec![0, 1, 2],
            pairs: vec![pair(0, 1, 0.99, 10), pair(0, 2, 0.95, 20), pair(1, 2, 0.975, 10)],
        }];
        let report = test_report(&root, images, groups);
        let dest = tmp.path().join("ds_duplicates");
        let plan = build_plan(&report, "report.json", b"{}", &root, &dest, KeepRule::Resolution).unwrap();
        Fixture { tmp, plan }
    }

    fn fixture() -> Fixture {
        fixture_named("y.jpg")
    }

    fn log_lines(path: &Path) -> Vec<String> {
        std::fs::read_to_string(path).unwrap().lines().map(String::from).collect()
    }

    #[test]
    fn apply_moves_only_move_rows() {
        let f = fixture();
        let out = apply(&f.plan).unwrap();
        assert_eq!((out.moved, out.skipped.len()), (1, 0));
        assert_eq!(std::fs::read(f.dest().join("a").join("y.jpg")).unwrap(), Y);
        assert!(!f.root().join("a").join("y.jpg").exists());
        assert!(f.root().join("a").join("x.jpg").exists());
        assert!(f.root().join("a").join("z.jpg").exists());
    }

    #[test]
    fn apply_writes_a_log_row_per_move() {
        let f = fixture();
        let out = apply(&f.plan).unwrap();
        let log = out.log_path.unwrap();
        assert_eq!(log.parent().unwrap(), state_dir(&f.dest()));
        let lines = log_lines(&log);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], LOG_HEADER.join(","));
        let row = parse_record(&lines[1]).unwrap();
        assert!(row[0].ends_with("y.jpg"));
        assert!(row[1].ends_with("y.jpg"));
        assert!(row[4].ends_with("x.jpg"));
        let rest = [row[2].as_str(), row[3].as_str(), row[5].as_str(), row[6].as_str()];
        assert_eq!(rest, ["move", "0", "0.9900", "resolution"]);
    }

    #[test]
    fn apply_never_overwrites_in_dest() {
        let f = fixture();
        std::fs::create_dir_all(f.dest().join("a")).unwrap();
        std::fs::write(f.dest().join("a").join("y.jpg"), b"old").unwrap();
        let out = apply(&f.plan).unwrap();
        assert_eq!(out.moved, 1);
        assert_eq!(std::fs::read(f.dest().join("a").join("y.jpg")).unwrap(), b"old");
        assert_eq!(std::fs::read(f.dest().join("a").join("y_1.jpg")).unwrap(), Y);
        let row = parse_record(&log_lines(&out.log_path.unwrap())[1]).unwrap();
        assert!(row[1].ends_with("y_1.jpg"));
    }

    #[test]
    fn apply_skips_when_size_changed() {
        let f = fixture();
        std::fs::write(f.root().join("a").join("y.jpg"), b"a longer replacement").unwrap();
        let out = apply(&f.plan).unwrap();
        assert_eq!(out.moved, 0);
        assert_eq!(out.skipped[0].reason, SkipReason::SizeChanged { expected: Y.len() as u64, found: 20 });
        assert!(f.root().join("a").join("y.jpg").exists());
        assert!(out.log_path.is_none());
    }

    #[test]
    fn apply_skips_when_keeper_missing() {
        let f = fixture();
        std::fs::rename(f.root().join("a").join("x.jpg"), f.tmp.path().join("elsewhere.jpg")).unwrap();
        let out = apply(&f.plan).unwrap();
        assert_eq!(out.moved, 0);
        assert_eq!(out.skipped, vec![Skipped { rel_path: "a/y.jpg".into(), reason: SkipReason::KeeperMissing }]);
        assert!(f.root().join("a").join("y.jpg").exists());
    }

    #[test]
    fn apply_twice_moves_nothing_the_second_time() {
        let f = fixture();
        assert_eq!(apply(&f.plan).unwrap().moved, 1);
        let second = apply(&f.plan).unwrap();
        assert_eq!(second.moved, 0);
        assert_eq!(second.skipped[0].reason, SkipReason::SourceMissing);
        assert!(second.log_path.is_none());
    }

    #[test]
    fn apply_refuses_an_invalid_plan_before_moving() {
        let mut f = fixture();
        f.plan.rows[2].action = Action::Keep; // y stays a Move row, so only the up-front check stops it
        assert!(apply(&f.plan).is_err());
        assert!(f.root().join("a").join("y.jpg").exists());
        assert!(!f.dest().exists());
    }

    /// `ds` with one group per entry: the first file keeps (it has the most pixels) and the others move (cosine
    /// 0.99 with it). Each file holds its own relative path as bytes.
    fn fixture_groups(groups: &[&[&str]]) -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ds");
        let (mut images, mut report_groups) = (Vec::new(), Vec::new());
        for (id, files) in groups.iter().enumerate() {
            let class = files[0].split('/').next().unwrap();
            let mut members = Vec::new();
            for (k, rel) in files.iter().enumerate() {
                let path = join_rel(&root, rel);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, rel.as_bytes()).unwrap();
                let side = if k == 0 { 4000 } else { 1000 };
                members.push(images.len());
                images.push(record(images.len(), class, rel, side, side, 5.0, 1, rel.len() as u64));
            }
            let pairs = members
                .iter()
                .enumerate()
                .flat_map(|(i, &a)| {
                    members[i + 1..].iter().map(move |&b| PairScore { a, b, cosine: 0.99, hamming: 10 })
                })
                .collect();
            report_groups.push(Group { id, cross_class: false, classes: vec![class.into()], members, pairs });
        }
        let report = test_report(&root, images, report_groups);
        let dest = tmp.path().join("ds_duplicates");
        let plan = build_plan(&report, "report.json", b"{}", &root, &dest, KeepRule::Resolution).unwrap();
        Fixture { tmp, plan }
    }

    /// The logs in `dest/.tampi`; empty when there is none yet.
    fn logs(dest: &Path) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(state_dir(dest)) else { return Vec::new() };
        entries
            .map(|e| e.unwrap().path())
            .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("log-"))
            .collect()
    }

    /// The rows of the only log in `dest/.tampi`, without the header; empty when there is no log yet.
    fn logged_rows(dest: &Path) -> Vec<Vec<String>> {
        match logs(dest).as_slice() {
            [] => Vec::new(),
            [log] => log_lines(log).iter().skip(1).map(|l| parse_record(l).unwrap()).collect(),
            more => panic!("expected one log, found {more:?}"),
        }
    }

    #[test]
    fn apply_error_after_a_move_names_the_count_and_the_log() {
        let f = fixture_groups(&[&["a/x.jpg", "a/y.jpg"], &["b/p.jpg", "b/q.jpg"]]);
        std::fs::create_dir_all(f.dest()).unwrap();
        std::fs::write(f.dest().join("b"), b"a file where a class folder should be").unwrap();
        let msg = apply(&f.plan).unwrap_err().to_string();
        let [log] = logs(&f.dest()).try_into().unwrap();
        assert!(msg.contains("1 files were moved before this error"), "{msg}");
        assert!(msg.contains(&format!("log: {}", log.display())), "{msg}");
        assert!(msg.contains(&format!("undo with: tampi-bench undo \"{}\"", f.dest().display())), "{msg}");
        assert!(f.dest().join("a").join("y.jpg").is_file());
        assert!(f.root().join("b").join("q.jpg").is_file());
    }

    #[test]
    fn last_batch_counts_the_files_undo_can_put_back() {
        let f = fixture_groups(&[&["a/x.jpg", "a/y.jpg", "a/w.jpg"]]);
        assert_eq!(last_batch(&f.dest()).unwrap(), None);
        let log = apply(&f.plan).unwrap().log_path.unwrap();
        assert_eq!(last_batch(&f.dest()).unwrap(), Some(Batch { log: log.clone(), files: 2 }));
        // One file is back by hand, so only the other one is left to undo.
        std::fs::rename(f.dest().join("a").join("y.jpg"), f.root().join("a").join("y.jpg")).unwrap();
        assert_eq!(last_batch(&f.dest()).unwrap(), Some(Batch { log, files: 1 }));
        undo(&f.dest()).unwrap();
        assert_eq!(last_batch(&f.dest()).unwrap(), None);
    }

    #[test]
    fn undo_restores_commas_and_unicode_in_names() {
        let f = fixture_named("daun, 1 (salinan) é.jpg");
        let before = snapshot(&f.root());
        assert_eq!(apply(&f.plan).unwrap().moved, 1);
        assert_ne!(snapshot(&f.root()), before);
        let out = undo(&f.dest()).unwrap();
        assert_eq!((out.restored, out.finished), (1, true));
        assert_eq!(snapshot(&f.root()), before);
    }

    #[test]
    fn apply_moves_nothing_when_the_log_cannot_be_written() {
        let f = fixture();
        std::fs::create_dir_all(f.dest()).unwrap();
        std::fs::write(state_dir(&f.dest()), b"a file where the log folder should be").unwrap();
        let mut renames = 0;
        let result = apply_with(&f.plan, &mut |from, to| {
            renames += 1;
            std::fs::rename(from, to)
        });
        assert!(result.is_err());
        assert_eq!(renames, 0, "nothing may move before its log row is written");
        assert_eq!(std::fs::read(f.root().join("a").join("y.jpg")).unwrap(), Y);
        assert_eq!(snapshot(&f.dest()).into_keys().collect::<Vec<_>>(), [".tampi"], "only the blocker is in dest");
    }

    #[test]
    fn apply_logs_each_move_before_renaming() {
        let f = fixture_groups(&[&["a/x.jpg", "a/y.jpg", "a/w.jpg"], &["b/p.jpg", "b/q.jpg"]]);
        let dest = f.dest();
        let mut renames = 0;
        let out = apply_with(&f.plan, &mut |from, to| {
            renames += 1;
            let rows = logged_rows(&dest);
            assert_eq!(rows.len(), renames, "the row is on disk before the rename");
            let last = rows.last().unwrap();
            assert_eq!((Path::new(&last[0]), Path::new(&last[1])), (from, to));
            std::fs::rename(from, to)
        })
        .unwrap();
        assert_eq!(out.moved, 3);
        let rows = logged_rows(&dest);
        assert_eq!(rows.len(), out.moved);
        for row in &rows {
            assert!(Path::new(&row[1]).is_file(), "{row:?}");
            assert!(!Path::new(&row[0]).exists(), "{row:?}");
        }
    }

    #[test]
    fn a_failed_move_keeps_its_target_from_later_rows() {
        let f = fixture_groups(&[&["a/x.jpg", "a/y.jpg", "a/y_1.jpg"]]);
        std::fs::create_dir_all(f.dest().join("a")).unwrap();
        std::fs::write(f.dest().join("a").join("y.jpg"), b"old").unwrap();
        let mut calls = 0;
        let out = apply_with(&f.plan, &mut |from, to| {
            calls += 1;
            if calls == 1 { Err(std::io::Error::other("refused for the test")) } else { std::fs::rename(from, to) }
        })
        .unwrap();
        assert_eq!(out.moved, 1);
        assert!(
            matches!(&out.skipped[..], [Skipped { rel_path, reason: SkipReason::RenameFailed(_) }] if rel_path == "a/y.jpg"),
            "{:?}",
            out.skipped
        );
        // y was meant for a/y_1.jpg, so y_1 may not take that name even though y never got there.
        let (y_target, y1_target) = (f.dest().join("a").join("y_1.jpg"), f.dest().join("a").join("y_1_1.jpg"));
        let targets: Vec<_> = logged_rows(&f.dest()).iter().map(|r| PathBuf::from(&r[1])).collect();
        assert_eq!(targets, [y_target, y1_target.clone()]);

        // y has left the dataset and y_1's place is taken, so undo blocks the y_1 row. The y row must not then put
        // y_1's file back under y's name.
        let y = f.root().join("a").join("y.jpg");
        std::fs::rename(&y, f.tmp.path().join("y_aside.jpg")).unwrap();
        std::fs::write(f.root().join("a").join("y_1.jpg"), b"blocker").unwrap();
        let undone = undo(&f.dest()).unwrap();
        assert_eq!((undone.restored, undone.finished), (0, false));
        assert!(!y.exists());
        assert_eq!(std::fs::read(&y1_target).unwrap(), b"a/y_1.jpg");
    }

    #[test]
    fn apply_error_after_a_failed_move_names_that_move() {
        let f = fixture_groups(&[&["a/x.jpg", "a/y.jpg"], &["b/p.jpg", "b/q.jpg"]]);
        std::fs::create_dir_all(f.dest()).unwrap();
        std::fs::write(f.dest().join("b"), b"a file where a class folder should be").unwrap();
        let result = apply_with(&f.plan, &mut |_, _| Err(std::io::Error::other("refused for the test")));
        let Err(Error::Cleanup(msg)) = result else { panic!("expected a cleanup error, got {result:?}") };
        assert!(msg.contains("the move of a/y.jpg failed and it stayed in place: refused for the test"), "{msg}");
        assert!(!msg.contains("undo with"), "nothing moved, so there is nothing to undo: {msg}");
    }

    #[test]
    fn undo_tolerates_a_logged_row_whose_rename_never_happened() {
        let f = fixture();
        let before = snapshot(&f.root());
        let log = apply(&f.plan).unwrap().log_path.unwrap();
        // z never moved: a crash came between its log row and its rename.
        let (z, z_moved) = (f.root().join("a").join("z.jpg"), f.dest().join("a").join("z.jpg"));
        let keeper = f.root().join("a").join("x.jpg");
        let mut text = std::fs::read_to_string(&log).unwrap();
        let fields = [&*z.to_string_lossy(), &*z_moved.to_string_lossy(), "move", "0", &*keeper.to_string_lossy()];
        text.push_str(&write_record(&[&fields[..], &["0.9500", "resolution"]].concat()));
        text.push('\n');
        std::fs::write(&log, text).unwrap();

        let out = undo(&f.dest()).unwrap();
        assert_eq!(out.restored, 1);
        assert_eq!(out.skipped, vec![UndoSkipped { original_path: z, reason: UndoSkipReason::AtOriginal }]);
        assert!(out.finished);
        assert_eq!(out.record_path, log.with_extension("undone.csv"));
        assert_eq!(snapshot(&f.root()), before);
    }

    #[test]
    fn apply_handles_commas_and_unicode_in_names() {
        let name = "daun, 1 (salinan) é.jpg";
        let f = fixture_named(name);
        let out = apply(&f.plan).unwrap();
        assert_eq!(out.moved, 1);
        assert_eq!(std::fs::read(f.dest().join("a").join(name)).unwrap(), Y);
        let row = parse_record(&log_lines(&out.log_path.unwrap())[1]).unwrap();
        assert_eq!(row.len(), LOG_HEADER.len());
        assert_eq!(Path::new(&row[0]), f.root().join("a").join(name));
    }

    #[test]
    fn unique_path_counts_up_before_the_extension() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("f.tar.gz");
        assert_eq!(unique_path(&p).unwrap(), p);
        std::fs::write(&p, b"1").unwrap();
        assert_eq!(unique_path(&p).unwrap(), tmp.path().join("f.tar_1.gz"));
        std::fs::write(tmp.path().join("f.tar_1.gz"), b"2").unwrap();
        assert_eq!(unique_path(&p).unwrap(), tmp.path().join("f.tar_2.gz"));
        let bare = tmp.path().join("noext");
        std::fs::write(&bare, b"3").unwrap();
        assert_eq!(unique_path(&bare).unwrap(), tmp.path().join("noext_1"));
    }

    fn snapshot(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
        fn walk(base: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(base, &path, out);
                } else {
                    let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                    out.insert(rel, std::fs::read(&path).unwrap());
                }
            }
        }
        let mut out = std::collections::BTreeMap::new();
        walk(dir, dir, &mut out);
        out
    }

    #[test]
    fn undo_restores_the_tree_exactly() {
        let f = fixture();
        let before = snapshot(&f.root());
        apply(&f.plan).unwrap();
        assert_ne!(snapshot(&f.root()), before);
        let out = undo(&f.dest()).unwrap();
        assert_eq!((out.restored, out.skipped.len()), (1, 0));
        assert_eq!(snapshot(&f.root()), before);
        assert!(!f.dest().join("a").join("y.jpg").exists());
    }

    #[test]
    fn undo_skips_when_original_is_taken() {
        let f = fixture();
        apply(&f.plan).unwrap();
        std::fs::write(f.root().join("a").join("y.jpg"), b"new bytes").unwrap();
        let out = undo(&f.dest()).unwrap();
        assert_eq!(out.restored, 0);
        assert_eq!(out.skipped.len(), 1);
        assert_eq!(out.skipped[0].reason, UndoSkipReason::OriginalTaken);
        assert_eq!(std::fs::read(f.root().join("a").join("y.jpg")).unwrap(), b"new bytes");
        assert_eq!(std::fs::read(f.dest().join("a").join("y.jpg")).unwrap(), Y);
        assert!(!out.finished);
    }

    #[test]
    fn undo_keeps_a_log_open_when_a_row_is_blocked() {
        let f = fixture();
        apply(&f.plan).unwrap();
        let y = f.root().join("a").join("y.jpg");
        std::fs::write(&y, b"new bytes").unwrap();
        let first = undo(&f.dest()).unwrap();
        assert!(!first.finished);
        assert!(!first.log_path.with_extension("undone.csv").exists());
        assert!(first.record_path.file_name().unwrap().to_string_lossy().starts_with("undo-"));
        assert!(first.record_path.exists());

        std::fs::rename(&y, f.tmp.path().join("aside.jpg")).unwrap();
        let second = undo(&f.dest()).unwrap();
        assert_eq!((second.restored, second.finished), (1, true));
        assert_eq!(second.log_path, first.log_path);
        assert_eq!(std::fs::read(&y).unwrap(), Y);
        assert!(first.log_path.with_extension("undone.csv").exists());
        assert_eq!(second.record_path, first.log_path.with_extension("undone.csv"));
    }

    #[test]
    fn undo_blocks_a_row_whose_folder_cannot_be_made() {
        let f = fixture();
        apply(&f.plan).unwrap();
        let folder = f.root().join("a");
        std::fs::rename(&folder, f.tmp.path().join("a_aside")).unwrap();
        std::fs::write(&folder, b"a file where the folder was").unwrap();
        let first = undo(&f.dest()).unwrap();
        assert_eq!((first.restored, first.finished), (0, false));
        assert!(matches!(first.skipped[0].reason, UndoSkipReason::RenameFailed(_)));
        assert_eq!(std::fs::read(f.dest().join("a").join("y.jpg")).unwrap(), Y);

        std::fs::rename(&folder, f.tmp.path().join("blocker")).unwrap();
        std::fs::rename(f.tmp.path().join("a_aside"), &folder).unwrap();
        let second = undo(&f.dest()).unwrap();
        assert_eq!((second.restored, second.finished), (1, true));
        assert_eq!(std::fs::read(folder.join("y.jpg")).unwrap(), Y);
    }

    #[test]
    fn undo_skips_files_moved_back_by_hand() {
        let f = fixture();
        apply(&f.plan).unwrap();
        std::fs::rename(f.dest().join("a").join("y.jpg"), f.root().join("a").join("y.jpg")).unwrap();
        let out = undo(&f.dest()).unwrap();
        assert_eq!(out.restored, 0);
        assert_eq!(out.skipped.len(), 1);
        assert_eq!(out.skipped[0].reason, UndoSkipReason::AtOriginal);
        assert!(out.finished);
        assert_eq!(std::fs::read(f.root().join("a").join("y.jpg")).unwrap(), Y);
    }

    #[test]
    fn undo_skips_a_moved_file_that_is_gone_everywhere() {
        let f = fixture_groups(&[&["a/x.jpg", "a/y.jpg", "a/w.jpg"]]);
        apply(&f.plan).unwrap();
        std::fs::rename(f.dest().join("a").join("w.jpg"), f.tmp.path().join("w_aside.jpg")).unwrap();
        let out = undo(&f.dest()).unwrap();
        assert_eq!((out.restored, out.finished), (1, true));
        let w = f.root().join("a").join("w.jpg");
        assert_eq!(out.skipped, vec![UndoSkipped { original_path: w, reason: UndoSkipReason::MovedFileMissing }]);
    }

    /// `--to <x>/ds` for the dataset `ds`: the duplicates folder shares its name with the root, so the class path
    /// alone cannot tell where it starts.
    #[test]
    fn undo_names_the_exact_logged_path_and_refuses_a_parent_folder() {
        let f = fixture();
        let before = snapshot(&f.root());
        let dest = f.tmp.path().join("x").join("ds");
        apply(&Plan { dest: dest.clone(), ..f.plan.clone() }).unwrap();
        let logged = dest.join("a").join("y.jpg");

        let moved = f.tmp.path().join("y");
        std::fs::create_dir(&moved).unwrap();
        std::fs::rename(&dest, moved.join("ds")).unwrap();
        let Err(Error::Cleanup(msg)) = undo(&moved.join("ds")) else { panic!("undo on a moved folder is refused") };
        assert!(msg.contains(&*logged.to_string_lossy()), "{msg}");

        // Put the folder at x itself, one level short of x/ds: undo on x must refuse, not close the log.
        std::fs::rename(f.tmp.path().join("x"), f.tmp.path().join("x_old")).unwrap();
        std::fs::rename(moved.join("ds"), f.tmp.path().join("x")).unwrap();
        let short = snapshot(&f.tmp.path().join("x"));
        let Err(Error::Cleanup(msg)) = undo(&f.tmp.path().join("x")) else { panic!("undo on a parent is refused") };
        assert!(msg.contains(&*logged.to_string_lossy()), "{msg}");
        assert_eq!(snapshot(&f.tmp.path().join("x")), short, "no record is written");

        std::fs::rename(f.tmp.path().join("x"), f.tmp.path().join("x_old").join("ds")).unwrap();
        std::fs::rename(f.tmp.path().join("x_old"), f.tmp.path().join("x")).unwrap();
        let out = undo(&dest).unwrap();
        assert_eq!((out.restored, out.finished), (1, true));
        assert_eq!(snapshot(&f.root()), before);
    }

    #[test]
    fn second_undo_goes_to_the_apply_before() {
        let f = fixture();
        let root = f.root();
        for (class, keep, other) in [("a", "x.jpg", "y.jpg"), ("b", "p.jpg", "q.jpg")] {
            std::fs::create_dir_all(root.join(class)).unwrap();
            if class == "b" {
                std::fs::write(root.join("b").join(keep), X).unwrap();
                std::fs::write(root.join("b").join(other), Y).unwrap();
            }
        }
        let images = vec![
            record(0, "a", "a/x.jpg", 4000, 3000, 5.0, 1, X.len() as u64),
            record(1, "a", "a/y.jpg", 2000, 1000, 5.0, 2, Y.len() as u64),
            record(2, "b", "b/p.jpg", 4000, 3000, 5.0, 3, X.len() as u64),
            record(3, "b", "b/q.jpg", 2000, 1000, 5.0, 4, Y.len() as u64),
        ];
        let group = |id, class: &str, a, b| Group {
            id,
            cross_class: false,
            classes: vec![class.into()],
            members: vec![a, b],
            pairs: vec![PairScore { a, b, cosine: 0.99, hamming: 10 }],
        };
        let report = test_report(&root, images, vec![group(0, "a", 0, 1), group(1, "b", 2, 3)]);
        let plan = build_plan(&report, "report.json", b"{}", &root, &f.dest(), KeepRule::Resolution).unwrap();
        let part =
            |id: usize| Plan { rows: plan.rows.iter().filter(|r| r.group_id == id).cloned().collect(), ..plan.clone() };
        assert_eq!(apply(&part(0)).unwrap().moved, 1);
        assert_eq!(apply(&part(1)).unwrap().moved, 1);

        let first = undo(&f.dest()).unwrap();
        assert_eq!(first.restored, 1);
        assert!(root.join("b").join("q.jpg").exists());
        assert!(!root.join("a").join("y.jpg").exists());

        let second = undo(&f.dest()).unwrap();
        assert_eq!(second.restored, 1);
        assert!(root.join("a").join("y.jpg").exists());
        assert_ne!(first.log_path, second.log_path);

        let Err(Error::Cleanup(msg)) = undo(&f.dest()) else { panic!("a third undo should be refused") };
        assert!(msg.contains("nothing to undo"), "{msg}");
    }

    #[test]
    fn undo_refuses_a_log_from_a_moved_duplicates_folder() {
        let f = fixture();
        let before = snapshot(&f.root());
        apply(&f.plan).unwrap();
        let moved = f.tmp.path().join("ds_moved");
        std::fs::rename(f.dest(), &moved).unwrap();
        let moved_before = snapshot(&moved);
        let Err(Error::Cleanup(msg)) = undo(&moved) else { panic!("undo on a moved folder should be refused") };
        assert!(msg.contains(&*f.dest().to_string_lossy()), "{msg}");
        assert_eq!(snapshot(&moved), moved_before, "nothing moves, and no record is written");
        assert_eq!(snapshot(&f.root()).len(), before.len() - 1);

        std::fs::rename(&moved, f.dest()).unwrap();
        let out = undo(&f.dest()).unwrap();
        assert_eq!((out.restored, out.finished), (1, true));
        assert_eq!(snapshot(&f.root()), before);
    }

    #[test]
    fn undo_with_no_logs_has_nothing_to_undo() {
        let f = fixture();
        let Err(Error::Cleanup(msg)) = undo(&f.dest()) else { panic!("expected a refusal") };
        assert!(msg.contains("nothing to undo"), "{msg}");
    }

    #[test]
    fn undo_refuses_a_malformed_log_before_moving() {
        let f = fixture();
        let log = apply(&f.plan).unwrap().log_path.unwrap();
        let text = std::fs::read_to_string(&log).unwrap();
        // The bad row comes before the valid one, so nothing may be restored before the whole log is checked.
        let (header, rows) = text.split_once('\n').unwrap();
        std::fs::write(&log, format!("{header}\nC:/x,C:/y\n{rows}")).unwrap();
        let Err(Error::Cleanup(msg)) = undo(&f.dest()) else { panic!("expected a refusal") };
        assert!(msg.contains(&log.file_name().unwrap().to_string_lossy().into_owned()), "{msg}");
        assert!(msg.contains("line 2"), "{msg}");
        assert_eq!(std::fs::read(f.dest().join("a").join("y.jpg")).unwrap(), Y);
        assert!(!f.root().join("a").join("y.jpg").exists());
    }

    #[test]
    fn undo_writes_a_record_and_ignores_trailing_blank_lines() {
        let f = fixture();
        let log = apply(&f.plan).unwrap().log_path.unwrap();
        let mut text = std::fs::read_to_string(&log).unwrap();
        text.push_str(
            "

",
        );
        std::fs::write(&log, text).unwrap();
        let out = undo(&f.dest()).unwrap();
        assert_eq!(out.restored, 1);
        let record_path = out.log_path.with_extension("undone.csv");
        let lines = log_lines(&record_path);
        assert_eq!(lines[0], "original_path,new_path,status");
        assert_eq!(lines.len(), 2);
        assert!(parse_record(&lines[1]).unwrap()[2] == "restored");
    }
}
