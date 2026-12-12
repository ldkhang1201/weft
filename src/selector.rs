use crate::dom::{Document, NodeId};
use crate::values::split_top;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Comb {
    Descendant,
    Child,
    Adjacent,
    Sibling,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PseudoEl {
    Before,
    After,
}

#[derive(Clone, Debug)]
pub struct AttrSel {
    pub name: String,
    pub op: u8,
    pub value: String,
    pub ci: bool,
}

#[derive(Clone, Debug)]
pub enum Pseudo {
    FirstChild,
    LastChild,
    OnlyChild,
    Nth { a: i32, b: i32, last: bool, of_type: bool },
    FirstOfType,
    LastOfType,
    OnlyOfType,
    Not(Vec<Selector>),
    Is(Vec<Selector>),
    Root,
    Empty,
    Link,
    Checked,
    Disabled,
    Enabled,
    Never,
    Always,
}

#[derive(Clone, Debug, Default)]
pub struct Compound {
    pub tag: Option<String>,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub attrs: Vec<AttrSel>,
    pub pseudos: Vec<Pseudo>,
}

#[derive(Clone, Debug)]
pub struct Selector {
    pub compounds: Vec<Compound>,
    pub combs: Vec<Comb>,
    pub spec: u32,
    pub pseudo_el: Option<PseudoEl>,
}

fn ident(cs: &[char], i: &mut usize) -> Option<String> {
    let mut out = String::new();
    while *i < cs.len() {
        let c = cs[*i];
        if c.is_alphanumeric() || c == '-' || c == '_' || (c as u32) >= 0x80 {
            out.push(c);
            *i += 1;
        } else if c == '\\' && *i + 1 < cs.len() {
            *i += 1;
            if cs[*i].is_ascii_hexdigit() {
                let mut v = 0u32;
                let mut n = 0;
                while *i < cs.len() && n < 6 && cs[*i].is_ascii_hexdigit() {
                    v = v * 16 + cs[*i].to_digit(16).unwrap();
                    *i += 1;
                    n += 1;
                }
                if *i < cs.len() && cs[*i].is_whitespace() {
                    *i += 1;
                }
                out.push(char::from_u32(v).unwrap_or('\u{fffd}'));
            } else {
                out.push(cs[*i]);
                *i += 1;
            }
        } else {
            break;
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn skip_ws(cs: &[char], i: &mut usize) -> bool {
    let st = *i;
    while *i < cs.len() && cs[*i].is_whitespace() {
        *i += 1;
    }
    *i > st
}

fn parens(cs: &[char], i: &mut usize) -> Option<String> {
    if *i >= cs.len() || cs[*i] != '(' {
        return None;
    }
    let mut depth = 0;
    let st = *i + 1;
    while *i < cs.len() {
        match cs[*i] {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    let s: String = cs[st..*i].iter().collect();
                    *i += 1;
                    return Some(s);
                }
            }
            _ => {}
        }
        *i += 1;
    }
    None
}

fn nth(arg: &str) -> Option<(i32, i32)> {
    let s = arg.to_ascii_lowercase();
    let s = match s.find(" of ") {
        Some(p) => s[..p].to_string(),
        None => s,
    };
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    match s.as_str() {
        "odd" => return Some((2, 1)),
        "even" => return Some((2, 0)),
        _ => {}
    }
    if let Some(p) = s.find('n') {
        let a = match &s[..p] {
            "" | "+" => 1,
            "-" => -1,
            x => x.parse().ok()?,
        };
        let rest = &s[p + 1..];
        let b = if rest.is_empty() { 0 } else { rest.trim_start_matches('+').parse().ok()? };
        Some((a, b))
    } else {
        Some((0, s.parse().ok()?))
    }
}

fn max_spec(list: &[Selector]) -> u32 {
    list.iter().map(|s| s.spec).max().unwrap_or(0)
}

fn attr(cs: &[char], i: &mut usize) -> Option<AttrSel> {
    *i += 1;
    skip_ws(cs, i);
    let mut name = ident(cs, i)?.to_ascii_lowercase();
    if *i < cs.len() && cs[*i] == '|' && *i + 1 < cs.len() && cs[*i + 1] != '=' {
        *i += 1;
        name = ident(cs, i)?.to_ascii_lowercase();
    }
    skip_ws(cs, i);
    if *i >= cs.len() {
        return None;
    }
    if cs[*i] == ']' {
        *i += 1;
        return Some(AttrSel { name, op: 0, value: String::new(), ci: false });
    }
    let op = match cs[*i] {
        '=' => {
            *i += 1;
            b'='
        }
        c @ ('~' | '|' | '^' | '$' | '*') => {
            if *i + 1 >= cs.len() || cs[*i + 1] != '=' {
                return None;
            }
            *i += 2;
            c as u8
        }
        _ => return None,
    };
    skip_ws(cs, i);
    if *i >= cs.len() {
        return None;
    }
    let value = if cs[*i] == '"' || cs[*i] == '\'' {
        let q = cs[*i];
        *i += 1;
        let mut v = String::new();
        while *i < cs.len() && cs[*i] != q {
            if cs[*i] == '\\' && *i + 1 < cs.len() {
                *i += 1;
            }
            v.push(cs[*i]);
            *i += 1;
        }
        *i += 1;
        v
    } else {
        let mut v = String::new();
        while *i < cs.len() && cs[*i] != ']' && !cs[*i].is_whitespace() {
            v.push(cs[*i]);
            *i += 1;
        }
        v
    };
    skip_ws(cs, i);
    let mut ci = false;
    if *i < cs.len() && (cs[*i] == 'i' || cs[*i] == 'I' || cs[*i] == 's' || cs[*i] == 'S') {
        ci = cs[*i] == 'i' || cs[*i] == 'I';
        *i += 1;
        skip_ws(cs, i);
    }
    if *i >= cs.len() || cs[*i] != ']' {
        return None;
    }
    *i += 1;
    Some(AttrSel { name, op, value, ci })
}

fn parse_one(s: &str) -> Option<Selector> {
    let cs: Vec<char> = s.trim().chars().collect();
    if cs.is_empty() {
        return None;
    }
    let mut i = 0;
    let mut compounds: Vec<Compound> = Vec::new();
    let mut combs: Vec<Comb> = Vec::new();
    let mut spec: u32 = 0;
    let mut pseudo_el = None;
    loop {
        let mut c = Compound::default();
        let mut any = false;
        while i < cs.len() {
            match cs[i] {
                '*' => {
                    i += 1;
                    any = true;
                }
                '&' => {
                    i += 1;
                    any = true;
                }
                '#' => {
                    i += 1;
                    c.id = Some(ident(&cs, &mut i)?);
                    spec += 1 << 16;
                    any = true;
                }
                '.' => {
                    i += 1;
                    c.classes.push(ident(&cs, &mut i)?);
                    spec += 1 << 8;
                    any = true;
                }
                '[' => {
                    c.attrs.push(attr(&cs, &mut i)?);
                    spec += 1 << 8;
                    any = true;
                }
                '|' => {
                    i += 1;
                    c.tag = None;
                }
                ':' => {
                    i += 1;
                    let double = i < cs.len() && cs[i] == ':';
                    if double {
                        i += 1;
                    }
                    let name = ident(&cs, &mut i)?.to_ascii_lowercase();
                    let arg = parens(&cs, &mut i);
                    any = true;
                    if double || matches!(name.as_str(), "before" | "after" | "first-line" | "first-letter") {
                        pseudo_el = Some(match name.as_str() {
                            "before" => PseudoEl::Before,
                            "after" => PseudoEl::After,
                            _ => return None,
                        });
                        spec += 1;
                        continue;
                    }
                    let mut add = 1 << 8;
                    let p = match name.as_str() {
                        "first-child" => Pseudo::FirstChild,
                        "last-child" => Pseudo::LastChild,
                        "only-child" => Pseudo::OnlyChild,
                        "first-of-type" => Pseudo::FirstOfType,
                        "last-of-type" => Pseudo::LastOfType,
                        "only-of-type" => Pseudo::OnlyOfType,
                        "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                            let (a, b) = nth(&arg?)?;
                            Pseudo::Nth {
                                a,
                                b,
                                last: name.contains("last"),
                                of_type: name.ends_with("of-type"),
                            }
                        }
                        "not" => {
                            let list = parse_selector_list(&arg?);
                            add = max_spec(&list);
                            Pseudo::Not(list)
                        }
                        "is" | "matches" | "-webkit-any" | "-moz-any" => {
                            let list = parse_selector_list(&arg?);
                            add = max_spec(&list);
                            Pseudo::Is(list)
                        }
                        "where" => {
                            add = 0;
                            Pseudo::Is(parse_selector_list(&arg?))
                        }
                        "root" | "scope" => Pseudo::Root,
                        "empty" => Pseudo::Empty,
                        "link" | "any-link" => Pseudo::Link,
                        "checked" => Pseudo::Checked,
                        "disabled" => Pseudo::Disabled,
                        "enabled" => Pseudo::Enabled,
                        "defined" | "valid" | "optional" | "read-only" => Pseudo::Always,
                        "open" => {
                            c.attrs.push(AttrSel { name: "open".into(), op: 0, value: String::new(), ci: false });
                            continue;
                        }
                        "hover" | "active" | "focus" | "focus-visible" | "focus-within" | "visited"
                        | "target" | "target-within" | "has" | "lang" | "dir" | "indeterminate"
                        | "invalid" | "user-invalid" | "user-valid" | "placeholder-shown" | "autofill"
                        | "-webkit-autofill" | "fullscreen" | "modal" | "popover-open" | "current"
                        | "past" | "future" | "playing" | "paused" | "default" | "in-range"
                        | "out-of-range" | "required" | "read-write" | "state" => Pseudo::Never,
                        _ => return None,
                    };
                    spec += add;
                    c.pseudos.push(p);
                }
                ch if !any && (ch.is_alphabetic() || ch == '_' || ch == '-' || ch == '\\' || (ch as u32) >= 0x80) => {
                    c.tag = Some(ident(&cs, &mut i)?.to_ascii_lowercase());
                    spec += 1;
                    any = true;
                }
                _ => break,
            }
        }
        if !any {
            return None;
        }
        compounds.push(c);
        if pseudo_el.is_some() {
            skip_ws(&cs, &mut i);
            if i < cs.len() {
                return None;
            }
            break;
        }
        let had_ws = skip_ws(&cs, &mut i);
        if i >= cs.len() {
            break;
        }
        let comb = match cs[i] {
            '>' => Comb::Child,
            '+' => Comb::Adjacent,
            '~' => Comb::Sibling,
            _ if had_ws => Comb::Descendant,
            _ => return None,
        };
        if comb != Comb::Descendant {
            i += 1;
            skip_ws(&cs, &mut i);
        }
        combs.push(comb);
    }
    compounds.reverse();
    combs.reverse();
    Some(Selector { compounds, combs, spec, pseudo_el })
}

pub fn parse_selector_list(s: &str) -> Vec<Selector> {
    split_top(s, ',').iter().filter_map(|p| parse_one(p)).collect()
}

fn elem_siblings(doc: &Document, node: NodeId) -> Vec<NodeId> {
    match doc.nodes[node].parent {
        Some(p) => doc.nodes[p].children.iter().copied().filter(|&c| doc.el(c).is_some()).collect(),
        None => vec![node],
    }
}

fn index_of(doc: &Document, node: NodeId, last: bool, of_type: bool) -> i32 {
    let tag = doc.tag(node);
    let sibs = elem_siblings(doc, node);
    let it: Vec<NodeId> = if of_type { sibs.into_iter().filter(|&s| doc.tag(s) == tag).collect() } else { sibs };
    let pos = it.iter().position(|&s| s == node).unwrap_or(0) as i32;
    if last {
        it.len() as i32 - pos
    } else {
        pos + 1
    }
}

fn nth_match(a: i32, b: i32, idx: i32) -> bool {
    if a == 0 {
        return idx == b;
    }
    let d = idx - b;
    d % a == 0 && d / a >= 0
}

fn match_attr(doc: &Document, node: NodeId, a: &AttrSel) -> bool {
    let Some(v) = doc.attr(node, &a.name) else {
        return false;
    };
    if a.op == 0 {
        return true;
    }
    let (v, w) = if a.ci {
        (v.to_ascii_lowercase(), a.value.to_ascii_lowercase())
    } else {
        (v.to_string(), a.value.clone())
    };
    match a.op {
        b'=' => v == w,
        b'~' => !w.is_empty() && v.split_whitespace().any(|x| x == w),
        b'|' => v == w || v.starts_with(&format!("{}-", w)),
        b'^' => !w.is_empty() && v.starts_with(&w),
        b'$' => !w.is_empty() && v.ends_with(&w),
        b'*' => !w.is_empty() && v.contains(&w),
        _ => false,
    }
}

fn match_pseudo(doc: &Document, node: NodeId, p: &Pseudo) -> bool {
    match p {
        Pseudo::FirstChild => index_of(doc, node, false, false) == 1,
        Pseudo::LastChild => index_of(doc, node, true, false) == 1,
        Pseudo::OnlyChild => elem_siblings(doc, node).len() == 1,
        Pseudo::FirstOfType => index_of(doc, node, false, true) == 1,
        Pseudo::LastOfType => index_of(doc, node, true, true) == 1,
        Pseudo::OnlyOfType => {
            index_of(doc, node, false, true) == 1 && index_of(doc, node, true, true) == 1
        }
        Pseudo::Nth { a, b, last, of_type } => nth_match(*a, *b, index_of(doc, node, *last, *of_type)),
        Pseudo::Not(list) => !list.iter().any(|s| matches(doc, node, s)),
        Pseudo::Is(list) => list.iter().any(|s| matches(doc, node, s)),
        Pseudo::Root => doc.nodes[node].parent.is_some_and(|p| doc.el(p).is_none()),
        Pseudo::Empty => doc.nodes[node].children.iter().all(|&c| doc.is_blank_text(c)),
        Pseudo::Link => matches!(doc.tag(node), "a" | "area") && doc.attr(node, "href").is_some(),
        Pseudo::Checked => doc.attr(node, "checked").is_some() || doc.attr(node, "selected").is_some(),
        Pseudo::Disabled => doc.attr(node, "disabled").is_some(),
        Pseudo::Enabled => {
            matches!(doc.tag(node), "input" | "button" | "select" | "textarea")
                && doc.attr(node, "disabled").is_none()
        }
        Pseudo::Never => false,
        Pseudo::Always => true,
    }
}

fn match_compound(doc: &Document, node: NodeId, c: &Compound) -> bool {
    let Some(el) = doc.el(node) else {
        return false;
    };
    if let Some(t) = &c.tag {
        if el.tag != *t {
            return false;
        }
    }
    if let Some(id) = &c.id {
        if el.id.as_deref() != Some(id.as_str()) {
            return false;
        }
    }
    for cl in &c.classes {
        if !el.classes.iter().any(|x| x == cl) {
            return false;
        }
    }
    c.attrs.iter().all(|a| match_attr(doc, node, a)) && c.pseudos.iter().all(|p| match_pseudo(doc, node, p))
}

fn match_from(doc: &Document, node: NodeId, sel: &Selector, idx: usize) -> bool {
    if !match_compound(doc, node, &sel.compounds[idx]) {
        return false;
    }
    if idx + 1 == sel.compounds.len() {
        return true;
    }
    match sel.combs[idx] {
        Comb::Child => doc.nodes[node].parent.is_some_and(|p| match_from(doc, p, sel, idx + 1)),
        Comb::Descendant => {
            let mut cur = doc.nodes[node].parent;
            while let Some(p) = cur {
                if match_from(doc, p, sel, idx + 1) {
                    return true;
                }
                cur = doc.nodes[p].parent;
            }
            false
        }
        Comb::Adjacent | Comb::Sibling => {
            let sibs = elem_siblings(doc, node);
            let pos = sibs.iter().position(|&s| s == node).unwrap_or(0);
            if sel.combs[idx] == Comb::Adjacent {
                pos > 0 && match_from(doc, sibs[pos - 1], sel, idx + 1)
            } else {
                sibs[..pos].iter().any(|&s| match_from(doc, s, sel, idx + 1))
            }
        }
    }
}

pub fn matches(doc: &Document, node: NodeId, sel: &Selector) -> bool {
    match_from(doc, node, sel, 0)
}
