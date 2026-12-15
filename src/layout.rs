use crate::boxtree::*;
use crate::style::*;
use crate::values::*;
use unicode_normalization::UnicodeNormalization;
use unicode_width::UnicodeWidthChar;

pub const CW: f32 = 8.0;
pub const CH: f32 = 20.0;
const WORD_CAP: i32 = 20;

pub fn hx(px: f32) -> i32 {
    (px / CW).round() as i32
}

pub fn vy(px: f32) -> i32 {
    (px / CH).round() as i32
}

pub fn vsp(px: f32) -> i32 {
    let r = px.abs() / CH;
    let v = if r <= 2.0 { r } else { 2.0 + (r - 2.0) / 3.0 };
    (v.round() as i32) * if px < 0.0 { -1 } else { 1 }
}

pub fn cwid(c: char) -> i32 {
    c.width().unwrap_or(0) as i32
}

pub fn swidth(s: &str) -> i32 {
    s.chars().map(cwid).sum()
}

#[derive(Default)]
pub struct Floats {
    left: Vec<[i32; 4]>,
    right: Vec<[i32; 4]>,
}

impl Floats {
    pub fn insets(&self, y0: i32, y1: i32, cl: i32, cr: i32) -> (i32, i32) {
        let mut l = 0;
        let mut r = 0;
        for f in &self.left {
            if f[2] < y1 && f[3] > y0 {
                l = l.max(f[1] - cl);
            }
        }
        for f in &self.right {
            if f[2] < y1 && f[3] > y0 {
                r = r.max(cr - f[0]);
            }
        }
        (l.max(0), r.max(0))
    }

    pub fn clear_y(&self, c: Clear) -> i32 {
        let mut y = -1_000_000;
        if matches!(c, Clear::Left | Clear::Both) {
            for f in &self.left {
                y = y.max(f[3]);
            }
        }
        if matches!(c, Clear::Right | Clear::Both) {
            for f in &self.right {
                y = y.max(f[3]);
            }
        }
        y
    }

    pub fn bottom(&self) -> i32 {
        self.clear_y(Clear::Both)
    }

    pub fn next_bottom(&self, y: i32) -> Option<i32> {
        self.left.iter().chain(self.right.iter()).map(|f| f[3]).filter(|&b| b > y).min()
    }

    fn place(&mut self, left: bool, w: i32, h: i32, y: i32, cl: i32, cr: i32) -> (i32, i32) {
        let last_top = self.left.iter().chain(self.right.iter()).map(|f| f[2]).max().unwrap_or(y);
        let mut y = y.max(last_top);
        loop {
            let (l, r) = self.insets(y, y + h.max(1), cl, cr);
            let fits = w <= cr - cl - l - r || (l == 0 && r == 0);
            let next = if fits { None } else { self.next_bottom(y) };
            match next {
                Some(nb) => y = nb,
                None => {
                    let x = if left { cl + l } else { cr - r - w };
                    let rect = [x, x + w, y, y + h];
                    if left {
                        self.left.push(rect);
                    } else {
                        self.right.push(rect);
                    }
                    return (x, y);
                }
            }
        }
    }
}

pub struct Cx {
    pub vw: i32,
    pub vh: i32,
    pub floats: Vec<Floats>,
    pub aspect: f32,
    pub fixed_page: bool,
}

