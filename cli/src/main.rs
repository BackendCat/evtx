mod account;
mod batch;
mod check;
mod render;
mod sigma;
use batch::CHUNK;
use render::Format;
use std::collections::VecDeque;
use std::sync::{Mutex, mpsc};
use std::thread;

use account::Account;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Stdout, Write};

const USAGE: &str = "usage: evtx [--xml|--jsonl|--sigma] [--account-json] [--] FILE...\n";

fn word(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn wide(b: &[u8], i: usize) -> u64 {
    word(b, i) as u64 | ((word(b, i + 4) as u64) << 32)
}

struct Dump {
    account: Account,
    output: BufWriter<Stdout>,
    output_failed: bool,
    mode: Format,
    line: Vec<u8>,
}

impl Dump {
    // Losing the event sink must not truncate an independent account.
    // A buffered write can include bytes from earlier records.
    fn output_error(&mut self, file: &str) -> io::Result<()> {
        self.output_failed = true;
        self.account
            .note(file, 0, "event output failure, stream incomplete", true)
    }

    fn publish(&mut self, file: &str, base: u64, b: &[u8], event: batch::Event) -> io::Result<()> {
        let (start, end, label) = event.span;
        let partial = event.length != 0 && event.fault.is_some();
        self.account.span(
            file,
            b,
            base,
            (start, event.limit, label),
            event.id,
            event.fault,
            partial,
        )?;
        if event.limit < end {
            self.account.span(
                file,
                b,
                base,
                (event.limit, end, label),
                None,
                Some((event.limit, "gap after torn frame")),
                false,
            )?;
        }
        Ok(())
    }

    fn chunk(
        &mut self,
        sequence: &mut check::Sequence,
        file: &str,
        base: u64,
        b: &[u8],
        batch: batch::Batch,
    ) -> io::Result<()> {
        sequence.chunk(&mut self.account, file, base, b, &batch.spans)?;
        if batch.events.is_empty() {
            let mut chunk = binxml::Chunk::new(b);
            for span in batch.spans {
                let event =
                    batch::decode(self.mode, file, base, b, &mut chunk, span, &mut self.line);
                if !self.output_failed && self.output.write_all(&self.line[..event.length]).is_err()
                {
                    self.output_error(file)?;
                }
                self.publish(file, base, b, event)?;
            }
        } else {
            let mut pos = 0;
            for event in batch.events {
                let end = pos + event.length;
                if !self.output_failed && self.output.write_all(&batch.bytes[pos..end]).is_err() {
                    self.output_error(file)?;
                }
                self.publish(file, base, b, event)?;
                pos = end;
            }
        }
        Ok(())
    }

    // A reply channel per chunk gives the writer a physical ordering
    // independent of worker scheduling. Reuse the released input buffers.
    fn read(
        &mut self,
        path: &str,
        size: u64,
        input: &mut File,
        jobs: Option<mpsc::Sender<batch::Job>>,
        window: usize,
    ) -> io::Result<()> {
        let mut pending: VecDeque<mpsc::Receiver<batch::Ready>> = VecDeque::new();
        let mut sequence = check::Sequence::default();
        let mut base = 0u64;
        let mut bytes = vec![0u8; CHUNK];
        while base < size {
            let request = (size - base).min(if base == 0 { 4096 } else { CHUNK as u64 }) as usize;
            let mut used = 0;
            while used < request {
                match input.read(&mut bytes[used..request]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => used += n,
                }
            }
            if base == 0 {
                let block = &bytes[..used];
                sequence.header(&mut self.account, path, size, block)?;
                for span in framing::header(block) {
                    self.account
                        .span(path, block, base, span, None, None, false)?;
                }
            } else if let Some(sender) = &jobs {
                let (tx, rx) = mpsc::channel();
                bytes.truncate(used);
                if sender.send((base, bytes, tx)).is_err() {
                    return self
                        .account
                        .note(path, base, "chunk worker unavailable", true);
                }
                pending.push_back(rx);
                bytes = if pending.len() >= window {
                    let Ok((at, block, ready)) = pending.pop_front().unwrap().recv() else {
                        return self
                            .account
                            .note(path, base, "chunk worker disconnected", true);
                    };
                    self.chunk(&mut sequence, path, at, &block, ready)?;
                    block
                } else {
                    vec![0u8; CHUNK]
                };
            } else {
                let b = &bytes[..used];
                let batch = batch::Batch {
                    spans: framing::chunk(b),
                    events: Vec::new(),
                    bytes: Vec::new(),
                };
                self.chunk(&mut sequence, path, base, b, batch)?;
            }
            base += used as u64;
            if used != request {
                break;
            }
        }
        drop(jobs);
        for rx in pending {
            let Ok((at, block, ready)) = rx.recv() else {
                return self
                    .account
                    .note(path, base, "chunk worker disconnected", true);
            };
            self.chunk(&mut sequence, path, at, &block, ready)?;
        }
        if base < size {
            return self.account.note(path, base, "incomplete read", true);
        }
        if !matches!(input.read(&mut bytes[..1]), Ok(0)) {
            self.account.note(
                path,
                base,
                "unexpected data or read error after file size",
                true,
            )?;
        }
        Ok(())
    }

    fn file(&mut self, path: &str) -> io::Result<()> {
        let size = match fs::metadata(path) {
            Ok(m) if m.is_file() => m.len(),
            Ok(_) => return self.account.note(path, 0, "expected a regular file", true),
            Err(_) => return self.account.note(path, 0, "cannot stat file", true),
        };
        let mut input = match File::open(path) {
            Ok(f) => f,
            Err(_) => return self.account.note(path, 0, "cannot open file", true),
        };
        if size == 0 {
            return self.account.note(path, 0, "missing file header", true);
        }
        let lanes = if size <= 4096 + 4 * CHUNK as u64 {
            1
        } else {
            thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
                .min(8)
        };
        if lanes == 1 {
            return self.read(path, size, &mut input, None, 0);
        }
        let mode = self.mode;
        let (tx, rx) = mpsc::channel();
        let jobs = Mutex::new(rx);
        thread::scope(|scope| {
            let mut workers = 0;
            for _ in 0..lanes {
                if thread::Builder::new()
                    .spawn_scoped(scope, || batch::worker(mode, path, &jobs))
                    .is_err()
                {
                    break;
                }
                workers += 1;
            }
            let sender = if workers == 0 { None } else { Some(tx) };
            self.read(path, size, &mut input, sender, 3 * workers)
        })
    }
}

fn run() -> io::Result<bool> {
    let mut dump = Dump {
        output_failed: false,
        mode: Format::Json,
        line: Vec::new(),
        account: Account::new(),
        output: BufWriter::new(io::stdout()),
    };
    let mut options = true;
    let mut found = false;
    for arg in std::env::args_os().skip(1) {
        let Some(path) = arg.as_os_str().to_str() else {
            found = true;
            options = false;
            dump.account.note("", 0, "path is not UTF-8", true)?;
            continue;
        };
        if options && path.starts_with('-') {
            match path {
                "--xml" => dump.mode = Format::Xml,
                "--jsonl" => dump.mode = Format::Json,
                "--sigma" => dump.mode = Format::Sigma,
                "--account-json" => dump.account.json = true,
                "--" => options = false,
                "--help" | "-h" => {
                    io::stdout().write_all(USAGE.as_bytes())?;
                    return Ok(true);
                }
                _ => {
                    io::stderr().write_all(USAGE.as_bytes())?;
                    return Ok(false);
                }
            }
            continue;
        }
        found = true;
        options = false;
        dump.file(path)?;
        if !dump.output_failed && dump.output.flush().is_err() {
            dump.output_error(path)?;
        }
    }
    if !found {
        io::stderr().write_all(USAGE.as_bytes())?;
    }
    dump.account.flush()?;
    Ok(found && !dump.account.damaged)
}

fn main() {
    match run() {
        Ok(true) => (),
        Ok(false) => std::process::exit(1),
        Err(_) => {
            let _ = io::stderr().write_all(b"{\"kind\":\"error\",\"reason\":\"output failure\"}\n");
            std::process::exit(1);
        }
    }
}
