# Benchmarks

Numbers from `tampi-bench`, checked against SPEC §8. Reports stay outside
the repo; only the numbers are recorded here. Peak memory is the process peak
working set (Windows) or `ru_maxrss` (macOS), in decimal MB.

## M0 — 2026-11-27, tampi 0.1.0 (O25/S207 at commit `a2d074f`, B1326 at `d8fc85b`)

Machine **W1**: Intel i7-6700HQ (4C/8T), 16 GB RAM, Windows 10 Home 19045, CPU
only. Release build, model `dinov3-vits16-cls-v1` (ONNX Runtime 1.31 via
`ort` 2.0.0-rc.15), default thresholds (`T_embed = 0.92`, `T_hash = 4`).

Data sets:

- **O25**: 25 of the owner's full-resolution phone photos (12 MP JPEG, 2–6 MB
  each), one class. These files had been read earlier the same day, so run 1
  is not a true cold-cache run.
- **S207**: `tampi-bench synth fixtures/source` → 23 families × 9 = 207 JPEGs at
  ≤ 640 px.
- **B1326**: the `Original images/Blast` class of the RiceLeafDiseaseBD dataset
  (the owner's ML dataset, never committed): 1,326 JPEGs, all 1024×1024,
  439 MB, run with that folder as the root (one class). Run 1 was the first
  read of these files in this session, but the machine was not rebooted.
  This meets SPEC §11 M0 "runs on a 1k-image folder".

| Date | Machine | Data | Images | Mode | Run | Wall s | Scan / encode / compare / group ms | Peak MB | Groups | Skipped | §8 target | Meets |
|---|---|---|---:|---|---|---:|---|---:|---:|---:|---|---|
| 2026-11-27 | W1 | O25 | 25 | Fast | 1st | 5.1 | 8 / 4206 / 7 / 7 | 811 | 6 | 0 | Fast peak ≤ 400 MB | **No** |
| 2026-11-27 | W1 | O25 | 25 | Fast | 2nd | 5.0 | 8 / 4195 / 7 / 7 | 784 | 6 | 0 | Fast peak ≤ 400 MB | **No** |
| 2026-11-27 | W1 | O25 | 25 | Background | 1st | 11.9 | 8 / 10998 / 7 / 7 | 214 | 6 | 0 | Background peak ≤ 250 MB | Yes |
| 2026-11-27 | W1 | S207 | 207 | Fast | 1st | 16.8 | 21 / 15909 / 9 / 14 | 251 | 5 | 0 | Fast peak ≤ 400 MB | Yes |
| 2026-11-27 | W1 | S207 | 207 | Fast | 2nd | 18.1 | 19 / 17238 / 21 / 12 | 252 | 5 | 0 | Fast peak ≤ 400 MB | Yes |
| 2026-11-27 | W1 | S207 | 207 | Background | 1st | 39.1 | 21 / 37968 / 18 / 10 | 144 | 5 | 0 | Background peak ≤ 250 MB | Yes |
| 2026-11-27 | W1 | B1326 | 1326 | Fast | 1st | 108.5 | 55 / 107414 / 76 / 68 | 317 | 97 | 0 | Fast peak ≤ 400 MB | Yes |
| 2026-11-27 | W1 | B1326 | 1326 | Fast | 2nd | 105.8 | 58 / 104655 / 87 / 82 | 315 | 97 | 0 | Fast peak ≤ 400 MB | Yes |
| 2026-11-27 | W1 | B1326 | 1326 | Background | 1st | 185.0 | 52 / 183707 / 433 / 69 | 155 | 97 | 0 | Background peak ≤ 250 MB | Yes |
| — | Mac M1 | 1k | | Fast | 1st | | | | | | 1k cold Fast ≤ 60 s (M1 only); peak ≤ 400 MB | pending |
| — | Mac M1 | 1k | | Fast | 2nd | | | | | | peak ≤ 400 MB | pending |
| — | Mac M1 | 1k | | Background | 1st | | | | | | peak ≤ 250 MB | pending |

Throughput on W1 (encode phase, Fast):
- about 170 ms per image for 12 MP photos (decode-bound);
- about 80 ms per image for 1024 px and smaller images (encoder-bound), which
  is about 80 s per 1,000 images.

The §8 "1k images, cold, Fast ≤ 60 s" target applies to the Mac M1 only.

Background mode averaged 1.2–1.5 cores of CPU time per wall-clock second,
because one decode worker overlaps the single-threaded encoder. So ONNX Runtime
is honouring `with_intra_threads` (this is not an OpenMP build). On B1326, Fast
and Background produced identical groups.

### Mac M1 row: commands to run on the Mac

```
uv run scripts/export_onnx.py --out models/dinov3-vits16.onnx --fixtures fixtures/source
cargo build --release -p tampi-core --bin tampi-bench
./target/release/tampi-bench run <1k dataset> --out /tmp/fast-1.json
./target/release/tampi-bench run <1k dataset> --out /tmp/fast-2.json
./target/release/tampi-bench run <1k dataset> --mode background --out /tmp/bg.json
```

Copy each run's final `done:` line and the `timings_ms` block of its report into
the table. For a cold first run, reboot (or run `sudo purge`) before it.

## Gaps for M4

1. **Fast-mode peak memory on large photos: 784–811 MB vs ≤ 400 MB.** With 8
   workers, up to 8 full-resolution 12 MP decodes (about 36 MB of RGB8 each, plus
   decoder buffers) are alive at once. Small images stay at about 250 MB.
   Options: JPEG DCT-domain scaled decoding (decode at 1/2–1/8 straight to
   about 512 px), or a cap on concurrent full-size decodes that is below the
   worker count. Also, `decode::load_rgb` calls `to_rgb8()`, which copies even
   an image that is already RGB8, so each worker briefly holds two full-size
   buffers; `into_rgb8()` / `into_rgba8()` would avoid the copy.
2. **Background mode uses 1.2–1.5 cores, not 1.** The decode worker and the
   encoder run concurrently. If Background must be strictly one core, run
   decode and encode on the same thread in that mode (M4 also covers process
   priority).
3. **Report size grows with the square of group size.** Each group lists every
   member pair, so the 488-member B1326 group alone holds 118,828 pairs, and the
   report is 14.5 MB. At the calibrated Balanced preset (M1) the largest B1326
   group has 16 members and the report is 0.58 MB.
4. **Mac M1 1k numbers** are still to be recorded.

## Notes for M1 calibration

At the placeholder thresholds, the synthetic §9.1 photometric variants (exact
copy, JPEG q70, brightness ±10 %) group with their source by a wide margin
(cosine ≥ 0.996, Hamming ≤ 1). The geometric extremes are much closer to
`T_embed` on close-up leaf photos. These are cosine / Hamming scores to the
source, for three families:

| Variant | src05 | src12 | src13 |
|---|---|---|---|
| crop 8 % | 0.972 / 9 | 0.912 / 8 | 0.926 / 11 |
| rotate −3° | 0.929 / 6 | 0.910 / 7 | 0.923 / 7 |
| rotate +3° | 0.931 / 7 | 0.896 / 10 | 0.895 / 7 |
| translate 5 % | 0.954 / 21 | 0.867 / 17 | 0.886 / 15 |

The 44 fixtures are 3–6 shots each of 10 subjects (5 plants, 5 objects), so
the test writes each family into its own class folder; otherwise sibling shots
link variants back to their source. Judged that way, at the placeholder
thresholds:

- 17 of 176 geometric variants fail the direct pair test with their own source
  (cosine < 0.92 and Hamming > 4):
  - translate 5 % on src09, 11, 12, 13, 16, 17, 22, 23 and 31–34 (all four
    sachet shots);
  - crop 8 % on src12 and src17;
  - rotate −3° on src12;
  - rotate +3° on src12 and src13.
- 13 of 176 are not in their source's group at all: the src12 crop and both
  rotations, and translate 5 % on src09, 11, 12, 13, 22, 23 and 31–34. The
  other 4 reach the source only by chaining through another variant of the
  same photo.

Translate 5 % (filled with repeated edge pixels) causes most of the misses.

The strict §9.1 test (`every_synthetic_variant_groups_with_its_source`) is
`#[ignore]`d until M1 picks the presets from the real calibration set (§9.2).
Synthetic data is not used to choose thresholds. Before M1, decide which preset
§9.1 must pass at, and whether the synthetic artifacts (a 5 % strip of
repeated edge pixels, black rotation corners) stand for a real small camera
move.

**Resolved in M1:** §9.1 is judged at the Loose preset. It still fails there,
and the owner chose to keep the test ignored (see "§9.1 at Loose" below).

### Single-linkage chaining on real data (B1326)

On the Blast class, the placeholder thresholds put 1,000 of 1,326 images into
97 groups, and one group holds 488 images. Inside that group the median pair
cosine is 0.82 and the minimum is 0.52, and 98 % of its pairs are below 0.92.
Union-find joins images through chains of neighbours, not because they are
mutually similar. Field photos of one disease class are a dense,
look-alike set, exactly the hard-negative case §9.2 warns about. Inputs:

- **M1:** calibrate on same-class pairs from this kind of data. Done; see
  "Blast at Balanced" below.
- **M3:** flag or split chained groups. For example, cut a group's members by
  their similarity to the keeper, or require a minimum pairwise similarity.

## M1 — calibration, 2026-11-28, tampi 0.1.0

Machine W1 (as M0), release build, model `dinov3-vits16-cls-v1`.

### The calibration set

- **Source:** the RiceLeafDiseaseBD `Original images` folder, 6 classes (Blast,
  Brown spot, Healthy, Leaf smut, Rice Tungro, Sheath blight), 9,769 JPEGs at
  1024×1024 with no EXIF capture times. It is never committed or written to.
- **Labels:** 144 pairs, 105 `dup` and 39 `not_dup`, in `calibration/pairs.csv`.
  The owner labelled them in two rounds in the offline labelling page.
  `tampi-bench pairs-suggest` proposed both rounds and copied the 255 images
  involved to `calibration/images/` (gitignored). The dataset was unchanged
  after each round.
- **Round 1** (seed 42, 16 pairs per class, 96 pairs: 67 `dup`, 29 `not_dup`).
  Per class:
  - 8 *sequence* pairs: neighbours in natural file-name order, picked at random
    and chosen without the model;
  - 8 *look-alike* pairs: each image's most similar image at least 3 positions
    away, by descending cosine.

  All 29 negatives turned out to be 1–4 files apart. The look-alikes found
  bursts of repeat shots, not other sessions.
- **Round 2** (`--hard`, 8 pairs per class, 48 pairs, round-1 pairs excluded),
  added after the final review. Per class:
  - 4 *far look-alikes*: each image's most similar image at least 20 positions
    away. They gave 12 `dup` and 10 `not_dup`; these are the only negatives
    from other sessions.
  - 4 *hash-near* pairs: dHash Hamming ≤ 12 with cosine below Balanced, lowest
    Hamming first. All 26 are `dup`.
- **Bias:** look-alike pairs come from the model's own nearest neighbours, so
  duplicates the model scores low are under-represented and recall may be
  overestimated. The sequence pairs offset this. With 39 negatives, only 10 of
  them far apart, precision is a rough estimate: Balanced's 0.968 is 90 of 93
  pairs flagged.

### Presets

`tampi-bench calibrate --record docs/calibration.json`:

| Preset | T_embed | T_hash | Precision | Recall | F1 | TP | FP | FN | TN | Chained negatives |
|---|---|---|---|---|---|---|---|---|---|---|
| Strict | 0.985 | 4 | 1.000 | 0.695 | 0.820 | 73 | 0 | 32 | 39 | 0 |
| Balanced | 0.970 | 4 | 0.968 | 0.857 | 0.909 | 90 | 3 | 15 | 36 | 3 |
| Loose | 0.945 | 4 | 0.856 | 0.962 | 0.906 | 101 | 17 | 4 | 22 | 17 |
| Placeholder (0.92/4) | 0.920 | 4 | 0.824 | 0.981 | 0.896 | 103 | 22 | 2 | 17 | 22 |

The sweep scores every `T_embed` from 0.700 to 0.990 (step 0.005) against
every `T_hash` from 0 to 12 with the §6.4 rule (`cosine ≥ T_embed` or
`Hamming ≤ T_hash`).

The presets keep `T_hash` at 4 and calibrate `T_embed` only. §6.4 gives the
hash rule one job: catching exact and re-encoded copies. In the first
calibration (round 1 only, `T_hash` free), Balanced came out at 0.965 / 10,
with precision 0.955 and recall 0.940. On the full Blast class that hash
threshold linked clearly different leaves (cosine down to 0.45 at Hamming
7–10), which the labelled pairs could not show.

Among the points with `T_hash` = 4:
- **Balanced** is the highest-recall point with precision ≥ 0.95.
- **Strict** is the highest-recall point with zero false positives and
  `T_embed` at or above Balanced's.
- **Loose** is the highest-recall point with precision ≥ 0.85 and `T_embed` at
  or below Balanced's.

Ties go to higher precision, then higher `T_embed`. The full sweep (every
`T_hash`) is in `docs/calibration.json`, and a test keeps `presets.rs` equal to
it.

*Chained negatives* counts the `not_dup` pairs that end up in one group after
within-class union-find. It runs over the 255 calibration images only, not the
full classes, and it includes the direct false positives: at Balanced, the 3
chained negatives are the 3 false positives. A full-class count is left for M3.

SPEC §13 "precision ≥ 0.95 on the calibration set at Balanced": **met**,
0.968, with recall 0.857.

### imagededup comparison

`tampi-bench compare-imagededup` (imagededup 0.3.3, same 144 pairs):

| Method | Threshold | Precision | Recall | F1 | Encode s |
|---|---|---|---|---|---|
| Tampi Balanced | T_embed 0.970, T_hash 4 | 0.968 | 0.857 | 0.909 | 20.9 |
| Tampi best F1 | T_embed 0.965, T_hash 4 | 0.939 | 0.886 | 0.912 | 20.9 |
| imagededup PHash default | distance ≤ 10 | 1.000 | 0.743 | 0.852 | 30.5 |
| imagededup PHash best F1 | distance ≤ 20 | 0.932 | 0.914 | 0.923 | 30.5 |
| imagededup CNN default | cosine ≥ 0.900 | 0.824 | 0.981 | 0.896 | 9.6 |
| imagededup CNN best F1 | cosine ≥ 0.949 | 0.940 | 0.895 | 0.917 | 9.6 |

At the spec's precision floor (≥ 0.95), Tampi Balanced and PHash at its best
qualifying threshold (distance ≤ 16) tie: each finds 90 of 105 duplicates, at
precision 0.968. CNN finds 87 (cosine ≥ 0.962). PHash at distance ≤ 20 has the
best F1 (0.923), but at precision 0.932. At their defaults, PHash misses 27
duplicates and CNN's precision is 0.824.

- *Encode s* is the encode time over the 255 calibration images, with each
  tool's own default worker count (model loading excluded). Tampi runs in Fast
  mode.
- PHash's default is a pool of 8 worker processes, which has to start up on
  Windows. That probably accounts for much of its time, but it was not
  measured separately.
- CNN (MobileNetV3) is a much smaller network than DINOv3 ViT-S/16.
- Every threshold in this table, Tampi's presets included, was chosen on these
  same pairs, so all the numbers are optimistic. imagededup scored every pair.

### §9.1 at Loose

2026-12-18: with PHash ≤ 8 (see "PHash in place of dHash" below), 41 of 176 fall out at Loose and 57 at Balanced. 2026-12-12: on the shipped model (DINOv3, 160 px) and presets, at Loose (0.940 / 4) 73 of 176 geometric variants fall out of their source's group (35 translate 5 %, 14 crop 8 %, 13 rotate +3°, 11 rotate −3°). At Balanced (0.955 / 4) every photometric variant pairs with its source, but 106 of 176 geometric variants fall out of their source's group (40 translate, 24 crop, 22 rotate −3°, 20 rotate +3°). The record below is from M1.

The strict §9.1 test (`every_synthetic_variant_groups_with_its_source`) now
runs at Loose (0.945 / 4), and still fails: 34 of 176 geometric variants fall
out of their source's group.

- 18 are translate 5 %.
- 10 are crop 8 %.
- 6 are rotation ±3°.

At the first calibration's Loose (0.950 / 10), only 20 fell out, because
`T_hash` 10 caught many of them. The owner chose to keep the test ignored until
the shift-tolerant patch-token stage (Later). SPEC §13's synthetic criterion
stays open.

Minimum / median cosine of each variant to its source, over the 44 families:

| Variant | Min | Median |
|---|---|---|
| translate 5 % | 0.857 | 0.952 |
| rotate +3° | 0.895 | 0.959 |
| crop 8 % | 0.897 | 0.964 |
| rotate −3° | 0.910 | 0.962 |
| copy, JPEG q70, brightness ±10 % | ≥ 0.994 | ≥ 0.998 |

At the default (Balanced, 0.970 / 4), the photometric test passes. 110
geometric variants fail the direct pair test there, and 104 fall out of their
source's group.

### Blast at Balanced (B1326)

`tampi-bench run` on `Original images/Blast` at Balanced (0.970 / 4), Fast:
119.4 s, peak 317 MB.

- 112 groups hold 504 of 1,326 images. At 0.92 / 4 it was 97 groups holding
  1,000.
- The largest group has 16 images: median pair cosine 0.982, minimum 0.935. It
  was 488 images at 0.92 / 4, and 129 at the first calibration's 0.965 / 10.
  Chaining no longer dominates.
- 112 of the 930 links come from the hash rule alone, all at cosine ≥ 0.855.
- The report is 0.58 MB.

## Faster scans — 2026-12-12, tampi 0.1.0

Machine W1 (as M0), release build, Fast mode, `tampi-bench run` with no
cache, model `dinov3-vits16-cls-160-v1` (160 px input, JPEGs of 1,024 px or
more decoded at a reduced scale). Each folder was run three times with files
already in the OS cache. The first run is a warm-up and is dropped; the table
shows the mean of the other two. Spec:
`docs/superpowers/specs/2026-12-11-scan-speed-design.md`.

### Goals

| Goal | Before | After | Target | Result |
|---|---|---|---|---|
| 1. Blast, 1,326 photos of about 1 MP | 91.1 s | 52.7 s (1.7x) | 57 s required, 50 s wanted | required met; wanted missed by 2.7 s |
| 2. `series`, 130 photos, 12 to 18 MP | 23.3 s | 15.9 s (1.5x) | 5.8 s (4x) | missed by 10.1 s |
| 2. `vision`, 210 photos, 13 to 21 MP | 28.7 s | 15.4 s (1.9x) | 7.2 s (4x) | missed by 8.2 s |
| 2. `native24`, 130 photos, 24 MP | 30.2 s | 19.9 s (1.5x) | 7.6 s (4x) | missed by 12.3 s |
| 3. Scan again, nothing changed (Blast, 1,326 photos) | 91.1 s (first scan; no cache before) | 1.5 s | 3 s for 1,000 photos | met |
| 4. Duplicates caught at Balanced (144 labelled pairs) | 90 of 105, 3 false | 91 of 105, 4 false | at least 90, at most 4 false | met, and the disagreement check passed |
| 5. Peak memory, `series` | 867 MB | 471 MB | 400 MB | missed by 71 MB |
| 5. Peak memory, `vision` | 840 MB | 475 MB | 400 MB | missed by 75 MB |
| 5. Peak memory, `native24` | 1,297 to 1,475 MB | 1,005 MB | 400 MB | missed by 605 MB |

Peak memory is the highest of the three runs. Per-run values: Blast 220, 221
and 219 MB; `series` 373, 471 and 369 MB; `vision` 435, 475 and 469 MB;
`native24` 1,005, 999 and 965 MB. Blast's peak was 319 MB before.

Goal 2 is the owner's call at review; Goal 5 is reported to the owner. Both
are short by a wide margin on 12 MP and larger files. Blast's 134 groups are
the same at 160 px as in the spike (112 groups at 224 px).

Goal 3 is the Task 4 measurement: Blast with `--cache`, 55.2 s cold and 1.5 s
warm, 134 groups both times.

On the full rice scan of 9,769 photos (Fast, Balanced) the time went from
830.4 s to 506.5 s (1.6x) and the peak from 335 MB to 235 MB. The scan
found 978 groups, up from 831, which the disagreement check below speaks to.

### Scaled decoding

`tampi-bench` decode bench, one thread, ms per photo, full decode and shrink
against scaled decode and shrink (Rust, `jpeg-decoder`):

| Folder | Full | Scaled | Gain |
|---|---|---|---|
| `series` | 536.7 | 336.4 | 1.60x |
| `vision` | 248.7 | 104.5 | 2.38x |
| `native24` | 676.6 | 407.8 | 1.66x |

A second run on `series` gave 513.1 and 320.5 ms (1.60x). These are smaller
than the Pillow probe in the spec (2.2x, 4.0x, 1.8x), and end-to-end the gain
is smaller again. A standalone probe (jpeg-decoder 0.3.2, not the Tampi
pipeline) showed that every one of the 470 camera JPEGs took the scaled path,
with none falling back, including 22 progressive files in `native24`. A scaled
decode of one progressive 24 MP file peaks at 91 to 159 MB of working memory,
against about 23 MB for a baseline file. That is a lead for `native24`'s peak
(22 progressive files, 8 workers), not for `series` or `vision`, which are all
baseline JPEGs.

### Presets at 160 px

`tampi-bench calibrate` on the final pipeline, same 144 labelled pairs (105
`dup`, 39 `not_dup`), T_hash 4:

| Preset | T_embed (before) | T_embed | Precision | Recall | TP | FP |
|---|---|---|---|---|---|---|
| Strict | 0.985 | 0.970 | 1.000 | 0.752 | 79 | 0 |
| Balanced | 0.970 | 0.955 | 0.958 | 0.867 | 91 | 4 |
| Loose | 0.945 | 0.940 | 0.888 | 0.905 | 95 | 12 |

Before, at 224 px: Strict 73 TP and 0 FP, Balanced 90 TP and 3 FP, Loose 101
TP and 17 FP (see M1). The new Loose catches 6 fewer duplicates and makes 5
fewer false matches.

### Disagreement check

A fixed set of photo pairs flagged by one setup and not the other (224 px
Balanced against 160 px Balanced, rice dataset). Pairs only the old setup
flags: 944. Pairs only the new one flags: 2,638. The owner labelled 30 from
each, blind, sampled with seed 20261212. Record:
`calibration/disagreement-2026-12.csv`.

| Group | Real duplicates | Rate |
|---|---|---|
| Only the old setup flags | 28 of 30 | 0.933 |
| Only the new setup flags | 29 of 30 | 0.967 |

Pass: the new setup's extra pairs are at least as often real duplicates as
the ones it dropped.

### Thread split re-check

Fast mode's split of rayon workers and ONNX intra-op threads, as
`worker_threads` / `intra_threads` (this machine has 8 logical cores). Times are
the mean of two warm runs, after one warm-up run; peaks are the highest of the
three runs:

| Split | Blast | `vision` | Blast peak | `vision` peak |
|---|---|---|---|---|
| 8 / 8 (default) | 52.7 s | 15.4 s | 221 MB | 475 MB |
| 4 / 4 | 54.8 s | 15.7 s | 194 MB | 216 MB |
| 8 / 4 | 90.3 s | 21.8 s | 218 MB | 461 MB |

Neither split is 10% faster on both folders, so the default stays 8 / 8. 4 / 4
costs 4% on Blast and 2% on `vision`, and cuts `vision`'s peak memory by more
than half.

### Light mode

The 4 / 4 split added as a third mode, Light: half the logical cores for both
the rayon workers and ONNX intra-op threads, batch 8. Fast stays the default.
Measured with the Android emulator closed; an earlier attempt with it running
took up to 2.6 times as long and is not used. The 8 / 8 and 4 / 4 builds were
alternated run by run, so both saw the same background load. Times are the
mean of two runs after a warm-up; peaks are the highest of the three runs:

| Folder | Fast | Light | Change | Fast peak | Light peak |
|---|---|---|---|---|---|
| Blast | 53.4 s | 53.8 s | +1% | 220 MB | 195 MB |
| `series` | 16.5 s | 18.7 s | +13% | 493 MB | 262 MB |
| `vision` | 15.8 s | 15.6 s | -2% | 446 MB | 208 MB |
| `native24` | 20.0 s | 21.9 s | +10% | 1,135 MB | 681 MB |

With Light, `series` and `vision` meet Goal 5 (400 MB). `native24` is still
281 MB over.

Background on Blast, two runs: 120.1 s and 110.2 s (mean 115.2 s), peak
145 MB. The setup screen's time estimate uses 0.040, 0.041 and 0.087 s per
photo for Fast, Light and Background, from these Blast runs. Camera photos take
longer per photo, so the estimate is low for them.

## PHash in place of dHash — 2026-12-18, tampi 0.1.0

The hash rule now uses PHash (`image_hasher` DCT preprocessing, median, 8×8)
at `T_hash` 8, in place of dHash (`Gradient`, 8×8) at 4. Features version 2,
report version 2 and cache schema 2, so old caches and reports are not reused.
Model and `T_embed` values are unchanged. Measured on this Mac (Apple chip),
release build, Fast mode.

### Labelled pairs

`tampi-bench calibrate` on the same 144 pairs (105 `dup`, 39 `not_dup`). The
sweep chose the same `T_embed` values as before:

| Preset | Before (dHash ≤ 4) TP / FP | After (PHash ≤ 8) TP / FP | Precision | Recall | Chained negatives |
|---|---|---|---|---|---|
| Strict (0.970) | 79 / 0 | 83 / 0 | 1.000 | 0.790 | 2 (was 1) |
| Balanced (0.955) | 91 / 4 | 92 / 4 | 0.958 | 0.876 | 4 |
| Loose (0.940) | 95 / 12 | 95 / 12 | 0.888 | 0.905 | 13 |

Hash alone, without the model, for reference (TP / FP):

| Max distance | dHash | PHash |
|---|---|---|
| ≤ 4 | 53 / 0 | 45 / 0 |
| ≤ 8 | 72 / 1 | 72 / 0 |
| ≤ 10 | 79 / 1 | 78 / 1 |
| ≤ 16 | 88 / 5 | 91 / 3 |

PHash ≤ 16 alone matches the old Balanced on these pairs, but the pairs favour
hashes: the 26 round-2 *hash-near* pairs were picked by dHash ≤ 12. The full
class below shows why ≤ 16 is not used.

### Synthetic variants (§9.1)

Each of the 44 `fixtures/source` families in its own class. Geometric variants
(of 176) that are not in their source's group:

| Preset | dHash ≤ 4 | PHash ≤ 8 |
|---|---|---|
| Strict | 128 | 66 |
| Balanced | 106 | 57 (34 translate, 16 crop, 7 rotate) |
| Loose | 73 | 41 (28 translate, 9 crop, 4 rotate) |

No group mixed two families. The photometric variants (copy, JPEG q70,
brightness ±10 %) still pair with their source at every preset. The §9.1 test
stays ignored: 5 % shifts are the main gap.

### Full Blast class (1,326 photos)

`tampi-bench run --class Blast`:

| Preset | Photos grouped, before → after | Largest group, before → after |
|---|---|---|
| Strict | 440 → 571 | 15 → 16 |
| Balanced | 598 → 661 | 16 → 16 |
| Loose | 723 → 742 | 26 → 26 |

At Balanced, 13 of the links that only the hash makes have cosine below 0.85
(0.69 at the lowest). All 13 are 1 to 7 files apart. The 3 lowest
(`blast_1122`/`1126`, `597`/`602`, `1051`/`1058`) were checked by eye: each is
the same leaf and lesion, moved or zoomed a little, so a real duplicate that
the embedding scores low. The other 10 were not checked.

Hash-only links on the same class, as a chaining check (links with cosine
below 0.80, largest group):

| Hash rule | Links below 0.80 | Largest group |
|---|---|---|
| dHash ≤ 10 | 37 | 102 |
| dHash ≤ 16 | 1,254 | 509 |
| PHash ≤ 10 | 5 | 17 |
| PHash ≤ 16 | 204 | 259 |

### Speed

1.70 ms per image for dHash and 1.75 ms for PHash, on the 255 calibration
images after decoding (10 passes). The model takes about 40 ms per image, so
the change does not affect scan time.