impl Cx {
    pub fn new(vw: i32, vh: i32) -> Cx {
        Cx { vw, vh, floats: vec![Floats::default()], aspect: 0.5, fixed_page: false }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Pos {
    pub ox: i32,
    pub oy: i32,
}

pub fn collapse(a: i32, b: i32) -> i32 {
    if a >= 0 && b >= 0 {
        a.max(b)
    } else if a < 0 && b < 0 {
        a.min(b)
    } else {
        a + b
    }
}

pub fn is_bfc(b: &LBox) -> bool {
    b.root
        || b.inline_level
        || b.item
        || b.cell
        || b.caption
        || b.style.float != Float::None
        || matches!(b.style.position, Position::Absolute | Position::Fixed)
        || b.style.overflow_x != Overflow::Visible
        || b.style.overflow_y != Overflow::Visible
        || b.style.display == Display::FlowRoot
        || !matches!(b.kind, Kind::Flow | Kind::Row { .. })
}

pub fn resolve_edges(b: &mut LBox, cb_w: i32) {
    let base = Some(cb_w as f32 * CW);
    for i in 0..4 {
        let horiz = i % 2 == 1;
        let m = b.style.margin[i].px(base).unwrap_or(0.0);
        let p = b.style.padding[i].px(base).unwrap_or(0.0).max(0.0);
        b.m[i] = if horiz { hx(m) } else { vsp(m) };
        b.pd[i] = if horiz { hx(p) } else { vsp(p) };
        // A small inline padding can be the only gap between a label and its caption.
        if horiz && b.inline_level && b.style.display == Display::InlineBlock && p > 0.0 {
            b.pd[i] = b.pd[i].max(1);
        }
        b.bd[i] = if !b.no_border && b.style.border[i].visible() { 1 } else { 0 };
    }
    if b.squeeze {
        for i in [1, 3] {
            b.m[i] = b.m[i].min(1);
            b.pd[i] = if b.cell { 0 } else { b.pd[i].min(1) };
        }
    }
    if b.inline_level && !matches!(b.kind, Kind::Table) {
        b.bd[0] = 0;
        b.bd[2] = 0;
    }
    if matches!(b.kind, Kind::Image(_) | Kind::Control(_)) {
        b.bd = [0; 4];
        b.pd = [0; 4];
    }
}

pub fn hpb(b: &LBox) -> i32 {
    b.pd[1] + b.pd[3] + b.bd[1] + b.bd[3]
}

pub fn vpb(b: &LBox) -> i32 {
    b.pd[0] + b.pd[2] + b.bd[0] + b.bd[2]
}

pub fn spec_w(b: &LBox, cb_w: i32) -> Option<i32> {
    let px = b.style.width.px(Some(cb_w as f32 * CW))?;
    let w = hx(px) + if b.style.border_box { 0 } else { hpb(b) };
    Some(w.max(hpb(b)))
}

pub fn clamp_w(b: &LBox, w: i32, cb_w: i32) -> i32 {
    let base = Some(cb_w as f32 * CW);
    let extra = if b.style.border_box { 0 } else { hpb(b) };
    let mut w = w;
    if let Some(mx) = b.style.max_width.px(base) {
        w = w.min(hx(mx) + extra);
    }
    if let Some(mn) = b.style.min_width.px(base) {
        w = w.max(hx(mn) + extra);
    }
    w
}

fn squash(rows: i32) -> i32 {
    if rows <= 6 {
        rows
    } else {
        6 + (rows - 6) / 3
    }
}

fn spec_h(b: &LBox, cb_h: Option<i32>) -> Option<i32> {
    let px = b.style.height.px(cb_h.map(|h| h as f32 * CH))?;
    let mut rows = vy(px);
    if b.style.overflow_y == Overflow::Visible && !b.root {
        rows = squash(rows);
    }
    let h = rows + if b.style.border_box { b.bd[0] + b.bd[2] } else { vpb(b) };
    Some(h.max(vpb(b)))
}

fn top_chain(b: &LBox, cb_w: i32) -> i32 {
    let base = Some(cb_w as f32 * CW);
    let mt = vsp(b.style.margin[0].px(base).unwrap_or(0.0));
    if is_bfc(b) || !matches!(b.kind, Kind::Flow) {
        return mt;
    }
    if b.style.border[0].visible() || vsp(b.style.padding[0].px(base).unwrap_or(0.0)) > 0 {
        return mt;
    }
    if let Content::Blocks(kids) = &b.content {
        for k in kids {
            if k.style.float != Float::None || k.ph_only {
                continue;
            }
            return collapse(mt, top_chain(k, cb_w));
        }
    }
    mt
}

fn replaced_size(b: &LBox, avail: i32, cb_h: Option<i32>, cx: &Cx) -> (i32, i32) {
    let st = &b.style;
    let base = Some(avail as f32 * CW);
    match &b.kind {
        Kind::Image(img) => {
            let (iw, ih) = (img.w as f32, img.h as f32);
            let aspect = if iw > 0.0 { ih / iw } else { 1.0 };
            let cw_css = st.width.px(base);
            let ch_css = st.height.px(cb_h.map(|h| h as f32 * CH));
            let (mut cols, mut rows): (f32, f32) = match (cw_css, ch_css) {
                (Some(w), Some(h)) => (w / CW, h / (CW / cx.aspect)),
                (Some(w), None) => (w / CW, w / CW * aspect * cx.aspect),
                (None, Some(h)) => {
                    let r = h / (CW / cx.aspect);
                    (r / cx.aspect / aspect.max(0.01), r)
                }
                (None, None) => (iw / CW, ih / (CW / cx.aspect)),
            };
            let mut cap = avail.max(1) as f32;
            if let Some(mw) = st.max_width.px(base) {
                cap = cap.min(mw / CW);
            }
            let limit = crate::pix::MAX_CELLS as f32;
            cap = cap.min(cx.vw as f32).min(limit);
            if cols > cap {
                rows *= cap / cols;
                cols = cap;
            }
            if rows > limit && cols > 0.0 {
                cols = (cols * limit / rows).max(1.0);
                rows = limit;
            }
            let c = cols.round() as i32;
            let r = rows.round() as i32;
            if c <= 0 {
                (0, 0)
            } else {
                (c, r.max(1))
            }
        }
        Kind::Control(c) => match c {
            Ctl::Text { cols, .. } => {
                let w = st.width.px(base).map(hx).unwrap_or(*cols + 2).clamp(4, avail.max(4));
                (w, 1)
            }
            Ctl::Check { .. } => (3, 1),
            Ctl::Select { label } => ((swidth(label) + 5).min(avail.max(6)), 1),
            Ctl::Button { label } => ((swidth(label) + 4).min(avail.max(5)), 1),
            Ctl::Area { cols, rows, .. } => {
                let w = st.width.px(base).map(hx).unwrap_or(*cols + 2).clamp(6, avail.max(6));
                (w, (*rows).clamp(1, 6))
            }
        },
        _ => (0, 0),
    }
}

fn kind_tag(b: &LBox) -> u8 {
    match b.kind {
        Kind::Image(_) | Kind::Control(_) => 0,
        Kind::Flex => 1,
        Kind::Grid => 2,
        Kind::Table => 3,
        _ => match b.content {
            Content::Blocks(_) => 4,
            Content::Inline(_) => 5,
            Content::None => 6,
        },
    }
}

pub fn layout_box(b: &mut LBox, cb_w: i32, cb_h: Option<i32>, forced_w: Option<i32>, pos: Pos, cx: &mut Cx) {
    b.frags.clear();
    b.phs.clear();
    b.rules.clear();
    resolve_edges(b, cb_w);
    b.ct = b.m[0];
    b.cb = b.m[2];
    let tag = kind_tag(b);
    if tag == 3 {
        crate::table::layout_table(b, cb_w, forced_w, cx);
        return;
    }
    let st = b.style.clone();
    let hp = hpb(b);
    let vp = vpb(b);
    let replaced = tag == 0;
    let mut center = 0;
    let mut rep_h = 0;
    let w = match forced_w {
        Some(w) if !replaced => w.max(hp),
        _ => {
            let avail = (cb_w - b.m[1] - b.m[3]).max(0);
            let mut w = if replaced {
                let (rw, rh) = replaced_size(b, forced_w.unwrap_or(avail), cb_h, cx);
                rep_h = rh;
                rw
            } else {
                match spec_w(b, cb_w) {
                    Some(w) => w,
                    None => {
                        if matches!(st.width, Len::Content) {
                            shrink_w(b, avail, cx)
                        } else {
                            avail
                        }
                    }
                }
            };
            if !replaced {
                w = clamp_w(b, w, cb_w);
                if w > avail && avail > 0 && !b.inline_level && b.style.float == Float::None {
                    w = avail;
                }
            }
            if !b.inline_level && !b.item {
                let free = cb_w - w - b.m[1] - b.m[3];
                if free > 0 {
                    let la = st.margin[3].is_auto();
                    let ra = st.margin[1].is_auto();
                    if la && ra {
                        center = free / 2;
                    } else if la {
                        center = free;
                    }
                }
            }
            w.max(hp)
        }
    };
    b.x = b.m[3] + center;
    let cw = (w - hp).max(0);
    // replaced_size already scaled the image's CSS height with its width.
    let sh = if matches!(b.kind, Kind::Image(_)) { None } else { spec_h(b, cb_h) };
    let inner_h = sh.map(|h| (h - vp).max(0));
    let bfc = is_bfc(b);
    let cpos = if bfc {
        cx.floats.push(Floats::default());
        Pos { ox: b.bd[3] + b.pd[3], oy: b.bd[0] + b.pd[0] }
    } else {
        b.ct = top_chain(b, cb_w);
        Pos { ox: pos.ox + b.x + b.bd[3] + b.pd[3], oy: pos.oy + b.bd[0] + b.pd[0] }
    };
    let mut content_h = match tag {
        0 => rep_h,
        1 => crate::flex::layout_flex(b, cw, inner_h, cx),
        2 => crate::grid::layout_grid(b, cw, inner_h, cx),
        4 => layout_blocks(b, cw, inner_h, cpos, cx),
        5 => layout_inline(b, cw, cpos, cx),
        _ => 0,
    };
    if bfc {
        let f = cx.floats.pop().unwrap();
        content_h = content_h.max(f.bottom() - cpos.oy);
    }
    let mut h = content_h + vp;
    let extra = if st.border_box { 0 } else { vp };
    let hb = cb_h.map(|v| v as f32 * CH);
    if let Some(sh) = sh {
        h = if st.overflow_y == Overflow::Hidden && sh < cx.vh { sh } else { h.max(sh) };
    }
    if let Some(mn) = st.min_height.px(hb) {
        let rows = if b.root { vy(mn) } else { squash(vy(mn)) };
        h = h.max(rows + extra);
    }
    if st.overflow_y != Overflow::Visible {
        if let Some(mx) = st.max_height.px(hb) {
            let mxh = vy(mx) + extra;
            if mxh < cx.vh {
                h = h.min(mxh.max(0));
            }
        }
    }
    if content_h == 0
        && tag >= 1
        && !b.root
        && h > vp + 1
        && b.style.background().a == 0
        && !b.style.border.iter().any(|x| x.visible())
        && !has_placeholder(b)
    {
        h = vp + 1;
    }
    b.w = w;
    b.h = h.max(0);
    if matches!(b.kind, Kind::Image(_)) {
        b.h = b.h.min(crate::pix::MAX_CELLS);
    }
}

fn has_placeholder(b: &LBox) -> bool {
    if !b.phs.is_empty() {
        return true;
    }
    match &b.content {
        Content::Blocks(v) => v.iter().any(has_placeholder),
        Content::Inline(items) => items.iter().any(|it| match it {
            Item::Atom(a) => has_placeholder(a),
            Item::Placeholder(_) => true,
            _ => false,
        }),
        Content::None => false,
    }
}

pub fn shrink_w(b: &mut LBox, avail: i32, cx: &mut Cx) -> i32 {
    let (mn, mx) = intrinsic(b, cx);
    mx.min(avail.max(mn))
}

pub fn layout_shrink(b: &mut LBox, cb_w: i32, cb_h: Option<i32>, cx: &mut Cx) {
    resolve_edges(b, cb_w);
    let avail = (cb_w - b.m[1] - b.m[3]).max(0);
    if kind_tag(b) == 0 || kind_tag(b) == 3 || spec_w(b, cb_w).is_some() {
        layout_box(b, cb_w, cb_h, None, Pos::default(), cx);
    } else {
        let w = shrink_w(b, avail, cx);
        resolve_edges(b, cb_w);
        let w = clamp_w(b, w, cb_w);
        layout_box(b, cb_w, cb_h, Some(w), Pos::default(), cx);
    }
}

fn layout_blocks(b: &mut LBox, cw: i32, inner_h: Option<i32>, cpos: Pos, cx: &mut Cx) -> i32 {
    let mut kids = match std::mem::replace(&mut b.content, Content::None) {
        Content::Blocks(v) => v,
        other => {
            b.content = other;
            return 0;
        }
    };
    let offx = b.bd[3] + b.pd[3];
    let offy = b.bd[0] + b.pd[0];
    let top_coll = !is_bfc(b) && b.bd[0] == 0 && b.pd[0] == 0;
    let mut y = 0;
    let mut pending = 0;
    let mut first = true;
    for k in kids.iter_mut() {
        if k.ph_only {
            layout_box(k, cw, None, None, Pos::default(), cx);
            k.x = offx;
            k.y = offy + y + pending.max(0);
            continue;
        }
        if k.style.float != Float::None {
            let left = k.style.float == Float::Left;
            layout_shrink(k, cw, inner_h, cx);
            let mbw = k.w + k.m[1] + k.m[3];
            let mbh = k.h + k.m[0] + k.m[2];
            let fl = cx.floats.last_mut().unwrap();
            let mut start = cpos.oy + y + pending.max(0);
            if k.style.clear != Clear::None {
                start = start.max(fl.clear_y(k.style.clear));
            }
            let (fx, fy) = fl.place(left, mbw, mbh, start, cpos.ox, cpos.ox + cw);
            k.x = fx - cpos.ox + offx + k.m[3];
            k.y = fy - cpos.oy + offy + k.m[0];
            continue;
        }
        if k.style.clear != Clear::None {
            let cy = cx.floats.last().unwrap().clear_y(k.style.clear);
            if cy - cpos.oy > y + pending.max(0) {
                y = cy - cpos.oy;
                pending = 0;
            }
        }
        let ct = top_chain(k, cw);
        let gap = if first && top_coll { 0 } else { collapse(pending, ct) };
        let mut ky = y + gap;
        let (mut l, mut r) = (0, 0);
        if is_bfc(k) {
            let ins = cx.floats.last().unwrap().insets(cpos.oy + ky, cpos.oy + ky + 1, cpos.ox, cpos.ox + cw);
            if ins.0 + ins.1 > 0 {
                let need = intrinsic(k, cx).0.min(cw).max(8.min(cw));
                if cw - ins.0 - ins.1 < need {
                    let cy = cx.floats.last().unwrap().bottom();
                    ky = ky.max(cy - cpos.oy);
                } else {
                    l = ins.0;
                    r = ins.1;
                }
            }
        }
        layout_box(k, cw - l - r, inner_h, None, Pos { ox: cpos.ox + l, oy: cpos.oy + ky }, cx);
        k.x += offx + l;
        k.y = offy + ky;
        if k.h == 0 {
            pending = pending.max(k.ct).max(k.cb);
            continue;
        }
        y = ky + k.h;
        pending = k.cb;
        first = false;
    }
    let bottom_coll = !is_bfc(b)
        && b.bd[2] == 0
        && b.pd[2] == 0
        && inner_h.is_none()
        && b.style.min_height.px(None).is_none_or(|v| v <= 0.0);
    if bottom_coll {
        b.cb = collapse(b.m[2], pending);
    } else {
        y += pending.max(0);
    }
    b.content = Content::Blocks(kids);
    y
}

enum Tok {
    Word { text: String, w: i32, si: usize, nowrap: bool },
    Space { si: usize, nobreak: bool },
    Atom { si: usize, w: i32, min: i32, h: i32 },
    Newline,
    Brk,
    Ph(usize),
}

fn clean(c: char) -> Option<char> {
    let u = c as u32;
    if (0xe000..=0xf8ff).contains(&u)
        || u >= 0xf0000
        || (0x200b..=0x200f).contains(&u)
        || (0x2028..=0x202e).contains(&u)
        || (0x2060..=0x2064).contains(&u)
        || u == 0xfeff
        || u == 0xad
        || (u < 0x20 && c != '\t' && c != '\n')
        || u == 0x7f
    {
        None
    } else {
        Some(c)
    }
}

fn transform(s: String, t: Transform) -> String {
    match t {
        Transform::None => s,
        Transform::Upper => s.to_uppercase(),
        Transform::Lower => s.to_lowercase(),
        Transform::Capitalize => {
            let mut cs = s.chars();
            match cs.next() {
                Some(f) => f.to_uppercase().collect::<String>() + cs.as_str(),
                None => s,
            }
        }
    }
}

fn tokenize(text: &str, st: &Style, si: usize, toks: &mut Vec<Tok>) {
    if st.font_size <= 0.5 {
        return;
    }
    let push_word = |toks: &mut Vec<Tok>, s: String, nowrap: bool| {
        if !s.is_empty() {
            let s = transform(s, st.transform);
            toks.push(Tok::Word { w: swidth(&s), text: s, si, nowrap });
        }
    };
    match st.white_space {
        WhiteSpace::Pre | WhiteSpace::PreWrap => {
            let wrap = st.white_space == WhiteSpace::PreWrap;
            let mut first = true;
            for line in text.split('\n') {
                if !first {
                    toks.push(Tok::Newline);
                }
                first = false;
                let mut s = String::new();
                let mut col = 0;
                for c in line.chars() {
                    if c == '\t' {
                        let n = 8 - (col % 8);
                        for _ in 0..n {
                            s.push(' ');
                        }
                        col += n;
                    } else if let Some(c) = clean(c) {
                        s.push(c);
                        col += cwid(c);
                    }
                }
                if s.is_empty() {
                    continue;
                }
                if wrap {
                    let mut cur = String::new();
                    let mut cur_space = false;
                    for c in s.chars() {
                        let sp = c == ' ';
                        if sp != cur_space && !cur.is_empty() {
                            push_word(toks, std::mem::take(&mut cur), false);
                            if cur_space {
                                toks.push(Tok::Brk);
                            }
                        }
                        cur_space = sp;
                        cur.push(c);
                    }
                    push_word(toks, cur, false);
                } else {
                    push_word(toks, s, false);
                }
            }
        }
        _ => {
            let nobreak = st.white_space == WhiteSpace::Nowrap;
            let keep_nl = st.white_space == WhiteSpace::PreLine;
            let mut cur = String::new();
            for c in text.chars() {
                if c == '\n' && keep_nl {
                    push_word(toks, std::mem::take(&mut cur), nobreak);
                    toks.push(Tok::Newline);
                    continue;
                }
                if matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                    push_word(toks, std::mem::take(&mut cur), nobreak);
                    if !matches!(toks.last(), Some(Tok::Space { .. })) {
                        toks.push(Tok::Space { si, nobreak });
                    }
                    continue;
                }
                let Some(c) = clean(c) else {
                    continue;
                };
                let c = if c == '\u{a0}' { ' ' } else { c };
                if cwid(c) == 2 {
                    push_word(toks, std::mem::take(&mut cur), nobreak);
                    push_word(toks, c.to_string(), nobreak);
                    if !nobreak {
                        toks.push(Tok::Brk);
                    }
                } else {
                    cur.push(c);
                }
            }
            push_word(toks, cur, nobreak);
        }
    }
}

struct LI {
    kind: u8,
    si: usize,
    text: String,
    w: i32,
    h: i32,
}

struct Lines<'a> {
    items: &'a mut Vec<Item>,
    fl: &'a Floats,
    frags: Vec<Frag>,
    phs: Vec<(usize, i32, i32)>,
    cw: i32,
    cpos: Pos,
    offx: i32,
    offy: i32,
    align: Align,
    y: i32,
    line: Vec<LI>,
    line_w: i32,
    brk: Option<usize>,
    soft_brk: Option<usize>,
    pending: Option<(usize, bool)>,
    lx: i32,
    lavail: i32,
}

