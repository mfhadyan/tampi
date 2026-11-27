# Benchmarks

Numbers from `tampi-bench run`, checked against SPEC §8. Reports stay outside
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
   report is 14.5 MB.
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

### Single-linkage chaining on real data (B1326)

On the Blast class, the placeholder thresholds put 1,000 of 1,326 images into
97 groups, and one group holds 488 images. Inside that group the median pair
cosine is 0.82 and the minimum is 0.52, and 98 % of its pairs are below 0.92.
Union-find joins images through chains of neighbours, not because they are
mutually similar. Field photos of one disease class are a dense,
look-alike set, exactly the hard-negative case §9.2 warns about. Inputs:

- **M1:** calibrate on same-class pairs from this kind of data.
- **M3:** flag or split chained groups. For example, cut a group's members by
  their similarity to the keeper, or require a minimum pairwise similarity.
