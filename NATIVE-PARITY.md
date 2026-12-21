# Rust Native 0.9.0 compared with Electron 0.8.8

Reviewed 2026-12-20 at `2a906f4`. This is a source and test review of the Windows
players. Priorities are recommendations. No runtime tests were run for this review.
The browser player is outside the desktop parity target.

## 1. Library and playback

### Explorer Open with can change the saved library

[Electron](src/main.js#L357) queues the opened files for this session. In
[Native](native/src/main.rs#L95), startup files enter the saved roots structure.
[Forwarded files](native/src/main.rs#L410) go through rescan, which marks settings
dirty. [After scanning](native/src/main.rs#L429), Native starts the first opened
file with **all scanned tracks** in the queue. Next can play unrelated music.
A settings save can keep those external files in the library. I found no UI
for removing individual scan roots.

Check with a saved folder and two external tracks on cold launch and while
running. Next should stay in the opened selection. Change volume and restart.
Verify only the original folder remains. Keep explicit Add folder independent.
Use [Electron's Explorer scenarios](scripts/test-open-files-desktop.mjs) as a reference.

### Genre filtering and album browsing are incomplete

[Electron](shared/genres.js) handles separate tags, normalized case, per-genre
counts and Unknown genre. Native [reads one genre](native/src/library.rs#L164),
[compares exact strings](native/src/main.rs#L206) and [omits empty values](native/src/ui.rs#L296).
The genre sort puts blank strings first. The [album overview](native/src/ui.rs#L425)
groups by artist and album and returns before sort and playback controls.
Electron also sorts album cards by genre and shows genre labels.

Check Rock, rock, a dual Rock/Jazz track and an untagged track. Verify counts,
case-insensitive matches, Unknown genre, and playback of filtered results in
Albums as well as Tracks. See [genre tests](tests/browser/genre-filter.spec.js).

### Shuffle behavior differs

[Electron Play genre](src/main.js#L117) clears shuffle. Native [Play all](native/src/ui.rs#L458)
starts with the first visible track but [shuffles the rest](native/src/main.rs#L240)
if shuffle remains enabled. [Electron](src/main.js#L300) keeps advancing in
shuffle mode. [Native](native/src/main.rs#L443) stops after one pass unless
repeating a track. Decide whether continuous shuffle is wanted before changing it.

## 2. Visuals

- **Output resolution.** [Native](native/src/studio.rs#L450) caps MilkDrop at
  1280 pixels wide and 1080 high. A 16:9 output renders at most 1280 × 720
  before scaling. [Electron](src/visuals/frame.js#L12) allows up to 4096 pixels
  per dimension. Compare frame rate and detail on a large display before
  increasing the cap. The [WebView2 bridge](native/src/bridge.rs#L21) also limits buffers.
- **Mando colors.** [Electron](src/visuals/mando-plugin.js) can recolor MilkDrop
  waves and shapes. [Native](native/src/ui.rs#L745) draws MilkDrop textures
  unchanged and uses its palette in the lightweight drawing path. Check the
  same preset with contrasting colors. Renderer selection and recoloring
  are separate capabilities.
- **Renderer compatibility.** The [Native guide](native/README.md) reports
  455/455 bundled frame matches for WebView2 and 10/455 for Lactea in a fixed
  reference comparison. These are exact frame matches, not counts of playable
  presets. Default Butterchurn already covers much of the original behavior.

## 3. Smaller differences

- Electron has [playlist name search and overview cards](src/main.js#L470).
  The [Native sidebar](native/src/ui.rs#L162) lists names. Its track search
  filters songs within a playlist.
- Electron supports [slash to focus search](src/main.js#L311), [Ctrl+O, shortcut
  help and About](desktop/main.cjs#L186). I found no corresponding actions in
  [Native keyboard handling](native/src/main.rs#L454). Media controls, seeking,
  F5, F11 and preset navigation are present.
- [Native](native/src/library.rs#L177) tries the first embedded picture and
  cover.jpg before folder.jpg. [Electron](desktop/artwork.mjs) selects a cover
  from embedded pictures and prioritizes folder.jpg. Test a back cover first
  and conflicting folder images. Native also accepts additional filenames.

## Already present and migration considerations

Both have local scanning, playback, favorites, playlists with reordering,
album browsing, EQ, verified folder imports, cover lookup and bulk downloads,
preset imports, timed and beat-driven rotation, pop-out visuals and saved window
placement. Presence does not guarantee identical behavior.

Native adds spatial audio, head tracking and an optional iTunes artwork source.
Its separate profile has no automatic Electron migration documented. A one-time
transfer of playlists, favorites, settings and packs would help existing users.
Treat migration as a new feature. Check profiles using disposable test data.
