mod account;
mod batch;
mod check;
mod explain;
mod files;
mod flat;
mod overview;
mod render;
mod summary;
use batch::CHUNK;
use render::Format;
use std::collections::VecDeque;
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::Instant;

use account::Level::{Damage, Failure};
use account::{Account, Listing};
use std::fs::{self, File};
use std::io::{self, BufWriter, IsTerminal, Read, Stdout, Write};

pub const VERSION: &str = "1.0.1";

const USAGE: &str = "usage: evtx [OPTION...] FILE|FOLDER...

Reads Windows event logs (.evtx). It reads .evtx files in subfolders too.
Links to folders found inside a folder are skipped (status 2). To read a linked
folder, name it directly. Without options it shows counts and damage.

  --summary        one tab-separated row per file: gaps, clock steps, clear notices
  --recover        also decode old records in unused space
  --carve          scan for raw chunks without a file header (status at least 1)
  --flat           write the events as JSON fields, then a last line that counts them
  --flat-v1        same flat format, version 1 including flags and exit status
  --jsonl, --json  write them as JSON trees that keep the order of everything
  --xml            write them as XML, one document on each line
  --account        say on stderr what each byte of the files is
  --account-json   the same, one JSON object on each line
  --version        print the version
  --help           print this

Status 0: no damage detected, which is no proof that nobody touched the log.
1: damage, events can be missing or changed.
2: the call is wrong, or a file could not be read or the output not written.
";

