use crate::selector::{parse_selector_list, Selector};
use crate::values::{parse_len, split_top, Viewport};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Decl {
    pub name: String,
    pub value: String,
    pub important: bool,
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub selectors: Vec<Selector>,
    pub decls: Arc<Vec<Decl>>,
    pub conds: Option<Arc<Vec<String>>>,
}

#[derive(Default)]
pub struct Sheet {
    pub rules: Vec<Rule>,
    pub imports: Vec<(String, String)>,
}

struct Scan<'a> {
    src: &'a str,
    b: &'a [u8],
    i: usize,
}

impl<'a> Scan<'a> {
    fn new(src: &'a str) -> Scan<'a> {
        Scan { src, b: src.as_bytes(), i: 0 }
    }

    fn at(&self, pat: &[u8]) -> bool {
        self.b[self.i..].starts_with(pat)
    }

    fn skip_comment(&mut self) {
        self.i += 2;
        while self.i < self.b.len() {
            if self.at(b"*/") {
                self.i += 2;
                return;
            }
            self.i += 1;
        }
    }

    fn skip_ws(&mut self) {
        loop {
            while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            if self.i < self.b.len() && self.at(b"/*") {
                self.skip_comment();
            } else {
                break;
            }
        }
    }

    fn skip_string(&mut self, q: u8) {
        self.i += 1;
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c == b'\\' {
                self.i += 2;
                continue;
            }
            self.i += 1;
            if c == q || c == b'\n' {
                return;
            }
        }
    }

    fn until(&mut self) -> Option<u8> {
        let mut depth = 0i32;
        while self.i < self.b.len() {
            let c = self.b[self.i];
            match c {
                b'"' | b'\'' => {
                    self.skip_string(c);
                    continue;
                }
                b'/' if self.at(b"/*") => {
                    self.skip_comment();
                    continue;
                }
                b'\\' => {
                    self.i += 2;
                    continue;
                }
                b'(' => {
                    let is_url = self.i >= 3 && self.b[self.i - 3..self.i].eq_ignore_ascii_case(b"url");
                    if is_url {
                        let mut j = self.i + 1;
                        while j < self.b.len() && self.b[j].is_ascii_whitespace() {
                            j += 1;
                        }
                        if j < self.b.len() && self.b[j] != b'"' && self.b[j] != b'\'' {
                            while j < self.b.len() && self.b[j] != b')' {
                                j += 1;
                            }
                            self.i = (j + 1).min(self.b.len());
                            continue;
                        }
                    }
                    depth += 1;
                }
                b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                b'{' | b'}' | b';' if depth <= 0 => return Some(c),
                _ => {}
            }
            self.i += 1;
        }
        None
    }

    fn block(&mut self) -> &'a str {
        self.i += 1;
        let start = self.i;
        let mut depth = 1;
        while self.i < self.b.len() {
            let c = self.b[self.i];
            match c {
                b'"' | b'\'' => {
                    self.skip_string(c);
                    continue;
                }
                b'/' if self.at(b"/*") => {
                    self.skip_comment();
                    continue;
                }
                b'\\' => {
                    self.i += 2;
                    continue;
                }
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        let inner = &self.src[start..self.i];
                        self.i += 1;
                        return inner;
                    }
                }
                _ => {}
            }
            self.i += 1;
        }
        let end = self.b.len().min(self.src.len());
        if start >= end {
            ""
        } else {
            &self.src[start..end]
        }
    }
}

fn push_cond(conds: &Option<Arc<Vec<String>>>, q: &str) -> Option<Arc<Vec<String>>> {
    let mut v = conds.as_ref().map(|c| (**c).clone()).unwrap_or_default();
    v.push(q.trim().to_string());
    Some(Arc::new(v))
}

