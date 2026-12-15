use crate::boxtree::{self, BuildOpts};
use crate::css::{self, Rule};
use crate::dom::{Document, NodeData, NodeId};
use crate::image::{self, Img};
use crate::layout::{self, Cx, CH, CW};
use crate::net::{self, Fetcher};
use crate::paint::{self, Output};
use crate::style::Engine;
use crate::values::Viewport;
use std::collections::HashMap;
use std::sync::Arc;
use url::Url;

pub struct Page {
    pub url: Url,
    pub base: Url,
    pub doc: Document,
    pub rules: Vec<Rule>,
    pub images: HashMap<String, Arc<Img>>,
    pub img_src: HashMap<NodeId, String>,
    pub title: String,
    pub status: u16,
    pub meta_dark: bool,
    pub svg_cache: std::cell::RefCell<HashMap<(NodeId, u32), Option<Arc<Img>>>>,
    pub feed: Option<Url>,
    pub scripted: bool,
    pub refresh: Option<Url>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ImgMode {
    Pixels,
    Ascii,
    Blocks,
    Off,
}

#[derive(Clone, Copy)]
pub struct Opts {
    pub images: ImgMode,
    pub dark: bool,
    pub terminal_colors: bool,
    pub pinned: bool,
    pub aspect: f32,
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn add_sheet(f: &Fetcher, text: &str, base: &Url, media: &str, depth: u32, rules: &mut Vec<Rule>) {
    let sheet = css::parse_sheet(text, media);
    if depth < 3 {
        for (href, imedia) in sheet.imports.iter().take(12) {
            let Ok(u) = base.join(href) else {
                continue;
            };
            if let Ok(r) = f.get(&u, 4 << 20) {
                if r.status < 400 {
                    let t = net::decode_text(&r.body, &r.ctype);
                    let m = if media.trim().is_empty() || imedia.trim().is_empty() {
                        format!("{}{}", media.trim(), imedia.trim())
                    } else {
                        imedia.clone()
                    };
                    add_sheet(f, &t, &r.url, &m, depth + 1, rules);
                }
            }
        }
    }
    rules.extend(sheet.rules);
}

enum Source {
    Link(Url, String),
    Inline(String, String),
}

fn pick_src(doc: &Document, n: NodeId) -> Option<String> {
    if doc.tag(n) == "object" {
        let mime = doc.attr(n, "type")?.trim();
        if !mime.get(..6)?.eq_ignore_ascii_case("image/") {
            return None;
        }
        return doc.attr(n, "data").map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    }
    let usable = |s: &str| {
        let s = s.trim();
        !s.is_empty() && !(s.starts_with("data:") && s.len() < 200)
    };
    if doc.attr(n, "width").is_some() {
        let dense = doc.attr(n, "srcset").filter(|v| v.contains("2x")).and_then(|v| {
            v.split(',').find(|c| c.trim_end().ends_with("2x")).and_then(|c| c.split_whitespace().next()).map(|u| u.to_string())
        });
        if let Some(u) = dense.filter(|u| usable(u)) {
            return Some(u);
        }
    }
    for a in ["src", "data-src", "data-lazy-src", "data-original"] {
        if let Some(v) = doc.attr(n, a) {
            if usable(v) {
                return Some(v.trim().to_string());
            }
        }
    }
    let from_set = |v: &str| -> Option<String> {
        let cands: Vec<(String, f32)> = v
            .split(", ")
            .flat_map(|c| c.split(",\n"))
            .filter_map(|c| {
                let mut it = c.split_whitespace();
                let url = it.next()?.to_string();
                let w = it.next().and_then(|d| d.trim_end_matches(['w', 'x']).parse::<f32>().ok()).unwrap_or(0.0);
                Some((url, w))
            })
            .filter(|(u, _)| usable(u))
            .collect();
        cands
            .iter()
            .filter(|(_, w)| *w >= 640.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .or_else(|| cands.iter().max_by(|a, b| a.1.total_cmp(&b.1)))
            .map(|(u, _)| u.clone())
    };
    for a in ["srcset", "data-srcset"] {
        if let Some(u) = doc.attr(n, a).and_then(from_set) {
            return Some(u);
        }
    }
    let parent = doc.nodes[n].parent?;
    if doc.tag(parent) != "picture" {
        return None;
    }
    doc.nodes[parent]
        .children
        .iter()
        .filter(|&&c| doc.tag(c) == "source")
        .find_map(|&c| doc.attr(c, "srcset").and_then(from_set))
}

fn inner<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = xml.find(&format!("<{}", tag))?;
    let start = open + xml[open..].find('>')? + 1;
    let end = start + xml[start..].find(&format!("</{}>", tag))?;
    Some(xml[start..end].trim())
}

fn plain(s: &str) -> String {
    match s.strip_prefix("<![CDATA[").and_then(|r| r.strip_suffix("]]>")) {
        Some(c) => escape(c),
        None => s.to_string(),
    }
}

fn feed_to_html(xml: &str) -> String {
    let atom = xml.contains("<entry");
    let sep = if atom { "<entry" } else { "<item" };
    let mut parts = xml.split(sep);
    let head = parts.next().unwrap_or("");
    let title = inner(head, "title").map(plain).unwrap_or_else(|| "Feed".to_string());
    let mut out = format!("<html><head><title>{}</title></head><body><h1>{}</h1>", title, title);
    for item in parts {
        let t = inner(item, "title").map(plain).unwrap_or_else(|| "(untitled)".to_string());
        let link = if atom {
            item.find("<link").and_then(|p| {
                let tag = &item[p..p + item[p..].find('>')?];
                let h = tag.find("href=\"")? + 6;
                Some(tag[h..h + tag[h..].find('"')?].to_string())
            })
        } else {
            inner(item, "link").map(|l| plain(l).replace("&amp;", "&"))
        };
        let date = inner(item, "pubDate").or_else(|| inner(item, "updated")).unwrap_or("");
        let who = inner(item, "dc:creator").map(plain).unwrap_or_default();
        out.push_str(&format!(
            "<p><a href=\"{}\">{}</a><br><small>{} {}</small></p>",
            escape(&link.unwrap_or_default()),
            t,
            who,
            escape(date)
        ));
    }
    out.push_str("</body></html>");
    out
}

pub fn build(f: &Fetcher, url: Url, html: &str, status: u16) -> Page {
    let doc = Document::parse(html);
    let mut base = url.clone();
    let mut title = String::new();
    let mut meta_dark = false;
    let mut feed = None;
    let mut scripted = false;
    let mut refresh = None;
    let mut sources: Vec<Source> = Vec::new();
    let mut img_src = HashMap::new();
    for n in 0..doc.nodes.len() {
        match doc.tag(n) {
            "base" => {
                if let Some(h) = doc.attr(n, "href") {
                    if let Ok(u) = url.join(h) {
                        base = u;
                    }
                }
            }
            "title" => {
                if title.is_empty() && doc.ancestor_tag(n, "svg").is_none() {
                    title = doc.text(n).split_whitespace().collect::<Vec<_>>().join(" ");
                }
            }
            "meta" => {
                if doc.attr(n, "name").is_some_and(|v| v.eq_ignore_ascii_case("color-scheme"))
                    && doc.attr(n, "content").is_some_and(|c| c.to_ascii_lowercase().contains("dark"))
                {
                    meta_dark = true;
                }
                if doc.attr(n, "http-equiv").is_some_and(|v| v.eq_ignore_ascii_case("refresh")) && refresh.is_none() {
                    let content = doc.attr(n, "content").unwrap_or("");
                    let low = content.to_ascii_lowercase();
                    let delay: f32 = low.split([';', ',']).next().and_then(|d| d.trim().parse().ok()).unwrap_or(99.0);
                    if let Some(p) = low.find("url=") {
                        let target = content[p + 4..].trim().trim_matches(|c| c == '"' || c == '\'');
                        if delay <= 5.0 && !target.is_empty() {
                            refresh = url.join(target).ok().filter(|u| *u != url);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    for n in 0..doc.nodes.len() {
        match doc.tag(n) {
            "link" => {
                let rel = doc.attr(n, "rel").unwrap_or("").to_ascii_lowercase();
                let is_sheet = rel.split_whitespace().any(|r| r == "stylesheet");
                let alternate = rel.split_whitespace().any(|r| r == "alternate");
                let ty = doc.attr(n, "type").unwrap_or("").to_ascii_lowercase();
                if alternate && feed.is_none() && (ty.contains("rss") || ty.contains("atom")) {
                    feed = doc.attr(n, "href").and_then(|h| base.join(h.trim()).ok());
                }
                if is_sheet && !alternate && doc.attr(n, "disabled").is_none() {
                    if let Some(u) = doc.attr(n, "href").and_then(|h| base.join(h.trim()).ok()) {
                        sources.push(Source::Link(u, doc.attr(n, "media").unwrap_or("").to_string()));
                    }
                }
            }
            "style" => {
                let text: String = doc.nodes[n]
                    .children
                    .iter()
                    .filter_map(|&c| match &doc.nodes[c].data {
                        NodeData::Text(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect();
                sources.push(Source::Inline(text, doc.attr(n, "media").unwrap_or("").to_string()));
            }
            "script" => scripted = true,
            "img" | "object" => {
                if let Some(u) = pick_src(&doc, n).and_then(|s| base.join(&s).ok()) {
                    img_src.insert(n, u.to_string());
                }
            }
            _ => {}
        }
    }
    sources.truncate(60);
    let fetched: Vec<Option<(String, Url)>> = std::thread::scope(|s| {
        let handles: Vec<_> = sources
            .iter()
            .map(|src| match src {
                Source::Link(u, _) => Some(s.spawn(move || {
                    f.get(u, 4 << 20).ok().filter(|r| r.status < 400).map(|r| (net::decode_text(&r.body, &r.ctype), r.url))
                })),
                Source::Inline(..) => None,
            })
            .collect();
        handles.into_iter().map(|h| h.and_then(|h| h.join().ok().flatten())).collect()
    });
    let mut rules = Vec::new();
    for (src, got) in sources.iter().zip(fetched) {
        match (src, got) {
            (Source::Link(_, media), Some((text, u))) => add_sheet(f, &text, &u, media, 0, &mut rules),
            (Source::Inline(text, media), _) => add_sheet(f, text, &base, media, 0, &mut rules),
            _ => {}
        }
    }
    Page { url, base, doc, rules, images: HashMap::new(), img_src, title, status, meta_dark, svg_cache: Default::default(), feed, scripted, refresh }
}

pub fn load(f: &Fetcher, url: &Url, post: Option<&str>) -> Result<Page, String> {
    let resp = match post {
        Some(body) => f.post(url, body)?,
        None => f.get(url, 16 << 20)?,
    };
    let ct = resp.ctype.to_ascii_lowercase();
    let head = String::from_utf8_lossy(&resp.body[..resp.body.len().min(600)]).to_ascii_lowercase();
    let is_feed = ct.contains("rss") || ct.contains("atom") || (ct.contains("xml") && (head.contains("<rss") || head.contains("<feed")));
    let html = if is_feed {
        feed_to_html(&net::decode_text(&resp.body, &resp.ctype))
    } else if ct.starts_with("image/") {
        format!("<html><body><img src=\"{}\"></body></html>", escape(resp.url.as_str()))
    } else if ct.starts_with("text/plain")
        || ct.contains("json")
        || ct.contains("javascript")
        || ct.starts_with("text/css")
        || (ct.contains("xml") && !ct.contains("html"))
    {
        format!("<html><body><pre>{}</pre></body></html>", escape(&net::decode_text(&resp.body, &resp.ctype)))
    } else {
        net::decode_text(&resp.body, &resp.ctype)
    };
    Ok(build(f, resp.url, &html, resp.status))
}

pub fn image_urls(page: &Page) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut nodes: Vec<&NodeId> = page.img_src.keys().collect();
    nodes.sort();
    for n in nodes {
        let u = &page.img_src[n];
        if seen.insert(u.clone()) {
            out.push(u.clone());
        }
        if out.len() >= 60 {
            break;
        }
    }
    out
}

pub fn fetch_image(f: &Fetcher, u: &str) -> Option<Arc<Img>> {
    let url = Url::parse(u).ok()?;
    let r = f.get(&url, 8 << 20).ok()?;
    if r.status >= 400 {
        return None;
    }
    image::decode(&r.body)
        .or_else(|| {
            if r.ctype.contains("svg") || crate::svg::looks_like_svg(&r.body) {
                crate::svg::rasterize(&r.body)
            } else {
                None
            }
        })
        .map(Arc::new)
}

pub fn fetch_images(f: &Fetcher, urls: &[String]) -> Vec<(String, Arc<Img>)> {
    let mut out = Vec::new();
    for chunk in urls.chunks(8) {
        let got: Vec<Option<Arc<Img>>> = std::thread::scope(|s| {
            let hs: Vec<_> = chunk.iter().map(|u| s.spawn(move || fetch_image(f, u))).collect();
            hs.into_iter().map(|h| h.join().ok().flatten()).collect()
        });
        for (u, img) in chunk.iter().zip(got) {
            if let Some(img) = img {
                out.push((u.clone(), img));
            }
        }
    }
    out
}

fn report_wide(b: &crate::boxtree::LBox, ox: i32, vw: i32, doc: &Document, left: &mut i32) {
    use crate::boxtree::{Content, Item};
    let bx = ox + b.x;
    if bx + b.w > vw && *left > 0 {
        *left -= 1;
        let (tag, cls) = match b.node {
            Some(n) => (doc.tag(n).to_string(), doc.attr(n, "class").unwrap_or("").chars().take(60).collect::<String>()),
            None => ("(anon)".to_string(), String::new()),
        };
        eprintln!(
            "wide: <{} class=\"{}\"> x={} w={} display={:?} width={:?} min={:?} pos={:?} float={:?} wrap={} ws={:?} item={} inline={}",
            tag, cls, bx, b.w, b.style.display, b.style.width, b.style.min_width, b.style.position, b.style.float,
            b.style.flex_wrap, b.style.white_space, b.item, b.inline_level
        );
    }
    match &b.content {
        Content::Blocks(v) => {
            for k in v {
                report_wide(k, bx, vw, doc, left);
            }
        }
        Content::Inline(items) => {
            for it in items {
                if let Item::Atom(a) = it {
                    report_wide(a, bx, vw, doc, left);
                }
            }
        }
        Content::None => {}
    }
}

pub fn interactive(doc: &Document) -> Vec<Option<NodeId>> {
    let mut ia = vec![None; doc.nodes.len()];
    fn walk(doc: &Document, n: NodeId, cur: Option<NodeId>, ia: &mut Vec<Option<NodeId>>) {
        let mut cur = cur;
        if doc.el(n).is_some() {
            let is_int = match doc.tag(n) {
                "a" => doc.attr(n, "href").is_some(),
                "button" | "select" | "textarea" | "summary" => true,
                "input" => !doc.attr(n, "type").is_some_and(|t| t.eq_ignore_ascii_case("hidden")),
                "label" => true,
                "iframe" | "video" | "audio" => doc.attr(n, "src").is_some(),
                _ => false,
            };
            if is_int && !(doc.tag(n) == "label" && cur.is_some()) {
                cur = Some(n);
            }
            ia[n] = cur;
        } else {
            ia[n] = cur;
        }
        for &c in &doc.nodes[n].children {
            walk(doc, c, cur, ia);
        }
    }
    walk(doc, 0, None, &mut ia);
    ia
}

pub fn render(
    page: &Page,
    vw: i32,
    vh: i32,
    opts: &Opts,
    pix: Option<&std::cell::RefCell<crate::pix::PixAlloc>>,
) -> Option<Output> {
    let vp = Viewport { w: vw as f32 * CW, h: vh as f32 * CH, dark: opts.dark };
    let html = page.doc.nodes[0].children.iter().copied().find(|&c| page.doc.el(c).is_some())?;
    let mut eng = Engine::new(&page.rules, vp, false, page.doc.quirks);
    if opts.dark {
        let root = eng.compute(&page.doc, html, None, None);
        if page.meta_dark || root.is_some_and(|s| s.scheme_dark) {
            eng = Engine::new(&page.rules, vp, true, page.doc.quirks);
        }
    }
    let styles = eng.compute_all(&page.doc);
    let svg = |n: NodeId, c: crate::values::Color| -> Option<Arc<Img>> {
        let key = (n, ((c.r as u32) << 16) | ((c.g as u32) << 8) | c.b as u32);
        if let Some(v) = page.svg_cache.borrow().get(&key) {
            return v.clone();
        }
        let v = crate::svg::inline(&page.doc, n, c).map(Arc::new);
        page.svg_cache.borrow_mut().insert(key, v.clone());
        v
    };
    let bopts = BuildOpts { images: &page.images, img_src: &page.img_src, show_images: opts.images != ImgMode::Off, svg: &svg };
    let (mut root, mut oof) = boxtree::build(&page.doc, &styles, &bopts)?;
    let mut cx = Cx::new(vw, vh);
    cx.fixed_page = !opts.pinned;
    if opts.images == ImgMode::Pixels && pix.is_some() {
        cx.aspect = opts.aspect.clamp(0.2, 1.0);
    }
    layout::layout_root(&mut root, &mut cx);
    let placed = layout::layout_oof(&root, &mut oof, &mut cx);
    if std::env::var_os("WEFT_DEBUG_WIDE").is_some() {
        let mut left = 14;
        report_wide(&root, 0, vw, &page.doc, &mut left);
    }
    let ia = interactive(&page.doc);
    let mut bg = eng.bg;
    let mut skip = Vec::new();
    let html_bg = styles.styles[html].as_ref().map(|s| s.background()).filter(|c| c.a > 0);
    if let Some(c) = html_bg {
        bg = c.over(bg);
        skip.push(html);
    }
    // In terminal output both root backgrounds belong to the page surface.
    // Keep their composite for blending and leave nested panels distinct.
    let body = page.doc.find_tag("body");
    if let Some(body) = body.filter(|_| html_bg.is_none() || opts.terminal_colors) {
        if let Some(c) = styles.styles[body].as_ref().map(|s| s.background()).filter(|c| c.a > 0) {
            bg = c.over(bg);
            skip.push(body);
        }
    }
    Some(paint::paint(
        &root,
        &placed,
        &page.doc,
        &ia,
        bg,
        eng.fg,
        skip,
        vw,
        vh,
        opts.images == ImgMode::Blocks,
        opts.pinned,
        body.and_then(|b| styles.styles[b].as_ref().map(|s| s.font_size)).unwrap_or(16.0).max(8.0),
        if opts.images == ImgMode::Pixels { pix } else { None },
    ))
}
