use crate::css::{self, Decl, Rule};
use crate::dom::{Document, Element, NodeData, NodeId};
use crate::selector::{self, PseudoEl, Selector};
use crate::values::*;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Display {
    None,
    Block,
    Inline,
    InlineBlock,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
    Table,
    InlineTable,
    TableRow,
    TableCell,
    TableRowGroup,
    TableHeaderGroup,
    TableFooterGroup,
    TableColumn,
    TableCaption,
    ListItem,
    Contents,
    FlowRoot,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Position {
    Static,
    Relative,
    Absolute,
    Fixed,
    Sticky,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Float {
    None,
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clear {
    None,
    Left,
    Right,
    Both,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Start,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WhiteSpace {
    Normal,
    Nowrap,
    Pre,
    PreWrap,
    PreLine,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Transform {
    None,
    Upper,
    Lower,
    Capitalize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Overflow {
    Visible,
    Hidden,
    Auto,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ListStyle {
    None,
    Disc,
    Circle,
    Square,
    Decimal,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum VAlign {
    Baseline,
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FlexDir {
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Justify {
    Start,
    Center,
    End,
    Between,
    Around,
    Evenly,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AlignItems {
    Stretch,
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum BorderStyle {
    None,
    Solid,
    Dashed,
    Double,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Border {
    pub width: f32,
    pub style: BorderStyle,
    pub color: Option<Color>,
}

impl Border {
    pub const NONE: Border = Border { width: 3.0, style: BorderStyle::None, color: None };

    pub fn visible(&self) -> bool {
        self.style != BorderStyle::None && self.width > 0.0
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum TSize {
    Len(Len),
    Fr(f32),
    Auto,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Track {
    pub min: TSize,
    pub max: TSize,
}

impl Track {
    pub fn fr(f: f32) -> Track {
        Track { min: TSize::Auto, max: TSize::Fr(f) }
    }

    pub fn auto() -> Track {
        Track { min: TSize::Auto, max: TSize::Auto }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum GridTemplate {
    None,
    Subgrid,
    List(Vec<Track>, Rc<Vec<Vec<String>>>),
    AutoRepeat(f32),
}

#[derive(Clone, PartialEq, Debug)]
pub enum GridLine {
    Auto,
    Line(i32),
    Span(i32),
    Named(Rc<str>),
}

#[derive(Clone, Debug)]
pub struct Style {
    pub display: Display,
    pub position: Position,
    pub float: Float,
    pub clear: Clear,
    pub width: Len,
    pub min_width: Len,
    pub max_width: Len,
    pub height: Len,
    pub min_height: Len,
    pub max_height: Len,
    pub margin: [Len; 4],
    pub padding: [Len; 4],
    pub border: [Border; 4],
    pub border_box: bool,
    pub inset: [Len; 4],
    pub z_index: i32,
    pub color: Color,
    pub bg: Color,
    pub bg_grad: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub text_align: Align,
    pub white_space: WhiteSpace,
    pub transform: Transform,
    pub hidden: bool,
    pub opacity: f32,
    pub overflow_x: Overflow,
    pub overflow_y: Overflow,
    pub list_style: ListStyle,
    pub valign: VAlign,
    pub flex_dir: FlexDir,
    pub flex_wrap: bool,
    pub justify: Justify,
    pub align_items: AlignItems,
    pub align_self: Option<AlignItems>,
    pub grow: f32,
    pub shrink: f32,
    pub basis: Len,
    pub order: i32,
    pub gap: [Len; 2],
    pub grid_cols: GridTemplate,
    pub grid_areas: Option<Rc<Vec<Vec<String>>>>,
    pub grid_col: (GridLine, GridLine),
    pub grid_row: (GridLine, GridLine),
    pub grid_area: Option<Rc<str>>,
    pub font_size: f32,
    pub radius: bool,
    pub content: Option<Rc<str>>,
    pub vars: Rc<HashMap<String, String>>,
    pub scheme_dark: bool,
    pub translate: [Len; 2],
    pub caption_bottom: bool,
}

impl Style {
    pub fn initial() -> Style {
        Style {
            display: Display::Inline,
            position: Position::Static,
            float: Float::None,
            clear: Clear::None,
            width: Len::Auto,
            min_width: Len::Auto,
            max_width: Len::Auto,
            height: Len::Auto,
            min_height: Len::Auto,
            max_height: Len::Auto,
            margin: [Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)],
            padding: [Len::Px(0.0), Len::Px(0.0), Len::Px(0.0), Len::Px(0.0)],
            border: [Border::NONE; 4],
            border_box: false,
            inset: [Len::Auto, Len::Auto, Len::Auto, Len::Auto],
            z_index: 0,
            color: Color::rgb(0, 0, 0),
            bg: Color::TRANSPARENT,
            bg_grad: None,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            text_align: Align::Start,
            white_space: WhiteSpace::Normal,
            transform: Transform::None,
            hidden: false,
            opacity: 1.0,
            overflow_x: Overflow::Visible,
            overflow_y: Overflow::Visible,
            list_style: ListStyle::Disc,
            valign: VAlign::Baseline,
            flex_dir: FlexDir::Row,
            flex_wrap: false,
            justify: Justify::Start,
            align_items: AlignItems::Stretch,
            align_self: None,
            grow: 0.0,
            shrink: 1.0,
            basis: Len::Auto,
            order: 0,
            gap: [Len::Auto, Len::Auto],
            grid_cols: GridTemplate::None,
            grid_areas: None,
            grid_col: (GridLine::Auto, GridLine::Auto),
            grid_row: (GridLine::Auto, GridLine::Auto),
            grid_area: None,
            font_size: 16.0,
            radius: false,
            content: None,
            vars: Rc::new(HashMap::new()),
            scheme_dark: false,
            translate: [Len::Px(0.0), Len::Px(0.0)],
            caption_bottom: false,
        }
    }

    pub fn inherit(p: &Style) -> Style {
        Style {
            color: p.color,
            bold: p.bold,
            italic: p.italic,
            underline: p.underline,
            strike: p.strike,
            text_align: p.text_align,
            white_space: p.white_space,
            transform: p.transform,
            hidden: p.hidden,
            list_style: p.list_style,
            font_size: p.font_size,
            vars: p.vars.clone(),
            scheme_dark: p.scheme_dark,
            caption_bottom: p.caption_bottom,
            ..Style::initial()
        }
    }

    pub fn anonymous(p: &Style) -> Style {
        Style { display: Display::Block, ..Style::inherit(p) }
    }

    pub fn background(&self) -> Color {
        match self.bg_grad {
            Some(g) if g.a > 0 => g.over(self.bg),
            _ => self.bg,
        }
    }
}

pub fn blockify(d: Display) -> Display {
    match d {
        Display::Inline | Display::InlineBlock | Display::Contents => Display::Block,
        Display::InlineFlex => Display::Flex,
        Display::InlineGrid => Display::Grid,
        Display::InlineTable => Display::Table,
        Display::TableRow
        | Display::TableCell
        | Display::TableRowGroup
        | Display::TableHeaderGroup
        | Display::TableFooterGroup
        | Display::TableColumn
        | Display::TableCaption => Display::Block,
        other => other,
    }
}

fn parse_display(v: &str) -> Option<Display> {
    Some(match v {
        "none" => Display::None,
        "block" | "block flow" | "flow" => Display::Block,
        "inline" | "inline flow" | "ruby" | "run-in" => Display::Inline,
        "inline-block" | "inline flow-root" => Display::InlineBlock,
        "flex" | "block flex" | "-webkit-box" | "-webkit-flex" | "-ms-flexbox" | "box" => Display::Flex,
        "inline-flex" | "inline flex" | "-webkit-inline-box" | "-webkit-inline-flex" => Display::InlineFlex,
        "grid" | "block grid" => Display::Grid,
        "inline-grid" | "inline grid" => Display::InlineGrid,
        "table" | "block table" => Display::Table,
        "inline-table" | "inline table" => Display::InlineTable,
        "table-row" => Display::TableRow,
        "table-cell" => Display::TableCell,
        "table-row-group" => Display::TableRowGroup,
        "table-header-group" => Display::TableHeaderGroup,
        "table-footer-group" => Display::TableFooterGroup,
        "table-column" | "table-column-group" => Display::TableColumn,
        "table-caption" => Display::TableCaption,
        "list-item" => Display::ListItem,
        "contents" => Display::Contents,
        "flow-root" | "block flow-root" => Display::FlowRoot,
        _ => return None,
    })
}

fn col(v: &str, cur: Color, vp: &Viewport) -> Option<Color> {
    match parse_color(v, vp)? {
        CVal::Color(c) => Some(c),
        CVal::Current => Some(cur),
    }
}

fn edges(v: &str, vp: &Viewport, allow_auto: bool) -> Option<[Len; 4]> {
    let parts = split_ws(v);
    let mut ls = Vec::new();
    for p in &parts {
        let l = parse_len(p, vp)?;
        if !allow_auto && matches!(l, Len::Auto | Len::Content) {
            return None;
        }
        ls.push(l);
    }
    Some(match ls.len() {
        1 => [ls[0].clone(), ls[0].clone(), ls[0].clone(), ls[0].clone()],
        2 => [ls[0].clone(), ls[1].clone(), ls[0].clone(), ls[1].clone()],
        3 => [ls[0].clone(), ls[1].clone(), ls[2].clone(), ls[1].clone()],
        4 => [ls[0].clone(), ls[1].clone(), ls[2].clone(), ls[3].clone()],
        _ => return None,
    })
}

fn pair(v: &str, vp: &Viewport) -> Option<(Len, Len)> {
    let parts = split_ws(v);
    let a = parse_len(parts.first()?, vp)?;
    let b = match parts.get(1) {
        Some(p) => parse_len(p, vp)?,
        None => a.clone(),
    };
    Some((a, b))
}

fn border_width(v: &str, vp: &Viewport) -> Option<f32> {
    match v {
        "thin" => Some(1.0),
        "medium" => Some(3.0),
        "thick" => Some(5.0),
        _ => parse_len(v, vp)?.px(None),
    }
}

fn border_style(v: &str) -> Option<BorderStyle> {
    Some(match v {
        "none" | "hidden" => BorderStyle::None,
        "solid" | "groove" | "ridge" | "inset" | "outset" => BorderStyle::Solid,
        "dashed" | "dotted" => BorderStyle::Dashed,
        "double" => BorderStyle::Double,
        _ => return None,
    })
}

fn parse_border(v: &str, cur: Color, vp: &Viewport) -> Border {
    let mut b = Border::NONE;
    for tok in split_ws(v) {
        let l = tok.to_ascii_lowercase();
        if let Some(s) = border_style(&l) {
            b.style = s;
        } else if let Some(w) = border_width(&l, vp) {
            b.width = w;
        } else if let Some(c) = parse_color(tok, vp) {
            b.color = match c {
                CVal::Color(c) => Some(c),
                CVal::Current => Some(cur),
            };
        }
    }
    b
}

fn gradient_color(tok: &str, cur: Color, vp: &Viewport) -> Option<Color> {
    let open = tok.find('(')?;
    let inner = tok[open + 1..].strip_suffix(')').unwrap_or(&tok[open + 1..]);
    let mut sum = [0f32; 4];
    let mut n = 0f32;
    for part in split_top(inner, ',') {
        for t in split_ws(part) {
            if let Some(c) = col(t, cur, vp) {
                sum[0] += c.r as f32;
                sum[1] += c.g as f32;
                sum[2] += c.b as f32;
                sum[3] += c.a as f32;
                n += 1.0;
                break;
            }
        }
    }
    if n == 0.0 {
        return None;
    }
    Some(Color {
        r: (sum[0] / n) as u8,
        g: (sum[1] / n) as u8,
        b: (sum[2] / n) as u8,
        a: (sum[3] / n) as u8,
    })
}

fn align_items(v: &str) -> Option<AlignItems> {
    Some(match v {
        "stretch" | "normal" => AlignItems::Stretch,
        "flex-start" | "start" | "self-start" | "baseline" | "first baseline" | "last baseline" | "top" => {
            AlignItems::Start
        }
        "center" => AlignItems::Center,
        "flex-end" | "end" | "self-end" | "bottom" => AlignItems::End,
        _ => return None,
    })
}

fn justify(v: &str) -> Option<Justify> {
    Some(match v {
        "flex-start" | "start" | "left" | "normal" | "stretch" => Justify::Start,
        "center" => Justify::Center,
        "flex-end" | "end" | "right" => Justify::End,
        "space-between" => Justify::Between,
        "space-around" => Justify::Around,
        "space-evenly" => Justify::Evenly,
        _ => return None,
    })
}

fn list_style(v: &str) -> Option<ListStyle> {
    Some(match v {
        "none" => ListStyle::None,
        "disc" => ListStyle::Disc,
        "circle" => ListStyle::Circle,
        "square" => ListStyle::Square,
        "decimal" | "decimal-leading-zero" => ListStyle::Decimal,
        "lower-alpha" | "lower-latin" => ListStyle::LowerAlpha,
        "upper-alpha" | "upper-latin" => ListStyle::UpperAlpha,
        "lower-roman" => ListStyle::LowerRoman,
        "upper-roman" => ListStyle::UpperRoman,
        _ => return None,
    })
}

fn overflow(v: &str) -> Option<Overflow> {
    Some(match v {
        "visible" => Overflow::Visible,
        "hidden" | "clip" => Overflow::Hidden,
        "auto" | "scroll" | "overlay" => Overflow::Auto,
        _ => return None,
    })
}

fn tsize(tok: &str, vp: &Viewport) -> Option<TSize> {
    let t = tok.trim();
    if let Some(fr) = t.strip_suffix("fr") {
        return Some(TSize::Fr(fr.parse().ok()?));
    }
    if t.starts_with("fit-content") {
        return Some(TSize::Auto);
    }
    Some(match parse_len(t, vp)? {
        Len::Auto | Len::Content => TSize::Auto,
        len => TSize::Len(len),
    })
}

fn track(tok: &str, vp: &Viewport) -> Option<Track> {
    let l = tok.to_ascii_lowercase();
    if let Some(inner) = l.strip_prefix("minmax(").and_then(|s| s.strip_suffix(')')) {
        let parts = split_top(inner, ',');
        if parts.len() != 2 {
            return None;
        }
        let min = match tsize(parts[0], vp)? {
            TSize::Fr(_) => TSize::Len(Len::Px(0.0)),
            other => other,
        };
        return Some(Track { min, max: tsize(parts[1], vp)? });
    }
    Some(match tsize(&l, vp)? {
        TSize::Fr(f) => Track::fr(f),
        TSize::Auto => Track::auto(),
        TSize::Len(len) => Track { min: TSize::Len(len.clone()), max: TSize::Len(len) },
    })
}

fn tracks(v: &str, vp: &Viewport) -> GridTemplate {
    let l = v.to_ascii_lowercase();
    if l.starts_with("subgrid") {
        return GridTemplate::Subgrid;
    }
    if l == "none" {
        return GridTemplate::None;
    }
    let mut out: Vec<Track> = Vec::new();
    let mut names: Vec<Vec<String>> = vec![Vec::new()];
    for tok in split_ws(&l) {
        if let Some(inner) = tok.strip_prefix('[') {
            let inner = inner.trim_end_matches(']');
            if let Some(slot) = names.last_mut() {
                slot.extend(inner.split_whitespace().map(|s| s.to_string()));
            }
            continue;
        }
        if let Some(inner) = tok.strip_prefix("repeat(").and_then(|s| s.strip_suffix(')')) {
            let Some((count, list)) = inner.split_once(',') else {
                continue;
            };
            let count = count.trim();
            let inner_tracks: Vec<Track> = split_ws(list)
                .iter()
                .filter(|t| !t.starts_with('['))
                .filter_map(|t| track(t, vp))
                .collect();
            if count == "auto-fill" || count == "auto-fit" {
                let min = match inner_tracks.first() {
                    Some(Track { min: TSize::Len(len), .. }) => len.px(None).unwrap_or(0.0),
                    _ => 0.0,
                };
                return GridTemplate::AutoRepeat(min.max(8.0));
            }
            let n: usize = count.parse().unwrap_or(1);
            for _ in 0..n.min(100) {
                for t in &inner_tracks {
                    out.push(t.clone());
                    names.push(Vec::new());
                }
            }
        } else if let Some(t) = track(tok, vp) {
            out.push(t);
            names.push(Vec::new());
        }
    }
    if out.is_empty() {
        GridTemplate::None
    } else {
        GridTemplate::List(out, Rc::new(names))
    }
}

fn grid_line(v: &str) -> GridLine {
    let v = v.trim();
    if let Some(n) = v.strip_prefix("span") {
        return GridLine::Span(n.trim().parse().unwrap_or(1).max(1));
    }
    if v.is_empty() || v == "auto" {
        return GridLine::Auto;
    }
    match v.parse::<i32>() {
        Ok(n) if n != 0 => GridLine::Line(n),
        Ok(_) => GridLine::Auto,
        Err(_) => GridLine::Named(Rc::from(v.split_whitespace().next().unwrap_or(v))),
    }
}

fn grid_pair(v: &str) -> (GridLine, GridLine) {
    match v.split_once('/') {
        Some((a, b)) => (grid_line(a), grid_line(b)),
        None => (grid_line(v), GridLine::Auto),
    }
}

fn unescape(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '\\' && i + 1 < cs.len() {
            i += 1;
            if cs[i].is_ascii_hexdigit() {
                let mut v = 0u32;
                let mut n = 0;
                while i < cs.len() && n < 6 && cs[i].is_ascii_hexdigit() {
                    v = v * 16 + cs[i].to_digit(16).unwrap();
                    i += 1;
                    n += 1;
                }
                if i < cs.len() && cs[i] == ' ' {
                    i += 1;
                }
                out.push(char::from_u32(v).unwrap_or(' '));
                continue;
            }
            if cs[i] == 'a' || cs[i] == 'A' {
                out.push('\n');
            } else {
                out.push(cs[i]);
            }
        } else {
            out.push(cs[i]);
        }
        i += 1;
    }
    out
}

fn parse_content(v: &str) -> Option<Option<String>> {
    let l = v.to_ascii_lowercase();
    if l == "none" || l == "normal" {
        return Some(None);
    }
    let mut out = String::new();
    for tok in split_ws(v) {
        if (tok.starts_with('"') && tok.ends_with('"') && tok.len() >= 2)
            || (tok.starts_with('\'') && tok.ends_with('\'') && tok.len() >= 2)
        {
            out.push_str(&unescape(&tok[1..tok.len() - 1]));
        } else if tok.eq_ignore_ascii_case("open-quote") {
            out.push('\u{201c}');
        } else if tok.eq_ignore_ascii_case("close-quote") {
            out.push('\u{201d}');
        }
    }
    Some(Some(out))
}

fn initial_value(name: &str) -> Option<&'static str> {
    Some(match name {
        "display" => "inline",
        "position" => "static",
        "float" | "clear" | "text-decoration" | "text-decoration-line" | "text-transform" | "background"
        | "background-image" | "max-width" | "max-height" | "border" | "border-top" | "border-right"
        | "border-bottom" | "border-left" | "border-style" | "content" => "none",
        "width" | "height" | "min-width" | "min-height" | "top" | "right" | "bottom" | "left" | "inset"
        | "flex-basis" | "z-index" | "align-self" => "auto",
        "margin" | "margin-top" | "margin-right" | "margin-bottom" | "margin-left" | "padding"
        | "padding-top" | "padding-right" | "padding-bottom" | "padding-left" | "gap" | "order"
        | "flex-grow" | "border-radius" => "0",
        "background-color" => "transparent",
        "font-weight" | "font-style" | "white-space" | "align-items" | "justify-content" => "normal",
        "opacity" | "flex-shrink" => "1",
        "overflow" | "overflow-x" | "overflow-y" | "visibility" => "visible",
        "box-sizing" => "content-box",
        "text-align" => "start",
        "flex-direction" => "row",
        "flex-wrap" => "nowrap",
        "vertical-align" => "baseline",
        "list-style" | "list-style-type" => "disc",
        _ => return None,
    })
}

fn inherit_prop(st: &mut Style, p: &Style, name: &str) {
    match name {
        "color" => st.color = p.color,
        "background-color" | "background" => {
            st.bg = p.bg;
            st.bg_grad = p.bg_grad;
        }
        "font-weight" => st.bold = p.bold,
        "font-style" => st.italic = p.italic,
        "font" => {
            st.bold = p.bold;
            st.italic = p.italic;
            st.font_size = p.font_size;
        }
        "font-size" => st.font_size = p.font_size,
        "text-decoration" | "text-decoration-line" => {
            st.underline = p.underline;
            st.strike = p.strike;
        }
        "text-align" => st.text_align = p.text_align,
        "white-space" => st.white_space = p.white_space,
        "text-transform" => st.transform = p.transform,
        "visibility" => st.hidden = p.hidden,
        "list-style" | "list-style-type" => st.list_style = p.list_style,
        "display" => st.display = p.display,
        "width" => st.width = p.width.clone(),
        "height" => st.height = p.height.clone(),
        "opacity" => st.opacity = p.opacity,
        "border" => st.border = p.border,
        "margin" => st.margin = p.margin.clone(),
        "padding" => st.padding = p.padding.clone(),
        _ => {}
    }
}

const INHERITED: &[&str] = &[
    "color",
    "font-weight",
    "font-style",
    "font",
    "font-size",
    "text-align",
    "white-space",
    "text-transform",
    "visibility",
    "list-style",
    "list-style-type",
];

pub fn apply(st: &mut Style, parent: Option<&Style>, name: &str, value: &str, vp: &Viewport) {
    let v = value.trim();
    let lv = v.to_ascii_lowercase();
    let lv = lv.as_str();
    match lv {
        "inherit" => {
            if let Some(p) = parent {
                inherit_prop(st, p, name);
            }
            return;
        }
        "unset" | "initial" | "revert" | "revert-layer" => {
            if lv == "revert" || lv == "revert-layer" {
                return;
            }
            if lv == "unset" && INHERITED.contains(&name) {
                if let Some(p) = parent {
                    inherit_prop(st, p, name);
                }
                return;
            }
            if name == "color" {
                st.color = if vp.dark { Color::rgb(230, 230, 230) } else { Color::rgb(0, 0, 0) };
            } else if let Some(iv) = initial_value(name) {
                apply(st, parent, name, iv, vp);
            }
            return;
        }
        _ => {}
    }
    let side = |n: &str| -> Option<usize> {
        Some(match n {
            "top" | "block-start" => 0,
            "right" | "inline-end" => 1,
            "bottom" | "block-end" => 2,
            "left" | "inline-start" => 3,
            _ => return None,
        })
    };
    match name {
        "display" => {
            if let Some(d) = parse_display(lv) {
                st.display = d;
            }
        }
        "position" => {
            st.position = match lv {
                "static" => Position::Static,
                "relative" => Position::Relative,
                "absolute" => Position::Absolute,
                "fixed" => Position::Fixed,
                "sticky" | "-webkit-sticky" => Position::Sticky,
                _ => return,
            }
        }
        "float" => {
            st.float = match lv {
                "left" | "inline-start" => Float::Left,
                "right" | "inline-end" => Float::Right,
                "none" => Float::None,
                _ => return,
            }
        }
        "clear" => {
            st.clear = match lv {
                "left" | "inline-start" => Clear::Left,
                "right" | "inline-end" => Clear::Right,
                "both" => Clear::Both,
                "none" => Clear::None,
                _ => return,
            }
        }
        "width" | "inline-size" => {
            if let Some(l) = parse_len(v, vp) {
                st.width = l;
            }
        }
        "height" | "block-size" => {
            if let Some(l) = parse_len(v, vp) {
                st.height = if matches!(l, Len::Content) { Len::Auto } else { l };
            }
        }
        "min-width" | "min-inline-size" => {
            if let Some(l) = parse_len(v, vp) {
                st.min_width = if matches!(l, Len::Content) { Len::Auto } else { l };
            }
        }
        "min-height" | "min-block-size" => {
            if let Some(l) = parse_len(v, vp) {
                st.min_height = if matches!(l, Len::Content) { Len::Auto } else { l };
            }
        }
        "max-width" | "max-inline-size" => {
            if lv == "none" {
                st.max_width = Len::Auto;
            } else if let Some(l) = parse_len(v, vp) {
                st.max_width = if matches!(l, Len::Content) { Len::Auto } else { l };
            }
        }
        "max-height" | "max-block-size" => {
            if lv == "none" {
                st.max_height = Len::Auto;
            } else if let Some(l) = parse_len(v, vp) {
                st.max_height = if matches!(l, Len::Content) { Len::Auto } else { l };
            }
        }
        "margin" => {
            if let Some(e) = edges(v, vp, true) {
                st.margin = e;
            }
        }
        "padding" => {
            if let Some(e) = edges(v, vp, false) {
                st.padding = e;
            }
        }
        "margin-inline" | "margin-block" | "padding-inline" | "padding-block" | "inset-inline" | "inset-block" => {
            if let Some((a, b)) = pair(v, vp) {
                let (i, j) = if name.ends_with("inline") { (3, 1) } else { (0, 2) };
                let arr = if name.starts_with("margin") {
                    &mut st.margin
                } else if name.starts_with("padding") {
                    &mut st.padding
                } else {
                    &mut st.inset
                };
                arr[i] = a;
                arr[j] = b;
            }
        }
        "inset" => {
            if let Some(e) = edges(v, vp, true) {
                st.inset = e;
            }
        }
        "top" | "right" | "bottom" | "left" => {
            if let (Some(i), Some(l)) = (side(name), parse_len(v, vp)) {
                st.inset[i] = l;
            }
        }
        "border" | "border-inline" | "border-block" => {
            let b = parse_border(v, st.color, vp);
            match name {
                "border-inline" => {
                    st.border[1] = b;
                    st.border[3] = b;
                }
                "border-block" => {
                    st.border[0] = b;
                    st.border[2] = b;
                }
                _ => st.border = [b; 4],
            }
        }
        "border-width" => {
            let ws: Vec<f32> = split_ws(lv).iter().filter_map(|t| border_width(t, vp)).collect();
            let idx: [usize; 4] = match ws.len() {
                1 => [0, 0, 0, 0],
                2 => [0, 1, 0, 1],
                3 => [0, 1, 2, 1],
                4 => [0, 1, 2, 3],
                _ => return,
            };
            for i in 0..4 {
                st.border[i].width = ws[idx[i]];
            }
        }
        "border-style" => {
            let ss: Vec<BorderStyle> = split_ws(lv).iter().filter_map(|t| border_style(t)).collect();
            let idx: [usize; 4] = match ss.len() {
                1 => [0, 0, 0, 0],
                2 => [0, 1, 0, 1],
                3 => [0, 1, 2, 1],
                4 => [0, 1, 2, 3],
                _ => return,
            };
            for i in 0..4 {
                st.border[i].style = ss[idx[i]];
            }
        }
        "border-color" => {
            let cur = st.color;
            let cs: Vec<Color> = split_ws(v).iter().filter_map(|t| col(t, cur, vp)).collect();
            let idx: [usize; 4] = match cs.len() {
                1 => [0, 0, 0, 0],
                2 => [0, 1, 0, 1],
                3 => [0, 1, 2, 1],
                4 => [0, 1, 2, 3],
                _ => return,
            };
            for i in 0..4 {
                st.border[i].color = Some(cs[idx[i]]);
            }
        }
        "border-radius" | "border-top-left-radius" | "border-top-right-radius" | "border-bottom-left-radius"
        | "border-bottom-right-radius" => {
            st.radius = split_ws(lv).iter().any(|t| parse_len(t, vp).and_then(|l| l.px(Some(100.0))).is_some_and(|p| p >= 3.0));
        }
        "box-sizing" => st.border_box = lv == "border-box",
        "z-index" => st.z_index = lv.parse().unwrap_or(0),
        "color" => {
            if let Some(c) = col(v, st.color, vp) {
                st.color = c;
            }
        }
        "background-color" => {
            if let Some(c) = col(v, st.color, vp) {
                st.bg = c;
            }
        }
        "background" => {
            let mut bg = Color::TRANSPARENT;
            let mut grad = None;
            for layer in split_top(v, ',') {
                for tok in split_ws(layer) {
                    if tok.to_ascii_lowercase().contains("gradient(") {
                        if grad.is_none() {
                            grad = gradient_color(tok, st.color, vp);
                        }
                    } else if let Some(c) = col(tok, st.color, vp) {
                        bg = c;
                    }
                }
            }
            st.bg = bg;
            st.bg_grad = grad;
        }
        "background-image" => {
            if lv.contains("gradient(") {
                st.bg_grad = gradient_color(v, st.color, vp);
            } else {
                st.bg_grad = None;
            }
        }
        "font-weight" => {
            st.bold = match lv {
                "bold" | "bolder" => true,
                "normal" | "lighter" => false,
                _ => match lv.parse::<f32>() {
                    Ok(n) => n >= 600.0,
                    Err(_) => return,
                },
            }
        }
        "font-style" => st.italic = lv == "italic" || lv.starts_with("oblique"),
        "font-size" => {
            let parent_size = parent.map(|p| p.font_size).unwrap_or(16.0);
            st.font_size = match lv {
                "xx-small" => 9.0,
                "x-small" => 10.0,
                "small" => 13.0,
                "medium" => 16.0,
                "large" => 18.0,
                "x-large" => 24.0,
                "xx-large" | "xxx-large" => 32.0,
                "smaller" => parent_size * 0.83,
                "larger" => parent_size * 1.2,
                _ => {
                    if let Some((n, unit)) = split_num(lv) {
                        match unit {
                            "em" => parent_size * n,
                            "%" => parent_size * n / 100.0,
                            _ => match parse_len(lv, vp).and_then(|l| l.px(Some(parent_size))) {
                                Some(p) => p,
                                None => return,
                            },
                        }
                    } else {
                        match parse_len(lv, vp).and_then(|l| l.px(Some(parent_size))) {
                            Some(p) => p,
                            None => return,
                        }
                    }
                }
            };
        }
        "font" => {
            st.bold = false;
            st.italic = false;
            for tok in split_ws(lv) {
                match tok {
                    "italic" | "oblique" => st.italic = true,
                    "bold" | "bolder" => st.bold = true,
                    _ => {
                        if let Ok(n) = tok.parse::<f32>() {
                            st.bold = n >= 600.0;
                        } else if tok.contains('/') || split_num(tok).is_some() {
                            let size = tok.split('/').next().unwrap_or(tok).to_string();
                            apply(st, parent, "font-size", &size, vp);
                            break;
                        }
                    }
                }
            }
        }
        "text-decoration" | "text-decoration-line" => {
            if lv.contains("none") {
                st.underline = false;
                st.strike = false;
            }
            if lv.contains("underline") {
                st.underline = true;
            }
            if lv.contains("line-through") {
                st.strike = true;
            }
        }
        "text-align" => {
            st.text_align = match lv {
                "left" | "start" | "justify" => Align::Start,
                "center" | "-webkit-center" | "-moz-center" => Align::Center,
                "right" | "end" => Align::Right,
                _ => return,
            }
        }
        "white-space" | "white-space-collapse" => {
            st.white_space = match lv {
                "normal" | "collapse" => WhiteSpace::Normal,
                "nowrap" => WhiteSpace::Nowrap,
                "pre" | "preserve" => WhiteSpace::Pre,
                "pre-wrap" | "break-spaces" => WhiteSpace::PreWrap,
                "pre-line" | "preserve-breaks" => WhiteSpace::PreLine,
                _ => return,
            }
        }
        "text-wrap" | "text-wrap-mode" => {
            if lv == "nowrap" {
                st.white_space = WhiteSpace::Nowrap;
            }
        }
        "text-transform" => {
            st.transform = match lv {
                "uppercase" => Transform::Upper,
                "lowercase" => Transform::Lower,
                "capitalize" => Transform::Capitalize,
                _ => Transform::None,
            }
        }
        "visibility" => st.hidden = lv == "hidden" || lv == "collapse",
        "opacity" => {
            if let Some((n, unit)) = split_num(lv) {
                st.opacity = if unit == "%" { n / 100.0 } else { n }.clamp(0.0, 1.0);
            }
        }
        "overflow" => {
            let parts = split_ws(lv);
            if let Some(a) = parts.first().and_then(|t| overflow(t)) {
                st.overflow_x = a;
                st.overflow_y = parts.get(1).and_then(|t| overflow(t)).unwrap_or(a);
            }
        }
        "overflow-x" => {
            if let Some(o) = overflow(lv) {
                st.overflow_x = o;
            }
        }
        "overflow-y" => {
            if let Some(o) = overflow(lv) {
                st.overflow_y = o;
            }
        }
        "list-style" | "list-style-type" => {
            for tok in split_ws(lv) {
                if let Some(l) = list_style(tok) {
                    st.list_style = l;
                }
            }
        }
        "vertical-align" => {
            st.valign = match lv {
                "top" | "text-top" => VAlign::Top,
                "middle" => VAlign::Middle,
                "bottom" | "text-bottom" => VAlign::Bottom,
                _ => VAlign::Baseline,
            }
        }
        "flex-direction" => {
            st.flex_dir = match lv {
                "row" => FlexDir::Row,
                "row-reverse" => FlexDir::RowReverse,
                "column" => FlexDir::Column,
                "column-reverse" => FlexDir::ColumnReverse,
                _ => return,
            }
        }
        "flex-wrap" => st.flex_wrap = lv.starts_with("wrap"),
        "flex-flow" => {
            for tok in split_ws(lv) {
                match tok {
                    "row" => st.flex_dir = FlexDir::Row,
                    "row-reverse" => st.flex_dir = FlexDir::RowReverse,
                    "column" => st.flex_dir = FlexDir::Column,
                    "column-reverse" => st.flex_dir = FlexDir::ColumnReverse,
                    "wrap" | "wrap-reverse" => st.flex_wrap = true,
                    "nowrap" => st.flex_wrap = false,
                    _ => {}
                }
            }
        }
        "justify-content" => {
            if let Some(j) = justify(lv) {
                st.justify = j;
            }
        }
        "align-items" => {
            if let Some(a) = align_items(lv) {
                st.align_items = a;
            }
        }
        "align-self" => st.align_self = align_items(lv).filter(|_| lv != "auto" && lv != "normal"),
        "place-items" => {
            if let Some(a) = split_ws(lv).first().and_then(|t| align_items(t)) {
                st.align_items = a;
            }
        }
        "place-content" => {
            if let Some(j) = split_ws(lv).last().and_then(|t| justify(t)) {
                st.justify = j;
            }
        }
        "place-self" => st.align_self = split_ws(lv).first().and_then(|t| align_items(t)),
        "flex" => match lv {
            "none" => {
                st.grow = 0.0;
                st.shrink = 0.0;
                st.basis = Len::Auto;
            }
            "auto" => {
                st.grow = 1.0;
                st.shrink = 1.0;
                st.basis = Len::Auto;
            }
            _ => {
                let parts = split_ws(lv);
                let mut nums = Vec::new();
                let mut basis = None;
                for p in &parts {
                    match p.parse::<f32>() {
                        Ok(n) if nums.len() < 2 => nums.push(n),
                        _ => basis = parse_len(p, vp),
                    }
                }
                if nums.is_empty() && basis.is_none() {
                    return;
                }
                st.grow = nums.first().copied().unwrap_or(1.0);
                st.shrink = nums.get(1).copied().unwrap_or(1.0);
                st.basis = basis.unwrap_or(Len::Px(0.0));
            }
        },
        "flex-grow" | "-webkit-box-flex" => st.grow = lv.parse().unwrap_or(st.grow),
        "flex-shrink" => st.shrink = lv.parse().unwrap_or(st.shrink),
        "flex-basis" => {
            if lv == "content" {
                st.basis = Len::Content;
            } else if let Some(l) = parse_len(v, vp) {
                st.basis = l;
            }
        }
        "order" => st.order = lv.parse().unwrap_or(0),
        "gap" | "grid-gap" => {
            if let Some((a, b)) = pair(v, vp) {
                st.gap = [a, b];
            }
        }
        "row-gap" | "grid-row-gap" => {
            if let Some(l) = parse_len(v, vp) {
                st.gap[0] = l;
            }
        }
        "column-gap" | "grid-column-gap" => {
            if let Some(l) = parse_len(v, vp) {
                st.gap[1] = l;
            }
        }
        "grid-template-columns" => st.grid_cols = tracks(v, vp),
        "grid-template-areas" => {
            if lv == "none" {
                st.grid_areas = None;
            } else {
                let rows: Vec<Vec<String>> = split_ws(lv)
                    .iter()
                    .filter(|t| t.len() >= 2 && (t.starts_with('"') || t.starts_with('\'')))
                    .map(|t| t[1..t.len() - 1].split_whitespace().map(|s| s.to_string()).collect())
                    .collect();
                st.grid_areas = if rows.is_empty() { None } else { Some(Rc::new(rows)) };
            }
        }
        "grid-column" => st.grid_col = grid_pair(lv),
        "grid-column-start" => st.grid_col.0 = grid_line(lv),
        "grid-column-end" => st.grid_col.1 = grid_line(lv),
        "grid-row" => st.grid_row = grid_pair(lv),
        "grid-row-start" => st.grid_row.0 = grid_line(lv),
        "grid-row-end" => st.grid_row.1 = grid_line(lv),
        "grid-area" => {
            let parts: Vec<&str> = lv.split('/').map(|s| s.trim()).collect();
            if parts.len() == 1 {
                st.grid_area = if lv == "auto" { None } else { Some(Rc::from(parts[0])) };
            } else {
                st.grid_row.0 = grid_line(parts[0]);
                st.grid_col.0 = grid_line(parts[1]);
                st.grid_row.1 = parts.get(2).map(|p| grid_line(p)).unwrap_or(GridLine::Auto);
                st.grid_col.1 = parts.get(3).map(|p| grid_line(p)).unwrap_or(GridLine::Auto);
            }
        }
        "content" => {
            if let Some(c) = parse_content(v) {
                st.content = c.map(|s| Rc::from(s.as_str()));
            }
        }
        "color-scheme" => st.scheme_dark = lv.contains("dark"),
        "caption-side" => st.caption_bottom = lv == "bottom",
        "translate" => {
            if lv == "none" {
                st.translate = [Len::Px(0.0), Len::Px(0.0)];
            } else if let Some((a, b)) = pair(v, vp) {
                let single = split_ws(v).len() == 1;
                st.translate = [a, if single { Len::Px(0.0) } else { b }];
            }
        }
        "transform" | "-webkit-transform" => {
            st.translate = [Len::Px(0.0), Len::Px(0.0)];
            for f in split_ws(lv) {
                let Some(open) = f.find('(') else {
                    continue;
                };
                let name = &f[..open];
                let inner = f[open + 1..].strip_suffix(')').unwrap_or(&f[open + 1..]);
                let args: Vec<&str> = split_top(inner, ',').iter().map(|a| a.trim()).collect();
                let len = |i: usize| args.get(i).and_then(|a| parse_len(a, vp)).unwrap_or(Len::Px(0.0));
                match name {
                    "translate" | "translate3d" => st.translate = [len(0), len(1)],
                    "translatex" => st.translate[0] = len(0),
                    "translatey" => st.translate[1] = len(0),
                    "scale" | "scalex" | "scaley" | "scale3d" => {
                        if args.first().and_then(|a| a.parse::<f32>().ok()).is_some_and(|n| n == 0.0) {
                            st.opacity = 0.0;
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {
            if let Some(rest) = name.strip_prefix("margin-") {
                if let (Some(i), Some(l)) = (side(rest), parse_len(v, vp)) {
                    st.margin[i] = l;
                }
            } else if let Some(rest) = name.strip_prefix("padding-") {
                if let (Some(i), Some(l)) = (side(rest), parse_len(v, vp)) {
                    if !matches!(l, Len::Auto | Len::Content) {
                        st.padding[i] = l;
                    }
                }
            } else if let Some(rest) = name.strip_prefix("inset-") {
                if let (Some(i), Some(l)) = (side(rest), parse_len(v, vp)) {
                    st.inset[i] = l;
                }
            } else if let Some(rest) = name.strip_prefix("border-") {
                let (side_name, prop) = if let Some(s) = rest.strip_suffix("-width") {
                    (s, "width")
                } else if let Some(s) = rest.strip_suffix("-style") {
                    (s, "style")
                } else if let Some(s) = rest.strip_suffix("-color") {
                    (s, "color")
                } else {
                    (rest, "")
                };
                let Some(i) = side(side_name) else {
                    return;
                };
                match prop {
                    "width" => {
                        if let Some(w) = border_width(lv, vp) {
                            st.border[i].width = w;
                        }
                    }
                    "style" => {
                        if let Some(s) = border_style(lv) {
                            st.border[i].style = s;
                        }
                    }
                    "color" => {
                        if let Some(c) = col(v, st.color, vp) {
                            st.border[i].color = Some(c);
                        }
                    }
                    _ => st.border[i] = parse_border(v, st.color, vp),
                }
            }
        }
    }
}

fn subst_vars(v: &str, vars: &HashMap<String, String>, depth: u32) -> Option<String> {
    if depth > 12 {
        return None;
    }
    let mut out = String::new();
    let mut rest = v;
    loop {
        let Some(pos) = rest.find("var(") else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 4..];
        let mut depth_p = 1;
        let mut end = None;
        for (i, c) in after.char_indices() {
            if c == '(' {
                depth_p += 1;
            } else if c == ')' {
                depth_p -= 1;
                if depth_p == 0 {
                    end = Some(i);
                    break;
                }
            }
        }
        let end = end?;
        let inner = &after[..end];
        let (name, fallback) = match inner.find(',') {
            Some(p) => (&inner[..p], Some(&inner[p + 1..])),
            None => (inner, None),
        };
        let rep = match vars.get(name.trim()) {
            Some(val) => subst_vars(val, vars, depth + 1),
            None => None,
        };
        let rep = match rep {
            Some(r) => r,
            None => subst_vars(fallback?, vars, depth + 1)?,
        };
        out.push_str(&rep);
        rest = &after[end + 1..];
    }
    Some(out)
}

fn hints(doc: &Document, node: NodeId, el: &Element, st: &mut Style, vp: &Viewport) {
    let get = |n: &str| el.attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
    let dim = |v: &str| -> Option<Len> {
        let v = v.trim();
        if let Some(p) = v.strip_suffix('%') {
            p.trim().parse::<f32>().ok().map(Len::Pct)
        } else {
            v.trim_end_matches("px").parse::<f32>().ok().map(Len::Px)
        }
    };
    let tag = el.tag.as_str();
    if matches!(tag, "img" | "object" | "table" | "td" | "th" | "col" | "iframe" | "video" | "hr" | "canvas" | "svg") {
        if let Some(l) = get("width").and_then(dim) {
            st.width = l;
        }
    }
    if matches!(tag, "img" | "object" | "td" | "th" | "iframe" | "video" | "canvas" | "svg") {
        if let Some(l) = get("height").and_then(dim) {
            st.height = l;
        }
    }
    if matches!(tag, "body" | "table" | "tr" | "td" | "th" | "thead" | "tbody" | "tfoot") {
        if let Some(c) = get("bgcolor").and_then(|v| legacy_color(v, vp)) {
            st.bg = c;
        }
    }
    if tag == "body" {
        if let Some(c) = get("text").and_then(|v| legacy_color(v, vp)) {
            st.color = c;
        }
    }
    if tag == "font" {
        if let Some(c) = get("color").and_then(|v| legacy_color(v, vp)) {
            st.color = c;
        }
    }
    if let Some(a) = get("align") {
        let a = a.to_ascii_lowercase();
        match tag {
            "table" => {
                if a == "center" {
                    st.margin[1] = Len::Auto;
                    st.margin[3] = Len::Auto;
                }
            }
            "img" => match a.as_str() {
                "left" => st.float = Float::Left,
                "right" => st.float = Float::Right,
                _ => {}
            },
            _ => match a.as_str() {
                "center" | "middle" => st.text_align = Align::Center,
                "right" => st.text_align = Align::Right,
                "left" => st.text_align = Align::Start,
                _ => {}
            },
        }
    }
    if matches!(tag, "td" | "th" | "tr") {
        match get("valign").map(|v| v.to_ascii_lowercase()).as_deref() {
            Some("middle") => st.valign = VAlign::Middle,
            Some("bottom") => st.valign = VAlign::Bottom,
            Some("top") => st.valign = VAlign::Top,
            _ => {}
        }
    }
    if matches!(tag, "td" | "th") {
        if get("nowrap").is_some() {
            st.white_space = WhiteSpace::Nowrap;
        }
        if let Some(t) = doc.ancestor_tag(node, "table") {
            if doc.attr(t, "border").is_some_and(|b| b.trim() != "0") {
                st.border = [Border { width: 1.0, style: BorderStyle::Solid, color: Some(Color::rgb(128, 128, 128)) }; 4];
            }
            if let Some(p) = doc.attr(t, "cellpadding").and_then(|v| v.trim().parse::<f32>().ok()) {
                st.padding = [Len::Px(p), Len::Px(p), Len::Px(p), Len::Px(p)];
            }
        }
    }
    if matches!(tag, "ol" | "ul" | "li") {
        match get("type") {
            Some("1") => st.list_style = ListStyle::Decimal,
            Some("a") => st.list_style = ListStyle::LowerAlpha,
            Some("A") => st.list_style = ListStyle::UpperAlpha,
            Some("i") => st.list_style = ListStyle::LowerRoman,
            Some("I") => st.list_style = ListStyle::UpperRoman,
            Some("disc") => st.list_style = ListStyle::Disc,
            Some("circle") => st.list_style = ListStyle::Circle,
            Some("square") => st.list_style = ListStyle::Square,
            _ => {}
        }
    }
}

fn legacy_color(v: &str, vp: &Viewport) -> Option<Color> {
    let v = v.trim();
    if let Some(CVal::Color(c)) = parse_color(v, vp) {
        return Some(c);
    }
    if v.len() == 6 && v.chars().all(|c| c.is_ascii_hexdigit()) {
        if let Some(CVal::Color(c)) = parse_color(&format!("#{}", v), vp) {
            return Some(c);
        }
    }
    None
}

const UA_CSS: &str = r#"
html, body, div, p, h1, h2, h3, h4, h5, h6, ul, ol, dl, dt, dd, blockquote, pre, form, fieldset, legend,
address, article, aside, footer, header, hgroup, main, nav, section, figure, figcaption, details, summary,
center, dir, menu, hr, search, optgroup, listing, plaintext, xmp { display: block }
head, script, style, template, title, meta, link, base, datalist, param, source, track, area, noembed,
noframes, rp, canvas, object, embed, map { display: none }
object[type^="image/" i] { display: inline-block }
math[display=block], .katex-display { display: block; text-align: center }
[hidden] { display: none }
dialog:not([open]) { display: none }
dialog { display: block }
details:not([open]) > *:not(summary) { display: none }
input[type=hidden] { display: none }
body { margin: 8px }
p, dl, pre, ul, ol, menu, dir, blockquote, figure, h1, h2, h3, h4, h5, h6 { margin-top: 1em; margin-bottom: 1em }
blockquote, figure { margin-left: 40px; margin-right: 40px }
ul, ol, menu, dir { padding-left: 40px }
ul ul, ul ol, ol ul, ol ol { margin-top: 0; margin-bottom: 0 }
li { display: list-item }
ul, menu, dir { list-style-type: disc }
ol { list-style-type: decimal }
ul ul, ol ul { list-style-type: circle }
ul ul ul, ol ul ul, ul ol ul, ol ol ul { list-style-type: square }
dd { margin-left: 40px }
b, strong, th, h1, h2, h3, h4, h5, h6 { font-weight: bold }
h1 { font-size: 2em }
h2 { font-size: 1.5em }
h3 { font-size: 1.17em }
h5 { font-size: 0.83em }
h6 { font-size: 0.67em }
small { font-size: smaller }
big { font-size: larger }
i, em, cite, var, dfn, address { font-style: italic }
u, ins { text-decoration: underline }
s, strike, del { text-decoration: line-through }
a:link { color: #0000ee; text-decoration: underline }
pre, listing, plaintext, xmp, textarea { white-space: pre }
mark { background-color: #ffff00; color: #000000 }
center { text-align: center }
hr { border-top: 1px solid #888888 }
table { display: table }
thead { display: table-header-group }
tbody { display: table-row-group }
tfoot { display: table-footer-group }
tr { display: table-row }
td, th { display: table-cell }
caption { display: table-caption; text-align: center }
col, colgroup { display: table-column }
th { text-align: center }
center > table { margin-left: auto; margin-right: auto }
img, svg, video, iframe, input, button, select, textarea, audio, meter, progress { display: inline-block }
fieldset { border: 1px solid #888888; padding: 0 12px; margin: 0 2px }
nobr { white-space: nowrap }
.material-icons, .material-icons-outlined, .material-symbols-outlined, .material-symbols-rounded, .material-symbols-sharp { display: none }
q::before { content: "\201C" }
q::after { content: "\201D" }
"#;

const UA_QUIRKS: &str = "table { text-align: start; white-space: normal; font-weight: normal; font-style: normal }";

const UA_DARK: &str = "a:link { color: #8ab4f8 } mark { background-color: #665c00; color: #ffffff }";

struct Entry {
    sel: Selector,
    decls: Arc<Vec<Decl>>,
    order: u32,
    author: bool,
}

pub struct Engine {
    entries: Vec<Entry>,
    by_id: HashMap<String, Vec<u32>>,
    by_class: HashMap<String, Vec<u32>>,
    by_tag: HashMap<String, Vec<u32>>,
    universal: Vec<u32>,
    has_pseudo: bool,
    pub vp: Viewport,
    pub fg: Color,
    pub bg: Color,
}

pub struct StyleMap {
    pub styles: Vec<Option<Rc<Style>>>,
    pub pseudo: HashMap<(NodeId, PseudoEl), Rc<Style>>,
}

impl Engine {
    pub fn new(author: &[Rule], vp: Viewport, dark_canvas: bool, quirks: bool) -> Engine {
        let mut e = Engine {
            entries: Vec::new(),
            by_id: HashMap::new(),
            by_class: HashMap::new(),
            by_tag: HashMap::new(),
            universal: Vec::new(),
            has_pseudo: false,
            vp,
            fg: if dark_canvas { Color::rgb(230, 230, 230) } else { Color::rgb(0, 0, 0) },
            bg: if dark_canvas { Color::rgb(18, 18, 18) } else { Color::rgb(255, 255, 255) },
        };
        let ua = css::parse_sheet(UA_CSS, "");
        e.add(&ua.rules, false);
        if quirks {
            let q = css::parse_sheet(UA_QUIRKS, "");
            e.add(&q.rules, false);
        }
        if dark_canvas {
            let d = css::parse_sheet(UA_DARK, "");
            e.add(&d.rules, false);
        }
        e.add(author, true);
        e
    }

    fn add(&mut self, rules: &[Rule], author: bool) {
        let mut cache: HashMap<String, bool> = HashMap::new();
        for r in rules {
            if let Some(conds) = &r.conds {
                let vp = self.vp;
                let ok = conds.iter().all(|c| *cache.entry(c.clone()).or_insert_with(|| css::media_matches(c, &vp)));
                if !ok {
                    continue;
                }
            }
            for sel in &r.selectors {
                let idx = self.entries.len() as u32;
                let subject = &sel.compounds[0];
                if sel.pseudo_el.is_some() {
                    self.has_pseudo = true;
                }
                if let Some(id) = &subject.id {
                    self.by_id.entry(id.clone()).or_default().push(idx);
                } else if let Some(c) = subject.classes.first() {
                    self.by_class.entry(c.clone()).or_default().push(idx);
                } else if let Some(t) = &subject.tag {
                    self.by_tag.entry(t.clone()).or_default().push(idx);
                } else {
                    self.universal.push(idx);
                }
                self.entries.push(Entry { sel: sel.clone(), decls: r.decls.clone(), order: idx, author });
            }
        }
    }

    pub fn compute(
        &self,
        doc: &Document,
        node: NodeId,
        parent: Option<&Style>,
        pseudo: Option<PseudoEl>,
    ) -> Option<Style> {
        let el = doc.el(node)?;
        let mut cand: Vec<u32> = Vec::new();
        if let Some(id) = &el.id {
            if let Some(v) = self.by_id.get(id) {
                cand.extend(v);
            }
        }
        for c in &el.classes {
            if let Some(v) = self.by_class.get(c) {
                cand.extend(v);
            }
        }
        if let Some(v) = self.by_tag.get(&el.tag) {
            cand.extend(v);
        }
        cand.extend(&self.universal);
        cand.sort_unstable();
        cand.dedup();
        let mut matched: Vec<(bool, u32, u32, u32)> = Vec::new();
        for &i in &cand {
            let e = &self.entries[i as usize];
            if e.sel.pseudo_el != pseudo {
                continue;
            }
            if selector::matches(doc, node, &e.sel) {
                matched.push((e.author, e.sel.spec, e.order, i));
            }
        }
        if pseudo.is_some() && matched.is_empty() {
            return None;
        }
        matched.sort_unstable();
        let mut st = match parent {
            Some(p) => Style::inherit(p),
            None => Style { color: self.fg, ..Style::initial() },
        };
        let inline: Vec<Decl> = if pseudo.is_none() {
            el.attrs.iter().find(|(k, _)| k == "style").map(|(_, v)| css::parse_decls(v)).unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut vars: Option<HashMap<String, String>> = None;
        for important in [false, true] {
            for m in &matched {
                for d in self.entries[m.3 as usize].decls.iter() {
                    if d.important == important && d.name.starts_with("--") {
                        vars.get_or_insert_with(|| (*st.vars).clone()).insert(d.name.clone(), d.value.clone());
                    }
                }
            }
            for d in &inline {
                if d.important == important && d.name.starts_with("--") {
                    vars.get_or_insert_with(|| (*st.vars).clone()).insert(d.name.clone(), d.value.clone());
                }
            }
        }
        if let Some(v) = vars {
            st.vars = Rc::new(v);
        }
        let vp = self.vp;
        let ap = |st: &mut Style, d: &Decl| {
            if d.name.starts_with("--") {
                return;
            }
            if d.value.contains("var(") {
                let vars = st.vars.clone();
                if let Some(v) = subst_vars(&d.value, &vars, 0) {
                    apply(st, parent, &d.name, &v, &vp);
                }
            } else {
                apply(st, parent, &d.name, &d.value, &vp);
            }
        };
        for m in matched.iter().filter(|m| !m.0) {
            for d in self.entries[m.3 as usize].decls.iter().filter(|d| !d.important) {
                ap(&mut st, d);
            }
        }
        if pseudo.is_none() {
            hints(doc, node, el, &mut st, &vp);
        }
        for m in matched.iter().filter(|m| m.0) {
            for d in self.entries[m.3 as usize].decls.iter().filter(|d| !d.important) {
                ap(&mut st, d);
            }
        }
        for d in inline.iter().filter(|d| !d.important) {
            ap(&mut st, d);
        }
        for m in matched.iter().filter(|m| m.0) {
            for d in self.entries[m.3 as usize].decls.iter().filter(|d| d.important) {
                ap(&mut st, d);
            }
        }
        for d in inline.iter().filter(|d| d.important) {
            ap(&mut st, d);
        }
        if pseudo.is_some() {
            st.content.as_ref()?;
        }
        if st.grid_cols == GridTemplate::Subgrid {
            if let Some(grid) = parent.filter(|s| matches!(s.display, Display::Grid | Display::InlineGrid)) {
                if st.gap[1].is_auto() {
                    st.gap[1] = grid.gap[1].clone();
                }
                // Full-width subgrids can reuse the parent's column definitions.
                if matches!(st.grid_col, (GridLine::Line(1), GridLine::Line(-1))) {
                    st.grid_cols = grid.grid_cols.clone();
                }
            }
        }
        if matches!(st.position, Position::Absolute | Position::Fixed) || st.float != Float::None {
            st.display = blockify(st.display);
        }
        if parent.is_none() && st.display != Display::None {
            st.display = Display::Block;
        }
        Some(st)
    }

    pub fn compute_all(&self, doc: &Document) -> StyleMap {
        let mut map = StyleMap { styles: vec![None; doc.nodes.len()], pseudo: HashMap::new() };
        self.walk(doc, 0, None, &mut map);
        map
    }

    fn walk(&self, doc: &Document, node: NodeId, parent: Option<Rc<Style>>, map: &mut StyleMap) {
        let mut cur = parent.clone();
        if let NodeData::Element(_) = &doc.nodes[node].data {
            let Some(st) = self.compute(doc, node, parent.as_deref(), None) else {
                return;
            };
            let st = Rc::new(st);
            map.styles[node] = Some(st.clone());
            if st.display == Display::None {
                return;
            }
            if self.has_pseudo {
                for pe in [PseudoEl::Before, PseudoEl::After] {
                    if let Some(ps) = self.compute(doc, node, Some(&*st), Some(pe)) {
                        if ps.display != Display::None {
                            map.pseudo.insert((node, pe), Rc::new(ps));
                        }
                    }
                }
            }
            cur = Some(st);
        }
        for &c in &doc.nodes[node].children {
            self.walk(doc, c, cur.clone(), map);
        }
    }
}
