# string_variations

Generate password candidates from a name and birthdate, then optionally test them against an encrypted PDF.

## Quick start

```bash
cargo build --release
./target/release/string_variations "First" "Last" 1990-01-20 > variants.txt
./target/release/pdf_password_cracker ./target.pdf -w variants.txt
```

## Install (optional)

```bash
cargo install --path .
```

## Usage

### Generate candidates

```bash
string_variations <firstname> <lastname> <YYYY-MM-DD> [--quiet]
```

Example:

```bash
string_variations Jane Doe 1990-01-20 | head -n 20
```

### Check PDF password

```bash
pdf_password_cracker <PDF> [OPTIONS]
```

```bash
pdf_password_cracker ./target.pdf -w ./variants.txt
```

## `pdf_password_cracker` options

```text
pdf_password_cracker <PDF> [OPTIONS]

Options:
  -w, --wordlist <WORDLIST>   Newline-delimited password list [default: variants.txt]
  -t, --threads <THREADS>     Worker threads (default: logical CPU count)
      --require-encrypted     Exit with code 2 when the input PDF is not encrypted
      --quiet                 Print only the found password
  -h, --help                  Print help
  -V, --version               Print version
```

## How `string_variations` works

1. Normalizes names to lowercase ASCII alphanumerics and generates all prefixes.
2. Builds date tokens (`d`, `dd`, `m`, `mm`, `yy`, `yyyy`) and date-only combinations.
3. Combines first/last in both directions with separators (`""`, `_`, `-`, `.`).
4. Combines name/date in both directions with the same separators.
5. For `[first, last, date]`, emits all 6 permutations (`3!`) with separators.

All generated candidates are deduplicated with a `HashSet`, then uppercase variants are added, and final output is sorted.

## Notes

- Wordlist is memory-mapped for low I/O overhead.
- Password checks run in parallel using Rayon.
- Handles UTF-8 BOM and CRLF wordlists.
