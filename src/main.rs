//! Command line entry point.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use rayon::prelude::*;

use imgslim::encode::{self, Outcome, Settings};
use imgslim::scan;

#[derive(Parser)]
#[command(
    name = "imgslim",
    version,
    about = "Shrink images to WebP in parallel, with EXIF gone and a size target"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Convert every image under a path into WebP
    Optimize {
        /// File or directory to read
        #[arg(long)]
        input: PathBuf,
        /// Directory to write the WebP files into
        #[arg(long)]
        output: PathBuf,
        /// Starting WebP quality, 1-100
        #[arg(long, default_value_t = 80)]
        quality: u8,
        /// Keep shrinking until the file is at most this fraction of the original
        #[arg(long, default_value_t = 1.0)]
        target_ratio: f64,
        /// How many times to lower the quality before giving up
        #[arg(long, default_value_t = 4)]
        attempts: u8,
        /// Threads to use (default: one per core)
        #[arg(long)]
        jobs: Option<usize>,
        /// Print what would happen, write nothing
        #[arg(long)]
        dry_run: bool,
        /// Exit non-zero when a file could not reach --target-ratio
        #[arg(long)]
        strict: bool,
    },
    /// Write a synthetic JPEG, so the tool can be tried without a photo library
    Sample {
        /// Where to write it
        #[arg(long)]
        out: PathBuf,
        /// Width in pixels
        #[arg(long, default_value_t = 1200)]
        width: u32,
        /// Height in pixels
        #[arg(long, default_value_t = 800)]
        height: u32,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("imgslim: {err:#}");
            ExitCode::from(2)
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Optimize {
            input,
            output,
            quality,
            target_ratio,
            attempts,
            jobs,
            dry_run,
            strict,
        } => {
            if !(0.05..=1.0).contains(&target_ratio) {
                bail!("--target-ratio must be between 0.05 and 1.0");
            }
            let files = scan::images(&input)?;
            if files.is_empty() {
                println!("no images under {}", input.display());
                return Ok(());
            }
            if let Some(jobs) = jobs {
                rayon::ThreadPoolBuilder::new()
                    .num_threads(jobs.max(1))
                    .build_global()
                    .ok();
            }
            let settings = Settings {
                quality,
                target_ratio,
                attempts,
            };
            let outcomes: Vec<Result<Outcome>> = files
                .par_iter()
                .map(|source| {
                    // A single file has no path to preserve, so it keeps its own
                    // name; a directory keeps its tree.
                    let relative = if input.is_file() {
                        std::path::PathBuf::from(
                            source
                                .file_name()
                                .map_or_else(|| "image".into(), |name| name.to_os_string()),
                        )
                    } else {
                        source.strip_prefix(&input).unwrap_or(source).to_path_buf()
                    };
                    let mut destination = output.join(relative);
                    destination.set_extension("webp");
                    if dry_run {
                        return Ok(Outcome {
                            source: source.clone(),
                            output: None,
                            before: std::fs::metadata(source).map_or(0, |meta| meta.len()),
                            after: 0,
                            quality,
                            target_met: true,
                            skipped: Some("dry run".to_string()),
                        });
                    }
                    encode::optimize(source, &destination, settings)
                })
                .collect();

            let mut failures = 0;
            let mut missed = 0;
            let mut before_total = 0u64;
            let mut after_total = 0u64;
            for outcome in outcomes {
                match outcome {
                    Ok(outcome) => {
                        before_total += outcome.before;
                        after_total += outcome.after;
                        println!(
                            "{} -> {} ({:.1}% of the original, quality {}){}",
                            outcome.source.display(),
                            outcome
                                .output
                                .as_ref()
                                .map_or_else(|| "-".to_string(), |path| path.display().to_string()),
                            outcome.ratio() * 100.0,
                            outcome.quality,
                            if outcome.target_met {
                                String::new()
                            } else {
                                missed += 1;
                                format!("  TARGET MISSED: asked for {:.0}%", target_ratio * 100.0)
                            }
                        );
                    }
                    Err(err) => {
                        failures += 1;
                        eprintln!("failed: {err:#}");
                    }
                }
            }
            if before_total > 0 && !dry_run {
                println!(
                    "total: {} -> {} bytes ({:.1}%)",
                    before_total,
                    after_total,
                    after_total as f64 / before_total as f64 * 100.0
                );
            }
            if missed > 0 {
                eprintln!(
                    "{missed} file(s) could not reach the {:.0}% target; the quality floor was hit",
                    target_ratio * 100.0
                );
                if strict {
                    bail!("{missed} file(s) missed the target and --strict was given");
                }
            }
            if failures > 0 {
                bail!("{failures} file(s) failed");
            }
            Ok(())
        }
        Command::Sample { out, width, height } => {
            let mut image = image::RgbImage::new(width, height);
            for (x, y, pixel) in image.enumerate_pixels_mut() {
                let r = u8::try_from((x * 255 / width.max(1)).min(255)).unwrap_or(0);
                let g = u8::try_from((y * 255 / height.max(1)).min(255)).unwrap_or(0);
                let b = u8::try_from((x + y) % 256).unwrap_or(0);
                *pixel = image::Rgb([r, g, b]);
            }
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("creating {}", parent.display()))?;
            }
            image
                .save(&out)
                .with_context(|| format!("writing {}", out.display()))?;
            println!("wrote {}", out.display());
            Ok(())
        }
    }
}
