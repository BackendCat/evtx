use crate::cursor::Cursor;
use crate::template::{Repetition, Slot, slots};
use crate::{Element, Fault, Node, Read, value};

// A cached name is valid for one immutable chunk.
// Recheck the caller's window and charge the same budget on every use.
pub struct Chunk<'a> {
    bytes: &'a [u8],
    names: Vec<Option<(usize, String)>>,
    work: usize,
    tokens: usize,
}

/// One event. A `fault` means that bytes are lost or left over. A `repair`
/// means that all bytes were read, and one value can't be written as it is.
#[derive(Drop)]
pub struct Decoded {
    pub root: Element,
    pub fault: Option<Fault>,
    pub repair: Option<Fault>,
}

// What one record may cost, and what all records of a chunk may cost
// together. Without the second, 64 KiB of small records that repeat a
// long template turn into hundreds of megabytes.
const RECORD_WORK: usize = 2097152;
const RECORD_TOKENS: usize = 65536;
const CHUNK_WORK: usize = 4 * RECORD_WORK;
const CHUNK_TOKENS: usize = 8 * RECORD_TOKENS;

impl<'a> Chunk<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            names: vec![None; 256],
            work: CHUNK_WORK,
            tokens: CHUNK_TOKENS,
        }
    }

    /// Only an event that is whole and needs no repair.
    pub fn decode(&mut self, start: usize, end: usize) -> Read<Element> {
        let event = self.read(start, end, false)?;
        match event.fault.or(event.repair) {
            Some(problem) => Err(problem),
            None => Ok(event.root),
        }
    }

    pub fn read(&mut self, start: usize, end: usize, torn: bool) -> Read<Decoded> {
        let stream = Cursor::new(self.bytes, start, end)?;
        let mut cut = end;
        if torn {
            // A page of zeros continuing through a missing trailer is
            // unreliable. Do not turn it into zero IDs and epoch dates.
            let page = (start / 4096 + 1) * 4096;
            if page < end && self.bytes[page..end].iter().all(|&b| b == 0) {
                cut = page;
            }
        }
        let mut decoder = Decoder {
            cut,
            fault: if torn {
                Some((end, "record size copy"))
            } else {
                None
            },
            names: &mut self.names,
            active: Vec::new(),
            scope: crate::names::Scope::new(),
            repair: None,
            work: self.work.min(RECORD_WORK),
            tokens: self.tokens.min(RECORD_TOKENS),
        };
        let mut roots = Vec::new();
        let (work, tokens) = (decoder.work, decoder.tokens);
        let done = decoder.fragment(stream, None, &mut roots, 0);
        self.work -= work - decoder.work;
        self.tokens -= tokens - decoder.tokens;
        if let Err((at, reason)) = done {
            // Say which of the two limits it was.
            let shared = work < RECORD_WORK || tokens < RECORD_TOKENS;
            if shared && reason == "expansion budget" {
                return Err((at, "expansion budget of the chunk"));
            }
            return Err((at, reason));
        }
        let (fault, repair) = (decoder.fault, decoder.repair);
        if document::root(&roots) {
            if let Some(Node::Element(root)) = roots.pop() {
                return Ok(Decoded {
                    root,
                    fault,
                    repair,
                });
            }
        }
        Err((start, "expected a single Event"))
    }
}

struct Decoder<'a> {
    cut: usize,
    fault: Option<Fault>,
    repair: Option<Fault>,
    names: &'a mut [Option<(usize, String)>],
    active: Vec<usize>,
    scope: crate::names::Scope,
    work: usize,
    tokens: usize,
}

