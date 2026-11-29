# Command-line Cleanup Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add `tampi-bench plan`, `apply` and `undo` so the owner can move near-duplicates out of a dataset from one scan report, with a log and an exact undo.

**Architecture:** The library code goes in `tampi-core`, in new modules:

- `fsutil`: path and destination checks.
- `keeper`: SPEC §6.6 rules.
- `plan`: turns a report into a JSON plan.
- `csv`: quoted CSV fields for the log.
- `actions`: apply, undo and the log.

`tampi-bench` gets a thin `cleanup` module for the three subcommands. Nothing re-encodes: `plan` reads a `run` report, and `apply` carries out exactly the plan's rows.

**Tech Stack:** Rust 2024 workspace, `tampi-core` crate, `serde`/`serde_json`, `chrono` (features `std` only), `clap` derive, `tempfile` for tests.

**Spec:** `docs/superpowers/specs/2026-11-29-cli-cleanup-design.md` (approved 2026-11-29, sibling-folder default). SPEC.md §6.5–§6.7 for keeper rules and log columns.

## Global Constraints

- **Never hard-delete.** No `remove_file`, `remove_dir_all` or `remove_dir(` anywhere under `crates/tampi-core/src/`, and that includes `#[cfg(test)]` code. `tests/no_hard_delete.rs` greps for them. To move something aside in a test, use `std::fs::rename`.
- **Moves are `std::fs::rename` only.** There is no copy-then-remove fallback. If a rename fails, that row is skipped and reported.
- **No new dependencies.** `chrono` has only the `std` feature, so `Local::now()` isn't available. Take log timestamps in UTC from `SystemTime` through `chrono::DateTime::from_timestamp(secs, 0)`.
- **Default destination:** `<root parent>/<root name>_duplicates/`. `--to <folder>` overrides it. Either way the destination must be on the same drive as the root, must not be inside the root, and must not contain the root.
- **Layout inside the destination:** `<dest>/<rel_path>`, which keeps the class and subfolder structure. If a name is taken, `_1`, `_2`, … go before the extension. An existing file is never replaced.
- **Log:** `<dest>/.tampi/log-YYYYMMDD-HHMMSS.csv` (UTC), with the header `original_path,new_path,method,group_id,keeper_path,similarity,rule`. Paths are absolute. `method` is `move`. `similarity` is the cosine to the keeper, formatted `{:.4}`. `rule` is the keep rule's name.
- **Keeper (SPEC §6.6):**
  - `resolution` (the default): most pixels, then sharpest;
  - `sharpest`;
  - `earliest`: lowest timestamp;
  - `largest`: biggest file.
  The final tiebreak is the lowest `rel_path` in byte order.
- **What moves:** a non-keeper moves only if `report.settings.thresholds.accepts(cosine, hamming)` holds for its pair with the keeper, and the group isn't cross-class. Every other non-keeper is `check` and stays put.
  - The cross-class rule is the planner's call; the design doesn't cover it. A cross-class group points to a label error, so the plan never moves files out of one.
- `plan` writes nothing inside the dataset root. `apply` changes the dataset only by renaming files out of it.
- **Windows file names can't contain `<>:"/\|?*`.** Tests that create files must avoid these characters. The `csv` unit tests cover quotes.
- **CI must pass on windows-latest and macos-latest:** `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test --all-targets`. `rustfmt.toml` sets `max_width = 120`.
- **On this machine,** shells need `export PATH="$HOME/.cargo/bin:$PATH"` before `cargo`.

## Review Focus

1. **A report whose `root` was relative, planned from another folder.**
   `plan` should fail with a message that names `--root`, not a bare I/O error.
   Test: Task 6 `plan_with_missing_root_mentions_root_flag`.
