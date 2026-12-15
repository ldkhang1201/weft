mod reader;
mod resume;

use crate::dom::NodeId;
use crate::forms;
use crate::image::Img;
use crate::layout::{cwid, swidth};
use crate::net::Fetcher;
use crate::page::{self, Opts, Page};
use crate::paint::{self, Canvas, Cell, Output, BOLD, CONT, FILLED};
use crate::session::{self, Position};
use crate::theme::{readable, Theme};
use crate::values::Color;
use crate::Args;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use crossterm::{cursor, execute, terminal};
use std::io::Write;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use url::Url;

enum Msg {
    Update(String),
    Pdf(u64, usize, Result<crate::pdf::Raster, String>),
    Loaded(u64, Box<Result<Page, String>>),
    Images(u64, Vec<(String, Arc<Img>)>),
}

enum Loading {
    Pdf,
    Page { url: String, remember: bool },
    Images(Vec<String>),
}

enum Prompt {
    PdfPage,
    Open,
    Search,
    Find,
    Input(NodeId),
}

enum Mode {
    Normal,
    Hints(String, Vec<(String, usize)>),
    Prompt(Prompt, String),
    Select(NodeId, Vec<(NodeId, String)>, usize),
    Help,
}

struct Entry {
    remember: bool,
    page: Page,
    scroll: i32,
}

struct ScrollBurst {
    step: i32,
    last: Instant,
    repeats: u8,
}

struct App {
    fetcher: Fetcher,
    opts: Opts,
    ascii: bool,
    truecolor: bool,
    theme: Theme,
    hist: Vec<Entry>,
    saved: Option<Position>,
    restoring: Option<Position>,
    image_override: Option<bool>,
    cur: usize,
    out: Option<Output>,
    w: i32,
    h: i32,
    sx: i32,
    sy: i32,
    scroll_burst: Option<ScrollBurst>,
    mode: Mode,
    status: String,
    update: Option<(String, Instant)>,
    loading: Option<Loading>,
    epoch: u64,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    matches: Vec<(i32, i32, i32)>,
    match_i: usize,
    show_pinned: bool,
    relayout_at: Option<Instant>,
    pending_anchor: Option<String>,
    quit: bool,
    pix: std::cell::RefCell<crate::pix::PixAlloc>,
    images: bool,
    pix_ok: bool,
    strip: reader::Strip,
    outbox: Vec<u8>,
    cell_w: i32,
    cell_h: i32,
    tmux: bool,
    replay: std::collections::VecDeque<char>,
    replay_at: Option<Instant>,
    hops: u32,
}

const KEYS: &str = " j/k scroll  f follow  s search  o open  H/L back/fwd  / find  ? help  q quit";

const WELCOME: &[&str] = &[
    "Type a query and press Enter.",
    "",
    "f       Follow a result by its label",
    "H       Go back to the results",
    "s       Start a new search",
    "",
    "Esc cancels. Then o opens a URL or file,",
    "and q quits.",
];

const HELP: &[&str] = &[
    "weft keys",
    "",
    "j / k, up/down     tap for one line, hold to accelerate",
    "mouse wheel        scroll faster with rapid turns",
    "d / u              scroll half a page",
    "space / b          scroll a full page",
    "g / G              top / bottom",
    "h / l              scroll sideways (wide pages)",
    "f                  follow: show a letter on each link, button and field",
    "F                  open the page's article list (feed), if it has one",
    "mouse click        activate what is under the pointer",
    "s                  search the web with DuckDuckGo Lite",
    "o / O              open an address / edit the current address",
    "H / L              back / forward",
    "r                  reload",
    "/  then n / N      find in page, next / previous match",
    "i                  toggle pixel images on or off",
    "x                  show or hide pinned bars and overlays",
    "q                  quit",
    "",
    "In a text field: Enter submits, Tab keeps the text, Esc cancels.",
    "",
    "press any key to close",
];

fn labels(n: usize) -> Vec<String> {
    let alpha: Vec<char> = "asdfghjklqwertyuiopzxcvbnm".chars().collect();
    let len = if n <= 26 {
        1
    } else if n <= 676 {
        2
    } else {
        3
    };
    (0..n)
        .map(|mut i| {
            let mut s = Vec::new();
            for _ in 0..len {
                s.push(alpha[i % 26]);
                i /= 26;
            }
            s.iter().collect()
        })
        .collect()
}

impl App {
    fn page(&self) -> Option<&Page> {
        self.hist.get(self.cur).map(|e| &e.page)
    }

    fn view_h(&self) -> i32 {
        (self.h - 2).max(1)
    }

    fn max_scroll(&self) -> i32 {
        let Some(o) = self.out.as_ref() else {
            return 0;
        };
        let vh = self.view_h();
        let covered: i32 = if self.show_pinned {
            o.layers
                .iter()
                .filter(|l| l.y > vh / 2 && l.y + l.canvas.rows.len() as i32 >= vh - 1)
                .map(|l| (vh - l.y).clamp(0, vh / 2))
                .max()
                .unwrap_or(0)
        } else {
            0
        };
        (o.canvas.rows.len() as i32 + covered - vh).max(0)
    }

    fn scroll_to(&mut self, y: i32) {
        if matches!(self.loading, Some(Loading::Images(_))) {
            self.restoring = None;
        }
        self.sy = y.clamp(0, self.max_scroll());
        self.pdf_at_line(self.sy);
    }

    fn scroll_by(&mut self, delta: i32) {
        if self.pdf_pixels() {
            self.scroll_pdf(delta);
        } else {
            self.scroll_to(self.sy + delta);
        }
    }

    fn scroll_lines(&mut self, step: i32) {
        let now = Instant::now();
        // The signed step distinguishes both direction and keyboard vs wheel.
        let repeats = match &self.scroll_burst {
            Some(b) if b.step == step && now.duration_since(b.last) < Duration::from_millis(120) => {
                b.repeats.saturating_add(1)
            }
            _ => 0,
        };
        // Keep the first two inputs precise, then add a line every two repeats.
        let extra = i32::from(repeats / 2).min((self.view_h() / 6).clamp(1, 6));
        self.scroll_by(step + step.signum() * extra);
        self.scroll_burst = Some(ScrollBurst { step, last: now, repeats });
    }

