use crate::dom::{Document, NodeData, NodeId};
use crate::image::Img;
use crate::values::Color;
use resvg::{tiny_skia, usvg};

pub fn rasterize(data: &[u8]) -> Option<Img> {
    // External diagrams need enough pixels for labels on a full-width figure.
    render(data, 1000.0)
}

fn render(data: &[u8], max_width: f32) -> Option<Img> {
    let opt = usvg::Options::default();
    let tree = usvg::Tree::from_data(data, &opt, &usvg::Resolvers::default()).ok()?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    if w < 1.0 || h < 1.0 {
        return None;
    }
    let s = ((w * 2.0).clamp(64.0, max_width) / w).min(2400.0 / h);
    let pw = ((w * s).ceil() as u32).clamp(1, max_width as u32);
    let ph = ((h * s).ceil() as u32).clamp(1, 2400);
    let mut pm = tiny_skia::Pixmap::new(pw, ph)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(s, s), &mut pm.as_mut());
    let mut px = Vec::with_capacity((pw * ph * 4) as usize);
    for p in pm.pixels() {
        let c = p.demultiply();
        px.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Some(Img::from_rgba(w.round().max(1.0) as u32, h.round().max(1.0) as u32, pw, ph, px))
}

pub fn looks_like_svg(data: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&data[..data.len().min(1024)]).to_ascii_lowercase();
    head.contains("<svg")
}

fn esc(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

fn write(doc: &Document, n: NodeId, hex: &str, root: bool, out: &mut String) {
    match &doc.nodes[n].data {
        NodeData::Text(t) => esc(t, out),
        NodeData::Element(el) => {
            out.push('<');
            out.push_str(&el.tag);
            let mut has_ns = false;
            let mut has_fill = false;
            for (k, v) in &el.attrs {
                if k.contains(':') && !k.starts_with("xlink:") && !k.starts_with("xml:") {
                    continue;
                }
                if k == "xmlns" {
                    has_ns = true;
                }
                if k == "fill" {
                    has_fill = true;
                }
                out.push(' ');
                out.push_str(k);
                out.push_str("=\"");
                let v = v.replace("currentColor", hex).replace("currentcolor", hex);
                esc(&v, out);
                out.push('"');
            }
            if root {
                if !has_ns {
                    out.push_str(" xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"");
                }
                if !has_fill {
                    out.push_str(&format!(" fill=\"{}\"", hex));
                }
            }
            out.push('>');
            for &c in &doc.nodes[n].children {
                write(doc, c, hex, false, out);
            }
            out.push_str("</");
            out.push_str(&el.tag);
            out.push('>');
        }
        _ => {}
    }
}

pub fn inline(doc: &Document, node: NodeId, color: Color) -> Option<Img> {
    let hex = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
    let mut out = String::new();
    write(doc, node, &hex, true, &mut out);
    render(out.as_bytes(), 400.0)
}

pub fn natural_width(doc: &Document, node: NodeId) -> Option<f32> {
    if let Some(w) = doc.attr(node, "width").and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok()) {
        return Some(w);
    }
    let vb = doc.attr(node, "viewbox").or_else(|| doc.attr(node, "viewBox"))?;
    let parts: Vec<f32> = vb.split(|c: char| c == ',' || c.is_whitespace()).filter_map(|p| p.parse().ok()).collect();
    parts.get(2).copied()
}
