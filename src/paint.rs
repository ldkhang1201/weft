use crate::boxtree::*;
use crate::dom::{Document, NodeId};
use crate::layout::{cwid, rel_offset, swidth, Placed};
use crate::style::*;
use crate::values::Color;
use std::collections::{HashMap, HashSet};

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const UNDER: u8 = 4;
pub const STRIKE: u8 = 8;
pub const CONT: u8 = 16;
pub const FILLED: u8 = 32;
pub const IMAGE: u8 = 64;

const LU: u8 = 1;
const LD: u8 = 2;
const LL: u8 = 4;
const LR: u8 = 8;
const LHEAVY: u8 = 16;
const LDOUBLE: u8 = 32;
const LDASH: u8 = 64;
const LROUND: u8 = 128;

const MAX_ROWS: i32 = 40000;

#[derive(Clone, Copy)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub attr: u8,
    pub line: u8,
    pub target: u32,
    pub img: u32,
}

#[derive(Clone, Copy)]
pub struct Clip {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

pub struct Canvas {
    pub w: i32,
    pub rows: Vec<Vec<Cell>>,
    pub bg: Color,
    pub fg: Color,
    pub layer: bool,
}

pub fn glyph(bits: u8, ascii: bool) -> char {
    let dir = (bits & 15) as usize;
    if ascii {
        return match dir {
            0 => ' ',
            1 | 2 | 3 => '|',
            4 | 8 | 12 => '-',
            _ => '+',
        };
    }
    const LIGHT: [char; 16] =
        [' ', '│', '│', '│', '─', '┘', '┐', '┤', '─', '└', '┌', '├', '─', '┴', '┬', '┼'];
    const HEAVY: [char; 16] =
        [' ', '┃', '┃', '┃', '━', '┛', '┓', '┫', '━', '┗', '┏', '┣', '━', '┻', '┳', '╋'];
    const DOUBLE: [char; 16] =
        [' ', '║', '║', '║', '═', '╝', '╗', '╣', '═', '╚', '╔', '╠', '═', '╩', '╦', '╬'];
    if bits & LHEAVY != 0 {
        HEAVY[dir]
    } else if bits & LDOUBLE != 0 {
        DOUBLE[dir]
    } else if bits & LDASH != 0 && (dir == 3 || dir == 12 || dir == 1 || dir == 2 || dir == 4 || dir == 8) {
        if dir <= 3 {
            '┆'
        } else {
            '┄'
        }
    } else if bits & LROUND != 0 && matches!(dir, 5 | 6 | 9 | 10) {
        match dir {
            5 => '╯',
            6 => '╮',
            9 => '╰',
            _ => '╭',
        }
    } else {
        LIGHT[dir]
    }
}

fn ascii_sub(c: char) -> char {
    match c {
        '\u{2022}' | '\u{25aa}' => '*',
        '\u{25e6}' => 'o',
        '\u{25b8}' => '>',
        '\u{25be}' => 'v',
        '\u{2580}' => '#',
        '\u{201c}' | '\u{201d}' => '"',
        '\u{2018}' | '\u{2019}' => '\'',
        '\u{2013}' | '\u{2014}' => '-',
        '\u{2026}' => '.',
        c if (c as u32) < 0x80 => c,
        _ => '?',
    }
}

impl Canvas {
    pub fn new(w: i32, bg: Color, fg: Color, layer: bool) -> Canvas {
        Canvas { w: w.max(1), rows: Vec::new(), bg, fg, layer }
    }

    fn blank(&self) -> Cell {
        if self.layer {
            Cell { ch: '\0', fg: self.fg, bg: Color::TRANSPARENT, attr: 0, line: 0, target: 0, img: 0 }
        } else {
            Cell { ch: ' ', fg: self.fg, bg: self.bg, attr: FILLED, line: 0, target: 0, img: 0 }
        }
    }

    pub fn ensure(&mut self, y: i32) {
        let blank = self.blank();
        while (self.rows.len() as i32) <= y.min(MAX_ROWS - 1) {
            self.rows.push(vec![blank; self.w as usize]);
        }
    }

