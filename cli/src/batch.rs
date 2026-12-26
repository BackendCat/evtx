use crate::{render, wide, word};
use render::Format;
use std::sync::{Mutex, mpsc};

pub const CHUNK: usize = 65536;

pub type Span = (usize, usize, u8);

// A record inside the bytes that another one claims behind its own event.
// The framer sees only the outer record, so this label is not one of its.
const HIDDEN: u8 = 255;

pub struct Event {
    pub span: Span,
    pub limit: usize,
    pub id: Option<u64>,
    pub fault: Option<binxml::Fault>,
    /// All of the event is there, and something else stands for one value.
    pub repaired: bool,
    pub length: usize,
    /// To the second, as in 2016-06-29 15:24:34.
    pub time: Option<String>,
    /// What to decode next: a record hidden in the rest of this one.
    pub hidden: Option<Span>,
}

pub struct Batch {
    pub spans: Vec<Span>,
    pub events: Vec<Event>,
    pub bytes: Vec<u8>,
}

// The time that the event itself gives. The one in the record's header is
// often zero in logs that were exported with a filter.
fn time(root: &binxml::Element, written: u64) -> Option<String> {
    for system in named(root, "System") {
        for created in named(system, "TimeCreated") {
            for (key, value) in &created.attributes {
                if key == "SystemTime" {
                    if let Some(text) = seconds(value) {
                        return Some(text);
                    }
                }
            }
        }
    }
    if written == 0 {
        return None;
    }
    seconds(&binxml::filetime(written))
}

fn named<'a>(from: &'a binxml::Element, name: &str) -> Vec<&'a binxml::Element> {
    let mut found = Vec::new();
    for child in &from.children {
        if let binxml::Node::Element(e) = child {
            if e.name == name {
                found.push(e);
            }
        }
    }
    found
}

fn seconds(text: &str) -> Option<String> {
    let head = text.as_bytes().get(..19)?;
    for (&b, &shape) in head.iter().zip(b"0000-00-00T00:00:00") {
        let fits = if shape == b'0' {
            b.is_ascii_digit()
        } else {
            b == shape
        };
        if !fits {
            return None;
        }
    }
    Some(text[..19].replace('T', " "))
}

// Tools that delete an event make the one before it longer. The removed one
// lies whole in the added bytes. Its last size can be overwritten.
fn hidden(b: &[u8], from: usize, end: usize) -> Option<usize> {
    (from..end.saturating_sub(27)).find(|&at| {
        let size = word(b, at + 4) as usize;
        word(b, at) == 0x2a2a && size >= 28 && size <= end - at
    })
}

/// For the framed events of a block, and for the hidden ones. They have a budget
/// of their own, or they could use up that of the real events behind them.
/// A quarter is enough for a full block of each public log.
pub fn readers(b: &[u8]) -> [binxml::Chunk<'_>; 2] {
    [binxml::Chunk::new(b, 1), binxml::Chunk::new(b, 4)]
}

/// Reads the event of one span. Decode `hidden` of the result next, until
/// there is none: together they fill the span.
pub fn decode(
    mode: Format,
    file: &str,
    base: u64,
    b: &[u8],
    readers: &mut [binxml::Chunk<'_>; 2],
    span: Span,
    line: &mut Vec<u8>,
) -> Event {
    let (start, end, label) = span;
    let mut event = Event {
        span,
        limit: end,
        id: None,
        fault: None,
        repaired: false,
        length: 0,
        time: None,
        hidden: None,
    };
    let mut stop = end;
    if label == HIDDEN {
        stop = start + word(b, start + 4) as usize;
    } else if label == framing::SIZE_COPY {
        let limit = framing::torn(b, start, end);
        if limit == start {
            return event;
        }
        event.limit = limit;
        stop = limit;
    } else if label != framing::CANDIDATE {
        return event;
    }

    let id = wide(b, start + 8);
    event.id = Some(id);
    let reader = &mut readers[usize::from(label == HIDDEN)];
    let decoded = reader.read(start + 24, stop - 4, label == framing::SIZE_COPY);
    // An event that can't be read doesn't say where it ends.
    let rest = match &decoded {
        Ok(decoded) => decoded.rest.or((label == HIDDEN).then_some(stop)),
        Err(_) => Some(start + 4),
    };
    if let Some(next) = rest.and_then(|from| hidden(b, from, end)) {
        event.hidden = Some((next, end, HIDDEN));
        event.span.1 = next;
        event.limit = next;
    }
    let mut decoded = match decoded {
        Ok(decoded) => decoded,
        Err(problem) => {
            event.fault = Some(problem);
            return event;
        }
    };
    if label == HIDDEN {
        decoded.fault = Some((start, "event hidden behind another"));
    }
    // JSON holds every character, so only XML has to replace one.
    let xml = matches!(mode, Format::Xml);
    let mut repair = decoded.marks.repair;
    if xml {
        repair = repair.or(decoded.marks.control);
    }
    let written = wide(b, start + 16);
    let partial = decoded.fault.is_some() || repair.is_some();
    let offset = base + start as u64;
    match render::record(line, mode, file, offset, id, written, &decoded.root, partial) {
        Ok(()) => {
            // Escapes for the terminal can grow a line after rendering.
            render::quiet(line, xml);
            if line.len() > render::LIMIT {
                event.fault = Some((start, "output limit"));
                return event;
            }
            event.repaired = decoded.fault.is_none() && repair.is_some();
            event.fault = decoded.fault.or(repair);
            event.length = line.len();
            event.time = time(&decoded.root, written);
        }
        Err(reason) => event.fault = Some((start, reason)),
    }
    event
}

// Keep a bounded amount of pending output. On overflow leave the
// entire chunk for the writer to decode one event at a time.
fn prepare(mode: Format, file: &str, base: u64, b: &[u8], line: &mut Vec<u8>, emit: bool) -> Batch {
    let spans = framing::chunk(b);
    let mut events = Vec::with_capacity(spans.len());
    let mut output = Vec::new();
    let mut readers = readers(b);
    'spans: for &span in &spans {
        let mut next = Some(span);
        while let Some(span) = next {
            let event = decode(mode, file, base, b, &mut readers, span, line);
            if emit && output.len() + event.length > 512 * 1024 {
                events.clear();
                output.clear();
                break 'spans;
            }
            // An overview needs the render checks and lengths, but never
            // writes the lines. Avoid retaining a copy in every queued batch.
            if emit {
                output.extend_from_slice(&line[..event.length]);
            }
            next = event.hidden;
            events.push(event);
        }
    }
    Batch {
        spans,
        events,
        bytes: output,
    }
}

pub type Ready = (u64, Vec<u8>, Batch);
pub type Job = (u64, Vec<u8>, mpsc::Sender<Ready>);

pub fn worker(mode: Format, file: &str, jobs: &Mutex<mpsc::Receiver<Job>>, emit: bool) {
    let mut line = Vec::new();
    loop {
        let job = jobs.lock().unwrap().recv();
        let Ok((base, bytes, reply)) = job else { break };
        let batch = prepare(mode, file, base, &bytes, &mut line, emit);
        if reply.send((base, bytes, batch)).is_err() {
            break;
        }
    }
}
