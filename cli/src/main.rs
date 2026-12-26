mod account;
mod check;
mod render;
mod sigma;
use render::Format;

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

    fn chunk(
        &mut self,
        sequence: &mut check::Sequence,
        file: &str,
        base: u64,
        b: &[u8],
    ) -> io::Result<()> {
        let spans = framing::chunk(b);
        sequence.chunk(&mut self.account, file, base, b, &spans)?;
        let mut chunk = binxml::Chunk::new(b);
        for span in spans {
            let (start, end, label) = span;
            let limit = if label == framing::CANDIDATE {
                end
            } else if label == framing::SIZE_COPY && !matches!(self.mode, Format::Sigma) {
                framing::torn(b, start, end)
            } else {
                start
            };
            if limit == start {
                self.account.span(file, b, base, span, None, None, false)?;
                continue;
            }
            let id = wide(b, start + 8);
            let decoded = if matches!(self.mode, Format::Sigma) {
                chunk.decode(start + 24, limit - 4).map(|tree| (tree, None))
            } else {
                chunk.read(start + 24, limit - 4, label == framing::SIZE_COPY)
            };
            let result = decoded.and_then(|(tree, fault)| {
                render::record(
                    &mut self.line, self.mode, file, base + start as u64,
                    id, wide(b, start + 16), &tree, fault.is_some(),
                ).map_err(|reason| (start, reason))?;
                Ok(fault)
            });
            let (failure, partial) = match result {
                Ok(fault) => {
                    if !self.output_failed && self.output.write_all(&self.line).is_err() {
                        self.output_error(file)?;
                    }
                    (fault, fault.is_some())
                }
                Err(problem) => (Some(problem), false),
            };
            self.account.span(file, b, base, (start, limit, label), Some(id), failure, partial)?;
            if limit < end {
                self.account.span(file, b, base, (limit, end, label), None,
                    Some((limit, "gap after torn frame")), false)?;
            }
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
        let mut sequence = check::Sequence::default();
        let mut base = 0u64;
        let mut bytes = vec![0u8; 65536];
        while base < size {
            let request = (size - base).min(if base == 0 { 4096 } else { 65536 }) as usize;
            let mut used = 0;
            while used < request {
                match input.read(&mut bytes[used..request]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => used += n,
                }
            }
            let block = &bytes[..used];
            if base == 0 {
                sequence.header(&mut self.account, path, size, block)?;
                for span in framing::header(block) {
                    self.account.span(path, block, base, span, None, None, false)?;
                }
            } else {
                self.chunk(&mut sequence, path, base, block)?;
            }
            base += used as u64;
            if used != request {
                return self.account.note(path, base, "incomplete read", true);
            }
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
