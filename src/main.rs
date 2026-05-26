use clap::Parser;
use std::collections::HashSet;
use std::io::{self, Write};
use std::process::ExitCode;

#[derive(Debug, Clone, Copy)]
struct BirthDate {
    year: u16,
    month: u8,
    day: u8,
}

impl BirthDate {
    fn parse_yyyy_mm_dd(input: &str) -> Option<Self> {
        let mut it = input.split('-');
        let year: u16 = it.next()?.parse().ok()?;
        let month: u8 = it.next()?.parse().ok()?;
        let day: u8 = it.next()?.parse().ok()?;
        if it.next().is_some() || month == 0 || month > 12 || day == 0 || day > 31 {
            return None;
        }
        Some(Self { year, month, day })
    }
}

#[derive(Parser, Debug)]
#[command(
    name = "string_variations",
    version,
    about = "Generate password candidates from a name and birthdate"
)]
struct Cli {
    /// First name (letters/numbers only; other characters are removed)
    firstname: String,
    /// Last name (letters/numbers only; other characters are removed)
    lastname: String,
    /// Birthdate in YYYY-MM-DD format
    #[arg(value_parser = parse_birthdate)]
    birthdate: BirthDate,
    /// Suppress summary output on stderr
    #[arg(long)]
    quiet: bool,
}

fn parse_birthdate(value: &str) -> Result<BirthDate, String> {
    BirthDate::parse_yyyy_mm_dd(value)
        .ok_or_else(|| "expected YYYY-MM-DD with valid month/day".to_string())
}

#[inline]
fn normalize_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() {
            out.push((b as char).to_ascii_lowercase());
        }
    }
    out
}

#[inline]
fn ascii_prefixes(input: &str) -> Vec<&str> {
    (1..=input.len()).map(|i| &input[..i]).collect()
}

#[inline]
fn join_slices(parts: &[&str], sep: &str) -> String {
    let sep_count = parts.len().saturating_sub(1);
    let parts_len: usize = parts.iter().map(|p| p.len()).sum();
    let mut out = String::with_capacity(parts_len + (sep_count * sep.len()));

    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            out.push_str(sep);
        }
        out.push_str(part);
    }

    out
}

fn date_tokens(bd: BirthDate) -> Vec<String> {
    let dd2 = format!("{:02}", bd.day);
    let mm2 = format!("{:02}", bd.month);
    let yy2 = format!("{:02}", bd.year % 100);
    let yyyy = bd.year.to_string();
    let d = bd.day.to_string();
    let m = bd.month.to_string();

    let mut atoms = vec![dd2, d, mm2, m, yy2, yyyy];
    atoms.sort_unstable();
    atoms.dedup();

    let seps = ["", "-", "_", ".", "/"];
    let n = atoms.len();
    let mut out: HashSet<String> = HashSet::with_capacity(1024);

    for i in 0..n {
        out.insert(atoms[i].clone());
    }

    for i in 0..n {
        for j in 0..n {
            if i == j {
                continue;
            }
            for sep in &seps {
                out.insert(join_slices(&[atoms[i].as_str(), atoms[j].as_str()], sep));
            }
        }
    }

    for i in 0..n {
        for j in 0..n {
            if i == j {
                continue;
            }
            for k in 0..n {
                if i == k || j == k {
                    continue;
                }
                for sep in &seps {
                    out.insert(join_slices(
                        &[atoms[i].as_str(), atoms[j].as_str(), atoms[k].as_str()],
                        sep,
                    ));
                }
            }
        }
    }

    out.into_iter().collect()
}

fn generate_variants(firstname: &str, lastname: &str, bd: BirthDate) -> Vec<String> {
    let first = normalize_ascii(firstname);
    let last = normalize_ascii(lastname);
    let first_tokens = ascii_prefixes(&first);
    let last_tokens = ascii_prefixes(&last);
    let d_tokens = date_tokens(bd);
    let seps = ["", "_", "-", "."];

    let mut out: HashSet<String> = HashSet::new();

    for f in &first_tokens {
        out.insert((*f).to_string());
    }
    for l in &last_tokens {
        out.insert((*l).to_string());
    }

    for f in &first_tokens {
        for l in &last_tokens {
            for sep in &seps {
                out.insert(join_slices(&[f, l], sep));
                out.insert(join_slices(&[l, f], sep));
            }
        }
    }

    for n in first_tokens.iter().chain(last_tokens.iter()) {
        for d in &d_tokens {
            for sep in &seps {
                out.insert(join_slices(&[n, d.as_str()], sep));
                out.insert(join_slices(&[d.as_str(), n], sep));
            }
        }
    }

    const ORDERS: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];

    for f in &first_tokens {
        for l in &last_tokens {
            for d in &d_tokens {
                let parts = [*f, *l, d.as_str()];
                for sep in &seps {
                    for order in ORDERS {
                        out.insert(join_slices(
                            &[parts[order[0]], parts[order[1]], parts[order[2]]],
                            sep,
                        ));
                    }
                }
            }
        }
    }

    let upper_variants: Vec<String> = out.iter().map(|v| v.to_ascii_uppercase()).collect();
    out.extend(upper_variants);

    let mut variants: Vec<String> = out.into_iter().collect();
    variants.sort_unstable();
    variants
}

#[derive(Debug, Clone, Copy)]
enum WriteOutcome {
    Done,
    BrokenPipe,
}

fn write_variants(variants: &[String]) -> Result<WriteOutcome, io::Error> {
    let stdout = io::stdout();
    let mut writer = io::BufWriter::new(stdout.lock());
    for v in variants {
        if let Err(err) = writeln!(writer, "{v}") {
            if err.kind() == io::ErrorKind::BrokenPipe {
                return Ok(WriteOutcome::BrokenPipe);
            }
            return Err(err);
        }
    }
    if let Err(err) = writer.flush() {
        if err.kind() == io::ErrorKind::BrokenPipe {
            return Ok(WriteOutcome::BrokenPipe);
        }
        return Err(err);
    }
    Ok(WriteOutcome::Done)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let variants = generate_variants(&cli.firstname, &cli.lastname, cli.birthdate);
    let count = variants.len();

    match write_variants(&variants) {
        Ok(WriteOutcome::BrokenPipe) => ExitCode::SUCCESS,
        Ok(WriteOutcome::Done) => {
            if !cli.quiet {
                eprintln!("Generated {count} unique variants");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Failed to write output: {err}");
            ExitCode::from(1)
        }
    }
}