    fn navigate(&mut self, url: Url) {
        self.restoring = None;
        self.load(url, None, true);
    }

    fn load(&mut self, url: Url, post: Option<String>, remember: bool) {
        self.strip.in_flight.clear();
        self.epoch += 1;
        let epoch = self.epoch;
        let tx = self.tx.clone();
        let f = self.fetcher.clone();
        self.loading = Some(Loading::Page { url: url.to_string(), remember: remember && session::remember(&url) });
        self.status.clear();
        let _ = std::thread::Builder::new().stack_size(256 << 20).spawn(move || {
            let res = page::load(&f, &url, post.as_deref());
            let _ = tx.send(Msg::Loaded(epoch, Box::new(res)));
        });
    }

    fn load_images(&mut self) {
        if !self.images || self.loading.is_some() {
            return;
        }
        if let Some(page) = self.page() {
            let mut urls = page::image_urls(page);
            urls.retain(|u| !page.images.contains_key(u));
            self.fetch_batch(urls);
        }
    }

    // Schedule one batch at a time so toggling off also stops queued requests.
    fn fetch_batch(&mut self, mut urls: Vec<String>) {
        if urls.is_empty() {
            self.loading = None;
            return;
        }
        let remaining = urls.split_off(urls.len().min(6));
        self.loading = Some(Loading::Images(remaining));
        let epoch = self.epoch;
        let tx = self.tx.clone();
        let f = self.fetcher.clone();
        std::thread::spawn(move || {
            let images = page::fetch_images(&f, urls);
            let _ = tx.send(Msg::Images(epoch, images));
        });
    }

    fn measure_cells(&mut self) {
        if let Ok(ws) = terminal::window_size() {
            if ws.width > 0 && ws.height > 0 && ws.columns > 0 && ws.rows > 0 {
                self.cell_w = (ws.width / ws.columns).max(1) as i32;
                self.cell_h = (ws.height / ws.rows).max(1) as i32;
            }
        }
    }

    fn reset_pix(&mut self) {
        if matches!(self.loading, Some(Loading::Pdf)) {
            self.epoch += 1;
            self.loading = None;
        }
        self.strip.clear(&mut self.outbox, self.tmux);
        let ids = self.pix.borrow_mut().reset();
        for id in ids {
            crate::pix::delete(&mut self.outbox, id, self.tmux);
        }
    }

    fn rerender(&mut self) {
        self.relayout_at = None;
        if self.pdf_pixels() {
            self.render_pdf();
            return;
        }
        let (w, h) = (self.w.max(10), self.view_h());
        let opts = Opts { pinned: true, aspect: self.cell_w as f32 / self.cell_h.max(1) as f32, ..self.opts };
        self.out = self.page().and_then(|p| page::render(p, w, h, &opts, self.images.then_some(&self.pix)));
        let pend = std::mem::take(&mut self.pix.borrow_mut().pending);
        for p in pend {
            crate::pix::transmit(&mut self.outbox, &p, self.cell_w, self.cell_h, self.tmux);
        }
        self.sy = self.sy.clamp(0, self.max_scroll());
        let max_x = self.out.as_ref().map(|o| o.canvas.w - self.w).unwrap_or(0).max(0);
        self.sx = self.sx.clamp(0, max_x);
        if let Some(a) = self.pending_anchor.take() {
            self.goto_anchor(&a);
        }
        self.restore_text();
        if !self.matches.is_empty() {
            self.matches.clear();
        }
    }

    fn goto_anchor(&mut self, name: &str) {
        let y = self.out.as_ref().and_then(|o| o.anchors.get(name).copied());
        match y {
            Some(y) => {
                self.scroll_to(y);
                self.pdf_at_line(y);
            }
            None if name.is_empty() || name == "top" => self.scroll_to(0),
            None => self.status = format!("No place named #{} on this page", name),
        }
    }

