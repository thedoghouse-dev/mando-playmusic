# Mando Play Music Native 0.9.1

Use the Windows x64 standalone executable or run the per-user installer. Both use the same native profile at `%LOCALAPPDATA%\MandoNative`. This profile is separate from the Electron app. Previous native playlists, EQ and favorites stay in settings.json. The installer adds Start menu and desktop shortcuts and registers an Open with option. It leaves the default player unchanged. Uninstalling preserves the profile.

## Listen and organize

Add folders, drop local files, use Windows Open with, or start the generated demo. Opening another file while Native runs forwards it to the same player. Choose a track title to play, an artist to search or an album to browse. Sort by artist, title, album, genre or duration. Play all and Shuffle play use the filtered list. Repeat loops the current track.

### Library sources and playback in 0.9.1

**Open with** starts a temporary queue of the selected audio files, including when Native is already running. Next and Previous stay within that selection. Opening a file this way leaves saved library sources unchanged. Turning shuffle off restores the queue's original order even after you browse elsewhere. **Play all** starts in displayed order and turns shuffle off.

Use **Add files**, **Add folder** or drag and drop to save sources. Open **Sources** next to **Rescan** to remove an individual file or folder added by an earlier version. Removing a source leaves files on disk, playlist entries and favorites intact. A track remains in the library if another source includes it.

### Supported audio

Native plays Opus in Ogg and WebM and Vorbis in WebM. Set your Windows default device to quad, 5.1 or 7.1 before starting playback to hear matching surround files in standard Windows speaker order. A 7.1 output also accepts 5.1. Other surround layouts are mixed to stereo or mono, including the center, bass and rear channels. Video tracks are ignored. Seeking and EQ work without an external decoder or FFmpeg installation.

### Spatial audio