impl<'a> Lines<'a> {
    fn start_line(&mut self) {
        loop {
            let ay = self.cpos.oy + self.y;
            let (l, r) = self.fl.insets(ay, ay + 1, self.cpos.ox, self.cpos.ox + self.cw);
            let avail = self.cw - l - r;
            if l + r > 0 && avail < 8.min(self.cw) {
                if let Some(nb) = self.fl.next_bottom(ay) {
                    self.y = nb - self.cpos.oy;
                    continue;
                }
            }
            self.lx = l;
            self.lavail = avail;
            break;
        }
    }

    fn finish(&mut self, forced: bool) {
        while matches!(self.line.last(), Some(li) if li.kind == 1) {
            self.line.pop();
        }
        self.pending = None;
        self.brk = None;
        self.soft_brk = None;
        self.line_w = 0;
        if self.line.is_empty() {
            if forced {
                self.y += 1;
                self.start_line();
            }
            return;
        }
        let used: i32 = self.line.iter().map(|l| l.w).sum();
        let lh = self.line.iter().map(|l| l.h).max().unwrap_or(0);
        let free = self.lavail - used;
        let off = if free > 0 {
            match self.align {
                Align::Center => free / 2,
                Align::Right => free,
                Align::Start => 0,
            }
        } else {
            0
        };
        let mut x = self.lx + off;
        for li in self.line.drain(..) {
            match li.kind {
                0 | 1 => {
                    if let Item::Text { style, node, bg, .. } = &self.items[li.si] {
                        self.frags.push(Frag {
                            x: self.offx + x,
                            y: self.offy + self.y + lh - 1,
                            w: li.w,
                            text: li.text,
                            style: style.clone(),
                            node: *node,
                            bg: *bg,
                        });
                    }
                }
                2 => {
                    if let Item::Atom(a) = &mut self.items[li.si] {
                        let total = a.h + a.m[0] + a.m[2];
                        let dy = match a.style.valign {
                            VAlign::Top => 0,
                            VAlign::Middle => (lh - total) / 2,
                            _ => lh - total,
                        };
                        a.x = self.offx + x + a.m[3];
                        a.y = self.offy + self.y + dy + a.m[0];
                    }
                }
                _ => {
                    if let Item::Placeholder(i) = &self.items[li.si] {
                        self.phs.push((*i, self.offx + x, self.offy + self.y));
                    }
                }
            }
            x += li.w;
        }
        self.y += lh;
        self.start_line();
    }

