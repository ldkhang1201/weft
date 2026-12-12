use crate::dom::{Document, NodeId};
use url::Url;

pub fn form_of(doc: &Document, node: NodeId) -> Option<NodeId> {
    if let Some(id) = doc.attr(node, "form") {
        let found = (0..doc.nodes.len()).find(|&n| doc.tag(n) == "form" && doc.el(n).is_some_and(|e| e.id.as_deref() == Some(id)));
        if found.is_some() {
            return found;
        }
    }
    doc.ancestor_tag(node, "form")
}

pub fn option_value(doc: &Document, opt: NodeId) -> String {
    match doc.attr(opt, "value") {
        Some(v) => v.to_string(),
        None => doc.text(opt).split_whitespace().collect::<Vec<_>>().join(" "),
    }
}

pub fn submit(doc: &Document, base: &Url, page_url: &Url, submitter: NodeId) -> Option<(Url, Option<String>)> {
    let form = form_of(doc, submitter)?;
    let action = doc.attr(submitter, "formaction").or_else(|| doc.attr(form, "action")).unwrap_or("").trim();
    let mut url = if action.is_empty() { page_url.clone() } else { base.join(action).ok()? };
    let method = doc.attr(submitter, "formmethod").or_else(|| doc.attr(form, "method")).unwrap_or("get");
    let post = method.eq_ignore_ascii_case("post");
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    for n in doc.descendants(form) {
        if doc.attr(n, "disabled").is_some() || form_of(doc, n) != Some(form) {
            continue;
        }
        let name = doc.attr(n, "name").unwrap_or("");
        match doc.tag(n) {
            "input" => {
                let ty = doc.attr(n, "type").unwrap_or("text").to_ascii_lowercase();
                match ty.as_str() {
                    "checkbox" | "radio" => {
                        if !name.is_empty() && doc.attr(n, "checked").is_some() {
                            ser.append_pair(name, doc.attr(n, "value").unwrap_or("on"));
                        }
                    }
                    "submit" | "image" | "button" | "reset" | "file" => {
                        if n == submitter && !name.is_empty() && ty != "reset" && ty != "file" {
                            ser.append_pair(name, doc.attr(n, "value").unwrap_or(""));
                        }
                    }
                    _ => {
                        if !name.is_empty() {
                            ser.append_pair(name, doc.attr(n, "value").unwrap_or(""));
                        }
                    }
                }
            }
            "select" => {
                if name.is_empty() {
                    continue;
                }
                let opts: Vec<NodeId> = doc.descendants(n).into_iter().filter(|&o| doc.tag(o) == "option").collect();
                let chosen = opts.iter().find(|&&o| doc.attr(o, "selected").is_some()).or(opts.first());
                if let Some(&o) = chosen {
                    ser.append_pair(name, &option_value(doc, o));
                }
            }
            "textarea" => {
                if !name.is_empty() {
                    let v = doc.attr(n, "data-kh-value").map(|s| s.to_string()).unwrap_or_else(|| doc.text(n));
                    ser.append_pair(name, &v);
                }
            }
            "button" => {
                if n == submitter && !name.is_empty() {
                    ser.append_pair(name, doc.attr(n, "value").unwrap_or(""));
                }
            }
            _ => {}
        }
    }
    let data = ser.finish();
    if post {
        Some((url, Some(data)))
    } else {
        url.set_query(Some(&data));
        url.set_fragment(None);
        Some((url, None))
    }
}