Use headphones and open **Spatial audio** in the sidebar. Ambisonic headphones is enabled by default for Opus families 2 and 3. It renders horizontal and vertical directions through two ears using the ACN/SN3D harmonics, family 3 projection coefficients and measured SADIE II D1 responses. A separate stereo bed stays fixed. This is binaural headphone playback, with no height-speaker routing or positional translation. Individual listeners may perceive direction differently. High orders require more CPU. Turn the option off for the [standard stereo downmix](https://www.rfc-editor.org/rfc/rfc8486.html#section-4). The Ogg reader expects OpusHead on the first page.

For [OpenTrack](https://github.com/opentrack/opentrack/wiki/UDP-Protocol), choose UDP over network with destination 127.0.0.1 and port 4242. Enable **Listen for head tracking**, face forward and press **Recenter**. The player accepts yaw, pitch and roll in degrees via local UDP. Positive angles turn left, look up and raise the left ear respectively. Invert the corresponding axis in the tracker if needed. Use the sliders to audition motion or apply offsets. If packets stop for one second, manual angles take over. Closing the panel keeps tracking active. Turn listening off to release the port. The listener starts off at each launch.

The D1 measurements are from the University of York [SADIE II database](https://www.york.ac.uk/sadie-project/database.html), via [OpenAL Soft](https://github.com/kcat/openal-soft/blob/master/docs/hrtf.txt). The measurement license and attribution are in the Spatial audio panel and assets/SADIE-LICENSE.txt.

Family 255 follows the file's custom channel map, including duplicate and silent entries. For enough device channels, mapped channels play in index order. Otherwise alternate channels are mixed to the left and right, or all channels to mono. The player cannot infer speaker positions from this format.

Create a playlist in the sidebar. Clear the search and genre filters, then drag a row by its grip and release at the insertion line. Hold near an edge to scroll. Expand the unavailable tracks section to review or remove missing files. Use + beside a track to add or remove it and to move it up or down in a playlist. Use Add album to playlist for the visible album tracks. Rename or delete a playlist from its own view. Removing a playlist leaves files intact.

Add folder reads the collection in place. Import into library makes organized copies. Select a destination from library folders and a separate source folder. Review the proposed names, then choose Copy into library. The importer uses artist, album, disc and track tags, verifies copied bytes with SHA-256, skips identical destinations, numbers collisions and preserves originals. Stop lets the current copy finish. To search for artwork for newly copied albums, enable Find missing covers after copying and select MusicBrainz or iTunes. You can also run a search later from Albums.

## Artwork and privacy

Open an album and select Find cover art. Check the search text and provider, search, preview a result and choose Use this cover. MusicBrainz searches release groups and retrieves images from the Cover Art Archive. The iTunes checkbox uses Apple instead. For bulk searches, Albums → Find missing covers lets you select a provider explicitly. Only a unique exact artist and title match is saved automatically. Stop cancels between requests. Busy services can interrupt a run. Resume by starting the search again.

Online lookup sends artist and album text to the selected provider and requests its artwork. No audio is uploaded. Embedded pictures and local folder covers take priority over downloads. Downloads go into the native profile, leaving tags and original artwork unchanged.

## Visuals and EQ

Open Visuals for Visualization Studio. MilkDrop receives separate left and right samples after EQ. Converted presets retain conditional expressions, arithmetic helpers, motion vector settings and custom wave flags. Resizing preserves visual feedback. Tidal and three Mando Originals are MilkDrop presets. The bundled Classic, Extra, Extra2 and MD1 packs contain 455 Butterchurn presets. Aurora, Pulse and Orbit are lightweight Rust visuals. Search by name, mark favorites, filter by pack, choose packs for rotation, adjust sensitivity, set the Mando palette and enable timed or beat-triggered changes. Blend applies between MilkDrop presets. A renderer restart leaves the audio engine running.

Import preset or ZIP accepts .milk, compatible Butterchurn JSON, Mando visual-pack JSON and ZIPs with presets and PNG, JPEG, WebP, BMP, TGA and supported DDS textures. ZIP textures are matched by filename stem without regard to ASCII case. Use unique texture names across folders. Legacy imports accept BOM-marked UTF-16, missing shader version fields and gaps in numbered shader or equation lines. The app keeps a local copy under packs. Removing a pack removes its catalog entry. Only load trusted packs. The native renderer runs on a worker thread in the player process. Butterchurn validates imported equations with Acorn and compiles supported math expressions. It supports converter-generated counted loops in initialization and frame equations with limits on nesting, iterations and total work. It rejects arbitrary JavaScript calls and unrestricted loops. Graphics support depends on the GPU, drivers and shader dialect. The converter recognizes custom warp and composite shaders and translates common matrix, blur and volume noise operations. Check the studio for warnings about missing textures or fallback shaders. Unsupported constructs can change the result or cause a preset to fail.

Pop out opens one movable visualizer window. It shares the current frame with the player and never opens another sound device. The app remembers the window position, size, open state and fullscreen preference. Use Music controls to return to the player. Closing the visualizer leaves playback running.

EQ provides six bands from 60 Hz to 14 kHz. Adjust a slider or select a preset to enable processing. Turn off Enable EQ to compare without losing settings. Boosts reserve headroom and can reduce overall loudness.

| Shortcut | Action |
| --- | --- |
| Space | Play or pause |
| Left / Right in the player | Seek five seconds |
| E | Equalizer |
| F | Focus view in player or fullscreen in visualizer |
| F11 | Fullscreen |
| Ctrl+Shift+V | Open the visualizer window |
| N / P | Next or previous visual |
| F5 | Rescan |
| Escape | Exit fullscreen or close the EQ or studio |

Double-click the pop-out image to toggle fullscreen. Its arrow keys change presets. The player also checks the three media transport keys when focused.

## Renderer selection

Open **Visuals → Renderer**. Butterchurn (WebView2) is the default. The Windows EXE contains Butterchurn 2.6.7, its preset converter and the equation parser. The interface, playback, EQ and spatial audio stay in Rust. No Electron process, companion ZIP, local server or internet connection is required. Windows must have a WebView2 runtime supporting shared buffers and WebGL 2 for Butterchurn mode. The renderer uses the Windows runtime in a hidden web view and sends pixels to Rust through shared memory.

Choose **Native (Lactea)** for rendering without WebView2. The choice is saved. A WebView2 startup or preset error switches the affected visual to Lactea and adds a diagnostic in Visuals. Use Restart renderer to retry. The two renderers can produce different images. Aurora, Pulse and Orbit always use Rust. MilkDrop output is capped at 1280 × 1080 before display scaling. Native has its own profile and does not migrate the Electron library or downloaded packs.

Live Butterchurn uses the latest 1,024 post-EQ stereo frames resampled to the output device rate. Mono is mixed before byte conversion. Pause sends silence. The renderer follows elapsed frame time and preserves feedback during cuts, blends and texture changes. Sensitivity adjusts beat detection in this mode. On beat uses bass energy up to 300 Hz and waits up to three seconds past the interval. New profiles use two-second MilkDrop blends.

To add the optional 160-preset collection, choose **Visuals → Import preset or ZIP** and select Mando-Play-Music-Native-0.9.0-MilkDrop.zip (or a newer collection). The archive contains source paths and upstream licensing notes. It stays separate from both Windows executables.

The local reference check compared RGB values on frame six at 320 × 180, 30 fps, with a fixed seed, synthetic stereo input, loaded textures and zero blend. WebView2 matched all 455 bundled catalog frames and ten additional import cases covering five raw third-party presets and their JSON conversions. Lactea matched 10 of the 455 bundled frames. This does not establish pixel equality for arbitrary files, GPUs, runtime versions or live audio sequences.

An independent Edge replay of a 48 kHz Opus playback trace matched 75 of 75 WebView2 frames, including 25 blended frames, an imported preset and a hard cut. This compares the renderer at 320 × 180 with the same recorded PCM, timing and random seed. Audio decoding, device latency, final display scaling and the Electron UI are outside this comparison.

For raw .milk files, the compatibility layer makes HLSL precedence explicit, expands blur expressions, adapts sampler declarations and mutable uniforms, and supplies the missing point size for dotted waves. It normalizes subtraction followed by unary plus in equations. Division by a zero zoom parameter in converted vector expressions uses a neutral zoom of one.

**Recover black MilkDrop frames** is on by default in Visuals. After 0.75 seconds of solid black it can display the preset's own feedback buffer before the composite shader. A nonblack composite always takes priority and reduces the accumulated blackout time. Recovery is disabled during blends. Turn the option off to preserve intentional blackouts. This option applies only to imported raw MilkDrop in WebView2.

The expanded check uses 16 files from each of ten categories in the pinned projectM archive. It compares two frame-30 samples per preset with steady and pulsed audio. Presets 098 and 100 also have 12 samples each, taken every ten frames during a four-second sequence. A one-color frame is flat. A two-color mask can have spatial detail. The CSV lists the number of distinct RGB values, the displayed stage and the SHA-256 of each output and reference. The Edge comparison uses the same conversion and point-size repairs, checks shader linking and separately reads the final and pre-composite buffers. It verifies rendering of the converted data, without establishing identity to the original Winamp renderer. The optional ZIP contains the original .milk files with the upstream license and source listing. Rights may remain with the individual authors.

## Build and validation

Use Rust MSVC and the Windows SDK. Install the repository's pinned JavaScript dependencies first. The Rust build embeds source files from node_modules. The reference suite also uses installed Edge through Playwright. Run these commands from native.

```powershell
cargo fmt --check
cargo test --locked --release
node test-packs.mjs
node fetch-test-presets.mjs
node reference.mjs
py -3 collection.py
cargo test --locked --release -- --include-ignored
node reference.mjs --collection
$env:MANDO_PULSED='1'
cargo test --locked --release collection_frames -- --ignored
node reference.mjs --collection
$env:MANDO_PULSED=$null
$env:MANDO_EXTENDED='1'
cargo test --locked --release collection_frames -- --ignored
node reference.mjs --collection
$env:MANDO_EXTENDED=$null
py -3 collection.py --package
cargo build --locked --release
makensis installer.nsi
```

The fixture script downloads five .milk files from a pinned revision of [projectM's Cream of the Crop collection](https://github.com/projectM-visualizer/presets-cream-of-the-crop/tree/0180df21f5e0bd39b9060cc5de420ed2f1f9e509) into target/imports. The extended tests require a graphics adapter and perform a public iTunes lookup. Frame comparison results are in target/webview.csv and target/parity.csv. The texture test loads a generated ZIP, checks the resulting pixel and checks rejection of a non-math call.

For a desktop check, use a temporary LOCALAPPDATA profile in the current shell and run `cargo run --release --features smoke -- "C:\Music\test.wav"` with an active output device and an audible track longer than eight seconds. This exercises EQ, seek, fullscreen and windowed rendering, writes target/smoke.png and target/display.png, then exits. Rebuild without the smoke feature before packaging. The regular executable is target/release/mando-native.exe.

For live replay, prepare the collection first. In a fresh smoke profile, set MANDO_TRACE to target/live9.jsonl with an empty file before starting the smoke run from native. Only use a test tone you intend to record. This opt-in smoke feature appends PCM, preset source, timing and frame hashes locally. Run node motion.mjs afterward to compare the trace and export hashes. The shipping build omits tracing.

Use node build-renderer.mjs to regenerate assets/Additional.zip. The Classic preset archive is bundled. To regenerate from the repository's installed JavaScript dependencies, run `node catalog.mjs` in this directory. Preset credits are in assets/Presets-LICENSE.txt and Visualization Studio.