    fn commit_space(&mut self) {
        if let Some((psi, nb)) = self.pending.take() {
            if !self.line.is_empty() {
                if nb {
                    self.soft_brk = Some(self.line.len());
                } else {
                    self.brk = Some(self.line.len());
                }
                self.line.push(LI { kind: 1, si: psi, text: " ".into(), w: 1, h: 1 });
                self.line_w += 1;
            }
        }
    }

    fn word(&mut self, text: String, w: i32, si: usize, nowrap: bool) {
        let sp = if self.pending.is_some() && !self.line.is_empty() { 1 } else { 0 };
        if self.line_w + sp + w > self.lavail && !self.line.is_empty() {
            if sp == 1 {
                self.finish(false);
            } else if let Some(bi) = self.brk.or(self.soft_brk) {
                if bi > 0 && bi <= self.line.len() {
                    let mut tail = self.line.split_off(bi);
                    if matches!(tail.first(), Some(l) if l.kind == 1) {
                        tail.remove(0);
                    }
                    let keep = self.pending;
                    self.finish(false);
                    self.line_w = tail.iter().map(|l| l.w).sum();
                    self.line = tail;
                    self.pending = keep;
                }
            }
        }
        self.commit_space();
        let mut text = text;
        let mut w = w;
        loop {
            let rem = self.lavail - self.line_w;
            if w <= rem || nowrap || (self.line.is_empty() && w <= self.lavail.max(1)) {
                self.line.push(LI { kind: 0, si, text, w, h: 1 });
                self.line_w += w;
                break;
            }
            if rem <= 0 {
                if self.line.is_empty() {
                    self.line.push(LI { kind: 0, si, text, w, h: 1 });
                    self.line_w += w;
                    self.finish(false);
                    break;
                }
                self.finish(false);
                continue;
            }
            let mut acc = 0;
            let mut cut = 0;
            for (i, c) in text.char_indices() {
                let cwd = cwid(c);
                if acc + cwd > rem {
                    break;
                }
                acc += cwd;
                cut = i + c.len_utf8();
            }
            if cut == 0 {
                if !self.line.is_empty() {
                    self.finish(false);
                    continue;
                }
                let c = text.chars().next().unwrap();
                cut = c.len_utf8();
                acc = cwid(c);
            }
            let rest = text.split_off(cut);
            self.line.push(LI { kind: 0, si, text, w: acc, h: 1 });
            self.line_w += acc;
            w -= acc;
            text = rest;
            if text.is_empty() {
                break;
            }
            self.finish(false);
        }
    }

