//! What a person sees first: how much there is, from when to when, what is
//! damaged, and which command gives the events.

use crate::account::Level;
use crate::explain::explain;
use crate::files::Found;
use crate::render;

struct Finding {
    why: &'static str,
    level: Level,
    first: u64,
    places: u64,
    bytes: u64,
}

pub struct Log {
    pub name: String,
    pub events: u64,
    /// Whole records in unused space that were not asked for, and those that were.
    pub old: u64,
    recovered: u64,
    marked: u64,
    hidden: u64,
    pub summary: crate::summary::Summary,
    untimed: u64,
    span: Option<(String, String)>,
    findings: Vec<Finding>,
}

impl Log {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            events: 0,
            old: 0,
            recovered: 0,
            marked: 0,
            hidden: 0,
            summary: crate::summary::Summary::default(),
            untimed: 0,
            span: None,
            findings: Vec::new(),
        }
    }

    pub fn event(&mut self, event: &crate::batch::Event) {
        self.events += 1;
        self.marked += event.fault.is_some() as u64;
        if event.source == Some("covered") {
            self.hidden += 1;
        } else if event.source == Some("slack") {
            self.recovered += 1;
        } else if event.summarize {
            self.summary.add(event);
        }
        let Some(time) = &event.time else {
            self.untimed += 1;
            return;
        };
        match &mut self.span {
            Some((a, b)) => {
                if time < a {
                    a.clone_from(time);
                } else if time > b {
                    b.clone_from(time);
                }
            }
            None => self.span = Some((time.clone(), time.clone())),
        }
    }

    pub fn found(&mut self, level: Level, at: u64, size: u64, why: &'static str) {
        for f in &mut self.findings {
            if f.why == why && f.level == level {
                f.places += 1;
                f.bytes += size;
                f.first = f.first.min(at);
                return;
            }
        }
        self.findings.push(Finding {
            why,
            level,
            first: at,
            places: 1,
            bytes: size,
        });
    }

    fn has(&self, level: Level) -> bool {
        self.findings.iter().any(|f| f.level == level)
    }
}

// Long lists hide what matters. Whatever is cut is counted, and the account
// has all of it.
const ROWS: usize = 12;
const LINES: usize = 20;

fn count(n: u64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {}", one)
    } else {
        format!("{} {}", n, many)
    }
}

fn path(name: &str) -> String {
    let plain = !name.is_empty()
        && name.bytes().all(|b| (33..127).contains(&b) && !b"\"'\\$`!&;|<>(){}[]*?#~".contains(&b));
    if plain {
        return name.to_string();
    }
    let mut out = Vec::new();
    render::string(&mut out, name);
    render::quiet(&mut out, false);
    String::from_utf8_lossy(&out).to_string()
}

// A command that people paste. The name of a file can be an attack too.
fn argument(name: &str) -> String {
    let dashes = if name.starts_with('-') { "-- " } else { "" };
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"%+,-./:=@_".contains(&b);
    if !name.is_empty() && name.bytes().all(safe) {
        format!("{}{}", dashes, name)
    } else if !name.is_empty() && name.bytes().all(|b| safe(b) || b == b' ') {
        format!("{}'{}'", dashes, name)
    } else {
        "FILE...".to_string()
    }
}