impl Decoder<'_> {
    fn charge(&mut self, at: usize, size: usize) -> Read<()> {
        if !document::charge(&mut self.tokens, &mut self.work, size) {
            return Err((at, "expansion budget"));
        }
        Ok(())
    }

    fn fragment(
        &mut self,
        mut c: Cursor<'_>,
        values: Option<&[document::Field]>,
        out: &mut Vec<Node>,
        depth: usize,
    ) -> Read<()> {
        let mut repeat = Repetition::new();
        while c.left() > 0 {
            match c.chunk[c.pos] {
                0 => {
                    // Windows leaves alignment bytes uninitialised between
                    // the outer end token and the repeated record length.
                    if depth == 0 && c.left() <= 8 && (c.end + 4) % 8 == 0 {
                        return Ok(());
                    }
                    if c.chunk[c.pos..c.end].iter().any(|&b| b != 0) {
                        let fault = (c.pos, "bytes after end token");
                        if depth != 0 {
                            return Err(fault);
                        }
                        self.fault.get_or_insert(fault);
                    }
                    return Ok(());
                }
                15 => {
                    self.charge(c.pos, 4)?;
                    if c.take(4)? != b"\x0f\x01\x01\x00" {
                        return Err((c.pos - 4, "fragment version"));
                    }
                }
                _ => self.content(&mut c, values, out, depth, &mut repeat)?,
            }
        }
        Err((c.pos, "missing end token"))
    }

    fn content(
        &mut self,
        c: &mut Cursor<'_>,
        values: Option<&[document::Field]>,
        out: &mut Vec<Node>,
        depth: usize,
        repeat: &mut Repetition,
    ) -> Read<()> {
        self.charge(c.pos, 1)?;
        if depth >= 64 {
            return Err((c.pos, "nesting limit"));
        }
        let at = c.pos;
        let token = c.byte()?;
        match token {
            1 | 65 => {
                let body = *c;
                let mut choices = Repetition::new();
                loop {
                    *c = body;
                    self.charge(at, 1)?;
                    self.element(c, token == 65, values, depth + 1, &mut choices, out)?;
                    if !choices.advance() {
                        break;
                    }
                }
            }
            12 => self.instance(c, out, depth + 1)?,
            13 | 14 => {
                let field = substitution(c, values, repeat)?;
                if field.kind == 33 {
                    self.charge(field.bytes.pos, field.bytes.left())?;
                    if field.bytes.pos < self.cut {
                        self.fragment(field.bytes, None, out, depth + 1)?;
                    }
                } else if field.kind != 0 {
                    out.push(Node::Text(self.text(field)?));
                }
            }
            _ => out.push(Node::Text(self.literal(c, token)?)),
        }
        Ok(())
    }

    fn instance(&mut self, c: &mut Cursor<'_>, out: &mut Vec<Node>, depth: usize) -> Read<()> {
        let start = c.pos - 1;
        let (offset, end, table_start, mut fields, next) =
            document::instance(c.chunk, start, c.end, &self.active).map_err(|(at, code)| {
                (
                    at,
                    match code {
                        2 => "expected template instance",
                        3 => "template instance version",
                        4 => "template cycle",
                        5 => "template offset",
                        6 => "template ID mismatch",
                        7 => "template size",
                        9 => "substitution count",
                        10 => "reserved descriptor byte",
                        _ => "truncated field",
                    },
                )
            })?;
        let def = Cursor::new(c.chunk, offset + 24, end)?;
        slots(c.chunk, table_start, &mut fields)?;
        c.pos = next;
        if c.pos > self.cut {
            // An erased type byte cannot establish NULL. Keep the
            // dependent structure with a missing value (unassigned 127).
            for (i, field) in fields.iter_mut().enumerate() {
                if table_start + 6 + 4 * i >= self.cut {
                    field.0 = 127;
                }
            }
        }
        self.charge(table_start, c.pos - table_start)?;
        self.active.push(offset);
        self.fragment(def, Some(&fields), out, depth)?;
        self.active.pop();
        Ok(())
    }

    fn element(
        &mut self,
        c: &mut Cursor<'_>,
        has_attributes: bool,
        values: Option<&[document::Field]>,
        depth: usize,
        repeat: &mut Repetition,
        out: &mut Vec<Node>,
    ) -> Read<()> {
        let dependency = c.pos;
        let dep = if values.is_some() { c.short()? } else { 65535 };
        let size = c.word()? as usize;
        let expected = c.pos + size;
        let name = self.name(c)?;
        let mut attributes = Vec::new();
        if has_attributes {
            let n = c.word()? as usize;
            let stop = c.pos + n;
            while c.pos < stop {
                if !matches!(c.byte()?, 6 | 70) {
                    return Err((c.pos - 1, "expected attribute"));
                }
                let key = self.name(c)?;
                if attributes.len() >= 256 || attributes.iter().any(|(k, _)| k == &key) {
                    return Err((c.pos, "duplicate or excess attribute"));
                }
                let mut text = String::new();
                let mut present = true;
                loop {
                    let token = c.byte()?;
                    if token == 13 || token == 14 {
                        let field = substitution(c, values, repeat)?;
                        if document::omit(token, field.kind) {
                            present = false;
                        } else {
                            text.push_str(&self.text(field)?);
                        }
                    } else {
                        text.push_str(&self.literal(c, token)?);
                    }
                    if token & 64 == 0 {
                        break;
                    }
                }
                if present {
                    attributes.push((key, text));
                }
            }
            if c.pos != stop {
                return Err((c.pos, "attribute list size"));
            }
        }
        let checkpoint = self.scope.enter(dependency, &name, &attributes)?;
        let mut children = Vec::new();
        match c.byte()? {
            2 => loop {
                if c.pos < c.end && c.chunk[c.pos] == 4 {
                    c.pos += 1;
                    break;
                }
                self.content(c, values, &mut children, depth, repeat)?;
            },
            3 => {}
            _ => return Err((c.pos - 1, "expected start tag close")),
        }
        self.scope.leave(checkpoint);
        if c.pos != expected {
            return Err((c.pos, "element size"));
        }
        let item = Element {
            name,
            attributes,
            children,
        };
        let (accepted, _) = document::finish(out, values.unwrap_or(&[]), dep, item);
        if !accepted {
            return Err((dependency, "dependency index"));
        }
        Ok(())
    }

    fn name(&mut self, c: &mut Cursor<'_>) -> Read<String> {
        let pointer = c.pos;
        let offset = c.word()? as usize;
        if offset < 512 || offset > c.pos {
            return Err((pointer, "name offset"));
        }
        let inline = offset == c.pos;
        let mut name = Cursor::new(c.chunk, offset, if inline { c.end } else { pointer })?;
        name.take(4)?;
        let hash = name.short()?;
        let n = name.short()? as usize * 2;
        self.charge(offset, n)?;
        let raw = name.take(n)?;
        if name.short()? != 0 || raw.ends_with(&[0, 0]) {
            return Err((offset, "name terminator"));
        }
        if inline {
            c.pos = name.pos;
        }
        let bucket = offset % 256;
        if let Some((known, text)) = &self.names[bucket] {
            if *known == offset {
                return Ok(text.clone());
            }
        }
        let text = value::unicode(raw, offset + 8)?;
        if !crate::names::valid(&text) {
            return Err((offset, "invalid XML name"));
        }
        if hash != crate::name_hash(raw) {
            return Err((offset + 4, "XML name hash"));
        }
        if n <= 256 {
            self.names[bucket] = Some((offset, text.clone()));
        }
        Ok(text)
    }

    fn text(&mut self, field: Slot<'_>) -> Read<String> {
        self.charge(field.bytes.pos, field.bytes.left())?;
        let mut c = field.bytes;
        if field.kind == 127 || c.end > self.cut {
            let mut text = String::new();
            if c.pos < self.cut && matches!(field.kind, 1 | 2 | 35) {
                let width = if field.kind == 2 { 1 } else { 2 };
                c.end = self.cut - (self.cut - c.pos) % width;
                text = value::recover(field.kind, c, (c.end, "short text"))?;
            }
            text.push_str("[missing]");
            return Ok(text);
        }
        match value::scalar(field.kind, c) {
            Ok(text) => Ok(text),
            Err(fault) => {
                let text = value::recover(field.kind, c, fault)?;
                self.repair.get_or_insert(fault);
                Ok(text)
            }
        }
    }

    fn literal(&mut self, c: &mut Cursor<'_>, token: u8) -> Read<String> {
        match token {
            5 | 69 => {
                let kind = c.byte()?;
                let n = match kind {
                    1 | 35 => c.short()? as usize * 2,
                    2 => c.short()? as usize,
                    0 => 0,
                    19 => {
                        let mut peek = *c;
                        8 + peek.take(2)?[1] as usize * 4
                    }
                    _ => value::width(kind).ok_or((c.pos - 1, "unsized literal"))?,
                };
                let mut bytes = *c;
                c.take(n)?;
                bytes.end = c.pos;
                self.text(Slot { kind, bytes })
            }
            7 | 71 => {
                let n = c.short()? as usize * 2;
                self.charge(c.pos, n)?;
                value::unicode(c.take(n)?, c.pos - n)
            }
            8 | 72 => {
                // Attribute continuation tokens bypass content() and
                // can be replayed for every array item.
                let start = c.pos;
                self.charge(start, 2)?;
                let ch = value::unicode(c.take(2)?, start)?;
                if ch.is_empty() {
                    return Err((start, "null character reference"));
                }
                Ok(ch)
            }
            9 | 73 => match self.name(c)?.as_str() {
                "amp" => Ok("&".to_string()),
                "lt" => Ok("<".to_string()),
                "gt" => Ok(">".to_string()),
                "quot" => Ok("\"".to_string()),
                "apos" => Ok("'".to_string()),
                _ => Err((c.pos, "unknown entity")),
            },
            10 | 11 => Err((c.pos - 1, "processing instruction")),
            _ => Err((c.pos - 1, "unexpected BinXML token")),
        }
    }
}

fn substitution<'a>(
    c: &mut Cursor<'a>,
    values: Option<&[document::Field]>,
    repeat: &mut Repetition,
) -> Read<Slot<'a>> {
    let ((kind, start, end), next) =
        document::reference(c.chunk, c.pos, c.end, values.unwrap_or(&[])).map_err(
            |(at, code)| {
                (
                    at,
                    if code == 2 {
                        "substitution index"
                    } else {
                        "truncated field"
                    },
                )
            },
        )?;
    c.pos = next;
    let bytes = Cursor::new(c.chunk, start, end)?;
    repeat.item(Slot { kind, bytes })
}
