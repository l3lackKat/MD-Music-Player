//! Files opened from File Explorer ("Open with", or a double-click when
//! MDMusic is the default app). They arrive as launch arguments: the first
//! launch's own, then each later launch's, handed over by the single-instance
//! plugin. For a multi-select Explorer starts the app once per file, so the
//! paths that come close together (`OPEN_QUIET`) are one batch.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A batch is complete once no file has arrived for this long.
pub const OPEN_QUIET: Duration = Duration::from_millis(400);

#[derive(Default)]
pub struct Opened {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    paths: Vec<PathBuf>,
    last: Option<Instant>,
    /// Bumped by every arrival, to tell whether a batch is still growing.
    generation: u64,
}

/// The files among a launch's arguments (the program itself and flags left
/// out), relative paths taken from `cwd`.
pub fn files_in(args: &[String], cwd: &Path) -> Vec<PathBuf> {
    args.iter()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .map(|a| cwd.join(a))
        .filter(|p| p.is_file())
        .collect()
}

impl Opened {
    /// Add files to the batch. Returns the generation to pass to
    /// [`Opened::settled`] after `OPEN_QUIET`, or `None` for no files.
    pub fn add(&self, paths: Vec<PathBuf>) -> Option<u64> {
        if paths.is_empty() {
            return None;
        }
        let mut inner = self.inner.lock().unwrap();
        inner.paths.extend(paths);
        inner.last = Some(Instant::now());
        inner.generation += 1;
        Some(inner.generation)
    }

    /// Nothing arrived since `generation`.
    pub fn settled(&self, generation: u64) -> bool {
        self.inner.lock().unwrap().generation == generation
    }

    /// Wait for the batch to be complete, then take it: sorted by path (so
    /// an album's numbered files play in order), each file once.
    pub fn take(&self) -> Vec<PathBuf> {
        loop {
            let wait = {
                let mut inner = self.inner.lock().unwrap();
                match inner.last {
                    Some(at) if at.elapsed() < OPEN_QUIET => OPEN_QUIET - at.elapsed(),
                    _ => {
                        inner.last = None;
                        let mut paths = std::mem::take(&mut inner.paths);
                        paths.sort_by_cached_key(|p| p.to_string_lossy().to_lowercase());
                        paths.dedup();
                        return paths;
                    }
                }
            };
            std::thread::sleep(wait);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_existing_files_after_the_program_count() {
        let dir = std::env::temp_dir().join(format!("mdm-opened-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.flac"), b"").unwrap();
        let args = ["mdmusic.exe", "a.flac", "--flag", "missing.flac", "."].map(String::from);
        assert_eq!(files_in(&args, &dir), [dir.join("a.flac")], "relative to cwd; no flag, missing file or folder");
        let absolute = dir.join("a.flac").to_string_lossy().into_owned();
        assert_eq!(files_in(&["x".into(), absolute], Path::new("C:\\elsewhere")), [dir.join("a.flac")]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_batch_waits_for_the_last_arrival_and_comes_sorted() {
        let opened = Opened::default();
        assert_eq!(opened.add(Vec::new()), None);
        let first = opened.add(vec![PathBuf::from("B/02.flac")]).unwrap();
        let second = opened.add(vec![PathBuf::from("b/01.flac"), PathBuf::from("B/02.flac")]).unwrap();
        assert!(!opened.settled(first) && opened.settled(second));
        let started = Instant::now();
        assert_eq!(opened.take(), [PathBuf::from("b/01.flac"), PathBuf::from("B/02.flac")]);
        assert!(started.elapsed() >= OPEN_QUIET - Duration::from_millis(50), "waited for the batch to settle");
        assert!(opened.take().is_empty(), "taken once");
    }
}