    fn on_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Pdf(epoch, number, result) => self.pdf_result(epoch, number, result),
            Msg::Update(message) => self.update = Some((message, Instant::now() + Duration::from_secs(8))),
            Msg::Loaded(epoch, res) => {
                if epoch != self.epoch {
                    return;
                }
                match *res {
                    Ok(mut pg) => {
                        let remember = matches!(self.loading, Some(Loading::Page { remember: true, .. }))
                            && pg.status < 400 && session::remember(&pg.url);
                        if let Some(u) = pg.refresh.clone().filter(|_| self.hops < 3) {
                            self.hops += 1;
                            self.load(u, None, remember);
                            return;
                        }
                        self.hops = 0;
                        if let Some(e) = self.hist.get_mut(self.cur) {
                            e.scroll = self.sy;
                        }
                        self.hist.truncate(self.cur + 1);
                        if self.hist.len() >= 30 {
                            self.hist.remove(0);
                        }
                        self.prepare_view(&mut pg);
                        if pg.status >= 400 {
                            self.status = format!("The site answered with error {}", pg.status);
                        }
                        self.reset_pix();
                        self.hist.push(Entry { page: pg, scroll: 0, remember });
                        self.cur = self.hist.len() - 1;
                        self.sy = 0;
                        self.sx = 0;
                        self.scroll_burst = None;
                        self.mode = Mode::Normal;
                        self.loading = None;
                        self.load_images();
                        self.rerender();
                        let words = self
                            .out
                            .as_ref()
                            .map(|o| o.canvas.rows.iter().flatten().filter(|c| c.ch.is_alphanumeric()).count())
                            .unwrap_or(0);
                        let (scripted, has_feed) = self.page().map(|p| (p.scripted, p.feed.is_some())).unwrap_or((false, false));
                        if scripted && words < 600 && self.status.is_empty() {
                            self.status = if has_feed {
                                "This page fills itself in with JavaScript, which weft does not run yet. Press F for its article list.".into()
                            } else {
                                "This page fills itself in with JavaScript, which weft does not run yet.".into()
                            };
                        }
                    }
                    Err(e) => {
                        self.restoring = None;
                        self.loading = None;
                        if self.pdf_pixels() {
                            self.render_pdf();
                        }
                        self.status = format!("Could not open the page: {}", e);
                    }
                }
            }
            Msg::Images(epoch, images) => {
                if epoch != self.epoch {
                    return;
                }
                let Some(Loading::Images(remaining)) = self.loading.take() else {
                    return;
                };
                if !images.is_empty() {
                    self.hist[self.cur].page.images.extend(images);
                    self.relayout_at.get_or_insert_with(|| Instant::now() + Duration::from_millis(250));
                }
                if remaining.is_empty() && (self.relayout_at.is_some() || self.restoring.is_some()) {
                    self.rerender();
                }
                self.fetch_batch(remaining);
            }
        }
    }

    fn go_hist(&mut self, delta: i32) {
        let n = self.cur as i32 + delta;
        if self.hist.is_empty() || n < 0 || n >= self.hist.len() as i32 {
            self.status = if delta < 0 { "No earlier page".into() } else { "No later page".into() };
            return;
        }
        self.epoch += 1;
        self.loading = None;
        self.restoring = None;
        self.hist[self.cur].scroll = self.sy;
        self.reset_pix();
        self.sx = 0;
        self.cur = n as usize;
        self.load_images();
        self.sy = self.hist[self.cur].scroll;
        self.rerender();
    }

    fn cell_at(&self, vx: i32, vy: i32) -> Option<Cell> {
        let out = self.out.as_ref()?;
        let c = &out.canvas;
        let blank = Cell { ch: ' ', fg: c.fg, bg: c.bg, attr: FILLED, line: 0, target: 0, img: 0 };
        let (px, py) = (vx + self.sx, vy + self.sy);
        let mut cell = if py >= 0 && (py as usize) < c.rows.len() && px >= 0 && px < c.w {
            c.rows[py as usize][px as usize]
        } else {
            blank
        };
        if self.show_pinned {
            for l in &out.layers {
                let (lx, ly) = (vx - l.x, vy - l.y);
                if lx < 0 || ly < 0 || lx >= l.canvas.w || ly as usize >= l.canvas.rows.len() {
                    continue;
                }
                let lc = l.canvas.rows[ly as usize][lx as usize];
                if lc.ch == '\0' && lc.attr & FILLED == 0 {
                    continue;
                }
                if lc.ch == '\0' {
                    cell.bg = lc.bg.over(cell.bg);
                    if cell.img == 0 {
                        cell.fg = lc.bg.over(cell.fg);
                    }
                    cell.target = 0;
                } else {
                    let bg = if lc.attr & FILLED != 0 { lc.bg.over(cell.bg) } else { cell.bg };
                    cell = Cell { bg: Color { a: 255, ..bg }, ..lc };
                }
            }
        }
        Some(cell)
    }

    fn target_pos(&self, i: usize) -> Option<(i32, i32)> {
        let out = self.out.as_ref()?;
        let t = &out.targets[i];
        let (x, y) = match t.layer {
            Some(l) => {
                if !self.show_pinned {
                    return None;
                }
                let l = out.layers.get(l)?;
                (l.x + t.x, l.y + t.y)
            }
            None => (t.x - self.sx, t.y - self.sy),
        };
        if x < 0 || y < 0 || x >= self.w || y >= self.view_h() {
            return None;
        }
        let c = self.cell_at(x, y)?;
        if c.target as usize == i + 1 {
            Some((x, y))
        } else {
            None
        }
    }

    fn start_hints(&mut self) {
        let n = self.out.as_ref().map(|o| o.targets.len()).unwrap_or(0);
        let mut vis: Vec<(i32, i32, usize)> = (0..n).filter_map(|i| self.target_pos(i).map(|(x, y)| (y, x, i))).collect();
        vis.sort();
        if vis.is_empty() {
            self.status = "Nothing to follow on this screen".into();
            return;
        }
        let ls = labels(vis.len());
        self.mode = Mode::Hints(String::new(), ls.into_iter().zip(vis.into_iter().map(|v| v.2)).collect());
    }

    fn set_checked(&mut self, node: NodeId) {
        let Some(e) = self.hist.get_mut(self.cur) else {
            return;
        };
        let doc = &mut e.page.doc;
        let ty = doc.attr(node, "type").unwrap_or("").to_ascii_lowercase();
        if ty == "radio" {
            let name = doc.attr(node, "name").unwrap_or("").to_string();
            let form = forms::form_of(doc, node);
            let peers: Vec<NodeId> = (0..doc.nodes.len())
                .filter(|&n| {
                    doc.tag(n) == "input"
                        && doc.attr(n, "type").is_some_and(|t| t.eq_ignore_ascii_case("radio"))
                        && doc.attr(n, "name").unwrap_or("") == name
                        && forms::form_of(doc, n) == form
                })
                .collect();
            for p in peers {
                doc.remove_attr(p, "checked");
            }
            doc.set_attr(node, "checked", "");
        } else if doc.attr(node, "checked").is_some() {
            doc.remove_attr(node, "checked");
        } else {
            doc.set_attr(node, "checked", "");
        }
    }

    fn submit(&mut self, node: NodeId) {
        let Some(p) = self.page() else {
            return;
        };
        match forms::submit(&p.doc, &p.base, &p.url, node) {
            Some((url, body)) => self.load(url, body, false),
            None => self.status = "This control needs JavaScript, which weft does not run yet".into(),
        }
    }

    fn activate(&mut self, node: NodeId) {
        let Some(p) = self.page() else {
            return;
        };
        let doc = &p.doc;
        let tag = doc.tag(node).to_string();
        match tag.as_str() {
            "a" | "iframe" | "video" | "audio" => {
                let href = doc.attr(node, if tag == "a" { "href" } else { "src" }).unwrap_or("").trim().to_string();
                if let Some(frag) = href.strip_prefix('#') {
                    let frag = frag.to_string();
                    self.goto_anchor(&frag);
                    return;
                }
                let lower = href.to_ascii_lowercase();
                if lower.starts_with("javascript:") {
                    self.status = "This link needs JavaScript, which weft does not run yet".into();
                    return;
                }
                match p.base.join(&href) {
                    Ok(u) if matches!(u.scheme(), "http" | "https" | "file" | "data") => {
                        let mut a = u.clone();
                        a.set_fragment(None);
                        let mut b = p.url.clone();
                        b.set_fragment(None);
                        if a == b && u.fragment().is_some() {
                            let frag = u.fragment().unwrap_or("").to_string();
                            self.goto_anchor(&frag);
                        } else {
                            self.navigate(u);
                        }
                    }
                    Ok(u) => self.status = format!("weft cannot open {} links: {}", u.scheme(), href),
                    Err(_) => self.status = format!("Not a valid address: {}", href),
                }
            }
            "input" => {
                let ty = doc.attr(node, "type").unwrap_or("text").to_ascii_lowercase();
                match ty.as_str() {
                    "checkbox" | "radio" => {
                        self.set_checked(node);
                        self.rerender();
                    }
                    "submit" | "image" => self.submit(node),
                    "button" | "reset" | "file" => {
                        self.status = "This button needs JavaScript, which weft does not run yet".into()
                    }
                    _ => {
                        let v = doc.attr(node, "value").unwrap_or("").to_string();
                        self.mode = Mode::Prompt(Prompt::Input(node), v);
                    }
                }
            }
            "textarea" => {
                let v = doc.attr(node, "data-kh-value").map(|s| s.to_string()).unwrap_or_else(|| doc.text(node));
                self.mode = Mode::Prompt(Prompt::Input(node), v.replace('\n', " "));
            }
            "button" => {
                let ty = doc.attr(node, "type").unwrap_or("submit").to_ascii_lowercase();
                if ty == "submit" && forms::form_of(doc, node).is_some() {
                    self.submit(node);
                } else {
                    self.status = "This button needs JavaScript, which weft does not run yet".into();
                }
            }
            "select" => {
                let opts: Vec<(NodeId, String)> = doc
                    .descendants(node)
                    .into_iter()
                    .filter(|&o| doc.tag(o) == "option")
                    .map(|o| (o, doc.text(o).split_whitespace().collect::<Vec<_>>().join(" ")))
                    .collect();
                if opts.is_empty() {
                    return;
                }
                let sel = opts.iter().position(|(o, _)| doc.attr(*o, "selected").is_some()).unwrap_or(0);
                self.mode = Mode::Select(node, opts, sel);
            }
            "summary" => {
                if let Some(parent) = doc.nodes[node].parent {
                    let open = doc.attr(parent, "open").is_some();
                    let d = &mut self.hist[self.cur].page.doc;
                    if open {
                        d.remove_attr(parent, "open");
                    } else {
                        d.set_attr(parent, "open", "");
                    }
                    self.rerender();
                }
            }
            "label" => {
                let target = match doc.attr(node, "for") {
                    Some(id) => (0..doc.nodes.len()).find(|&n| doc.el(n).is_some_and(|e| e.id.as_deref() == Some(id))),
                    None => doc
                        .descendants(node)
                        .into_iter()
                        .find(|&n| matches!(doc.tag(n), "input" | "select" | "textarea" | "button")),
                };
                if let Some(t) = target {
                    if t != node {
                        self.activate(t);
                    }
                }
            }
            _ => {}
        }
    }

    fn find(&mut self, q: &str) {
        self.matches.clear();
        let q: Vec<char> = q.to_lowercase().chars().collect();
        let Some(out) = &self.out else {
            return;
        };
        if q.is_empty() {
            return;
        }
        for (y, row) in out.canvas.rows.iter().enumerate() {
            let cells: Vec<(usize, char)> = row
                .iter()
                .enumerate()
                .filter(|(_, c)| c.attr & CONT == 0)
                .map(|(x, c)| (x, Canvas::char_at(c, false).to_lowercase().next().unwrap_or(' ')))
                .collect();
            let mut i = 0;
            while i + q.len() <= cells.len() {
                if (0..q.len()).all(|k| cells[i + k].1 == q[k]) {
                    let x0 = cells[i].0 as i32;
                    let x1 = cells[i + q.len() - 1].0 as i32;
                    self.matches.push((y as i32, x0, x1));
                    i += q.len();
                } else {
                    i += 1;
                }
            }
        }
        if self.matches.is_empty() {
            self.status = "Not found on this page".into();
            return;
        }
        self.match_i = self.matches.iter().position(|m| m.0 >= self.sy).unwrap_or(0);
        self.show_match();
    }

    fn show_match(&mut self) {
        if let Some(&(y, _, _)) = self.matches.get(self.match_i) {
            if y < self.sy || y >= self.sy + self.view_h() {
                self.scroll_to(y - self.view_h() / 3);
            }
            self.pdf_at_line(y);
            self.status = format!("Match {} of {}", self.match_i + 1, self.matches.len());
        }
    }

    fn commit_input(&mut self, node: NodeId, text: &str) {
        if let Some(e) = self.hist.get_mut(self.cur) {
            let attr = if e.page.doc.tag(node) == "textarea" { "data-kh-value" } else { "value" };
            e.page.doc.set_attr(node, attr, text);
        }
    }

    fn on_key(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match std::mem::replace(&mut self.mode, Mode::Normal) {
            Mode::Help => {}
            Mode::Hints(mut typed, labels) => match k.code {
                KeyCode::Esc => {}
                KeyCode::Backspace => {
                    typed.pop();
                    self.mode = Mode::Hints(typed, labels);
                }
                KeyCode::Char(c) if !ctrl => {
                    typed.push(c.to_ascii_lowercase());
                    if let Some((_, i)) = labels.iter().find(|(l, _)| *l == typed) {
                        let node = self.out.as_ref().map(|o| o.targets[*i].node);
                        if let Some(n) = node {
                            self.activate(n);
                        }
                    } else if labels.iter().any(|(l, _)| l.starts_with(&typed)) {
                        self.mode = Mode::Hints(typed, labels);
                    }
                }
                _ => {}
            },
            Mode::Select(node, opts, mut sel) => match k.code {
                KeyCode::Esc | KeyCode::Char('q') => {}
                KeyCode::Down | KeyCode::Char('j') => {
                    sel = (sel + 1).min(opts.len() - 1);
                    self.mode = Mode::Select(node, opts, sel);
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    sel = sel.saturating_sub(1);
                    self.mode = Mode::Select(node, opts, sel);
                }
                KeyCode::Enter => {
                    if let Some(e) = self.hist.get_mut(self.cur) {
                        for (o, _) in &opts {
                            e.page.doc.remove_attr(*o, "selected");
                        }
                        e.page.doc.set_attr(opts[sel].0, "selected", "");
                    }
                    self.rerender();
                }
                _ => self.mode = Mode::Select(node, opts, sel),
            },
            Mode::Prompt(kind, mut text) => match k.code {
                KeyCode::Esc => {}
                KeyCode::Char('c') if ctrl => {}
                KeyCode::Char('u') if ctrl => {
                    text.clear();
                    self.mode = Mode::Prompt(kind, text);
                }
                KeyCode::Backspace => {
                    text.pop();
                    self.mode = Mode::Prompt(kind, text);
                }
                KeyCode::Char(c) if !ctrl => {
                    text.push(c);
                    self.mode = Mode::Prompt(kind, text);
                }
                KeyCode::Tab => {
                    if let Prompt::Input(node) = kind {
                        self.commit_input(node, &text);
                        self.rerender();
                    } else {
                        self.mode = Mode::Prompt(kind, text);
                    }
                }
                KeyCode::Enter => match kind {
                    Prompt::Open if text.trim().is_empty() => {}
                    Prompt::Search if text.is_empty() && self.hist.is_empty() && self.saved.is_some() => self.resume(),
                    Prompt::Search if text.trim().is_empty() => self.mode = Mode::Prompt(kind, String::new()),
                    Prompt::Open | Prompt::Search => {
                        let url = if matches!(kind, Prompt::Search) {
                            crate::search_url(&text)
                        } else {
                            crate::to_url(&text)
                        };
                        match url {
                            Ok(u) => self.navigate(u),
                            Err(e) => self.status = e,
                        }
                    }
                    Prompt::Find => self.pdf_find(&text),
                    Prompt::PdfPage => self.pdf_jump(text.trim().parse().unwrap_or(0), false),
                    Prompt::Input(node) => {
                        self.commit_input(node, &text);
                        let is_area = self.page().is_some_and(|p| p.doc.tag(node) == "textarea");
                        let has_form = self.page().is_some_and(|p| forms::form_of(&p.doc, node).is_some());
                        if !is_area && has_form {
                            self.rerender();
                            self.submit(node);
                        } else {
                            self.rerender();
                        }
                    }
                },
                _ => self.mode = Mode::Prompt(kind, text),
            },
            Mode::Normal => {
                let page = self.view_h();
                if !self.status.is_empty() && self.matches.is_empty() {
                    self.status.clear();
                }
                match k.code {
                    code if !ctrl && self.pdf_key(code) => {}
                    KeyCode::Char('c') if ctrl => self.quit = true,
                    KeyCode::Char('q') => self.quit = true,
                    KeyCode::Char('j') | KeyCode::Down => return self.scroll_lines(1),
                    KeyCode::Char('k') | KeyCode::Up => return self.scroll_lines(-1),
                    KeyCode::Char('d') => self.scroll_by(page / 2),
                    KeyCode::Char('u') => self.scroll_by(-page / 2),
                    KeyCode::Char(' ') | KeyCode::PageDown => self.scroll_by(page - 1),
                    KeyCode::Char('f') if ctrl => self.scroll_by(page - 1),
                    KeyCode::Char('b') | KeyCode::PageUp => self.scroll_by(1 - page),
                    KeyCode::Char('g') | KeyCode::Home => self.scroll_to(0),
                    KeyCode::Char('G') | KeyCode::End => self.scroll_to(i32::MAX / 2),
                    KeyCode::Char('h') | KeyCode::Left => self.sx = (self.sx - 8).max(0),
                    KeyCode::Char('l') | KeyCode::Right => {
                        let max_x = self.out.as_ref().map(|o| o.canvas.w - self.w).unwrap_or(0).max(0);
                        self.sx = (self.sx + 8).min(max_x);
                    }
                    KeyCode::Char('f') => self.start_hints(),
                    KeyCode::Char('F') => match self.page().and_then(|p| p.feed.clone()) {
                        Some(u) => self.navigate(u),
                        None => self.status = "This page does not offer an article list".into(),
                    },
                    KeyCode::Char('s') => self.mode = Mode::Prompt(Prompt::Search, String::new()),
                    KeyCode::Char('o') => self.mode = Mode::Prompt(Prompt::Open, String::new()),
                    KeyCode::Char('O') | KeyCode::Char('e') => {
                        let u = self.page().map(|p| p.url.to_string()).unwrap_or_default();
                        self.mode = Mode::Prompt(Prompt::Open, u);
                    }
                    KeyCode::Char('H') | KeyCode::Backspace => self.go_hist(-1),
                    KeyCode::Char('L') => self.go_hist(1),
                    KeyCode::Char('r') => {
                        if let Some(u) = self.page().map(|p| p.url.clone()) {
                            self.navigate(u);
                        }
                    }
                    KeyCode::Char('/') => self.mode = Mode::Prompt(Prompt::Find, String::new()),
                    KeyCode::Char('n') => {
                        if !self.matches.is_empty() {
                            self.match_i = (self.match_i + 1) % self.matches.len();
                            self.show_match();
                        }
                    }
                    KeyCode::Char('N') => {
                        if !self.matches.is_empty() {
                            self.match_i = (self.match_i + self.matches.len() - 1) % self.matches.len();
                            self.show_match();
                        }
                    }
                    KeyCode::Char('x') => self.show_pinned = !self.show_pinned,
                    KeyCode::Char('i') if !self.pix_ok => {
                        self.status = "Images off. No pixel support detected. Use --images on to override.".into();
                    }
                    KeyCode::Char('i') => {
                        self.restoring = None;
                        self.images = !self.images;
                        if self.images {
                            self.load_images();
                        } else if matches!(self.loading, Some(Loading::Images(_))) {
                            self.epoch += 1;
                            self.loading = None;
                        }
                        self.reset_pix();
                        self.status = if self.images { "Images: on" } else { "Images: off" }.into();
                        self.rerender();
                    }
                    KeyCode::Char('?') => self.mode = Mode::Help,
                    KeyCode::Esc => {
                        self.matches.clear();
                        self.status.clear();
                    }
                    _ => {}
                }
            }
        }
        // Only the line-scroll keys return early and continue a burst.
        self.scroll_burst = None;
    }

    fn bar(&self, out: &mut String, row: i32, text: &str, right: &str, fg: Color, bg: Color) {
        let w = self.w.max(1);
        let rw = swidth(right);
        let mut line = String::new();
        let mut used = 0;
        for c in text.chars() {
            let cw = cwid(c);
            if used + cw > w - rw - 1 {
                break;
            }
            line.push(c);
            used += cw;
        }
        for _ in used..(w - rw) {
            line.push(' ');
        }
        line.push_str(right);
        out.push_str(&format!("\x1b[{};1H", row + 1));
        let mut last = None;
        paint::sgr(out, fg, bg, 0, self.truecolor, &mut last);
        out.push_str(&line);
    }

    fn draw(&self, so: &mut impl Write) -> std::io::Result<()> {
        let mut out = String::with_capacity((self.w * self.h * 12) as usize);
        out.push_str("\x1b[?2026h\x1b[?25l");
        let bar_fg = self.theme.fg;
        let bar_bg = self.theme.panel(0.14);
        let mut title = " weft".to_string();
        if let Some((message, _)) = &self.update {
            title.push_str(&format!("  [{message}]"));
        }
        if let Some(p) = self.page() {
            if !p.title.is_empty() {
                title.push_str(&format!("  {}", p.title));
            }
            title.push_str(&format!("  {}", p.url));
        }
        let progress = self.pdf_progress().or_else(|| self.out.as_ref().map(|o| {
            let max = self.max_scroll();
            let pct = if max > 0 { self.sy * 100 / max } else { 100 };
            format!(" {}% of {} ", pct, o.canvas.rows.len())
        })).unwrap_or_default();
        self.bar(&mut out, 0, &title, &progress, bar_fg, bar_bg);
        let vh = self.view_h();
        let hints: Vec<(i32, i32, &str)> = match &self.mode {
            Mode::Hints(typed, labels) => labels
                .iter()
                .filter(|(l, _)| l.starts_with(typed.as_str()))
                .filter_map(|(l, i)| self.target_pos(*i).map(|(x, y)| (x, y, l.as_str())))
                .collect(),
            _ => Vec::new(),
        };
        let (dfg, dbg) = match &self.out {
            Some(o) => (o.canvas.fg, o.canvas.bg),
            None => (self.theme.fg, self.theme.bg),
        };
        for vy in 0..vh {
            out.push_str(&format!("\x1b[{};1H", vy + 2));
            let mut last = None;
            let py = vy + self.sy;
            let mut vx = 0;
            while vx < self.w {
                let cell = self.cell_at(vx, vy).unwrap_or(Cell { ch: ' ', fg: dfg, bg: dbg, attr: FILLED, line: 0, target: 0, img: 0 });
                let (mut fg, mut bg) = self.theme.colors(&cell, dbg);
                if cell.img != 0 {
                    paint::sgr(&mut out, fg, bg, 0, true, &mut last);
                    crate::pix::cell(&mut out, (cell.img >> 12) as usize - 1, (cell.img & 0xfff) as usize - 1);
                    vx += 1;
                    continue;
                }
                if cell.attr & CONT != 0 {
                    vx += 1;
                    continue;
                }
                let attr = cell.attr;
                for (i, m) in self.matches.iter().enumerate() {
                    if m.0 == py && vx + self.sx >= m.1 && vx + self.sx <= m.2 {
                        fg = Color::rgb(0, 0, 0);
                        bg = if i == self.match_i { Color::rgb(255, 150, 50) } else { Color::rgb(255, 235, 90) };
                    }
                }
                let ch = Canvas::char_at(&cell, self.ascii);
                if cwid(ch) == 2 && vx + 1 >= self.w {
                    paint::sgr(&mut out, fg, bg, attr, self.truecolor, &mut last);
                    out.push(' ');
                } else {
                    paint::sgr(&mut out, fg, bg, attr, self.truecolor, &mut last);
                    out.push(ch);
                }
                vx += 1;
            }
        }
        for (x, y, l) in &hints {
            out.push_str(&format!("\x1b[{};{}H", y + 2, x + 1));
            let mut last = None;
            paint::sgr(&mut out, Color::rgb(0, 0, 0), Color::rgb(255, 215, 0), BOLD, self.truecolor, &mut last);
            let room = (self.w - x).max(0) as usize;
            out.extend(l.chars().take(room));
        }
        match &self.mode {
            Mode::Prompt(Prompt::Search, _) if self.hist.is_empty() && self.w >= 46 && vh >= WELCOME.len() as i32 + 2 => {
                if let Some(saved) = &self.saved {
                    let resume = format!("Enter   Resume {}", saved.label());
                    let mut lines = WELCOME.to_vec();
                    lines.insert(2, &resume);
                    self.popup(&mut out, &lines, None);
                } else {
                    self.popup(&mut out, WELCOME, None);
                }
            }
            Mode::Help => self.popup(&mut out, if self.pdf().is_some() { reader::HELP } else { HELP }, None),
            Mode::Select(_, opts, sel) => {
                let lines: Vec<&str> = opts.iter().map(|(_, t)| t.as_str()).collect();
                self.popup(&mut out, &lines, Some(*sel));
            }
            _ => {}
        }
        let status_fg = self.theme.fg;
        let status_bg = self.theme.panel(0.08);
        let mut cursor_at = None;
        match &self.mode {
            Mode::Prompt(kind, text) => {
                let label = match kind {
                    Prompt::Open => " Open: ".to_string(),
                    Prompt::Search if self.w < 32 => " Search: ".to_string(),
                    Prompt::Search => " Search DuckDuckGo: ".to_string(),
                    Prompt::PdfPage => " Go to PDF page: ".to_string(),
                    Prompt::Find => " Find: ".to_string(),
                    Prompt::Input(n) => {
                        let name = self.page().and_then(|p| {
                            p.doc.attr(*n, "placeholder").or_else(|| p.doc.attr(*n, "aria-label")).or_else(|| p.doc.attr(*n, "name"))
                        });
                        format!(" {}: ", name.unwrap_or("Text"))
                    }
                };
                let room = (self.w - swidth(&label) - 2).max(4);
                let mut shown: Vec<char> = text.chars().collect();
                while shown.iter().map(|c| cwid(*c)).sum::<i32>() > room {
                    shown.remove(0);
                }
                let shown: String = shown.into_iter().collect();
                let line = format!("{}{}", label, shown);
                cursor_at = Some(swidth(&line));
                self.bar(&mut out, self.h - 1, &line, "", status_fg, status_bg);
            }
            Mode::Hints(typed, _) => {
                let line = format!(" Follow: type the letters shown{}  (Esc cancels) {}", if typed.is_empty() { "" } else { " " }, typed);
                self.bar(&mut out, self.h - 1, &line, "", status_fg, status_bg);
            }
            Mode::Select(..) => self.bar(&mut out, self.h - 1, " Choose: j/k move, Enter select, Esc cancel", "", status_fg, status_bg),
            _ => {
                let right = match &self.loading {
                    Some(Loading::Pdf) if self.out.is_some() => String::new(),
                    Some(Loading::Pdf) => " Rendering PDF ".to_string(),
                    Some(Loading::Images(_)) => " Loading images ".to_string(),
                    Some(Loading::Page { url, .. }) => format!(" Loading {} ", url.chars().take((self.w / 2).max(8) as usize).collect::<String>()),
                    None => String::new(),
                };
                if self.status.is_empty() {
                    let keys = match self.pdf() {
                        Some(pdf) if pdf.pixels => reader::PIXEL_KEYS,
                        Some(_) => reader::TEXT_KEYS,
                        None => KEYS,
                    };
                    self.bar(&mut out, self.h - 1, keys, &right, readable(self.theme.panel(0.72), status_bg, 4.5), status_bg);
                } else {
                    self.bar(&mut out, self.h - 1, &format!(" {}", self.status), &right, readable(Color::rgb(255, 197, 80), status_bg, 4.5), status_bg);
                }
            }
        }
        out.push_str("\x1b[0m");
        if let Some(cx) = cursor_at {
            out.push_str(&format!("\x1b[{};{}H\x1b[?25h", self.h, (cx + 1).min(self.w)));
        }
        out.push_str("\x1b[?2026l");
        so.write_all(out.as_bytes())?;
        so.flush()
    }

    fn popup(&self, out: &mut String, lines: &[&str], sel: Option<usize>) {
        let vh = self.view_h();
        let inner_w = lines.iter().map(|l| swidth(l)).max().unwrap_or(10).clamp(10, (self.w - 6).max(10));
        let rows = (lines.len() as i32).min((vh - 2).max(1));
        let first = match sel {
            Some(s) => (s as i32 - rows / 2).clamp(0, (lines.len() as i32 - rows).max(0)),
            None => 0,
        };
        let x0 = ((self.w - inner_w - 4) / 2).max(0);
        let y0 = ((vh - rows - 2) / 2).max(0) + 1;
        let fg = self.theme.fg;
        let bg = self.theme.panel(0.10);
        let hl = Color::rgb(92, 142, 229).fade(0.42).over(bg);
        let put = |out: &mut String, y: i32, text: String, bg: Color| {
            out.push_str(&format!("\x1b[{};{}H", y + 1, x0 + 1));
            let mut last = None;
            paint::sgr(out, readable(fg, bg, 4.5), bg, 0, self.truecolor, &mut last);
            out.push_str(&text);
        };
        let dash = if self.ascii { "-" } else { "─" };
        let (tl, tr, bl, br, v) = if self.ascii { ("+", "+", "+", "+", "|") } else { ("┌", "┐", "└", "┘", "│") };
        put(out, y0, format!("{}{}{}", tl, dash.repeat(inner_w as usize + 2), tr), bg);
        for r in 0..rows {
            let idx = (first + r) as usize;
            let mut text = String::new();
            let mut used = 0;
            for c in lines[idx].chars() {
                if used + cwid(c) > inner_w {
                    break;
                }
                text.push(c);
                used += cwid(c);
            }
            for _ in used..inner_w {
                text.push(' ');
            }
            let row_bg = if sel == Some(idx) { hl } else { bg };
            put(out, y0 + 1 + r, format!("{} {} {}", v, text, v), row_bg);
        }
        put(out, y0 + 1 + rows, format!("{}{}{}", bl, dash.repeat(inner_w as usize + 2), br), bg);
    }
}

