use crate::{Account, wide, word};
use std::io;

// Heads and links are untrusted. A visited bit is shared by all chains
// so a pair of buckets cannot keep asking to walk the same list.
fn tables(b: &[u8], end: usize) -> Result<(), binxml::Fault> {
    let mut name_bytes = 0;
    let mut seen = vec![0u8; 8192];
    for head in (128..512).step_by(4) {
        let mut link = head;
        loop {
            let at = word(b, link) as usize;
            if at == 0 {
                break;
            }
            if at < 512 || at + 10 > end {
                return Err((link, "table link outside live data"));
            }
            let bit = 1 << (at % 8);
            if seen[at / 8] & bit != 0 {
                return Err((link, "table cycle or duplicate entry"));
            }
            seen[at / 8] |= bit;
            if head < 384 {
                let chars = u16::from_le_bytes([b[at + 6], b[at + 7]]) as usize;
                let stop = at + 8 + 2 * chars;
                if chars == 0 || stop + 2 > end || b[stop] != 0 || b[stop + 1] != 0 {
                    return Err((at + 6, "invalid name in table"));
                }
                name_bytes += 2 * chars + 10;
                if name_bytes > end - 512 {
                    return Err((at, "overlapping name entries"));
                }
                let hash = binxml::name_hash(&b[at + 8..stop]);
                if hash != u16::from_le_bytes([b[at + 4], b[at + 5]]) {
                    return Err((at + 4, "XML name hash in table"));
                }
                if hash as usize % 64 != (head - 128) / 4 {
                    return Err((head, "wrong name bucket"));
                }
            } else {
                if at + 24 > end {
                    return Err((link, "short template in table"));
                }
                let n = word(b, at + 20) as usize;
                if n == 0 || at + 24 + n > end {
                    return Err((at + 20, "invalid template in table"));
                }
            }
            link = at;
        }
    }
    Ok(())
}

#[derive(Default)]
pub struct Sequence {
    first: u64,
    last: u64,
    count: u64,
    next_id: u64,
    previous: Option<u64>,
    initial: Option<u64>,
    no_crc: bool,
}

impl Sequence {
    pub fn header(&mut self, a: &mut Account, file: &str, size: u64, b: &[u8]) -> io::Result<()> {
        if b.len() != 4096 {
            return Ok(());
        }
        self.first = wide(b, 8);
        self.last = wide(b, 16);
        self.next_id = wide(b, 24);
        self.count = u16::from_le_bytes([b[42], b[43]]) as u64;
        if self.count > (size - 4096) / 65536 {
            a.note(file, 42, "missing declared chunks", true)?;
        }
        if self.count > 0
            && (self.first >= self.count
                || self.last >= self.count
                || (self.last + 1) % self.count != self.first)
        {
            a.note(file, 8, "inconsistent chunk numbers", true)?;
        }
        let flags = word(b, 120);
        if flags & 1 != 0 {
            a.note(file, 120, "dirty file header", false)?;
        }
        if flags & !7 != 0 {
            a.note(file, 120, "unknown file flags", true)?;
        }
        self.no_crc = flags & 4 != 0;
        if self.no_crc {
            a.note(file, 120, "file declares no CRC", false)?;
        }
        Ok(())
    }

    pub fn chunk(
        &mut self,
        a: &mut Account,
        file: &str,
        base: u64,
        b: &[u8],
        spans: &[(usize, usize, u8)],
    ) -> io::Result<()> {
        let index = (base - 4096) / 65536;
        let previous = self.previous.take();
        if b.len() < 512 || &b[..8] != b"ElfChnk\0" {
            if index < self.count && b.len() == 65536 && spans[0].2 == framing::ZERO {
                a.note(file, base, "declared chunk is empty", true)?;
            }
            return Ok(());
        }
        if index >= self.count {
            a.note(file, base, "chunk beyond declared count", true)?;
        }
        let flags = word(b, 120);
        if flags & !7 != 0 {
            a.note(file, base + 120, "unknown chunk flags", true)?;
        }
        if flags & 4 != 0 {
            a.note(file, base + 120, "chunk declares no CRC", false)?;
        }
        if (flags & 4 != 0) != self.no_crc {
            a.note(file, base + 120, "CRC flags disagree", true)?;
        }
        let free = word(b, 48) as usize;
        if free < 512 || free > b.len() {
            return Ok(());
        }
        // The primary framing fault has its own span. A corrupt header
        // must not hide a second failure in the record data.
        if spans[0].2 == framing::CHUNK_CRC
            && !framing::feed(0xffffffff, &b[512..free]) != word(b, 52)
        {
            a.note(file, base + 52, "record data CRC", true)?;
        }
        if let Err((at, message)) = tables(b, free) {
            a.note(file, base + at as u64, message, true)?;
        }
        let last = word(b, 44) as usize;
        if free == 512 {
            if last != 0 {
                a.note(file, base + 44, "last record in empty chunk", true)?;
            }
            return Ok(());
        }
        let first_num = wide(b, 8);
        let last_num = wide(b, 16);
        let first_id = wide(b, 24);
        let last_id = wide(b, 32);
        if first_num > last_num || first_id > last_id || last_num - first_num != last_id - first_id
        {
            a.note(file, base + 8, "inconsistent number and ID ranges", true)?;
        }
        if index == 0 {
            self.initial = Some(first_num);
        }
        if index != self.first {
            if let Some(n) = previous {
                if n.checked_add(1) != Some(first_num) {
                    a.note(file, base + 8, "chunk out of sequence", true)?;
                }
            }
        }
        if index + 1 == self.count && self.first > 0 && last_num.checked_add(1) != self.initial {
            a.note(file, base + 16, "broken circular sequence", true)?;
        }
        self.previous = Some(last_num);
        if index == self.last && last_id.checked_add(1) != Some(self.next_id) {
            a.note(file, 24, "next record ID disagrees with last chunk", true)?;
        }
        let mut next = Some(first_id);
        let mut last_start = 0;
        let mut last_seen = None;
        let mut mismatch = false;
        for &(start, end, label) in spans {
            if start < 512 || start >= free {
                continue;
            }
            last_start = start;
            if label == framing::CANDIDATE {
                let id = wide(b, start + 8);
                if !mismatch && next.is_some() && next != Some(id) {
                    a.note(
                        file,
                        base + start as u64 + 8,
                        "record ID out of sequence",
                        true,
                    )?;
                    mismatch = true;
                }
                next = id.checked_add(1);
                last_seen = Some(id);
            } else {
                if end < free && matches!(label, framing::BAD_SIZE | framing::SIZE_COPY) {
                    a.note(
                        file,
                        base + end as u64,
                        "framing resumed from live suffix",
                        false,
                    )?;
                }
                next = None;
                last_seen = None;
            }
        }
        if last_start != last {
            a.note(file, base + 44, "last record offset", true)?;
        }
        if last_seen != Some(last_id) {
            a.note(file, base + 32, "last record ID", true)?;
        }
        Ok(())
    }
}
