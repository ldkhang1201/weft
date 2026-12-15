# Weft

Search the web, follow links, and read pages and PDFs in your terminal. Weft renders
HTML and CSS with its own Rust engine, including tables, forms, math, and
pixel images. It doesn't run JavaScript, so some sites may show only part
of a page.

## Install

The installer downloads the latest
[release](https://github.com/ldkhang1201/weft/releases) to `~/.local/bin`.
It supports macOS and Linux on x86_64 and arm64.

```sh
curl -fsSL https://raw.githubusercontent.com/ldkhang1201/weft/main/install.sh | sh
```

Make sure `~/.local/bin` is on your `PATH`. The installer accepts
`WEFT_INSTALL_DIR` for a custom directory and `WEFT_VERSION` for a specific
release tag such as `v1.3.0`.

You can also build from source with Rust.

```sh
cargo install --git https://github.com/ldkhang1201/weft
```

## Browse

```sh
weft                              # Start at the search prompt
weft --resume                     # Continue where you left off
weft -s "rust iterators"          # Open search results directly
weft https://doc.rust-lang.org    # Open a website
weft ./index.html                 # Read a local file
```

Type a query and press **Enter** to search DuckDuckGo Lite. Click a result
or press **f** and type the letters beside it. Press **H** to return to
the results.

| Keys | Action |
| --- | --- |
| `s` | Search the web |
| `o` / `O` | Open an address or file / edit the current address |
| `f` | Show shortcuts for links, buttons, and form fields |
| `H` / `L` | Go back / forward |
| `r` | Reload the page |
| `j` / `k` or `↓` / `↑` | Scroll down / up. Hold to accelerate |
| `d` / `u` | Move down / up half a page |
| `Space` / `b` | Move down / up a page |
| `g` / `G` | Jump to the top / bottom |
| `/` | Find text on the current page |
| `n` / `N` | Go to the next / previous match |
| `i` | Toggle images |
| `?` / `Esc` / `q` | Show help / cancel a prompt / quit |

## Continue reading

Run `weft --resume` (or `weft -r`) to reopen the last page or PDF.
You can also launch `weft` and press **Enter** at the empty search prompt.
Type a query there to start a new search instead.

Weft saves your reading position after a short pause and when you quit.
For PDFs it also remembers the page number, zoom, pan, colors, and text
or pixel view. If the terminal size changes, Weft adjusts the position
to the new layout. Use `weft --resume --images off` to resume in text view.

Weft keeps one local record in `$XDG_STATE_HOME/weft/session.json`
(default `~/.local/state/weft/session.json`). It includes the address,
which can contain search terms, and view settings. Weft skips form
submissions and URLs with embedded credentials. Dumps and pipes leave
the record alone.

- `weft --no-session example.com` skips reading and saving the record for this run.
- `weft --clear-session` deletes the record.

## Read PDFs

PDF support uses Poppler's `pdftotext` and `pdftoppm`. Install them with
`brew install poppler` on macOS or `sudo apt install poppler-utils` on
Debian and Ubuntu.

Follow a PDF link, press `o` to open a file, or start Weft with a path or URL.

```sh
weft ./paper.pdf
weft 'https://arxiv.org/pdf/2507.14397v2#page=3'
weft --dump ./paper.pdf > paper.txt
```

Kitty and Ghostty show the original layout in one continuous scroll.
Use `j`, `k`, or the mouse wheel to move through the document. Weft loads
nearby pages ahead of time so you can see the end of one page and the
start of the next together.

Paper and ink follow your terminal's background and text colors. Press
`c` to see the original colors for photos or charts. The switch applies
to the current PDF.

Other terminals, `--images off`, and `--dump` use extracted text. Scanned
pages without a text layer require pixel view. Weft doesn't perform OCR.

| Keys | Action |
| --- | --- |
| `[` / `]` | Previous / next page |
| `p` | Enter a page number and press Enter |
| `+` / `-` / `0` | Zoom in / out / fit to width |
| `h` / `l` | Pan left / right when zoomed in |
| `c` | Switch between terminal and original colors in pixel view |
| `i` | Switch between pixel and text views |
| `/` | Search the document in text view. Use `n` / `N` to move between matches |

Press `H` to return to the page that linked to the PDF.

## Images and colors

Weft shows pixel images by default in Kitty and Ghostty. Start with
`--images off` to skip image downloads. Press `i` to load them on the
current page. In another terminal that supports the Kitty graphics
protocol, use `--images on` to enable images.

Weft follows your terminal's colors. Use `--light` or `--dark` to override
the color scheme requested from websites.

## Print or pipe a page

`--dump` prints the rendered page and exits. Weft does this automatically
when you pipe or redirect output. Both paths skip image downloads and keep
available alt text and captions.

```sh
weft --dump --width 100 example.com
weft --dump --search "rust iterators"
weft ./index.html > page.txt
```

Use `--color always` to keep ANSI colors in a pipe or `--color never` to
disable them. Run `weft --help` for more options.

## Update or uninstall

```sh
weft --version     # Show the installed version and check for a newer release
weft --update      # Verify and install a newer release
weft --uninstall   # Remove the binary
```

`weft --version` (or `-V`) prints the installed version even when GitHub is
unreachable. Only `--update` installs a release. It verifies the archive's
SHA-256 checksum before replacing the binary. Restart Weft to use the update.

Interactive sessions also check for updates in the background and cache
the result for 24 hours. Set `WEFT_NO_UPDATE_CHECK=1` to disable background
checks. Explicit version and update commands still contact GitHub.

If you installed with Cargo, rerun the Cargo install command to update or
run `cargo uninstall weft-browser` to remove Weft.
