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

## Updates

```sh
weft --check-update   # compare your version with the latest GitHub release
weft --update         # install the release if it is newer
```

On macOS and Linux (x86_64 and arm64), `--update` downloads the archive for
your platform and checks its SHA256 against the release's `SHA256SUMS`.
It stages the new binary in the install directory and replaces the running
executable in one rename. The next launch uses the new version.

If your version predates `--update`, rerun the installer above. For a Cargo
installation, rerun the `cargo install` command you used to install Weft.

The TUI checks GitHub in the background at startup and briefly shows a
notice when an update is available. It caches the latest version for 24
hours. Set `WEFT_NO_UPDATE_CHECK=1` to disable background checks. The two
commands above always check GitHub directly. Dump mode skips update checks.

## Usage

```sh
weft                                 # start at the web search prompt
weft -s "rust programming language"   # go straight to search results
weft example.com                     # interactive TUI
weft --dump --width 100 example.com  # print the rendered page and exit
weft --dump page.html                # render a local file, no network
```

Run `weft` in a terminal, type a query, and press Enter to search DuckDuckGo
Lite. On any page, press `s` to start another search. Press Esc to cancel.

Tap `j`, `k`, or the up/down arrows to scroll one line. Hold a key or
scroll the wheel quickly to speed up. Pause or reverse direction to
return to the normal speed.

To open a result, click its title or press `f` and
type the letters shown beside it. Press `H` to return to the results or
`L` to go forward. Use `/` to find text on the current page.

You can also use `-s` or `--search` with `--dump` to print the results.
Quote multi-word queries so the shell passes them as one argument.

Options: `--images pixels|ascii|blocks|off`, `--color always|auto|never`,
`--light`, `--dark`, `--ascii` (plain ASCII output), `--width N`, `--user-agent S`.

Weft uses your terminal's default background and text colors. At startup it
checks the terminal palette to choose a light or dark site theme and adjust
link, border, and panel contrast. If the terminal can't report its colors,
Weft checks `COLORFGBG` and otherwise assumes a dark background. Use `--light`
or `--dark` to override the site's `prefers-color-scheme` setting.

In the TUI, press `o` to open an address or file, `i` to cycle image
modes, `?` for the key list, and `q` to quit.

## Status

Early and experimental: it implements a useful subset of HTML5 and CSS
(flexbox, grid, tables, floats), not the full web platform. No JavaScript.
