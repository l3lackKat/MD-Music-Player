# Open audio files from File Explorer

## Intent

Right-click an audio file → Open with → MDMusic (or make it the default app
and double-click) and it plays.

## Decided

- **Opening replaces the queue and plays at once** (picked over adding to the
  end or playing next: double-click means "play this", as in Windows Media
  Player, foobar2000 and MusicBee).
- At launch, opened files win over the saved queue and play.
- The installer registers the 12 extensions MDMusic decodes
  (`mdm_decode::EXTENSIONS`); Windows lets the user pick the default, an app
  cannot set itself.

## Design

- `bundle.fileAssociations` in `tauri.conf.json` (NSIS writes the registry).
- `tauri-plugin-single-instance`: a second launch hands its arguments to the
  running app and exits, so two players never fight over the DAC. The window
  in view (mini player, else main) comes to the front.
- Explorer starts the app once per file for a multi-select, so paths that
  arrive within `OPEN_QUIET` of each other form one batch, sorted by path
  (album order for numbered files). `take_opened_files` waits for the batch
  to settle; `open://files` tells the UI one is ready.
- The UI takes opened files at mount (after the saved queue) and on
  `open://files`, expands them and plays them as a new queue.

## Approaches

Rust drives the engine directly vs. the UI plays them (picked): the UI's
queue must match the engine's, and `playTracks` already does both.

## Not now

Folders in Explorer's menu ("Play with MDMusic"), add-to-queue verbs.
