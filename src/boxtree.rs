use crate::dom::{Document, NodeData, NodeId};
use crate::image::Img;
use crate::selector::PseudoEl;
use crate::style::*;
use crate::values::*;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

pub enum Ctl {
    Text { value: String, placeholder: String, cols: i32, password: bool },
    Check { on: bool, radio: bool },
    Select { label: String },
    Button { label: String },
    Area { value: String, cols: i32, rows: i32 },
}

pub enum Kind {
    Flow,
    Flex,
    Grid,
    Table,
    Row { header: bool },
    Image(Arc<Img>),
    Control(Ctl),
}

pub enum Item {
    Text { text: String, style: Rc<Style>, node: NodeId, bg: Option<Color> },
    Atom(LBox),
    Break,
    Brk,
    Placeholder(usize),
}

pub enum Content {
    None,
    Blocks(Vec<LBox>),
    Inline(Vec<Item>),
}

pub struct Frag {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub text: String,
    pub style: Rc<Style>,
    pub node: NodeId,
    pub bg: Option<Color>,
}

pub struct LBox {
    pub node: Option<NodeId>,
    pub style: Rc<Style>,
    pub kind: Kind,
    pub content: Content,
    pub inline_level: bool,
    pub root: bool,
    pub item: bool,
    pub cell: bool,
    pub caption: bool,
    pub ph_only: bool,
    pub no_border: bool,
    pub squeeze: bool,
    pub marker: Option<String>,
    pub colspan: usize,
    pub rowspan: usize,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub m: [i32; 4],
    pub bd: [i32; 4],
    pub pd: [i32; 4],
    pub ct: i32,
    pub cb: i32,
    pub frags: Vec<Frag>,
    pub phs: Vec<(usize, i32, i32)>,
    pub iw: Option<(i32, i32)>,
    pub rules: Vec<(bool, i32, i32, i32)>,
}

impl LBox {
    pub fn new(node: Option<NodeId>, style: Rc<Style>, kind: Kind) -> LBox {
        LBox {
            node,
            style,
            kind,
            content: Content::None,
            inline_level: false,
            root: false,
            item: false,
            cell: false,
            caption: false,
            ph_only: false,
            no_border: false,
            squeeze: false,
            marker: None,
            colspan: 1,
            rowspan: 1,
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            m: [0; 4],
            bd: [0; 4],
            pd: [0; 4],
            ct: 0,
            cb: 0,
            frags: Vec::new(),
            phs: Vec::new(),
            iw: None,
            rules: Vec::new(),
        }
    }
}

pub struct BuildOpts<'a> {
    pub images: &'a HashMap<String, Arc<Img>>,
    pub img_src: &'a HashMap<NodeId, String>,
    pub show_images: bool,
    pub svg: &'a dyn Fn(NodeId, Color) -> Option<Arc<Img>>,
}

enum Child {
    Block(LBox),
    Item(Item),
}

struct Builder<'a> {
    doc: &'a Document,
    styles: &'a StyleMap,
    opts: &'a BuildOpts<'a>,
    oof: Vec<Option<LBox>>,
}

fn is_blank(i: &Item) -> bool {
    match i {
        Item::Text { text, style, .. } => {
            !matches!(style.white_space, WhiteSpace::Pre | WhiteSpace::PreWrap)
                && text.chars().all(|c| c.is_whitespace())
        }
        _ => false,
    }
}

fn blank_since(out: &[Child], start: usize) -> bool {
    out[start..].iter().all(|k| matches!(k, Child::Item(i) if is_blank(i) || matches!(i, Item::Placeholder(_))))
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn alpha(mut n: i32, upper: bool) -> String {
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(((if upper { b'A' } else { b'a' }) + (n % 26) as u8) as char);
        n /= 26;
    }
    out.iter().rev().collect()
}

