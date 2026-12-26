use crate::overview::Log;
use crate::{batch, render, word};
use framing::*;
use std::io::{self, BufWriter, Stderr, Write};

/// What a line of the account means for the person who wants the events.
#[derive(Clone, Copy, PartialEq)]
pub enum Level {
    /// No event is missing or changed by this.
    Info,
    /// Events can be missing, incomplete or changed here.
    Damage,
    /// The program couldn't do its work. That says nothing about the log.
    Failure,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Listing {
    Off,
    Text,
    Json,
}

pub const OUTSIDE: u8 = 253;

pub struct Account {
    pub listing: Listing,
    pub damaged: bool,
    pub failed: bool,
    pub logs: Vec<Log>,
    out: BufWriter<Stderr>,
    buf: Vec<u8>,
    quoted_file: Vec<u8>,
    // Where the next span of the current file has to begin.
    reached: u64,
}

impl Account {
    pub fn new() -> Self {
        Self {
            listing: Listing::Off,
            damaged: false,
            failed: false,
            logs: Vec::new(),
            out: BufWriter::new(io::stderr()),
            buf: Vec::new(),
            quoted_file: Vec::new(),
            reached: 0,
        }
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }

    /// Text for people, beside the listing.
    pub fn say(&mut self, text: &[u8]) -> io::Result<()> {
        self.out.write_all(text)
    }

    pub fn begin(&mut self, file: &str) {
        self.reached = 0;
        self.logs.push(Log::new(file));
        self.quoted_file.clear();
        if self.listing != Listing::Off {
            render::string(&mut self.quoted_file, file);
        }
    }

    /// Each byte that was read has to lie in exactly one span.
    pub fn end(&mut self, file: &str, read: u64) -> io::Result<()> {
        if self.reached != read {
            let at = self.reached;
            self.note(file, at, "account does not cover the file", Level::Failure)?;
        }
        Ok(())
    }

    fn count(&mut self, level: Level, at: u64, size: u64, why: &'static str) {
        self.damaged |= level == Level::Damage;
        self.failed |= level == Level::Failure;
        if let Some(log) = self.logs.last_mut() {
            log.found(level, at, size, why);
        }
    }

    pub fn note(
        &mut self,
        file: &str,
        at: u64,
        why: &'static str,
        level: Level,
    ) -> io::Result<()> {
        self.count(level, at, 0, why);
        let kind = if level == Level::Info { "info" } else { "error" };
        self.line(file, None, kind, None, Some((at, why)), level, None)
    }

    pub fn event(&mut self, event: &batch::Event) {
        if let Some(log) = self.logs.last_mut() {
            log.event(event);
        }
    }

    pub fn wrap(&mut self) {
        if let Some(log) = self.logs.last_mut() {
            log.summary.wrap();
        }
    }

    pub fn span(
        &mut self,
        file: &str,
        block: &[u8],
        base: u64,
        range: (usize, usize, u8),
        id: Option<u64>,
        error: Option<binxml::Fault>,
        event: Option<bool>,
        source: Option<&str>,
    ) -> io::Result<()> {
        let (start, end, code) = range;
        // Windows reuses a block without clearing it, so torn records in its
        // unused space are usual. No event of the log is lost by them.
        // A decoded event omitted by the flat key limit is an output loss,
        // even if the caller asked for it from slack.
        let torn = source == Some("slack") && error.is_some_and(|(_, why)| why != crate::flat::KEY_LIMIT);
        let (kind, fault, level) = if let Some(f) = error {
            let lost = if torn { Level::Info } else { Level::Damage };
            match event {
                Some(_) if source == Some("covered") => ("partial", Some(f), Level::Damage),
                Some(true) => ("partial", Some(f), Level::Info),
                Some(false) => ("partial", Some(f), lost),
                None => ("unreadable", Some(f), lost),
            }
        } else if source == Some("covered") {
            ("record", Some((start, "event hidden behind another")), Level::Damage)
        } else if source == Some("slack") {
            ("record", Some((start, "event in slack")), Level::Info)
        } else {
            match code {
                FILE_HEADER => ("file-header", None, Level::Info),
                CHUNK_HEADER => ("chunk-header", None, Level::Info),
                CANDIDATE => ("record", None, Level::Info),
                ZERO => ("zero", None, Level::Info),
                // Behind the last record. Often the rest of older ones.
                SLACK if block[start..end].iter().all(|&x| x == 0) => ("zero", None, Level::Info),
                SLACK => ("unused", Some(reason(block, start, code)), Level::Info),
                PADDING => ("file-header", Some(reason(block, start, code)), Level::Info),
                _ => ("unreadable", Some(reason(block, start, code)), Level::Damage),
            }
        };
        let (from, to) = (base + start as u64, base + end as u64);
        if from != self.reached {
            self.note(file, from, "account does not cover the file", Level::Failure)?;
        }
        self.reached = to;
        if let Some((at, why)) = fault {
            // A wrong checksum in a header loses the header, not events.
            // Bytes behind an event begin at the fault, not at the event. In a
            // template they can lie outside this range.
            let lost = if start == 0 && end <= 4096 {
                0
            } else if why == "bytes after end token" && (start..end).contains(&at) {
                (end - at) as u64
            } else {
                to - from
            };
            let why = if torn { "nonzero slack" } else { why };
            self.count(level, base + at as u64, lost, why);
        }
        if code == SLACK {
            if let Some(log) = self.logs.last_mut() {
                log.old += left_over(&block[start..end]);
            }
        }
        self.line(
            file,
            Some((from, to)),
            kind,
            id,
            fault.map(|(at, message)| (base + at as u64, message)),
            level,
            source,
        )
    }

