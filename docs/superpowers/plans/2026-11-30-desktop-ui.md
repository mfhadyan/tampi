# Desktop App (M2 + M3) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Tauri 2 + Svelte 5 desktop app with five screens (Home, Setup, Scanning, Review, Done) that scans a dataset folder, lets the owner check the least similar pairs, moves the duplicates and can undo it, all on top of the existing `tampi-core`.

**Architecture:** `tampi-core` gains three small changes: a pause flag and a last-file name in progress, a split of `pipeline::run` into an expensive `extract` and a cheap `Extracted::report`, and a shared `plan::group_rows`. A new workspace crate `src-tauri/` (`tampi-app`) holds the session (features, the plan being edited) and exposes Tauri commands; Rust owns the plan, the webview only sends edits. `ui/` is a Svelte 5 + TypeScript + Vite app whose Review logic lives in plain TypeScript modules tested with Vitest.

**Tech Stack:** Rust 2024 (workspace), Tauri 2 (`protocol-asset`), `tauri-plugin-dialog` 2, `tauri-plugin-opener` 2, Svelte 5 (runes), TypeScript, Vite, Vitest, `@tauri-apps/api` 2, `@tauri-apps/cli` 2 via npm.

**Spec:** `docs/superpowers/specs/2026-11-30-desktop-ui-design.md` (approved 2026-11-30). Visual reference with exact styles: `docs/superpowers/specs/2026-11-30-desktop-ui-mockup.html`.

## Global Constraints

