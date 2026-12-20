# Tampi

Tampi finds near-duplicate images in an ML image dataset and moves the extras to a separate folder for you to review. It is made for datasets laid out as one folder per class. It runs on your own computer, offline. Nothing is deleted, and Undo puts every file back.

![Setup, Scanning, Review and Done](docs/images/tour.gif)

Photos taken a second apart, re-saved copies and slightly cropped or brightened versions all count as near-duplicates. If they stay in a dataset, a model sees the same picture twice, and a train/test split can leak.

## Install

Get the installer from the [Releases page](https://github.com/mfhadyan/tampi/releases).

- Windows (64-bit): the `.exe` installer. It needs Windows 10 or 11.
- macOS (Apple chips): the `.dmg` file. It needs macOS 12 or later.
- Intel Macs: there is no installer. Build from source.

The model is bundled in both installers, so there is nothing else to download.

### First launch

The installers are not signed, so both systems warn you the first time.

- Windows: SmartScreen shows "Windows protected your PC". Choose More info, then Run anyway.
- macOS: open the app once, then go to System Settings, Privacy & Security, and choose Open Anyway.

## Using it

1. **Home.** Open a dataset folder, or drop one on the window. Each subfolder is a class. Photos are compared only with photos in the same class. Folders you opened before are listed under Recent.
2. **Setup.** Pick the classes, then four settings.
   - Sensitivity: Strict, Balanced or Loose. Balanced is the default.
   - Keep: which photo of a group stays. Highest resolution, sharpest, earliest or largest file.
   - Mode: Fast uses every core. Light uses half the cores and about half the peak memory, for up to 13% more time. Background uses one core.
   - Move to: by default a `_duplicates` folder next to the dataset.

   The footer shows the image count and an estimate of the time. The estimate is based on 1 MP photos, so it is low for camera photos.
3. **Scanning.** Shows progress and time left. You can Pause, Resume and Cancel. Closing the window loses the scan.
4. **Review.** Pairs to check come first, least similar first. For each pair you can keep both (K), swap which photo stays (S), or press Space to see the pair large, filling the window. A pair you have moved down past turns grey and says Reviewed, and the list shows how many of its pairs you have reviewed. Changing the sensitivity regroups at once, without a new scan, and clears those marks. Move N files moves everything marked Move.
5. **Done.** Shows how many files moved and where. Scan again looks at what is left, and a second pass finds more. Open folder opens the duplicates folder. Undo puts the files back, after asking.

![Review, with one pair selected: the original is kept and its brightened copy is moved](docs/images/review.png)

Tampi writes nothing inside your dataset folder. Moved files keep their class subfolder inside the duplicates folder, and the move log is in the duplicates folder, under `.tampi/`. Done's Undo only works until you leave that screen. After you leave Done, you can move the files back by hand from the duplicates folder: they keep their class subfolders, and the CSV log under `.tampi/` lists each original path. With a source build, `tampi-bench undo` does it for you; see [docs/cleanup.md](docs/cleanup.md).

## How well it works

The numbers below come from [docs/benchmarks.md](docs/benchmarks.md). The test machine is an Intel i7-6700HQ (4 cores, 8 threads) with 16 GB of RAM, running Windows 10, CPU only.

### Accuracy

The three presets were set on 144 photo pairs from the RiceLeafDiseaseBD dataset that the author labelled by hand (105 duplicates, 39 not). The pairs are the same ones the thresholds were chosen on, so these figures are optimistic.

| Preset | Precision | Recall |
|---|---|---|
| Strict | 1.000 | 0.790 |
| Balanced | 0.958 | 0.876 |
| Loose | 0.888 | 0.905 |

Precision is the share of flagged pairs that are real duplicates. Recall is the share of real duplicates that were flagged. At Balanced, 92 of the 105 duplicates were found, with 4 false matches.

### Speed

- The Blast class of RiceLeafDiseaseBD (1,326 photos of about 1 MP): the first scan takes 52.7 s in Fast mode. Scanning it again with nothing changed takes 1.5 s, because results are cached.
- The whole RiceLeafDiseaseBD dataset (9,769 photos): 506.5 s in Fast mode at Balanced, with a peak of 235 MB of memory.
- Background mode on Blast took 115.2 s on average, with a peak of 145 MB.

Camera photos are slower. This table is the Fast against Light comparison run (mean of two warm runs, peak of three) on three folders of phone and camera JPEGs:

| Folder | Fast | Light | Fast peak | Light peak |
|---|---|---|---|---|
| `series` (130 photos, 12 to 18 MP) | 16.5 s | 18.7 s | 493 MB | 262 MB |
| `vision` (210 photos, 13 to 21 MP) | 15.8 s | 15.6 s | 446 MB | 208 MB |
| `native24` (130 photos, 24 MP) | 20.0 s | 21.9 s | 1,135 MB | 681 MB |

Compared with the version before the speed work, these folders scan 1.5 to 1.9 times faster. The aim was 4 times. The peak memory of Fast mode on camera photos is 471 to 1,005 MB against a 400 MB goal (Light mode: 208 to 681 MB). Those figures come from the before and after run; the Fast peaks in the table above are from the later comparison run, so they differ.

### Against SPEC.md section 13

[SPEC.md](SPEC.md) lists the v1 acceptance criteria. Status:

- Met: precision of at least 0.95 at Balanced on the calibration pairs (0.958).
- Met: no dataset images are committed to the repository.
- Met: no code path deletes a file permanently. A test guards this.
- Met: every move writes a CSV log, and Undo restores the files.
- Met: it works fully offline.
- Met: it installs from installers built by CI.
- Not met: grouping every synthetic variant with its source (section 9.1). That test is still ignored. Exact copies, JPEG q70 re-saves and brightness changes group with their source. Shifted, rotated and cropped copies often do not: at Loose, 41 of 176 fall out of their source's group, and at Balanced, 57 do. Most of these are 5% shifts.
- Not met: the speed and memory goals for camera photos. Peak memory in Fast mode is 471 to 1,005 MB against a 400 MB goal (Light mode: 208 to 681 MB).
- Not tested: a machine with 4 GB of RAM.

## How it works

1. Tampi lists the images in each class (JPEG, PNG and WebP) and decodes each one once.
2. It shrinks the image to 160 by 160 pixels and runs it through DINOv3 ViT-S/16, a vision model, with ONNX Runtime on the CPU. The model gives a 384-number embedding for the image. It also computes a 64-bit perceptual hash (PHash), a fingerprint of the image's coarse light and dark shapes.
3. Within each class, two images are a match if the cosine similarity of their embeddings reaches the preset's threshold (0.970, 0.955 or 0.940), or if their hashes differ in at most 8 bits. The hash rule catches exact and re-saved copies, and many slightly shifted, cropped or rotated copies that the model scores too low.
4. Matches are joined into groups. One photo per group is kept, by the Keep rule, and the rest are marked Move.
5. Results are cached by path, size and modified time in the app's own data folder, never in your dataset.

The model and the matching run on your computer. The app does not use the network.

## Building from source

You need Rust (stable) and Node 24 or later with npm. On Windows you also need the Visual Studio C++ build tools and the WebView2 runtime. On macOS you need the Xcode command line tools.

The model is not in the repository. Download it from the model release:

```
gh release download model-dinov3-vits16-cls-160-v1 -p dinov3-vits16.onnx -D models
```

or take `dinov3-vits16.onnx` from that release's page on GitHub and put it in `models/`. Then:

```
npm ci
npm run tauri dev
```

Use `npm run tauri dev -- --release` for a real dataset. The plain command builds without optimisation and reads images about five times slower. [docs/app.md](docs/app.md) has the details, the manual checks and the command-line tools.

## Licenses

The code is under the MIT license ([LICENSE](LICENSE)). The bundled model is under the DINOv3 License ([LICENSE-DINOv3](LICENSE-DINOv3)), which is not MIT. That license does not allow use for military or warfare purposes, nuclear industries or applications, espionage, or guns and illegal weapons. Both texts are in the app, under Licenses on the Home screen.

## Credits

- [imagededup](https://github.com/idealo/imagededup) was the starting point, and Tampi's accuracy is compared with it in [docs/benchmarks.md](docs/benchmarks.md).
- [DINOv3](https://github.com/facebookresearch/dinov3), by Meta, is the model that turns each image into an embedding.
- RiceLeafDiseaseBD is the dataset the presets were calibrated and tested on. It is not included in this repository.