    fn atom(&mut self, si: usize, w: i32, h: i32) {
        let sp = if self.pending.is_some() && !self.line.is_empty() { 1 } else { 0 };
        if self.line_w + sp + w > self.lavail && !self.line.is_empty() {
            self.finish(false);
        }
        self.commit_space();
        self.line.push(LI { kind: 2, si, text: String::new(), w, h });
        self.line_w += w;
        self.brk = Some(self.line.len());
    }
}

fn build_toks(items: &mut [Item], cx: &mut Cx, measure: bool, cw: i32) -> Vec<Tok> {
    let mut toks = Vec::new();
    for (i, it) in items.iter_mut().enumerate() {
        match it {
            Item::Text { text, style, .. } => {
                if text.is_ascii() {
                    tokenize(text, style, i, &mut toks);
                } else {
                    let norm: String = text.nfc().collect();
                    tokenize(&norm, style, i, &mut toks);
                }
            }
            Item::Atom(a) => {
                if measure {
                    let (mn, mx) = intrinsic(a, cx);
                    let mh = (a.m[1] + a.m[3]).max(0);
                    toks.push(Tok::Atom { si: i, w: mx + mh, min: mn + mh, h: 0 });
                } else {
                    layout_shrink(a, cw, None, cx);
                    toks.push(Tok::Atom {
                        si: i,
                        w: a.w + a.m[1] + a.m[3],
                        min: 0,
                        h: a.h + a.m[0] + a.m[2],
                    });
                }
            }
            Item::Break => toks.push(Tok::Newline),
            Item::Brk => toks.push(Tok::Brk),
            Item::Placeholder(_) => toks.push(Tok::Ph(i)),
        }
    }
    toks
}

