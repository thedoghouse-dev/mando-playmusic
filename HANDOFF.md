# Mando Play Music handoff

## Project direction · 2026-12-20

The owner selected **Rust Native** as the primary Mando Play Music application.
Use `native/` for ongoing development, testing and releases. Use the version in
`native/Cargo.toml` when reporting the current app version.

Preserve **Electron 0.8.8** as a legacy reference for behavior and feature
comparisons. Native changes do not need parallel Electron updates. This decision
changes development priorities only. Both implementations remain available.

## Parity review · 2026-12-20

See [Native vs Electron](NATIVE-PARITY.md) for source findings and test cases.
The report and handoff were pushed to GitHub main in `060ec02`. The report
records 0.9.0 behavior. See below for changes since that review.

## Native 0.9.1 packaged · 2026-12-20

- Explorer startup and forwarded file selections use a temporary queue independent
  of saved roots and background scans. Explicit Add files, Add folder and drops
  still persist. Sources lets users remove old entries without deleting music.
  Older settings cannot distinguish intentional additions from accidental ones.
- Shuffle off restores the original queue even after changing views. Play all
  disables shuffle. Continuous shuffle at the end of a queue remains undecided.
- Run `cargo test --locked --release --offline` from native. 21 passed including
  three library and queue regressions, 11 ignored. Formatting passed.
  The offline release build succeeded. Windows reports product and file version
  0.9.1 for `native/target/release/mando-native.exe`.
- Verified GitHub main contains `b99e7dd` (source) and `ca4a01d` (Windows x64
  packages). See [standalone](release/Mando-Play-Music-Native-0.9.1.exe),
  [installer](release/Mando-Play-Music-Native-0.9.1-Setup.exe) and
  [SHA-256 checksums](release/Mando-Play-Music-Native-0.9.1-SHA256.txt).
  Both binaries are unsigned. No separate GitHub Release was created.
- Desktop checks used generated WAV files and disposable profiles. The smoke
  build passed playback, EQ, seek and visualizer checks. The regular build
  played only selected files on cold launch and second-instance forwarding.
  Next, Previous, shuffle, Play all and Sources removal worked. The removed
  file remained on disk. Restarting the packaged standalone restored just the
  retained library track. Fixed and verified singular track and song labels.
- Both executables report 0.9.1. Extracted the NSIS installer and verified the
  player matches the standalone byte for byte. NSIS warned about missing
  LegalCopyright metadata. Installation, uninstall and shell registration
  remain untested. File opening used the executable arguments directly.
- Suggested next parity work is multi-genre filtering and album browsing.

## Rust Native player

[Native guide and validation](native/README.md) · [Manifest](native/Cargo.toml)

- **0.9.1** in Cargo.toml and the Native guide. The 0.9.1 standalone and setup
  executables exist in `release/`. Native uses its own profile under
  `%LOCALAPPDATA%\MandoNative`. Do not assume Electron settings or packs migrate.
- Under `native/src/`, start with `main.rs` and `ui.rs` for the player,
  `library.rs`, `organize.rs` and `art.rs` for collections, imports and covers,
  and `audio.rs`, `stream.rs` and `spatial.rs` for playback, surround,
  ambisonic headphones and optional local OpenTrack input.
- Butterchurn uses WebView2 by default with Lactea fallback. See `bridge.rs`,
  `milk.rs` and `studio.rs` for visualizer work. Follow the Native guide for
  renderer tests and isolated smoke profiles. Rebuild without smoke for shipping.

## Player architecture

Electron 0.8.8 and Rust Native 0.9.1 are separate Windows applications with
independent profiles and versions. The root Electron app shares its UI with
the browser player. Changes there do not automatically carry over to Native.

Native runs without Electron. Its Rust build embeds Butterchurn and the MilkDrop
preset converter from the root JavaScript dependencies in `native/src/bridge.rs`.
Keep those dependencies available for Native builds. Windows WebView2 hosts
Butterchurn at runtime. Lactea can render without WebView2.

## Git history

The following checkpoints belong to [GitHub main](https://github.com/thedoghouse-dev/mando-playmusic/tree/main).
No GitHub release was published as part of these updates.

- `5647744` captures the Electron changes, including the EQ and import tests.
- `ccb4fd4` adds Native, including bundled assets, licenses, Cargo.lock and
  audio fixtures. This commit contains both players.
- `bfcedd0` adds AGENTS.md and HANDOFF.md.
- `4317410` aligns Electron metadata and documentation with 0.8.8.

Build output is ignored by default. The three 0.9.1 files linked above are tracked.
Git's whitespace check flagged an existing extra blank line at the end of
`native/Cargo.toml`, preserved in the snapshot.

## Electron version check · 2026-12-20

The Electron checkpoint included the 0.8.8 features but retained 0.8.7 in
the package and lockfile. The archived Windows package identified itself as
0.8.8. The manifest, lockfile, README and changelog now agree with that build.
For a future Electron release, update both Electron manifests, check the setup
and portable names in the README, and move completed changes out of Unreleased.
The About dialog uses Electron's app.getVersion(). The packaged test script
selects a versioned build using package.json.

## Legacy Electron reference and browser player

[README](README.md) · [Changelog](CHANGELOG.md) · [Scripts](package.json)

- Git history starts at 0.8.0, followed by 0.8.3 branding and artwork through
  0.8.6. The player supports local libraries, metadata, favorites, playlists,
  genre filters, visualizers and a separate visualizer window. Cover priority
  is embedded, folder, then downloaded. Online lookup is optional.
- The working manifest is **0.8.8**. Explorer Open with and file associations
  are included. Opened tracks last for the session without replacing the
  saved library folder.
- Version 0.8.8 includes folder import and EQ. `desktop/import-library.mjs` and
  `src/import-library.js` handle organized, verified copies and progress.
  Preserve originals and collision handling. The six-band EQ is wired into
  `src/main.js` with settings key `mando-eq-v1`.
- Local setup and portable executables are in `release/0.8.8/`. The setup
  SHA-512 matched latest.yml. After `npm run build`, 78 files under dist,
  desktop, shared, src and build matched the unpacked app.asar byte for byte.
  Isolated development and packaged launches both reported 0.8.8 and showed EQ.
- Start in `src/main.js` for UI and playback, `desktop/main.cjs` and
  `desktop/preload.cjs` for Windows integration, and `desktop/library.mjs`
  and `desktop/artwork.mjs` for scanning and covers. Run `npm run dev` for
  the browser or `npm run desktop` for Electron from the repository root.

## Historical verification at the 0.9.0 review

| Working directory | Command | Result |
| --- | --- | --- |
| Repository root | `npm test` | 48 passed |
| `native/` | `cargo test --locked --release --offline` | 18 passed, 11 ignored |

The full browser, Electron desktop, packaged and Native extended or device suites
were not run. For Electron UI changes run `npx playwright test` (Edge), then
`npm run test:desktop` for Windows integration. Check the intended package
before `npm run test:packaged`. Some extended Native checks require network
access, fixtures or graphics hardware. See the Native guide before running them.
