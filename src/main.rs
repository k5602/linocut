use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use linocut::{BuildOptions, Config, build};

#[derive(Debug, Parser)]
#[command(
    name = "linocut",
    version,
    about = "Single-binary Open Graph card generator for static sites"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Generate Open Graph PNG cards from linocut.toml
    Build {
        /// Path to linocut.toml
        #[arg(short, long, default_value = "linocut.toml")]
        config: PathBuf,
        /// Re-render all cards even when input hashes match
        #[arg(short, long)]
        force: bool,
        /// Check for missing, stale, or extra cards without writing files
        #[arg(long)]
        check: bool,
        /// Include markdown files marked draft = true
        #[arg(long)]
        include_drafts: bool,
        /// Emit machine-readable JSON report
        #[arg(long)]
        json: bool,
    },
    /// Scaffold a linocut.toml for the current static site
    Init {
        /// Target config file path
        #[arg(short, long, default_value = "linocut.toml")]
        output: PathBuf,
        /// Overwrite existing config file
        #[arg(short, long)]
        force: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("linocut: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match cli.command {
        Command::Init { output, force } => {
            if output.exists() && !force {
                return Err(format!(
                    "{} already exists (use --force to overwrite)",
                    output.display()
                )
                .into());
            }
            let cwd = std::env::current_dir()?;
            let (detected, contents) = Config::scaffold_for_dir(&cwd);
            fs::write(&output, contents)?;
            println!("linocut: wrote {} (detected {detected})", output.display());
            Ok(ExitCode::SUCCESS)
        }
        Command::Build {
            config,
            force,
            check,
            include_drafts,
            json,
        } => {
            let cfg = Config::load(&config)?;
            let root = config
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));

            let report = build(
                &root,
                &cfg,
                BuildOptions {
                    force,
                    check,
                    include_drafts,
                },
            )?;

            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else if check {
                if report.is_clean() {
                    println!(
                        "linocut: ok ({} up to date, {}ms)",
                        report.skipped, report.elapsed_ms
                    );
                } else {
                    for name in &report.stale {
                        eprintln!("linocut: stale or missing: {name}");
                    }
                    for name in &report.extra {
                        eprintln!("linocut: extra file: {name}");
                    }
                }
            } else {
                println!(
                    "linocut: {} rendered, {} skipped, {} pruned ({}ms)",
                    report.rendered, report.skipped, report.pruned, report.elapsed_ms
                );
            }

            if check && !report.is_clean() {
                Ok(ExitCode::FAILURE)
            } else {
                Ok(ExitCode::SUCCESS)
            }
        }
    }
}