fn layout_inline(b: &mut LBox, cw: i32, cpos: Pos, cx: &mut Cx) -> i32 {
    let mut items = match std::mem::replace(&mut b.content, Content::None) {
        Content::Inline(v) => v,
        other => {
            b.content = other;
            return 0;
        }
    };
    let toks = build_toks(&mut items, cx, false, cw);
    let mut lines = Lines {
        items: &mut items,
        fl: cx.floats.last().unwrap(),
        frags: Vec::new(),
        phs: Vec::new(),
        cw,
        cpos,
        offx: b.bd[3] + b.pd[3],
        offy: b.bd[0] + b.pd[0],
        align: b.style.text_align,
        y: 0,
        line: Vec::new(),
        line_w: 0,
        brk: None,
        soft_brk: None,
        pending: None,
        lx: 0,
        lavail: cw,
    };
    lines.start_line();
    for t in toks {
        match t {
            Tok::Word { text, w, si, nowrap } => lines.word(text, w, si, nowrap && !(b.cell && b.squeeze)),
            Tok::Space { si, nobreak } => {
                if !lines.line.is_empty() && lines.pending.is_none() {
                    lines.pending = Some((si, nobreak));
                }
            }
            Tok::Atom { si, w, h, .. } => lines.atom(si, w, h),
            Tok::Newline => lines.finish(true),
            Tok::Brk => lines.brk = Some(lines.line.len()),
            Tok::Ph(si) => lines.line.push(LI { kind: 3, si, text: String::new(), w: 0, h: 0 }),
        }
    }
    lines.finish(false);
    let h = lines.y;
    b.frags = std::mem::take(&mut lines.frags);
    b.phs = std::mem::take(&mut lines.phs);
    b.content = Content::Inline(items);
    h
}

