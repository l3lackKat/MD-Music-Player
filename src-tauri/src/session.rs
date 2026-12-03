//! The queue kept across launches, in `session.json`: its tracks, the one
//! being heard and where. Saved from the engine's snapshots (every
//! `SAVE_EVERY` when it changed, and at exit) and cued, not played, at the
//! next launch.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use mdm_engine::Session;

/// How often the queue is saved while the app runs, so a Windows shutdown or
/// a killed process loses at most this much.
pub const SAVE_EVERY: Duration = Duration::from_secs(10);

/// The session file and what it last received.
pub struct SessionFile {
    path: PathBuf,
    last: Mutex<Session>,
}

impl SessionFile {
    /// Read the saved session. A missing or damaged file is an empty queue.
    pub fn open(path: PathBuf) -> (Self, Session) {
        let saved: Session = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let file = SessionFile { path, last: Mutex::new(saved.clone()) };
        (file, saved)
    }

    /// Write `session` unless it is what the file already holds.
    pub fn save(&self, session: Session) {
        let mut last = self.last.lock().unwrap();
        if *last == session {
            return;
        }
        match write(&self.path, &session) {
            Ok(()) => *last = session,
            Err(e) => tracing::warn!("could not save the queue: {e}"),
        }
    }
}

/// Write through a temporary file, so a shutdown mid-write keeps the old one.
fn write(path: &Path, session: &Session) -> std::io::Result<()> {
    let json = serde_json::to_vec(session)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)
}

/// `session` without the files `exists` says are gone. When the current
/// track is gone, the next one that is left is cued from its start.
pub fn keep_existing(session: Session, exists: impl Fn(&Path) -> bool) -> Session {
    let mut index = None;
    let mut position_ms = 0;
    let mut paths = Vec::with_capacity(session.paths.len());
    for (i, path) in session.paths.into_iter().enumerate() {
        let current = session.index == Some(i);
        if exists(&path) {
            if current {
                index = Some(paths.len());
                position_ms = session.position_ms;
            }
            paths.push(path);
        } else if current {
            // The track after it takes its place, if one is left.
            index = Some(paths.len());
        }
    }
    // Gone and last: the first track (the engine cues it for an index past the end too).
    let index = index.map(|i| if i < paths.len() { i } else { 0 }).filter(|_| !paths.is_empty());
    Session { paths, index, position_ms: if index.is_some() { position_ms } else { 0 } }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(paths: &[&str], index: Option<usize>, position_ms: u64) -> Session {
        Session { paths: paths.iter().map(PathBuf::from).collect(), index, position_ms }
    }

    #[test]
    fn missing_files_are_dropped_and_the_current_track_keeps_its_place() {
        let s = session(&["a", "b", "c", "d"], Some(2), 5_000);
        let kept = keep_existing(s, |p| p != Path::new("a"));
        assert_eq!(kept, session(&["b", "c", "d"], Some(1), 5_000));
    }

    #[test]
    fn a_missing_current_track_passes_to_the_next_from_its_start() {
        let s = session(&["a", "b", "c"], Some(1), 5_000);
        assert_eq!(keep_existing(s, |p| p != Path::new("b")), session(&["a", "c"], Some(1), 0));
        let s = session(&["a", "b", "c"], Some(2), 5_000);
        assert_eq!(
            keep_existing(s, |p| p != Path::new("c")),
            session(&["a", "b"], Some(0), 0),
            "the last track gone: the first",
        );
    }

    #[test]
    fn nothing_left_is_an_empty_queue() {
        let s = session(&["a", "b"], Some(1), 5_000);
        assert_eq!(keep_existing(s, |_| false), Session::default());
    }

    #[test]
    fn the_file_is_written_only_when_the_session_changes() {
        let path = std::env::temp_dir().join(format!("mdm-session-{}.json", std::process::id()));
        std::fs::remove_file(&path).ok();
        let (file, saved) = SessionFile::open(path.clone());
        assert_eq!(saved, Session::default(), "no file: an empty queue");

        let s = session(&["a"], Some(0), 1_000);
        file.save(s.clone());
        assert_eq!(SessionFile::open(path.clone()).1, s);
        std::fs::write(&path, b"not json").unwrap();
        file.save(s.clone());
        assert_eq!(std::fs::read(&path).unwrap(), b"not json", "unchanged: not written again");
        assert_eq!(SessionFile::open(path.clone()).1, Session::default(), "damaged: an empty queue");
        std::fs::remove_file(&path).ok();
    }
}