- Files are only renamed, never deleted or overwritten; `tests/no_hard_delete.rs` must also scan `src-tauri/src` (Task 4).
- The app writes nothing inside the dataset root: no `.tampi/`, no thumbnails. Images are read through Tauri's asset protocol with `loading="lazy"`, `decoding="async"`, rows with `content-visibility: auto`.
- Duplicates go to the sibling `<root name>_duplicates` by default (`fsutil::default_dest`); every move is logged before it happens (`actions::apply`).
- Scans run with `cross_class: false`. There is no Cross-class control and no Trash.
- Sensitivity presets come from `tampi_core::presets` (Strict 0.985, Balanced 0.970, Loose 0.945, T_hash 4); Balanced is the default. Keep rule default: Highest resolution. Mode default: Fast.
- Segmented controls are radio groups (`<fieldset>` + `<legend>`) whose segments all have the same width (`grid-auto-columns: 1fr`); Setup controls are 264px wide (`--ctl`); labels never wrap and are at most 3 words; no emojis; one primary button per screen.
- Every setting, the Review sensitivity control and the "N stay" count have an *i* button: tooltip on hover and keyboard focus, Esc closes, hoverable, never clipped (Popover API `popover="manual"` placed by script, flips below near the top edge), `role="tooltip"` linked by `aria-describedby`. Do not use `interestfor`, `popover="hint"` or CSS anchor positioning.
- `:focus-visible` 3px outline; text contrast ≥ 4.5:1, component edges ≥ 3:1; tags say Keep, Move or Stays; click targets ≥ 30px, buttons 36px; `color-scheme: light dark`; motion only on opacity/transform, none under `prefers-reduced-motion`.
- Must work in WebView2 and WKWebView (Safari 15.4+, macOS 12). Anything newer needs a fallback (the Popover API, `color-mix`, container queries: see Task 8).
- Errors reach the UI as one plain line; I/O errors name the path (`tampi_core::Error`'s `Display` already does).
- Tokens and component styles come from the mockup file: warm grey neutrals, straw accent (`--accent`) for risk, green (`--keep`) for keep.
- Never commit dataset images or model weights. Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Every Tauri command is declared `#[tauri::command(rename_all = "snake_case")]`, so JS passes snake_case argument names; DTO fields are snake_case on both sides.

## Review Focus

1. **A file edited, moved or deleted between the scan and Move.** Move skips it, Done lists it with a plain reason, and the counts say what really moved. Pinned by `apply_reports_files_changed_since_the_scan` (Task 6), and by Done's skipped list (Task 13).
2. **A double action**, such as pressing Move twice, or Scan while a scan runs. Only one apply and one scan happen. Pinned by `second_apply_is_refused` and `a_second_scan_is_refused_while_one_runs` (Task 6); the UI also disables the buttons while busy (Tasks 9, 12).
3. **Unusual folders:**
   - images directly in the root show as the `(root)` class;
   - a folder with no images shows "No images found." and Scan is disabled;
   - a dropped file instead of a folder gives a one-line error;
   - a recent folder that was removed shows as missing and can be removed from the list.

   Pinned by the `open_dataset_*` and `load_marks_missing_folders` tests (Task 7).
4. **Paths with spaces, non-ASCII letters, `#` or `%`.** Their images still show and they still move. Pinned by `rows_carry_platform_paths_for_odd_names` (Task 5), and by a renamed file in the manual check (Task 14).
5. **Unapplied Review edits when the window is closed**, not only on Back or a sensitivity change. The app asks "Discard N changes?" first. Pinned by `changeCount` tests (Task 11) and by the close-window check in Task 14.

---

### Task 1: Progress names its last file; extraction can pause

**Files:**
- Modify: `crates/tampi-core/src/pipeline.rs` (`Progress`, `extract_features`, `run`)
- Modify: `crates/tampi-core/src/bin/tampi-bench/calibrate.rs:69`, `crates/tampi-core/src/bin/tampi-bench/suggest.rs:123` (pass the new argument)

**Interfaces:**
- Produces:
  - `Progress { phase: Phase, done: usize, total: usize, last: Option<String> }`. It derives `Debug, Clone, PartialEq, Eq, Serialize, Deserialize`; `Copy` is dropped. `last` is the `rel_path` of the last image whose embedding was just stored, and `None` on every other event.
  - `extract_features(entries, encoder, mode, on_progress, cancel: &AtomicBool, pause: &AtomicBool) -> Result<Vec<FeatureResult>>`. The `pause` argument is new and comes last.

- [ ] **Step 1: Write the failing tests** in `pipeline.rs` `mod tests`:

```rust
#[test]
fn encode_progress_names_the_last_finished_image() {
    // Background mode: batch size 1, so every embedded image gets its own event.
    // 3 PNGs a/1.png, a/2.png, a/3.png → collect `last` of Encode events with done > 0.
    // assert: the Some(..) values, sorted, == ["a/1.png", "a/2.png", "a/3.png"]; Scan events have last == None.
}

#[test]
fn pause_holds_encoding_until_resumed() {
    // 20 PNGs; pause = AtomicBool::new(true); run extract_features on a scoped thread, recording max Encode `done`.
    // sleep 300 ms → assert max done == 0; pause.store(false) → join → Ok, len 20, last Encode done == 20.
}

#[test]
fn cancel_while_paused_returns_cancelled() {
    // pause = true, then after 100 ms cancel = true → Err(Error::Cancelled) within 2 s.
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p tampi-core pipeline::tests`
Expected: compile errors (no `last` field, wrong number of arguments).

- [ ] **Step 3: Implement**
   - Set `last` on the progress event sent after each successful `flush`, to the `rel_path` of the batch's last id; capture it before `flush` clears `batch_ids`. Skipped images send `last: None`.
   - Pause check: at the top of the `rx.iter()` loop body, `while pause.load(SeqCst) && !cancel.load(SeqCst) { sleep(50 ms) }`, then the existing cancel check. The producers block on the bounded channel by themselves.
   - `run` passes `&AtomicBool::new(false)`. Fix every `Progress { .. }` literal and the two `tampi-bench` call sites. `ProgressPrinter::on_progress` takes `Progress` by value, which still compiles.

- [ ] **Step 4: Run the whole crate's tests**

Run: `cargo test -p tampi-core` then `cargo clippy --all-targets -- -D warnings`
Expected: all pass, no warnings.

- [ ] **Step 5: Commit** — `feat(core): progress names its last file; extraction can pause`

---

### Task 2: Split `run` into `extract` and `Extracted::report`

**Files:**
- Modify: `crates/tampi-core/src/pipeline.rs`

**Interfaces:**
- Consumes: `extract_features` with `pause` (Task 1).
- Produces:

```rust
/// The expensive half of a run: every image's features, ready to compare at any thresholds.
#[derive(Debug, Clone)]
pub struct Extracted {
    pub root: PathBuf,            // absolute, as `run` records it today
    pub model_id: String,
    pub mode: Mode,
    pub classes: Vec<ClassInfo>,  // every class the scan found, with counts
    pub included: Vec<String>,    // the selected classes (today's `included`)
    pub images: Vec<ImageRecord>, // dense, scan order
    pub embeddings: Vec<Embedding>,
    pub hashes: Vec<u64>,
    pub skipped: Vec<SkippedFile>,
    pub scan_ms: u64,
    pub encode_ms: u64,
}
pub fn extract(config: &RunConfig, encoder: &mut dyn Encoder, on_progress: &dyn Fn(Progress),
               cancel: &AtomicBool, pause: &AtomicBool) -> Result<Extracted>; // uses root, classes, mode only
impl Extracted {
    /// Compare and group at `thresholds`; emits Compare and Group progress. Never touches the encoder.
    pub fn report(&self, thresholds: Thresholds, cross_class: bool, on_progress: &dyn Fn(Progress)) -> Result<RunReport>;
}
```

  `run(config, encoder, on_progress, cancel)` keeps its signature: `extract` with a false pause, then `report(config.thresholds, config.cross_class, ..)`, then it sets `timings_ms.total` to its own wall time. `report` sets `total` to the sum of the four phases.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn extract_then_report_equals_run() {
    // fixture of background_mode_gives_same_groups_as_fast (6 images, 2 classes)
    // let a = run_grid(&cfg)?; let b = extract(..)?.report(cfg.thresholds, false, &|_| {})?;
    // zero timings_ms on both, then assert_eq!(a, b)
}

#[test]
fn report_regroups_at_other_thresholds() {
    // a/one.png, a/one_copy.png (identical), a/two.png (flip of one)
    // let ex = extract(..)?;
    // ex.report(Thresholds { embed: 2.0, hash: 0 }, false, ..)  → 1 group [one, one_copy]
    // ex.report(Thresholds { embed: 2.0, hash: 64 }, false, ..) → 1 group of all 3
}
```

- [ ] **Step 2: Run them to see them fail** — `cargo test -p tampi-core pipeline::tests` (Expected: `extract` not found).
- [ ] **Step 3: Implement** by moving today's `run` body: everything up to the dense arrays goes into `extract`, and compare/group/`RunReport` assembly goes into `report`. No behaviour change.
- [ ] **Step 4: Run** `cargo test -p tampi-core` and `cargo test -p tampi-core --test cli`. All the existing `run` tests and CLI tests must pass unchanged.
- [ ] **Step 5: Commit** — `refactor(core): split run into extract and report`

---

### Task 3: `plan::group_rows`, shared by `build_plan` and swap

**Files:**
- Modify: `crates/tampi-core/src/plan.rs`

**Interfaces:**
- Produces: `pub fn group_rows(report: &RunReport, group: &Group, keeper: usize) -> Result<Vec<PlanRow>>`. It returns the Keep row first, then the other members sorted by `rel_path`. Each of those is `Move` when the group is not cross-class and `report.settings.thresholds.accepts(cosine, hamming)` of its own pair with `keeper`, else `Check`. It returns `Error::Cleanup` when `keeper` is not in `group.members`, or a pair is missing (today's message). `build_plan` keeps its member checks, then calls `group_rows(report, group, pick_keeper(..))`.

- [ ] **Step 1: Write the failing tests** (reuse the `fixture`/`standard_pairs` helpers):

```rust
#[test]
fn group_rows_rescores_against_another_keeper() {
    // standard_pairs: (0,1,0.99,10) (0,2,0.95,20) (1,2,0.975,10); keeper 1 (cat/b.jpg)
    // assert actions == [(Keep,"cat/b.jpg"), (Move,"cat/a.jpg"), (Move,"cat/c.jpg")], every row.keeper == "cat/b.jpg"
    // and rows[2].cosine == Some(0.975)
}
#[test]
fn group_rows_with_the_picked_keeper_match_build_plan() {
    // group_rows(&report, &report.groups[0], 0)? == build(..)?.rows
}
#[test]
fn group_rows_refuses_a_keeper_outside_the_group() {
    // keeper 7 → Err(Error::Cleanup(_))
}
```

- [ ] **Step 2: Run them to see them fail** — `cargo test -p tampi-core plan::tests`
- [ ] **Step 3: Implement** `group_rows` by moving the per-group loop body out of `build_plan`.
- [ ] **Step 4: Run** `cargo test -p tampi-core`; all plan, actions and `cleanup_cli` tests pass.
- [ ] **Step 5: Commit** — `refactor(core): group_rows recomputes one group for any keeper`

---

### Task 4: App scaffold — `src-tauri/`, `ui/`, npm workspace, CI

**Files:**
- Create: `package.json` (root, npm workspace), `package-lock.json`
- Create: `ui/` from `npm create vite@latest ui -- --template svelte-ts` (non-interactive). Delete the demo files (`Counter.svelte`, `assets/`, demo CSS).
- Create: `ui/src/app.css`, `ui/src/App.svelte` (placeholder), `ui/vite.config.ts` (port 5173, `strictPort: true`, `clearScreen: false`), and the Vitest setup with the `test` and `check` scripts
- Create: `src-tauri/Cargo.toml`, `src-tauri/build.rs`, `src-tauri/src/main.rs`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, `src-tauri/icons/*`
- Modify: `Cargo.toml` (`members = ["crates/tampi-core", "src-tauri"]`), `.gitignore` (`/ui/dist/`, `/src-tauri/gen/`), `.github/workflows/ci.yml`, `crates/tampi-core/tests/no_hard_delete.rs`

**Interfaces:**
- Produces:
  - `npm run tauri dev` (from the repo root) opens a 1280×800 window titled "Tampi", minimum 1024×700, showing the placeholder.
  - `npm test -w ui` runs Vitest; `npm run check -w ui` runs svelte-check; `npm run build -w ui` writes `ui/dist`.
  - The `tampi-app` crate exists, with `main.rs` registering the `dialog` and `opener` plugins.

- [ ] **Step 1: Root `package.json`:** `{"private": true, "workspaces": ["ui"], "scripts": {"tauri": "tauri"}, "devDependencies": {"@tauri-apps/cli": "^2"}}`. In `ui/`, add the dependencies `@tauri-apps/api@^2`, `@tauri-apps/plugin-dialog@^2` and `@tauri-apps/plugin-opener@^2`, and the dev dependency `vitest`. Script: `"test": "vitest run --passWithNoTests"`. Run `npm install` at the root.
- [ ] **Step 2: `src-tauri`:**
  - `Cargo.toml`: package `tampi-app`, edition 2024, `publish = false`.
    - Dependencies: `tampi-core = { path = "../crates/tampi-core" }`, `tauri = { version = "2", features = ["protocol-asset"] }`, `tauri-plugin-dialog = "2"`, `tauri-plugin-opener = "2"`, `serde`, `serde_json`, `chrono` (the same spec as tampi-core).
    - Dev dependency: `tempfile`. Build dependency: `tauri-build = "2"`.
  - `main.rs`: starts with `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`.
  - `tauri.conf.json`:
    - identifier `app.tampi.desktop`; `productName` "Tampi";
    - `build`: `beforeDevCommand` "npm run dev -w ui", `devUrl` "http://localhost:5173", `beforeBuildCommand` "npm run build -w ui", `frontendDist` "../ui/dist";
    - `app.security.assetProtocol`: `{ "enable": true, "scope": [] }`;
    - CSP `default-src 'self'; img-src 'self' asset: http://asset.localhost; style-src 'self' 'unsafe-inline'`;
    - `bundle.active: false`, with the icon list.
  - Capability `default.json` for window `main`: `core:default`, `dialog:allow-open`, `core:window:allow-destroy`.
- [ ] **Step 3: Icons.** Write `src-tauri/icons/source.svg`, a 1024×1024 version of the mockup's title-bar mark: a rounded square with diagonal stripes in `#9a5d0c` on `#f6ead6`. Then run `npm run tauri icon src-tauri/icons/source.svg` and commit the generated files.
- [ ] **Step 4: `ui/src/app.css`:**
  - Copy the mockup's `<style>` rules except the page chrome (`.page`, `.intro`, `.step`, `.win`, `.bar`) and `.switch`.
  - Make the app fill the window: `html, body { height: 100% }`, `body { margin: 0; background: var(--bg) }`; each screen root is `.body { height: 100vh; display: flex; flex-direction: column }`.
  - `.queue` drops its fixed `max-height` and scrolls inside a full-height `.qa`.
  - Replace `.tip:not(:popover-open){display:none}` with `.tip:not(.open){display:none}`, and add `z-index: 1000` to `.tip` (Task 8 explains why).
- [ ] **Step 5: Extend `no_hard_delete.rs`** to walk both `src` and `../../src-tauri/src`, the second resolved from `CARGO_MANIFEST_DIR`.
- [ ] **Step 6: CI.** In `ci.yml`, after `rust-cache`, add:
  - `actions/setup-node` (current major) with `node-version: 24` and `cache: npm`;
  - then `npm ci`, `npm run check -w ui`, `npm test -w ui` and `npm run build -w ui`, before Format, Clippy and Test.
  - The existing `cargo` steps now cover `tampi-app`, because Tauri embeds `ui/dist`.
- [ ] **Step 7: Verify locally**

Run: `npm run build -w ui`, `npm test -w ui`, `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets`, then `npm run tauri dev`
Expected: all green, and a window titled "Tampi" opens. Close it.

- [ ] **Step 8: Commit** — `feat(app): Tauri 2 + Svelte 5 scaffold, CI builds the UI`

---

### Task 5: Review edits in Rust (`review.rs`)

**Files:**
- Create: `src-tauri/src/review.rs` (pure Rust, no Tauri types), declared in `main.rs`

**Interfaces:**
- Consumes: `plan::{build_plan, group_rows, Plan, PlanRow, Action}`, `keeper::KeepRule`, `fsutil::join_rel`.
- Produces:

```rust
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RowView {            // one non-Keep plan row, as the UI shows it
    pub group_id: usize, pub class: String,
    pub action: Action,         // "move" | "check"
    pub rel_path: String, pub keeper: String,
    pub cosine: f32, pub hamming: u32, pub file_size: u64,
    pub kept_back: bool,        // the user's Keep both holds it back: in the kept set AND it would move without it
    pub src: String,            // join_rel(root, rel_path), the platform path
    pub keeper_src: String,
}
pub struct Review { /* report: RunReport, plan: Plan, kept: HashSet<String> (rel paths) */ }
impl Review {
    pub fn new(report: RunReport, root: &Path, dest: &Path, rule: KeepRule) -> Result<Review>;
    pub fn rows(&self) -> Vec<RowView>;              // every non-Keep row, plan order
    pub fn groups(&self) -> usize;
    pub fn t_embed(&self) -> f32;                    // plan.thresholds.embed
    pub fn set_stays(&mut self, rel_path: &str, on: bool) -> Result<RowView>;
    pub fn swap(&mut self, group_id: usize, new_keeper: &str) -> Result<Vec<RowView>>; // that group's non-Keep rows
    pub fn into_plan(self) -> Plan;
}
```

- `new` calls `build_plan(&report, "(app scan)", &serde_json::to_vec(&report)?, root, dest, rule)`.
- `set_stays(rel, true)` needs a Move row: it adds `rel` to `kept` and the row becomes Check. `set_stays(rel, false)` needs a kept-back row: it removes `rel` from `kept`, and the row becomes Move if `thresholds.accepts(cosine, hamming)`, else Check. Any other row gives `Error::Cleanup` ("… is not a pair you can change").
- `swap` finds the member whose `rel_path == new_keeper`, recomputes the group with `group_rows`, and then turns each Move row whose path is in `kept` into Check. The group's rows are replaced in place, so the group stays contiguous.

- [ ] **Step 1: Write the failing tests.** Fixture: a temp `root` with `cat/`; 3 `ImageRecord`s:
  - `cat/a.jpg`: 4000×3000, size 900;
  - `cat/b.jpg`: 2000×1000, size 100;
  - `cat/c.jpg`: 1000×1000, size 50;
  - one group with pairs (0,1,0.99,10), (0,2,0.95,20) and (1,2,0.975,10), Balanced, `KeepRule::Resolution`;
  - dest is `root`'s sibling `ds_duplicates`.

```rust
#[test] fn new_lists_every_non_keep_row() {
    // rows() == [b Move kept_back false, c Check kept_back false]; keeper "cat/a.jpg"; groups() == 1; t_embed() == 0.970
}
#[test] fn set_stays_turns_a_move_into_kept_back_and_back() {
    // set_stays("cat/b.jpg", true) → action Check, kept_back true; set_stays(.., false) → Move, kept_back false
}
#[test] fn set_stays_refuses_a_row_that_is_not_moving() { /* "cat/c.jpg", true → Err */ }
#[test] fn swap_rescores_the_group_and_keeps_kept_back_edits() {
    // swap(0,"cat/b.jpg") → [a Move, c Move]; set_stays("cat/c.jpg", true);
    // swap(0,"cat/a.jpg") → [b Move, c Check kept_back false]; swap(0,"cat/b.jpg") → c Check kept_back true
}
#[test] fn swap_twice_restores_the_group() { /* rows before == rows after swap(b) then swap(a) */ }
#[test] fn rows_carry_platform_paths_for_odd_names() {
    // rel "cat/a b ü#%.jpg" → src == join_rel(root, rel).to_string_lossy()
}
#[test] fn into_plan_validates_after_edits() { /* swap + set_stays, then into_plan().validate() is Ok */ }
```

- [ ] **Step 2: Run them to see them fail** — `cargo test -p tampi-app review`
- [ ] **Step 3: Implement** `Review`.
- [ ] **Step 4: Run** `cargo test -p tampi-app` and `cargo clippy --all-targets -- -D warnings`.
- [ ] **Step 5: Commit** — `feat(app): review edits (keep both, swap) on a Rust-held plan`

---

### Task 6: Session and the scan, review, apply and undo commands

**Files:**
- Create: `src-tauri/src/session.rs` (logic, tested), `src-tauri/src/commands.rs` (thin `#[tauri::command]` wrappers), `src-tauri/src/model.rs`
- Modify: `src-tauri/src/main.rs` (`.manage(Session::default())`, `invoke_handler`)

