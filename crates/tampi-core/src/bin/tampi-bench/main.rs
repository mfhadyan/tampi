//! `tampi-bench`: command-line harness for the Tampi core.

mod calibrate;
mod paths;
mod run;
mod suggest;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use tampi_core::pipeline::Mode;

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
        /// ONNX model [default: $TAMPI_MODEL, then models/dinov3-vits16.onnx]
        #[arg(long)]
        model: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "fast")]
        mode: ModeArg,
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
        Command::Run { root, model, mode, t_embed, t_hash, cross_class, classes, out } => {
            run::cmd_run(root, model, mode.into(), t_embed, t_hash, cross_class, classes, out)
        }
        Command::Calibrate { images, pairs, model, mode, record } => {
            calibrate::cmd_calibrate(images, pairs, model, mode.into(), record)
        }
        Command::PairsSuggest { root, out, per_class, classes, seed, model, mode } => {
            suggest::cmd_pairs_suggest(root, out, per_class as usize, classes, seed, model, mode.into())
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