2. **The dataset root is a drive root (`D:\`, `/`), so there's no sibling to use.**
   `plan` should refuse and say to pass `--to`.
   Test: Task 1 `default_dest_refuses_a_drive_root`.
3. **File names with commas, spaces, parentheses or non-ASCII letters.**
   The log should round-trip them, and `undo` should restore them.
   Tests: Task 3 `csv_round_trips_commas_quotes_and_unicode`, Task 4 `apply_handles_commas_and_unicode_in_names`.
4. **`apply` run twice on the same plan.**
   The second run should move nothing, report every row as missing, and write no log, so `undo` still reverses the first run.
   Test: Task 4 `apply_twice_moves_nothing_the_second_time`.
5. **A hand-edited plan (the review page will edit plans) with zero or two keepers in a group, or the same path twice.**
   `apply` should refuse before moving anything.
   Tests: Task 2 `validate_refuses_*`, Task 4 `apply_refuses_an_invalid_plan_before_moving`.

---

### Task 1: Path helpers and destination checks (`fsutil`)

**Files:**
- Create: `crates/tampi-core/src/fsutil.rs`.
- Modify:
  - `crates/tampi-core/src/lib.rs`: add `pub mod fsutil;`, and `pub mod keeper; pub mod plan; pub mod csv; pub mod actions;` as their tasks land.
  - `crates/tampi-core/src/error.rs`: add the variant `#[error("cleanup: {0}")] Cleanup(String)`.
  - `crates/tampi-core/src/bin/tampi-bench/paths.rs`: delete `resolve` and `is_inside`, and add `pub use tampi_core::fsutil::is_inside;`. The callers in `run.rs`, `calibrate.rs` and `suggest.rs` stay as they are.
- Test: unit tests in `fsutil.rs`.

**Interfaces:**
- Produces:
  - `pub fn resolve(p: &Path) -> Option<PathBuf>`: moved unchanged from `paths.rs`.
  - `pub fn is_inside(path: &Path, root: &Path) -> bool`: moved unchanged.
  - `pub fn join_rel(base: &Path, rel: &str) -> PathBuf`: joins a `/`-separated report path one component at a time.
  - `pub fn same_volume(a: &Path, b: &Path) -> Result<bool>`: `b` may not exist yet; compare its nearest existing ancestor.
    - Windows: compare the canonical paths' `Component::Prefix`, case-insensitively.
    - Unix: compare `std::os::unix::fs::MetadataExt::dev()`.
  - `pub fn default_dest(root: &Path) -> Result<PathBuf>`: returns `root.parent()/"<file_name>_duplicates"`. When there is no parent or file name, returns `Error::Cleanup` with a message containing `--to`.
  - `pub fn check_destination(root: &Path, dest: &Path) -> Result<()>`: `Error::Cleanup` in these cases, each message containing the quoted phrase:
    - the root is missing or not a directory: "dataset root";
    - `dest` is inside the root: "inside the dataset";
    - the root is inside `dest`: "contains the dataset";
    - `!same_volume`: "another drive".

- [ ] **Step 1: Write the failing tests** in `fsutil.rs`:
  - `join_rel_splits_on_slash`: `join_rel(Path::new("base"), "a/b/c.jpg") == Path::new("base").join("a").join("b").join("c.jpg")`.
  - `default_dest_is_a_sibling`: `<tmp>/Original images` gives `<tmp>/Original images_duplicates`.
  - `default_dest_refuses_a_drive_root`: `C:\` on Windows (`#[cfg(windows)]`) and `/` on Unix give `Err`, and the message contains `--to`.
  - `check_destination_accepts_a_sibling_that_does_not_exist_yet`.
  - `check_destination_refuses_inside_root`: `<root>/dupes` errors with "inside the dataset".
  - `check_destination_refuses_a_parent_of_root`: `<tmp>` for `<tmp>/ds` errors with "contains the dataset".
  - `same_volume_is_true_within_a_tempdir`: `b` does not exist.
- [ ] **Step 2:** Run `cargo test -p tampi-core --lib fsutil`. Expected: compile failure, because `fsutil` doesn't exist yet.
- [ ] **Step 3:** Implement the five functions and the error variant, and move the two helpers out of `paths.rs`.
- [ ] **Step 4:** Run `cargo test -p tampi-core --lib fsutil`, then `cargo test -p tampi-core --test cli`. Expected: all pass (`cli` still uses `is_inside` through `paths.rs`).
- [ ] **Step 5:** Commit: `feat(core): fsutil destination checks for cleanup; move path helpers into core`.

### Task 2: Keeper rules and the plan (`keeper`, `plan`)

**Files:**
- Create: `crates/tampi-core/src/keeper.rs`, `crates/tampi-core/src/plan.rs`.
- Modify: `crates/tampi-core/src/test_util.rs`. Add the shared test builders below.
- Test: unit tests in `keeper.rs` and `plan.rs`.

**Interfaces:**
- Consumes:
  - from `report`: `RunReport`, `ImageRecord`, `Group`, `PairScore`, `REPORT_VERSION`;
  - from `compare`: `Thresholds::accepts`;
  - from Task 1: `fsutil::check_destination`.
- Produces from `keeper.rs`:
  - `#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "snake_case")] pub enum KeepRule { #[default] Resolution, Sharpest, Earliest, Largest }`.
  - `impl KeepRule { pub fn name(self) -> &'static str }`: returns `"resolution"`, `"sharpest"`, `"earliest"` or `"largest"`, matching serde.
  - `pub fn pick_keeper(images: &[ImageRecord], members: &[usize], rule: KeepRule) -> usize`: returns an image id. It panics on empty `members`. Compare `sharpness` with `f32::total_cmp`.
- Produces from `plan.rs`:
  - `pub const PLAN_VERSION: u32 = 1;`
  - `#[serde(rename_all = "snake_case")] pub enum Action { Keep, Move, Check }`
  - `pub struct PlanRow { pub group_id: usize, pub class: String, pub action: Action, pub rel_path: String, pub keeper: String, pub cosine: Option<f32>, pub hamming: Option<u32>, pub file_size: u64 }`. `cosine` and `hamming` are `None` on `Keep` rows.
  - `pub struct Plan { pub plan_version: u32, pub tampi_version: String, pub report_file: String, pub report_hash: String, pub root: PathBuf, pub dest: PathBuf, pub thresholds: Thresholds, pub keep_rule: KeepRule, pub rows: Vec<PlanRow> }`. All of these derive `Debug, Clone, PartialEq, Serialize, Deserialize`.
  - `pub fn build_plan(report: &RunReport, report_file: &str, report_bytes: &[u8], root: &Path, dest: &Path, rule: KeepRule) -> Result<Plan>`:
    - `report_hash` is the 16-hex-digit FNV-1a 64 of `report_bytes`;
    - `tampi_version` is `env!("CARGO_PKG_VERSION")`;
    - the thresholds come from `report.settings.thresholds`;
    - rows are in group order, the keeper's row first, then the other members by `rel_path`;
    - it calls `check_destination` first.
  - `impl Plan { pub fn validate(&self) -> Result<()> }`: checks that `plan_version == PLAN_VERSION`, that each `group_id` has exactly one `Keep` row, that every row's `keeper` equals its group's `Keep` row `rel_path`, and that no `rel_path` appears twice. Then it calls `check_destination(&self.root, &self.dest)`.
  - `pub struct ClassSummary { pub class: String, pub groups: usize, pub keep: usize, pub moves: usize, pub check: usize, pub move_bytes: u64 }`.
  - `pub fn summarize(plan: &Plan) -> Vec<ClassSummary>`: sorted by class. `move_bytes` is the sum of `file_size` over the `Move` rows.
- Produces from `test_util.rs`, for the unit tests in Tasks 2–5:
  - `pub fn record(id: usize, class: &str, rel: &str, w: u32, h: u32, sharpness: f32, timestamp: i64, file_size: u64) -> ImageRecord`;
  - `pub fn test_report(root: &Path, images: Vec<ImageRecord>, groups: Vec<Group>) -> RunReport`: thresholds `BALANCED` (0.970 / 4), `cross_class` false.

- [ ] **Step 1: Write the failing keeper tests:**
  - `resolution_prefers_more_pixels`: 4000×3000 at sharpness 10 beats 3000×3000 at sharpness 99.
  - `resolution_ties_go_to_sharper`.
  - `sharpest_ignores_resolution`.
  - `earliest_prefers_lower_timestamp`.
  - `largest_prefers_bigger_file`.
  - `full_tie_goes_to_first_rel_path`: with members `[b.jpg, a.jpg]` and otherwise identical records, the keeper is `a.jpg`.
  - `rule_names_match_serde`: `serde_json::to_string(&KeepRule::Sharpest) == "\"sharpest\""`, and `name()` returns `"sharpest"`.
- [ ] **Step 2: Write the failing plan tests.** `build_plan` checks the destination, so each test creates `<tmp>/ds` and uses `dest = <tmp>/ds_duplicates`. Use one group `[0, 1, 2]` in which 0 is the keeper. The pairs are (0,1) cos 0.99 / ham 10, (0,2) cos 0.95 / ham 20 and (1,2) cos 0.975 / ham 10.
  - `build_plan_moves_direct_matches_and_checks_the_rest`: actions are `[Keep 0, Move 1, Check 2]`. Image 2 stays even though it matches 1.
  - `hash_only_match_moves`: with (0,2) at cos 0.90 / ham 3, image 2 is `Move`.
  - `cross_class_group_never_moves`: with `group.cross_class = true`, every non-keeper is `Check`.
  - `rows_carry_size_and_scores`: the `Move` row has `file_size`, `cosine == Some(0.99)` and `hamming == Some(10)`. The `Keep` row has `None` for both.
  - `missing_pair_is_an_error`: drop pair (0,2), and the result is `Err`.
  - `wrong_report_version_is_an_error`.
  - `validate_refuses_two_keepers`, `validate_refuses_a_group_without_keeper` and `validate_refuses_duplicate_paths`: each edits a built plan's rows and expects `Err`.
  - `summarize_counts_per_class`: two classes, with the expected `groups`, `keep`, `moves`, `check` and `move_bytes`.
  - `plan_round_trips_through_json`: the JSON contains `"action":"move"` and `"keep_rule":"resolution"`.
- [ ] **Step 3:** Run `cargo test -p tampi-core --lib keeper plan`. Expected: compile failure.
- [ ] **Step 4:** Implement `keeper.rs`, `plan.rs` and the test builders.
- [ ] **Step 5:** Run `cargo test -p tampi-core --lib keeper plan`. Expected: all pass.
- [ ] **Step 6:** Commit: `feat(core): keeper rules and cleanup plan from a run report`.

### Task 3: Quoted CSV fields (`csv`)

**Files:**
- Create: `crates/tampi-core/src/csv.rs`, with unit tests in the same file.

**Interfaces:**
- Produces:
  - `pub fn write_record(fields: &[&str]) -> String`: no trailing newline. A field is quoted only if it contains `,`, `"`, `\r` or `\n`, or starts or ends with a space. Quotes inside are doubled.
  - `pub fn parse_record(line: &str) -> Result<Vec<String>>`: the inverse. An unterminated quote returns `Error::Cleanup`.

- [ ] **Step 1: Write the failing tests:**
  - `csv_round_trips_commas_quotes_and_unicode`: the fields `["a,b", "say \"hi\"", "daun é.jpg", "", " lead"]` survive `parse_record(&write_record(..))`.
  - `plain_fields_are_not_quoted`: `write_record(&["a", "b"]) == "a,b"`.
  - `unterminated_quote_is_an_error`: `parse_record("\"abc")` returns `Err`.
- [ ] **Step 2:** Run `cargo test -p tampi-core --lib csv`. Expected: compile failure.
- [ ] **Step 3:** Implement both functions.
- [ ] **Step 4:** Run `cargo test -p tampi-core --lib csv`. Expected: pass.
- [ ] **Step 5:** Commit: `feat(core): quoted CSV records for the cleanup log`.

### Task 4: Apply and the log (`actions`)

**Files:**
- Create: `crates/tampi-core/src/actions.rs`, with unit tests in the same file.

**Interfaces:**
- Consumes:
  - from Task 2: `Plan`, `Plan::validate`, `Action`, `KeepRule::name`;
  - from Task 1: `fsutil::join_rel`;
  - from Task 3: `csv::write_record`.
- Produces:
  - `pub const LOG_HEADER: [&str; 7] = ["original_path", "new_path", "method", "group_id", "keeper_path", "similarity", "rule"];`
  - `pub fn state_dir(dest: &Path) -> PathBuf`: returns `dest/.tampi`.
  - `pub fn unique_path(p: &Path) -> PathBuf`: returns `p` if nothing exists there (check with `symlink_metadata`). Otherwise it returns the first free `stem_1.ext`, `stem_2.ext`, ….
  - `#[derive(Debug, Clone, PartialEq)] pub enum SkipReason { SourceMissing, SizeChanged { expected: u64, found: u64 }, KeeperMissing, RenameFailed(String) }`.
  - `pub struct Skipped { pub rel_path: String, pub reason: SkipReason }`.
  - `pub struct ApplyOutcome { pub moved: usize, pub skipped: Vec<Skipped>, pub log_path: Option<PathBuf> }`.
  - `pub fn apply(plan: &Plan) -> Result<ApplyOutcome>`:
    - It calls `plan.validate()?` before touching anything.
    - For each `Move` row it checks that the source exists, that its size equals `file_size`, and that the keeper exists. It then picks a target with `unique_path(join_rel(dest, rel))`, runs `create_dir_all` on the target's parent, and renames.
    - After the first successful rename it creates the log with `unique_path(state_dir/log-YYYYMMDD-HHMMSS.csv)` and writes the header.
    - It writes one `write_record` line per move and flushes after each one, then calls `sync_all` at the end.
    - When nothing moves, `log_path` is `None`.

- [ ] **Step 1: Write the failing tests.** Use a helper that builds `<tmp>/ds/a/{x,y,z}.jpg` with distinct arbitrary bytes, where `x` is the keeper, `y` is `Move` and `z` is `Check`. It builds the plan with `build_plan` and `dest = <tmp>/ds_duplicates`.
  - `apply_moves_only_move_rows`: `y` ends up at `dest/a/y.jpg` with the same bytes, and `x` and `z` are still in `ds/a`.
  - `apply_writes_a_log_row_per_move`:
    - the log is in `dest/.tampi/`;
    - line 1 is `LOG_HEADER.join(",")`;
    - there is one data row, with `original_path` ending in `y.jpg`, `method == "move"` and `rule == "resolution"`.
  - `apply_never_overwrites_in_dest`: with `dest/a/y.jpg` already present, the move lands at `dest/a/y_1.jpg` and the old file's bytes are unchanged.
  - `apply_skips_when_size_changed`: `y` is rewritten with a different length. The result is `SizeChanged`, `y` stays, and `log_path` is `None`.
  - `apply_skips_when_keeper_missing`: rename `x` to `<tmp>/elsewhere.jpg`, which is not a delete. The result is `KeeperMissing`.
  - `apply_twice_moves_nothing_the_second_time`: the second call gives `moved == 0`, `SourceMissing` and `log_path == None`.
  - `apply_refuses_an_invalid_plan_before_moving`: make two rows `Keep`. The result is `Err`, and `y` is still in `ds/a`.
  - `apply_handles_commas_and_unicode_in_names`: the move row is `a/daun, 1 (salinan) é.jpg`. It moves, and its log row parses back with `csv::parse_record` to the same `original_path`.
- [ ] **Step 2:** Run `cargo test -p tampi-core --lib actions`. Expected: compile failure.
- [ ] **Step 3:** Implement `apply`, `unique_path` and `state_dir`. Build the log name with `chrono::DateTime::from_timestamp(secs, 0)` and `.format("%Y%m%d-%H%M%S")`.
- [ ] **Step 4:** Run `cargo test -p tampi-core --lib actions`, then `cargo test -p tampi-core --test no_hard_delete`. Expected: all pass.
- [ ] **Step 5:** Commit: `feat(core): apply a cleanup plan with move-only renames and a CSV log`.

### Task 5: Undo (`actions`)

**Files:**
- Modify: `crates/tampi-core/src/actions.rs`, adding unit tests there.

**Interfaces:**
- Consumes:
  - from Task 4: `LOG_HEADER`, `state_dir`;
  - from Task 3: `csv::parse_record`, `csv::write_record`.
- Produces:
  - `#[derive(Debug, Clone, PartialEq)] pub enum UndoSkipReason { MovedFileMissing, OriginalTaken }`.
  - `pub struct UndoSkipped { pub original_path: PathBuf, pub reason: UndoSkipReason }`.
  - `pub struct UndoOutcome { pub restored: usize, pub skipped: Vec<UndoSkipped>, pub log_path: PathBuf }`.
  - `pub fn undo(dest: &Path) -> Result<UndoOutcome>`. It works like this:
    1. Among the files in `state_dir(dest)` named `log-*.csv` but not `*.undone.csv`, it picks the last one by name that has no matching `<stem>.undone.csv`. Name order is time order, and `log-X.csv` sorts before `log-X_1.csv`.
    2. If there is none, it returns `Error::Cleanup` with a message containing "nothing to undo".
    3. If the header isn't `LOG_HEADER`, it returns `Error::Cleanup`.
    4. It goes through the rows in reverse. If `new_path` is missing, the row is `MovedFileMissing`. If `original_path` exists, the row is `OriginalTaken`. Otherwise it runs `create_dir_all` on the parent and renames the file back.
    5. It writes `<stem>.undone.csv` with the header `original_path,new_path,status`, where status is `restored`, `moved_file_missing` or `original_taken`.

- [ ] **Step 1: Write the failing tests.** They reuse Task 4's helper. A snapshot is a `BTreeMap<rel path, bytes>` of `ds`.
  - `undo_restores_the_tree_exactly`: the snapshot after apply and then undo equals the snapshot from before, and `dest/a/y.jpg` no longer exists.
  - `undo_skips_when_original_is_taken`: after apply, write new bytes to `ds/a/y.jpg`. The result is `OriginalTaken`, and both files keep their bytes.
  - `undo_skips_files_moved_back_by_hand`: after apply, rename `dest/a/y.jpg` back to `ds/a/y.jpg` by hand. The result is `restored == 0` with `MovedFileMissing`, and no error.
  - `second_undo_goes_to_the_apply_before`:
    - use two groups, and split the plan into plan A (group 0's rows) and plan B (group 1's rows);
    - apply A, then B;
    - the first `undo` restores only B's file, the second only A's, and the third returns `Err` containing "nothing to undo".
- [ ] **Step 2:** Run `cargo test -p tampi-core --lib actions::tests::undo`. Expected: compile failure.
- [ ] **Step 3:** Implement `undo`.
- [ ] **Step 4:** Run `cargo test -p tampi-core --lib actions` and `cargo test -p tampi-core --test no_hard_delete`. Expected: all pass.
- [ ] **Step 5:** Commit: `feat(core): undo the last cleanup from its log`.

### Task 6: `tampi-bench plan`, `apply`, `undo`

**Files:**
- Create:
  - `crates/tampi-core/src/bin/tampi-bench/cleanup.rs`;
  - `crates/tampi-core/tests/cleanup_cli.rs`.
- Modify:
  - `crates/tampi-core/src/bin/tampi-bench/main.rs`: add `mod cleanup;`, a `KeepArg` value enum that maps to `KeepRule`, and the three `Command` variants;
  - `crates/tampi-core/tests/common/mod.rs`: add `pub fn write_report(path: &Path, root: &Path, images: Vec<ImageRecord>, groups: Vec<Group>)`, which writes a `RunReport` with Balanced thresholds;
  - `crates/tampi-core/tests/cli.rs`: add one model-backed test.

**Interfaces:**
- Consumes: everything from Tasks 1–5, plus `paths::is_inside`.
- Produces the CLI:
  - `plan <REPORT> --out <FILE> [--root <DIR>] [--to <DIR>] [--keep resolution|sharpest|earliest|largest]`, where `--keep` defaults to `resolution` and `--out` is required;
  - `apply <PLAN>`;
  - `undo <DEST>`.
- Produces in `cleanup.rs`:
  - `pub fn cmd_plan(report: PathBuf, out: PathBuf, root: Option<PathBuf>, to: Option<PathBuf>, keep: KeepRule) -> Result<()>`:
    - `root = std::path::absolute(root.unwrap_or(report.root))`. If that is not a directory, return `Error::Cleanup("dataset root <path> not found; pass --root <folder>")`.
    - `dest = absolute(to)`, or `default_dest(&root)`.
    - Refuse an `--out` inside the root, with the same wording as `run`.
    - Write pretty JSON to `out`.
    - Print to stdout a per-class table (columns `class`, `groups`, `keep`, `move`, `check`, `move MB`) and a total row, then `duplicates go to <dest>` and `plan written to <out>`.
  - `pub fn cmd_apply(plan: PathBuf) -> Result<()>`. It prints:
    - `moved N files to <dest>`;
    - for each skip reason, a count and at most 10 paths;
    - `log: <path>`;
    - `undo: tampi-bench undo "<dest>"`.
  - `pub fn cmd_undo(dest: PathBuf) -> Result<()>`: prints `restored N files`, the skips, and `record: <path>`.
- Skips are not errors, so the exit code is 0. Errors exit 1, through the existing `main` match.

- [ ] **Step 1: Write the failing CLI tests** in `cleanup_cli.rs`. They need no model: the files are arbitrary bytes and `common::write_report` writes the report.
  - `plan_apply_undo_round_trip`:
    - `plan` succeeds, and its stdout contains `duplicates go to`;
    - `apply` succeeds, and `<tmp>/ds_duplicates/a/y.jpg` exists;
    - `undo <tmp>/ds_duplicates` succeeds, and the `ds` snapshot equals the snapshot from before.
  - `plan_refuses_out_inside_the_root`: exit 1, and stderr contains "inside the dataset root".
  - `plan_with_missing_root_mentions_root_flag`: the report's root is `no/such/dir`. Exit 1, and stderr contains `--root`.
  - `plan_refuses_to_inside_the_root`: `--to <ds>/dupes` gives exit 1, and stderr contains "inside the dataset".
  - `undo_with_nothing_to_undo_fails_cleanly`: exit 1, and stderr contains "nothing to undo".
- [ ] **Step 2: Add the model-backed test** `run_plan_apply_undo_end_to_end` to `tests/cli.rs`. Start it with `let Some(model) = common::model_path() else { return };`.
  - The dataset is `ds/a/x.png`, its exact copy `ds/a/x_copy.png`, and the mirrored `ds/a/y.png`.
  - Run `run --out`, then `plan`, then `apply`. `ds_duplicates/a/x_copy.png` should exist and `ds/a/x.png` should remain: the images tie on resolution and sharpness, so the lower `rel_path` wins.
  - Then `undo` should restore `ds/a/x_copy.png`.
- [ ] **Step 3:** Run `cargo test -p tampi-core --test cleanup_cli --test cli`. Expected: compile failure, then failures.
- [ ] **Step 4:** Implement `cleanup.rs` and the `main.rs` wiring.
- [ ] **Step 5:** Run the full CI set: `cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test --all-targets`. Expected: all green. The model-backed tests run here because `models/` exists on this laptop.
- [ ] **Step 6:** Commit: `feat(bench): plan, apply and undo commands`.

### Task 7: Dry run on the owner's datasets

This task writes no code. Nothing moves until the owner says go.

- [ ] **Step 1:** Ask the owner for each dataset's root path.
- [ ] **Step 2:** Build the release binary: `cargo build --release -p tampi-core --bin tampi-bench`.
- [ ] **Step 3:** For each dataset, run `run "<root>" --out <scratchpad>/report-<name>.json` in the background (about 13 min per 10k images on W1), then `plan <report> --out <scratchpad>/plan-<name>.json`.
- [ ] **Step 4: Check the plans by hand.**
  - Confirm the destination is the sibling folder.
  - Confirm that no class moves more than half its images. If one does, flag it to the owner.
  - Try `plan --to C:\…` against a root on `D:`, and confirm it refuses with "another drive".
- [ ] **Step 5:** Send the owner each plan's summary table, plus 10 random `Move` rows per dataset (the keeper path and the moved path) to open and check.
- [ ] **Step 6:** Only after the owner says go, run `apply <plan>` for each dataset. Report the counts moved and skipped, the log path, and the exact `undo` command.
