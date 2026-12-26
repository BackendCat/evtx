use crate::render::{LIMIT, string};
use binxml::{Element, Node};
use std::collections::BTreeMap;

type Status = Result<(), &'static str>;

// A name supplied by a Data value cannot switch the traversal into System.
#[derive(Clone, Copy)]
enum Scope {
    Root,
    System,
    Header,
    Payload,
    Data,
    Nested,
}

// Public logs have at most 285 fields and names of 124 bytes. Every field repeats
// its path, so a log with small records and long paths could fill a disk.
const FIELDS: usize = 1024;
const PATH: usize = 1024;

/// Independent shares of at most 1 MiB of encoded keys per 64 KiB chunk.
const KEY_RATIO: usize = 16;
pub const KEY_LIMIT: &str = "flat key budget of the record";

struct Flat<'a> {
    out: &'a mut Vec<u8>,
    // Each key, and the number where the search for its next free suffix
    // goes on. From 2 each time, a log could make that search cubic.
    keys: BTreeMap<String, usize>,
    fields: usize,
    unnamed: usize,
    left: usize,
}

fn system_key(key: &str) -> bool {
    matches!(
        key,
        "EventID"
            | "Version"
            | "Level"
            | "Task"
            | "Opcode"
            | "Keywords"
            | "EventRecordID"
            | "Channel"
            | "Computer"
    ) || [
        "Provider_",
        "EventID_",
        "TimeCreated_",
        "Correlation_",
        "Execution_",
        "Security_",
    ]
    .iter()
    .any(|prefix| key.starts_with(*prefix))
}

impl Flat<'_> {
    fn field(&mut self, key: &str, value: &str, numeric: bool) -> Status {
        if self.fields >= FIELDS || key.len() > PATH {
            return Err("flat field limit");
        }
        if self.fields != 0 {
            self.out.push(b',');
        }
        self.fields += 1;
        // The envelope uses each reserved name once. value() prefixes
        // every such name from the log before it reaches this point.
        let suffix;
        let name = if key.starts_with("__") {
            key
        } else if let Some(next) = self.keys.insert(key.to_string(), 2) {
            let mut n = next;
            while self.keys.contains_key(&format!("{}#{}", key, n)) {
                n += 1;
            }
            suffix = format!("{}#{}", key, n);
            self.keys.insert(key.to_string(), n + 1);
            self.keys.insert(suffix.clone(), 2);
            suffix.as_str()
        } else {
            key
        };
        let start = self.out.len();
        string(self.out, name);
        // Include the extra bytes that the final terminal filter will add.
        if !name.is_ascii() || name.as_bytes().contains(&0x7f) {
            let mut key = self.out.split_off(start);
            crate::render::quiet(&mut key, false);
            self.out.extend_from_slice(&key);
        }
        let Some(left) = self.left.checked_sub(self.out.len() - start) else {
            return Err(KEY_LIMIT);
        };
        self.left = left;
        self.out.push(b':');
        let number = if numeric {
            value.parse::<u16>().ok()
        } else {
            None
        };
        if let Some(id) = number {
            self.out.extend_from_slice(id.to_string().as_bytes());
        } else {
            string(self.out, value);
        }
        if self.out.len() > LIMIT {
            return Err("output limit");
        }
        Ok(())
    }

    // Only the envelope can supply __end, __partial or other metadata.
    // A direct child, a System field or even an attribute can also form a key.
    fn value(&mut self, key: &str, value: &str, numeric: bool) -> Status {
        if key.starts_with("__") {
            return self.field(&format!("Event.{}", key), value, numeric);
        }
        self.field(key, value, numeric)
    }

    fn data(&mut self, item: &Element) -> Status {
        let mut label = "";
        for (key, value) in &item.attributes {
            if key == "Name" {
                label = value;
            }
        }
        if label.is_empty() {
            let key = format!("Data[{}]", self.unnamed);
            self.unnamed += 1;
            self.element(item, &key, Scope::Data)
        } else {
            if system_key(label) || label.starts_with("__") {
                return self.element(item, &format!("EventData.{}", label), Scope::Data);
            }
            self.element(item, label, Scope::Data)
        }
    }

    fn element(&mut self, item: &Element, path: &str, scope: Scope) -> Status {
        if path.len() > PATH {
            return Err("flat field path limit");
        }
        let system = matches!(scope, Scope::Header);
        let named = matches!(scope, Scope::Data);
        let mut text = String::new();
        let mut nested = false;
        let mut attributed = false;
        for (key, value) in &item.attributes {
            if key == "xmlns" || key.starts_with("xmlns:") || (named && key == "Name") {
                continue;
            }
            let attr = if system {
                format!("{}_{}", path, key)
            } else {
                format!("{}.@{}", path, key)
            };
            self.value(&attr, value, false)?;
            attributed = true;
        }
        for child in &item.children {
            match child {
                Node::Text(value) => text.push_str(value),
                Node::Element(e) => {
                    nested = true;
                    match scope {
                        Scope::Root => {
                            let kind = match e.name.as_str() {
                                "System" => Scope::System,
                                "EventData" => Scope::Payload,
                                _ => Scope::Nested,
                            };
                            self.element(e, &e.name, kind)?;
                        }
                        Scope::System => self.element(e, &e.name, Scope::Header)?,
                        Scope::Payload if e.name == "Data" => self.data(e)?,
                        Scope::Payload if e.name == "Binary" => {
                            self.element(e, &e.name, Scope::Nested)?
                        }
                        _ => self.element(e, &format!("{}.{}", path, e.name), Scope::Nested)?,
                    }
                }
            }
        }
        if !text.is_empty() || (!nested && (!attributed || named)) {
            self.value(path, &text, system && path == "EventID")?;
        }
        Ok(())
    }
}

pub fn record(
    out: &mut Vec<u8>,
    file: &str,
    offset: u64,
    id: u64,
    written: u64,
    tree: &Element,
    partial: bool,
    source: Option<&str>,
    span_bytes: usize,
) -> Status {
    out.push(b'{');
    let mut flat = Flat {
        out,
        keys: BTreeMap::new(),
        fields: 0,
        unnamed: 0,
        left: KEY_RATIO * span_bytes,
    };
    flat.field("__file", file, false)?;
    flat.field("__offset", &offset.to_string(), false)?;
    flat.field("__id", &id.to_string(), false)?;
    flat.field("__written", &binxml::filetime(written), false)?;
    if let Some(origin) = source {
        flat.field("__source", origin, false)?;
        if origin == "covered" {
            flat.field("__hidden", "true", false)?;
        }
    }
    if partial {
        flat.field("__partial", "true", false)?;
    }
    flat.element(tree, "Event", Scope::Root)?;
    out.push(b'}');
    Ok(())
}