**Interfaces:**
- Consumes: `pipeline::{extract, Extracted, RunConfig, Mode, Progress, Phase}`, `onnx::OnnxEncoder::new(path, mode.intra_threads())`, `presets::Sensitivity`, `actions::{apply, undo}`, `Review` (Task 5).
- Produces these commands. Every one returns `Result<T, String>`, the error being the core error's `Display`:

| Command | Args | Returns |
|---|---|---|
| `start_scan` (async) | `config: ScanConfig { root: String, classes: Vec<String>, mode: Mode }`, `on_progress: Channel<ScanProgress>` | `ScanSummary { images: usize, skipped: usize }` |
| `pause_scan` / `resume_scan` / `cancel_scan` | — | `()` |
| `review` (async) | `sensitivity: Sensitivity, keep: KeepRule, dest: String` | `ReviewData { root, dest, groups, t_embed, rows: Vec<RowView> }` |
| `set_stays` | `rel_path: String, on: bool` | `RowView` |
| `swap` | `group_id: usize, new_keeper: String` | `Vec<RowView>` |
| `apply` (async) | — | `ApplyResult { moved, skipped: Vec<Skip>, dest, images_left, warning: Option<String> }` |
| `undo` (async) | `dest: String` | `UndoResult { restored, skipped: Vec<Skip> }` |
| `model` | — | `ModelStatus { path: String, found: bool }` |

  `ScanProgress { phase: Phase, done, total, last: Option<String> }`, where `last` is the absolute path from `join_rel(root, rel)`. `Skip { path: String, reason: String }`.

