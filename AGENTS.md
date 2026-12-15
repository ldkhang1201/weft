# AGENTS.md

## What this is

Single-crate Rust project (no workspace): published as `weft-browser` on crates.io (the name `weft` was taken), but the binary is `weft` via the explicit `[[bin]]` in `Cargo.toml`. Fetches a URL, parses HTML/CSS, and renders it as terminal text/ANSI. Architecture lives in `src/`:

- `page.rs` orchestrates the pipeline: `net` (fetch, `ureq`) → `dom` (html5ever) → `css`/`selector`/`style` → `layout` (+ `flex`, `grid`, `table`) → `paint` → `tui` (interactive, crossterm) or `--dump` output.
- `main.rs` runs everything on a worker thread with a 512 MB stack because parsing/layout recurse deeply on real-world DOMs. Don't remove or shrink this.
- Output paths: TUI when stdout is a tty, `dump()` otherwise or with `--dump`. The TUI uses `--images on|off` for pixel images. Dumps skip image downloads and rendering.

## Commands

```sh
cargo build --release   # smoke checks run target/release/weft, not the debug build
cargo run -- --dump --width 100 <url-or-file>
```

There are no unit tests and no CI. Verification is the smoke script:

```sh
cargo build --release
python3 tools/check.py tools/sites.txt 100
```

It dumps each URL (network required) and flags `WIDE` (line exceeds width), `GAPS` (>8 blank lines), `CRASH` (non-zero exit). To check one URL, put it in a file and pass that instead of `sites.txt`. To reproduce a flag it reports, run the same `--dump --images off --width N` command on that URL.

`tools/edge/e1.html` and `e2.html` are local edge-case pages (floats, long words, tables, positioning) — quick no-network checks: `cargo run -- --dump tools/edge/e1.html`.

## CLI quirks

- `--format html` and `--keys` are parsed by `main.rs` but not listed in `--help`. `--format html` makes `--dump` emit serialized rendered HTML; `--keys` feeds keystrokes into the TUI (scripted input, see `tui.rs` `replay`).
- Bare arguments that aren't options are treated as a URL or an existing file path (`main.rs::to_url`).

## Tools (macOS-only)

`tools/termshot.py` screenshots the TUI in Ghostty for visual checks; needs PyObjC (`Quartz`) and `screencapture`. Usage: `python3 tools/termshot.py OUT.png SECONDS weft --width 120 <url>` (run the binary from `target/release`).

## Conventions

- No rustfmt/clippy config; standard `cargo fmt` / `cargo clippy` apply. Edition 2021, no `#[test]`s anywhere — if you add behavior, verify via the smoke script or a local `--dump`.
