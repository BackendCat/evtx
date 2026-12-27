use crate::account::Level::{Damage, Info};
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

// What has to agree across chunks. Windows writes the file header only now
// and then. In a log that was copied while it was open (dirty), the header is
// older than the chunks, and that alone is no damage.
#[derive(Default)]
pub struct Sequence {
    first: u64,
    last: u64,
    count: u64,
    next_id: u64,
    /// Physical index and last record number of the preceding nonempty chunk.
    previous: Option<(u64, u64)>,
    initial: Option<u64>,
    unreadable_start: bool,
    /// The last occupied slot can lie beyond a stale count and before unused space.
    dirty_tail: Option<(u64, u64)>,
    /// First and last ID of the block with the highest IDs.
    newest: Option<(u64, u64)>,
    beyond: bool,
    seams: usize,
    dirty: bool,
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
        let flags = word(b, 120);
        self.dirty = flags & 1 != 0;
        self.no_crc = flags & 4 != 0;
        if self.count > (size - 4096) / 65536 {
            a.note(file, 42, "missing declared chunks", Damage)?;
        }
        if self.count > 0
            && (self.first >= self.count
                || self.last >= self.count
                || (self.last + 1) % self.count != self.first)
        {
            let level = if self.dirty { Info } else { Damage };
            a.note(file, 8, "inconsistent chunk numbers", level)?;
        }
        if self.dirty {
            a.note(file, 120, "dirty file header", Info)?;
        }
        if flags & !7 != 0 {
            a.note(file, 120, "unknown file flags", Info)?;
        }
        if self.no_crc {
            a.note(file, 120, "file declares no CRC", Info)?;
        }
        Ok(())
    }

    pub fn source(&self, base: u64) -> Option<&'static str> {
        (((base - 4096) / 65536) >= self.count).then_some("extra")
    }

    // An unreadable slot can hide the records needed to close the ring.
    fn unreadable_slot(&mut self) {
        self.unreadable_start |= self.initial.is_none();
        self.dirty_tail = None;
    }

    // A clean log ends at the declared count. For a dirty log the wrap
    // and the last occupied chunk are known only after reading the file.
    fn close_ring(&self, a: &mut Account, file: &str, tail: Option<(u64, u64)>) -> io::Result<()> {
        if self.unreadable_start {
            return Ok(());
        }
        if let (Some((last, number)), Some(initial)) = (tail, self.initial) {
            if (self.dirty || last >= self.first) && number.checked_add(1) != Some(initial) {
                a.note(file, 4096 + last * 65536 + 16, "broken circular sequence", Damage)?;
            }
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
        carved: bool,
    ) -> io::Result<()> {
        let index = if carved { 0 } else { (base - 4096) / 65536 };
        let previous = self.previous.take();
        if b.len() < 512 || &b[..8] != b"ElfChnk\0" {
            let blank = b.len() == 65536 && spans[0].2 == framing::ZERO;
            if index < self.count || !blank {
                self.unreadable_slot();
                if blank {
                    a.note(file, base, "declared chunk is empty", Damage)?;
                }
            }
            return Ok(());
        }
        if !carved && index >= self.count {
            // The events are read all the same.
            a.note(file, base, "chunk beyond declared count", Info)?;
            self.beyond = true;
        }
        let flags = word(b, 120);
        if flags & !7 != 0 {
            a.note(file, base + 120, "unknown chunk flags", Info)?;
        }
        if flags & 4 != 0 {
            a.note(file, base + 120, "chunk declares no CRC", Info)?;
        }
        if !carved && (flags & 4 != 0) != self.no_crc {
            a.note(file, base + 120, "CRC flags disagree", Damage)?;
        }
        let free = word(b, 48) as usize;
        if free < 512 || free > b.len() {
            self.unreadable_slot();
            return Ok(());
        }
        // The primary framing fault has its own span. A corrupt header
        // must not hide a second failure in the record data.
        if flags & 4 == 0
            && matches!(spans[0].2, framing::CHUNK_CRC | framing::CHUNK_SHAPE)
            && !framing::feed(0xffffffff, &b[512..free]) != word(b, 52)
        {
            a.note(file, base + 52, "record data CRC", Damage)?;
        }
        // Windows looks names and templates up here. This reader doesn't.
        if let Err((at, message)) = tables(b, free) {
            a.note(file, base + at as u64, message, Info)?;
        }
        let last = word(b, 44) as usize;
        if free == 512 {
            if last != 0 {
                self.unreadable_slot();
                a.note(file, base + 44, "last record in empty chunk", Damage)?;
            } else {
                // An empty chunk consumes no record numbers.
                self.previous = previous;
                if !self.dirty && index + 1 == self.count {
                    self.close_ring(a, file, self.previous)?;
                }
            }
            return Ok(());
        }
        let first_num = wide(b, 8);
        let last_num = wide(b, 16);
        let first_id = wide(b, 24);
        let last_id = wide(b, 32);
        if first_num > last_num || first_id > last_id || last_num - first_num != last_id - first_id
        {
            a.note(file, base + 8, "inconsistent number and ID ranges", Damage)?;
        }
        if (self.dirty || index < self.first) && self.initial.is_none() {
            self.initial = Some(first_num);
        }
        // A log of a fixed size goes round: once in a file, the newest chunk
        // stands before the oldest. A clean header says where.
        if let Some((before, n)) = previous {
            if n.checked_add(1) != Some(first_num) {
                let round = first_num <= n && self.seams == 0;
                if round && before < self.first && self.first <= index && index < self.count {
                    self.seams += 1;
                    a.wrap();
                } else if round && self.dirty {
                    self.seams += 1;
                    a.wrap();
                    a.note(file, base + 8, "oldest chunk follows the newest", Info)?;
                } else {
                    a.note(file, base + 8, "chunk out of sequence", Damage)?;
                }
            }
        }
        self.previous = Some((index, last_num));
        if self.dirty {
            self.dirty_tail = self.previous;
        } else if index + 1 == self.count {
            self.close_ring(a, file, self.previous)?;
        }
        if self.newest.is_none_or(|(_, newest)| last_id > newest) {
            self.newest = Some((first_id, last_id));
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
                    let at = base + start as u64 + 8;
                    a.note(file, at, "record ID out of sequence", Damage)?;
                    mismatch = true;
                }
                next = id.checked_add(1);
                last_seen = Some(id);
            } else {
                if end < free && matches!(label, framing::BAD_SIZE | framing::SIZE_COPY) {
                    let at = base + end as u64;
                    a.note(file, at, "framing resumed from live suffix", Info)?;
                }
                next = None;
                last_seen = None;
            }
        }
        if last_start != last {
            a.note(file, base + 44, "last record offset", Damage)?;
        }
        if last_seen != Some(last_id) {
            a.note(file, base + 32, "last record ID", Damage)?;
        }
        Ok(())
    }

    /// The header names the ID that the next record would get. A header that
    /// is behind its records is old. One that is ahead of them has seen
    /// records that are gone.
    pub fn finish(&mut self, a: &mut Account, file: &str) -> io::Result<()> {
        if self.dirty && self.seams > 0 {
            self.close_ring(a, file, self.dirty_tail)?;
        }
        let Some((start, newest)) = self.newest else {
            return Ok(());
        };
        if self.next_id > newest.saturating_add(1) {
            a.note(file, 24, "records after the last one are gone", Damage)?;
        } else if self.next_id <= newest {
            // Windows can write the header when it begins a block and leave
            // the flag clear. Then it names the first ID of that block.
            if self.dirty || self.beyond || self.next_id == start {
                a.note(file, 24, "next record ID is behind the records", Info)?;
            } else {
                a.note(file, 24, "records after a closed header", Damage)?;
            }
        }
        Ok(())
    }
}