- Session state: `Session { scanning: AtomicBool, cancel: Arc<AtomicBool>, pause: Arc<AtomicBool>, extracted: Mutex<Option<Arc<Extracted>>>, review: Mutex<Option<Review>> }`.
- Testable methods:
  - `begin_scan(&self) -> Result<ScanGuard>`: refuses with "a scan is already running", and clears `cancel`/`pause`; the guard resets `scanning` on drop.
  - `review(&self, s, rule, dest) -> Result<ReviewData>`: "scan a folder first" when nothing is extracted; the lock is not held during `report`.
  - `take_plan(&self) -> Result<Plan>`: "nothing to move; the plan was already applied" when empty, which makes a second apply fail.
  - `apply_plan(plan: Plan, total_images: usize) -> Result<ApplyResult>`.
  - `undo_dest(dest) -> Result<UndoResult>`.
- Model path: `model_path_from(env: Option<OsString>) -> PathBuf`. It is the env path if set, else `Path::new(env!("CARGO_MANIFEST_DIR")).parent()/models/dinov3-vits16.onnx`. Comment it: `// shortcut: development builds read the model from the workspace; M5 bundles it.`
- Async commands do the work in `tauri::async_runtime::spawn_blocking` with a cloned `AppHandle`, so the window never freezes.
- `apply` takes the plan out of the session before moving, then:
  - writes the plan as `plan-<stamp>.json` beside the log, with `<stamp>` taken from the `log-<stamp>.csv` name, using `File::create_new`. A failure there becomes `warning`, and the apply still succeeds;
  - computes `images_left` as the sum of `extracted.classes[*].image_count` minus `moved`.
- Reason text:
  - apply: `SourceMissing` → "no longer in the dataset", `SizeChanged` → "changed since the scan", `KeeperMissing` → "its kept photo is gone", `RenameFailed(m)` → "could not be moved: m";
  - undo: `MovedFileMissing` → "no longer in the duplicates folder", `AtOriginal` → "already back in the dataset", `OriginalTaken` → "another file has its name", `RenameFailed(m)` → "could not be moved back: m".

- [ ] **Step 1: Write the failing tests** in `session.rs`. They put a `Review` (built as in Task 5) straight into `session.review`, and real files with the recorded sizes into a temp root:

```rust
#[test] fn apply_moves_files_and_records_the_plan_beside_the_log() {
    // moved == 1 (cat/b.jpg); dest/.tampi/plan-<stamp>.json exists, the same <stamp> as the only log-<stamp>.csv,
    // and parses back as a Plan whose rows equal the applied plan's rows; images_left == total - 1
}
#[test] fn second_apply_is_refused() { /* take_plan twice → second Err contains "already applied" */ }
#[test] fn apply_reports_files_changed_since_the_scan() {
    // rewrite cat/b.jpg with another size → moved 0, skipped == [Skip { path: "cat/b.jpg", reason: "changed since the scan" }]
}
#[test] fn a_second_scan_is_refused_while_one_runs() { /* let g = begin_scan()?; begin_scan() is Err; drop(g); begin_scan() is Ok */ }
#[test] fn review_before_a_scan_is_refused() { /* Err contains "scan a folder first" */ }
#[test] fn model_path_prefers_the_environment() { /* Some("x.onnx") → "x.onnx"; None → ends with models/dinov3-vits16.onnx */ }
```

- [ ] **Step 2: Run them to see them fail** — `cargo test -p tampi-app session`
- [ ] **Step 3: Implement**
  - `session.rs` and `model.rs`.
  - `commands.rs` wrappers: `start_scan` calls `begin_scan`, then `OnnxEncoder::new`, then `extract` with a progress closure that sends `ScanProgress` over the channel, ignoring send errors. It stores `Arc<Extracted>` and returns the summary. A cancel comes back as `Err("cancelled")`.
  - Register every command in `main.rs`.
