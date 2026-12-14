# weft

A web browser for the terminal. weft fetches a page, parses the HTML/CSS with
its own engine, and renders the result as styled text in your terminal —
links, colors, tables, forms, and images (as terminal pixels, blocks, or
ASCII).

```sh
curl -fsSL https://raw.githubusercontent.com/ldkhang1201/weft/main/install.sh | sh
```

Prebuilt binaries for macOS and Linux (x86_64, arm64) are on the
[releases page](https://github.com/ldkhang1201/weft/releases). Set
`WEFT_INSTALL_DIR` to change the install location (default `~/.local/bin`) or
`WEFT_VERSION=v0.1.0` to pin a version. To uninstall, run `weft --uninstall`.

With a Rust toolchain you can also build from source:

```sh
cargo install --git https://github.com/ldkhang1201/weft
```

## Usage

```sh
weft example.com                     # interactive TUI
weft --dump --width 100 example.com  # print the rendered page and exit
weft --dump page.html                # render a local file, no network
```

Options: `--images pixels|ascii|blocks|off`, `--color always|auto|never`,
`--light`, `--dark`, `--ascii` (plain ASCII output), `--width N`, `--user-agent S`.

Weft uses your terminal's default background and text colors. At startup it
checks the terminal palette to choose a light or dark site theme and adjust
link, border, and panel contrast. If the terminal can't report its colors,
Weft checks `COLORFGBG` and otherwise assumes a dark background. Use `--light`
or `--dark` to override the site's `prefers-color-scheme` setting.

In the TUI, press `?` for the key list: `j/k` scroll, `f` follow links,
`o` open an address, `H/L` back/forward, `/` find in page, `i` cycle image
modes, `q` quit.

## Status

Early and experimental: it implements a useful subset of HTML5 and CSS
(flexbox, grid, tables, floats), not the full web platform. No JavaScript.
