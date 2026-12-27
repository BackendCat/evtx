use binxml::{Element, Node};
use quoting::escape;

pub const LIMIT: usize = 8 * 1024 * 1024;

pub fn string(out: &mut Vec<u8>, text: &str) {
    out.push(34);
    escape(out, text.as_bytes(), false);
    out.push(34);
}

// Characters that are harmless in a file and not on a screen: DEL and the C1
// controls steer a terminal, U+061C, U+200E, U+200F, U+202A to U+202E and
// U+2066 to U+2069 change the order of a line, U+2028 and U+2029 end it for some readers.
// U+FFFE and U+FFFF are no characters, and XML can't hold them.
fn steers(b: &[u8]) -> Option<(usize, u32)> {
    match *b {
        [0x7f, ..] => Some((1, 0x7f)),
        [0xc2, c @ 0x80..=0x9f, ..] => Some((2, c as u32)),
        [0xd8, 0x9c, ..] => Some((2, 0x61c)),
        [0xe2, 0x80, c @ (0x8e | 0x8f | 0xa8..=0xae), ..] => Some((3, 0x2000 + c as u32 - 0x80)),
        [0xe2, 0x81, c @ 0xa6..=0xa9, ..] => Some((3, 0x2040 + c as u32 - 0x80)),
        [0xef, 0xbf, c @ 0xbe..=0xbf, ..] => Some((3, 0xffc0 + c as u32 - 0x80)),
        _ => None,
    }
}

// A character reference is legal in text and values, never in a name.
// Test the same characters that quiet would replace on the finished line.
fn printable_names(item: &Element) -> bool {
    fn printable(name: &str) -> bool {
        name.char_indices().all(|(i, _)| steers(&name.as_bytes()[i..]).is_none())
    }
    printable(&item.name)
        && item.attributes.iter().all(|(key, value)| {
            // Replacing a character in a namespace URI can turn distinct
            // expanded attribute names into duplicates after validation.
            let binding = key == "xmlns" || key.starts_with("xmlns:");
            printable(key) && !(binding && value.chars().any(|c| binxml::control(c as u32)))
        })
        && item.children.iter().all(|child| match child {
            Node::Text(_) => true,
            Node::Element(element) => printable_names(element),
        })
}

/// The line with these characters written as escapes of JSON or XML. A
/// parser reads the same text, but for the last two in XML, whose name stands
/// there as [U+FFFE]. They stand only in text and in attribute
/// values, since no XML name can have them.
pub fn quiet(line: &mut Vec<u8>, xml: bool) {
    if line.is_ascii() && !line.contains(&0x7f) {
        return;
    }
    let Some(start) = (0..line.len()).find(|&i| steers(&line[i..]).is_some()) else {
        return;
    };
    let mut other = line[..start].to_vec();
    let mut i = start;
    while i < line.len() {
        if let Some((size, code)) = steers(&line[i..]) {
            let text = if xml && code >= 0xfffe {
                format!("[U+{:04X}]", code)
            } else if xml {
                format!("&#x{:X};", code)
            } else {
                format!("\\u{:04X}", code)
            };
            other.extend_from_slice(text.as_bytes());
            i += size;
        } else {
            other.push(line[i]);
            i += 1;
        }
    }
    *line = other;
}

#[derive(Clone, Copy)]
pub enum Format {
    Xml,
    Json,
    Flat,
}

pub fn record(
    out: &mut Vec<u8>,
    mode: Format,
    file: &str,
    offset: u64,
    id: u64,
    written: u64,
    tree: &Element,
    partial: bool,
    source: Option<&str>,
    span_bytes: usize,
) -> Result<(), &'static str> {
    out.clear();
    if matches!(mode, Format::Flat) {
        crate::flat::record(out, file, offset, id, written, tree, partial, source, span_bytes)?;
    } else if matches!(mode, Format::Xml) {
        if !printable_names(tree) {
            return Err("name not printable as XML");
        }
        if binxml::line(out, tree, partial) {
            if let Some(origin) = source {
                let mut marked = format!("<!-- {} -->", origin).into_bytes();
                marked.extend_from_slice(out);
                *out = marked;
            }
            return Ok(());
        } else {
            return Err("output limit");
        }
    } else {
        out.push(b'{');
        if let Some(origin) = source {
            out.extend_from_slice(b"\"source\":");
            string(out, origin);
            out.push(b',');
            if origin == "covered" {
                out.extend_from_slice(b"\"hidden\":true,");
            }
        }
        if partial {
            out.extend_from_slice(b"\"partial\":true,");
        }
        out.extend_from_slice(b"\"file\":");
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
        if !binxml::json_line(out, tree) {
            return Err("output limit");
        }
        return Ok(());
    }
    out.push(10);
    if out.len() <= LIMIT {
        Ok(())
    } else {
        Err("output limit")
    }
}
