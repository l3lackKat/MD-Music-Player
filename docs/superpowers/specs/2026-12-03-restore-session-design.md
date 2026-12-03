# Restore the queue and position at launch

## Intent

Closing MDMusic (or Windows shutting down) loses the queue, the track and
where it was. Reopening should put all three back, cued, so Play carries on.

## Goals

- The queue, the current track and the position survive a restart.
- Survives a Windows shutdown or a killed process (saved every ~10 s while it
  changes), not only a clean exit.
- Nothing plays on its own at launch.

## Non-goals

- Keeping the shuffled order: shuffle is remembered already (localStorage);
  its order is drawn again, starting from the cued track.
- Restoring paused vs. stopped: it always comes back stopped (cued).

## Approaches

- **Engine snapshot, saved by the app (picked).** The engine owns the queue,
  so a `Snapshot` command answers with paths, index and position; the app
  writes `session.json`. Cannot drift from what the engine plays.
- UI localStorage: the UI copy can lag the engine, the mini player shares
  the storage, and position updates would write constantly. Rejected.
- Mirror the queue in `src-tauri` from each queue command: duplicates the
  engine's queue editing rules. Rejected.

## Design

- `mdm-engine`: `Command::Cue { paths, index, ms }` replaces the queue and
  stops at `index`/`ms` (`resume`), announcing `Cued` + `Position`; an index
  past the end cues nothing. `Command::Snapshot(Sender<Session>)` answers
  `Session { paths, index, position_ms }` (index = heard track, else
  `resume`; `None` for an empty queue).
- `src-tauri`: `session.json` in the app data folder. A saver thread asks for
  a snapshot every 10 s and writes only when it changed; exit writes one last
  time before `quit`. At setup the saved session is cued, missing files
  dropped first (if the current one is gone, the next remaining track at
  0 ms). Command `queue_state` returns the engine's snapshot.
- UI (main window, at mount, after subscribing to player events): reads
  `queue_state` and `now_playing`, `expandPaths` for metadata, sets `queue`,
  `currentIndex`, state and position. This also keeps a reloaded window in
  step with the engine. Play while stopped sends `play` (which starts at the
  cued position), not `play_files` (which starts at 0).
  (Builder's call: cueing from Rust at setup, not from the UI, so the mini
  player and media keys see the restored queue too and there is no window race.)
- Tests in `crates/mdm-engine/tests/queue.rs`: Cue stops at the given track and
  position and Play starts there; Snapshot reflects edits and playback.

## Left to the builder

Exact file layout of the saver thread, naming in the UI.
