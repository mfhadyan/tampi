# Case study: Tampi

Tampi is an offline desktop app that finds near-duplicate images in machine learning datasets and moves the extras aside for review.

![Setup, Scanning, Review and Done](images/tour.gif)

## The problem

Image datasets often hold several versions of the same picture: burst shots, re-saved copies, small crops, changes in brightness. If one copy lands in the training set and another in the test set, the test score looks better than it should.

Comparing files byte for byte finds none of these, because every copy has different bytes. Comparing by eye does not scale: a class of 1,326 photos has 878,475 possible pairs.

## What it does

You open a folder with one subfolder per class. Tampi compares the photos inside each class, groups the ones that match, and suggests which photo of each group to keep. You check the suggestions, starting with the least certain, and then move the extras to a separate folder.

| Part | Choice |
|---|---|
| Matching | DINOv3 ViT-S/16 embeddings and a 64-bit perceptual hash |
| Model runtime | ONNX Runtime, on the CPU |
| Core and command-line tool | Rust |
| Desktop app | Tauri and Svelte |
| Installers | Windows (64-bit) and macOS (Apple chips), built by CI |

## Three decisions

### Two ways to match

The vision model and the hash fail on different photos. The model recognises two shots of the same leaf, but can score a slightly shifted copy too low. The hash catches many of those, and costs almost nothing to compute. A pair counts as a match if either one agrees.

Changing the hash from a difference hash to a perceptual hash cut the number of altered copies that Balanced missed from 106 to 57 of 176 in a synthetic test. On the hand-labelled pairs, the false matches stayed at 4.

### Log every move before making it

The app moves files that people may not have another copy of, so the worst failure is a file that has moved with no record of where it came from.

Tampi writes each move to a log and forces that line onto the disk before it renames the file. If the app is killed or the power goes out, the log can list a move that never happened, which Undo can detect. It cannot miss a move that did happen, unless the drive itself ignores the request to save.

This is slower: moving 2,000 small files took 9 to 11 seconds on a Windows laptop, instead of 1 to 3. Moving files is rare and losing track of them is serious, so I kept it.

### Show the uncertain pairs first

No threshold is right for every dataset. Review opens on the least similar pairs, where mistakes are most likely, and changing the sensitivity regroups the photos at once without a new scan.

## Results

- **Accuracy:** 95.8% precision and 87.6% recall at the default setting, on 144 hand-labelled pairs of rice leaf photos. The thresholds were chosen on those same pairs, so the figures are optimistic.
- **Speed:** 9,769 photos of about 1 MP in 506.5 seconds on a laptop with an Intel i7-6700HQ and no GPU in use. The peak memory was 235 MB.
- **Repeat scans:** 1.5 seconds instead of 52.7 for a class of 1,326 photos, because results are cached.

The full measurements are in [benchmarks.md](benchmarks.md).

## What is not solved

- Shifted, cropped and rotated copies are still missed often: 57 of 176 in the synthetic test at the default setting.
- The accuracy has not been measured on a separate set of labelled photos. That is the most useful next step.
- Camera photos of 12 to 24 MP use more memory than the 400 MB goal: 471 to 1,005 MB in Fast mode.
- The installers are not signed, so Windows and macOS show a warning the first time.