    fn cell(&mut self, x: i32, y: i32) -> Option<&mut Cell> {
        if x < 0 || x >= self.w || y < 0 || y >= MAX_ROWS {
            return None;
        }
        self.ensure(y);
        Some(&mut self.rows[y as usize][x as usize])
    }

    pub fn bg_at(&mut self, x: i32, y: i32) -> Color {
        let base = self.bg;
        match self.cell(x, y) {
            Some(c) if c.bg.a > 0 => c.bg.over(base),
            _ => base,
        }
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color, clip: &Clip) {
        for yy in y.max(clip.y0)..(y + h).min(clip.y1) {
            for xx in x.max(clip.x0)..(x + w).min(clip.x1) {
                if let Some(cell) = self.cell(xx, yy) {
                    cell.bg = c.over(cell.bg);
                    if c.a >= 250 {
                        cell.ch = ' ';
                        cell.line = 0;
                        cell.attr = FILLED;
                        cell.target = 0;
                        cell.img = 0;
                    } else {
                        cell.attr |= FILLED;
                        cell.fg = c.over(cell.fg);
                    }
                }
            }
        }
    }

    pub fn mark(&mut self, x: i32, y: i32, w: i32, h: i32, target: u32, clip: &Clip) {
        for yy in y.max(clip.y0)..(y + h).min(clip.y1) {
            for xx in x.max(clip.x0)..(x + w).min(clip.x1) {
                if let Some(cell) = self.cell(xx, yy) {
                    cell.target = target;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, x: i32, y: i32, s: &str, fg: Color, attr: u8, bg: Option<Color>, target: u32, clip: &Clip) {
        if y < clip.y0 || y >= clip.y1 {
            return;
        }
        let base = self.bg;
        let mut cx = x;
        for ch in s.chars() {
            let w = cwid(ch);
            if w == 0 {
                continue;
            }
            if cx >= clip.x0 && cx + w <= clip.x1 {
                let mut placed = None;
                if let Some(cell) = self.cell(cx, y) {
                    if let Some(b) = bg {
                        cell.bg = b.over(cell.bg);
                        cell.attr |= FILLED;
                    }
                    let under = if cell.bg.a == 0 { base } else { cell.bg.over(base) };
                    let f = fg.over(under);
                    cell.ch = ch;
                    cell.fg = Color { a: 255, ..f };
                    cell.attr = (cell.attr & FILLED) | attr;
                    cell.line = 0;
                    cell.img = 0;
                    if target != 0 {
                        cell.target = target;
                    }
                    placed = Some(*cell);
                }
                if w == 2 {
                    if let (Some(p), Some(c2)) = (placed, self.cell(cx + 1, y)) {
                        *c2 = Cell { ch: ' ', attr: (p.attr & FILLED) | CONT, ..p };
                    }
                }
            }
            cx += w;
        }
    }

    fn put(&mut self, x: i32, y: i32, ch: char, fg: Color, bg: Option<Color>, target: u32, clip: &Clip) {
        if x < clip.x0 || x >= clip.x1 || y < clip.y0 || y >= clip.y1 {
            return;
        }
        if let Some(cell) = self.cell(x, y) {
            if let Some(b) = bg {
                cell.bg = b;
                cell.attr |= FILLED;
            }
            cell.ch = ch;
            cell.fg = fg;
            cell.attr = (cell.attr & FILLED) | IMAGE;
            cell.line = 0;
            cell.img = 0;
            if target != 0 {
                cell.target = target;
            }
        }
    }

    fn put_img(&mut self, x: i32, y: i32, id: u32, row: u32, col: u32, target: u32, clip: &Clip) {
        if x < clip.x0 || x >= clip.x1 || y < clip.y0 || y >= clip.y1 {
            return;
        }
        if let Some(cell) = self.cell(x, y) {
            cell.ch = crate::pix::PLACEHOLDER;
            cell.fg = Color::rgb((id >> 16) as u8, (id >> 8) as u8, id as u8);
            cell.attr &= FILLED;
            cell.line = 0;
            cell.img = ((row + 1) << 12) | (col + 1);
            if target != 0 {
                cell.target = target;
            }
        }
    }

    fn line_cell(&mut self, x: i32, y: i32, bits: u8, fg: Color, clip: &Clip) {
        if x < clip.x0 || x >= clip.x1 || y < clip.y0 || y >= clip.y1 {
            return;
        }
        let base = self.bg;
        if let Some(c) = self.cell(x, y) {
            let under = if c.bg.a == 0 { base } else { c.bg.over(base) };
            c.ch = ' ';
            c.img = 0;
            c.line |= bits;
            c.fg = Color { a: 255, ..fg.over(under) };
            c.attr &= FILLED;
        }
    }

    pub fn hline(&mut self, x0: i32, x1: i32, y: i32, fg: Color, style: u8, clip: &Clip) {
        for x in x0..=x1 {
            let mut bits = (if x > x0 { LL } else { 0 }) | (if x < x1 { LR } else { 0 });
            if x0 == x1 {
                bits = LL | LR;
            }
            self.line_cell(x, y, bits | style, fg, clip);
        }
    }

    pub fn vline(&mut self, x: i32, y0: i32, y1: i32, fg: Color, style: u8, clip: &Clip) {
        for y in y0..=y1 {
            let mut bits = (if y > y0 { LU } else { 0 }) | (if y < y1 { LD } else { 0 });
            if y0 == y1 {
                bits = LU | LD;
            }
            self.line_cell(x, y, bits | style, fg, clip);
        }
    }

    pub fn char_at(cell: &Cell, ascii: bool) -> char {
        let c = if cell.line != 0 {
            glyph(cell.line, ascii)
        } else if cell.ch == '\0' || cell.img != 0 {
            ' '
        } else {
            cell.ch
        };
        if ascii {
            ascii_sub(c)
        } else {
            c
        }
    }

    pub fn row_text(&self, y: usize, ascii: bool) -> String {
        let mut s = String::new();
        for cell in &self.rows[y] {
            if cell.attr & CONT != 0 {
                continue;
            }
            s.push(Canvas::char_at(cell, ascii));
        }
        s
    }

    pub fn to_text(&self, ascii: bool) -> String {
        let mut out = String::new();
        for y in 0..self.rows.len() {
            out.push_str(self.row_text(y, ascii).trim_end());
            out.push('\n');
        }
        while out.ends_with("\n\n") {
            out.pop();
        }
        out
    }

    pub fn to_ansi(&self, ascii: bool, theme: crate::theme::Theme) -> String {
        let mut out = String::new();
        for row in &self.rows {
            let mut last: Option<(Color, Color, u8)> = None;
            for cell in row {
                if cell.attr & CONT != 0 {
                    continue;
                }
                let (fg, bg) = theme.colors(cell, self.bg);
                sgr(&mut out, fg, bg, cell.attr, true, &mut last);
                out.push(Canvas::char_at(cell, ascii));
            }
            out.push_str("\x1b[0m\n");
        }
        out
    }

    pub fn to_html(&self) -> String {
        let mut out = String::from(
            "<html><body style=\"margin:0;background:#000\"><pre style=\"font:14px/16px Menlo,monospace;margin:0\">",
        );
        for row in &self.rows {
            for cell in row {
                if cell.attr & CONT != 0 {
                    continue;
                }
                let c = Canvas::char_at(cell, false);
                let esc = match c {
                    '<' => "&lt;".to_string(),
                    '>' => "&gt;".to_string(),
                    '&' => "&amp;".to_string(),
                    c => c.to_string(),
                };
                let mut st = format!(
                    "color:rgb({},{},{});background:rgb({},{},{});",
                    cell.fg.r, cell.fg.g, cell.fg.b, cell.bg.r, cell.bg.g, cell.bg.b
                );
                if cell.attr & BOLD != 0 {
                    st.push_str("font-weight:bold;");
                }
                if cell.attr & ITALIC != 0 {
                    st.push_str("font-style:italic;");
                }
                if cell.attr & UNDER != 0 {
                    st.push_str("text-decoration:underline;");
                }
                out.push_str(&format!("<span style=\"{}\">{}</span>", st, esc));
            }
            out.push('\n');
        }
        out.push_str("</pre></body></html>");
        out
    }
}

fn c256(c: Color) -> u8 {
    // Keep subtle terminal panel tints on the gray ramp. The xterm cube
    // starts at 0, 95, 135, ... and would turn most dark shades into black.
    if c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b) < 16 {
        let gray = (c.lum() * 255.0).round() as u8;
        return match gray {
            0..=3 => 16,
            247..=255 => 231,
            _ => 232 + (gray - 3) / 10,
        };
    }
    let q = |v: u8| match v {
        0..=47 => 0,
        48..=114 => 1,
        _ => 2 + (v - 115) / 40,
    };
    16 + 36 * q(c.r) + 6 * q(c.g) + q(c.b)
}

pub fn sgr(out: &mut String, fg: Color, bg: Color, attr: u8, truecolor: bool, last: &mut Option<(Color, Color, u8)>) {
    let attr = attr & (BOLD | ITALIC | UNDER | STRIKE);
    if *last == Some((fg, bg, attr)) {
        return;
    }
    out.push_str("\x1b[0");
    if attr & BOLD != 0 {
        out.push_str(";1");
    }
    if attr & ITALIC != 0 {
        out.push_str(";3");
    }
    if attr & UNDER != 0 {
        out.push_str(";4");
    }
    if attr & STRIKE != 0 {
        out.push_str(";9");
    }
    use std::fmt::Write;
    for (code, color) in [(38, fg), (48, bg)] {
        if color.a == 0 {
            let _ = write!(out, ";{}", code + 1);
        } else if truecolor {
            let _ = write!(out, ";{code};2;{};{};{}", color.r, color.g, color.b);
        } else {
            let _ = write!(out, ";{code};5;{}", c256(color));
        }
    }
    out.push('m');
    *last = Some((fg, bg, attr));
}

pub struct Target {
    pub node: NodeId,
    pub x: i32,
    pub y: i32,
    pub layer: Option<usize>,
    from_text: bool,
}

pub struct Layer {
    pub canvas: Canvas,
    pub x: i32,
    pub y: i32,
}

pub struct Output {
    pub canvas: Canvas,
    pub layers: Vec<Layer>,
    pub targets: Vec<Target>,
    pub anchors: HashMap<String, i32>,
}

struct Painter<'a> {
    canvas: Canvas,
    doc: &'a Document,
    ia: &'a [Option<NodeId>],
    targets: Vec<Target>,
    tmap: HashMap<NodeId, u32>,
    anchors: HashMap<String, i32>,
    seen: HashSet<NodeId>,
    skip_bg: Vec<NodeId>,
    blocks: bool,
    deferred: Vec<(&'a LBox, i32, i32, Clip, f32)>,
    big: f32,
    pix: Option<&'a std::cell::RefCell<crate::pix::PixAlloc>>,
    cur_layer: Option<usize>,
}

fn fit(s: &str, n: i32) -> String {
    let mut out = String::new();
    let mut w = 0;
    for c in s.chars() {
        let cw = cwid(c);
        if c == '\n' || w + cw > n {
            break;
        }
        out.push(c);
        w += cw;
    }
    for _ in w..n {
        out.push(' ');
    }
    out
}

impl<'a> Painter<'a> {
    fn target(&mut self, node: Option<NodeId>, x: i32, y: i32, text: bool) -> u32 {
        let Some(n) = node else {
            return 0;
        };
        let Some(t) = self.ia[n] else {
            return 0;
        };
        if let Some(&id) = self.tmap.get(&t) {
            let tg = &mut self.targets[id as usize - 1];
            if tg.layer == self.cur_layer && text && (!tg.from_text || (y, x) < (tg.y, tg.x)) {
                tg.x = x;
                tg.y = y;
                tg.from_text = true;
            }
            id
        } else {
            self.targets.push(Target { node: t, x, y, layer: self.cur_layer, from_text: text });
            let id = self.targets.len() as u32;
            self.tmap.insert(t, id);
            id
        }
    }

    fn anchor(&mut self, node: NodeId, y: i32) {
        if self.cur_layer.is_some() {
            return;
        }
        let mut cur = Some(node);
        while let Some(n) = cur {
            if !self.seen.insert(n) {
                break;
            }
            if let Some(el) = self.doc.el(n) {
                if let Some(id) = &el.id {
                    self.anchors.entry(id.clone()).or_insert(y);
                }
                if el.tag == "a" {
                    if let Some(name) = self.doc.attr(n, "name") {
                        self.anchors.entry(name.to_string()).or_insert(y);
                    }
                }
            }
            cur = self.doc.nodes[n].parent;
        }
    }

    fn borders(&mut self, b: &LBox, bx: i32, by: i32, clip: &Clip, op: f32) {
        if b.bd == [0; 4] || b.w <= 0 || b.h <= 0 {
            return;
        }
        let st = &b.style;
        let col = |i: usize| st.border[i].color.unwrap_or(st.color).fade(op);
        let sty = |i: usize| {
            let bd = &st.border[i];
            (if bd.width >= 4.0 { LHEAVY } else { 0 })
                | match bd.style {
                    BorderStyle::Double => LDOUBLE,
                    BorderStyle::Dashed => LDASH,
                    _ => 0,
                }
                | if st.radius { LROUND } else { 0 }
        };
        let (x0, y0, x1, y1) = (bx, by, bx + b.w - 1, by + b.h - 1);
        if b.inline_level && b.bd[0] == 0 && b.bd[2] == 0 {
            if b.h == 1 {
                if b.bd[3] > 0 && col(3).a >= 16 {
                    self.canvas.text(x0, y0, "[", col(3), 0, None, 0, clip);
                }
                if b.bd[1] > 0 && col(1).a >= 16 {
                    self.canvas.text(x1, y0, "]", col(1), 0, None, 0, clip);
                }
            }
            return;
        }
        let shown = |i: usize| b.bd[i] > 0 && col(i).a >= 16;
        if shown(0) {
            self.canvas.hline(x0, x1, y0, col(0), sty(0), clip);
        }
        if shown(2) {
            self.canvas.hline(x0, x1, y1, col(2), sty(2), clip);
        }
        if shown(3) {
            self.canvas.vline(x0, y0, y1, col(3), sty(3), clip);
        }
        if shown(1) {
            self.canvas.vline(x1, y0, y1, col(1), sty(1), clip);
        }
    }

    fn control(&mut self, c: &Ctl, b: &LBox, bx: i32, by: i32, tid: u32, clip: &Clip, op: f32) {
        let fg = b.style.color.fade(op);
        let w = b.w;
        if w <= 0 {
            return;
        }
        match c {
            Ctl::Text { value, placeholder, password, .. } => {
                let (shown, dim) = if value.is_empty() {
                    (placeholder.clone(), true)
                } else if *password {
                    ("\u{2022}".repeat(value.chars().count()), false)
                } else {
                    (value.clone(), false)
                };
                self.canvas.text(bx, by, "[", fg, 0, None, tid, clip);
                let f = if dim { fg.fade(0.55) } else { fg };
                self.canvas.text(bx + 1, by, &fit(&shown, w - 2), f, UNDER, None, tid, clip);
                self.canvas.text(bx + w - 1, by, "]", fg, 0, None, tid, clip);
            }
            Ctl::Area { value, .. } => {
                let lines: Vec<&str> = value.lines().collect();
                for r in 0..b.h {
                    let line = lines.get(r as usize).copied().unwrap_or("");
                    self.canvas.text(bx, by + r, "[", fg, 0, None, tid, clip);
                    self.canvas.text(bx + 1, by + r, &fit(line, w - 2), fg, UNDER, None, tid, clip);
                    self.canvas.text(bx + w - 1, by + r, "]", fg, 0, None, tid, clip);
                }
            }
            Ctl::Check { on, radio } => {
                let s = match (radio, on) {
                    (false, true) => "[x]",
                    (false, false) => "[ ]",
                    (true, true) => "(\u{2022})",
                    (true, false) => "( )",
                };
                self.canvas.text(bx, by, s, fg, 0, None, tid, clip);
            }
            Ctl::Select { label } => {
                let s = format!("[{} \u{25be}]", fit(label, w - 4));
                self.canvas.text(bx, by, &s, fg, 0, None, tid, clip);
            }
            Ctl::Button { label } => {
                let s = format!("[ {} ]", fit(label, w - 4));
                self.canvas.text(bx, by, &s, fg, BOLD, None, tid, clip);
            }
        }
    }

    fn flush_deferred(&mut self) {
        let mut guard = 0;
        while !self.deferred.is_empty() && guard < 64 {
            let mut batch = std::mem::take(&mut self.deferred);
            batch.sort_by_key(|d| d.0.style.z_index);
            for (b, ox, oy, clip, op) in batch {
                self.paint_box(b, ox, oy, clip, op, true);
            }
            guard += 1;
        }
    }

    fn paint_box(&mut self, b: &'a LBox, ox: i32, oy: i32, clip: Clip, opacity: f32, forced: bool) {
        if b.style.opacity <= 0.01 {
            return;
        }
        if !forced && b.style.z_index > 0 && b.style.position == Position::Relative {
            self.deferred.push((b, ox, oy, clip, opacity));
            return;
        }
        let op = opacity * b.style.opacity;
        let (dx, dy) = rel_offset(b);
        let bx = ox + b.x + dx;
        let by = oy + b.y + dy;
        let vis = !b.style.hidden;
        if let Some(n) = b.node {
            self.anchor(n, by);
        }
        let tid = if vis && b.w > 0 && b.h > 0 { self.target(b.node, bx, by, false) } else { 0 };
        if vis && b.w > 0 && b.h > 0 {
            let bg = b.style.background().fade(op);
            let skip = b.node.is_some_and(|n| self.skip_bg.contains(&n));
            if bg.a > 0 && !skip {
                self.canvas.fill(bx, by, b.w, b.h, bg, &clip);
            }
            if tid != 0 {
                self.canvas.mark(bx, by, b.w, b.h, tid, &clip);
            }
            self.borders(b, bx, by, &clip, op);
            if let Some(m) = &b.marker {
                let mw = swidth(m);
                self.canvas.text(
                    bx + b.bd[3] + b.pd[3] - mw - 1,
                    by + b.bd[0] + b.pd[0],
                    m,
                    b.style.color.fade(op),
                    0,
                    None,
                    0,
                    &clip,
                );
            }
            match &b.kind {
                Kind::Image(img) if self.pix.is_some() && b.w <= 297 && b.h <= 297 => {
                    let id = self.pix.map(|p| p.borrow_mut().id(img, b.w, b.h)).unwrap_or(0);
                    for r in 0..b.h {
                        for c in 0..b.w {
                            self.canvas.put_img(bx + c, by + r, id, r as u32, c as u32, tid, &clip);
                        }
                    }
                }
                Kind::Image(img) => {
                    let under = self.canvas.bg_at(bx, by);
                    let cells = img.render(b.w, b.h, self.blocks, under);
                    for (i, (ch, fg, bgc)) in cells.iter().enumerate() {
                        let x = bx + i as i32 % b.w;
                        let y = by + i as i32 / b.w;
                        self.canvas.put(x, y, *ch, *fg, *bgc, tid, &clip);
                    }
                }
                Kind::Control(c) => self.control(c, b, bx, by, tid, &clip, op),
                _ => {}
            }
        }
        let mut c2 = clip;
        if b.style.overflow_x != Overflow::Visible {
            c2.x0 = c2.x0.max(bx + b.bd[3]);
            c2.x1 = c2.x1.min(bx + b.w - b.bd[1]);
        }
        if b.style.overflow_y != Overflow::Visible {
            c2.y0 = c2.y0.max(by + b.bd[0]);
            c2.y1 = c2.y1.min(by + b.h - b.bd[2]);
        }
        for f in &b.frags {
            if f.style.hidden {
                continue;
            }
            self.anchor(f.node, by + f.y);
            let tid = self.target(Some(f.node), bx + f.x, by + f.y, true);
            let st = &f.style;
            let attr = (if st.bold || st.font_size >= self.big { BOLD } else { 0 })
                | (if st.italic { ITALIC } else { 0 })
                | (if st.underline { UNDER } else { 0 })
                | (if st.strike { STRIKE } else { 0 });
            self.canvas.text(bx + f.x, by + f.y, &f.text, st.color.fade(op), attr, f.bg.map(|c| c.fade(op)), tid, &c2);
        }
        match &b.content {
            Content::Blocks(v) => {
                for k in v {
                    self.paint_box(k, bx, by, c2, op, false);
                }
            }
            Content::Inline(items) => {
                for it in items {
                    if let Item::Atom(a) = it {
                        self.paint_box(a, bx, by, c2, op, false);
                    }
                }
            }
            Content::None => {}
        }
        if vis && !b.rules.is_empty() {
            let base = self.canvas.bg_at(bx, by);
            let col = b.style.border[0].color.unwrap_or(b.style.color.fade(0.45).over(base)).fade(op);
            for &(horiz, a, e, c) in &b.rules {
                if horiz {
                    self.canvas.hline(bx + a, bx + e, by + c, col, 0, &clip);
                } else {
                    self.canvas.vline(bx + a, by + e, by + c, col, 0, &clip);
                }
            }
        }
    }
}

fn extent(b: &LBox, ox: i32, max: &mut i32) {
    let bx = ox + b.x;
    if !b.frags.is_empty() || matches!(b.kind, Kind::Image(_) | Kind::Control(_) | Kind::Table) {
        *max = (*max).max(bx + b.w);
        for f in &b.frags {
            *max = (*max).max(bx + f.x + f.w);
        }
    }
    if b.style.overflow_x != Overflow::Visible {
        return;
    }
    match &b.content {
        Content::Blocks(v) => {
            for k in v {
                extent(k, bx, max);
            }
        }
        Content::Inline(items) => {
            for it in items {
                if let Item::Atom(a) = it {
                    extent(a, bx, max);
                }
            }
        }
        Content::None => {}
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint<'a>(
    root: &'a LBox,
    placed: &'a [Placed],
    doc: &'a Document,
    ia: &'a [Option<NodeId>],
    bg: Color,
    fg: Color,
    skip_bg: Vec<NodeId>,
    vw: i32,
    vh: i32,
    blocks: bool,
    pinned: bool,
    base_font: f32,
    pix: Option<&'a std::cell::RefCell<crate::pix::PixAlloc>>,
) -> Output {
    let mut ext = vw;
    extent(root, 0, &mut ext);
    let w = ext.clamp(vw, vw * 4);
    let mut p = Painter {
        canvas: Canvas::new(w, bg, fg, false),
        doc,
        ia,
        targets: Vec::new(),
        tmap: HashMap::new(),
        anchors: HashMap::new(),
        seen: HashSet::new(),
        skip_bg,
        blocks,
        deferred: Vec::new(),
        big: base_font * 1.4,
        pix,
        cur_layer: None,
    };
    let full = Clip { x0: 0, y0: 0, x1: w, y1: MAX_ROWS };
    let mut order: Vec<usize> = (0..placed.len()).collect();
    order.sort_by_key(|&i| placed[i].b.style.z_index);
    for &i in order.iter().filter(|&&i| placed[i].b.style.z_index < 0 && !(placed[i].fixed && pinned)) {
        let pl = &placed[i];
        p.paint_box(&pl.b, pl.x - pl.b.x, pl.y - pl.b.y, full, 1.0, true);
    }
    p.paint_box(root, 0, 0, full, 1.0, true);
    p.flush_deferred();
    p.canvas.ensure(root.y + root.h - 1);
    p.canvas.ensure(0);
    let mut layers = Vec::new();
    for &i in &order {
        let pl = &placed[i];
        if pl.fixed && pinned {
            if pl.b.w <= 0 || pl.b.h <= 0 {
                continue;
            }
            let lw = pl.b.w.min(vw * 2);
            let lh = pl.b.h.min(vh * 3);
            let lc = Canvas::new(lw, bg, fg, true);
            let main = std::mem::replace(&mut p.canvas, lc);
            p.cur_layer = Some(layers.len());
            let (tx, ty) = rel_offset(&pl.b);
            p.paint_box(&pl.b, -pl.b.x - tx, -pl.b.y - ty, Clip { x0: 0, y0: 0, x1: lw, y1: lh }, 1.0, true);
            p.flush_deferred();
            p.cur_layer = None;
            let lc = std::mem::replace(&mut p.canvas, main);
            layers.push(Layer { canvas: lc, x: pl.x + tx, y: pl.y + ty });
        } else if pl.b.style.z_index >= 0 {
            p.paint_box(&pl.b, pl.x - pl.b.x, pl.y - pl.b.y, full, 1.0, true);
            p.flush_deferred();
        }
    }
    Output { canvas: p.canvas, layers, targets: p.targets, anchors: p.anchors }
}
