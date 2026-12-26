use crate::cursor::Cursor;
use crate::template::{Repetition, Slot, slots};
use crate::{Element, Node, Read, value};

// Only names are memoized. A hit is valid for one immutable chunk.
// Recheck the caller's window and charge the same budget on every use.
pub struct Chunk<'a> {
    bytes: &'a [u8],
    names: Vec<Option<(usize, String)>>,
}

impl<'a> Chunk<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            names: vec![None; 256],
        }
    }

    pub fn decode(&mut self, start: usize, end: usize) -> Read<Element> {
        let stream = Cursor::new(self.bytes, start, end)?;
        let mut decoder = Decoder {
            names: &mut self.names,
            active: Vec::new(),
            scope: crate::names::Scope::new(),
            work: 2097152,
            tokens: 65536,
        };
        let mut roots = Vec::new();
        decoder.fragment(stream, None, &mut roots, 0)?;
        if roots.len() == 1 {
            if let Some(Node::Element(root)) = roots.pop() {
                if root.name == "Event" {
                    return Ok(root);
                }
            }
        }
        Err((start, "expected a single Event"))
    }
}

struct Decoder<'a> {
    names: &'a mut [Option<(usize, String)>],
    active: Vec<usize>,
    scope: crate::names::Scope,
    work: usize,
    tokens: usize,
}

impl Decoder<'_> {
    fn charge(&mut self, at: usize, size: usize) -> Read<()> {
        if self.tokens == 0 || size > self.work {
            return Err((at, "expansion budget"));
        }
        self.tokens -= 1;
        self.work -= size;
        Ok(())
    }

    fn fragment(
        &mut self,
        mut c: Cursor<'_>,
        values: Option<&[Slot<'_>]>,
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
                        return Err((c.pos, "bytes after end token"));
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
        values: Option<&[Slot<'_>]>,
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
                    if let Some(element) =
                        self.element(c, token == 65, values, depth + 1, &mut choices)?
                    {
                        out.push(Node::Element(element));
                    }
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
                    self.fragment(field.bytes, None, out, depth + 1)?;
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
        if c.byte()? != 1 {
            return Err((start + 1, "template instance version"));
        }
        let id = c.word()?;
        let pointer = c.pos;
        let offset = c.word()? as usize;
        if self.active.contains(&offset) || (offset >= start && offset < c.pos) {
            return Err((pointer, "template cycle"));
        }
        if offset < 512 || offset > c.pos {
            return Err((pointer, "template offset"));
        }

        let inline = offset == c.pos;
        let mut def = Cursor::new(c.chunk, offset, if inline { c.end } else { start })?;
        def.take(4)?;
        if def.word()? != id {
            return Err((start + 2, "template ID mismatch"));
        }
        def.take(12)?;
        let size = def.word()? as usize;
        if size > def.left() || size == 0 {
            return Err((def.pos - 4, "template size"));
        }
        def.end = def.pos + size;
        if inline {
            c.pos = def.end;
        }
        let table_start = c.pos;
        let fields = slots(c)?;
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
        values: Option<&[Slot<'_>]>,
        depth: usize,
        repeat: &mut Repetition,
    ) -> Read<Option<Element>> {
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
                        if token == 14 && field.kind == 0 {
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
        if dep != 65535 {
            let slot = values
                .and_then(|list| list.get(dep as usize))
                .ok_or((dependency, "dependency index"))?;
            if slot.kind == 0 {
                return Ok(None);
            }
        }
        Ok(Some(Element {
            name,
            attributes,
            children,
        }))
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
        value::scalar(field.kind, field.bytes)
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
                let start = c.pos;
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
    c: &mut Cursor<'_>,
    values: Option<&[Slot<'a>]>,
    repeat: &mut Repetition,
) -> Read<Slot<'a>> {
    let i = c.short()? as usize;
    let _hint = c.byte()?;
    let slot = values
        .and_then(|list| list.get(i))
        .ok_or((c.pos - 3, "substitution index"))?;
    repeat.item(*slot)
}