fn sentences(text: &mut String, logs: &[Log], level: Level) {
    let mut lines = 0;
    let (mut files, mut kinds) = (0, 0);
    // Where most is at stake comes first.
    let mut order: Vec<usize> = (0..logs.len()).filter(|&i| logs[i].has(level)).collect();
    order.sort_by_key(|&i| (u64::MAX - logs[i].events, i));
    for i in order {
        let log = &logs[i];
        if lines >= LINES {
            files += 1;
            kinds += log.findings.iter().filter(|f| f.level == level).count() as u64;
            continue;
        }
        text.push_str(&format!("  {}\n", path(&log.name)));
        lines += 1;
        // Different reasons often have one meaning. Say it once.
        let mut said: Vec<&str> = Vec::new();
        for f in log.findings.iter().filter(|f| f.level == level) {
            let meaning = explain(f.why);
            if said.contains(&meaning) {
                continue;
            }
            said.push(meaning);
            let same = || log.findings.iter().filter(|g| g.level == level && explain(g.why) == meaning);
            let places: u64 = same().map(|g| g.places).sum();
            let bytes: u64 = same().map(|g| g.bytes).sum();
            let first = same().map(|g| g.first).min().unwrap_or(0);
            let place = if level == Level::Failure {
                String::new()
            } else if places == 1 {
                format!("byte {}: ", first)
            } else {
                format!("{} places, first at byte {}: ", places, first)
            };
            text.push_str(&format!("    {}{}", place, meaning));
            if bytes > 0 && level == Level::Damage {
                text.push_str(&format!(" ({})", count(bytes, "byte", "bytes")));
            }
            text.push('\n');
            lines += 1;
        }
    }
    if files > 0 {
        text.push_str(&format!(
            "  and {} in {}. Use --account for details\n",
            count(kinds, "more finding", "more findings"),
            count(files, "more file", "more files")
        ));
    }
}

fn notes(text: &mut String, logs: &[Log], found: &Found) {
    let mut said: Vec<&str> = Vec::new();
    for log in logs {
        for f in log.findings.iter().filter(|f| f.level == Level::Info) {
            let meaning = explain(f.why);
            if !said.contains(&meaning) {
                said.push(meaning);
            }
        }
    }
    let untimed: u64 = logs.iter().map(|log| log.untimed).sum();
    if said.is_empty() && untimed + found.skipped + found.linked == 0 && found.ignored.is_empty() {
        return;
    }
    text.push_str("\nNotes:\n");
    for meaning in said {
        let of = |log: &Log| -> u64 {
            log.findings
                .iter()
                .filter(|f| f.level == Level::Info && explain(f.why) == meaning)
                .map(|f| f.places)
                .sum()
        };
        let files = logs.iter().filter(|log| of(log) > 0).count() as u64;
        text.push_str(&format!("  {}: {}", count(files, "file", "files"), meaning));
        if meaning == explain("nonzero slack") {
            let old: u64 = logs.iter().map(|log| log.old).sum();
            if old > 0 {
                text.push_str(&format!(
                    ".\n    {} there. This is usual. --recover reads what is whole",
                    count(old, "old record is", "old records are")
                ));
            }
        }
        text.push('\n');
    }
    if untimed > 0 {
        text.push_str(&format!("  {} without a time\n", count(untimed, "event is", "events are")));
    }
    folders(text, found);
}

fn folders(text: &mut String, found: &Found) {
    if found.skipped > 0 {
        let files = count(found.skipped, "file was", "files were");
        text.push_str(&format!("  {} skipped: the name doesn't end in .evtx\n", files));
    }
    if found.linked > 0 {
        let files = count(found.linked, "file is a link", "files are links");
        text.push_str(&format!("  {} and can lie outside the folder\n", files));
    }
    if !found.ignored.is_empty() {
        let links = count(found.ignored.len() as u64, "link to a folder was", "links to folders were");
        text.push_str(&format!("  Scan incomplete. {} not followed\n", links));
    }
}

fn total(logs: &[Log]) -> String {
    let events: u64 = logs.iter().map(|log| log.events).sum();
    let mut text = format!(
        "{} in {}",
        count(events, "event", "events"),
        count(logs.len() as u64, "file", "files")
    );
    let spans = || logs.iter().filter_map(|log| log.span.as_ref());
    if let (Some(a), Some(b)) = (spans().map(|s| &s.0).min(), spans().map(|s| &s.1).max()) {
        // The summary keeps fractions of a second. Nobody needs them here.
        text.push_str(&format!(", from {} to {} UTC", &a[..19], &b[..19]));
    }
    text
}

