use html5ever::tendril::TendrilSink;
use html5ever::tree_builder::{QuirksMode, TreeBuilderOpts};
use html5ever::{parse_document, ParseOpts};
use markup5ever_rcdom::{Handle, NodeData as RcData, RcDom};

pub type NodeId = usize;

pub struct Element {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub id: Option<String>,
    pub classes: Vec<String>,
}

pub enum NodeData {
    Document,
    Element(Element),
    Text(String),
    Other,
}

pub struct Node {
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub data: NodeData,
}

pub struct Document {
    pub nodes: Vec<Node>,
    pub quirks: bool,
}

impl Document {
    pub fn parse(html: &str) -> Document {
        let opts = ParseOpts {
            tree_builder: TreeBuilderOpts { scripting_enabled: false, ..Default::default() },
            ..Default::default()
        };
        let dom = parse_document(RcDom::default(), opts).one(html);
        let mut doc = Document { nodes: Vec::new(), quirks: matches!(dom.quirks_mode, QuirksMode::Quirks) };
        doc.convert(&dom.document, None, 0);
        doc
    }

    fn convert(&mut self, h: &Handle, parent: Option<NodeId>, depth: usize) -> NodeId {
        let data = match &h.data {
            RcData::Document => NodeData::Document,
            RcData::Text { contents } => NodeData::Text(contents.borrow().to_string()),
            RcData::Element { name, attrs, .. } => {
                let attrs: Vec<(String, String)> = attrs
                    .borrow()
                    .iter()
                    .map(|a| (a.name.local.to_string(), a.value.to_string()))
                    .collect();
                let id = attrs.iter().find(|(k, _)| k == "id").map(|(_, v)| v.clone());
                let classes = attrs
                    .iter()
                    .find(|(k, _)| k == "class")
                    .map(|(_, v)| v.split_whitespace().map(|s| s.to_string()).collect())
                    .unwrap_or_default();
                NodeData::Element(Element { tag: name.local.to_string(), attrs, id, classes })
            }
            _ => NodeData::Other,
        };
        let id = self.nodes.len();
        self.nodes.push(Node { parent, children: Vec::new(), data });
        if depth >= 400 {
            let mut stack: Vec<Handle> = h.children.borrow().iter().rev().cloned().collect();
            let mut kids = Vec::new();
            while let Some(c) = stack.pop() {
                if let RcData::Text { contents } = &c.data {
                    let k = self.nodes.len();
                    self.nodes.push(Node { parent: Some(id), children: Vec::new(), data: NodeData::Text(contents.borrow().to_string()) });
                    kids.push(k);
                }
                stack.extend(c.children.borrow().iter().rev().cloned());
            }
            self.nodes[id].children = kids;
            return id;
        }
        let kids: Vec<NodeId> = h.children.borrow().iter().map(|c| self.convert(c, Some(id), depth + 1)).collect();
        self.nodes[id].children = kids;
        id
    }

    pub fn el(&self, id: NodeId) -> Option<&Element> {
        match &self.nodes[id].data {
            NodeData::Element(e) => Some(e),
            _ => None,
        }
    }

    pub fn tag(&self, id: NodeId) -> &str {
        self.el(id).map(|e| e.tag.as_str()).unwrap_or("")
    }

    pub fn attr(&self, id: NodeId, name: &str) -> Option<&str> {
        self.el(id)?.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, id: NodeId, name: &str, value: &str) {
        if let NodeData::Element(e) = &mut self.nodes[id].data {
            match e.attrs.iter_mut().find(|(k, _)| k == name) {
                Some(a) => a.1 = value.to_string(),
                None => e.attrs.push((name.to_string(), value.to_string())),
            }
        }
    }

    pub fn remove_attr(&mut self, id: NodeId, name: &str) {
        if let NodeData::Element(e) = &mut self.nodes[id].data {
            e.attrs.retain(|(k, _)| k != name);
        }
    }

    pub fn is_blank_text(&self, id: NodeId) -> bool {
        match &self.nodes[id].data {
            NodeData::Text(t) => t.trim().is_empty(),
            NodeData::Element(_) => false,
            _ => true,
        }
    }

    pub fn text(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.walk(id, &mut |n| {
            if let NodeData::Text(t) = &self.nodes[n].data {
                out.push_str(t);
            }
        });
        out
    }

    pub fn walk(&self, id: NodeId, f: &mut dyn FnMut(NodeId)) {
        f(id);
        for &c in &self.nodes[id].children {
            self.walk(c, f);
        }
    }

    pub fn descendants(&self, id: NodeId) -> Vec<NodeId> {
        let mut v = Vec::new();
        self.walk(id, &mut |n| v.push(n));
        v
    }

    pub fn find_tag(&self, tag: &str) -> Option<NodeId> {
        (0..self.nodes.len()).find(|&i| self.tag(i) == tag)
    }

    pub fn ancestor_tag(&self, id: NodeId, tag: &str) -> Option<NodeId> {
        let mut cur = self.nodes[id].parent;
        while let Some(p) = cur {
            if self.tag(p) == tag {
                return Some(p);
            }
            cur = self.nodes[p].parent;
        }
        None
    }
}
