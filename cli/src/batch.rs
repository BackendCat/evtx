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
    pub length: usize,
}

pub struct Batch {
    pub spans: Vec<Span>,
    pub events: Vec<Event>,
    pub bytes: Vec<u8>,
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
        length: 0,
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
    let decoded = if matches!(mode, Format::Sigma) {
        chunk.decode(start + 24, end - 4).map(|tree| (tree, None))
    } else {
        chunk.read(start + 24, event.limit - 4, label == framing::SIZE_COPY)
    };
    match decoded {
        Ok((tree, fault)) => match render::record(
            line,
            mode,
            file,
            base + start as u64,
            id,
            wide(b, start + 16),
            &tree,
            fault.is_some(),
        ) {
            Ok(()) => {
                event.fault = fault;
                event.length = line.len();
            }
            Err(reason) => event.fault = Some((start, reason)),
        },
        Err(problem) => event.fault = Some(problem),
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