fn roman(mut n: i32, upper: bool) -> String {
    if n <= 0 || n > 3999 {
        return n.to_string();
    }
    let table = [
        (1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"),
        (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i"),
    ];
    let mut out = String::new();
    for (v, s) in table {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    if upper {
        out.to_uppercase()
    } else {
        out
    }
}

impl<'a> Builder<'a> {
    fn style(&self, node: NodeId) -> Option<Rc<Style>> {
        self.styles.styles[node].clone()
    }

    fn kids(&self, node: NodeId) -> Vec<NodeId> {
        self.doc.nodes[node].children.clone()
    }

    fn children(&mut self, node: NodeId, st: &Rc<Style>, out: &mut Vec<Child>, flex_parent: bool, bg: Option<Color>) {
        if let Some(text) = crate::math::text(self.doc, node) {
            // KaTeX uses nowrap for display equations. Let them wrap at operators.
            let mut style = st.clone();
            if st.white_space == WhiteSpace::Nowrap {
                Rc::make_mut(&mut style).white_space = WhiteSpace::Normal;
            }
            out.push(Child::Item(Item::Text { text, style, node, bg }));
            return;
        }
        for c in self.kids(node) {
            match &self.doc.nodes[c].data {
                NodeData::Text(t) => {
                    out.push(Child::Item(Item::Text { text: t.clone(), style: st.clone(), node, bg }));
                }
                NodeData::Element(_) => self.element(c, out, flex_parent, bg),
                _ => {}
            }
        }
    }

    fn label_text(&self, node: NodeId) -> Option<String> {
        let d = self.doc;
        if d.tag(node) != "a" || d.attr(node, "href").is_none() {
            return None;
        }
        if self.style(node).is_some_and(|s| matches!(s.position, Position::Absolute | Position::Fixed)) {
            return None;
        }
        let l = d
            .attr(node, "aria-label")
            .or_else(|| d.attr(node, "title"))
            .map(|s| s.to_string())
            .unwrap_or_else(|| collapse_ws(&d.text(node)));
        let l: String = l.trim().chars().take(40).collect();
        if l.is_empty() {
            None
        } else {
            Some(format!("[{}]", l))
        }
    }

    fn pseudo(&mut self, node: NodeId, pe: PseudoEl, out: &mut Vec<Child>, bg: Option<Color>) {
        let Some(ps) = self.styles.pseudo.get(&(node, pe)).cloned() else {
            return;
        };
        if matches!(ps.position, Position::Absolute | Position::Fixed) {
            return;
        }
        let text = ps.content.as_deref().unwrap_or("").to_string();
        match ps.display {
            Display::Inline | Display::InlineBlock | Display::InlineFlex => {
                if !text.is_empty() {
                    out.push(Child::Item(Item::Text { text, style: ps, node, bg }));
                }
            }
            _ => {
                let mut b = LBox::new(None, ps.clone(), Kind::Flow);
                if !text.is_empty() {
                    b.content = Content::Inline(vec![Item::Text { text, style: ps, node, bg: None }]);
                }
                out.push(Child::Block(b));
            }
        }
    }

    fn control(&self, node: NodeId) -> Option<Ctl> {
        let d = self.doc;
        match d.tag(node) {
            "input" => {
                let ty = d.attr(node, "type").unwrap_or("text").to_ascii_lowercase();
                match ty.as_str() {
                    "hidden" => None,
                    "checkbox" | "radio" => {
                        Some(Ctl::Check { on: d.attr(node, "checked").is_some(), radio: ty == "radio" })
                    }
                    "submit" | "button" | "reset" | "image" | "file" => {
                        let label = d
                            .attr(node, "value")
                            .or_else(|| d.attr(node, "alt"))
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| match ty.as_str() {
                                "reset" => "Reset".into(),
                                "file" => "Choose file".into(),
                                _ => "Submit".into(),
                            });
                        Some(Ctl::Button { label })
                    }
                    _ => Some(Ctl::Text {
                        value: d.attr(node, "value").unwrap_or("").to_string(),
                        placeholder: d.attr(node, "placeholder").unwrap_or("").to_string(),
                        cols: d.attr(node, "size").and_then(|s| s.parse().ok()).unwrap_or(20),
                        password: ty == "password",
                    }),
                }
            }
            "select" => {
                let opts: Vec<NodeId> = d.descendants(node).into_iter().filter(|&o| d.tag(o) == "option").collect();
                let sel = opts.iter().find(|&&o| d.attr(o, "selected").is_some()).or(opts.first());
                Some(Ctl::Select { label: sel.map(|&o| collapse_ws(&d.text(o))).unwrap_or_default() })
            }
            "textarea" => Some(Ctl::Area {
                value: d.attr(node, "data-kh-value").map(|s| s.to_string()).unwrap_or_else(|| d.text(node)),
                cols: d.attr(node, "cols").and_then(|s| s.parse().ok()).unwrap_or(30),
                rows: d.attr(node, "rows").and_then(|s| s.parse().ok()).unwrap_or(3),
            }),
            "button" => {
                let mut label = collapse_ws(&d.text(node));
                if label.is_empty() {
                    label = d
                        .attr(node, "aria-label")
                        .or_else(|| d.attr(node, "title"))
                        .or_else(|| d.attr(node, "value"))
                        .unwrap_or("button")
                        .to_string();
                }
                Some(Ctl::Button { label })
            }
            _ => None,
        }
    }

    fn push_level(&self, mut b: LBox, disp: Display, out: &mut Vec<Child>) {
        if matches!(disp, Display::Inline | Display::InlineBlock | Display::InlineFlex | Display::InlineGrid | Display::InlineTable) {
            b.inline_level = true;
            out.push(Child::Item(Item::Atom(b)));
        } else {
            out.push(Child::Block(b));
        }
    }

    fn element(&mut self, node: NodeId, out: &mut Vec<Child>, flex_parent: bool, bg: Option<Color>) {
        let Some(st) = self.style(node) else {
            return;
        };
        let mut disp = st.display;
        if disp == Display::None || disp == Display::TableColumn {
            return;
        }
        if disp == Display::Contents {
            self.children(node, &st, out, flex_parent, bg);
            return;
        }
        if matches!(st.position, Position::Absolute | Position::Fixed) {
            let mut b = match self.doc.tag(node) {
                "svg" => {
                    let wide = st.width.px(None).or_else(|| crate::svg::natural_width(self.doc, node)).is_some_and(|w| w >= 40.0);
                    match (self.opts.svg)(node, st.color).filter(|_| wide && self.opts.show_images) {
                        Some(img) => LBox::new(Some(node), st.clone(), Kind::Image(img)),
                        None => return,
                    }
                }
                "input" | "select" | "textarea" | "button" => match self.control(node) {
                    Some(c) => LBox::new(Some(node), st.clone(), Kind::Control(c)),
                    None => return,
                },
                _ => self.make_box(node, st.clone(), blockify(disp)),
            };
            b.item = true;
            self.oof.push(Some(b));
            out.push(Child::Item(Item::Placeholder(self.oof.len() - 1)));
            return;
        }
        if flex_parent {
            disp = blockify(disp);
        }
        match self.doc.tag(node) {
            "br" => {
                out.push(Child::Item(Item::Break));
                return;
            }
            "wbr" => {
                out.push(Child::Item(Item::Brk));
                return;
            }
            tag @ ("img" | "object") => {
                let img = self.opts.img_src.get(&node).and_then(|u| self.opts.images.get(u));
                let alt = self.doc.attr(node, "alt").unwrap_or("").trim();
                let short = img.is_some_and(|i| st.height.px(None).unwrap_or(i.h as f32) < 44.0 && i.w as f32 >= i.h as f32 * 2.5);
                match img {
                    Some(img) if self.opts.show_images && !(short && !alt.is_empty()) => {
                        let b = LBox::new(Some(node), st.clone(), Kind::Image(img.clone()));
                        self.push_level(b, disp, out);
                    }
                    _ if tag == "object" => self.children(node, &st, out, flex_parent, bg),
                    _ => {
                        let alt = self.doc.attr(node, "alt").unwrap_or("").trim().to_string();
                        let px = st.width.px(None).or_else(|| self.doc.attr(node, "width").and_then(|w| w.trim().parse::<f32>().ok()));
                        let tiny = px.is_some_and(|w| w < 80.0 && (alt.chars().count() as f32) > w / 8.0 + 2.0);
                        if !alt.is_empty() && !tiny {
                            out.push(Child::Item(Item::Text { text: alt, style: st.clone(), node, bg }));
                        }
                    }
                }
                return;
            }
            "input" | "select" | "textarea" | "button" => {
                if let Some(c) = self.control(node) {
                    let b = LBox::new(Some(node), st.clone(), Kind::Control(c));
                    self.push_level(b, disp, out);
                }
                return;
            }
            "svg" => {
                let wide = st.width.px(None).or_else(|| crate::svg::natural_width(self.doc, node)).is_some_and(|w| w >= 40.0);
                if self.opts.show_images && wide {
                    if let Some(img) = (self.opts.svg)(node, st.color) {
                        let b = LBox::new(Some(node), st.clone(), Kind::Image(img));
                        self.push_level(b, disp, out);
                    }
                }
                return;
            }
            "iframe" | "video" | "audio" => {
                let src = self.doc.attr(node, "src").unwrap_or("").to_string();
                let kind = match self.doc.tag(node) {
                    "iframe" => "frame",
                    other => other,
                };
                if !src.is_empty() {
                    out.push(Child::Item(Item::Text { text: format!("[{}: {}]", kind, src), style: st.clone(), node, bg }));
                }
                return;
            }
            _ => {}
        }
        match disp {
            Display::Inline => {
                self.pseudo(node, PseudoEl::Before, out, bg);
                let own = st.background();
                let ibg = if own.a > 0 { Some(own) } else { bg };
                let cells = |v: &Len| (v.px(None).unwrap_or(0.0).max(0.0) / crate::layout::CW).round() as usize;
                let pad = |n: usize, c: Option<Color>, out: &mut Vec<Child>| {
                    if n > 0 {
                        out.push(Child::Item(Item::Text { text: "\u{a0}".repeat(n.min(8)), style: st.clone(), node, bg: c }));
                    }
                };
                pad(cells(&st.margin[3]), bg, out);
                pad(cells(&st.padding[3]), ibg, out);
                let start = out.len();
                self.children(node, &st, out, false, ibg);
                if blank_since(out, start) {
                    if let Some(l) = self.label_text(node) {
                        out.push(Child::Item(Item::Text { text: l, style: st.clone(), node, bg: ibg }));
                    }
                }
                pad(cells(&st.padding[1]), ibg, out);
                pad(cells(&st.margin[1]), bg, out);
                self.pseudo(node, PseudoEl::After, out, bg);
            }
            _ => {
                let b = self.make_box(node, st, disp);
                self.push_level(b, disp, out);
            }
        }
    }

    fn make_box(&mut self, node: NodeId, st: Rc<Style>, disp: Display) -> LBox {
        let mut b = LBox::new(Some(node), st.clone(), Kind::Flow);
        match disp {
            Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid => {
                b.kind = if matches!(disp, Display::Flex | Display::InlineFlex) { Kind::Flex } else { Kind::Grid };
                let mut kids = Vec::new();
                self.pseudo(node, PseudoEl::Before, &mut kids, None);
                self.children(node, &st, &mut kids, true, None);
                self.pseudo(node, PseudoEl::After, &mut kids, None);
                b.content = Content::Blocks(self.finish_items(kids, &st));
            }
            Display::Table | Display::InlineTable => {
                b.kind = Kind::Table;
                b.content = Content::Blocks(self.table_rows(node, false));
            }
            Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup => {
                b.kind = Kind::Table;
                b.style = Rc::new(Style { display: Display::Table, ..(*st).clone() });
                b.content = Content::Blocks(self.table_rows(node, true));
            }
            Display::TableRow => {
                let cells = self.row_cells(node);
                let header = !cells.is_empty() && cells.iter().all(|c| c.node.is_some_and(|n| self.doc.tag(n) == "th"));
                b.kind = Kind::Row { header };
                b.content = Content::Blocks(cells);
            }
            _ => {
                let mut kids = Vec::new();
                if self.doc.tag(node) == "summary" {
                    let open = self.doc.nodes[node].parent.is_some_and(|p| self.doc.attr(p, "open").is_some());
                    let mark = if open { "\u{25be} " } else { "\u{25b8} " };
                    kids.push(Child::Item(Item::Text { text: mark.replace(' ', "\u{a0}"), style: st.clone(), node, bg: None }));
                }
                self.pseudo(node, PseudoEl::Before, &mut kids, None);
                let start = kids.len();
                self.children(node, &st, &mut kids, false, None);
                if blank_since(&kids, start) {
                    if let Some(l) = self.label_text(node) {
                        kids.push(Child::Item(Item::Text { text: l, style: st.clone(), node, bg: None }));
                    }
                }
                self.pseudo(node, PseudoEl::After, &mut kids, None);
                b.content = self.finish(kids, &st);
                if disp == Display::ListItem {
                    b.marker = self.marker(node, &st);
                }
                if disp == Display::TableCell {
                    b.cell = true;
                    b.item = true;
                    b.colspan = self.doc.attr(node, "colspan").and_then(|v| v.trim().parse().ok()).unwrap_or(1).clamp(1, 200);
                    b.rowspan = self.doc.attr(node, "rowspan").and_then(|v| v.trim().parse().ok()).unwrap_or(1).clamp(1, 200);
                }
                if disp == Display::TableCaption {
                    b.caption = true;
                }
            }
        }
        b
    }

    fn marker(&self, node: NodeId, st: &Style) -> Option<String> {
        let ordinal = || -> i32 {
            let Some(p) = self.doc.nodes[node].parent else {
                return 1;
            };
            let mut n: i32 = self.doc.attr(p, "start").and_then(|s| s.trim().parse().ok()).unwrap_or(1);
            for &sib in &self.doc.nodes[p].children {
                if self.doc.tag(sib) != "li" {
                    continue;
                }
                if let Some(v) = self.doc.attr(sib, "value").and_then(|s| s.trim().parse::<i32>().ok()) {
                    n = v;
                }
                if sib == node {
                    break;
                }
                if self.style(sib).is_some_and(|s| s.display != Display::None) {
                    n += 1;
                }
            }
            n
        };
        Some(match st.list_style {
            ListStyle::None => return None,
            ListStyle::Disc => "\u{2022}".to_string(),
            ListStyle::Circle => "\u{25e6}".to_string(),
            ListStyle::Square => "\u{25aa}".to_string(),
            ListStyle::Decimal => format!("{}.", ordinal()),
            ListStyle::LowerAlpha => format!("{}.", alpha(ordinal(), false)),
            ListStyle::UpperAlpha => format!("{}.", alpha(ordinal(), true)),
            ListStyle::LowerRoman => format!("{}.", roman(ordinal(), false)),
            ListStyle::UpperRoman => format!("{}.", roman(ordinal(), true)),
        })
    }

    fn anon(&self, st: &Rc<Style>, items: Vec<Item>) -> LBox {
        let mut b = LBox::new(None, Rc::new(Style::anonymous(st)), Kind::Flow);
        b.ph_only = items.iter().all(|i| is_blank(i) || matches!(i, Item::Placeholder(_)));
        b.content = Content::Inline(items);
        b
    }

    fn finish(&mut self, kids: Vec<Child>, st: &Rc<Style>) -> Content {
        if !kids.iter().any(|k| matches!(k, Child::Block(_))) {
            let items: Vec<Item> = kids
                .into_iter()
                .filter_map(|k| match k {
                    Child::Item(i) => Some(i),
                    _ => None,
                })
                .collect();
            if items.iter().all(is_blank) {
                return Content::None;
            }
            return Content::Inline(items);
        }
        let kids = self.fix_table_parts(kids, st);
        let mut out = Vec::new();
        let mut run: Vec<Item> = Vec::new();
        for k in kids {
            match k {
                Child::Item(i) => run.push(i),
                Child::Block(b) => {
                    if !run.iter().all(is_blank) {
                        out.push(self.anon(st, std::mem::take(&mut run)));
                    }
                    run.clear();
                    out.push(b);
                }
            }
        }
        if !run.iter().all(is_blank) {
            out.push(self.anon(st, run));
        }
        Content::Blocks(out)
    }

    fn finish_items(&mut self, kids: Vec<Child>, st: &Rc<Style>) -> Vec<LBox> {
        let kids = self.fix_table_parts(kids, st);
        let mut out = Vec::new();
        let mut run: Vec<Item> = Vec::new();
        let flush = |run: &mut Vec<Item>, out: &mut Vec<LBox>, this: &Self| {
            if !run.iter().all(is_blank) {
                let mut b = this.anon(st, std::mem::take(run));
                b.item = true;
                out.push(b);
            }
            run.clear();
        };
        for k in kids {
            match k {
                Child::Item(Item::Atom(mut b)) => {
                    flush(&mut run, &mut out, self);
                    b.inline_level = false;
                    b.item = true;
                    out.push(b);
                }
                Child::Item(i) => run.push(i),
                Child::Block(mut b) => {
                    flush(&mut run, &mut out, self);
                    b.item = true;
                    out.push(b);
                }
            }
        }
        flush(&mut run, &mut out, self);
        out
    }

    fn fix_table_parts(&self, kids: Vec<Child>, st: &Rc<Style>) -> Vec<Child> {
        let stray = |k: &Child| matches!(k, Child::Block(b) if b.cell || matches!(b.kind, Kind::Row { .. }));
        if !kids.iter().any(stray) {
            return kids;
        }
        let anon = Rc::new(Style::anonymous(st));
        let mut out: Vec<Child> = Vec::new();
        let mut cells: Vec<LBox> = Vec::new();
        let mut rows: Vec<LBox> = Vec::new();
        let flush_cells = |cells: &mut Vec<LBox>, rows: &mut Vec<LBox>| {
            if !cells.is_empty() {
                let mut r = LBox::new(None, anon.clone(), Kind::Row { header: false });
                r.content = Content::Blocks(std::mem::take(cells));
                rows.push(r);
            }
        };
        let flush_rows = |rows: &mut Vec<LBox>, out: &mut Vec<Child>| {
            if !rows.is_empty() {
                let mut t = LBox::new(None, Rc::new(Style { display: Display::Table, width: Len::Pct(100.0), ..(*anon).clone() }), Kind::Table);
                t.content = Content::Blocks(std::mem::take(rows));
                out.push(Child::Block(t));
            }
        };
        for k in kids {
            match k {
                Child::Block(b) if b.cell => cells.push(b),
                Child::Block(b) if matches!(b.kind, Kind::Row { .. }) => {
                    flush_cells(&mut cells, &mut rows);
                    rows.push(b);
                }
                Child::Item(ref i) if is_blank(i) && (!cells.is_empty() || !rows.is_empty()) => {}
                other => {
                    flush_cells(&mut cells, &mut rows);
                    flush_rows(&mut rows, &mut out);
                    out.push(other);
                }
            }
        }
        flush_cells(&mut cells, &mut rows);
        flush_rows(&mut rows, &mut out);
        out
    }

    fn row_cells(&mut self, node: NodeId) -> Vec<LBox> {
        let mut cells = Vec::new();
        for c in self.kids(node) {
            if self.doc.el(c).is_none() {
                continue;
            }
            let Some(st) = self.style(c) else {
                continue;
            };
            if st.display == Display::None || matches!(st.position, Position::Absolute | Position::Fixed) {
                continue;
            }
            let mut b = self.make_box(c, st, Display::TableCell);
            if !matches!(b.kind, Kind::Flow) {
                let mut wrap = LBox::new(None, Rc::new(Style::anonymous(&b.style)), Kind::Flow);
                wrap.content = Content::Blocks(vec![b]);
                b = wrap;
            }
            b.cell = true;
            b.item = true;
            cells.push(b);
        }
        cells
    }

    fn row(&mut self, node: NodeId, header: bool) -> Option<LBox> {
        let st = self.style(node)?;
        if st.display == Display::None {
            return None;
        }
        let cells = self.row_cells(node);
        let all_th = !cells.is_empty() && cells.iter().all(|c| c.node.is_some_and(|n| self.doc.tag(n) == "th"));
        let mut b = LBox::new(Some(node), st, Kind::Row { header: header || all_th });
        b.content = Content::Blocks(cells);
        Some(b)
    }

    fn table_rows(&mut self, node: NodeId, is_group: bool) -> Vec<LBox> {
        let mut caps = Vec::new();
        let mut head = Vec::new();
        let mut body = Vec::new();
        let mut foot = Vec::new();
        let tst = self.style(node).unwrap();
        let mut stray: Vec<Child> = Vec::new();
        let flush_stray = |stray: &mut Vec<Child>, body: &mut Vec<LBox>, this: &mut Self| {
            if stray.is_empty() {
                return;
            }
            let kids = std::mem::take(stray);
            if kids.iter().all(|k| matches!(k, Child::Item(i) if is_blank(i))) {
                return;
            }
            let anon = Rc::new(Style::anonymous(&tst));
            let cells: Vec<LBox> = if kids.iter().all(|k| matches!(k, Child::Block(b) if b.cell) || matches!(k, Child::Item(i) if is_blank(i))) {
                kids.into_iter()
                    .filter_map(|k| match k {
                        Child::Block(b) => Some(b),
                        _ => None,
                    })
                    .collect()
            } else {
                let mut cell = LBox::new(None, anon.clone(), Kind::Flow);
                cell.content = this.finish(kids, &anon);
                cell.cell = true;
                cell.item = true;
                vec![cell]
            };
            let mut r = LBox::new(None, anon, Kind::Row { header: false });
            r.content = Content::Blocks(cells);
            body.push(r);
        };
        for c in self.kids(node) {
            let st = match &self.doc.nodes[c].data {
                NodeData::Element(_) => match self.style(c) {
                    Some(s) => s,
                    None => continue,
                },
                NodeData::Text(t) => {
                    if !t.trim().is_empty() {
                        stray.push(Child::Item(Item::Text { text: t.clone(), style: tst.clone(), node, bg: None }));
                    }
                    continue;
                }
                _ => continue,
            };
            let d = if is_group && st.display != Display::TableRow && st.display != Display::None { Display::Block } else { st.display };
            match d {
                Display::None | Display::TableColumn => {}
                Display::TableCaption => {
                    flush_stray(&mut stray, &mut body, self);
                    let b = self.make_box(c, st, Display::TableCaption);
                    caps.push(b);
                }
                Display::TableHeaderGroup | Display::TableFooterGroup | Display::TableRowGroup => {
                    flush_stray(&mut stray, &mut body, self);
                    let is_head = d == Display::TableHeaderGroup;
                    let mut rows = Vec::new();
                    for r in self.kids(c) {
                        if self.style(r).is_some_and(|s| s.display == Display::TableRow) {
                            if let Some(rb) = self.row(r, is_head) {
                                rows.push(rb);
                            }
                        }
                    }
                    match d {
                        Display::TableHeaderGroup => head.extend(rows),
                        Display::TableFooterGroup => foot.extend(rows),
                        _ => body.extend(rows),
                    }
                }
                Display::TableRow => {
                    flush_stray(&mut stray, &mut body, self);
                    if let Some(rb) = self.row(c, false) {
                        body.push(rb);
                    }
                }
                _ => self.element(c, &mut stray, false, None),
            }
        }
        flush_stray(&mut stray, &mut body, self);
        caps.into_iter().chain(head).chain(body).chain(foot).collect()
    }
}

pub fn build(doc: &Document, styles: &StyleMap, opts: &BuildOpts) -> Option<(LBox, Vec<Option<LBox>>)> {
    let html = doc.nodes[0].children.iter().copied().find(|&c| doc.el(c).is_some())?;
    let st = styles.styles[html].clone()?;
    if st.display == Display::None {
        return None;
    }
    let mut b = Builder { doc, styles, opts, oof: Vec::new() };
    let mut root = b.make_box(html, st, Display::Block);
    root.root = true;
    Some((root, b.oof))
}
