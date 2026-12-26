//! Constant space per file. A circular log can put the newest run first.
//! Keep its endpoints until we know whether to join it after the other run.
use crate::batch::Event;

pub const COLUMNS: &str = "gaps\txml_gaps\tresets\tback\tback_max\tback_at\t1102\t104\tuntimed\t\
                           first_id\tlast_id\tfirst_utc\tlast_utc\tclear_targets";

#[derive(Default)]
struct Point {
    id: Option<u64>,
    original: Option<u64>,
    time: Option<String>,
}

#[derive(Default)]
struct Run {
    first: Point,
    last: Point,
}

#[derive(Default)]
pub struct Summary {
    run: Run,
    newest: Option<Run>,
    gaps: u64,
    resets: u64,
    xml_gaps: u64,
    back: u64,
    /// The largest step back in units of 100 ns, and the time it started from.
    largest: Option<(i64, String)>,
    untimed: u64,
    security: u64,
    system: u64,
    targets: Vec<String>,
    unknown: bool,
}

// Units of 100 ns since 1970 for a text that `batch::seconds` accepted. It
// checks the shape alone, so a month 99 has to give a number too.
fn ticks(time: &str) -> i64 {
    let part = |from: usize, to: usize| time[from..to].parse::<i64>().unwrap_or(0);
    let (year, month) = (part(0, 4), part(5, 7));
    // Count years from March, so that the leap day comes last.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = 365 * year + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400)
        + (153 * month + 2) / 5 + part(8, 10) - 719469;
    let seconds = ((days * 24 + part(11, 13)) * 60 + part(14, 16)) * 60 + part(17, 19);
    seconds * 10_000_000 + part(20, 27)
}

impl Summary {
    pub fn wrap(&mut self) {
        self.newest = Some(std::mem::take(&mut self.run));
    }

    fn edge(&mut self, next: &Point) {
        let last = &self.run.last;
        if let (Some(a), Some(b)) = (last.id, next.id) {
            self.gaps += (b > a.saturating_add(1)) as u64;
            self.resets += (b <= a) as u64;
        }
        if let (Some(a), Some(b)) = (last.original, next.original) {
            self.xml_gaps += (b > a.saturating_add(1)) as u64;
        }
        if let (Some(a), Some(b)) = (&last.time, &next.time) {
            if b < a {
                self.back += 1;
                let step = (ticks(a) - ticks(b)).max(0);
                if self.largest.as_ref().is_none_or(|(most, _)| step > *most) {
                    self.largest = Some((step, a.clone()));
                }
            }
        }
    }

    pub fn add(&mut self, event: &Event) {
        let point = Point {
            id: event.id,
            original: event.original_id,
            time: event.time.clone(),
        };
        self.edge(&point);
        self.security += (event.clear == 1102) as u64;
        self.system += (event.clear == 104) as u64;
        if event.clear != 0 {
            match &event.target {
                Some(name) if self.targets.contains(name) => (),
                Some(name) if self.targets.len() < 8 => self.targets.push(name.clone()),
                _ => self.unknown = true,
            }
        }
        self.untimed += point.time.is_none() as u64;
        let first = &mut self.run.first;
        if first.id.is_none() {
            first.id = point.id;
            first.original = point.original;
        }
        if first.time.is_none() {
            first.time = point.time.clone();
        }
        self.run.last.id = point.id;
        self.run.last.original = point.original;
        if point.time.is_some() {
            self.run.last.time = point.time;
        }
    }

    // The oldest event comes first, also in a log that went round.
    fn join(&mut self) {
        let Some(newest) = self.newest.take() else { return };
        if newest.first.id.is_none() {
            return;
        }
        if self.run.first.id.is_none() {
            self.run = newest;
            return;
        }
        self.edge(&newest.first);
        if self.run.first.time.is_none() {
            self.run.first.time = newest.first.time;
        }
        let time = newest.last.time.or(self.run.last.time.take());
        self.run.last = Point { time, ..newest.last };
    }

    pub fn columns(&mut self) -> String {
        self.join();
        // The number that Windows shows. An export writes new ones into the headers.
        let id = |point: &Point| point.original.or(point.id).map_or("-".to_string(), |n| n.to_string());
        let time = |point: &Point| point.time.clone().unwrap_or("-".to_string());
        let (step, from) = match &self.largest {
            Some((step, from)) => (format!("{}.{:07}", step / 10_000_000, step % 10_000_000), from.as_str()),
            None => ("-".to_string(), "-"),
        };
        let mut targets = vec![b'['];
        for name in &self.targets {
            if targets.len() > 1 {
                targets.push(b',');
            }
            crate::render::string(&mut targets, name);
        }
        if self.unknown {
            if targets.len() > 1 {
                targets.push(b',');
            }
            targets.extend_from_slice(b"null");
        }
        targets.push(b']');
        crate::render::quiet(&mut targets, false);
        let Run { first, last } = &self.run;
        [
            self.gaps.to_string(),
            self.xml_gaps.to_string(),
            self.resets.to_string(),
            self.back.to_string(),
            step,
            from.to_string(),
            self.security.to_string(),
            self.system.to_string(),
            self.untimed.to_string(),
            id(first),
            id(last),
            time(first),
            time(last),
            String::from_utf8_lossy(&targets).to_string(),
        ]
        .join("\t")
    }
}
