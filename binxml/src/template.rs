use crate::cursor::Cursor;
use crate::{Read, value};

#[derive(Clone, Copy)]
pub struct Slot<'a> {
    pub kind: u8,
    pub bytes: Cursor<'a>,
}

pub fn slots(stream: &mut Cursor<'_>) -> Read<Vec<document::Field>> {
    let (mut fields, end) =
        document::bind(stream.chunk, stream.pos, stream.end).map_err(|(at, code)| {
            (
                at,
                match code {
                    2 => "substitution count",
                    3 => "reserved descriptor byte",
                    _ => "truncated field",
                },
            )
        })?;

    for (i, (kind, start, stop)) in fields.iter_mut().enumerate() {
        let at = stream.pos + 6 + 4 * i;
        if *kind == 142 {
            return Err((at, "binary array without item lengths"));
        }
        if !matches!(*kind, 0..=21 | 32 | 33 | 35 | 129..=141 | 143..=149 | 160 | 163) {
            return Err((at, "unknown substitution type"));
        }
        // Preserve bit masks in every item of an irregular Boolean array.
        if *kind == 141 {
            let mut scan = Cursor::new(stream.chunk, *start, *stop)?;
            while scan.left() > 0 {
                if scan.word()? > 1 {
                    *kind = 135;
                }
            }
        }
    }
    stream.pos = end;
    Ok(fields)
}

// Each array repeats its containing element. Resume at the next item of
// the last array with bytes left. Earlier arrays keep their current item.
pub struct Repetition {
    positions: Vec<usize>,
    following: Vec<Option<usize>>,
}

impl Repetition {
    pub fn new() -> Self {
        Self {
            positions: Vec::new(),
            following: Vec::new(),
        }
    }

    pub fn advance(&mut self) -> bool {
        while let Some(next) = self.following.pop() {
            let i = self.following.len();
            if let Some(pos) = next {
                self.positions.truncate(i);
                self.positions.push(pos);
                self.following.clear();
                return true;
            }
        }
        false
    }

    pub fn item<'a>(&mut self, slot: Slot<'a>) -> Read<Slot<'a>> {
        if slot.kind < 128 {
            return Ok(slot);
        }
        let kind = slot.kind & 127;
        let mut c = slot.bytes;
        if c.left() == 0 {
            return Ok(Slot { kind: 0, bytes: c });
        }
        let i = self.following.len();
        if let Some(&position) = self.positions.get(i) {
            c.pos = position;
        } else {
            self.positions.push(c.pos);
        }
        let mut bytes = c;
        match kind {
            1 | 35 => while c.short()? != 0 {},
            2 => while c.byte()? != 0 {},
            19 => {
                let count = c.take(8)?[1] as usize;
                c.take(count * 4)?;
            }
            16 | 32 => {
                let width = if slot.bytes.left() % 8 == 0 { 8 } else { 4 };
                c.take(width)?;
            }
            _ => {
                let width = value::width(kind).ok_or((c.pos, "invalid array element"))?;
                c.take(width)?;
            }
        }
        bytes.end = c.pos;
        self.following
            .push(if c.left() == 0 { None } else { Some(c.pos) });
        Ok(Slot { kind, bytes })
    }
}
