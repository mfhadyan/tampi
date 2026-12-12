//! `run`: scan → decode/features (rayon pool) → encode (calling thread) →
//! compare → group → report.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::cache::FeatureCache;
use crate::compare::{Thresholds, find_candidates};
use crate::decode::{decode_bytes, read_file};
use crate::encoder::{Embedding, Encoder, cosine};
use crate::features::{TimestampSource, dhash, hamming, sharpness, timestamp};
use crate::group::group;
use crate::preprocess::to_input_tensor;
use crate::report::{Group, ImageRecord, PairScore, REPORT_VERSION, RunReport, RunSettings, Timings, dhash_hex};
use crate::scan::{ClassInfo, ImageEntry, SkipReason, SkippedFile, scan};
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Fast,
    /// Half the cores: about half the peak memory for up to 13% more time (docs/benchmarks.md).
    Light,
    Background,
}

fn logical_cores() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

impl Mode {
    /// Rayon threads for read/decode/features.
    pub fn worker_threads(self) -> usize {
        match self {
            Mode::Fast => logical_cores(),
            Mode::Light => (logical_cores() / 2).max(1),
            Mode::Background => 1,
        }
    }

    /// ONNX Runtime intra-op threads.
    pub fn intra_threads(self) -> usize {
        match self {
            Mode::Fast => logical_cores(),
            Mode::Light => (logical_cores() / 2).max(1),
            Mode::Background => 1,
        }
    }

