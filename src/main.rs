mod boxtree;
mod css;
mod dom;
mod flex;
mod forms;
mod grid;
mod image;
mod layout;
mod math;
mod net;
mod page;
mod paint;
mod pix;
mod selector;
mod style;
mod svg;
mod table;
mod theme;
mod tui;
mod update;
mod values;

use page::{ImgMode, Opts};
use theme::Theme;
use std::io::{IsTerminal, Write};
use url::Url;

const HELP: &str = "weft - view websites in the terminal

Usage: weft [OPTIONS] [URL or file]

Run weft without an address in a terminal to start a web search.
Press s to search from any page, f to follow a link, and H to go back.

Options:
  -s, --search <QUERY> Search DuckDuckGo Lite (quote multi-word queries)
  --dump               Print the rendered page and exit
  --width <N>          Page width in characters (default: terminal width)
  --images <MODE>      pixels (default where the terminal supports it), ascii, blocks, or off
  --color <WHEN>       auto (default), always, or never (for --dump)
  --light, --dark      Override the site color scheme (default: follow terminal)
  --ascii              Use only plain ASCII characters for lines and bullets
  --user-agent <S>     Identify to sites as S
  -h, --help           Show this help
  -V, --version        Show the version
  --check-update       Check for a newer GitHub release
  --update             Verify and install the latest release
  --uninstall          Remove the weft binary from this machine
";

fn uninstall() -> ! {
    let exe = match std::env::current_exe().and_then(|p| p.canonicalize()) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("weft: cannot locate the weft binary: {}", e);
            std::process::exit(1);
        }
    };
    if exe.components().any(|c| c.as_os_str() == ".cargo") {
        eprintln!("weft was installed with cargo; run: cargo uninstall weft-browser");
        std::process::exit(1);
    }
    match std::fs::remove_file(&exe) {
        Ok(()) => {
            println!("Removed {}", exe.display());
            std::process::exit(0);
        }
        Err(e) => {
            eprintln!("weft: cannot remove {}: {}", exe.display(), e);
            std::process::exit(1);
        }
    }
}

pub struct Args {
    start: Option<Url>,
    pub dump: bool,
    pub width: Option<i32>,
    pub opts: Opts,
    scheme: Option<bool>,
    pub color: String,
    pub ascii: bool,
    pub format: String,
    pub ua: String,
    pub images_set: bool,
    pub keys: String,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        start: None,
        dump: false,
        width: None,
        opts: Opts { images: ImgMode::Ascii, dark: true, terminal_colors: true, pinned: true, aspect: 0.5 },
        scheme: None,
        color: "auto".into(),
        ascii: false,
        format: String::new(),
        ua: "Mozilla/5.0 (compatible; TextBrowser/0.1)".into(),
        images_set: false,
        keys: String::new(),
    };
    let mut set_start = |url| {
        if a.start.is_some() {
            return Err("expected a single address, file or search query".to_string());
        }
        a.start = Some(url);
        Ok(())
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = |name: &str| it.next().ok_or(format!("{} needs a value", name));
        match arg.as_str() {
            "-s" | "--search" => {
                let query = val("--search")?;
                set_start(search_url(&query)?)?;
            }
            "--dump" => a.dump = true,
            "--width" => a.width = Some(val("--width")?.parse().map_err(|_| "--width needs a number")?),
            "--images" => {
                a.images_set = true;
                a.opts.images = match val("--images")?.as_str() {
                    "pixels" => ImgMode::Pixels,
                    "ascii" => ImgMode::Ascii,
                    "blocks" => ImgMode::Blocks,
                    "off" => ImgMode::Off,
                    other => return Err(format!("unknown image mode: {}", other)),
                }
            }
            "--color" => a.color = val("--color")?,
            "--light" => a.scheme = Some(false),
            "--dark" => a.scheme = Some(true),
            "--ascii" => a.ascii = true,
            "--format" => a.format = val("--format")?,
            "--keys" => a.keys = val("--keys")?,
            "--user-agent" => a.ua = val("--user-agent")?,
            "-h" | "--help" => {
                print!("{}", HELP);
                std::process::exit(0);
            }
            "-V" | "--version" => {
                println!("weft {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--check-update" | "--update" => {
                if std::env::args().len() != 2 {
                    return Err(format!("run weft {arg} on its own"));
                }
                if let Err(e) = update::run(arg == "--update") {
                    eprintln!("weft: {e}");
                    std::process::exit(1);
                }
                std::process::exit(0);
            }
            "--uninstall" => uninstall(),
            s if s.starts_with('-') && s.len() > 1 => return Err(format!("unknown option: {}", s)),
            _ => set_start(to_url(&arg)?)?,
        }
    }
    Ok(a)
}

fn search_url(query: &str) -> Result<Url, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("Enter a search query".into());
    }
    Url::parse_with_params("https://lite.duckduckgo.com/lite/", [("q", query)]).map_err(|e| e.to_string())
}

