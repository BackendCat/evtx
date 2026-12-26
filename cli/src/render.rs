use binxml::{Element, Node};
use quoting::escape;

pub const LIMIT: usize = 8 * 1024 * 1024;

pub fn string(out: &mut Vec<u8>, text: &str) {
    out.push(34);
    escape(out, text.as_bytes(), false);
    out.push(34);
}

fn xml(out: &mut Vec<u8>, item: &Element) -> bool {
    out.push(b'<');
    out.extend_from_slice(item.name.as_bytes());
    for (key, value) in &item.attributes {
        out.push(32);
        out.extend_from_slice(key.as_bytes());
        out.extend_from_slice(b"=\"");
        escape(out, value.as_bytes(), true);
        out.push(34);
        if out.len() > LIMIT {
            return false;
        }
    }
    out.push(b'>');
    for child in &item.children {
        match child {
            Node::Element(e) => {
                if !xml(out, e) {
                    return false;
                }
            }
            Node::Text(s) => escape(out, s.as_bytes(), true),
        }
        if out.len() > LIMIT {
            return false;
        }
    }
    out.extend_from_slice(b"</");
    out.extend_from_slice(item.name.as_bytes());
    out.push(b'>');
    out.len() <= LIMIT
}

fn json(out: &mut Vec<u8>, item: &Element) -> bool {
    out.extend_from_slice(b"{\"name\":");
    string(out, &item.name);
    out.extend_from_slice(b",\"attributes\":[");
    for (i, (key, value)) in item.attributes.iter().enumerate() {
        if i != 0 {
            out.push(44);
        }
        out.push(91);
        string(out, key);
        out.push(44);
        string(out, value);
        out.push(93);
        if out.len() > LIMIT {
            return false;
        }
    }
    out.extend_from_slice(b"],\"children\":[");
    for (i, child) in item.children.iter().enumerate() {
        if i != 0 {
            out.push(44);
        }
        match child {
            Node::Element(e) => {
                if !json(out, e) {
                    return false;
                }
            }
            Node::Text(s) => string(out, s),
        }
        if out.len() > LIMIT {
            return false;
        }
    }
    out.extend_from_slice(b"]}");
    out.len() <= LIMIT
}

#[derive(Clone, Copy)]
pub enum Format {
    Xml,
    Json,
    Sigma,
}

pub fn record(
    out: &mut Vec<u8>,
    mode: Format,
    file: &str,
    offset: u64,
    id: u64,
    written: u64,
    tree: &Element,
) -> Result<(), &'static str> {
    out.clear();
    if matches!(mode, Format::Sigma) {
        crate::sigma::record(out, file, offset, id, written, tree)?;
    } else if matches!(mode, Format::Xml) {
        if !xml(out, tree) {
            return Err("output limit");
        }
    } else {
        out.extend_from_slice(b"{\"file\":");
        string(out, file);
        out.extend_from_slice(
            format!(
                ",\"offset\":\"{}\",\"id\":\"{}\",\"written\":\"{}\",\"tree\":",
                offset,
                id,
                binxml::filetime(written)
            )
            .as_bytes(),
        );
        if !json(out, tree) {
            return Err("output limit");
        }
        out.push(125);
    }
    out.push(10);
    if out.len() <= LIMIT {
        Ok(())
    } else {
        Err("output limit")
    }
}
