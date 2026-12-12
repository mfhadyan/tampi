//! `tampi-bench`: command-line harness for the Tampi core.

mod calibrate;
mod cleanup;
mod imagededup;
mod paths;
mod run;
mod suggest;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use tampi_core::compare::Thresholds;
use tampi_core::keeper::KeepRule;
use tampi_core::pipeline::Mode;
use tampi_core::presets::Sensitivity;

#[derive(Parser)]
#[command(name = "tampi-bench", version, about = "Tampi core benchmark and test harness")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum ModeArg {
    Fast,
    Light,
    Background,
}

impl From<ModeArg> for Mode {
    fn from(m: ModeArg) -> Mode {
        match m {
            ModeArg::Fast => Mode::Fast,
            ModeArg::Light => Mode::Light,
            ModeArg::Background => Mode::Background,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum SensitivityArg {
    Strict,
    Balanced,
    Loose,
}

impl From<SensitivityArg> for Sensitivity {
    fn from(s: SensitivityArg) -> Sensitivity {
        match s {
            SensitivityArg::Strict => Sensitivity::Strict,
            SensitivityArg::Balanced => Sensitivity::Balanced,
            SensitivityArg::Loose => Sensitivity::Loose,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum KeepArg {
    Resolution,
    Sharpest,
    Earliest,
    Largest,
}

impl From<KeepArg> for KeepRule {
    fn from(k: KeepArg) -> KeepRule {
        match k {
            KeepArg::Resolution => KeepRule::Resolution,
            KeepArg::Sharpest => KeepRule::Sharpest,
            KeepArg::Earliest => KeepRule::Earliest,
            KeepArg::Largest => KeepRule::Largest,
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
        /// Calibrated sensitivity preset.
        #[arg(long, value_enum, default_value = "balanced")]
        sensitivity: SensitivityArg,
        /// Advanced: cosine threshold in [-1, 1], overriding the preset's.
        #[arg(long, value_parser = parse_t_embed)]
        t_embed: Option<f32>,
        /// Advanced: dHash Hamming threshold in 0..=64, overriding the preset's.
        #[arg(long, value_parser = clap::value_parser!(u32).range(0..=64))]
        t_hash: Option<u32>,
        /// Also pair images from different classes.
        #[arg(long)]
        cross_class: bool,
        /// Only include this class (repeatable) [default: all classes]
        #[arg(long = "class", value_name = "NAME")]
        classes: Vec<String>,
        /// Write the report here instead of stdout.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Keep features between runs in this SQLite file; off by default so benchmarks stay cold.
        #[arg(long, value_name = "FILE")]
        cache: Option<PathBuf>,
    },
    /// Plan which duplicates of a run report to move out of the dataset. Changes nothing.
    Plan {
        /// The report written by `run --out`.
        report: PathBuf,
        /// Write the plan (JSON) here; not inside the dataset.
        #[arg(long)]
        out: PathBuf,
        /// Dataset root [default: the root recorded in the report]
        #[arg(long)]
        root: Option<PathBuf>,
        /// Move duplicates here, on the same drive [default: <root>_duplicates next to the root]
        #[arg(long)]
        to: Option<PathBuf>,
        /// Which image of a duplicate group stays.
        #[arg(long, value_enum, default_value = "resolution")]
        keep: KeepArg,
    },
    /// Move the duplicates a plan lists into its destination folder, and log every move.
    Apply {
        /// The plan written by `plan --out`.
        plan: PathBuf,
    },
    /// Put back the files moved by the latest apply into DEST.
    Undo {
        /// The duplicates folder the plan moved files to.
        dest: PathBuf,
    },
    /// Sweep both thresholds over labelled pairs and propose Strict / Balanced / Loose.
    Calibrate {
        /// Folder the pair paths are relative to.
        #[arg(long, default_value_os_t = Path::new("calibration").join("images"))]
        images: PathBuf,
        /// Labelled pairs: path_a,path_b,label (dup or not_dup).
        #[arg(long, default_value_os_t = Path::new("calibration").join("pairs.csv"))]
        pairs: PathBuf,
        /// ONNX model [default: $TAMPI_MODEL, then models/dinov3-vits16.onnx]
        #[arg(long)]
        model: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "fast")]
        mode: ModeArg,
        /// Write the calibration record (JSON) here.
        #[arg(long)]
        record: Option<PathBuf>,
    },
    /// Propose pairs to label: copy their images and write a labelling page.
    PairsSuggest {
        /// Dataset root; each immediate subfolder is a class. Never written to.
        root: PathBuf,
        /// Output folder (outside ROOT): images/, pairs-todo.csv, label.html.
        #[arg(long, default_value_os_t = PathBuf::from("calibration"))]
        out: PathBuf,
        /// Pairs per class: half neighbours in file order, half look-alikes.
        #[arg(long, default_value_t = 16, value_parser = clap::value_parser!(u32).range(2..=1000))]
        per_class: u32,
        /// Only include this class (repeatable) [default: all classes]
        #[arg(long = "class", value_name = "NAME")]
        classes: Vec<String>,
        #[arg(long, default_value_t = 42)]
        seed: u64,
        /// Round 2: far-apart look-alikes and hash-near pairs instead of neighbours and look-alikes.
        #[arg(long)]
        hard: bool,
        /// Labelled pairs (pairs.csv) never to suggest again.
        #[arg(long, value_name = "FILE", requires = "hard")]
        exclude: Option<PathBuf>,
        /// ONNX model [default: $TAMPI_MODEL, then models/dinov3-vits16.onnx]
        #[arg(long)]
        model: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "fast")]
        mode: ModeArg,
    },
    /// Score imagededup 0.3.3 (PHash, CNN) and Tampi on the same labelled pairs.
    CompareImagededup {
        /// Folder the pair paths are relative to.
        #[arg(long, default_value_os_t = Path::new("calibration").join("images"))]
        images: PathBuf,
        /// Labelled pairs: path_a,path_b,label (dup or not_dup).
        #[arg(long, default_value_os_t = Path::new("calibration").join("pairs.csv"))]
        pairs: PathBuf,
        /// ONNX model [default: $TAMPI_MODEL, then models/dinov3-vits16.onnx]
        #[arg(long)]
        model: Option<PathBuf>,
        /// The Python side, run with `uv run`.
        #[arg(long, default_value_os_t = Path::new("scripts").join("compare_imagededup.py"))]
        script: PathBuf,
    },
}

fn parse_t_embed(s: &str) -> Result<f32, String> {
    let v: f32 = s.parse().map_err(|e| format!("{e}"))?;
    if (-1.0..=1.0).contains(&v) { Ok(v) } else { Err(format!("{v} is not in [-1, 1]")) }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Synth { input, output } => tampi_core::synth::synth_dir(&input, &output)
            .map(|n| println!("wrote {n} families (9 files each) to {}", output.display())),
        Command::Run { root, model, mode, sensitivity, t_embed, t_hash, cross_class, classes, out, cache } => {
            let preset = Sensitivity::from(sensitivity).thresholds();
            let thresholds = Thresholds { embed: t_embed.unwrap_or(preset.embed), hash: t_hash.unwrap_or(preset.hash) };
            run::cmd_run(root, model, mode.into(), thresholds, cross_class, classes, out, cache)
        }
        Command::Plan { report, out, root, to, keep } => cleanup::cmd_plan(report, out, root, to, keep.into()),
        Command::Apply { plan } => cleanup::cmd_apply(plan),
        Command::Undo { dest } => cleanup::cmd_undo(dest),
        Command::Calibrate { images, pairs, model, mode, record } => {
            calibrate::cmd_calibrate(images, pairs, model, mode.into(), record)
        }
        Command::PairsSuggest { root, out, per_class, classes, seed, hard, exclude, model, mode } => {
            let round = if hard { suggest::Round::Hard { exclude } } else { suggest::Round::First };
            suggest::cmd_pairs_suggest(root, out, per_class as usize, classes, seed, round, model, mode.into())
        }
        Command::CompareImagededup { images, pairs, model, script } => {
            imagededup::cmd_compare_imagededup(images, pairs, model, script)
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
