use std::fs;
use std::path::{Path, PathBuf};

/// The files that the arguments stand for, in the order of reading. A file
/// that can't be read stays in the list with the reason.
#[derive(Default)]
pub struct Found {
    pub files: Vec<(String, Option<&'static str>)>,
    pub skipped: u64,
}

impl Found {
    pub fn fail(&mut self, name: &str, why: &'static str) {
        self.files.push((name.to_string(), Some(why)));
    }

    /// A folder stands for the .evtx files in it and below. Links to folders
    /// inside it are not followed, since they can lead in circles.
    pub fn add(&mut self, name: &str) {
        match fs::metadata(name) {
            Ok(status) if status.is_dir() => (),
            _ => return self.files.push((name.to_string(), None)),
        }
        let before = self.files.len();
        let mut waiting = vec![PathBuf::from(name)];
        while let Some(folder) = waiting.pop() {
            let shown = folder.to_string_lossy().to_string();
            let Ok(entries) = fs::read_dir(&folder) else {
                self.fail(&shown, "cannot read folder");
                continue;
            };
            let mut paths = Vec::new();
            for entry in entries {
                match entry {
                    Ok(entry) => paths.push(entry.path()),
                    Err(_) => {
                        self.fail(&shown, "cannot read folder");
                        break;
                    }
                }
            }
            paths.sort();
            let mut below = Vec::new();
            for path in paths {
                self.entry(path, &mut below);
            }
            while let Some(path) = below.pop() {
                waiting.push(path);
            }
        }
        if self.files.len() == before {
            self.fail(name, "no .evtx file in folder");
        }
    }

    fn entry(&mut self, path: PathBuf, below: &mut Vec<PathBuf>) {
        if fs::symlink_metadata(&path).is_ok_and(|status| status.is_dir()) {
            below.push(path);
            return;
        }
        if !is_log(&path) {
            self.skipped += 1;
            return;
        }
        match path.to_str() {
            Some(name) => self.files.push((name.to_string(), None)),
            None => self.fail(&path.to_string_lossy(), "path is not UTF-8"),
        }
    }
}

fn is_log(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("evtx"))
}