fn inline_intrinsic(items: &mut [Item], cx: &mut Cx) -> (i32, i32) {
    let toks = build_toks(items, cx, true, 0);
    let (mut mn, mut mx, mut line, mut word) = (0, 0, 0, 0);
    let mut pend = false;
    let mut glued = false;
    let flush = |mn: &mut i32, word: &mut i32, glued: &mut bool| {
        *mn = (*mn).max(if *glued { *word } else { (*word).min(WORD_CAP) });
        *word = 0;
        *glued = false;
    };
    for t in &toks {
        match t {
            Tok::Word { w, nowrap, .. } => {
                if pend {
                    line += 1;
                    pend = false;
                }
                line += w;
                word += w;
                if *nowrap && *w > WORD_CAP {
                    glued = true;
                }
            }
            Tok::Space { nobreak, .. } => {
                if line > 0 {
                    pend = true;
                }
                if *nobreak {
                    if word > 0 {
                        word += 1;
                        glued = true;
                    }
                } else {
                    flush(&mut mn, &mut word, &mut glued);
                }
            }
            Tok::Atom { w, min, .. } => {
                flush(&mut mn, &mut word, &mut glued);
                mn = mn.max(*min);
                if pend {
                    line += 1;
                    pend = false;
                }
                line += w;
            }
            Tok::Newline => {
                flush(&mut mn, &mut word, &mut glued);
                mx = mx.max(line);
                line = 0;
                pend = false;
            }
            Tok::Brk => flush(&mut mn, &mut word, &mut glued),
            Tok::Ph(_) => {}
        }
    }
    flush(&mut mn, &mut word, &mut glued);
    mx = mx.max(line);
    (mn, mx)
}

pub fn intrinsic(b: &mut LBox, cx: &mut Cx) -> (i32, i32) {
    if let Some(v) = b.iw {
        return v;
    }
    resolve_edges(b, 0);
    let st = b.style.clone();
    let tag = kind_tag(b);
    let extra = |b: &LBox| if st.border_box { 0 } else { hpb(b) };
    let fixed = if matches!(tag, 0 | 3) { None } else { st.width.px(None) };
    let mut r = if let Some(px) = fixed {
        let w = (hx(px) + extra(b)).max(hpb(b));
        (w, w)
    } else {
        match tag {
            0 => {
                let (w, _) = replaced_size(b, cx.vw, None, cx);
                if matches!(b.kind, Kind::Image(_)) {
                    (w.min(4), w)
                } else if matches!(st.width, Len::Pct(_)) {
                    (4.min(w), w)
                } else {
                    (w, w)
                }
            }
            3 => crate::table::table_intrinsic(b, cx),
            _ => {
                let (mn, mx) = match tag {
                    1 => crate::flex::flex_intrinsic(b, cx),
                    2 => crate::grid::grid_intrinsic(b, cx),
                    4 => {
                        let mut kids = match std::mem::replace(&mut b.content, Content::None) {
                            Content::Blocks(v) => v,
                            _ => Vec::new(),
                        };
                        let (mut mn, mut mx) = (0, 0);
                        for k in kids.iter_mut() {
                            if k.ph_only {
                                continue;
                            }
                            let (a, c) = intrinsic(k, cx);
                            let mh = (k.m[1] + k.m[3]).max(0);
                            mn = mn.max(a + mh);
                            mx = mx.max(c + mh);
                        }
                        b.content = Content::Blocks(kids);
                        (mn, mx)
                    }
                    5 => {
                        let mut items = match std::mem::replace(&mut b.content, Content::None) {
                            Content::Inline(v) => v,
                            _ => Vec::new(),
                        };
                        let r = inline_intrinsic(&mut items, cx);
                        b.content = Content::Inline(items);
                        r
                    }
                    _ => (0, 0),
                };
                (mn + hpb(b), mx + hpb(b))
            }
        }
    };
    if let Some(v) = st.min_width.px(None) {
        let v = hx(v) + extra(b);
        r.0 = r.0.max(v);
        r.1 = r.1.max(v);
    }
    if let Some(v) = st.max_width.px(None) {
        let v = (hx(v) + extra(b)).max(0);
        r.0 = r.0.min(v);
        r.1 = r.1.min(v);
    }
    b.iw = Some(r);
    r
}

pub struct Placed {
    pub b: LBox,
    pub x: i32,
    pub y: i32,
    pub fixed: bool,
}

#[derive(Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