- [ ] **Step 4: Run** `cargo test -p tampi-app` and `cargo clippy --all-targets -- -D warnings`.
- [ ] **Step 5: Commit** — `feat(app): scan, review, apply and undo commands`

---

### Task 7: Opening a dataset, recent folders, Move to check

**Files:**
- Create: `src-tauri/src/dataset.rs`, `src-tauri/src/recent.rs`
- Modify: `src-tauri/src/commands.rs`, `src-tauri/src/main.rs`

**Interfaces:**
- Produces commands:
  - `open_dataset(root: String) -> Dataset { root, name, parent, classes: Vec<ClassInfo>, images: usize, default_dest: Option<String>, thumb: Option<String> }`:
    - `root` is made absolute (components re-collected, like `cleanup.rs::absolute`) and must be a folder;
    - `classes` come from `scan::scan(root, None)`, a listing with no decoding;
    - `thumb` is the first image's absolute path;
    - it calls `app.asset_protocol_scope().allow_directory(&root, true)` and remembers the folder in recent.
  - `recent() -> Vec<Recent { root, name, parent, images, classes: usize, thumb: Option<String>, missing: bool }>`. It allows each existing root in the asset scope.
  - `forget(root: String) -> Vec<Recent>`.
  - `check_dest(root: String, dest: String) -> ()`, through `fsutil::check_destination`.
  - `open_path(path: String) -> ()`. It refuses anything that isn't an existing folder, then calls `app.opener().open_path(path, None::<&str>)`.
- `recent.rs` is pure, working on a file path:
  - `load(file) -> Vec<Recent>`: a missing or corrupt file gives an empty list, and `missing` is recomputed with `is_dir`;
  - `remember(list, entry) -> Vec<Recent>`: newest first, deduplicated by `fsutil::path_key(root)`, at most 8;
  - `forget(list, root)` and `save(file, list)`.
  - The file is `app_config_dir()/recent.json`.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn open_dataset_lists_classes_and_the_default_dest() {
    // temp ds/ with a/x.png, b/y.png → classes [a:1, b:1], images 2, default_dest == "<tmp>/ds_duplicates", thumb Some
}
#[test] fn open_dataset_counts_images_in_the_root_as_their_own_class() { /* ds/x.png → classes [("(root)", 1)] */ }
#[test] fn open_dataset_of_an_empty_folder_has_no_images() { /* images 0, classes empty */ }
#[test] fn open_dataset_refuses_a_file() { /* Err contains the path */ }
#[test] fn remember_puts_newest_first_without_duplicates() { /* re-adding root A moves it to the front, len unchanged */ }
#[test] fn remember_keeps_at_most_eight() {}
#[test] fn load_marks_missing_folders() { /* save [existing, gone] → load → missing [false, true] */ }
#[test] fn load_of_a_corrupt_file_is_empty() {}
```

  `open_dataset`'s logic lives in `dataset::describe(root: &Path) -> Result<Dataset>`, so the tests need no `AppHandle`.

- [ ] **Step 2: Run them to see them fail** — `cargo test -p tampi-app`
- [ ] **Step 3: Implement**, and register the commands.
- [ ] **Step 4: Run** `cargo test --all-targets` and clippy.
- [ ] **Step 5: Commit** — `feat(app): open a dataset, recent folders, destination check`

---

### Task 8: UI foundation — API types, formatting, tooltips, shared components

**Files:**
- Create: `ui/src/lib/api.ts`, `ui/src/lib/format.ts` (+ `format.test.ts`), `ui/src/lib/tooltip.ts` (+ `tooltip.test.ts`), `ui/src/lib/dev-mock.ts`
- Create: `ui/src/components/Info.svelte`, `Segmented.svelte`, `Confirm.svelte`
- Modify: `ui/src/App.svelte` (a screen router: `'home' | 'setup' | 'scanning' | 'review' | 'done'`, plus the shared `dataset`, `settings` and `result` state), `ui/src/main.ts`

**Interfaces:**
- Produces:
  - `api.ts`:
    - TS types mirroring Tasks 5–7 field for field (`Row` = `RowView`, `ReviewData`, `Dataset`, `Recent`, `ScanProgress`, `ApplyResult`, `UndoResult`, `Skip`, `ModelStatus`). `Sensitivity = 'strict'|'balanced'|'loose'`, `KeepRule = 'resolution'|'sharpest'|'earliest'|'largest'`, `Mode = 'fast'|'background'`.
    - One async function per command, in camelCase: `model()`, `openDataset(root)`, `recent()`, `forget(root)`, `checkDest(root, dest)`, `startScan(config, onProgress)` (it builds a `Channel<ScanProgress>`), `pauseScan()`, `resumeScan()`, `cancelScan()`, `review(sensitivity, keep, dest)`, `setStays(relPath, on)`, `swap(groupId, newKeeper)`, `apply()`, `undo(dest)`, `openPath(path)`.
    - `imageUrl(path) = convertFileSrc(path)`.
  - `format.ts`:
    - `count(n)` gives "7,715" (en-US grouping).
    - `pct(cosine)` gives "85.5%" (one decimal).
    - `files(n)` gives "1 file" or "294 files".
    - `estimate(images, mode)` uses 0.08 s per image for fast and 0.14 s for background (from `docs/benchmarks.md`, W1, B1326). It gives "under 1 min" or `about ${ceil} min`.
    - `timeLeft(elapsedMs, done, total)` gives `null` while `done < max(8, total*0.02)`, then "under 1 min left" or `${ceil} min left`.
    - `fileName(rel)` returns the last `/` segment.
    - `shortPath(abs)` keeps the first segment and the last two, joined by "…", e.g. `D:\…\RiceLeafDiseaseBD\Original images`. It is unchanged when it has 3 segments or fewer, and handles both `\` and `/`.
  - `tooltip.ts`: `placeTip(b: DOMRect-like, t: {width, height}, viewportWidth) -> { top, left, below, ax }`, the mockup's `place()` arithmetic: gap 10, edge margin 8. Also a Svelte action `tooltip(node)`, wired as in the mockup script: pointerenter and pointerleave, focus and blur, Esc on the document, and hide on any scroll (capture).
    - **Fallback:** call `showPopover`/`hidePopover` only when `'showPopover' in HTMLElement.prototype`. Always toggle the `open` class too: `app.css` hides `.tip:not(.open)`. Safari before 17 lacks the Popover API, and a selector with `:popover-open` would be dropped there.
  - `<Info label text />`: renders `.tipw` > `button.info[aria-label][aria-describedby]` + `span.tip[role=tooltip][popover=manual]`, with a unique id.
  - `<Segmented legend name options={[{value,label}]} bind:value width />`: a `fieldset.seg` with a visually hidden legend, all segments the same width.
  - `<Confirm bind:this />`: exposes `ask({ title, body, confirm, cancel }): Promise<boolean>` on a native `<dialog>` opened with `showModal()`. Esc resolves false.
  - `dev-mock.ts`: `installMock()` uses `mockIPC` and `mockConvertFileSrc` from `@tauri-apps/api/mocks` to answer every command with a made-up dataset: 6 classes, about 12 pairs with cosines from 0.85 to 0.995, a few Check rows, and `src` paths left empty; every image spot renders no `<img>` for an empty path, so the grey `.ph` box shows. `start_scan` resolves after 2 s. `main.ts` calls it only when `import.meta.env.DEV && !('__TAURI_INTERNALS__' in window)`, through a dynamic import, so it never ships. This lets each screen be checked in a plain browser.

- [ ] **Step 1: Write the failing tests:**

```ts
// format.test.ts
expect(count(7715)).toBe("7,715"); expect(pct(0.855)).toBe("85.5%"); expect(files(1)).toBe("1 file");
expect(estimate(7715, "fast")).toBe("about 11 min"); expect(estimate(1000, "fast")).toBe("about 2 min");
expect(estimate(100, "fast")).toBe("under 1 min"); expect(estimate(1000, "background")).toBe("about 3 min");
expect(timeLeft(10_000, 5, 1000)).toBeNull(); expect(timeLeft(60_000, 100, 1000)).toBe("9 min left");
expect(timeLeft(1_000, 990, 1000)).toBe("under 1 min left");
expect(shortPath("D:\\a\\b\\RiceLeafDiseaseBD\\Original images")).toBe("D:\\…\\RiceLeafDiseaseBD\\Original images");
expect(shortPath("/Users/x/data")).toBe("/Users/x/data"); expect(fileName("Blast/blast_773.jpg")).toBe("blast_773.jpg");
// tooltip.test.ts — viewport 1000 wide
expect(placeTip({top: 300, bottom: 320, left: 490, width: 20}, {width: 200, height: 60}, 1000))
  .toEqual({ top: 230, left: 400, below: false, ax: 100 });
