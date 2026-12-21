# Mando Play Music handoff

Both player checkpoints and the initial handoff were pushed to
[GitHub main](https://github.com/thedoghouse-dev/mando-playmusic/tree/main).
Verified on 2026-12-20 (Windows local date) that the remote branch matched
local `main` at `bfcedd0`. This push did not publish a release.

- `5647744` captures the Electron changes, including the EQ and import tests.
- `ccb4fd4` adds Native, including bundled assets, licenses, Cargo.lock and
  audio fixtures. This commit contains both players.
- `bfcedd0` adds AGENTS.md and HANDOFF.md.

Build output in `native/target/`, `dist/` and `release/` is ignored.
The test results below predate the commits. The checkpoint changed no app code.
Git's whitespace check flagged an existing extra blank line at the end of
`native/Cargo.toml`, preserved in the snapshot.

## Where to resume

No player has been selected for further development. Before packaging Electron,
reconcile the version evidence below. Verify which features belong in the next
release and align the manifest, lockfile, README and changelog.

## Electron and browser player

[README](README.md) · [Changelog](CHANGELOG.md) · [Scripts](package.json)

- Git history starts at 0.8.0, followed by 0.8.3 branding and artwork through
  0.8.6. The player supports local libraries, metadata, favorites, playlists,
  genre filters, visualizers and a separate visualizer window. Cover priority
  is embedded, folder, then downloaded. Online lookup is optional.
- The working manifest is **0.8.7**. Explorer Open with and file associations
  are included. Opened tracks last for the session without replacing the
  saved library folder.
- Folder import is listed under Unreleased. `desktop/import-library.mjs` and
  `src/import-library.js` handle organized, verified copies and progress.
  Preserve originals and collision handling. The six-band EQ is wired into
  `src/main.js` with settings key `mando-eq-v1`. Its JS, CSS and browser test
  are tracked. The changelog lacks an EQ entry.
- Local setup and portable executables exist under `release/0.8.8/`. Their
  filenames alone cannot establish which source or features they contain.
- Start in `src/main.js` for UI and playback, `desktop/main.cjs` and
  `desktop/preload.cjs` for Windows integration, and `desktop/library.mjs`
  and `desktop/artwork.mjs` for scanning and covers. Run `npm run dev` for
  the browser or `npm run desktop` for Electron from the repository root.

## Rust Native player

[Native guide and validation](native/README.md) · [Manifest](native/Cargo.toml)

- **0.9.0** in Cargo.toml and the Native guide. Local standalone and setup
  executables exist in `release/`. Native uses its own profile under
  `%LOCALAPPDATA%\MandoNative`. Do not assume Electron settings or packs migrate.
- Under `native/src/`, start with `main.rs` and `ui.rs` for the player,
  `library.rs`, `organize.rs` and `art.rs` for collections, imports and covers,
  and `audio.rs`, `stream.rs` and `spatial.rs` for playback, surround,
  ambisonic headphones and optional local OpenTrack input.
- Butterchurn uses WebView2 by default with Lactea fallback. See `bridge.rs`,
  `milk.rs` and `studio.rs` for visualizer work. Follow the Native guide for
  renderer tests and isolated smoke profiles. Rebuild without smoke for shipping.

## Verification at review

| Working directory | Command | Result |
| --- | --- | --- |
| Repository root | `npm test` | 48 passed |
| `native/` | `cargo test --locked --release --offline` | 18 passed, 11 ignored |

Browser, Electron desktop, packaged and Native extended or device tests were
not run. For Electron UI changes run `npx playwright test` (Edge), then
`npm run test:desktop` for Windows integration. Check the intended package
before `npm run test:packaged`. Some extended Native checks require network
access, fixtures or graphics hardware. See the Native guide before running them.