pub fn rel_offset(b: &LBox) -> (i32, i32) {
    let s = &b.style;
    let tx = s.translate[0].px(Some(b.w as f32 * CW)).map(hx).unwrap_or(0);
    let ty = s.translate[1].px(Some(b.h as f32 * CH)).map(vy).unwrap_or(0);
    if s.position != Position::Relative {
        return (tx, ty);
    }
    let dx = s.inset[3].px(None).map(hx).or_else(|| s.inset[1].px(None).map(|v| -hx(v))).unwrap_or(0);
    let dy = s.inset[0].px(None).map(vy).or_else(|| s.inset[2].px(None).map(|v| -vy(v))).unwrap_or(0);
    (dx + tx, dy + ty)
}

type Queue = Vec<(usize, i32, i32, Rect, bool)>;

fn collect(b: &LBox, ax: i32, ay: i32, cb: Rect, fixed: bool, out: &mut Queue) {
    let cb = if b.style.position != Position::Static {
        Rect { x: ax + b.bd[3], y: ay + b.bd[0], w: b.w - b.bd[1] - b.bd[3], h: b.h - b.bd[0] - b.bd[2] }
    } else {
        cb
    };
    for &(i, x, y) in &b.phs {
        out.push((i, ax + x, ay + y, cb, fixed));
    }
    match &b.content {
        Content::Blocks(v) => {
            for k in v {
                let (dx, dy) = rel_offset(k);
                collect(k, ax + k.x + dx, ay + k.y + dy, cb, fixed, out);
            }
        }
        Content::Inline(items) => {
            for it in items {
                if let Item::Atom(a) = it {
                    let (dx, dy) = rel_offset(a);
                    collect(a, ax + a.x + dx, ay + a.y + dy, cb, fixed, out);
                }
            }
        }
        Content::None => {}
    }
}

pub fn layout_oof(root: &LBox, oof: &mut [Option<LBox>], cx: &mut Cx) -> Vec<Placed> {
    let mut queue: Queue = Vec::new();
    let init = Rect { x: 0, y: 0, w: cx.vw, h: cx.vh };
    collect(root, root.x, root.y, init, false, &mut queue);
    let mut out = Vec::new();
    let mut qi = 0;
    while qi < queue.len() {
        let (idx, sx, sy, cb, in_fixed) = queue[qi];
        qi += 1;
        let Some(mut b) = oof[idx].take() else {
            continue;
        };
        let fixed = b.style.position == Position::Fixed;
        let cb = if fixed && cx.fixed_page {
            Rect { h: root.h.max(cx.vh), ..init }
        } else if fixed {
            init
        } else {
            cb
        };
        let st = b.style.clone();
        let bw = Some(cb.w as f32 * CW);
        let bh = Some(cb.h as f32 * CH);
        let l = st.inset[3].px(bw).map(hx);
        let r = st.inset[1].px(bw).map(hx);
        let t = st.inset[0].px(bh).map(vy);
        let bo = st.inset[2].px(bh).map(vy);
        resolve_edges(&mut b, cb.w);
        let tag = kind_tag(&b);
        if tag == 0 || tag == 3 || spec_w(&b, cb.w).is_some() {
            layout_box(&mut b, cb.w, Some(cb.h), None, Pos::default(), cx);
        } else if let (Some(l), Some(r)) = (l, r) {
            let w = (cb.w - l - r - b.m[1] - b.m[3]).max(0);
            let w = clamp_w(&b, w, cb.w);
            layout_box(&mut b, cb.w, Some(cb.h), Some(w), Pos::default(), cx);
        } else {
            let avail = (cb.w - l.unwrap_or(0) - r.unwrap_or(0) - b.m[1] - b.m[3]).max(1);
            let w = shrink_w(&mut b, avail, cx);
            resolve_edges(&mut b, cb.w);
            let w = clamp_w(&b, w, cb.w);
            layout_box(&mut b, cb.w, Some(cb.h), Some(w), Pos::default(), cx);
        }
        if let (Some(t), Some(bo)) = (t, bo) {
            if st.height.is_auto() && !matches!(b.kind, Kind::Image(_)) {
                b.h = b.h.max(cb.h - t - bo - b.m[0] - b.m[2]);
            }
        }
        let la = st.margin[3].is_auto();
        let ra = st.margin[1].is_auto();
        let x = match (l, r) {
            (Some(l), Some(r)) if la && ra => cb.x + l + (cb.w - l - r - b.w) / 2,
            (Some(l), _) => cb.x + l + b.m[3],
            (None, Some(r)) => cb.x + cb.w - r - b.w - b.m[1],
            (None, None) => sx + b.m[3],
        };
        let y = match (t, bo) {
            (Some(t), _) => cb.y + t + b.m[0],
            (None, Some(bo)) => cb.y + cb.h - bo - b.h - b.m[2],
            (None, None) => sy + b.m[0],
        };
        let (tx, ty) = rel_offset(&b);
        collect(&b, x + tx, y + ty, cb, fixed || in_fixed, &mut queue);
        out.push(Placed { b, x, y, fixed: fixed || in_fixed });
    }
    out
}

pub fn layout_root(root: &mut LBox, cx: &mut Cx) {
    layout_box(root, cx.vw, Some(cx.vh), None, Pos::default(), cx);
    root.y = root.m[0];
}
