//! Constant space per file. A circular log can put the newest run first.
//! Keep its endpoints until we know whether to join it after the other run.
use crate::batch::Event;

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
    untimed: u64,
    security: u64,
    system: u64,
    targets: Vec<String>,
    unknown: bool,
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
            self.back += (b < a) as u64;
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

    pub fn columns(&mut self) -> String {
        if let Some(newest) = self.newest.take() {
            self.edge(&newest.first);
            if self.run.first.time.is_none() {
                self.run.first.time = newest.first.time;
            }
            if newest.last.time.is_some() {
                self.run.last.time = newest.last.time;
            }
        }
        let first = self.run.first.time.as_deref().unwrap_or("-");
        let last = self.run.last.time.as_deref().unwrap_or("-");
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
        format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                self.gaps, self.resets, self.xml_gaps, self.back, self.security,
                self.system, self.untimed, first, last, String::from_utf8_lossy(&targets))
    }
}
