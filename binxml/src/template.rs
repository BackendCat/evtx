use crate::cursor::Cursor;
use crate::{Read, value};

#[derive(Clone, Copy)]
pub struct Slot<'a> {
    pub kind: u8,
    pub bytes: Cursor<'a>,
}

pub fn slots<'a>(stream: &mut Cursor<'a>) -> Read<Vec<Slot<'a>>> {
    let count = stream.word()? as usize;
    if count > stream.left() / 4 {
        return Err((stream.pos - 4, "substitution count"));
    }
    let mut table = *stream;
    stream.take(count * 4)?;
    let mut values = Vec::with_capacity(count);
    for _ in 0..count {
        let size = table.short()? as usize;
        let kind = table.byte()?;
        if kind == 142 {
            return Err((table.pos - 1, "binary array without item lengths"));
        }
        if !matches!(kind, 0..=21 | 32 | 33 | 35 | 129..=141 | 143..=149 | 160 | 163) {
            return Err((table.pos - 1, "unknown substitution type"));
        }
        if table.byte()? != 0 {
            return Err((table.pos - 1, "reserved descriptor byte"));
        }
        let mut bytes = *stream;
        stream.take(size)?;
        bytes.end = stream.pos;
        // Apply the irregular Boolean rule to an entire array. Mixing
        // integers and truth values would lose the type of a bit mask.
        let mut kind = kind;
        if kind == 141 {
            let mut scan = bytes;
            while scan.left() > 0 {
                if scan.word()? > 1 {
                    kind = 135;
                }
            }
        }
        values.push(Slot { kind, bytes });
    }
    Ok(values)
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
