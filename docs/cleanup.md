# Cleaning a dataset from the command line

`tampi-bench` can move the duplicates it finds out of a dataset, and put them
back. It only ever renames files. Nothing is copied and nothing is deleted.

## The four steps

Run them in this order.

1. **`run`** scans the dataset and writes a report. Each subfolder of the root
   is a class. This is the slow step; the others take seconds. Write the
   report, and later the plan, outside the dataset.

   ```
   tampi-bench run "D:/data/Original images" --out report.json
   ```

2. **`plan`** reads the report and writes a plan. It changes nothing on disk
   apart from the plan file, and prints a summary for each class. Read the
   summary before you go on.

   ```
   tampi-bench plan report.json --out plan.json
   ```

   `--keep` picks which file of a group stays: `resolution` (the default:
   most pixels, then the sharpest), `sharpest`, `earliest` or `largest`.
   `--root <folder>` overrides the dataset root recorded in the report.

3. **`apply`** moves the files the plan marks `move`, and logs each move.

   ```
   tampi-bench apply plan.json
   ```

   At the end it prints how many files moved, which ones it skipped and why,
   the log path, and the `undo` command to put them back.

4. **`undo`** puts back the files moved by the latest `apply` into that
   duplicates folder.

   ```
   tampi-bench undo "D:/data/Original images_duplicates"
   ```

   Run it again to undo the `apply` before that one.

## Where the duplicates go

By default they go to a folder next to the dataset, named after it with
`_duplicates` added: `D:/data/Original images` sends its duplicates to
`D:/data/Original images_duplicates`. Nothing new appears inside the dataset,
so training code that reads every subfolder as a class does not pick up an
extra one.

Inside that folder each file keeps its path from the dataset, for example
`Original images_duplicates/Blast/IMG_0001.jpg`. If a name is already taken,
`_1`, `_2`, ... go before the extension. An existing file is never replaced.

`plan --to <folder>` picks another folder. It must be on the same drive as the
dataset, and it must not be inside the dataset or contain it.

## Keep, move and check

Each file in a duplicate group gets one action in the plan:

- **keep**: the one file of the group that stays. The `--keep` rule picks it.
- **move**: a close enough match to the kept file, by the same thresholds the
  scan used. `apply` moves it.
- **check**: in the group only because it matches another member, not the kept
  file itself, or the group spans more than one class (which usually means a
  labelling error). It stays where it is. Look at these by hand.

## The log

Each `apply` writes `<duplicates folder>/.tampi/log-YYYYMMDD-HHMMSS.csv` (UTC
time). Each row has the original path, the new path, the group, the kept file,
the similarity and the keep rule. `apply` writes each row to disk before it
moves the file, so the log never misses a file that moved, even after a power
cut. That adds about 4 ms per file. A row whose move then failed has its file
still in the dataset, and `undo` reports it as already at its original path.

`undo` writes a record next to the log. `log-YYYYMMDD-HHMMSS.undone.csv`
means that log is fully undone. `undo-log-YYYYMMDD-HHMMSS-<time>.csv` means
some files could not be put back, usually because another file now sits at the
original path. Clear those paths and run `undo` again.

## Things to know

- **Don't move or rename the duplicates folder** until you are sure you won't
  need `undo`. The log records full paths. If the folder has moved, `undo`
  refuses and shows one path the log expects. Put the folder back so that
  path exists again, then run `undo` on it.
- **`apply` is safe to run again.** Files that already moved are reported as
  "no longer there" and skipped. A file whose size changed since the scan, or
  whose kept file is gone, is skipped too.
- **Files are only ever moved, never deleted.** To get rid of the duplicates
  for good, delete the duplicates folder yourself once you have checked it.
- Undoing only some files is not supported. The moved files are plain files,
  so you can drag single files back by hand.
