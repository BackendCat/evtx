use crate::Read;

// Positions stay relative to the chunk even inside a substitution.
#[derive(Clone, Copy)]
pub struct Cursor<'a> {
    pub chunk: &'a [u8],
    pub pos: usize,
    pub end: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(chunk: &'a [u8], pos: usize, end: usize) -> Read<Self> {
        if pos > end || end > chunk.len() || chunk.len() > 65536 {
            return Err((pos, "outside chunk"));
        }
        Ok(Self { chunk, pos, end })
    }

    pub fn left(&self) -> usize {
        self.end - self.pos
    }

    pub fn take(&mut self, size: usize) -> Read<&'a [u8]> {
        if size > self.left() {
            return Err((self.pos, "truncated field"));
        }
        let start = self.pos;
        self.pos += size;
        Ok(&self.chunk[start..self.pos])
    }

    pub fn byte(&mut self) -> Read<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn short(&mut self) -> Read<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn word(&mut self) -> Read<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn wide(&mut self) -> Read<u64> {
        let low = self.word()? as u64;
        Ok(low | ((self.word()? as u64) << 32))
    }
}
