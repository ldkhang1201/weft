//! Linear notation for MathML in a terminal text run.
use crate::dom::{Document, NodeData, NodeId};

pub fn text(doc: &Document, node: NodeId) -> Option<String> {
    let has_class = |id, name: &str| {
        doc.el(id)
            .is_some_and(|el| el.classes.iter().any(|c| c == name))
    };
    let math = if doc.tag(node) == "math" {
        node
    } else if has_class(node, "katex") {
        // KaTeX pairs clipped MathML with positioned HTML. Replace the pair at
        // their common parent so scripts can't paint over neighboring lines.
        let wrapper = doc.nodes[node]
            .children
            .iter()
            .find(|&&c| has_class(c, "katex-mathml"))?;
        *doc.nodes[*wrapper]
            .children
            .iter()
            .find(|&&c| doc.tag(c) == "math")?
    } else {
        return None;
    };

    let formula = render(doc, math)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| doc.attr(math, "alttext").map(str::to_owned));
    // Keep the HTML fallback if KaTeX provided no usable MathML.
    if math == node {
        Some(formula.unwrap_or_default())
    } else {
        formula
    }
}

fn render(doc: &Document, node: NodeId) -> Option<String> {
    if let NodeData::Text(t) = &doc.nodes[node].data {
        return Some(t.trim().to_string());
    }
    let mut kids = doc.nodes[node]
        .children
        .iter()
        .copied()
        .filter(|&c| !doc.is_blank_text(c));
    let tag = doc.tag(node);
    Some(match tag {
        "semantics" => {
            // The first child is the expression. Annotations are alternate encodings.
            let first = kids.next()?;
            let tex = |&id: &NodeId| {
                doc.tag(id) == "annotation" && doc.attr(id, "encoding") == Some("application/x-tex")
            };
            return render(doc, first)
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    std::iter::once(first)
                        .chain(kids)
                        .find(tex)
                        .map(|id| doc.text(id))
                });
        }
        "mi" | "mn" | "mo" | "ms" => doc.text(node).trim().to_string(),
        "mtext" => doc.text(node),
        "mspace" => " ".into(),
        "mphantom" => String::new(),
        "math" | "mrow" | "mstyle" | "msqrt" => {
            let row = row_text(doc, kids)?;
            if tag == "msqrt" {
                format!("√({})", row.trim())
            } else {
                row
            }
        }
        "msub" | "msup" | "msubsup" | "munder" | "mover" | "munderover" => {
            let mut base = render(doc, kids.next()?)?;
            if !matches!(tag, "msup" | "mover") {
                base.push_str(&script(&render(doc, kids.next()?)?, '_'));
            }
            if !matches!(tag, "msub" | "munder") {
                let upper = render(doc, kids.next()?)?;
                if tag == "mover" && matches!(upper.as_str(), "^" | "ˆ" | "\u{302}") {
                    // Each terminal cell stores one character. Keep the hat
                    // visible even when there is no precomposed glyph.
                    if base.chars().count() == 1 {
                        if let Some(c) =
                            unicode_normalization::char::compose(base.chars().next()?, '\u{302}')
                        {
                            return Some(c.to_string());
                        }
                    }
                    return Some(format!("hat({base})"));
                }
                if doc.attr(node, "accent") == Some("true") {
                    return None;
                }
                base.push_str(&script(&upper, '^'));
            }
            base
        }
        "mfrac" => format!(
            "({})/({})",
            render(doc, kids.next()?)?,
            render(doc, kids.next()?)?
        ),
        _ => return None,
    })
}

fn row_text(doc: &Document, kids: impl Iterator<Item = NodeId>) -> Option<String> {
    let mut row = String::new();
    let mut kids = kids.peekable();
    while let Some(c) = kids.next() {
        let part = render(doc, c)?;
        // Only space infix operators. A trailing × belongs to the number (2.5×).
        let infix = doc.tag(c) == "mo" && !row.is_empty() && kids.peek().is_some();
        let spaced = infix
            && matches!(
                part.as_str(),
                "+" | "−"
                    | "-"
                    | "×"
                    | "∗"
                    | "⋅"
                    | "÷"
                    | "="
                    | "≠"
                    | "<"
                    | ">"
                    | "≤"
                    | "≥"
                    | "≈"
            );
        if spaced {
            row.push(' ');
        }
        row.push_str(&part);
        let after_limit = matches!(doc.tag(c), "munder" | "munderover") && kids.peek().is_some();
        if spaced
            || after_limit
            || (infix && part == "," && kids.peek().is_some_and(|&id| doc.tag(id) == "msub"))
        {
            row.push(' ');
        }
    }
    Some(row)
}

fn script(value: &str, marker: char) -> String {
    if value.bytes().all(|b| b.is_ascii_digit()) {
        let digits = if marker == '_' {
            "₀₁₂₃₄₅₆₇₈₉"
        } else {
            "⁰¹²³⁴⁵⁶⁷⁸⁹"
        };
        value
            .bytes()
            .map(|b| digits.chars().nth((b - b'0') as usize).unwrap())
            .collect()
    } else if value.chars().count() == 1 {
        format!("{marker}{value}")
    } else {
        // A comma has no subscript glyph. Keep the entire index together.
        format!("{marker}{{{value}}}")
    }
}
