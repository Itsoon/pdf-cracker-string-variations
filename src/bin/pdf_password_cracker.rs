use clap::Parser;
use lopdf::Document;
use memmap2::MmapOptions;
use rayon::ThreadPoolBuilder;
use rayon::prelude::*;
use std::fs::File;
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};
use thiserror::Error;

const UTF8_BOM: &[u8; 3] = b"\xEF\xBB\xBF";

#[derive(Parser, Debug)]
#[command(
    name = "pdf-password-cracker",
    version,
    about = "High-speed PDF password checker using a newline wordlist"
)]
struct Cli {
    /// Encrypted PDF path
    pdf: PathBuf,

    /// Newline-delimited password wordlist
    #[arg(short, long, default_value = "variants.txt")]
    wordlist: PathBuf,

    /// Number of worker threads (defaults to logical CPUs)
    #[arg(short, long, value_parser = parse_threads)]
    threads: Option<usize>,

    /// Return exit code 2 if PDF is not encrypted
    #[arg(long)]
    require_encrypted: bool,

    /// Only print the found password to stdout
    #[arg(long)]
    quiet: bool,
}

#[derive(Debug, Error)]
enum AppError {
    #[error("failed to load PDF '{path}': {source}")]
    LoadPdf {
        path: PathBuf,
        #[source]
        source: lopdf::Error,
    },
    #[error("failed to open wordlist '{path}': {source}")]
    OpenWordlist {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to memory-map wordlist '{path}': {source}")]
    MapWordlist {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("wordlist is empty: {path}")]
    EmptyWordlist { path: PathBuf },
    #[error("failed to initialize thread pool: {source}")]
    ThreadPoolBuild {
        #[source]
        source: rayon::ThreadPoolBuildError,
    },
    #[error("failed to write password to stdout: {source}")]
    WriteStdout {
        #[source]
        source: io::Error,
    },
}

#[derive(Debug, Clone, Copy)]
struct Stats {
    candidates: usize,
    elapsed: Duration,
}

impl Stats {
    fn attempts_per_second(self) -> u64 {
        let secs = self.elapsed.as_secs_f64().max(f64::EPSILON);
        (self.candidates as f64 / secs) as u64
    }
}

#[derive(Debug)]
enum RunResult {
    Found { password: Vec<u8>, stats: Stats },
    NotFound { stats: Stats },
    NotEncrypted,
}

fn default_threads() -> usize {
    std::thread::available_parallelism()
        .map(NonZeroUsize::get)
        .unwrap_or(1)
}

fn parse_threads(value: &str) -> Result<usize, String> {
    let parsed = value
        .parse::<usize>()
        .map_err(|_| "threads must be a positive integer".to_string())?;
    if parsed == 0 {
        return Err("threads must be >= 1".to_string());
    }
    Ok(parsed)
}

#[inline]
fn trim_candidate(candidate: &[u8], is_first_line: bool) -> &[u8] {
    let mut start = 0usize;
    let mut end = candidate.len();
    if end > 0 && candidate[end - 1] == b'\r' {
        end -= 1;
    }
    if is_first_line && end >= 3 && &candidate[..3] == UTF8_BOM {
        start = 3;
    }
    &candidate[start..end]
}

fn build_line_ranges(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::with_capacity((bytes.len() / 12).max(1));
    let mut start = 0usize;

    for (i, b) in bytes.iter().enumerate() {
        if *b == b'\n' {
            if i > start {
                ranges.push((start, i));
            }
            start = i + 1;
        }
    }
    if start < bytes.len() {
        ranges.push((start, bytes.len()));
    }

    ranges
}

fn print_password(password: &[u8]) -> Result<(), AppError> {
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(password)
        .map_err(|source| AppError::WriteStdout { source })?;
    stdout
        .write_all(b"\n")
        .map_err(|source| AppError::WriteStdout { source })?;
    stdout
        .flush()
        .map_err(|source| AppError::WriteStdout { source })
}

fn run(cli: &Cli) -> Result<RunResult, AppError> {
    let started = Instant::now();
    let threads = cli.threads.unwrap_or_else(default_threads);

    let document = Document::load(&cli.pdf).map_err(|source| AppError::LoadPdf {
        path: cli.pdf.clone(),
        source,
    })?;
    if !document.is_encrypted() {
        return Ok(RunResult::NotEncrypted);
    }
    let document = Arc::new(document);

    let wordlist_file = File::open(&cli.wordlist).map_err(|source| AppError::OpenWordlist {
        path: cli.wordlist.clone(),
        source,
    })?;

    // SAFETY: Read-only file mapping over an open file descriptor; no mutable aliasing.
    let wordlist = unsafe { MmapOptions::new().map(&wordlist_file) }.map_err(|source| {
        AppError::MapWordlist {
            path: cli.wordlist.clone(),
            source,
        }
    })?;

    let ranges = build_line_ranges(&wordlist);
    if ranges.is_empty() {
        return Err(AppError::EmptyWordlist {
            path: cli.wordlist.clone(),
        });
    }

    let pool = ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(|source| AppError::ThreadPoolBuild { source })?;

    let found = pool.install(|| {
        ranges.par_iter().find_map_any(|&(start, end)| {
            let candidate = trim_candidate(&wordlist[start..end], start == 0);
            if candidate.is_empty() {
                return None;
            }

            if document.authenticate_raw_password(candidate).is_ok() {
                Some(candidate.to_vec())
            } else {
                None
            }
        })
    });

    let stats = Stats {
        candidates: ranges.len(),
        elapsed: started.elapsed(),
    };

    if let Some(password) = found {
        Ok(RunResult::Found { password, stats })
    } else {
        Ok(RunResult::NotFound { stats })
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    match run(&cli) {
        Ok(RunResult::Found { password, stats }) => {
            if let Err(err) = print_password(&password) {
                eprintln!("{err}");
                return ExitCode::from(1);
            }
            if !cli.quiet {
                eprintln!(
                    "Password found in {:.3}s (~{}/s across {} candidates)",
                    stats.elapsed.as_secs_f64(),
                    stats.attempts_per_second(),
                    stats.candidates
                );
            }
            ExitCode::SUCCESS
        }
        Ok(RunResult::NotFound { stats }) => {
            eprintln!(
                "No password match ({:.3}s, ~{}/s across {} candidates)",
                stats.elapsed.as_secs_f64(),
                stats.attempts_per_second(),
                stats.candidates
            );
            ExitCode::from(1)
        }
        Ok(RunResult::NotEncrypted) => {
            eprintln!("PDF is not encrypted: {}", cli.pdf.display());
            if cli.require_encrypted {
                ExitCode::from(2)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(err) => {
            eprintln!("{err}");
            ExitCode::from(1)
        }
    }
}