fn restore() {
    let mut so = std::io::stdout();
    let _ = execute!(so, event::DisableMouseCapture, terminal::LeaveAlternateScreen, cursor::Show);
    let _ = terminal::disable_raw_mode();
}

pub fn run(args: &Args, start: Option<Url>, theme: Theme) -> Result<(), String> {
    let (tx, rx) = channel();
    let (w, h) = terminal::size().map_err(|e| e.to_string())?;
    let tc = std::env::var("COLORTERM").map(|v| v.contains("truecolor") || v.contains("24bit")).unwrap_or(false)
        || std::env::var("TERM_PROGRAM").map(|v| matches!(v.as_str(), "ghostty" | "iTerm.app" | "WezTerm" | "kitty")).unwrap_or(false);
    let pix_ok = crate::pix::supported() || args.images == Some(true);
    let saved = if !args.no_session && start.is_none() { session::read() } else { None };
    if args.resume && saved.is_none() {
        return Err("No saved reading position. Open a page or PDF in Weft first.".into());
    }
    let mut app = App {
        saved,
        restoring: None,
        image_override: args.images,
        fetcher: Fetcher::new(&args.ua),
        opts: args.opts,
        ascii: args.ascii,
        truecolor: tc,
        theme,
        hist: Vec::new(),
        cur: 0,
        out: None,
        w: args.width.unwrap_or(w as i32).min(w as i32),
        h: h as i32,
        sx: 0,
        sy: 0,
        scroll_burst: None,
        mode: Mode::Normal,
        status: String::new(),
        update: None,
        loading: None,
        epoch: 0,
        tx,
        rx,
        matches: Vec::new(),
        match_i: 0,
        show_pinned: true,
        relayout_at: None,
        pending_anchor: None,
        quit: false,
        pix: std::cell::RefCell::new(crate::pix::PixAlloc::new()),
        images: args.images.unwrap_or(pix_ok),
        pix_ok,
        strip: reader::Strip::default(),
        outbox: Vec::new(),
        cell_w: 10,
        cell_h: 20,
        tmux: std::env::var_os("TMUX").is_some(),
        replay: args.keys.chars().collect(),
        replay_at: None,
        hops: 0,
    };
    app.measure_cells();
    terminal::enable_raw_mode().map_err(|e| e.to_string())?;
    let mut so = std::io::stdout();
    execute!(so, terminal::EnterAlternateScreen, event::EnableMouseCapture, cursor::Hide).map_err(|e| e.to_string())?;
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        hook(info);
    }));
    if std::env::var_os("WEFT_NO_UPDATE_CHECK").is_none() {
        let tx = app.tx.clone();
        let _ = std::thread::Builder::new().spawn(move || {
            if let Some(message) = crate::update::notification() {
                let _ = tx.send(Msg::Update(message));
            }
        });
    }
    match start {
        Some(url) => app.navigate(url),
        None if args.resume => app.resume(),
        None => app.mode = Mode::Prompt(Prompt::Search, String::new()),
    }
    let fixed_w = args.width;
    let mut dirty = true;
    let mut save_at = None;
    let res = (|| -> std::io::Result<()> {
        while !app.quit {
            while let Ok(msg) = app.rx.try_recv() {
                app.on_msg(msg);
                dirty = true;
            }
            if app.update.as_ref().is_some_and(|(_, until)| Instant::now() >= *until) {
                app.update = None;
                dirty = true;
            }
            if !app.replay.is_empty() && app.loading.is_none() {
                let now = Instant::now();
                match app.replay_at {
                    None => app.replay_at = Some(now + Duration::from_millis(400)),
                    Some(t) if now >= t => {
                        if let Some(c) = app.replay.pop_front() {
                            let code = match c {
                                '\n' => KeyCode::Enter,
                                '\x1b' => KeyCode::Esc,
                                '\t' => KeyCode::Tab,
                                c => KeyCode::Char(c),
                            };
                            app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
                            dirty = true;
                        }
                        app.replay_at = Some(now + Duration::from_millis(200));
                    }
                    _ => {}
                }
            }
            if app.relayout_at.is_some_and(|t| Instant::now() >= t) {
                app.rerender();
                dirty = true;
            }
            let (streaming, placed) = app.pdf_upload_step();
            dirty |= placed;
            if !app.outbox.is_empty() {
                so.write_all(&app.outbox)?;
                app.outbox.clear();
            }
            if dirty {
                app.draw(&mut so)?;
                if !args.no_session {
                    save_at = Some(Instant::now() + Duration::from_secs(1));
                }
                dirty = false;
            } else if save_at.is_some_and(|when| Instant::now() >= when) {
                let _ = app.checkpoint();
                save_at = None;
            }
            let wait = if streaming {
                0
            } else if matches!(app.loading, Some(Loading::Pdf)) {
                10
            } else if app.loading.is_some() || app.relayout_at.is_some() || !app.replay.is_empty() {
                40
            } else {
                250
            };
            if !event::poll(Duration::from_millis(wait))? {
                continue;
            }
            loop {
                match event::read()? {
                    Event::Key(k) if k.kind != KeyEventKind::Release => app.on_key(k),
                    Event::Mouse(m) => match m.kind {
                        MouseEventKind::ScrollDown => app.scroll_lines(3),
                        MouseEventKind::ScrollUp => app.scroll_lines(-3),
                        MouseEventKind::Down(MouseButton::Left) => {
                            app.scroll_burst = None;
                            if matches!(app.mode, Mode::Normal) && m.row >= 1 {
                                let t = app.cell_at(m.column as i32, m.row as i32 - 1).map(|c| c.target).unwrap_or(0);
                                if t != 0 {
                                    let node = app.out.as_ref().map(|o| o.targets[t as usize - 1].node);
                                    if let Some(n) = node {
                                        app.activate(n);
                                    }
                                }
                            }
                        }
                        _ => {}
                    },
                    Event::Resize(nw, nh) => {
                        app.scroll_burst = None;
                        app.w = fixed_w.unwrap_or(nw as i32).min(nw as i32);
                        app.h = nh as i32;
                        app.measure_cells();
                        if !app.pdf_pixels() {
                            app.reset_pix();
                        }
                        app.rerender();
                    }
                    _ => {}
                }
                dirty = true;
                if !event::poll(Duration::from_millis(0))? {
                    break;
                }
            }
        }
        Ok(())
    })();
    // Save while the PDF strip still has the current page dimensions.
    let saved = if args.no_session { Ok(()) } else { app.checkpoint() };
    app.reset_pix();
    let res = res.and_then(|()| so.write_all(&app.outbox)).and_then(|()| so.flush());
    restore();
    if let Err(e) = saved {
        eprintln!("weft: could not save reading position: {e}");
    }
    res.map_err(|e| e.to_string())
}