    fn line(
        &mut self,
        file: &str,
        span: Option<(u64, u64)>,
        kind: &str,
        id: Option<u64>,
        fault: Option<(u64, &str)>,
        level: Level,
        source: Option<&str>,
    ) -> io::Result<()> {
        if self.listing == Listing::Off {
            return Ok(());
        }
        let json = self.listing == Listing::Json;
        let buf = &mut self.buf;
        buf.clear();
        if json {
            buf.extend_from_slice(b"{\"file\":");
        }
        // Every span of this file repeats the same quoted path.
        if !self.quoted_file.is_empty() && self.logs.last().is_some_and(|log| log.name == file) {
            buf.extend_from_slice(&self.quoted_file);
        } else {
            render::string(buf, file);
        }
        if json {
            write!(buf, ",\"kind\":\"{}\"", kind)?;
            if let Some(origin) = source {
                buf.extend_from_slice(b",\"source\":");
                render::string(buf, origin);
            }
            if let Some((a, b)) = span {
                write!(buf, ",\"start\":\"{}\",\"end\":\"{}\"", a, b)?;
            }
            if let Some(n) = id {
                write!(buf, ",\"id\":\"{}\"", n)?;
            }
            if let Some((at, message)) = fault {
                write!(buf, ",\"at\":\"{}\",\"reason\":", at)?;
                render::string(buf, message);
            }
            if level == Level::Damage {
                buf.extend_from_slice(b",\"damage\":true");
            }
            buf.push(125);
        } else {
            if let Some((a, b)) = span {
                write!(buf, " [{},{})", a, b)?;
            }
            buf.push(32);
            buf.extend_from_slice(kind.as_bytes());
            if let Some(origin) = source {
                buf.push(32);
                buf.extend_from_slice(origin.as_bytes());
            }
            if let Some(n) = id {
                write!(buf, " id={}", n)?;
            }
            if let Some((at, message)) = fault {
                write!(buf, " at {} {}", at, message)?;
            }
            if level == Level::Damage {
                buf.extend_from_slice(b" DAMAGE");
            }
        }
        buf.push(10);
        render::quiet(&mut self.buf, false);
        self.out.write_all(&self.buf)
    }
}

/// How many whole records lie in unused bytes: signature, size and the
/// repeated size agree. What is in them isn't looked at.
fn left_over(b: &[u8]) -> u64 {
    let mut found = 0;
    let mut i = 0;
    while let Some(start) = batch::candidate(b, i, b.len(), true) {
        found += 1;
        i = framing::recovery(b, start, b.len(), true);
    }
    found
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
        OUTSIDE => (start, "outside chunk"),
        SHORT_RECORD => (start, "short record"),
        _ => (start, "unknown span"),
    }
}

fn nonzero(b: &[u8], start: usize) -> usize {
    start + b[start..].iter().position(|&x| x != 0).unwrap_or(0)
}
