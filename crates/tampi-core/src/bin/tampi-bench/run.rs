//! `tampi-bench run` and the progress printer the commands share.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use tampi_core::compare::Thresholds;
use tampi_core::encoder::Encoder;
use tampi_core::onnx::OnnxEncoder;
use tampi_core::pipeline::{Mode, Phase, Progress, RunConfig, run};

use crate::paths::{default_model, is_inside};

/// Progress to stderr: a line per phase change, and encode lines every 5 %.
pub struct ProgressPrinter {
    phase: Cell<Option<Phase>>,
    encode_start: Cell<Option<Instant>>,
    last_bucket: Cell<usize>,
    last_line: RefCell<String>,
}

impl ProgressPrinter {
    pub fn new() -> Self {
        ProgressPrinter {
            phase: Cell::new(None),
            encode_start: Cell::new(None),
            last_bucket: Cell::new(0),
            last_line: RefCell::new(String::new()),
        }
    }

    pub fn on_progress(&self, p: Progress) {
        if self.phase.get() != Some(p.phase) {
            self.phase.set(Some(p.phase));
            let name = match p.phase {
                Phase::Scan => "scan",
                Phase::Encode => "encode",
                Phase::Compare => "compare",
                Phase::Group => "group",
            };
            if p.phase == Phase::Encode {
                self.encode_start.set(Some(Instant::now()));
                eprintln!("{name}: {} images", p.total);
            } else {
                eprintln!("{name}");
            }
        }
        if p.phase == Phase::Encode && p.total > 0 && p.done > 0 {
            let bucket = p.done * 20 / p.total; // 5 % steps
            if bucket > self.last_bucket.get() || p.done == p.total {
                self.last_bucket.set(bucket);
                let elapsed = self.encode_start.get().map_or(0.0, |t| t.elapsed().as_secs_f64());
                let eta = elapsed / p.done as f64 * (p.total - p.done) as f64;
                let line = format!("encode {}/{} ({}%) eta {:.0}s", p.done, p.total, p.done * 100 / p.total, eta);
                if *self.last_line.borrow() != line {
                    eprintln!("{line}");
                    *self.last_line.borrow_mut() = line;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn cmd_run(
    root: PathBuf,
    model: Option<PathBuf>,
    mode: Mode,
    thresholds: Thresholds,
    cross_class: bool,
    classes: Vec<String>,
    out: Option<PathBuf>,
    cache: Option<PathBuf>,
) -> tampi_core::Result<()> {
    let started = Instant::now();
    // Nothing writes inside a dataset root: a mistyped --out must never replace a photo.
    if let Some(path) = &out
        && is_inside(path, &root)
    {
        return Err(tampi_core::Error::Io {
            path: path.clone(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "--out is inside the dataset root; write the report elsewhere",
            ),
        });
    }
    if let Some(path) = &cache
        && is_inside(path, &root)
    {
        return Err(tampi_core::Error::Io {
            path: path.clone(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "--cache is inside the dataset root; keep the cache elsewhere",
            ),
        });
    }
    // An existing file that is not a SQLite database is someone's file, not a cache: never let open() empty it.
    if let Some(path) = &cache
        && let Ok(mut f) = std::fs::File::open(path)
    {
        use std::io::Read;
        let mut head = [0u8; 16];
        let n = f.read(&mut head).unwrap_or(0);
        if n > 0 && &head[..n] != b"SQLite format 3\0" {
            return Err(tampi_core::Error::Io {
                path: path.clone(),
                source: std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "--cache points at an existing file that is not a Tampi cache; choose another path",
                ),
            });
        }
    }
    let model = model.unwrap_or_else(default_model);
    let mut encoder = OnnxEncoder::new(&model, mode.intra_threads())?;
    eprintln!("model {} ({})", model.display(), encoder.model_id());
    let config = RunConfig {
        root,
        classes: if classes.is_empty() { None } else { Some(classes) },
        thresholds,
        cross_class,
        mode,
        cache,
    };
    let printer = ProgressPrinter::new();
    let report = run(&config, &mut encoder, &|p| printer.on_progress(p), &AtomicBool::new(false))?;
    let json = serde_json::to_string_pretty(&report).expect("a report always serializes");
    match &out {
        Some(path) => {
            std::fs::write(path, json + "\n").map_err(|source| tampi_core::Error::Io { path: path.clone(), source })?
        }
        None => println!("{json}"),
    }
    let peak = tampi_core::mem::peak_rss_bytes().map_or("n/a".to_string(), |b| format!("{:.0}", b as f64 / 1e6));
    eprintln!(
        "done: {} images, {} groups, {} skipped, {:.1}s, peak {} MB",
        report.images.len(),
        report.groups.len(),
        report.skipped.len(),
        started.elapsed().as_secs_f64(),
        peak
    );
    Ok(())
}
