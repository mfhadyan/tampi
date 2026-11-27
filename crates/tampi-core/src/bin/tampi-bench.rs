//! `tampi-bench`: command-line harness for the Tampi core.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use clap::{Parser, Subcommand, ValueEnum};
use tampi_core::compare::Thresholds;
use tampi_core::encoder::Encoder;
use tampi_core::onnx::OnnxEncoder;
use tampi_core::pipeline::{Mode, Phase, Progress, RunConfig, run};

#[derive(Parser)]
#[command(name = "tampi-bench", version, about = "Tampi core benchmark and test harness")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum ModeArg {
    Fast,
    Background,
}

impl From<ModeArg> for Mode {
    fn from(m: ModeArg) -> Mode {
        match m {
            ModeArg::Fast => Mode::Fast,
            ModeArg::Background => Mode::Background,
        }
    }
}

#[derive(Subcommand)]
enum Command {
    /// Write a near-duplicate family (9 files) for every image directly in INPUT_DIR.
    Synth { input: PathBuf, output: PathBuf },
    /// Scan a class-folder dataset and write a JSON report of duplicate groups.
    Run {
        /// Dataset root; each immediate subfolder is a class.
        root: PathBuf,
        /// ONNX model [default: $TAMPI_MODEL, then models/dinov3-vits16.onnx]
        #[arg(long)]
        model: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "fast")]
        mode: ModeArg,
        /// Cosine threshold, in [-1, 1].
        #[arg(long, default_value_t = 0.92, value_parser = parse_t_embed)]
        t_embed: f32,
        /// dHash Hamming threshold, in 0..=64.
        #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u32).range(0..=64))]
        t_hash: u32,
        /// Also pair images from different classes.
        #[arg(long)]
        cross_class: bool,
        /// Only include this class (repeatable) [default: all classes]
        #[arg(long = "class", value_name = "NAME")]
        classes: Vec<String>,
        /// Write the report here instead of stdout.
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

fn parse_t_embed(s: &str) -> Result<f32, String> {
    let v: f32 = s.parse().map_err(|e| format!("{e}"))?;
    if (-1.0..=1.0).contains(&v) { Ok(v) } else { Err(format!("{v} is not in [-1, 1]")) }
}

/// Canonical form of `p`, which may not exist yet: its nearest existing
/// ancestor is canonicalized and the missing components are appended.
fn resolve(p: &Path) -> Option<PathBuf> {
    let abs = std::path::absolute(p).ok()?;
    let mut existing = abs.as_path();
    let mut missing = Vec::new();
    while !existing.exists() {
        missing.push(existing.file_name()?);
        existing = existing.parent()?;
    }
    let mut resolved = std::fs::canonicalize(existing).ok()?;
    resolved.extend(missing.iter().rev());
    Some(resolved)
}

/// Whether `path` is `root` or lies under it.
fn is_inside(path: &Path, root: &Path) -> bool {
    match (resolve(path), std::fs::canonicalize(root)) {
        (Some(p), Ok(r)) => p.starts_with(r),
        _ => false,
    }
}

fn default_model() -> PathBuf {
    std::env::var_os("TAMPI_MODEL").map(PathBuf::from).unwrap_or_else(|| Path::new("models").join("dinov3-vits16.onnx"))
}

/// Progress to stderr: a line per phase change, and encode lines every 5 %.
struct ProgressPrinter {
    phase: Cell<Option<Phase>>,
    encode_start: Cell<Option<Instant>>,
    last_bucket: Cell<usize>,
    last_line: RefCell<String>,
}

impl ProgressPrinter {
    fn new() -> Self {
        ProgressPrinter {
            phase: Cell::new(None),
            encode_start: Cell::new(None),
            last_bucket: Cell::new(0),
            last_line: RefCell::new(String::new()),
        }
    }

    fn on_progress(&self, p: Progress) {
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
fn cmd_run(
    root: PathBuf,
    model: Option<PathBuf>,
    mode: Mode,
    t_embed: f32,
    t_hash: u32,
    cross_class: bool,
    classes: Vec<String>,
    out: Option<PathBuf>,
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
    let model = model.unwrap_or_else(default_model);
    let mut encoder = OnnxEncoder::new(&model, mode.intra_threads())?;
    eprintln!("model {} ({})", model.display(), encoder.model_id());
    let config = RunConfig {
        root,
        classes: if classes.is_empty() { None } else { Some(classes) },
        thresholds: Thresholds { embed: t_embed, hash: t_hash },
        cross_class,
        mode,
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

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Synth { input, output } => tampi_core::synth::synth_dir(&input, &output)
            .map(|n| println!("wrote {n} families (9 files each) to {}", output.display())),
        Command::Run { root, model, mode, t_embed, t_hash, cross_class, classes, out } => {
            cmd_run(root, model, mode.into(), t_embed, t_hash, cross_class, classes, out)
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}