expect(placeTip({top: 20, bottom: 40, left: 490, width: 20}, {width: 200, height: 60}, 1000).below).toBe(true); // top = 50
expect(placeTip({top: 300, bottom: 320, left: 985, width: 20}, {width: 200, height: 60}, 1000).left).toBe(792);
```

- [ ] **Step 2: Run them to see them fail** — `npm test -w ui`
- [ ] **Step 3: Implement** the modules and components. `App.svelte` renders an empty `.body` per screen for now.
- [ ] **Step 4: Verify**
  - Run `npm test -w ui`, `npm run check -w ui` and `npm run build -w ui`.
  - Then `npm run dev -w ui` and open http://localhost:5173 in the browser pane.
  - On a test page that places an `Info` inside a scrolling panel, the tooltip opens on hover and on Tab focus, closes on Esc, and is not clipped by the panel.
- [ ] **Step 5: Commit** — `feat(ui): API types, formatting, tooltips and shared controls`

---

### Task 9: Home and Setup

**Files:**
- Create: `ui/src/screens/Home.svelte`, `ui/src/screens/Setup.svelte`
- Modify: `ui/src/App.svelte`

**Interfaces:**
- Consumes: `model`, `recent`, `forget`, `openDataset`, `checkDest`, `startScan` (Task 8 `api.ts`); `open` from `@tauri-apps/plugin-dialog`; `getCurrentWebview().onDragDropEvent`.
- Produces: `settings = { classes: string[], sensitivity: Sensitivity, keep: KeepRule, mode: Mode, dest: string }` in `App.svelte`, kept across Scan again. Opening a different dataset resets `classes` (all) and `dest` (its `default_dest`).

Home, following the mockup's Home and spec §1:
- **Left column:** the word "Tampi", then the drop zone "Drop a dataset folder here" with **Open folder** (primary), which opens `open({ directory: true })`.
  - Dragging over the window sets `.drop.over`, with an accent border.
  - A drop opens `paths[0]`.
  - An error shows one line under the drop zone.
- **Right column:** "Recent", one `<button class="recent">` per entry, with its thumbnail (`imageUrl(thumb)`), name, and "parent · N images · M classes".
  - A missing entry is disabled, tagged "Missing", and has a ghost sm **Remove**, which calls `forget`.
- **Missing model:** one plain line, "Model not found at <path>. Put dinov3-vits16.onnx there or set TAMPI_MODEL.", and Open folder is disabled.

Setup, following the mockup's Setup with the Cross-class row gone:
- **Left column:** "Classes" + *i*, ghost sm **Select all** / **None**, the `shortPath` line (full path in `title`), and one checkbox row per class with its count.
  - No images: "No images found." instead of the list.
- **Right column:** four `.field` rows, each with the mockup's *i* text: Sensitivity (`Segmented`, `--ctl` wide), Keep (select: Highest resolution · Sharpest · Earliest · Largest file), Mode (`Segmented`), Move to (`.folder` + **Change**).
  - **Change** opens the folder picker at the root's parent, then `checkDest`. On an error, the message shows under the field in accent colour and the old folder stays.
  - With no `default_dest`, the field reads "Choose a folder".
- **Footer:** ghost **Back** (to Home) on the left; a one-line error area; the hint `${count(selected images)} images · ${estimate(..)}`; and primary **Scan**.
  - Scan is disabled when 0 images are selected or no destination is set.
  - Scan goes to Scanning.

- [ ] **Step 1: Build** both screens.
- [ ] **Step 2: Verify in the browser pane with the dev mock**, at 1024×700 and 1440×900, light and dark:
  - the segments are equal width;
  - the four controls share one left edge and one width;
  - labels don't wrap;
  - Tab reaches every control with a visible 3px ring;
  - arrow keys move the radio choice;
  - each *i* works.

  Then run `npm run check -w ui` and `npm test -w ui`.
- [ ] **Step 3: Verify in the real app** — `npm run tauri dev`. Open `fixtures/` (or any small folder), see its classes, change the destination to a folder inside the root, and see the refusal.
- [ ] **Step 4: Commit** — `feat(ui): Home and Setup screens`

---

### Task 10: Scanning

**Files:**
- Create: `ui/src/screens/Scanning.svelte`
- Modify: `ui/src/App.svelte`

**Interfaces:**
- Consumes: `startScan`, `pauseScan`, `resumeScan`, `cancelScan`, `review`, `timeLeft`, `count`, `imageUrl`.
- Produces: on success, `reviewData: ReviewData` in `App.svelte` and screen `'review'`.

Behaviour, following the mockup's Scanning:
- **The big counter:** `count(done) / count(total)` and a `role="progressbar"` with aria values.
- **The meta line:**
  - the phase: scan "Finding images", encode "Reading images", or "Comparing" while `review()` runs after extraction;
  - the time left from `timeLeft`, or "Estimating…" before it has one; paused time doesn't count;
  - the mode name.
- **The strip:** the last 7 distinct `last` paths, newest last, with the accent outline.
- **Footer:** ghost **Cancel** and secondary **Pause**/**Resume**. While paused, the meta line shows "Paused".
- **Cancel:** after more than 10 s it asks through `Confirm` ("Stop scanning?", "The images read so far are lost.", "Stop" / "Keep scanning"). It then calls `cancelScan` and goes back to Setup without an error.
- **Errors:** a scan error, or a `review` error, goes back to Setup with the one-line error in Setup's footer.
- **Nothing found:** with zero Move rows, it still goes to Review, which shows the empty state (Task 12).

- [ ] **Step 1: Build** it.
- [ ] **Step 2: Verify in the real app** on a copy of a small folder (`fixtures/source` copied to a temp folder):
  - progress moves and the strip fills;
  - Pause stops the counter, and Resume continues;
  - Cancel after 10 s asks, and Cancel before 10 s doesn't;
  - the window stays responsive throughout.
- [ ] **Step 3: Commit** — `feat(ui): Scanning screen with pause, resume and cancel`

---

### Task 11: Review state (`review.ts`, pure, Vitest)

**Files:**
- Create: `ui/src/lib/review.ts`, `ui/src/lib/review.test.ts`

**Interfaces:**
- Consumes: `Row` from `api.ts`.
- Produces:

```ts
export type View = { kind: "least" } | { kind: "all" } | { kind: "class"; name: string };
export function pairs(rows: Row[]): Row[];            // action "move" or kept_back; cosine ascending, then rel_path
export function list(rows: Row[], view: View, tEmbed: number): Row[]; // least: cosine < tEmbed; class: that class
export function counts(rows: Row[], tEmbed: number): {
  least: number; all: number; classes: [string, number][]; // classes with ≥ 1 pair, sorted by name
  moves: number; keptBack: number; stays: number;          // stays = check && !kept_back
};
export function rest(rows: Row[], tEmbed: number): { count: number; minPct: number; maxPct: number } | null; // pairs with cosine ≥ tEmbed, Math.round(cos*100)
export function replaceGroup(rows: Row[], groupId: number, next: Row[]): Row[]; // swap result
export function replaceRow(rows: Row[], next: Row): Row[];                      // set_stays result
export function swapNote(before: Row[], after: Row[], groupId: number): string | null;
  // Δ = moves in the group after − before: Δ>0 "2 more in this group now move", Δ<0 "1 in this group now stays", 0 → null
