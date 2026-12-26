use crate::{render, wide};
use render::Format;
use std::sync::{Mutex, mpsc};

pub const CHUNK: usize = 65536;

pub type Span = (usize, usize, u8);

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

pub fn decode(
    mode: Format,
    file: &str,
    base: u64,
    b: &[u8],
    chunk: &mut binxml::Chunk<'_>,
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
    };
    if label == framing::SIZE_COPY && !matches!(mode, Format::Sigma) {
        let limit = framing::torn(b, start, end);
        if limit == start {
            return event;
        }
        event.limit = limit;
    } else if label != framing::CANDIDATE {
        return event;
    }

    let id = wide(b, start + 8);
    event.id = Some(id);
    let decoded = match chunk.read(start + 24, event.limit - 4, label == framing::SIZE_COPY) {
        Ok(decoded) => decoded,
        Err(problem) => {
            event.fault = Some(problem);
            return event;
        }
    };
    // JSON holds every character, so only XML has to replace one.
    let xml = matches!(mode, Format::Xml);
    let mut repair = decoded.marks.repair;
    if xml {
        repair = repair.or(decoded.marks.control);
    }
    // Rules must never match a placeholder or a recovered fragment.
    if matches!(mode, Format::Sigma) {
        if let Some(problem) = decoded.fault.or(repair) {
            event.fault = Some(problem);
            return event;
        }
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
fn prepare(mode: Format, file: &str, base: u64, b: &[u8], line: &mut Vec<u8>) -> Batch {
    let spans = framing::chunk(b);
    let mut events = Vec::with_capacity(spans.len());
    let mut output = Vec::new();
    let mut chunk = binxml::Chunk::new(b);
    for &span in &spans {
        let event = decode(mode, file, base, b, &mut chunk, span, line);
        if output.len() + event.length > 512 * 1024 {
            events.clear();
            output.clear();
            break;
        }
        output.extend_from_slice(&line[..event.length]);
        events.push(event);
    }
    Batch {
        spans,
        events,
        bytes: output,
    }
}

pub type Ready = (u64, Vec<u8>, Batch);
pub type Job = (u64, Vec<u8>, mpsc::Sender<Ready>);

pub fn worker(mode: Format, file: &str, jobs: &Mutex<mpsc::Receiver<Job>>) {
    let mut line = Vec::new();
    loop {
        let job = jobs.lock().unwrap().recv();
        let Ok((base, bytes, reply)) = job else { break };
        let batch = prepare(mode, file, base, &bytes, &mut line);
        if reply.send((base, bytes, batch)).is_err() {
            break;
        }
    }
}