pub fn to_url(s: &str) -> Result<Url, String> {
    let s = s.trim();
    if let Ok(u) = Url::parse(s) {
        if matches!(u.scheme(), "http" | "https" | "file" | "data") {
            return Ok(u);
        }
    }
    let p = std::path::Path::new(s);
    if p.exists() {
        let abs = std::fs::canonicalize(p).map_err(|e| e.to_string())?;
        return Url::from_file_path(abs).map_err(|_| "bad file path".to_string());
    }
    Url::parse(&format!("https://{}", s)).map_err(|e| format!("{}: {}", s, e))
}

fn dump(args: &Args, url: Url, theme: Theme) -> Result<(), String> {
    let f = net::Fetcher::new(&args.ua);
    let mut pg = page::load(&f, &url, None)?;
    for _ in 0..3 {
        match pg.refresh.clone() {
            Some(u) => pg = page::load(&f, &u, None)?,
            None => break,
        }
    }
    if args.opts.images != ImgMode::Off {
        let urls = page::image_urls(&pg);
        for (u, img) in page::fetch_images(&f, &urls) {
            pg.images.insert(u, img);
        }
    }
    let tty = std::io::stdout().is_terminal();
    let width = args.width.unwrap_or_else(|| {
        if tty {
            crossterm::terminal::size().map(|(w, _)| w as i32).unwrap_or(100)
        } else {
            100
        }
    });
    let images = if args.opts.images == ImgMode::Pixels { ImgMode::Ascii } else { args.opts.images };
    let opts = Opts { pinned: false, images, ..args.opts };
    let out = page::render(&pg, width.max(10), 40, &opts, None).ok_or("page has no content")?;
    let text = match args.format.as_str() {
        "html" => out.canvas.to_html(),
        _ if opts.terminal_colors => out.canvas.to_ansi(args.ascii, theme),
        _ => out.canvas.to_text(args.ascii),
    };
    let mut so = std::io::stdout().lock();
    so.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(())
}

fn main() {
    let worker = std::thread::Builder::new().stack_size(512 << 20).spawn(run).expect("thread");
    let code = worker.join().unwrap_or(101);
    std::process::exit(code);
}

fn run() -> i32 {
    let mut args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("weft: {}", e);
            return 2;
        }
    };
    let tty = std::io::stdout().is_terminal();
    let interactive = !args.dump && tty;
    let ansi = args.color == "always" || (tty && args.color != "never");
    args.opts.terminal_colors = interactive || (args.format != "html" && ansi);
    let query = tty && std::io::stdin().is_terminal() && args.opts.terminal_colors;
    let theme = Theme::detect(query, args.scheme);
    args.opts.dark = args.scheme.unwrap_or(theme.dark);
    let res = match (interactive, args.start.take()) {
        (true, start) => tui::run(&args, start, theme),
        (false, Some(url)) => dump(&args, url, theme),
        (false, None) => {
            print!("{}", HELP);
            return 2;
        }
    };
    if let Err(e) = res {
        eprintln!("weft: {}", e);
        return 1;
    }
    0
}