export function changeCount(original: Row[], current: Row[]): number;
  // kept_back rows + groups whose keeper differs from the original
export function pairKey(r: Row): string;              // `${group_id}:${[keeper, rel_path].sort().join("|")}` (survives a swap)
export function step(list: Row[], key: string | null, delta: 1 | -1): string | null; // next/prev key, clamped at the ends
export function defaultView(rows: Row[], tEmbed: number): View; // least if it has any, else all
```

- [ ] **Step 1: Write the failing tests.** The fixture is 6 rows over 3 groups in 2 classes, with cosines 0.86, 0.93, 0.975, 0.99, 0.999 (Move), one Check row and one kept-back row (cosine 0.95), at tEmbed 0.97:

```ts
expect(list(rows, {kind: "least"}, 0.97).map(r => r.cosine)).toEqual([0.86, 0.93, 0.95]); // kept-back stays listed
expect(counts(rows, 0.97)).toMatchObject({ least: 3, all: 6, moves: 5, keptBack: 1, stays: 1 });
expect(rest(rows, 0.97)).toEqual({ count: 3, minPct: 98, maxPct: 100 });
// before: group 0 has 1 Move row; after (its swap result via replaceGroup): 3 Move rows
expect(swapNote(before, after, 0)).toBe("2 more in this group now move");
expect(swapNote(after, before, 0)).toBe("2 in this group now stay");
expect(changeCount(orig, orig)).toBe(0);
expect(changeCount(orig, withOneKeptBackAndOneSwappedGroup)).toBe(2);
expect(changeCount(orig, swappedThenSwappedBack)).toBe(0);
expect(pairKey(swappedRow)).toBe(pairKey(originalRow));
const least = list(rows, {kind: "least"}, 0.97), first = pairKey(least[0]);
expect(step(least, first, -1)).toBe(first); expect(step(least, null, 1)).toBe(first);
expect(step(least, first, 1)).toBe(pairKey(least[1]));
expect(defaultView(onlyHighCosineRows, 0.97)).toEqual({ kind: "all" });
```

  The note's plural follows the count: "1 in this group now stays" and "2 in this group now stay".

- [ ] **Step 2: Run them to see them fail** — `npm test -w ui`
- [ ] **Step 3: Implement** them.
- [ ] **Step 4: Run** `npm test -w ui` and `npm run check -w ui`.
- [ ] **Step 5: Commit** — `feat(ui): review state module`

---

### Task 12: Review screen

**Files:**
- Create: `ui/src/screens/Review.svelte`, `ui/src/components/PairRow.svelte`, `ui/src/components/LargeView.svelte`
- Modify: `ui/src/App.svelte`

**Interfaces:**
- Consumes: `review.ts` (Task 11); `setStays`, `swap`, `review`, `apply` (api); `Segmented`, `Info`, `Confirm`.
- Produces: `App.svelte` gets `changes: number` (from `changeCount`) for the close prompt (Task 13). On a successful apply it gets screen `'done'` with `result: ApplyResult`; on failure, `'done'` with `error: string` and `dest`.

Following the spec's §4 and the mockup's Review:
- **Top bar:** ghost sm **Back**, the dataset name, then:
  - `${groups} groups · ${moves} to move`, plus ` · ${stays} stay` and its *i* when `stays > 0`. The text is the mockup's `t-stay` tooltip.
  - On the right, a sensitivity *i* ("Changing this regroups at once, without scanning again.") and a 252px `Segmented`.
- **Sidebar** (`nav`, buttons with `aria-current`): "Least similar" and "All pairs" with counts, then "Classes" and one entry per class.
- **Queue** (`overflow: auto`, `container-type: inline-size`):
  - a heading for the current view, with the Least similar *i* ("These N pairs matched on the photo's fingerprint but less on what's in it. Look at these first.");
  - the rows;
  - in the Least similar view, the `rest` line: "N more pairs · A to B% similar · moved with the rest", with up to 5 thumbs and **Show them**, which switches to All pairs.
- **PairRow:** the keeper photo with a Keep tag and the other photo with a Move tag. A kept-back photo is greyed, tagged Stays, and its button reads **Move it**. The info shows `pct(cosine)` similar, the class, both file names, the swap note if any, and secondary sm **Keep both K** / **Swap S**.
  - Images use `loading="lazy"` and `decoding="async"`; the row has `content-visibility: auto; contain-intrinsic-size: auto 320px`.
  - The current row has the `cur` ring and is scrolled into view with `block: "nearest"`.
  - A click selects the row.
- **Keyboard** (on `svelte:window`): ignored when a modifier key is held, when the target is an input, select or textarea, or when a `<dialog>` is open.
  - ↑/↓ use `step`.
  - K toggles `setStays` on the current row.
  - S calls `swap(group_id, rel_path)` on the current row. The cursor follows `pairKey`, and the note comes from `swapNote`.
  - Space opens `LargeView` and calls `preventDefault`.
- **LargeView:** a `<dialog>` with both photos side by side, `object-fit: contain`, names and similarity, and a **Close** button. Esc closes it natively.
- **Footer:** the keyboard hints, `${keptBack} kept back` when above 0, and primary `Move ${files(moves)}`.
  - The button is disabled at 0 moves. While moving it reads "Moving…", and every action is disabled.
- **Sensitivity change:**
  - With `changes > 0`, `Confirm` asks `Discard ${changes} changes?` ("Discard" / "Keep editing"). On a no, the radio goes back.
  - Then `review(...)` runs: the view resets to `defaultView`, the cursor to the first row, and `original` to the new rows.
  - The control is disabled while it runs.
- **Back:** asks the same question when `changes > 0`, then goes to Setup.
- **Empty state:** with no pairs at all, the queue shows "No duplicates found." and **New scan**, which goes to Setup. The sensitivity control stays, so Loose can be tried.

- [ ] **Step 1: Build** the screen and its components.
- [ ] **Step 2: Verify in the browser pane with the dev mock**, at 1024×700 (the container query puts the details under the photos) and 1440×900, light and dark:
  - the keyboard alone: ↑/↓, K, S (the note appears, and S again restores it), Space, Esc;
  - the tooltip of Least similar is not hidden under the top bar;
  - the counts change with K and S;
  - a sensitivity change with an edit asks first.

  Then run `npm run check -w ui` and `npm test -w ui`.
- [ ] **Step 3: Commit** — `feat(ui): Review queue with keep both, swap and large view`

---

### Task 13: Done, Undo, and the close-window prompt

**Files:**
- Create: `ui/src/screens/Done.svelte`
- Modify: `ui/src/App.svelte`

**Interfaces:**
- Consumes: `undo`, `openPath`, `openDataset` (api); `getCurrentWindow().onCloseRequested` and `.destroy()` from `@tauri-apps/api/window`; `Confirm`.

Behaviour, following the spec's §5 and the mockup's Done:
- **After a move:**
  - `${files(moved)} moved` in large text;
  - `to ${shortPath(dest)} · ${count(images_left)} images left`, with the full path in `title`;
  - when `skipped.length`, a heading "N not moved" and a scrolling list of `fileName(path)` with its reason;
  - `warning`, if any, in muted text.
  - Buttons: **Scan again** (primary), **Open folder** (secondary), **Undo** (ghost).
- **After a failed move:**
  - "Moving stopped" in large text, with the error line below. It holds PR #5's "N files were moved before this error" text.
  - Buttons: **Undo** (primary) and **Open folder**.
- **Undo:**
  - It asks first: `Put back ${files(moved)}?`, "They return to the dataset. Nothing is deleted." (buttons "Undo" / "Cancel"). After a failed move, it asks "Put back the moved files?" instead.
  - It then calls `undo(dest)` and replaces the big line with `${files(restored)} restored`, plus its own skipped list.
  - Undo is then disabled.
- **Scan again:** `openDataset(root)` (fresh counts), then Setup with the same settings.
- **Open folder:** `openPath(dest)`.
- **Close-window prompt:** in `App.svelte`, register `onCloseRequested` once.
  - On Review with `changes > 0`, call `preventDefault()` and ask `Discard ${changes} changes?`; on yes, `destroy()`.
  - In any other state the window closes normally.

- [ ] **Step 1: Build** it.
- [ ] **Step 2: Verify in the real app** on a temp copy of a fixture folder with duplicates:
  - Move, then Done shows the counts;
  - Open folder shows the duplicates;
  - Undo asks, restores, and is then disabled;
  - Scan again shows fresh counts;
  - edit a pair, then close the window: it asks, and "Keep editing" keeps it open.
- [ ] **Step 3: Commit** — `feat(ui): Done screen, undo, and the close prompt`

---

### Task 14: End-to-end check on the owner's data and the run guide

**Files:**
- Create: `docs/app.md`, a run guide: prerequisites (Rust stable, Node 24+, the model at `models/dinov3-vits16.onnx` or `TAMPI_MODEL`), `npm ci`, `npm run tauri dev`, what each screen does, and how to undo later from the command line (`tampi-bench undo "<duplicates folder>"`).

- [ ] **Step 1: Make a test copy and never touch the real dataset.**
  - Copy `…\RiceLeafDiseaseBD\Original images\Blast` and the moved Blast duplicates in `…\Original images_duplicates\Blast` together into `%TEMP%\tampi-check\ds\Blast\`, so there are real duplicates.
  - Rename one copied duplicate to `a b ü#%.jpg`.
