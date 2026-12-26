use crate::render::{LIMIT, string};
use binxml::{Element, Node};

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

struct Flat<'a> {
    out: &'a mut Vec<u8>,
    keys: Vec<String>,
    unnamed: usize,
    // For rules a field that is taken or reserved refuses the event. For
    // people the field gets another name, and no event is left out.
    strict: bool,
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
        if self.keys.len() >= 1024 || key.len() > 4096 {
            return Err("Sigma field limit");
        }
        let mut key = key.to_string();
        if self.keys.contains(&key) {
            if self.strict {
                return Err("duplicate Sigma field");
            }
            let mut n = 2;
            while self.keys.contains(&format!("{}#{}", key, n)) {
                n += 1;
            }
            key = format!("{}#{}", key, n);
        }
        if !self.keys.is_empty() {
            self.out.push(b',');
        }
        string(self.out, &key);
        self.keys.push(key);
        self.out.push(b':');
        let number = if numeric {
            value.parse::<u16>().ok()
        } else {
            None
        };
        if let Some(id) = number {
            self.out.extend_from_slice(id.to_string().as_bytes());
        } else if numeric && self.strict {
            return Err("invalid System EventID");
        } else {
            string(self.out, value);
        }
        if self.out.len() > LIMIT {
            return Err("output limit");
        }
        Ok(())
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
                if self.strict {
                    return Err("reserved Sigma field");
                }
                return self.element(item, &format!("EventData.{}", label), Scope::Data);
            }
            self.element(item, label, Scope::Data)
        }
    }

    fn element(&mut self, item: &Element, path: &str, scope: Scope) -> Status {
        if path.len() > 4096 {
            return Err("Sigma field path limit");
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
            self.field(&attr, value, false)?;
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
                                key if self.strict
                                    && (system_key(key) || key.starts_with("__")) =>
                                {
                                    return Err("reserved Sigma field");
                                }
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
            self.field(path, &text, system && path == "EventID")?;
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
    strict: bool,
    partial: bool,
) -> Status {
    out.push(b'{');
    let mut flat = Flat {
        out,
        keys: Vec::new(),
        unnamed: 0,
        strict,
    };
    flat.field("__file", file, false)?;
    flat.field("__offset", &offset.to_string(), false)?;
    flat.field("__id", &id.to_string(), false)?;
    flat.field("__written", &binxml::filetime(written), false)?;
    if partial {
        flat.field("__partial", "true", false)?;
    }
    flat.element(tree, "Event", Scope::Root)?;
    out.push(b'}');
    Ok(())
}
