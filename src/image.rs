use crate::values::Color;

pub struct Img {
    pub w: u32,
    pub h: u32,
    pw: u32,
    ph: u32,
    px: Vec<u8>,
}

const RAMP: &[u8] = b" .:-=+*#%@";

const SHAPES: &[(char, [f32; 6])] = &[
    (' ', [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ('.', [0.0, 0.0, 0.0, 0.0, 0.35, 0.35]),
    (',', [0.0, 0.0, 0.0, 0.0, 0.5, 0.25]),
    ('_', [0.0, 0.0, 0.0, 0.0, 0.85, 0.85]),
    ('-', [0.0, 0.0, 0.7, 0.7, 0.0, 0.0]),
    ('=', [0.15, 0.15, 0.85, 0.85, 0.15, 0.15]),
    ('"', [0.75, 0.75, 0.0, 0.0, 0.0, 0.0]),
    ('\'', [0.4, 0.4, 0.0, 0.0, 0.0, 0.0]),
    ('`', [0.55, 0.1, 0.0, 0.0, 0.0, 0.0]),
    ('^', [0.6, 0.6, 0.25, 0.25, 0.0, 0.0]),
    (':', [0.0, 0.0, 0.4, 0.4, 0.4, 0.4]),
    ('/', [0.0, 0.75, 0.5, 0.5, 0.75, 0.0]),
    ('\\', [0.75, 0.0, 0.5, 0.5, 0.0, 0.75]),
    ('[', [0.8, 0.15, 0.8, 0.0, 0.8, 0.15]),
    (']', [0.15, 0.8, 0.0, 0.8, 0.15, 0.8]),
    ('L', [0.65, 0.0, 0.65, 0.0, 0.85, 0.75]),
    ('J', [0.0, 0.65, 0.0, 0.65, 0.75, 0.85]),
    ('7', [0.85, 0.85, 0.0, 0.65, 0.0, 0.55]),
    ('F', [0.85, 0.85, 0.75, 0.2, 0.65, 0.0]),
    ('T', [0.9, 0.9, 0.5, 0.5, 0.45, 0.45]),
    ('o', [0.0, 0.0, 0.7, 0.7, 0.7, 0.7]),
    ('b', [0.65, 0.0, 0.85, 0.7, 0.85, 0.7]),
    ('d', [0.0, 0.65, 0.7, 0.85, 0.7, 0.85]),
    ('P', [0.85, 0.85, 0.85, 0.8, 0.65, 0.0]),
    ('+', [0.45, 0.45, 0.45, 0.45, 0.45, 0.45]),
    ('*', [0.55, 0.55, 0.65, 0.65, 0.2, 0.2]),
    ('%', [0.65, 0.65, 0.65, 0.65, 0.65, 0.65]),
    ('#', [0.82, 0.82, 0.82, 0.82, 0.82, 0.82]),
    ('@', [1.0, 1.0, 1.0, 1.0, 1.0, 1.0]),
];

pub fn decode(bytes: &[u8]) -> Option<Img> {
    let im = image::load_from_memory(bytes).ok()?;
    let (w, h) = (im.width(), im.height());
    if w == 0 || h == 0 {
        return None;
    }
    let im = if w > 1000 || h > 2400 { im.thumbnail(1000, 2400) } else { im };
    let rgba = im.to_rgba8();
    Some(Img { w, h, pw: rgba.width(), ph: rgba.height(), px: rgba.into_raw() })
}

struct Pool {
    ink: f32,
    r: f32,
    g: f32,
    b: f32,
    weight: f32,
}

impl Img {
    pub fn from_rgba(w: u32, h: u32, pw: u32, ph: u32, px: Vec<u8>) -> Img {
        Img { w, h, pw, ph, px }
    }

    pub fn png(&self, max_w: u32, max_h: u32) -> Option<Vec<u8>> {
        use image::ImageEncoder;
        let mut buf = Vec::new();
        let enc = image::codecs::png::PngEncoder::new_with_quality(
            &mut buf,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Adaptive,
        );
        if self.pw > max_w || self.ph > max_h {
            let full = image::RgbaImage::from_raw(self.pw, self.ph, self.px.clone())?;
            let k = (max_w as f32 / self.pw as f32).min(max_h as f32 / self.ph as f32);
            let nw = ((self.pw as f32 * k) as u32).max(1);
            let nh = ((self.ph as f32 * k) as u32).max(1);
            let small = image::imageops::resize(&full, nw, nh, image::imageops::FilterType::Triangle);
            enc.write_image(small.as_raw(), nw, nh, image::ExtendedColorType::Rgba8).ok()?;
        } else {
            enc.write_image(&self.px, self.pw, self.ph, image::ExtendedColorType::Rgba8).ok()?;
        }
        Some(buf)
    }

    fn at(&self, x: u32, y: u32, bg: Color) -> Color {
        let x = x.min(self.pw - 1);
        let y = y.min(self.ph - 1);
        let i = ((y * self.pw + x) * 4) as usize;
        Color { r: self.px[i], g: self.px[i + 1], b: self.px[i + 2], a: self.px[i + 3] }.over(bg)
    }

    fn avg(&self, x0: f32, y0: f32, x1: f32, y1: f32, bg: Color) -> Color {
        let (mut r, mut g, mut b, mut n) = (0f32, 0f32, 0f32, 0f32);
        let steps = 3;
        for sy in 0..steps {
            for sx in 0..steps {
                let x = (x0 + (x1 - x0) * (sx as f32 + 0.5) / steps as f32) as u32;
                let y = (y0 + (y1 - y0) * (sy as f32 + 0.5) / steps as f32) as u32;
                let c = self.at(x, y, bg);
                r += c.r as f32;
                g += c.g as f32;
                b += c.b as f32;
                n += 1.0;
            }
        }
        Color::rgb((r / n) as u8, (g / n) as u8, (b / n) as u8)
    }

    fn pool(&self, x0: f32, y0: f32, x1: f32, y1: f32, page: Color, bg: Color, range: f32) -> Pool {
        let xa = x0.floor().max(0.0) as u32;
        let ya = y0.floor().max(0.0) as u32;
        let xb = (x1.ceil() as u32).max(xa + 1).min(self.pw);
        let yb = (y1.ceil() as u32).max(ya + 1).min(self.ph);
        let stepx = ((xb - xa) / 6).max(1);
        let stepy = ((yb - ya) / 6).max(1);
        let bl = bg.lum();
        let (mut max, mut sum, mut n) = (0f32, 0f32, 0f32);
        let (mut r, mut g, mut b, mut wsum) = (0f32, 0f32, 0f32, 0f32);
        let mut y = ya;
        while y < yb {
            let mut x = xa;
            while x < xb {
                let c = self.at(x, y, page);
                let dl = (c.lum() - bl).abs() / range;
                let dr = c.r as f32 - bg.r as f32;
                let dg = c.g as f32 - bg.g as f32;
                let db = c.b as f32 - bg.b as f32;
                let dc = (dr * dr + dg * dg + db * db).sqrt() / 300.0;
                let ink = dl.max(dc).clamp(0.0, 1.0);
                max = max.max(ink);
                sum += ink;
                n += 1.0;
                let wgt = ink + 0.02;
                r += c.r as f32 * wgt;
                g += c.g as f32 * wgt;
                b += c.b as f32 * wgt;
                wsum += wgt;
                x += stepx;
            }
            y += stepy;
        }
        let mean = if n > 0.0 { sum / n } else { 0.0 };
        Pool { ink: (0.6 * max + 0.4 * mean).powf(0.8), r, g, b, weight: wsum }
    }

    fn paper(&self, bg: Color) -> Color {
        let mut counts: std::collections::HashMap<u16, (u32, [u32; 3])> = std::collections::HashMap::new();
        let n = 40;
        for sy in 0..n {
            for sx in 0..n {
                let x = (sx * self.pw / n).min(self.pw - 1);
                let y = (sy * self.ph / n).min(self.ph - 1);
                let c = self.at(x, y, bg);
                let key = ((c.r as u16 >> 4) << 8) | ((c.g as u16 >> 4) << 4) | (c.b as u16 >> 4);
                let e = counts.entry(key).or_insert((0, [0; 3]));
                e.0 += 1;
                e.1[0] += c.r as u32;
                e.1[1] += c.g as u32;
                e.1[2] += c.b as u32;
            }
        }
        match counts.values().max_by_key(|v| v.0) {
            Some((k, sum)) => Color::rgb((sum[0] / k) as u8, (sum[1] / k) as u8, (sum[2] / k) as u8),
            None => bg,
        }
    }

    pub fn render(&self, cols: i32, rows: i32, blocks: bool, bg: Color) -> Vec<(char, Color, Option<Color>)> {
        let mut out = Vec::with_capacity((cols * rows).max(0) as usize);
        if cols <= 0 || rows <= 0 {
            return out;
        }
        let page = Color { a: 255, ..bg };
        let bg = if blocks { page } else { self.paper(page) };
        let far = (bg.r as i32 - page.r as i32).abs() + (bg.g as i32 - page.g as i32).abs() + (bg.b as i32 - page.b as i32).abs() > 48;
        let cell_bg = if far { Some(bg) } else { None };
        let bl = bg.lum();
        let range = bl.max(1.0 - bl).max(0.01);
        let sx = self.pw as f32 / cols as f32;
        let sy = self.ph as f32 / rows as f32;
        for r in 0..rows {
            for c in 0..cols {
                let (x0, x1) = (c as f32 * sx, (c + 1) as f32 * sx);
                let (y0, y1) = (r as f32 * sy, (r + 1) as f32 * sy);
                if blocks {
                    let top = self.avg(x0, y0, x1, (y0 + y1) / 2.0, bg);
                    let bot = self.avg(x0, (y0 + y1) / 2.0, x1, y1, bg);
                    out.push(('\u{2580}', top, Some(bot)));
                    continue;
                }
                let xm = (x0 + x1) / 2.0;
                let ys = [y0, y0 + (y1 - y0) / 3.0, y0 + (y1 - y0) * 2.0 / 3.0, y1];
                let mut v = [0f32; 6];
                let (mut cr, mut cg, mut cb, mut cw) = (0f32, 0f32, 0f32, 0f32);
                for i in 0..3 {
                    for (j, (xa, xb)) in [(x0, xm), (xm, x1)].into_iter().enumerate() {
                        let p = self.pool(xa, ys[i], xb, ys[i + 1], page, bg, range);
                        v[i * 2 + j] = p.ink;
                        cr += p.r;
                        cg += p.g;
                        cb += p.b;
                        cw += p.weight;
                    }
                }
                let mean = v.iter().sum::<f32>() / 6.0;
                let hi = v.iter().cloned().fold(0f32, f32::max);
                let lo = v.iter().cloned().fold(1f32, f32::min);
                let ch = if hi < 0.12 {
                    ' '
                } else if hi - lo < 0.3 {
                    let idx = (mean.powf(0.75) * (RAMP.len() - 1) as f32).round() as usize;
                    RAMP[idx.min(RAMP.len() - 1)] as char
                } else {
                    let mut best = (' ', f32::MAX);
                    for (g, t) in SHAPES {
                        let d: f32 = (0..6).map(|k| (v[k] - t[k]) * (v[k] - t[k])).sum();
                        if d < best.1 {
                            best = (*g, d);
                        }
                    }
                    best.0
                };
                let px = if cw > 0.0 {
                    Color::rgb((cr / cw) as u8, (cg / cw) as u8, (cb / cw) as u8)
                } else {
                    bg
                };
                let fg = if bl < 0.5 {
                    let m = px.r.max(px.g).max(px.b).max(1) as f32;
                    let k = (255.0 / m).min(3.0);
                    Color::rgb(
                        (px.r as f32 * k).min(255.0) as u8,
                        (px.g as f32 * k).min(255.0) as u8,
                        (px.b as f32 * k).min(255.0) as u8,
                    )
                } else {
                    let l = px.lum();
                    let k = if l > 0.35 { 0.35 / l } else { 1.0 };
                    Color::rgb((px.r as f32 * k) as u8, (px.g as f32 * k) as u8, (px.b as f32 * k) as u8)
                };
                out.push((ch, fg, cell_bg));
            }
        }
        out
    }
}