fn table(text: &mut String, logs: &[Log]) {
    let mut order: Vec<usize> = (0..logs.len()).filter(|&i| logs[i].events > 0).collect();
    if order.is_empty() {
        return;
    }
    order.sort_by_key(|&i| (u64::MAX - logs[i].events, i));
    text.push_str("\n    events  first (UTC)          last (UTC)           file\n");
    for &i in order.iter().take(ROWS) {
        let log = &logs[i];
        let (a, b) = match &log.span {
            Some((a, b)) => (a.as_str(), b.as_str()),
            None => ("no time", ""),
        };
        let flag = if log.has(Level::Damage) {
            "DAMAGED "
        } else {
            ""
        };
        text.push_str(&format!("{:>10}  {:<19}  {:<19}  {}{}\n", log.events, a, b, flag, path(&log.name)));
    }
    if order.len() > ROWS {
        let rest: u64 = order[ROWS..].iter().map(|&i| logs[i].events).sum();
        text.push_str(&format!(
            "{:>10}  in {}\n",
            rest,
            count((order.len() - ROWS) as u64, "more file", "more files")
        ));
    }
    let empty = (logs.len() - order.len()) as u64;
    if empty > 0 {
        text.push_str(&format!("{:>10}  in {}\n", 0, count(empty, "file", "files")));
    }
}

fn state(text: &mut String, logs: &[Log], found: &Found) {
    let failed = logs.iter().filter(|log| log.has(Level::Failure)).count() as u64;
    if failed > 0 {
        text.push_str("\nNOT READ, or not to the end:\n");
        sentences(text, logs, Level::Failure);
    }
    let damaged = logs.iter().filter(|log| log.has(Level::Damage)).count() as u64;
    if damaged > 0 {
        text.push_str(&format!(
            "\nDAMAGE in {}. Events can be missing or changed there:\n",
            count(damaged, "file", "files")
        ));
        sentences(text, logs, Level::Damage);
    } else if failed == 0 && found.ignored.is_empty() {
        text.push_str("\nNo damage detected. This is no proof that nobody touched the logs: ");
        text.push_str("an edit can leave no trace.\n");
    }
    notes(text, logs, found);
}

/// The first screen.
pub fn screen(
    logs: &[Log],
    found: &Found,
    given: &[String],
    carve: bool,
    recover: bool,
) -> String {
    let mut text = total(logs);
    text.push('\n');
    table(&mut text, logs);
    state(&mut text, logs, found);
    if !logs.is_empty() {
        let input = match given {
            [one] => argument(one),
            _ => "FILE...".to_string(),
        };
        let raw = if carve { "--carve " } else { "" };
        let old = if recover { "--recover " } else { "" };
        let source = format!("{}{}{}", raw, old, input);
        text.push_str("\nThe events, one JSON object on each line:\n");
        text.push_str(&format!("  evtx --flat {}\n", source));
        text.push_str("Missing numbers, clock steps and clear notices, one row for each file:\n");
        text.push_str(&format!("  evtx --summary {}\n", source));
        text.push_str("What each byte is, on stderr. Look for DAMAGE:\n");
        text.push_str(&format!("  evtx --account {}\n", source));
    }
    text
}

/// The same beside the events or the table, on the other stream.
pub fn digest(logs: &[Log], found: &Found) -> String {
    let mut text = total(logs);
    text.push('\n');
    let hidden: u64 = logs.iter().map(|log| log.hidden).sum();
    if hidden > 0 {
        text.push_str(&format!("{} hidden\n", count(hidden, "event is marked", "events are marked")));
    }
    let marked: u64 = logs.iter().map(|log| log.marked).sum();
    if marked > 0 {
        text.push_str(&format!("{} partial\n", count(marked, "event is marked", "events are marked")));
    }
    state(&mut text, logs, found);
    text
}

pub fn summary(logs: &mut [Log]) -> String {
    let mut out = format!("status\tevents\thidden\tslack\tpartial\t{}\tfile\n", crate::summary::COLUMNS);
    for log in logs {
        let status = if log.has(Level::Failure) { 2 } else { log.has(Level::Damage) as u8 };
        out.push_str(&format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                              status, log.events, log.hidden, log.old + log.recovered, log.marked,
                              log.summary.columns(), path(&log.name)));
    }
    out
}
