# Desktop app, first version: scan, review, move, undo

Date: 2026-11-30. Status: approved by the owner on 2026-11-30, with "count only" for files that stay. Revised 2026-12-01 on measured evidence: Review's first list is the look-alikes, lowest similarity first (see Evidence). Every UI decision is to be proven by measurement or data (see Testing).

This covers SPEC M2 and M3 as one milestone. The file-moving core of M3 already shipped as the `plan`, `apply` and `undo` commands (PR #4 and PR #5, `docs/cleanup.md`).

## Why

The owner cleaned their rice dataset from the command line, with Claude making contact sheets of the riskiest moves. The app lets anyone, including the owner later, do the same without a terminal. That means picking a folder, scanning, looking at the riskiest pairs, approving the rest, and undoing if needed. It is also the base for packaging in M5 and the README GIF.

## How the owner reviews

The owner checks the riskiest pairs first, then approves everything else at once. The Review screen is built around exactly that. It does not step through every group. Which pairs are riskiest was measured, not assumed: see Evidence.

## Goals

1. Five screens: Home, Setup, Scanning, Review and Done. They follow the approved mockup, whose description is below.
2. Everything runs offline in one desktop app, Tauri 2 with Svelte, on Windows 10/11 and macOS 12+.
3. The screens call the existing `tampi-core` code: scan, presets, `build_plan`, `apply` and `undo`. No second implementation.
4. Changing sensitivity on the Review screen regroups at once, without scanning again.
5. Safety stays as in the CLI:
   - files are only moved, never deleted, and nothing is ever overwritten;
   - duplicates go to the sibling `<root name>_duplicates` folder by default;
   - every move is logged before it happens;
   - Undo restores everything.
6. The UI meets the accessibility and interaction rules listed under Constraints.

## Non-goals (this milestone)

- **Move to Trash.** Undo can't reverse it.
- **Clean without review.** Dropped by the owner on 2026-12-06; see Spec deviations.
- **A disk cache of features, and resuming a scan after the app restarts.** These are SPEC M4. Closing the app mid-scan loses the scan.
- **Thumbnail files.** Review shows the original images at reduced size; see Constraints.
- **Process priority for Background mode.** That's M4. Background mode only uses one worker thread and one ONNX thread, as `run --mode background` does today.
- **Installers, code signing, and bundling the model.** That's M5. Development builds read the model from `models/dinov3-vits16.onnx` or `$TAMPI_MODEL`.
- **A Stays list and the cross-class check.** Review shows how many files stay, not which. Both come in M4 with the cache, when a rescan is quick.
- **Per-group keeper rules, editing labels, the general photo mode, and an ANN index.** These are SPEC "Later".

## Anti-goals

The milestone fails, even if the rest works, if:

- the app writes anything inside the dataset root, so no `.tampi/` there and no thumbnails there;
- a file is lost or overwritten;
- the window freezes while scanning or moving;
- review edits are lost silently, for example by leaving Review or changing sensitivity without being told.

## Constraints

**From the owner's feedback on the mockups:**

1. **Equal segments.** A segmented control gives every segment the same width. Controls in a column share one width and one left edge. Labels never wrap.
2. **Explained settings.** Every setting, the Review sensitivity control and the "N stay" count have a small *i* button that explains it in plain words. It shows on hover and on keyboard focus. Esc closes it. The pointer can move onto it. It is never clipped by a scrolling panel.
3. **Judge from the user's side.** Spacing, sizes and wording are judged from the user's point of view, not as markup.

**From Chrome's modern-web guidance, which the owner pointed to:**

4. Segmented choices are radio groups (`<fieldset>` and `<legend>`, so arrow keys work). Undo's confirmation is a native `<dialog>` opened with `showModal()`. All actions are `<button type="button">`.
5. Tooltips use the Popover API (`popover="manual"`, top layer), positioned by script and flipping below near the top edge.
   - Do not rely on `interestfor`, `popover="hint"` or CSS anchor positioning. macOS WebKit (WKWebView) lacks them.
   - Each tooltip has `role="tooltip"` and is linked from its button with `aria-describedby`.
6. `:focus-visible` gets a 3px outline. Text contrast is at least 4.5:1, and component edges at least 3:1. State is never shown by colour alone: each tag says Keep, Move or Stays. Click targets are at least 30px tall, and buttons are 36px.
7. The app has `color-scheme: light dark`, and its colours follow the system theme.
8. Animations use only `opacity` and `transform`, and stop under `prefers-reduced-motion`.
9. Container queries let panels adapt to the space they have. A narrow Review row moves its details under the photos, so the photos stay large.

**From SPEC §10:** minimal words, one primary action per screen, labels of at most 3 words, no emojis, no marketing copy, and keyboard-friendly.

**Platform:** the frontend has to work in both WebView2 (Chromium) and WKWebView (Safari 15.4+ on macOS 12). Anything newer needs a fallback, and the macOS build is tested before the milestone closes.

**Images:** Review shows the originals through Tauri's asset protocol, with `loading="lazy"`, `decoding="async"`, and (as first designed) `content-visibility: auto` on rows, which measurement removed (Spec deviations). Review lists at most 100 rows at a time (§4, Pages). It writes no thumbnail files.
- shortcut: on 12 MP phone photos this decodes full-size images. If scrolling stutters, add a thumbnail cache in the app's data folder in M4.

## Approaches

- **A, chosen by the owner: Tauri 2 with Svelte, as SPEC §4 says.** It gives a native window and folder picker, and installers later. The Rust side calls `tampi-core` directly. The cost is new tooling (Tauri CLI, Node/Vite, a Svelte project) and the most code of the three options.
- **B: a local web server in `tampi-bench` with the browser as the UI.** Less tooling, but no native folder picker or installers, and M5 would start over.
- **C: grow the offline HTML review page, with the CLI still doing the scans.** Cheapest, but it fails the reason for the app, because every scan would still need a terminal.

The owner also picked the **Queue** layout for Review over the **Sheet** layout (a contact sheet, three pairs per row).

## The screens

The approved mockup is committed as `docs/superpowers/specs/2026-11-30-desktop-ui-mockup.html`, with grey placeholders in place of the owner's photos. It carries the exact styles: tokens, buttons, segments, tooltips and rows. The text below is the source of truth where the two differ.

### 1. Home

```
 Tampi                              | RECENT
 [ Drop a dataset folder here     ] | [img] Original images
 [ Open folder ]   <- primary       |       RiceLeafDiseaseBD · 7,715 images · 6 classes
```

- "Open folder" opens the native folder picker. You can also drop a folder on the window.
- Recent folders are stored in the app's config folder. Clicking one goes to Setup. A folder that no longer exists is shown as missing and can be removed from the list.
- If the model is missing, Home shows one plain message with the expected path, and Open folder is disabled.

### 2. Setup

The left column lists the classes, one checkbox each, with an image count. Each subfolder is a class, as `scan` already decides. All classes are checked by default, with Select all and None. The right column holds four settings, each with an *i* button, and every control is 264px wide:

| Setting | Control | Default | Tooltip, in short |
|---|---|---|---|
| Sensitivity | radio group: Strict · Balanced · Loose | Balanced | how alike photos must be; Balanced was right 97% of the time on your labelled pairs |
| Keep | select: Highest resolution · Sharpest · Earliest · Largest file | Highest resolution | which photo in a group stays |
| Mode | radio group: Fast · Background | Fast | Fast uses every core; Background uses one |
| Move to | folder field + Change | `<root>_duplicates` next to the dataset | moved, never deleted; sits next to the dataset so training code doesn't see it |

- The footer shows "7,715 images · about 13 min" and the primary action, **Scan**.
- The time estimate comes from the image count and the mode. It is a rough figure, and the builder picks the per-image rates from `docs/benchmarks.md`.
- Setup refuses a "Move to" folder that `fsutil::check_destination` rejects, and shows its message under the field.
- **No Cross-class check this milestone** (owner decision, 2026-11-30). `build_plan` never moves a cross-class group, and Review shows only moving pairs, so the switch would find matches nobody sees. Scans run with `cross_class: false`. The switch comes back with the Stays list in M4.

### 3. Scanning

- The screen shows a big counter (3,858 / 7,715), a progress bar, the current phase, time left, and a strip of recently read images.
- The footer has **Cancel**, a ghost button, and **Pause**, a secondary button.
- Pause holds the encode workers until **Resume**, within this session only.
- Cancel asks for confirmation if the scan has run longer than 10 seconds, then returns to Setup.
- When the scan finishes, the app goes straight to Review. If nothing was found, it shows `No duplicates found.` and New scan.

### 4. Review, the Queue

```
 Original images  147 groups · 295 to move · 186 stay       (i) [Strict|Balanced|Loose]
 ┌ Look-alikes   204 ┐  Look-alikes (i)                    Per page (i) [20|50|100]
 │ All pairs     295 │  ┌──────────────────────────────────────────────────────────┐
 │ CLASSES           │  │ [KEEP photo]   [MOVE photo]   97.1% similar · Brown spot  │
 │ Blast          57 │  │                               brown spot_986 / _984       │
 │ …                 │  │                               [Keep both  K] [Swap  S]    │
 └───────────────────┘  └──────────────────────────────────────────────────────────┘
                        … 91 more pairs · matching pixels · moved with the rest [Show them]   (last Look-alikes page only)
                                    [Previous]   Page 3 of 5   [Next]                         (only when there is more than one page)
 ↑↓ pair  PgUp PgDn page  K keep both  S swap  Space view large      1 kept back  [ Move 294 files ]
```

**What a "pair" is:** each Move row of the plan, shown next to its group's keeper.

**Files that stay** (owner decision, 2026-11-30: count only). Check rows, which match the keeper only through another photo, are not listed in Review. The top bar shows their number, "186 stay", with an *i* tooltip: they only match through another photo, and Scan again after moving finds the real duplicates among them. This is the owner's proven two-pass workflow from the CLI. A Keep both row is a user edit and is counted under "kept back", not under "stay".

**The lists:**
- **Look-alikes** lists the Move rows whose pixel fingerprints differ (Hamming to the keeper above the sensitivity's `T_hash`), so only the embedding rule linked them. They are ordered lowest cosine first. Its *i* says: these look alike but their pixels differ; every mistake in the owner's labelled pairs was here, so check from the top until mistakes stop showing up.
- **All pairs** lists every Move row, lowest cosine first.
- **Classes** filter All pairs.
- Below the Look-alikes list, one line sums up the rest, the pairs whose fingerprints match: "N more pairs · matching pixels · moved with the rest", with "Show them". It shows on the last Look-alikes page only.
- When there are no look-alikes, Review opens on All pairs.

**Pages** (owner decision, 2026-12-01: pages instead of one endless list). Every list is paged: Look-alikes, All pairs and each class.
- *Why:* a page is a clear stopping point, and in the owner's labels every mistake was in the first ~23% of the sorted look-alikes, about the first 5 or 6 pages of 50 on a 1,180-pair first pass. A page also bounds what is rendered: at most 100 rows at a time, not 1,759.
- **Per page** is a radio group of 20 · 50 · 100 (default 50, equal-width segments) with an *i* in the queue's header. The *i* says it only sets the page length: Move still applies to every pair in the plan, not only the page.
- **Pager** at the bottom of the list: Previous, "Page X of Y", Next. Previous is disabled on page 1 and Next on the last page; with one page there is no pager. **PageUp / PageDown** turn pages, with the same rules as the other keys (ignored with a modifier, in a field, or while a dialog is open).
- **↑/↓** still step pair by pair and cross a page boundary by themselves: the ring, the page and the scroll follow. A page turn puts the ring on the page's first pair.
- **The page is always the one holding the ring.** Keep both and Swap keep the pair on its page, and if a re-sort moves it to another page, that page opens. Changing the list, the class or the sensitivity, or a regroup, goes back to page 1 with the ring on its first pair. Changing the page size keeps the pair and shows its page.

**Actions on the current pair:**
- **Keep both (K)** turns the Move row into Stays, and pressing it again reverts it. On a Stays row the button reads "Move it".
- **Swap (S)** makes the moved photo the keeper of its group. The group's other rows are then recomputed against the new keeper, with the same rule as `build_plan`: a direct match moves, anything else stays.
  - *Builder's call (settled before approval):* a swap keeps every Keep both the user already set in that group.
  - Pressing S again on the same pair restores the group exactly as it was before.
  - If the swap makes rows move that weren't moving before, the row says so: "2 more in this group now move". The footer count updates.
- **Space** opens the pair side by side in a modal `<dialog>`. Esc closes it.
- **↑/↓** move between pairs, and the current pair has a visible ring.

**Moving:**
- The footer's primary button reads "Move N files", where N is the current number of Move rows in the whole plan, not only the page, plus "M kept back".
- Pressing it applies the plan as edited, and that is the "approve the rest at once" step.

**Changing sensitivity:**
- It regroups from the features held in memory and builds a fresh plan.
- If edits exist, it first asks "Discard N changes?" in a `<dialog>`.

**Leaving Review** with unapplied edits asks the same question.

### 5. Done

```
 294 files moved
 to D:\…\RiceLeafDiseaseBD\Original images_duplicates · 7,421 images left
 [ Scan again ]  [ Open folder ]  [ Undo ]
```

- **Scan again** is the primary action, because a second pass found 15% more on the owner's data. It returns to Setup with the same folder and settings.
- **Open folder** opens the duplicates folder in the system file manager.
- **Undo** asks to confirm, then runs `actions::undo(dest)`. It shows "N files restored" and lists any skipped files with their reason. Undo stays possible later from the command line.

## The app

### Layout

This follows SPEC §5:

- `src-tauri/` holds a new workspace member, the `tampi-app` binary crate. It depends on `tampi-core`, `tauri` and the Tauri plugins `dialog` (folder picker) and `opener` (open a folder).
- `ui/` holds Svelte 5 with TypeScript and Vite.
- The workspace `Cargo.toml` gains `src-tauri`.

### What stays in Rust

The webview never touches files directly. It does only two things on its own: reading images through the asset protocol, which is scoped to the opened dataset root and its duplicates folder, and handling drag-and-drop. Everything else is a Tauri command:

| Command | Does |
|---|---|
| `classes(root)` | `scan::scan` listing only (no decoding): classes and counts, for Setup |
| `start_scan(config, channel)` | runs extraction on a worker thread and streams `Progress` over a Tauri `Channel`; keeps the features in app state |
| `pause_scan` / `resume_scan` / `cancel_scan` | flags read by the encode loop |
| `review(thresholds, keep_rule, dest)` | groups the stored features and returns the plan rows the Review screen needs |
| `set_stays(rel_path, on)` / `swap(group_id, new_keeper)` | the Review edits; Rust holds the plan and returns the changed rows |
| `apply()` | applies the plan Rust holds, through `actions::apply`, and returns the outcome |
| `undo(dest)` | `actions::undo` and its outcome |
| `recent()` / `forget(root)` | the recent-folders list in the app's config folder |
| `open_path(path)` | through the `opener` plugin |

**Core changes needed, small and tested:**

1. **Split `pipeline::run`.** Separate the expensive part (scan, then `extract_features`) from the cheap part (compare, then group, then `RunReport` for given thresholds), so Review can regroup without re-encoding.
   - `run` keeps its signature and calls both halves, so the `tampi-bench run` output stays byte-identical.
2. **Pause.** `extract_features` gains a pause flag next to its cancel flag.
3. **Swap.** Add a function that recomputes one group's plan rows for a chosen keeper, and use it in `build_plan`, so build and swap can't disagree.

**Plan edits from the UI:**
- These are only Keep both (Move becomes Check) and Swap (computed in Rust).
- *Builder's call:* Rust owns the plan. The webview only sends edits and displays rows, so the plan that gets applied is the one Rust validated.
- `apply` always runs `Plan::validate` first, as it does today.
- *Builder's call:* the applied plan is written as `plan-<timestamp>.json` next to its log in `<dest>/.tampi/`, so each move has a record of what was decided.

**Builder's calls on smaller gaps:**
- **Progress names its last file.** `Progress` gains the relative path of the last finished image, for the Scanning strip.
- **Model path.** In development, the model path comes from `$TAMPI_MODEL`, else `<workspace>/models/dinov3-vits16.onnx`, resolved from the crate's location rather than the working directory, which differs under `cargo tauri dev`.
- **CI build order.** CI builds `ui/` before `cargo clippy` and `cargo test`, because Tauri embeds `ui/dist`.
- **Scan again re-encodes everything.** With no cache, a second scan costs the same time as the first. The M4 cache fixes this.

### State and errors

- One scan at a time.
- Errors from Rust reach the UI as plain one-line messages. The I/O ones name the path.
- A failed `apply` keeps the "N files were moved before this error" text from PR #5 and offers Undo.

## Testing

- **Rust:** unit tests for the `run` split (the same report as before on the test fixtures), pause, and the swap/recompute function, which must agree with `build_plan`.
  - A test for every Tauri command that has logic beyond a pass-through.
  - The existing CLI tests stay green, and `no_hard_delete` stays green.
- **UI logic:** the Review state — lists, filters, ordering, Keep both and Swap bookkeeping, the move and kept-back counts, the discard prompt — lives in plain TypeScript modules with Vitest tests. Svelte components stay thin.
- **CI:** builds the frontend and `tampi-app` on windows-latest and macos-latest, runs Vitest, and runs `cargo test --all-targets`. CI doesn't make installers.
- **By hand, on the owner's data**, before closing the milestone:
  - on Windows, a full scan, review, move, undo and scan again on a copy of a rice class;
  - the keyboard alone, from Home to Done;
  - light and dark mode;
  - the macOS build, by the owner on the Mac: commands given, as for the M0 benchmark.
- **Proven, not assumed** (owner requirement, 2026-12-01). Every UI component and decision is backed by a measurement or by data, recorded in `docs/ui-evidence.md`:
  - **Measured in the running app,** in WebView2 on Windows and in WKWebView on the owner's Mac:
    - segments within 1px of equal width;
    - Setup controls sharing one left edge and the 264px width;
    - no label wrapping to a second line;
    - every tooltip opening on hover and focus, closing on Esc, and fully visible and on top at the window edges;
    - contrast of text and component edges, light and dark;
    - target and button sizes;
    - a 3px focus ring on every Tab stop;
    - a keyboard-only pass from Home to Done;
    - reduced motion;
    - the Review layout at 1024 × 700.
  - **Checked against data:**
    - the look-alike list and its order (Evidence, below);
    - the Setup time estimate against real scan times;
    - showing full-size images without thumbnail files, by scroll frame times on a first-pass-sized list (about 1,759 pairs);
    - Scan again as Done's primary action (the second pass);
    - Balanced as the default (M1 calibration).
  - **Taste** (wording, colours) is proven by the owner's review of the running app, screen by screen.
  - A check that fails is fixed, or comes back to the owner as a decision. It is never waived silently.

## Evidence

**Which pairs are risky** (2026-12-01). The first design put first the pairs linked by the hash rule alone (cosine below `T_embed`). Measured against labels, that list held no mistakes:

- **M1's labelled set:** 144 pairs, of which Balanced accepts 93.

  | Pairs Balanced accepts | Pairs | Not duplicates |
  |---|---|---|
  | Hash only | 25 | 0 |
  | Hash and embedding | 28 | 0 |
  | Embedding only: look-alikes, Hamming above 4 | 40 | 3 |

- **The owner's 100 labels** (2026-12-01): a random sample of the 1,180 look-alikes the first CLI pass moved, labelled blind to the scores. 3 were not duplicates: 3.0%, with a 95% Wilson interval of 1.0–8.5%. The data is in `calibration/lookalikes-2026-12-01.csv`.
- **Order of the look-alike list:** how far down you must look to find all three mistakes.

  | Order | Owner's 100 | M1's 40 |
  |---|---|---|
  | Lowest cosine first | 23 | 17 |
  | Highest Hamming first | 19 | 29 |
  | Random (expected) | 76 | 31 |

  Lowest cosine first beats random on both sets. Highest Hamming first won on the owner's sample by 4 places, but was no better than random on M1's set.

  The owner chose lowest cosine first. That departs from the rule fixed before labelling ("the best order on the new sample"), because a 4-place lead resting on 3 mistakes is not evidence.

## Left to the builder

- The Svelte state approach, component split, and CSS organisation. Keep the mockup's tokens: the warm grey neutrals, the straw accent for risk, and green for keep.
- The exact Tauri version (2.x stable) and plugin versions.
- The minimum window size. Suggested: 1024 × 700.
- The per-image rates behind the Setup time estimate.
- Exact tooltip wording, within the mockup's meaning.
- How recent folders are stored: one JSON file in the app's config folder is enough.

## Spec deviations (recorded)

| SPEC says | This design does | Why |
|---|---|---|
| §6.2: cache and thumbnails in `<root>/.tampi/` | nothing written in the root; no cache yet (M4); later caches go in the app's data folder | training loaders read every subfolder as a class |
| §6.7: `_duplicates/` inside the root | sibling `<root>_duplicates` by default | the same reason; the owner decided this in the CLI work |
| §10 Setup: "Move to: … or Trash" | no Trash | Undo can't reverse it |
| §6.7, §10: "Clean without review" / `Clean all` | dropped (owner, 2026-12-06) | Review's Move approves every pair in one click; 3 of 100 random look-alikes were not duplicates, so a look before moving catches real mistakes |
| §10 Review: group list on the left, a grid of the group | a pair queue, look-alikes first (lowest cosine first), with class filters on the left | how the owner actually reviews; where the mistakes were measured to be |
| §10 Done: Undo · Open folder · New scan | Scan again (primary) · Open folder · Undo | a second pass found 15% more |
| §6.4, §10 Setup: opt-in cross-class toggle, cross-class groups marked in Review | no toggle; scans are within each class | cross-class groups never move, and Review lists only moves (owner chose count only) |
| §7: pause/resume, resume after restart | pause/resume in-session only | restart-resume needs the M4 cache |
| Images (this design's Constraints): rows use `content-visibility: auto` | removed | measured in WebView2: scroll p95 35.4 ms with it, 19.6 ms without (1,759 pairs) |