fn word(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn wide(b: &[u8], i: usize) -> u64 {
    word(b, i) as u64 | ((word(b, i + 4) as u64) << 32)
}

struct Dump {
    // False if only the overview was asked for. The events are unpacked all
    // the same, so that it finds what a dump would find.
    events: bool,
    account: Account,
    output: BufWriter<Stdout>,
    output_failed: bool,
    options: batch::Options,
    carve: bool,
    progress: Option<Instant>,
    line: Vec<u8>,
}

impl Dump {
    fn wanted(&self) -> bool {
        self.events && !self.output_failed
    }

    // Losing the event sink must not truncate an independent account.
    // A buffered write can include bytes from earlier records.
    fn output_error(&mut self, file: &str, error: io::Error) -> io::Result<()> {
        // A pager may quit after one line of a multi-GB log. Only a separate
        // account still needs the rest. Drop the bounded work queue otherwise.
        if self.account.listing == Listing::Off {
            return Err(error);
        }
        self.output_failed = true;
        self.account
            .note(file, 0, "event output failure, stream incomplete", Failure)
    }

    fn publish(&mut self, file: &str, base: u64, b: &[u8], event: batch::Event) -> io::Result<()> {
        let (start, end, label) = event.span;
        let written = event.length != 0;
        let partial = (written && event.fault.is_some()).then_some(event.repaired);
        if written {
            self.account.event(&event);
        }
        self.account.span(
            file,
            b,
            base,
            (start, event.limit, label),
            event.id,
            event.fault,
            partial,
            event.id.and(event.source),
            event.omitted,
        )?;
        if event.limit < end {
            self.account.span(
                file,
                b,
                base,
                (event.limit, end, label),
                None,
                Some((event.limit, if event.source == Some("covered") {
                    "bytes after hidden record"
                } else {
                    "gap after torn frame"
                })),
                None,
                event.source.filter(|&source| source == "slack"),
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
        sequence.chunk(&mut self.account, file, base, b, &batch.spans, self.carve)?;
        if batch.events.is_empty() {
            let mut readers = batch::readers(b);
            let options = self.options(sequence, base);
            let spans = if options.recover {
                batch::expand(b, &batch.spans)
            } else {
                batch.spans
            };
            for span in spans {
                let mut next = Some(span);
                while let Some(span) = next {
                    let event =
                        batch::decode(options, file, base, b, &mut readers, span, &mut self.line);
                    next = event.next;
                    if self.wanted() {
                        if let Err(error) = self.output.write_all(&self.line[..event.length]) {
                            self.output_error(file, error)?;
                        }
                    }
                    self.publish(file, base, b, event)?;
                }
            }
        } else {
            let mut pos = 0;
            for event in batch.events {
                let end = pos + event.length;
                if self.wanted() {
                    if let Err(error) = self.output.write_all(&batch.bytes[pos..end]) {
                        self.output_error(file, error)?;
                    }
                }
                self.publish(file, base, b, event)?;
                pos = end;
            }
        }
        Ok(())
    }

    fn options(&self, sequence: &check::Sequence, base: u64) -> batch::Options {
        let mut options = self.options;
        options.source = if self.carve { Some("carved") } else { sequence.source(base) };
        options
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
                        .span(path, block, base, span, None, None, None, None, false)?;
                }
            } else if let Some(sender) = &jobs {
                let (tx, rx) = mpsc::channel();
                bytes.truncate(used);
                if sender.send((base, bytes, self.options(&sequence, base), tx)).is_err() {
                    return self
                        .account
                        .note(path, base, "chunk worker unavailable", Failure);
                }
                pending.push_back(rx);
                bytes = if pending.len() >= window {
                    let Ok((at, block, ready)) = pending.pop_front().unwrap().recv() else {
                        return self
                            .account
                            .note(path, base, "chunk worker disconnected", Failure);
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
            self.progress(base, size);
            if used != request {
                break;
            }
        }
        drop(jobs);
        for rx in pending {
            let Ok((at, block, ready)) = rx.recv() else {
                return self
                    .account
                    .note(path, base, "chunk worker disconnected", Failure);
            };
            self.chunk(&mut sequence, path, at, &block, ready)?;
        }
        sequence.finish(&mut self.account, path)?;
        self.account.end(path, base)?;
        if base < size {
            return self.account.note(path, base, "incomplete read", Failure);
        }
        if !matches!(input.read(&mut bytes[..1]), Ok(0)) {
            self.account.note(
                path,
                base,
                "unexpected data or read error after file size",
                Failure,
            )?;
        }
        Ok(())
    }

    fn progress(&mut self, base: u64, size: u64) {
        if let Some(last) = &mut self.progress {
            if last.elapsed().as_secs() >= 2 {
                let _ = writeln!(io::stderr(), "evtx: file {}, read {} of {} bytes", self.account.logs.len(), base, size);
                *last = Instant::now();
            }
        }
    }

    // One sliding window. Keep 51 bytes so the signature and free offset
    // may straddle reads. A plausible chunk owns its bytes, even on a cut.
    fn scan(&mut self, path: &str, size: u64, input: &mut File) -> io::Result<()> {
        self.account.note(path, 0, "raw chunk scan", Damage)?;
        let mut bytes = vec![0u8; CHUNK];
        let mut base = 0u64;
        let mut used = 0;
        let mut failed = false;
        while base < size {
            let request = (size - base).min(CHUNK as u64) as usize;
            while used < request && !failed {
                match input.read(&mut bytes[used..request]) {
                    Ok(0) | Err(_) => failed = true,
                    Ok(n) => used += n,
                }
            }
            if used == 0 {
                break;
            }
            let b = &bytes[..used];
            let head = (0..used.saturating_sub(51)).find(|&i| {
                b[i] == b'E' && &b[i..i + 8] == b"ElfChnk\0"
                    && word(b, i + 40) == 128 && (512..=65536).contains(&word(b, i + 48))
            });
            let step = if head == Some(0) {
                let batch = batch::Batch {
                    spans: framing::chunk(b),
                    events: Vec::new(),
                    bytes: Vec::new(),
                };
                self.chunk(&mut check::Sequence::default(), path, base, b, batch)?;
                used
            } else {
                let gap = head.unwrap_or(if used == CHUNK { used - 51 } else { used });
                self.account.span(path, b, base, (0, gap, account::OUTSIDE),
                                  None, None, None, None, false)?;
                gap
            };
            bytes.copy_within(step..used, 0);
            used -= step;
            base += step as u64;
            self.progress(base, size);
        }
        self.account.end(path, base)?;
        if failed {
            self.account.note(path, base, "incomplete read", Failure)?;
        } else if !matches!(input.read(&mut bytes[..1]), Ok(0)) {
            self.account.note(path, base, "unexpected data or read error after file size", Failure)?;
        }
        Ok(())
    }

    fn file(&mut self, path: &str) -> io::Result<()> {
        self.account.begin(path);
        let size = match fs::metadata(path) {
            Ok(m) if m.is_file() => m.len(),
            Ok(_) => return self.account.note(path, 0, "expected a regular file", Failure),
            Err(_) => return self.account.note(path, 0, "cannot stat file", Failure),
        };
        let mut input = match File::open(path) {
            Ok(f) => f,
            Err(_) => return self.account.note(path, 0, "cannot open file", Failure),
        };
        if size == 0 {
            return self.account.note(path, 0, "missing file header", Damage);
        }
        if self.carve {
            return self.scan(path, size, &mut input);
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
        let emit = self.wanted();
        let (tx, rx) = mpsc::channel();
        let jobs = Mutex::new(rx);
        thread::scope(|scope| {
            let mut workers = 0;
            for _ in 0..lanes {
                if thread::Builder::new()
                    .spawn_scoped(scope, || batch::worker(path, &jobs, emit))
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

fn refuse(why: &str) -> io::Result<u8> {
    let mut text = Vec::new();
    if !why.is_empty() {
        text.extend_from_slice(b"evtx: ");
        text.extend_from_slice(why.as_bytes());
        render::quiet(&mut text, false);
        text.extend_from_slice(b"\n\n");
    }
    text.extend_from_slice(USAGE.as_bytes());
    io::stderr().write_all(&text)?;
    Ok(2)
}

fn run() -> io::Result<u8> {
    let mut dump = Dump {
        events: false,
        output_failed: false,
        options: batch::Options {
            mode: Format::Json, summary: false, recover: false, source: None,
        },
        carve: false,
        progress: None,
        line: Vec::new(),
        account: Account::new(),
        output: BufWriter::new(io::stdout()),
    };
    let mut given: Vec<String> = Vec::new();
    let mut found = files::Found::default();
    let mut options = true;
    for arg in std::env::args_os().skip(1) {
        let Some(path) = arg.as_os_str().to_str() else {
            given.push(String::from_utf8_lossy(arg.as_os_str().as_bytes()).to_string());
            found.fail(&given[given.len() - 1], "path is not UTF-8");
            continue;
        };
        if options && path.starts_with("-") {
            let format = match path {
                "--xml" => Some(Format::Xml),
                "--jsonl" | "--json" => Some(Format::Json),
                "--flat" | "--flat-v1" => Some(Format::Flat),
                _ => None,
            };
            if let Some(format) = format {
                if dump.events || dump.options.summary {
                    return refuse("only one of --summary, --flat, --jsonl and --xml can be given");
                }
                dump.events = true;
                dump.options.mode = format;
                continue;
            }
            match path {
                "--recover" => dump.options.recover = true,
                "--carve" => dump.carve = true,
                "--summary" => {
                    if dump.events {
                        return refuse("only one of --summary, --flat, --jsonl and --xml can be given");
                    }
                    dump.options.summary = true;
                }
                "--account" => dump.account.listing = Listing::Text,
                "--account-json" => dump.account.listing = Listing::Json,
                "--" => options = false,
                "--help" | "-h" => {
                    io::stdout().write_all(USAGE.as_bytes())?;
                    return Ok(0);
                }
                "--version" | "-V" => {
                    io::stdout().write_all(format!("evtx {}\n", VERSION).as_bytes())?;
                    return Ok(0);
                }
                _ => return refuse(&format!("there is no option {:?}", path)),
            }
            continue;
        }
        given.push(path.to_string());
        found.add(path);
    }
    if given.is_empty() {
        return refuse("");
    }
    // Never mix progress into an account or redirected diagnostics.
    if dump.account.listing == Listing::Off && io::stderr().is_terminal() {
        dump.progress = Some(Instant::now());
    }
    // A skipped folder link has no file row. Report it before beginning
    // the first file so that it cannot change a file's status.
    if dump.account.listing != Listing::Off {
        for path in &found.ignored {
            dump.account.note(path, 0, "folder link skipped", Failure)?;
        }
    }
    for (path, problem) in &found.files {
        if let Some(why) = problem {
            dump.account.begin(path);
            dump.account.note(path, 0, why, Failure)?;
            continue;
        }
        let result = dump.file(path).and_then(|()| {
            if dump.wanted() {
                if let Err(error) = dump.output.flush() {
                    dump.output_error(path, error)?;
                }
            }
            Ok(())
        });
        if let Err(error) = result {
            if !dump.events || dump.account.listing != Listing::Off {
                return Err(error);
            }
            if error.kind() != io::ErrorKind::BrokenPipe {
                dump.account.say(b"evtx: the output broke off: not all events were written\n")?;
                dump.account.flush()?;
            }
            return Ok(2);
        }
    }
    let logs = &dump.account.logs;
    if dump.events {
        if dump.account.listing == Listing::Off {
            let text = overview::digest(logs, &found);
            dump.account.say(text.as_bytes())?;
        }
    } else {
        let text = if dump.options.summary {
            // The table has no room for a reason. As with the events, it goes to stderr.
            if dump.account.listing == Listing::Off {
                let text = overview::digest(&dump.account.logs, &found);
                dump.account.say(text.as_bytes())?;
            }
            overview::summary(&mut dump.account.logs)
        } else {
            overview::screen(logs, &found, &given, dump.carve, dump.options.recover)
        };
        if dump.output.write_all(text.as_bytes()).is_err() || dump.output.flush().is_err() {
            dump.account.failed = true;
        }
    }
    dump.account.flush()?;
    let status = if dump.account.failed || !found.ignored.is_empty() {
        2
    } else {
        dump.account.damaged as u8
    };
    // A downstream reader must distinguish a completed scan from a prefix.
    // All event buffers and the independent account have flushed here.
    if matches!(dump.options.mode, Format::Flat) && !dump.output_failed {
        let records: u64 = dump.account.logs.iter().map(|log| log.events).sum();
        let end = format!("{{\"__end\":\"evtx\",\"records\":{},\"status\":{}}}\n", records, status);
        dump.output.write_all(end.as_bytes())?;
        dump.output.flush()?;
    }
    Ok(status)
}

fn main() {
    let status = match run() {
        Ok(status) => status,
        Err(_) => {
            let _ = io::stderr().write_all(b"{\"kind\":\"error\",\"reason\":\"output failure\"}\n");
            2
        }
    };
    if status != 0 {
        std::process::exit(status as i32);
    }
}