    pub fn batch_size(self) -> usize {
        match self {
            Mode::Fast | Mode::Light => 8,
            Mode::Background => 1,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RunConfig {
    pub root: PathBuf,
    pub classes: Option<Vec<String>>,
    pub thresholds: Thresholds,
    pub cross_class: bool,
    pub mode: Mode,
    /// SQLite file that keeps features between runs; `None` scans cold.
    pub cache: Option<PathBuf>,
}

/// Bump whenever decoding, preprocessing or the stored feature values change.
pub const FEATURES_VERSION: u32 = 1;

/// Names what a cached row was computed with: the model plus the feature code.
pub fn features_id(model_id: &str) -> String {
    format!("{model_id}+features-v{FEATURES_VERSION}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Scan,
    Encode,
    Compare,
    Group,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub phase: Phase,
    pub done: usize,
    pub total: usize,
    /// `rel_path` of the image whose embedding was just stored; `None` on every other event.
    pub last: Option<String>,
}

/// What the decode workers produce for one image. Only the ≤512 px features
/// and the 160 tensor leave the worker; bytes and full-size pixels are dropped.
struct Analyzed {
    width: u32,
    height: u32,
    sharpness: f32,
    dhash: u64,
    timestamp: i64,
    timestamp_source: TimestampSource,
    tensor: Vec<f32>,
}

/// One image's outcome from the decode workers.
type Outcome = std::result::Result<Analyzed, SkipReason>;

fn analyze(entry: &ImageEntry) -> Outcome {
    let bytes = read_file(&entry.abs_path).map_err(|e| SkipReason::Unreadable(e.to_string()))?;
    let (timestamp, timestamp_source) = timestamp(&bytes, entry.mtime);
    let decoded = decode_bytes(&bytes).map_err(|e| match e {
        Error::Decode(msg) => SkipReason::DecodeFailed(msg),
        other => SkipReason::DecodeFailed(other.to_string()),
    })?;
    drop(bytes);
    Ok(Analyzed {
        width: decoded.width,
        height: decoded.height,
        sharpness: sharpness(&decoded.small),
        dhash: dhash(&decoded.small),
        timestamp,
        timestamp_source,
        tensor: to_input_tensor(&decoded.small),
    })
}

fn ms_since(t: Instant) -> u64 {
    t.elapsed().as_millis() as u64
}

fn worker_pool(mode: Mode) -> Result<rayon::ThreadPool> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(mode.worker_threads())
        .build()
        .map_err(|e| Error::Io { path: PathBuf::new(), source: std::io::Error::other(e) })
}

/// Everything Tampi computes for one decoded image.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageFeatures {
    pub width: u32,
    pub height: u32,
    pub sharpness: f32,
    pub dhash: u64,
    pub timestamp: i64,
    pub timestamp_source: TimestampSource,
    pub embedding: Embedding,
}

/// One image's features, or why it was skipped.
pub type FeatureResult = std::result::Result<ImageFeatures, SkipReason>;

/// Decode, featurize and encode `entries`; the output is index-aligned with them.
///
/// A rayon pool of `mode.worker_threads()` reads, decodes and featurizes
/// images and sends them through a channel bounded at `2 * batch_size`; the
/// calling thread batches the tensors into `encoder`. Emits [`Phase::Encode`]
/// progress. Setting `cancel` stops at the next image and returns
/// [`Error::Cancelled`]; while `pause` is set, encoding holds (cancel still wins).
pub fn extract_features(
    entries: &[ImageEntry],
    encoder: &mut dyn Encoder,
    mode: Mode,
    on_progress: &dyn Fn(Progress),
    cancel: &AtomicBool,
    pause: &AtomicBool,
) -> Result<Vec<FeatureResult>> {
    extract_features_cached(entries, encoder, mode, None, on_progress, cancel, pause)
}

fn features_of(a: &Analyzed, embedding: Embedding) -> ImageFeatures {
    ImageFeatures {
        width: a.width,
        height: a.height,
        sharpness: a.sharpness,
        dhash: a.dhash,
        timestamp: a.timestamp,
        timestamp_source: a.timestamp_source,
        embedding,
    }
}

/// [`extract_features`] that serves unchanged files from `cache` and stores each flushed batch.
/// A cache write error only stops caching for the rest of the scan.
fn extract_features_cached(
    entries: &[ImageEntry],
    encoder: &mut dyn Encoder,
    mode: Mode,
    cache: Option<&mut FeatureCache>,
    on_progress: &dyn Fn(Progress),
    cancel: &AtomicBool,
    pause: &AtomicBool,
) -> Result<Vec<FeatureResult>> {
    if cancel.load(Ordering::SeqCst) {
        return Err(Error::Cancelled);
    }
    let total = entries.len();
    let batch_size = mode.batch_size().max(1);
    let pool = worker_pool(mode)?;

    let mut cache = cache;
    let mut cached: Vec<Option<ImageFeatures>> = match cache.as_deref() {
        Some(c) => entries.iter().map(|e| c.get(e)).collect(),
        None => vec![None; total],
    };
    let misses: Vec<usize> = (0..total).filter(|&i| cached[i].is_none()).collect();
    let hits = total - misses.len();
    let misses = &misses;

    let mut analyzed: Vec<Option<Outcome>> = (0..total).map(|_| None).collect();
    let mut embeddings: Vec<Option<Embedding>> = vec![None; total];
    let stop = AtomicBool::new(false);
    let mut encode_error: Option<Error> = None;
    let mut cancelled = false;

    on_progress(Progress { phase: Phase::Encode, done: 0, total, last: None });
    if hits > 0 {
        on_progress(Progress { phase: Phase::Encode, done: hits, total, last: None });
    }
    std::thread::scope(|s| {
        let (tx, rx) = crossbeam_channel::bounded::<(usize, Outcome)>(2 * batch_size);
        let stop = &stop;
        let pool = &pool;
        s.spawn(move || {
            pool.install(|| {
                misses.par_iter().for_each_with(tx, |tx, &i| {
                    if stop.load(Ordering::SeqCst) || cancel.load(Ordering::SeqCst) {
                        return;
                    }
                    // A send error means the consumer stopped; nothing to do.
                    let _ = tx.send((i, analyze(&entries[i])));
                });
            });
        });

        let mut handled = hits;
        let mut batch_ids: Vec<usize> = Vec::with_capacity(batch_size);
        let mut batch: Vec<Vec<f32>> = Vec::with_capacity(batch_size);
        let mut flush = |batch_ids: &mut Vec<usize>,
                         batch: &mut Vec<Vec<f32>>,
                         handled: &mut usize,
                         analyzed: &[Option<Outcome>],
                         cache: &mut Option<&mut FeatureCache>|
         -> Result<()> {
            if batch.is_empty() {
                return Ok(());
            }
            let out = encoder.encode_batch(batch)?;
            if out.len() != batch.len() {
                return Err(Error::Model(format!(
                    "encoder returned {} embeddings for {} inputs",
                    out.len(),
                    batch.len()
                )));
            }
            for (&i, e) in batch_ids.iter().zip(out) {
                embeddings[i] = Some(e);
            }
            if let Some(c) = cache.as_deref_mut() {
                let feats: Vec<(&ImageEntry, ImageFeatures)> = batch_ids
                    .iter()
                    .filter_map(|&i| match (&analyzed[i], embeddings[i]) {
                        (Some(Ok(a)), Some(e)) => Some((&entries[i], features_of(a, e))),
                        _ => None,
                    })
                    .collect();
                let rows: Vec<(&ImageEntry, &ImageFeatures)> = feats.iter().map(|(en, f)| (*en, f)).collect();
                if c.put(&rows).is_err() {
                    *cache = None;
                }
            }
            *handled += batch.len();
            batch_ids.clear();
            batch.clear();
            Ok(())
        };

        for (i, mut res) in rx.iter() {
            while pause.load(Ordering::SeqCst) && !cancel.load(Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            if cancel.load(Ordering::SeqCst) {
                cancelled = true;
                break;
            }
            match &mut res {
                Ok(a) => {
                    batch_ids.push(i);
                    batch.push(std::mem::take(&mut a.tensor));
                }
                Err(_) => {
                    handled += 1;
                    on_progress(Progress { phase: Phase::Encode, done: handled, total, last: None });
                }
            }
            analyzed[i] = Some(res);
            if batch.len() >= batch_size {
                let last = batch_ids.last().map(|&j| entries[j].rel_path.clone());
                if let Err(e) = flush(&mut batch_ids, &mut batch, &mut handled, &analyzed, &mut cache) {
                    encode_error = Some(e);
                    break;
                }
                on_progress(Progress { phase: Phase::Encode, done: handled, total, last });
            }
            if cancel.load(Ordering::SeqCst) {
                cancelled = true;
                break;
            }
        }
        if !cancelled && encode_error.is_none() {
            let last = batch_ids.last().map(|&j| entries[j].rel_path.clone());
            match flush(&mut batch_ids, &mut batch, &mut handled, &analyzed, &mut cache) {
                Ok(()) => on_progress(Progress { phase: Phase::Encode, done: handled, total, last }),
                Err(e) => encode_error = Some(e),
            }
        }
        // Unblock and stop the producers before the scope joins them.
        stop.store(true, Ordering::SeqCst);
        drop(rx);
    });
    if let Some(e) = encode_error {
        return Err(e);
    }
    if cancelled || cancel.load(Ordering::SeqCst) {
        return Err(Error::Cancelled);
    }

    entries
        .iter()
        .enumerate()
        .map(|(i, entry)| match analyzed[i].take() {
            _ if cached[i].is_some() => Ok(Ok(cached[i].take().expect("checked"))),
            Some(Ok(a)) => {
                let Some(embedding) = embeddings[i] else {
                    return Err(Error::Model(format!("no embedding for {}", entry.rel_path)));
                };
                Ok(Ok(features_of(&a, embedding)))
            }
            Some(Err(reason)) => Ok(Err(reason)),
            None => Err(Error::Cancelled),
        })
        .collect()
}

/// The expensive half of a run: every image's features, ready to compare at any thresholds.
#[derive(Debug, Clone)]
pub struct Extracted {
    pub root: PathBuf,
    pub model_id: String,
    pub mode: Mode,
    /// Every class the scan found, with counts.
    pub classes: Vec<ClassInfo>,
    /// The selected classes.
    pub included: Vec<String>,
    /// Dense, scan order.
    pub images: Vec<ImageRecord>,
    pub embeddings: Vec<Embedding>,
    pub hashes: Vec<u64>,
    pub skipped: Vec<SkippedFile>,
    pub scan_ms: u64,
    pub encode_ms: u64,
}

/// Scan `config.root` and [`extract_features`]; uses only `root`, `classes`, `mode` and `cache` of `config`.
/// Setting `cancel` returns [`Error::Cancelled`]; `pause` holds encoding.
pub fn extract(
    config: &RunConfig,
    encoder: &mut dyn Encoder,
    on_progress: &dyn Fn(Progress),
    cancel: &AtomicBool,
    pause: &AtomicBool,
) -> Result<Extracted> {
    if cancel.load(Ordering::SeqCst) {
        return Err(Error::Cancelled);
    }
    // Recorded absolute, so a later `plan` run from another folder still finds the dataset.
    let root = std::path::absolute(&config.root).map_err(|source| Error::Io { path: config.root.clone(), source })?;

    // Scan.
    let t_scan = Instant::now();
    on_progress(Progress { phase: Phase::Scan, done: 0, total: 1, last: None });
    let scanned = scan(&config.root, config.classes.as_deref())?;
    on_progress(Progress { phase: Phase::Scan, done: 1, total: 1, last: None });
    let scan_ms = ms_since(t_scan);

    // Decode + encode.
    let t_encode = Instant::now();
    let mut cache = config.cache.as_deref().and_then(|p| FeatureCache::open(p, &features_id(encoder.model_id())).ok());
    let features =
        extract_features_cached(&scanned.images, encoder, config.mode, cache.as_mut(), on_progress, cancel, pause)?;
    if let Some(c) = cache.as_mut() {
        let _ = c.prune_missing(&root);
    }
    let encode_ms = ms_since(t_encode);

    // Dense images in scan order; decode failures join the scan skips.
    let mut skipped = scanned.skipped.clone();
    let mut images = Vec::new();
    let mut embeddings = Vec::new();
    let mut hashes = Vec::new();
    for (entry, result) in scanned.images.iter().zip(features) {
        match result {
            Ok(f) => {
                images.push(ImageRecord {
                    id: images.len(),
                    class: entry.class.clone(),
                    rel_path: entry.rel_path.clone(),
                    width: f.width,
                    height: f.height,
                    file_size: entry.file_size,
                    sharpness: f.sharpness,
                    timestamp: f.timestamp,
                    timestamp_source: f.timestamp_source,
                    dhash: dhash_hex(f.dhash),
                });
                embeddings.push(f.embedding);
                hashes.push(f.dhash);
            }
            Err(reason) => skipped.push(SkippedFile { rel_path: entry.rel_path.clone(), reason }),
        }
    }
    skipped.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

    let included: Vec<String> = scanned
        .classes
        .iter()
        .map(|c| c.name.clone())
        .filter(|name| config.classes.as_ref().is_none_or(|sel| sel.contains(name)))
        .collect();

    Ok(Extracted {
        root,
        model_id: encoder.model_id().to_string(),
        mode: config.mode,
        classes: scanned.classes,
        included,
        images,
        embeddings,
        hashes,
        skipped,
        scan_ms,
        encode_ms,
    })
}

impl Extracted {
    /// Compare and group at `thresholds`; emits Compare and Group progress. Never touches the encoder.
    pub fn report(
        &self,
        thresholds: Thresholds,
        cross_class: bool,
        on_progress: &dyn Fn(Progress),
    ) -> Result<RunReport> {
        let images = &self.images;
        let dense_embeddings = &self.embeddings;
        let hashes = &self.hashes;

        // Compare.
        let pool = worker_pool(self.mode)?;
        let t_compare = Instant::now();
        on_progress(Progress { phase: Phase::Compare, done: 0, total: 1, last: None });
        let mut class_names: Vec<&str> = Vec::new();
        let class_ids: Vec<u32> = images
            .iter()
            .map(|img| match class_names.iter().position(|c| *c == img.class) {
                Some(p) => p as u32,
                None => {
                    class_names.push(&img.class);
                    (class_names.len() - 1) as u32
                }
            })
            .collect();
        let candidates =
            pool.install(|| find_candidates(dense_embeddings, hashes, &class_ids, cross_class, thresholds));
        on_progress(Progress { phase: Phase::Compare, done: 1, total: 1, last: None });
        let compare_ms = ms_since(t_compare);

        // Group.
        let t_group = Instant::now();
        on_progress(Progress { phase: Phase::Group, done: 0, total: 1, last: None });
        let groups: Vec<Group> = group(images.len(), &candidates)
            .into_iter()
            .enumerate()
            .map(|(id, members)| {
                let mut classes: Vec<String> = members.iter().map(|&m| images[m].class.clone()).collect();
                classes.sort();
                classes.dedup();
                let mut pairs = Vec::new();
                for (k, &a) in members.iter().enumerate() {
                    for &b in &members[k + 1..] {
                        pairs.push(PairScore {
                            a,
                            b,
                            cosine: cosine(&dense_embeddings[a], &dense_embeddings[b]),
                            hamming: hamming(hashes[a], hashes[b]),
                        });
                    }
                }
                Group { id, cross_class: classes.len() > 1, classes, members, pairs }
            })
            .collect();
        on_progress(Progress { phase: Phase::Group, done: 1, total: 1, last: None });
        let group_ms = ms_since(t_group);

        Ok(RunReport {
            report_version: REPORT_VERSION,
            tampi_version: env!("CARGO_PKG_VERSION").to_string(),
            model_id: self.model_id.clone(),
            root: self.root.to_string_lossy().into_owned(),
            settings: RunSettings { thresholds, cross_class, mode: self.mode, classes: self.included.clone() },
            classes: self.classes.clone(),
            images: self.images.clone(),
            groups,
            skipped: self.skipped.clone(),
            timings_ms: Timings {
                scan: self.scan_ms,
                encode: self.encode_ms,
                compare: compare_ms,
                group: group_ms,
                total: self.scan_ms + self.encode_ms + compare_ms + group_ms,
            },
        })
    }
}

/// Run the whole M0 pipeline over `config.root`: [`extract`], then compare and group.
/// Setting `cancel` returns [`Error::Cancelled`].
pub fn run(
    config: &RunConfig,
    encoder: &mut dyn Encoder,
    on_progress: &dyn Fn(Progress),
    cancel: &AtomicBool,
) -> Result<RunReport> {
    let t_total = Instant::now();
    let extracted = extract(config, encoder, on_progress, cancel, &AtomicBool::new(false))?;
    let mut report = extracted.report(config.thresholds, config.cross_class, on_progress)?;
    report.timings_ms.total = ms_since(t_total);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;
    use crate::encoder::GridEncoder;
    use crate::report::PairScore;
    use crate::scan::{SkipReason, SkippedFile};
    use crate::test_util::*;
    use image::RgbImage;
    use std::path::Path;
    use std::sync::{Mutex, atomic::Ordering};

    fn cfg(root: &Path) -> RunConfig {
        RunConfig {
            root: root.into(),
            classes: None,
            // M0's thresholds: these tests are about GridEncoder behaviour, not calibrated values.
            thresholds: Thresholds { embed: 0.92, hash: 4 },
            cross_class: false,
            mode: Mode::Fast,
            cache: None,
        }
    }
    fn run_grid(c: &RunConfig) -> Result<RunReport> {
        run(c, &mut GridEncoder, &|_| {}, &AtomicBool::new(false))
    }
    fn groups_as_paths(r: &RunReport) -> Vec<Vec<String>> {
        r.groups.iter().map(|g| g.members.iter().map(|&i| r.images[i].rel_path.clone()).collect()).collect()
    }
    // Distinct test images.
    fn img_a() -> RgbImage {
        scene(320, 240)
    }
    fn img_b() -> RgbImage {
        image::imageops::flip_horizontal(&img_a())
    }
    fn img_c() -> RgbImage {
        checker(320, 240, 40)
    }

    #[test]
    fn groups_exact_copies_within_class() {
        let d = tempfile::tempdir().unwrap();
        let a = scene(320, 240);
        write_png(d.path(), "a/one.png", &a);
        write_png(d.path(), "a/one_copy.png", &a);
        write_png(d.path(), "a/two.png", &image::imageops::flip_horizontal(&a));
        let r = run_grid(&cfg(d.path())).unwrap();
        assert_eq!(groups_as_paths(&r), vec![vec!["a/one.png", "a/one_copy.png"]]);
        assert_eq!(r.groups[0].pairs, vec![PairScore { a: 0, b: 1, cosine: r.groups[0].pairs[0].cosine, hamming: 0 }]);
        assert!(!r.groups[0].cross_class);
        assert_eq!((r.images.len(), r.model_id.as_str()), (3, "grid-v1"));
    }

    #[test]
    fn corrupt_file_is_skipped_and_run_continues() {
        let d = tempfile::tempdir().unwrap();
        write_png(d.path(), "a/one.png", &img_a());
        write_png(d.path(), "a/one_copy.png", &img_a());
        std::fs::write(d.path().join("a/broken.jpg"), b"garbage").unwrap();
        let r = run_grid(&cfg(d.path())).unwrap();
        assert_eq!(r.images.len(), 2);
        assert_eq!(r.skipped.len(), 1, "{:?}", r.skipped);
        assert!(matches!(
            &r.skipped[0],
            SkippedFile { rel_path, reason: SkipReason::DecodeFailed(_) } if rel_path == "a/broken.jpg"
        ));
        assert_eq!(r.groups.len(), 1);
    }

    #[test]
    fn cross_class_groups_only_when_enabled() {
        let d = tempfile::tempdir().unwrap();
        write_png(d.path(), "a/x.png", &img_a());
        write_png(d.path(), "b/x.png", &img_a());
        assert!(run_grid(&cfg(d.path())).unwrap().groups.is_empty());
        let r = run_grid(&RunConfig { cross_class: true, ..cfg(d.path()) }).unwrap();
        assert_eq!(r.groups.len(), 1);
        assert!(r.groups[0].cross_class);
        assert_eq!(r.groups[0].classes, vec!["a", "b"]);
    }

    #[test]
    fn class_selection_is_respected() {
        let d = tempfile::tempdir().unwrap();
        write_png(d.path(), "a/x.png", &img_a());
        write_png(d.path(), "a/x2.png", &img_a());
        write_png(d.path(), "b/y.png", &img_c());
        let r = run_grid(&RunConfig { classes: Some(vec!["b".into()]), ..cfg(d.path()) }).unwrap();
        let paths: Vec<&str> = r.images.iter().map(|i| i.rel_path.as_str()).collect();
        assert_eq!(paths, vec!["b/y.png"]);
        assert!(r.groups.is_empty());
        let counts: Vec<(&str, usize)> = r.classes.iter().map(|c| (c.name.as_str(), c.image_count)).collect();
        assert_eq!(counts, vec![("a", 2), ("b", 1)]);
        assert_eq!(r.settings.classes, vec!["b"]);
    }

    #[test]
    fn background_mode_gives_same_groups_as_fast() {
        let d = tempfile::tempdir().unwrap();
        write_png(d.path(), "a/one.png", &img_a());
        write_png(d.path(), "a/one_copy.png", &img_a());
        write_png(d.path(), "a/two.png", &img_b());
        write_png(d.path(), "a/three.png", &img_c());
        write_png(d.path(), "a/three_copy.png", &img_c());
        write_png(d.path(), "b/four.png", &img_a());
        let expected = vec![vec!["a/one.png", "a/one_copy.png"], vec!["a/three.png", "a/three_copy.png"]];
        for mode in [Mode::Fast, Mode::Light, Mode::Background] {
            let r = run_grid(&RunConfig { mode, ..cfg(d.path()) }).unwrap();
            assert_eq!(groups_as_paths(&r), expected, "{mode:?}");
            assert_eq!(r.settings.mode, mode);
        }
    }

    #[test]
    fn empty_root_gives_empty_report() {
        let d = tempfile::tempdir().unwrap();
        let r = run_grid(&cfg(d.path())).unwrap();
        assert!(r.images.is_empty() && r.groups.is_empty() && r.classes.is_empty());
    }

    #[test]
    fn cancel_before_start_returns_cancelled() {
        let d = tempfile::tempdir().unwrap();
        assert!(matches!(
            run(&cfg(d.path()), &mut GridEncoder, &|_| {}, &AtomicBool::new(true)),
            Err(Error::Cancelled)
        ));
    }

    #[test]
    fn cancel_during_encode_stops_cleanly() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..20 {
            write_png(d.path(), &format!("a/{i:02}.png"), &img_a());
        }
        let cancel = AtomicBool::new(false);
        let on_progress = |p: Progress| {
            if p.phase == Phase::Encode && p.done >= 2 {
                cancel.store(true, Ordering::SeqCst);
            }
        };
        assert!(matches!(run(&cfg(d.path()), &mut GridEncoder, &on_progress, &cancel), Err(Error::Cancelled)));
    }

    #[test]
    fn progress_reaches_total_and_phases_are_ordered() {
        let d = tempfile::tempdir().unwrap();
        write_png(d.path(), "a/1.png", &img_a());
        write_png(d.path(), "a/2.png", &img_b());
        write_png(d.path(), "a/3.png", &img_c());
        let events = Mutex::new(Vec::new());
        run(&cfg(d.path()), &mut GridEncoder, &|p| events.lock().unwrap().push(p), &AtomicBool::new(false)).unwrap();
        let events = events.into_inner().unwrap();
        let mut phases = Vec::new();
        for e in &events {
            if !phases.contains(&e.phase) {
                phases.push(e.phase);
            }
        }
        assert_eq!(phases, vec![Phase::Scan, Phase::Encode, Phase::Compare, Phase::Group]);
        let last_encode = events.iter().rev().find(|e| e.phase == Phase::Encode).unwrap();
        assert_eq!((last_encode.done, last_encode.total), (3, 3));
    }

    #[test]
    fn extract_features_is_index_aligned_and_reports_skips() {
        let d = tempfile::tempdir().unwrap();
        write_png(d.path(), "a/1.png", &img_a());
        std::fs::write(d.path().join("a/2.jpg"), b"garbage").unwrap();
        write_png(d.path(), "a/3.png", &img_c());
        let entries = crate::scan::scan(d.path(), None).unwrap().images;
        let out = extract_features(
            &entries,
            &mut GridEncoder,
            Mode::Fast,
            &|_| {},
            &AtomicBool::new(false),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(out.len(), 3);
        assert!(matches!(out[1], Err(SkipReason::DecodeFailed(_))));
        let want = GridEncoder.encode_batch(&[to_input_tensor(&img_a())]).unwrap()[0];
        assert!(cosine(&out[0].as_ref().unwrap().embedding, &want) > 0.9999);
        assert_eq!(out[2].as_ref().unwrap().width, 320);
    }

    #[test]
    fn extract_features_on_no_entries_is_empty() {
        let out = extract_features(
            &[],
            &mut GridEncoder,
            Mode::Background,
            &|_| {},
            &AtomicBool::new(false),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(out.is_empty());
    }

    fn png_entries(n: usize) -> (tempfile::TempDir, Vec<ImageEntry>) {
        let d = tempfile::tempdir().unwrap();
        for i in 1..=n {
            write_png(d.path(), &format!("a/{i}.png"), &img_a());
        }
        let entries = crate::scan::scan(d.path(), None).unwrap().images;
        (d, entries)
    }

    #[test]
    fn encode_progress_names_the_last_finished_image() {
        let (_d, entries) = png_entries(3);
        let events = Mutex::new(Vec::new());
        let no = AtomicBool::new(false);
        extract_features(&entries, &mut GridEncoder, Mode::Background, &|p| events.lock().unwrap().push(p), &no, &no)
            .unwrap();
        let events = events.into_inner().unwrap();
        let mut lasts: Vec<String> = events.iter().filter(|e| e.done > 0).filter_map(|e| e.last.clone()).collect();
        lasts.sort();
        assert_eq!(lasts, vec!["a/1.png", "a/2.png", "a/3.png"]);
        assert!(events.iter().filter(|e| e.done == 0).all(|e| e.last.is_none()));
    }

    #[test]
    fn pause_holds_encoding_until_resumed() {
        let (_d, entries) = png_entries(20);
        let pause = AtomicBool::new(true);
        let cancel = AtomicBool::new(false);
        let max_done = std::sync::atomic::AtomicUsize::new(0);
        let out = std::thread::scope(|s| {
            let h = s.spawn(|| {
                extract_features(
                    &entries,
                    &mut GridEncoder,
                    Mode::Fast,
                    &|p| {
                        max_done.fetch_max(p.done, Ordering::SeqCst);
                    },
                    &cancel,
                    &pause,
                )
            });
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert_eq!(max_done.load(Ordering::SeqCst), 0);
            pause.store(false, Ordering::SeqCst);
            h.join().unwrap()
        });
        assert_eq!(out.unwrap().len(), 20);
        assert_eq!(max_done.load(Ordering::SeqCst), 20);
    }

    #[test]
    fn cancel_while_paused_returns_cancelled() {
        let (_d, entries) = png_entries(20);
        let pause = AtomicBool::new(true);
        let cancel = AtomicBool::new(false);
        let t = Instant::now();
        let out = std::thread::scope(|s| {
            let h = s.spawn(|| extract_features(&entries, &mut GridEncoder, Mode::Fast, &|_| {}, &cancel, &pause));
            std::thread::sleep(std::time::Duration::from_millis(100));
            cancel.store(true, Ordering::SeqCst);
            h.join().unwrap()
        });
        assert!(matches!(out, Err(Error::Cancelled)));
        assert!(t.elapsed().as_secs() < 2);
    }

    #[test]
    fn mode_settings_match_spec() {
        assert_eq!(
            (Mode::Background.worker_threads(), Mode::Background.intra_threads(), Mode::Background.batch_size()),
            (1, 1, 1)
        );
        let n = std::thread::available_parallelism().unwrap().get();
        assert_eq!((Mode::Fast.worker_threads(), Mode::Fast.intra_threads(), Mode::Fast.batch_size()), (n, n, 8));
        let half = (n / 2).max(1);
        assert_eq!(
            (Mode::Light.worker_threads(), Mode::Light.intra_threads(), Mode::Light.batch_size()),
            (half, half, 8)
        );
    }

    fn extract_grid(c: &RunConfig) -> Extracted {
        extract(c, &mut GridEncoder, &|_| {}, &AtomicBool::new(false), &AtomicBool::new(false)).unwrap()
    }

    #[test]
    fn extract_then_report_equals_run() {
        let d = tempfile::tempdir().unwrap();
        write_png(d.path(), "a/one.png", &img_a());
        write_png(d.path(), "a/one_copy.png", &img_a());
        write_png(d.path(), "a/two.png", &img_b());
        write_png(d.path(), "a/three.png", &img_c());
        write_png(d.path(), "a/three_copy.png", &img_c());
        write_png(d.path(), "b/four.png", &img_a());
        let c = cfg(d.path());
        let mut a = run_grid(&c).unwrap();
        let mut b = extract_grid(&c).report(c.thresholds, false, &|_| {}).unwrap();
        a.timings_ms = Timings::default();
        b.timings_ms = Timings::default();
        assert_eq!(a, b);
    }

    #[test]
    fn report_regroups_at_other_thresholds() {
        let d = tempfile::tempdir().unwrap();
        write_png(d.path(), "a/one.png", &img_a());
        write_png(d.path(), "a/one_copy.png", &img_a());
        write_png(d.path(), "a/two.png", &img_b());
        let ex = extract_grid(&cfg(d.path()));
        let strict = ex.report(Thresholds { embed: 2.0, hash: 0 }, false, &|_| {}).unwrap();
        assert_eq!(groups_as_paths(&strict), vec![vec!["a/one.png", "a/one_copy.png"]]);
        let loose = ex.report(Thresholds { embed: 2.0, hash: 64 }, false, &|_| {}).unwrap();
        assert_eq!(loose.groups.len(), 1);
        assert_eq!(loose.groups[0].members.len(), 3);
    }

    fn cached_cfg(root: &Path, db: &Path) -> RunConfig {
        RunConfig { cache: Some(db.into()), ..cfg(root) }
    }

    #[test]
    fn second_run_with_cache_skips_decoding() {
        let d = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap().keep().join("cache.db");
        write_png(d.path(), "a/one.png", &img_a());
        write_png(d.path(), "a/one_copy.png", &img_a());
        write_png(d.path(), "a/two.png", &img_b());
        let c = cached_cfg(d.path(), &db);
        let first = run_grid(&c).unwrap();
        // Same length and mtime, unreadable content: only a cache hit can still succeed.
        let victim = d.path().join("a/one_copy.png");
        let mtime = std::fs::metadata(&victim).unwrap().modified().unwrap();
        let len = std::fs::metadata(&victim).unwrap().len() as usize;
        std::fs::write(&victim, vec![0xAB; len]).unwrap();
        std::fs::File::options().write(true).open(&victim).unwrap().set_modified(mtime).unwrap();
        let second = run_grid(&c).unwrap();
        assert!(second.skipped.is_empty(), "{:?}", second.skipped);
        assert_eq!(groups_as_paths(&second), groups_as_paths(&first));
        assert_eq!(groups_as_paths(&second), vec![vec!["a/one.png", "a/one_copy.png"]]);
    }

    #[test]
    fn changed_file_is_read_again() {
        let d = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap().keep().join("cache.db");
        write_png(d.path(), "a/one.png", &img_a());
        write_png(d.path(), "a/two.png", &img_c());
        let c = cached_cfg(d.path(), &db);
        run_grid(&c).unwrap();
        write_png(d.path(), "a/two.png", &scene(200, 100));
        let r = run_grid(&c).unwrap();
        let two = r.images.iter().find(|i| i.rel_path == "a/two.png").unwrap();
        assert_eq!((two.width, two.height), (200, 100));
    }

    #[test]
    fn cancel_keeps_finished_rows_and_cache_stays_readable() {
        let d = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap().keep().join("cache.db");
        for i in 0..20 {
            write_png(d.path(), &format!("a/{i:02}.png"), &img_a());
        }
        let c = cached_cfg(d.path(), &db);
        let batch = c.mode.batch_size();
        let cancel = AtomicBool::new(false);
        let on_progress = |p: Progress| {
            if p.phase == Phase::Encode && p.done >= batch {
                cancel.store(true, Ordering::SeqCst);
            }
        };
        assert!(matches!(run(&c, &mut GridEncoder, &on_progress, &cancel), Err(Error::Cancelled)));
        let cache = FeatureCache::open(&db, &features_id("grid-v1")).unwrap();
        let entries = crate::scan::scan(d.path(), None).unwrap().images;
        assert!(entries.iter().filter(|e| cache.get(e).is_some()).count() >= batch);
        assert_eq!(run_grid(&c).unwrap().images.len(), 20);
    }

    #[test]
    fn unopenable_cache_path_scans_without_cache() {
        let d = tempfile::tempdir().unwrap();
        write_png(d.path(), "a/one.png", &img_a());
        write_png(d.path(), "a/one_copy.png", &img_a());
        let not_a_file = tempfile::tempdir().unwrap();
        let r = run_grid(&cached_cfg(d.path(), not_a_file.path())).unwrap();
        assert_eq!(groups_as_paths(&r), vec![vec!["a/one.png", "a/one_copy.png"]]);
    }

    #[test]
    fn progress_counts_cache_hits_as_done() {
        let d = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap().keep().join("cache.db");
        for i in 0..5 {
            write_png(d.path(), &format!("a/{i}.png"), &img_a());
        }
        let c = cached_cfg(d.path(), &db);
        run_grid(&c).unwrap();
        let events = Mutex::new(Vec::new());
        run(&c, &mut GridEncoder, &|p| events.lock().unwrap().push(p), &AtomicBool::new(false)).unwrap();
        let encode: Vec<usize> = events
            .into_inner()
            .unwrap()
            .iter()
            .filter(|e| e.phase == Phase::Encode)
            .inspect(|e| assert_eq!(e.total, 5))
            .map(|e| e.done)
            .collect();
        assert_eq!(encode[..2], [0, 5], "{encode:?}");
        assert!(encode.windows(2).all(|w| w[0] <= w[1]) && encode.iter().all(|&d| d <= 5), "{encode:?}");
    }
}
