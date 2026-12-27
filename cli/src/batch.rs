use crate::{render, wide};
use render::Format;
use std::sync::{Mutex, mpsc};

pub const CHUNK: usize = 65536;

pub type Span = (usize, usize, u8);

// A record inside the bytes that another one claims behind its own event.
// The framer sees only the outer record, so this label is not one of its.
const HIDDEN: u8 = 255;
// The same in slack. Whatever is found there is old bytes, and hides nothing.
const OLD: u8 = 252;
use framing::STALE;

#[derive(Clone, Copy)]
pub struct Options {
    pub mode: Format,
    pub recover: bool,
    pub summary: bool,
    pub source: Option<&'static str>,
}

// The original spans still drive the header and sequence checks. Only
// subdivide a slack span when asked. Never cross a chunk boundary.
pub fn expand(b: &[u8], spans: &[Span]) -> Vec<Span> {
    let mut parts = Vec::with_capacity(spans.len());
    for &(at, end, label) in spans {
        if label == framing::SLACK {
            parts.extend(framing::slack(&b[..end], at));
        } else {
            parts.push((at, end, label));
        }
    }
    parts
}

pub struct Event {
    pub span: Span,
    pub limit: usize,
    pub id: Option<u64>,
    pub source: Option<&'static str>,
    pub clear: u16,
    pub target: Option<String>,
    pub summarize: bool,
    pub original_id: Option<u64>,
    pub fault: Option<binxml::Fault>,
    /// All of the event is there, and something else stands for one value.
    pub repaired: bool,
    pub length: usize,
    pub omitted: bool,
    /// UTC, with fractional seconds for the summary.
    pub time: Option<String>,
    /// What to decode next: a record hidden in the rest of this one.
    pub next: Option<Span>,
}

pub struct Batch {
    pub spans: Vec<Span>,
    pub events: Vec<Event>,
    pub bytes: Vec<u8>,
}

