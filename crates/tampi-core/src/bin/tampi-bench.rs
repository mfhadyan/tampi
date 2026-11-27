//! `tampi-bench`: command-line harness for the Tampi core.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "tampi-bench", version, about = "Tampi core benchmark and test harness")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write a near-duplicate family (9 files) for every image directly in INPUT_DIR.
    Synth { input: PathBuf, output: PathBuf },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Synth { input, output } => match tampi_core::synth::synth_dir(&input, &output) {
            Ok(n) => {
                println!("wrote {n} families (9 files each) to {}", output.display());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::from(1)
            }
        },
    }
}