- [ ] **Step 2: The full path on Windows** — `npm run tauri dev`:
  - open `%TEMP%\tampi-check\ds`, Scan, and check the Least similar pairs;
  - Keep both one pair, Swap one pair (and check the note), then Move;
  - Done's counts should match the files in `ds_duplicates`, with the odd-named file moved and shown;
  - Undo, and the tree is back;
  - Scan again.
  - Do it once more using the keyboard only, from Home to Done.
  - Also check light and dark, a 1024×700 window, a sensitivity change after an edit, and the close prompt.
  - Confirm that nothing new appears inside `ds` (no `.tampi`).
- [ ] **Step 3: macOS.** Give the owner the commands to run on the Mac:
  - `git pull`, `npm ci`;
  - the model export (`uv run scripts/export_onnx.py --out models/dinov3-vits16.onnx`);
  - `npm run tauri dev`.

  Ask the owner to try the tooltips, Esc, the dialogs and the Review keyboard there.
- [ ] **Step 4: Run every check**

Run: `npm ci && npm run check -w ui && npm test -w ui && npm run build -w ui && cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test --all-targets`
Expected: all pass. CI is green on windows-latest and macos-latest.

- [ ] **Step 5: Commit** — `docs: how to run the desktop app`

---

## Decisions made in this plan (beyond the spec)

- `classes(root)` from the spec's table becomes `open_dataset(root)`. It also returns the default destination and a thumbnail, remembers the folder, and opens the asset scope for it. The scope covers the dataset root, and recent roots for Home's thumbnails. The duplicates folder is left out, because no screen shows its images.
- `review` takes a `Sensitivity`, not raw thresholds, and returns `t_embed`.
- Setup and Review each get a ghost **Back**. Without one, leaving Review needs a Move or closing the window. Back from Review asks the discard question, as the spec says.
- Swap notes cover the other direction too, "N in this group now stay", so a swap never quietly stops files from moving.
- Review with zero pairs is Review's empty state ("No duplicates found." + New scan), so the sensitivity can still be changed.
- A dev-only IPC mock lets each screen be checked in a plain browser. It is never in a build.
- The Tauri CLI comes from npm (`@tauri-apps/cli` in the root workspace), not `cargo install`.
