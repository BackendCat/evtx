use crate::{render, word};
use framing::*;
use std::io::{self, BufWriter, Stderr, Write};

pub struct Account {
    pub json: bool,
    pub damaged: bool,
    out: BufWriter<Stderr>,
    buf: Vec<u8>,
}

impl Account {
    pub fn new() -> Self {
        Self {
            json: false,
            damaged: false,
            out: BufWriter::new(io::stderr()),
            buf: Vec::new(),
        }
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }

    pub fn note(&mut self, file: &str, at: u64, why: &str, fault: bool) -> io::Result<()> {
        self.damaged |= fault;
        let kind = if fault { "error" } else { "info" };
        self.line(file, None, kind, None, Some((at, why)))
    }

    pub fn span(
        &mut self,
        file: &str,
        block: &[u8],
        base: u64,
        range: (usize, usize, u8),
        id: Option<u64>,
        error: Option<binxml::Fault>,
        partial: bool,
    ) -> io::Result<()> {
        let (start, end, code) = range;
        let (kind, fault) = if let Some(f) = error {
            (if partial { "partial" } else { "unreadable" }, Some(f))
        } else {
            match code {
                FILE_HEADER => ("file-header", None),
                CHUNK_HEADER => ("chunk-header", None),
                CANDIDATE => ("record", None),
                ZERO => ("zero", None),
                _ => ("unreadable", Some(reason(block, start, code))),
            }
        };
        self.damaged |= fault.is_some();
        self.line(
            file,
            Some((base + start as u64, base + end as u64)),
            kind,
            id,
            fault.map(|(at, message)| (base + at as u64, message)),
        )
    }

    fn line(
        &mut self,
        file: &str,
        span: Option<(u64, u64)>,
        kind: &str,
        id: Option<u64>,
        fault: Option<(u64, &str)>,
    ) -> io::Result<()> {
        let buf = &mut self.buf;
        buf.clear();
        if self.json {
            buf.extend_from_slice(b"{\"file\":");
        }
        render::string(buf, file);
        if self.json {
            buf.extend_from_slice(format!(",\"kind\":\"{}\"", kind).as_bytes());
            if let Some((a, b)) = span {
                buf.extend_from_slice(format!(",\"start\":\"{}\",\"end\":\"{}\"", a, b).as_bytes());
            }
            if let Some(n) = id {
                buf.extend_from_slice(format!(",\"id\":\"{}\"", n).as_bytes());
            }
            if let Some((at, message)) = fault {
                buf.extend_from_slice(format!(",\"at\":\"{}\",\"reason\":", at).as_bytes());
                render::string(buf, message);
            }
            buf.push(125);
        } else {
            if let Some((a, b)) = span {
                buf.extend_from_slice(format!(" [{},{})", a, b).as_bytes());
            }
            buf.push(32);
            buf.extend_from_slice(kind.as_bytes());
            if let Some(n) = id {
                buf.extend_from_slice(format!(" id={}", n).as_bytes());
            }
            if let Some((at, message)) = fault {
                buf.extend_from_slice(format!(" at {} {}", at, message).as_bytes());
            }
        }
        buf.push(10);
        self.out.write_all(buf)
    }
}

fn reason(b: &[u8], start: usize, code: u8) -> binxml::Fault {
    match code {
        SHORT_FILE => (b.len(), "short file header"),
        FILE_MAGIC => (0, "file signature"),
        FILE_SHAPE => (32, "header sizes or version"),
        FILE_CRC => (124, "file CRC"),
        PADDING => (nonzero(b, 128), "file header padding"),
        SHORT_CHUNK => (b.len(), "short chunk"),
        CHUNK_MAGIC => (0, "chunk signature"),
        FREE_OFFSET => (48, "free space offset"),
        CHUNK_SHAPE => (40, "chunk header size"),
        CHUNK_CRC => (124, "chunk header CRC"),
        EVENTS_CRC => (52, "record data CRC"),
        BAD_SIZE => (start + 4, "record size"),
        RECORD_MAGIC => (start, "record signature"),
        SIZE_COPY => (start + word(b, start + 4) as usize - 4, "record size copy"),
        SLACK => (nonzero(b, start), "nonzero slack"),
        SHORT_RECORD => (start, "short record"),
        _ => (start, "unknown span"),
    }
}

fn nonzero(b: &[u8], start: usize) -> usize {
    start + b[start..].iter().position(|&x| x != 0).unwrap_or(0)
}