fn strip_comments(s: &str) -> String {
    if !s.contains("/*") {
        return s.to_string();
    }
    let mut out = String::new();
    let mut rest = s;
    while let Some(p) = rest.find("/*") {
        out.push_str(&rest[..p]);
        match rest[p + 2..].find("*/") {
            Some(e) => rest = &rest[p + 2 + e + 2..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

fn decl(text: &str) -> Option<Decl> {
    let p = text.find(':')?;
    let name = text[..p].trim();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    let mut value = strip_comments(text[p + 1..].trim());
    let mut important = false;
    if let Some(bang) = value.rfind('!') {
        if value[bang + 1..].trim().eq_ignore_ascii_case("important") {
            important = true;
            value.truncate(bang);
        }
    }
    let value = value.trim().to_string();
    let name = if name.starts_with("--") { name.to_string() } else { name.to_ascii_lowercase() };
    if value.is_empty() && !name.starts_with("--") {
        return None;
    }
    Some(Decl { name, value, important })
}

fn parse_block(body: &str) -> (Vec<Decl>, Vec<(String, String)>) {
    let mut decls = Vec::new();
    let mut nested = Vec::new();
    let mut s = Scan::new(body);
    loop {
        s.skip_ws();
        while s.i < s.b.len() && s.b[s.i] == b';' {
            s.i += 1;
            s.skip_ws();
        }
        if s.i >= s.b.len() {
            break;
        }
        let start = s.i;
        let term = s.until();
        let end = s.i.min(body.len());
        let text = if body.is_char_boundary(start) && body.is_char_boundary(end) && start <= end {
            &body[start..end]
        } else {
            ""
        };
        match term {
            Some(b'{') => {
                let inner = s.block();
                nested.push((text.trim().to_string(), inner.to_string()));
            }
            Some(b'}') => s.i += 1,
            _ => {
                if term.is_some() {
                    s.i += 1;
                }
                if let Some(d) = decl(text) {
                    decls.push(d);
                }
            }
        }
    }
    (decls, nested)
}

pub fn parse_decls(text: &str) -> Vec<Decl> {
    parse_block(text).0
}

fn rule(prelude: &str, body: &str, conds: &Option<Arc<Vec<String>>>, out: &mut Sheet, depth: u32) {
    if depth > 8 {
        return;
    }
    let (decls, nested) = parse_block(body);
    let sels = parse_selector_list(prelude);
    if !sels.is_empty() && !decls.is_empty() {
        out.rules.push(Rule { selectors: sels, decls: Arc::new(decls), conds: conds.clone() });
    }
    for (np, nb) in nested {
        if let Some(at) = np.strip_prefix('@') {
            let low = at.to_ascii_lowercase();
            if let Some(q) = low.strip_prefix("media") {
                let c = push_cond(conds, q);
                rule(prelude, &nb, &c, out, depth + 1);
            } else if low.starts_with("supports") || low.starts_with("layer") {
                rule(prelude, &nb, conds, out, depth + 1);
            }
            continue;
        }
        let parent = format!(":is({})", prelude);
        let sel = split_top(&np, ',')
            .iter()
            .map(|p| {
                let p = p.trim();
                if p.contains('&') {
                    p.replace('&', &parent)
                } else {
                    format!("{} {}", parent, p)
                }
            })
            .collect::<Vec<_>>()
            .join(",");
        rule(&sel, &nb, conds, out, depth + 1);
    }
}

fn import(rest: &str, out: &mut Sheet) {
    let rest = rest.trim();
    let (url, media) = if rest.as_bytes().get(..4).is_some_and(|s| s.eq_ignore_ascii_case(b"url(")) {
        match rest.find(')') {
            Some(e) => (rest[4..e].trim().trim_matches(|c| c == '"' || c == '\''), &rest[e + 1..]),
            None => return,
        }
    } else if rest.starts_with('"') || rest.starts_with('\'') {
        let q = rest.chars().next().unwrap();
        match rest[1..].find(q) {
            Some(e) => (&rest[1..1 + e], &rest[e + 2..]),
            None => return,
        }
    } else {
        return;
    };
    // Like @layer blocks, flatten imported layers in source order. Only
    // the trailing media query should control whether the sheet applies.
    let mut media = media.trim();
    if media.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("layer")) {
        let tail = &media[5..];
        if let Some(name) = tail.strip_prefix('(') {
            let Some((_, rest)) = name.split_once(')') else { return };
            media = rest.trim_start();
        } else if tail.is_empty() || tail.starts_with(char::is_whitespace) {
            media = tail.trim_start();
        }
    }
    if !url.is_empty() {
        out.imports.push((url.to_string(), media.to_string()));
    }
}

fn parse_into(src: &str, conds: &Option<Arc<Vec<String>>>, out: &mut Sheet, depth: u32) {
    if depth > 8 {
        return;
    }
    let mut s = Scan::new(src);
    loop {
        s.skip_ws();
        if s.i >= s.b.len() {
            break;
        }
        if s.at(b"<!--") {
            s.i += 4;
            continue;
        }
        if s.at(b"-->") {
            s.i += 3;
            continue;
        }
        if s.b[s.i] == b'}' {
            s.i += 1;
            continue;
        }
        let start = s.i;
        let term = s.until();
        let end = s.i.min(src.len());
        let prelude = if src.is_char_boundary(start) && src.is_char_boundary(end) && start <= end {
            src[start..end].trim()
        } else {
            ""
        };
        match term {
            None => break,
            Some(b';') => {
                s.i += 1;
                if prelude.len() > 7 && prelude[..7].eq_ignore_ascii_case("@import") {
                    import(&prelude[7..], out);
                }
                continue;
            }
            Some(b'}') => {
                s.i += 1;
                continue;
            }
            Some(_) => {}
        }
        let body = s.block();
        if let Some(at) = prelude.strip_prefix('@') {
            let name_end = at.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(at.len());
            let name = at[..name_end].to_ascii_lowercase();
            let rest = &at[name_end..];
            match name.as_str() {
                "media" => {
                    let c = push_cond(conds, rest);
                    parse_into(body, &c, out, depth + 1);
                }
                "supports" => {
                    if !rest.trim_start().to_ascii_lowercase().starts_with("not") {
                        parse_into(body, conds, out, depth + 1);
                    }
                }
                "layer" => parse_into(body, conds, out, depth + 1),
                _ => {}
            }
        } else {
            rule(prelude, body, conds, out, depth);
        }
    }
}

pub fn parse_sheet(src: &str, media: &str) -> Sheet {
    let mut out = Sheet::default();
    let conds = if media.trim().is_empty() { None } else { push_cond(&None, media) };
    parse_into(src, &conds, &mut out, 0);
    out
}

fn px(val: &str, vp: &Viewport) -> Option<f32> {
    parse_len(val, vp)?.px(None)
}

fn cmp(a: f32, op: &str, b: f32) -> bool {
    match op {
        "<" => a < b,
        "<=" => a <= b,
        ">" => a > b,
        ">=" => a >= b,
        "=" => (a - b).abs() < 0.5,
        _ => false,
    }
}

fn top_level(inner: &str) -> (Option<usize>, Vec<String>, Vec<String>) {
    let mut depth = 0;
    let mut colon = None;
    let mut parts = Vec::new();
    let mut ops = Vec::new();
    let mut cur = String::new();
    let cs: Vec<char> = inner.chars().collect();
    let mut i = 0;
    let mut byte = 0;
    while i < cs.len() {
        let c = cs[i];
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ':' if depth == 0 && colon.is_none() => colon = Some(byte),
            '<' | '>' | '=' if depth == 0 => {
                let mut op = c.to_string();
                if i + 1 < cs.len() && cs[i + 1] == '=' {
                    op.push('=');
                    i += 1;
                    byte += 1;
                }
                parts.push(std::mem::take(&mut cur).trim().to_string());
                ops.push(op);
                i += 1;
                byte += c.len_utf8();
                continue;
            }
            _ => {}
        }
        cur.push(c);
        byte += c.len_utf8();
        i += 1;
    }
    parts.push(cur.trim().to_string());
    (colon, parts, ops)
}

fn feature(inner: &str, vp: &Viewport) -> bool {
    let inner = inner.trim();
    let (colon, parts, ops) = top_level(inner);
    if colon.is_none() && !ops.is_empty() {
        let Some(pos) = parts.iter().position(|t| t == "width" || t == "height") else {
            return false;
        };
        let dim = if parts[pos] == "width" { vp.w } else { vp.h };
        let mut ok = true;
        if pos >= 1 {
            ok &= px(&parts[pos - 1], vp).is_some_and(|v| cmp(v, &ops[pos - 1], dim));
        }
        if pos + 1 < parts.len() {
            ok &= px(&parts[pos + 1], vp).is_some_and(|v| cmp(dim, &ops[pos], v));
        }
        return ok;
    }
    if colon.is_none() && inner.contains('(') {
        return media_one(inner, vp);
    }
    if let Some((name, val)) = inner.split_once(':') {
        let name = name.trim();
        let val = val.trim();
        return match name {
            "min-width" | "min-device-width" => px(val, vp).is_some_and(|v| vp.w >= v),
            "max-width" | "max-device-width" => px(val, vp).is_some_and(|v| vp.w <= v),
            "width" | "device-width" => px(val, vp).is_some_and(|v| (vp.w - v).abs() < 0.5),
            "min-height" | "min-device-height" => px(val, vp).is_some_and(|v| vp.h >= v),
            "max-height" | "max-device-height" => px(val, vp).is_some_and(|v| vp.h <= v),
            "orientation" => (val == "landscape") == (vp.w >= vp.h),
            "prefers-color-scheme" => (val == "dark") == vp.dark,
            "prefers-reduced-motion" => val == "reduce",
            "hover" | "any-hover" => val == "none",
            "pointer" | "any-pointer" => val == "fine",
            "scripting" => val == "none",
            "display-mode" => val == "browser",
            "prefers-contrast" => val == "no-preference",
            "forced-colors" => val == "none",
            "-webkit-max-device-pixel-ratio" | "max-resolution" => true,
            _ => false,
        };
    }
    matches!(inner, "color" | "width" | "height")
}

fn media_one(q: &str, vp: &Viewport) -> bool {
    let l = q.to_ascii_lowercase();
    let b = l.as_bytes();
    let mut negate = false;
    let mut result = true;
    let mut first = true;
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b[i] == b'(' {
            let mut depth = 0;
            let mut j = i;
            while j < b.len() {
                if b[j] == b'(' {
                    depth += 1;
                } else if b[j] == b')' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                j += 1;
            }
            let end = j.min(b.len());
            result &= feature(&l[i + 1..end], vp);
            i = end + 1;
            first = false;
            continue;
        }
        let st = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'(' {
            i += 1;
        }
        match &l[st..i] {
            "not" if first => negate = true,
            "only" | "and" | "all" | "screen" | "or" => first = false,
            _ => {
                result = false;
                first = false;
            }
        }
    }
    result != negate
}

pub fn media_matches(q: &str, vp: &Viewport) -> bool {
    let q = q.trim();
    if q.is_empty() {
        return true;
    }
    split_top(q, ',').iter().any(|part| media_one(part.trim(), vp))
}
