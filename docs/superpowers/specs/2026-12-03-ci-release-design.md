# CI, releases and one version number

## Intent

Releasing took hand builds and version bumps in four files (0.2.0 needed two
commits). A tag should be all it takes to get a Windows installer.

## Design

- **One version:** `[workspace.package] version` in `Cargo.toml`. Removed from
  `tauri.conf.json` (Tauri then uses `CARGO_PKG_VERSION`, checked in
  `tauri-codegen` 2.7.4 `context.rs`) and from both `package.json` files
  (private packages, nothing reads them).
- **`ci.yml`:** push to `main`/`develop` and pull requests, `windows-latest`:
  `cargo test`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `npm run check`, UI build + `cargo build -p mdmusic`.
- **`release.yml`:** tag `v*`: fail unless the tag is `v` + the Cargo version,
  `cargo test`, then `tauri-apps/tauri-action@v1` builds NSIS and uploads it to
  a **draft** release (published by hand).

## Approaches

- Draft release (picked) vs. publish on tag: a draft lets the user check the
  installer and write notes before anyone sees it.
- Version source in Cargo (picked) vs. `package.json` (`"version":
  "../package.json"` in the Tauri config): Cargo needs a version anyway, so
  any other source leaves two.

## Not now

In-app updater (needs a signing key pair), Windows code signing (needs a
certificate). The installer is unsigned, so SmartScreen warns; the release
notes say how to get past it.
