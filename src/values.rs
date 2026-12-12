use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Color = Color { r: 0, g: 0, b: 0, a: 0 };

    pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color { r, g, b, a: 255 }
    }

    pub fn over(self, under: Color) -> Color {
        if self.a == 255 {
            return self;
        }
        if self.a == 0 {
            return under;
        }
        let a = self.a as f32 / 255.0;
        let ua = under.a as f32 / 255.0;
        let oa = a + ua * (1.0 - a);
        if oa <= 0.0 {
            return Color::TRANSPARENT;
        }
        let mix = |s: u8, u: u8| {
            ((s as f32 * a + u as f32 * ua * (1.0 - a)) / oa).round().clamp(0.0, 255.0) as u8
        };
        Color {
            r: mix(self.r, under.r),
            g: mix(self.g, under.g),
            b: mix(self.b, under.b),
            a: (oa * 255.0).round().clamp(0.0, 255.0) as u8,
        }
    }

    pub fn lum(self) -> f32 {
        (0.2126 * self.r as f32 + 0.7152 * self.g as f32 + 0.0722 * self.b as f32) / 255.0
    }

    pub fn fade(self, opacity: f32) -> Color {
        if opacity >= 0.999 {
            return self;
        }
        Color { a: (self.a as f32 * opacity.clamp(0.0, 1.0)).round() as u8, ..self }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    pub w: f32,
    pub h: f32,
    pub dark: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Expr {
    Px(f32),
    Pct(f32),
    Add(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, f32),
    Min(Vec<Expr>),
    Max(Vec<Expr>),
}

impl Expr {
    pub fn eval(&self, base: Option<f32>) -> Option<f32> {
        match self {
            Expr::Px(v) => Some(*v),
            Expr::Pct(p) => base.map(|b| b * p / 100.0),
            Expr::Add(a, b) => Some(a.eval(base)? + b.eval(base)?),
            Expr::Mul(a, k) => Some(a.eval(base)? * k),
            Expr::Min(v) => {
                let mut r: Option<f32> = None;
                for e in v {
                    let x = e.eval(base)?;
                    r = Some(r.map_or(x, |y| y.min(x)));
                }
                r
            }
            Expr::Max(v) => {
                let mut r: Option<f32> = None;
                for e in v {
                    let x = e.eval(base)?;
                    r = Some(r.map_or(x, |y| y.max(x)));
                }
                r
            }
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Len {
    Auto,
    Content,
    Px(f32),
    Pct(f32),
    Expr(Rc<Expr>),
}

impl Len {
    pub fn px(&self, base: Option<f32>) -> Option<f32> {
        match self {
            Len::Auto | Len::Content => None,
            Len::Px(v) => Some(*v),
            Len::Pct(p) => base.map(|b| b * p / 100.0),
            Len::Expr(e) => e.eval(base),
        }
    }

    pub fn is_auto(&self) -> bool {
        matches!(self, Len::Auto)
    }
}

pub fn split_top(s: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut start = 0;
    let mut prev = '\0';
    for (i, c) in s.char_indices() {
        if let Some(q) = quote {
            if c == q && prev != '\\' {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c == '(' || c == '[' {
            depth += 1;
        } else if c == ')' || c == ']' {
            depth -= 1;
        } else if c == sep && depth <= 0 {
            out.push(&s[start..i]);
            start = i + c.len_utf8();
        }
        prev = c;
    }
    out.push(&s[start..]);
    out
}

pub fn split_ws(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut start: Option<usize> = None;
    let mut prev = '\0';
    for (i, c) in s.char_indices() {
        if let Some(q) = quote {
            if c == q && prev != '\\' {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
            if start.is_none() {
                start = Some(i);
            }
        } else if c == '(' || c == '[' {
            depth += 1;
            if start.is_none() {
                start = Some(i);
            }
        } else if c == ')' || c == ']' {
            depth -= 1;
        } else if c.is_whitespace() && depth <= 0 {
            if let Some(st) = start.take() {
                out.push(&s[st..i]);
            }
        } else if start.is_none() {
            start = Some(i);
        }
        prev = c;
    }
    if let Some(st) = start {
        out.push(&s[st..]);
    }
    out
}

pub fn split_num(s: &str) -> Option<(f32, &str)> {
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let ds = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i == ds || (i == ds + 1 && b[ds] == b'.') {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if j < b.len() && b[j].is_ascii_digit() {
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    let n: f32 = s[..i].parse().ok()?;
    Some((n, &s[i..]))
}

fn unit_expr(n: f32, unit: &str, vp: &Viewport) -> Option<Expr> {
    let px = match unit {
        "px" => n,
        "em" | "rem" | "lh" | "rlh" => n * 16.0,
        "ex" | "ch" | "ic" => n * 8.0,
        "vw" | "dvw" | "svw" | "lvw" | "vi" => n * vp.w / 100.0,
        "vh" | "dvh" | "svh" | "lvh" | "vb" => n * vp.h / 100.0,
        "vmin" | "dvmin" | "svmin" | "lvmin" => n * vp.w.min(vp.h) / 100.0,
        "vmax" | "dvmax" | "svmax" | "lvmax" => n * vp.w.max(vp.h) / 100.0,
        "pt" => n * 96.0 / 72.0,
        "pc" => n * 16.0,
        "in" => n * 96.0,
        "cm" => n * 96.0 / 2.54,
        "mm" => n * 96.0 / 25.4,
        "q" => n * 96.0 / 101.6,
        "%" => return Some(Expr::Pct(n)),
        _ => return None,
    };
    Some(Expr::Px(px))
}

fn to_len(e: Expr) -> Len {
    match e {
        Expr::Px(v) => Len::Px(v),
        Expr::Pct(p) => Len::Pct(p),
        other => match other.eval(None) {
            Some(v) => Len::Px(v),
            None => Len::Expr(Rc::new(other)),
        },
    }
}

pub fn parse_len(s: &str, vp: &Viewport) -> Option<Len> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let l = s.to_ascii_lowercase();
    match l.as_str() {
        "auto" => return Some(Len::Auto),
        "0" => return Some(Len::Px(0.0)),
        "fit-content" | "max-content" | "min-content" | "-webkit-fit-content"
        | "-moz-fit-content" | "-webkit-max-content" | "-moz-max-content" | "intrinsic" => {
            return Some(Len::Content)
        }
        _ => {}
    }
    if l.contains('(') {
        let cs: Vec<char> = l.chars().collect();
        let mut i = 0;
        let v = calc_sum(&cs, &mut i, vp)?;
        while i < cs.len() && cs[i].is_whitespace() {
            i += 1;
        }
        if i != cs.len() {
            return None;
        }
        return match v {
            V::Len(e) => Some(to_len(e)),
            V::Num(n) if n == 0.0 => Some(Len::Px(0.0)),
            _ => None,
        };
    }
    let (n, unit) = split_num(&l)?;
    if unit.is_empty() {
        return if n == 0.0 { Some(Len::Px(0.0)) } else { None };
    }
    unit_expr(n, unit, vp).map(to_len)
}

enum V {
    Num(f32),
    Len(Expr),
}

fn skip(cs: &[char], i: &mut usize) {
    while *i < cs.len() && cs[*i].is_whitespace() {
        *i += 1;
    }
}

fn calc_sum(cs: &[char], i: &mut usize, vp: &Viewport) -> Option<V> {
    let mut acc = calc_prod(cs, i, vp)?;
    loop {
        skip(cs, i);
        if *i >= cs.len() {
            break;
        }
        let op = cs[*i];
        if (op == '+' || op == '-') && *i + 1 < cs.len() && cs[*i + 1].is_whitespace() {
            *i += 1;
            let rhs = calc_prod(cs, i, vp)?;
            let sign = if op == '-' { -1.0 } else { 1.0 };
            acc = match (acc, rhs) {
                (V::Num(a), V::Num(b)) => V::Num(a + sign * b),
                (V::Len(a), V::Len(b)) => {
                    V::Len(Expr::Add(Box::new(a), Box::new(Expr::Mul(Box::new(b), sign))))
                }
                (V::Len(a), V::Num(b)) if b == 0.0 => V::Len(a),
                (V::Num(a), V::Len(b)) if a == 0.0 => V::Len(Expr::Mul(Box::new(b), sign)),
                _ => return None,
            };
        } else {
            break;
        }
    }
    Some(acc)
}

fn calc_prod(cs: &[char], i: &mut usize, vp: &Viewport) -> Option<V> {
    let mut acc = calc_factor(cs, i, vp)?;
    loop {
        skip(cs, i);
        if *i >= cs.len() {
            break;
        }
        let op = cs[*i];
        if op == '*' || op == '/' {
            *i += 1;
            let rhs = calc_factor(cs, i, vp)?;
            acc = match (acc, rhs, op) {
                (V::Num(a), V::Num(b), '*') => V::Num(a * b),
                (V::Num(a), V::Num(b), _) if b != 0.0 => V::Num(a / b),
                (V::Len(a), V::Num(b), '*') => V::Len(Expr::Mul(Box::new(a), b)),
                (V::Num(a), V::Len(b), '*') => V::Len(Expr::Mul(Box::new(b), a)),
                (V::Len(a), V::Num(b), _) if b != 0.0 => V::Len(Expr::Mul(Box::new(a), 1.0 / b)),
                _ => return None,
            };
        } else {
            break;
        }
    }
    Some(acc)
}

fn as_expr(v: V) -> Expr {
    match v {
        V::Num(n) => Expr::Px(n),
        V::Len(e) => e,
    }
}

fn calc_factor(cs: &[char], i: &mut usize, vp: &Viewport) -> Option<V> {
    skip(cs, i);
    if *i >= cs.len() {
        return None;
    }
    if cs[*i] == '(' {
        *i += 1;
        let v = calc_sum(cs, i, vp)?;
        skip(cs, i);
        if *i >= cs.len() || cs[*i] != ')' {
            return None;
        }
        *i += 1;
        return Some(v);
    }
    let start = *i;
    if cs[*i].is_ascii_alphabetic() || (cs[*i] == '-' && *i + 1 < cs.len() && cs[*i + 1].is_ascii_alphabetic()) {
        while *i < cs.len() && (cs[*i].is_ascii_alphanumeric() || cs[*i] == '-') {
            *i += 1;
        }
        let name: String = cs[start..*i].iter().collect();
        if *i >= cs.len() || cs[*i] != '(' {
            return None;
        }
        *i += 1;
        let mut args = Vec::new();
        loop {
            let v = calc_sum(cs, i, vp)?;
            args.push(v);
            skip(cs, i);
            if *i >= cs.len() {
                return None;
            }
            if cs[*i] == ',' {
                *i += 1;
                continue;
            }
            if cs[*i] == ')' {
                *i += 1;
                break;
            }
            return None;
        }
        let all_num = args.iter().all(|a| matches!(a, V::Num(_)));
        return match name.as_str() {
            "calc" | "-webkit-calc" | "-moz-calc" => {
                if args.len() == 1 {
                    args.pop()
                } else {
                    None
                }
            }
            "min" | "max" => {
                if all_num {
                    let ns = args.iter().map(|a| if let V::Num(n) = a { *n } else { 0.0 });
                    Some(V::Num(if name == "min" {
                        ns.fold(f32::INFINITY, f32::min)
                    } else {
                        ns.fold(f32::NEG_INFINITY, f32::max)
                    }))
                } else {
                    let es: Vec<Expr> = args.into_iter().map(as_expr).collect();
                    Some(V::Len(if name == "min" { Expr::Min(es) } else { Expr::Max(es) }))
                }
            }
            "clamp" => {
                if args.len() != 3 {
                    return None;
                }
                let mut it = args.into_iter();
                let a = as_expr(it.next()?);
                let b = as_expr(it.next()?);
                let c = as_expr(it.next()?);
                Some(V::Len(Expr::Max(vec![a, Expr::Min(vec![b, c])])))
            }
            _ => None,
        };
    }
    while *i < cs.len() && !(cs[*i].is_whitespace() || matches!(cs[*i], '*' | '/' | ')' | ',' | '(')) {
        *i += 1;
    }
    let tok: String = cs[start..*i].iter().collect();
    let (n, unit) = split_num(&tok)?;
    if unit.is_empty() {
        Some(V::Num(n))
    } else {
        unit_expr(n, unit, vp).map(V::Len)
    }
}

pub enum CVal {
    Color(Color),
    Current,
}

fn hex(s: &str) -> Option<Color> {
    let v: Vec<u8> = s.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    match v.len() {
        3 => Some(Color::rgb(v[0] * 17, v[1] * 17, v[2] * 17)),
        4 => Some(Color { r: v[0] * 17, g: v[1] * 17, b: v[2] * 17, a: v[3] * 17 }),
        6 => Some(Color::rgb(v[0] * 16 + v[1], v[2] * 16 + v[3], v[4] * 16 + v[5])),
        8 => Some(Color {
            r: v[0] * 16 + v[1],
            g: v[2] * 16 + v[3],
            b: v[4] * 16 + v[5],
            a: v[6] * 16 + v[7],
        }),
        _ => None,
    }
}

fn comp(s: &str, scale: f32) -> Option<f32> {
    if s == "none" {
        return Some(0.0);
    }
    let (n, unit) = split_num(s)?;
    match unit {
        "" => Some(n),
        "%" => Some(n / 100.0 * scale),
        _ => None,
    }
}

fn alpha(s: Option<&str>) -> Option<u8> {
    match s {
        None => Some(255),
        Some(s) => {
            let a = comp(s.trim(), 1.0)?;
            Some((a.clamp(0.0, 1.0) * 255.0).round() as u8)
        }
    }
}

fn angle(s: &str) -> Option<f32> {
    if s == "none" {
        return Some(0.0);
    }
    let (n, unit) = split_num(s)?;
    match unit {
        "" | "deg" => Some(n),
        "turn" => Some(n * 360.0),
        "rad" => Some(n.to_degrees()),
        "grad" => Some(n * 0.9),
        _ => None,
    }
}

fn hsl(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0) / 360.0;
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    };
    (f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0))
}

fn oklab(l: f32, a: f32, b: f32) -> (u8, u8, u8) {
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let r = 4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_93 * s3;
    let g = -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_4 * s3;
    let bl = -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3;
    let enc = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        let v = if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    };
    (enc(r), enc(g), enc(bl))
}

fn func_args(inner: &str) -> (Vec<String>, Option<String>) {
    let (main, al) = match inner.split_once('/') {
        Some((m, a)) => (m, Some(a.trim().to_string())),
        None => (inner, None),
    };
    let parts: Vec<String> =
        main.replace(',', " ").split_whitespace().map(|s| s.to_string()).collect();
    (parts, al)
}

pub fn parse_color(s: &str, vp: &Viewport) -> Option<CVal> {
    let l = s.trim().to_ascii_lowercase();
    if l.is_empty() {
        return None;
    }
    if let Some(h) = l.strip_prefix('#') {
        return hex(h).map(CVal::Color);
    }
    if l == "currentcolor" {
        return Some(CVal::Current);
    }
    if let Some(open) = l.find('(') {
        if !l.ends_with(')') {
            return None;
        }
        let name = &l[..open];
        let inner = &l[open + 1..l.len() - 1];
        match name {
            "rgb" | "rgba" => {
                let (mut p, mut al) = func_args(inner);
                if p.len() == 4 && al.is_none() {
                    al = p.pop();
                }
                if p.len() != 3 {
                    return None;
                }
                let c = |i: usize| comp(&p[i], 255.0).map(|v| v.round().clamp(0.0, 255.0) as u8);
                return Some(CVal::Color(Color { r: c(0)?, g: c(1)?, b: c(2)?, a: alpha(al.as_deref())? }));
            }
            "hsl" | "hsla" => {
                let (mut p, mut al) = func_args(inner);
                if p.len() == 4 && al.is_none() {
                    al = p.pop();
                }
                if p.len() != 3 {
                    return None;
                }
                let h = angle(&p[0])?;
                let s = comp(&p[1], 1.0)?;
                let li = comp(&p[2], 1.0)?;
                let s = if p[1].ends_with('%') { s } else { s / 100.0 };
                let li = if p[2].ends_with('%') { li } else { li / 100.0 };
                let (r, g, b) = hsl(h, s, li);
                return Some(CVal::Color(Color { r, g, b, a: alpha(al.as_deref())? }));
            }
            "oklch" | "oklab" => {
                let (p, al) = func_args(inner);
                if p.len() != 3 {
                    return None;
                }
                let li = comp(&p[0], 1.0)?;
                let (a, b) = if name == "oklch" {
                    let c = comp(&p[1], 0.4)?;
                    let h = angle(&p[2])?.to_radians();
                    (c * h.cos(), c * h.sin())
                } else {
                    (comp(&p[1], 0.4)?, comp(&p[2], 0.4)?)
                };
                let (r, g, bl) = oklab(li, a, b);
                return Some(CVal::Color(Color { r, g, b: bl, a: alpha(al.as_deref())? }));
            }
            "color" => {
                let (p, al) = func_args(inner);
                if p.len() != 4 {
                    return None;
                }
                let c = |i: usize| comp(&p[i], 1.0).map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8);
                return Some(CVal::Color(Color { r: c(1)?, g: c(2)?, b: c(3)?, a: alpha(al.as_deref())? }));
            }
            "light-dark" => {
                let parts = split_top(inner, ',');
                if parts.len() != 2 {
                    return None;
                }
                return parse_color(parts[if vp.dark { 1 } else { 0 }], vp);
            }
            "color-mix" => {
                let parts = split_top(inner, ',');
                if parts.len() != 3 {
                    return None;
                }
                let side = |t: &str| -> Option<(Color, Option<f32>)> {
                    let toks = split_ws(t);
                    let mut col = None;
                    let mut pct = None;
                    for tk in toks {
                        if let Some(p) = tk.strip_suffix('%') {
                            pct = p.parse::<f32>().ok().map(|v| v / 100.0);
                        } else if let Some(CVal::Color(c)) = parse_color(tk, vp) {
                            col = Some(c);
                        }
                    }
                    col.map(|c| (c, pct))
                };
                let (c1, p1) = side(parts[1])?;
                let (c2, p2) = side(parts[2])?;
                let w1 = match (p1, p2) {
                    (Some(a), _) => a,
                    (None, Some(b)) => 1.0 - b,
                    _ => 0.5,
                }
                .clamp(0.0, 1.0);
                let m = |a: u8, b: u8| (a as f32 * w1 + b as f32 * (1.0 - w1)).round() as u8;
                return Some(CVal::Color(Color {
                    r: m(c1.r, c2.r),
                    g: m(c1.g, c2.g),
                    b: m(c1.b, c2.b),
                    a: m(c1.a, c2.a),
                }));
            }
            _ => return None,
        }
    }
    let sys = match l.as_str() {
        "transparent" => Some(Color::TRANSPARENT),
        "canvas" | "field" | "buttonface" => {
            Some(if vp.dark { Color::rgb(18, 18, 18) } else { Color::rgb(255, 255, 255) })
        }
        "canvastext" | "fieldtext" | "buttontext" => {
            Some(if vp.dark { Color::rgb(230, 230, 230) } else { Color::rgb(0, 0, 0) })
        }
        "linktext" => Some(Color::rgb(0, 0, 238)),
        "graytext" => Some(Color::rgb(128, 128, 128)),
        "highlight" => Some(Color::rgb(0, 120, 215)),
        "highlighttext" => Some(Color::rgb(255, 255, 255)),
        _ => None,
    };
    if let Some(c) = sys {
        return Some(CVal::Color(c));
    }
    NAMED
        .binary_search_by(|(n, _)| n.cmp(&l.as_str()))
        .ok()
        .map(|i| {
            let v = NAMED[i].1;
            CVal::Color(Color::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
        })
}

static NAMED: &[(&str, u32)] = &[
    ("aliceblue", 0xf0f8ff), ("antiquewhite", 0xfaebd7), ("aqua", 0x00ffff), ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff), ("beige", 0xf5f5dc), ("bisque", 0xffe4c4), ("black", 0x000000),
    ("blanchedalmond", 0xffebcd), ("blue", 0x0000ff), ("blueviolet", 0x8a2be2), ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887), ("cadetblue", 0x5f9ea0), ("chartreuse", 0x7fff00), ("chocolate", 0xd2691e),
    ("coral", 0xff7f50), ("cornflowerblue", 0x6495ed), ("cornsilk", 0xfff8dc), ("crimson", 0xdc143c),
    ("cyan", 0x00ffff), ("darkblue", 0x00008b), ("darkcyan", 0x008b8b), ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9), ("darkgreen", 0x006400), ("darkgrey", 0xa9a9a9), ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b), ("darkolivegreen", 0x556b2f), ("darkorange", 0xff8c00), ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000), ("darksalmon", 0xe9967a), ("darkseagreen", 0x8fbc8f), ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f), ("darkslategrey", 0x2f4f4f), ("darkturquoise", 0x00ced1), ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493), ("deepskyblue", 0x00bfff), ("dimgray", 0x696969), ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff), ("firebrick", 0xb22222), ("floralwhite", 0xfffaf0), ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff), ("gainsboro", 0xdcdcdc), ("ghostwhite", 0xf8f8ff), ("gold", 0xffd700),
    ("goldenrod", 0xdaa520), ("gray", 0x808080), ("green", 0x008000), ("greenyellow", 0xadff2f),
    ("grey", 0x808080), ("honeydew", 0xf0fff0), ("hotpink", 0xff69b4), ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082), ("ivory", 0xfffff0), ("khaki", 0xf0e68c), ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5), ("lawngreen", 0x7cfc00), ("lemonchiffon", 0xfffacd), ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080), ("lightcyan", 0xe0ffff), ("lightgoldenrodyellow", 0xfafad2), ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90), ("lightgrey", 0xd3d3d3), ("lightpink", 0xffb6c1), ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa), ("lightskyblue", 0x87cefa), ("lightslategray", 0x778899), ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de), ("lightyellow", 0xffffe0), ("lime", 0x00ff00), ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6), ("magenta", 0xff00ff), ("maroon", 0x800000), ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd), ("mediumorchid", 0xba55d3), ("mediumpurple", 0x9370db), ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee), ("mediumspringgreen", 0x00fa9a), ("mediumturquoise", 0x48d1cc), ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970), ("mintcream", 0xf5fffa), ("mistyrose", 0xffe4e1), ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead), ("navy", 0x000080), ("oldlace", 0xfdf5e6), ("olive", 0x808000),
    ("olivedrab", 0x6b8e23), ("orange", 0xffa500), ("orangered", 0xff4500), ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa), ("palegreen", 0x98fb98), ("paleturquoise", 0xafeeee), ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5), ("peachpuff", 0xffdab9), ("peru", 0xcd853f), ("pink", 0xffc0cb),
    ("plum", 0xdda0dd), ("powderblue", 0xb0e0e6), ("purple", 0x800080), ("rebeccapurple", 0x663399),
    ("red", 0xff0000), ("rosybrown", 0xbc8f8f), ("royalblue", 0x4169e1), ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072), ("sandybrown", 0xf4a460), ("seagreen", 0x2e8b57), ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d), ("silver", 0xc0c0c0), ("skyblue", 0x87ceeb), ("slateblue", 0x6a5acd),
    ("slategray", 0x708090), ("slategrey", 0x708090), ("snow", 0xfffafa), ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4), ("tan", 0xd2b48c), ("teal", 0x008080), ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347), ("turquoise", 0x40e0d0), ("violet", 0xee82ee), ("wheat", 0xf5deb3),
    ("white", 0xffffff), ("whitesmoke", 0xf5f5f5), ("yellow", 0xffff00), ("yellowgreen", 0x9acd32),
];
