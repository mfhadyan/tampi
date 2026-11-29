# Command-line cleanup: plan, apply, undo

Date: 2026-11-29. Status: approved by the owner on 2026-11-29, with the sibling-folder default for duplicates.

## Why

The owner needs their own datasets cleaned by Tuesday 2026-12-01. The Tauri
screens (SPEC M2, M3) can't be built safely by then. So this builds the
file-moving core of M3 first, as `tampi-bench` commands. The M3 Review screen
will later call the same library code.

## Goals

- Turn a `tampi-bench run` report into a plan: in each group, one file to keep
  and the files to move.
- Only move files, never delete them (SPEC rule). Log every move. `undo` puts
  the files back exactly.
- Scan each dataset once. `plan`, `apply` and `undo` never re-encode.
- Keep the logic in `tampi-core` (keeper, plan, actions), with thin CLI wrappers,
  so M3 reuses it.

## Non-goals (for Tuesday)

- Trash / Recycle Bin. It can't be undone by the program, so it waits for M3.
- The offline review page (approach B). It comes next if there's time left.
- The cache, the Tauri UI, and destinations on another drive.

## Anti-goals

Any of these makes the work a failure, even if the rest works:

- a file that ends up lost or overwritten;
- moving a duplicate whose kept file is missing;
- applying a plan to files that changed since the scan, without noticing.

## Approaches

- **A, chosen:** command line. `plan` writes the moves to a file you can read,
  `apply` carries them out and logs them, `undo` reverses the last apply. You
  check the result afterwards, in the duplicates folder.
- **B, next if time:** A plus an offline review page, in the style of the M1
  labelling page, that edits the plan before `apply`. B is built on A's plan
  file, so A doesn't change when B is added.
- **C, dropped:** the Tauri Review screen (M2 + M3). It doesn't fit by Tuesday
  without cutting corners on the file-moving safety.

The owner picked A, then B if there's time.

## Design

### Flow

```
tampi-bench run   <root> --out report.json   # exists today; ~13 min for 9,769 images on W1
tampi-bench plan  report.json --out plan.json [--keep resolution|sharpest|earliest|largest] [--to <folder>]
tampi-bench apply plan.json                  # moves files, writes the log
tampi-bench undo  <duplicates folder>        # restores the last apply
```

`plan` prints a summary for each class (groups, files to keep, move and check,
and MB to move), and writes nothing inside the dataset.

### Where duplicates go (owner decision: sibling folder)

- **Default (owner approved): a sibling folder, `<root parent>/<root name>_duplicates/`.**
  For example, `D:/data/Original images` sends its duplicates to
  `D:/data/Original images_duplicates/Blast/IMG_0001.jpg`.
  - Nothing new appears inside the dataset root. Training loaders that read
    every subfolder as a class (torchvision `ImageFolder`, Keras
    `image_dataset_from_directory`) would otherwise see `_duplicates/` as a
    seventh class, silently, and fail on `.tampi/`.
  - A sibling is on the same drive, so each move is a plain rename.
- **SPEC §6.7 default: `<root>/_duplicates/`, with logs in `<root>/.tampi/`.**
  Tampi's own scan ignores both folders, but training loaders don't.
- In both cases, `--to <folder>` picks another destination. It must be on the
  same drive and outside the dataset root, or `plan` refuses it.

Inside the destination, each file keeps its path relative to the root:
`<dest>/<class>/<subfolders>/<name>`. This keeps the class structure, as
§6.7 asks. If a name is taken, `_1`, `_2`, … go before the extension. An
existing file is never overwritten.

### Keeper (SPEC §6.6)

- The rules are: highest resolution (tiebreak: sharpness), sharpest, earliest,
  largest file. The default is highest resolution. The last tiebreak is the
  relative path in sort order.
- The rice images are all 1024×1024 with no capture times, so in practice the
  sharpest image is kept.

### What moves

- A member moves only if its own pair with the keeper passes the report's
  thresholds, the same `cosine ≥ T_embed or Hamming ≤ T_hash` rule as the scan.
- Other members are marked `check` and stay where they are. This is the §6.5
  guard against chained groups. *My call:* using the scan's either-or rule
  instead of a cosine-only one, so exact and re-encoded copies that only the
  hash catches still move.

### Plan file

JSON. It holds:

- the dataset root, the destination, the thresholds and the keeper rule;
- the report's file name and a hash of its contents;
- one row per group member: group id, class, action (`keep`, `move` or
  `check`), path, keeper, cosine and Hamming to the keeper, and the file size
  in the report.

`apply` carries out exactly the rows it reads, without working the plan out
again. The review page (B) will edit the same file.

### Apply: safety checks

1. Up front: the root and the destination are on the same drive, and the
   destination is not inside the root. Otherwise `apply` refuses and moves
   nothing.
2. For each `move` row, `apply` checks that:
   - the file still exists, with the size recorded in the report;
   - its keeper still exists.

   If either check fails, the row is skipped and reported.
3. The move is `std::fs::rename` only. Nothing is copied and nothing is
   removed, so `tests/no_hard_delete.rs` still holds.
4. Before each move, `apply` appends a log row and syncs it to disk, so a
   crash or a power cut part-way through still leaves a log that names every
   moved file. This costs about 4 ms a row.
5. At the end it prints how many files moved, how many were skipped and why,
   and where the log is.

### Log (SPEC §6.7 columns)

- Location: `<dest>/.tampi/log-YYYYMMDD-HHMMSS.csv`, or `<root>/.tampi/` under
  the SPEC default.
- Columns: `original_path, new_path, method, group_id, keeper_path, similarity,
  rule`.
- Paths are absolute, so `undo` never has to guess a base folder.

### Undo

- `undo` takes the newest log that hasn't been undone yet and moves each
  `new_path` back to its `original_path`, newest move first.
- It never overwrites a file. If the original path is taken, or the moved file
  is gone (say you dragged it back by hand), it skips that row and reports it.
- It writes a record of what it restored, so a second `undo` goes to the
  apply before.
- Undoing only some files is out of scope. Moved files are plain files and can
  be dragged back by hand.

### Code shape

- New `tampi-core` modules: `keeper` (the rules), `plan` (report to plan) and
  `actions` (apply, undo, log).
- New `tampi-bench` subcommands: `plan`, `apply` and `undo`.
- No new dependencies are expected.

## Testing

- **Unit tests:**
  - keeper rules and every tiebreak;
  - the move or check rule, including hash-only pairs;
  - collision names;
  - the destination checks (not inside the root, same drive).
- **Integration test** on a temporary dataset built from fixtures:
  - `run`, `plan`, `apply`: the right files moved and log rows that match;
  - then `undo`: the tree is identical to before, checked by path, size and a
    hash of each file.
- **Safety cases:**
  - the keeper is missing;
  - a source file changed size;
  - the destination name is taken;
  - during `undo`, the original path is taken;
  - a second `undo`.
- **On the owner's data:** run `plan` on each dataset and share the summary.
  `apply` on the owner's files only runs after the owner says go.

## Left to the builder

- Exact CLI flag names and the summary's wording.
- How to detect "same drive" on Windows (drive or volume) and macOS (`st_dev`).
- The format of the undo record.
- Whether to also write a CSV copy of the plan for reading in a spreadsheet.

## Timeline

- **Sunday:** design and plan.
- **Monday:** build and test, then a `plan` dry run on the owner's datasets.
- **Monday or Tuesday:** the owner applies.
- **After that:** B, if time remains.
