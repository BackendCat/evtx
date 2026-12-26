use crate::Read;

// MS-EVEN6 section 2.2.12, NameHash. The low word of 65599 is 63.
pub fn name_hash(raw: &[u8]) -> u16 {
    let mut hash = 0u32;
    let mut at = 0;
    while at + 1 < raw.len() {
        let unit = u16::from_le_bytes([raw[at], raw[at + 1]]);
        hash = (hash * 63 + unit as u32) & 65535;
        at += 2;
    }
    hash as u16
}

// XML 1.0 Fifth Edition, productions 4 and 4a. Qualified names have
// at most one colon and the parts must start independently.
fn part(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    for (i, c) in text.chars().enumerate() {
        let x = c as u32;
        if matches!(x, 65..=90 | 95 | 97..=122 | 0xc0..=0xd6 | 0xd8..=0xf6
            | 0xf8..=0x2ff | 0x370..=0x37d | 0x37f..=0x1fff | 0x200c..=0x200d
            | 0x2070..=0x218f | 0x2c00..=0x2fef | 0x3001..=0xd7ff
            | 0xf900..=0xfdcf | 0xfdf0..=0xfffd | 0x10000..=0xeffff)
        {
            continue;
        }
        if i == 0 || !matches!(x, 45 | 46 | 48..=57 | 0xb7 | 0x300..=0x36f | 0x203f..=0x2040) {
            return false;
        }
    }
    true
}

pub fn valid(text: &str) -> bool {
    match text.split_once(':') {
        Some((prefix, local)) => part(prefix) && part(local),
        None => part(text),
    }
}

// Namespaces in XML 1.0, sections 3 and 6. Attributes with distinct
// prefixes may still denote the same expanded name.
const XML: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS: &str = "http://www.w3.org/2000/xmlns/";

pub struct Scope {
    bindings: Vec<(String, String)>,
}

impl Scope {
    pub fn new() -> Self {
        Self {
            bindings: Vec::new(),
        }
    }

    fn resolve(&self, at: usize, prefix: &str) -> Read<&str> {
        if prefix == "xml" {
            return Ok(XML);
        }
        for (key, value) in self.bindings.iter().rev() {
            if key == prefix {
                return Ok(value);
            }
        }
        Err((at, "unbound namespace prefix"))
    }

    pub fn enter(&mut self, at: usize, name: &str, attributes: &[(String, String)]) -> Read<usize> {
        let checkpoint = self.bindings.len();
        for (key, value) in attributes {
            let prefix = if key == "xmlns" {
                ""
            } else if let Some(prefix) = key.strip_prefix("xmlns:") {
                prefix
            } else {
                continue;
            };
            if prefix == "xmlns"
                || value == XMLNS
                || (prefix == "xml") != (value == XML)
                || (!prefix.is_empty() && value.is_empty())
            {
                return Err((at, "invalid namespace binding"));
            }
            if self.bindings.len() >= 256 || value.len() > 4096 {
                return Err((at, "namespace limit"));
            }
            self.bindings.push((prefix.to_string(), value.clone()));
        }
        if let Some((prefix, _)) = name.split_once(':') {
            self.resolve(at, prefix)?;
        }
        let mut seen = Vec::new();
        for (key, _) in attributes {
            if let Some((prefix, local)) = key.split_once(':') {
                if prefix != "xmlns" {
                    let uri = self.resolve(at, prefix)?;
                    if seen.iter().any(|&(u, n)| n == local && u == uri) {
                        return Err((at, "duplicate expanded attribute"));
                    }
                    seen.push((uri, local));
                }
            }
        }
        Ok(checkpoint)
    }

    pub fn leave(&mut self, checkpoint: usize) {
        self.bindings.truncate(checkpoint);
    }
}

#[test]
fn prefixes() {
    assert!(!valid("a:b:c") && !valid("a:") && !valid("x:1") && valid("x:a1"));
    let mut scope = Scope::new();
    let decl = ("xmlns:p".to_string(), "urn:test".to_string());
    let checkpoint = scope.enter(0, "p:Data", &[decl.clone()]).unwrap();
    assert!(scope.enter(0, "p:More", &[]).is_ok());
    scope.leave(checkpoint);
    assert!(scope.enter(0, "p:More", &[]).is_err());
    assert!(
        scope
            .enter(
                0,
                "Data",
                &[
                    decl,
                    ("xmlns:q".to_string(), "urn:test".to_string()),
                    ("q:x".to_string(), String::new()),
                    ("p:x".to_string(), String::new())
                ]
            )
            .is_err()
    );
}
