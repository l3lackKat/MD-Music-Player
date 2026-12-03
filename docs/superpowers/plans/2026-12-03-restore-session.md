# Restore the queue and position at launch — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Reopening MDMusic brings back the queue, the current track and the position, cued (not playing).

**Architecture:** The engine owns the queue, so it answers a `Snapshot` and accepts a `Cue`. `src-tauri` saves snapshots to `session.json` (every 10 s when changed, and at exit) and cues the saved session at setup. The main window reads the engine's queue at mount and mirrors it.

**Tech Stack:** Rust (mdm-engine, Tauri 2), Svelte 5.

**Spec:** `docs/superpowers/specs/2026-12-03-restore-session-design.md`

## Global Constraints

- Nothing plays on its own at launch.
- The UI's queue and the engine's queue must match (CLAUDE.md).
- No allocation or locking added to the render path.
- Session file: `%APPDATA%\com.mdmusic.app\session.json`; a damaged file is ignored.

## Review Focus

- A saved track deleted since: dropped at setup; if it was the current one, the next remaining track is cued at 0 ms.
- A saved position past the (re-encoded, shorter) track's end: Play ends the track and moves on (existing seek-to-end behaviour).
- Play in the main window while stopped must start at the cued position, not at 0 (togglePlay uses `play`, not `play_files`).
- A main-window reload (dev hot reload) mid-play shows the engine's real queue, not an empty one.
- An empty queue saved: the file holds no tracks and nothing is cued.

---

### Task 1: Engine `Cue` and `Snapshot`

**Files:** Modify `crates/mdm-engine/src/player.rs`, `crates/mdm-engine/src/lib.rs`; Test `crates/mdm-engine/tests/queue.rs`

**Produces:**
- `Command::Cue { paths: Vec<PathBuf>, index: usize, ms: u64 }` — replace the queue, stop, cue `index` at `ms` (index past end → nothing cued, ms 0).
- `Command::Snapshot(Sender<Session>)`
- `pub struct Session { pub paths: Vec<PathBuf>, pub index: Option<usize>, pub position_ms: u64 }` (Serialize, Deserialize, Clone, PartialEq, Default), exported from the crate.

- [ ] Test `cue_stops_at_the_track_and_position_and_play_starts_there`: Cue 3 tracks at index 1, 500 ms → `Cued(Some(1))`, `Position{ms:500}`, state never Playing; Snapshot = paths, Some(1), 500; Play → first `Track` index 1 and the sink's samples start at track 1's frame 22_050 (paced off).
- [ ] Test `snapshot_follows_queue_edits`: Load 3 long tracks, Remove([0]) → snapshot paths = old [1,2], index Some(0) or the heard track's new index; Load([]) → snapshot index None, empty paths.
- [ ] Implement, run `cargo test -p mdm-engine --test queue`.

### Task 2: Save and restore in `src-tauri`

**Files:** Modify `src-tauri/src/lib.rs`

- `load_session(path) -> Session` (missing/damaged → default), `save_session(path, &Session)`.
- `fn snapshot(player: &Player) -> Option<Session>` (recv_timeout 1 s).
- Setup: load, drop paths that no longer exist (adjust index: current gone → the next remaining, ms 0), `Command::Cue` if any remain.
- Thread `mdm-session`: every 10 s snapshot, write if different from the last written.
- Exit: snapshot and write before `player.quit`.
- Command `queue_state() -> Option<Session>` (paths as strings via serde) added to `generate_handler!`.

### Task 3: UI mirrors the engine queue at mount

**Files:** Modify `ui/src/lib/api.ts`, `ui/src/App.svelte`

- `api.queueState()` → `{ paths: string[]; index: number | null; position_ms: number } | null`.
- After `listenPlayer` at mount: read `queueState()` and `nowPlaying()`; expand paths; if the count differs, clear with `playFiles([], 0)`; else set `queue`, `currentIndex`, `playState`, position, and `durationMs` (now_playing's, else the track's tag duration).
- `togglePlay` while stopped with a queue: `api.play()`.
- Run all four checks; drive the app over CDP with silent files to confirm restore after restart.