// The time that the event itself gives. The one in the record's header is
// often zero in logs that were exported with a filter.
fn time(root: &binxml::Element, written: u64, precise: bool) -> Option<String> {
    for system in named(root, "System") {
        for created in named(system, "TimeCreated") {
            for (key, value) in &created.attributes {
                if key == "SystemTime" {
                    if let Some(text) = seconds(value, precise) {
                        return Some(text);
                    }
                }
            }
        }
    }
    if written == 0 {
        return None;
    }
    seconds(&binxml::filetime(written), precise)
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

fn seconds(text: &str, precise: bool) -> Option<String> {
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
    let mut stamp = text[..19].replace('T', " ");
    let tail = &text[19..];
    let digits = tail.strip_suffix('Z').unwrap_or(tail);
    let part = digits.strip_prefix('.').unwrap_or("");
    if (!digits.is_empty() && part.is_empty()) || part.len() > 7
        || !part.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if precise {
        stamp.push('.');
        stamp.push_str(part);
        for _ in part.len()..7 {
            stamp.push('0');
        }
    }
    Some(stamp)
}

// Tools that delete an event make the one before it longer. The removed one
// lies whole in the added bytes. Its last size can be overwritten.
pub fn candidate(b: &[u8], from: usize, end: usize, strict: bool) -> Option<usize> {
    (from..end.saturating_sub(27)).find(|&at| {
        b[at] == 42 && framing::recovery(b, at, end, strict) != at
    })
}

fn text(parent: &binxml::Element, name: &str) -> Option<String> {
    let children = named(parent, name);
    let [element] = children.as_slice() else { return None };
    let mut text = String::new();
    for child in &element.children {
        let binxml::Node::Text(value) = child else { return None };
        text.push_str(value);
    }
    Some(text)
}

// Numbers are provider-specific. In System, event 104 may name a different
// log as the target. Count notices in this file, without inferring the target.
fn details(root: &binxml::Element) -> (u16, Option<u64>) {
    let systems = named(root, "System");
    let [system] = systems.as_slice() else { return (0, None) };
    let id = text(system, "EventRecordID").and_then(|n| n.parse::<u64>().ok());
    let providers = named(system, "Provider");
    let [provider] = providers.as_slice() else { return (0, id) };
    if !provider.attributes.iter().any(|(k, v)| k == "Name" && v.eq_ignore_ascii_case("Microsoft-Windows-Eventlog")) {
        return (0, id);
    }
    let number = text(system, "EventID").and_then(|s| s.parse::<u16>().ok());
    let clear = match (text(system, "Channel").as_deref(), number) {
        (Some("Security"), Some(1102)) => 1102,
        (Some("System"), Some(104)) => 104,
        _ => 0,
    };
    (clear, id)
}

fn target(root: &binxml::Element, clear: u16) -> Option<String> {
    if clear == 1102 {
        return Some("Security".to_string());
    }
    if clear == 104 {
        let data = named(root, "UserData");
        let [user] = data.as_slice() else { return None };
        let notices = named(user, "LogFileCleared");
        let [notice] = notices.as_slice() else { return None };
        let channel = text(notice, "Channel")?;
        if (1..=256).contains(&channel.len()) && channel != "[missing]" {
            return Some(channel);
        }
    }
    None
}

/// For the framed events of a block, and for the hidden ones. They have a budget
/// of their own, or they could use up that of the real events behind them.
/// A quarter is enough for a full block of each public log.
pub fn readers(b: &[u8]) -> [binxml::Chunk<'_>; 2] {
    [binxml::Chunk::new(b, 1), binxml::Chunk::new(b, 4)]
}

/// Reads the event of one span. Decode `next` of the result next, until
/// there is none: together they fill the span.
pub fn decode(
    options: Options,
    file: &str,
    base: u64,
    b: &[u8],
    readers: &mut [binxml::Chunk<'_>; 2],
    span: Span,
    line: &mut Vec<u8>,
) -> Event {
    let mode = options.mode;
    let (start, end, label) = span;
    let source = match label {
        HIDDEN => Some("covered"),
        STALE | OLD => Some("slack"),
        _ => options.source,
    };
    let mut event = Event {
        span,
        limit: end,
        id: None,
        source,
        clear: 0,
        target: None,
        summarize: options.summary,
        original_id: None,
        fault: None,
        repaired: false,
        length: 0,
        omitted: false,
        time: None,
        next: None,
    };
    let inner = matches!(label, HIDDEN | OLD);
    let mut stop = end;
    if inner {
        stop = framing::recovery(b, start, end, false);
    } else if label == framing::SIZE_COPY {
        let limit = framing::torn(b, start, end);
        if limit == start {
            return event;
        }
        event.limit = limit;
        stop = limit;
    } else if label != framing::CANDIDATE && label != STALE {
        return event;
    }

    let id = wide(b, start + 8);
    event.id = Some(id);
    let reader = &mut readers[usize::from(inner || label == STALE)];
    // The last hidden record can share the size copy of a longer
    // enclosing record. Any other mismatch needs a partial mark.
    let mut torn = label == framing::SIZE_COPY;
    if inner {
        let copy = crate::word(b, stop - 4) as usize;
        torn = copy != stop - start && !(stop == end && copy > stop - start
            && copy <= stop && framing::recovery(b, stop - copy, stop, true) == stop);
    }
    let decoded = reader.read(start + 24, stop - 4, torn);
    // An event that can't be read doesn't say where it ends.
    let rest = match &decoded {
        Ok(decoded) => decoded.rest.or(inner.then_some(stop)),
        Err(_) => Some(start + 4),
    };
    if let Some(next) = rest.and_then(|from| candidate(b, from, end, false)) {
        event.next = Some((next, end, if source == Some("slack") { OLD } else { HIDDEN }));
        event.span.1 = next;
        event.limit = next;
    }
    if inner {
        event.limit = event.limit.min(stop);
    }
    let decoded = match decoded {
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
    let written = wide(b, start + 16);
    let partial = decoded.fault.is_some() || repair.is_some();
    let offset = base + start as u64;
    // Charge only this event's part of the account. It ends before any
    // covered record, so no two events can spend the same input bytes.
    let span_bytes = event.limit - start;
    event.omitted = true;
    match render::record(line, mode, file, offset, id, written, &decoded.root, partial, source, span_bytes) {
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
            event.omitted = false;
            event.time = time(&decoded.root, written, options.summary);
            if options.summary {
                (event.clear, event.original_id) = details(&decoded.root);
                if !partial || event.clear == 1102 {
                    event.target = target(&decoded.root, event.clear);
                }
            }
        }
        Err(reason) => event.fault = Some((start, reason)),
    }
    event
}

// Keep a bounded amount of pending output. On overflow leave the
// entire chunk for the writer to decode one event at a time.
fn prepare(options: Options, file: &str, base: u64, b: &[u8], line: &mut Vec<u8>, emit: bool) -> Batch {
    let spans = framing::chunk(b);
    let mut events = Vec::with_capacity(spans.len());
    let mut output = Vec::new();
    let mut readers = readers(b);
    let expanded;
    let ranges = if options.recover {
        expanded = expand(b, &spans);
        &expanded
    } else {
        &spans
    };
    'spans: for &span in ranges {
        let mut next = Some(span);
        while let Some(span) = next {
            let event = decode(options, file, base, b, &mut readers, span, line);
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
            next = event.next;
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
pub type Job = (u64, Vec<u8>, Options, mpsc::Sender<Ready>);

pub fn worker(file: &str, jobs: &Mutex<mpsc::Receiver<Job>>, emit: bool) {
    let mut line = Vec::new();
    loop {
        let job = jobs.lock().unwrap().recv();
        let Ok((base, bytes, options, reply)) = job else { break };
        let batch = prepare(options, file, base, &bytes, &mut line, emit);
        if reply.send((base, bytes, batch)).is_err() {
            break;
        }
    }
}
