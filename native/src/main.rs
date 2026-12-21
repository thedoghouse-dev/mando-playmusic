#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod art;
mod audio;
mod bridge;
mod converted;
mod instance;
mod library;
mod milk;
mod organize;
mod reorder;
mod signal;
mod spatial;
mod stream;
mod studio;
mod ui;
#[cfg(windows)]
mod windows;
use audio::{Equalized, Shared};
use eframe::egui::*;
use library::{scan, Settings, Track};
use rand::seq::SliceRandom;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::{fs::File, io::BufReader, path::PathBuf, sync::mpsc::Receiver, time::Duration};

#[derive(PartialEq, Clone)]
enum View {
    All,
    Favorites,
    Playlist(String),
    Albums,
    Album(String, String),
}
struct Player {
    instance: instance::Instance,
    #[cfg(windows)]
    media: [bool; 3],
    active_list: Option<String>,
    import: organize::Import,
    thumbs: art::Thumbs,
    rename: String,
    studio: studio::Studio,
    art: art::Art,
    config: PathBuf,
    prefs: Settings,
    dirty: bool,
    tracks: Vec<Track>,
    loading: Option<Receiver<Vec<Track>>>,
    view: View,
    query: String,
    genre: String,
    list_name: String,
    device: Option<(OutputStream, OutputStreamHandle, u16, u32)>,
    sink: Option<Sink>,
    controls: Shared,
    now: Option<Track>,
    queue: Vec<PathBuf>,
    cursor: usize,
    cover: Option<TextureHandle>,
    error: String,
    tracking: spatial::Tracking,
    eq: bool,
    focus: bool,
    muted: bool,
    startup_files: Vec<PathBuf>,
    unshuffled: Option<Vec<PathBuf>>,
    manage_sources: bool,
}
impl Player {
    fn new(
        ctx: &Context,
        instance: instance::Instance,
        config: PathBuf,
        files: Vec<PathBuf>,
    ) -> Self {
        let mut visuals = Visuals::dark();
        visuals.panel_fill = Color32::from_rgb(16, 20, 16);
        visuals.window_fill = Color32::from_rgb(25, 32, 23);
        visuals.extreme_bg_color = Color32::from_rgb(13, 18, 13);
        visuals.selection.bg_fill = Color32::from_rgb(50, 76, 43);
        visuals.selection.stroke.color = ui::GREEN;
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(36, 45, 34);
        visuals.widgets.inactive.weak_bg_fill = visuals.widgets.inactive.bg_fill;
        visuals.widgets.inactive.fg_stroke.color = Color32::from_rgb(220, 230, 214);
        ctx.set_visuals(visuals);
        ctx.style_mut(|s| {
            s.spacing.item_spacing = vec2(9., 8.);
            s.spacing.button_padding = vec2(10., 6.);
            s.spacing.interact_size.y = 26.;
        });

        let mut prefs = Settings::load(&config);
        #[cfg(windows)]
        {
            prefs.studio.pos = windows::display_position(prefs.studio.pos);
        }

        let loading = Some(scan(prefs.roots.clone()));
        let controls = Shared::default();
        if prefs.enabled {
            controls.lock().unwrap().gains = prefs.gains;
        }
        Self {
            instance,
            #[cfg(windows)]
            media: [false; 3],
            active_list: None,
            import: Default::default(),
            thumbs: Default::default(),
            rename: String::new(),
            studio: studio::Studio::new(&mut prefs),
            art: Default::default(),
            config,
            prefs,
            dirty: false,
            tracks: vec![],
            loading,
            view: View::All,
            query: String::new(),
            genre: String::new(),
            list_name: String::new(),
            device: None,
            sink: None,
            controls,
            now: None,
            queue: vec![],
            cursor: 0,
            cover: None,
            error: String::new(),
            tracking: Default::default(),
            eq: false,
            focus: false,
            muted: false,
            startup_files: files,
            unshuffled: None,
            manage_sources: false,
        }
    }
    fn save(&mut self) {
        if self.dirty {
            if !self.prefs.shuffle {
                if let Some(list) = self
                    .active_list
                    .as_ref()
                    .and_then(|name| self.prefs.lists.get(name))
                {
                    if let Some(track) = &self.now {
                        let available: std::collections::HashSet<_> =
                            self.tracks.iter().map(|t| &t.path).collect();
                        let mut order: Vec<_> = list
                            .iter()
                            .filter(|p| available.contains(*p))
                            .cloned()
                            .collect();
                        self.cursor =
                            order
                                .iter()
                                .position(|p| *p == track.path)
                                .unwrap_or_else(|| {
                                    let i = self.cursor.min(order.len());
                                    order.insert(i, track.path.clone());
                                    i
                                });
                        self.queue = order;
                    }
                }
            }
            if let Err(e) = self.prefs.save(&self.config) {
                self.error = e.to_string();
            }
            self.dirty = false;
        }
    }
    // Explorer requests are temporary. Only explicitly supplied directories
    // join the saved roots, preserving command-line folder support.
    fn poll_open(&mut self, ctx: &Context) -> bool {
        let mut paths = std::mem::take(&mut self.startup_files);
        if let Some(forwarded) = self.instance.poll() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            paths.extend(forwarded);
        }
        if paths.is_empty() {
            return false;
        }
        let (folders, mut files): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| p.is_dir());
        if !folders.is_empty() {
            self.rescan(folders);
        }
        let mut seen = std::collections::HashSet::new();
        files.retain(|p| library::is_audio_path(p) && p.is_file() && seen.insert(p.clone()));
        if files.is_empty() {
            return false;
        }
        self.active_list = None;
        self.unshuffled = self.prefs.shuffle.then(|| files.clone());
        self.queue = files;
        self.cursor = 0;
        if self.prefs.shuffle {
            self.queue[1..].shuffle(&mut rand::thread_rng());
        }
        true
    }

    fn toggle_shuffle(&mut self) {
        self.prefs.shuffle = !self.prefs.shuffle;
        self.dirty = true;
        if self.queue.is_empty() {
            return;
        }
        if self.prefs.shuffle {
            self.unshuffled = Some(self.queue.clone());
            self.queue[self.cursor + 1..].shuffle(&mut rand::thread_rng());
        } else if let Some(order) = self.unshuffled.take() {
            let current = &self.queue[self.cursor];
            self.cursor = order.iter().position(|p| p == current).unwrap_or(0);
            self.queue = order;
        }
    }

    fn remove_source(&mut self, index: usize) {
        self.prefs.roots.remove(index);
        self.rescan(vec![]);
    }

    fn rescan(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            if !self.prefs.roots.contains(&p) {
                self.prefs.roots.push(p);
            }
        }
        self.loading = Some(scan(self.prefs.roots.clone()));
        self.view = View::All;
        self.genre.clear();
        self.query.clear();
        self.dirty = true;
    }
    fn visible(&self) -> Vec<usize> {
        let q = self.query.to_lowercase();
        let order: std::collections::HashMap<_, _> = match &self.view {
            View::Playlist(name) => self
                .prefs
                .lists
                .get(name)
                .into_iter()
                .flatten()
                .enumerate()
                .map(|(i, p)| (p, i))
                .collect(),
            _ => Default::default(),
        };
        let mut rows: Vec<usize> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                (self.genre.is_empty() || self.genre == t.genre)
                    && t.search.contains(&q)
                    && match &self.view {
                        View::Favorites => self.prefs.favorites.contains(&t.path),
                        View::Playlist(_) => order.contains_key(&t.path),
                        View::Album(a, b) => t.group() == a && &t.album == b,
                        _ => true,
                    }
            })
            .map(|(i, _)| i)
            .collect();
        if !order.is_empty() {
            rows.sort_by_cached_key(|&i| order[&self.tracks[i].path]);
        } else if !matches!(self.view, View::Playlist(_) | View::Album(..)) {
            match self.prefs.sort {
                1 => rows.sort_by_key(|&i| &self.tracks[i].title),
                2 => rows.sort_by_key(|&i| &self.tracks[i].album),
                3 => rows.sort_by_key(|&i| &self.tracks[i].genre),
                4 => rows.sort_by_key(|&i| self.tracks[i].seconds as u64),
                _ => (),
            }
        }
        rows
    }
    fn start(&mut self, ctx: &Context, rows: Vec<usize>, index: usize) {
        if rows.is_empty() {
            return;
        }
        self.unshuffled = None;
        self.active_list = match &self.view {
            View::Playlist(name) if self.query.is_empty() && self.genre.is_empty() => {
                Some(name.clone())
            }
            _ => None,
        };
        self.queue = rows.iter().map(|&i| self.tracks[i].path.clone()).collect();
        self.cursor = index;
        if self.prefs.shuffle {
            self.unshuffled = Some(self.queue.clone());
            self.queue.swap(0, index);
            self.queue[1..].shuffle(&mut rand::thread_rng());
            self.cursor = 0;
        }
        self.play(ctx);
    }
    fn play(&mut self, ctx: &Context) {
        if let Err(e) = self.open(ctx) {
            self.error = format!("Cannot play file. {e}");
            self.sink = None;
            self.now = None;
            self.cover = None;
        }
    }
    fn new_sink(&mut self) -> Result<Sink, Box<dyn std::error::Error>> {
        if self.device.is_none() {
            use rodio::{
                cpal::{default_host, traits::HostTrait},
                DeviceTrait,
            };
            self.device = Some(
                if let Some((stream, handle, n, rate)) =
                    default_host().default_output_device().and_then(|dev| {
                        let config = dev.default_output_config().ok()?;
                        let channels = config.channels();
                        let rate = config.sample_rate().0;
                        let (stream, handle) =
                            OutputStream::try_from_device_config(&dev, config).ok()?;
                        Some((stream, handle, channels, rate))
                    })
                {
                    (stream, handle, n, rate)
                } else {
                    let (stream, handle) = OutputStream::try_default()?;
                    (stream, handle, 2, 44100)
                },
            );
        }
        let sink = Sink::try_new(&self.device.as_ref().unwrap().1)?;
        sink.set_volume(if self.muted { 0. } else { self.prefs.volume });
        self.sink = None;
        self.error.clear();
        let mut audio = self.controls.lock().unwrap();
        audio.wave.clear();
        audio.pcm.clear();
        Ok(sink)
    }
    fn open(&mut self, ctx: &Context) -> Result<(), Box<dyn std::error::Error>> {
        let sink = self.new_sink()?;
        let path = &self.queue[self.cursor];
        let mut t = self
            .tracks
            .iter()
            .find(|t| &t.path == path)
            .cloned()
            .unwrap_or_else(|| Track::read(path.clone()));
        let src: Box<dyn Source<Item = f32> + Send> = if stream::handles(path) {
            Box::new(stream::Stream::with_pose(
                path,
                self.device.as_ref().unwrap().2,
                Some(self.tracking.shared.clone()),
            )?)
        } else {
            Box::new(Decoder::new(BufReader::new(File::open(path)?))?.convert_samples::<f32>())
        };
        if t.seconds <= 0. {
            t.seconds = src.total_duration().unwrap_or_default().as_secs_f32();
        }
        sink.append(Equalized::new(src, self.controls.clone()));
        self.cover = t
            .artwork(&self.config)
            .map(|img| ctx.load_texture("cover", img, TextureOptions::LINEAR));
        self.sink = Some(sink);
        self.now = Some(t);
        Ok(())
    }
    fn demo(&mut self) {
        match self.new_sink() {
            Err(e) => self.error = e.to_string(),
            Ok(sink) => {
                let samples: Vec<f32> = (0..44100 * 8)
                    .map(|i| {
                        let t = i as f32 / 44100.;
                        [110., 164.81, 220., 261.63, 329.63]
                            .iter()
                            .enumerate()
                            .map(|(n, f)| {
                                (t * f * std::f32::consts::TAU).sin()
                                    * (0.045 + 0.025 * (t * (n + 2) as f32).sin())
                            })
                            .sum::<f32>()
                            * (t * 5.).min(1.)
                            * ((8. - t) * 5.).min(1.)
                    })
                    .collect();
                sink.append(Equalized::new(
                    rodio::buffer::SamplesBuffer::new(1, 44100, samples).repeat_infinite(),
                    self.controls.clone(),
                ));
                self.queue.clear();
                self.unshuffled = None;
                self.active_list = None;
                self.cover = None;
                self.sink = Some(sink);
                self.now = Some(Track {
                    title: "Midnight signal".into(),
                    artist: "Mando demo".into(),
                    ..Default::default()
                });
            }
        }
    }
    fn advance(&mut self, ctx: &Context, back: bool) {
        if self.queue.is_empty() {
            return;
        }
        self.move_cursor(back);
        self.play(ctx);
    }
    fn move_cursor(&mut self, back: bool) {
        let n = self.queue.len();
        self.cursor = (self.cursor + if back { n - 1 } else { 1 }) % n;
    }
    fn toggle(&mut self, ctx: &Context) {
        if let Some(s) = &self.sink {
            if s.is_paused() {
                s.play()
            } else {
                s.pause()
            }
        } else {
            let rows = self.visible();
            let first = if self.now.is_none() && self.view == View::All && !rows.is_empty() {
                rand::random::<usize>() % rows.len()
            } else {
                0
            };
            self.start(ctx, rows, first);
        }
    }
    fn seek(&mut self, secs: f32) {
        if let Some(s) = &self.sink {
            if let Err(e) = s.try_seek(Duration::from_secs_f32(secs.max(0.))) {
                self.error = e.to_string();
            }
        }
    }
    fn playing(&self) -> bool {
        self.sink
            .as_ref()
            .is_some_and(|s| !s.is_paused() && !s.empty())
    }
}
impl eframe::App for Player {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.dirty |= self.tracking.update(ctx, &mut self.prefs.spatial);
        #[cfg(windows)]
        if ctx.input(|i| i.focused) {
            ctx.request_repaint_after(Duration::from_millis(45));
            let keys = windows::media();
            if keys[0] && !self.media[0] {
                self.toggle(ctx);
            }
            if keys[1] && !self.media[1] {
                self.advance(ctx, true);
            }
            if keys[2] && !self.media[2] {
                self.advance(ctx, false);
            }
            self.media = keys;
        }
        ctx.request_repaint_after(Duration::from_millis(250));
        if self.poll_open(ctx) {
            self.play(ctx);
        }
        let paths = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect::<Vec<_>>()
        });
        if !paths.is_empty() {
            self.rescan(paths);
        }
        if let Some(rx) = &self.loading {
            if let Ok(tracks) = rx.try_recv() {
                self.tracks = tracks;
                self.thumbs = Default::default();
                self.loading = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        if self.sink.as_ref().is_some_and(Sink::empty) {
            if self.prefs.repeat && !self.queue.is_empty() {
                self.play(ctx);
            } else if self.cursor + 1 < self.queue.len() {
                self.advance(ctx, false);
            } else {
                self.sink = None;
                self.now = None;
                self.cover = None;
            }
        }
        if !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(Key::Space)) {
                self.toggle(ctx);
            }
            if ctx.input(|i| i.key_pressed(Key::F)) {
                self.focus = !self.focus;
            }
            if ctx.input(|i| i.key_pressed(Key::E)) {
                self.eq = !self.eq;
            }
            for (key, offset) in [(Key::ArrowLeft, -5.), (Key::ArrowRight, 5.)] {
                if ctx.input(|i| i.key_pressed(key)) {
                    if let (Some(t), Some(s)) = (&self.now, &self.sink) {
                        if t.seconds > 0. {
                            self.seek((s.get_pos().as_secs_f32() + offset).min(t.seconds));
                        }
                    }
                }
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.eq = false;
            self.studio.open = false;
            if ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            }
            self.focus = false;
        }
        #[cfg(feature = "smoke")]
        if self.playing() && !self.eq {
            self.select_visual(107);
            self.prefs.studio.blend = 0.42;
            self.prefs.studio.pop = true;
            self.prefs.studio.fullscreen = false;
            self.prefs.studio.auto = false;
            self.eq = true;
            self.prefs.enabled = true;
            self.prefs.gains = audio::PRESETS[1].1;
            self.controls.lock().unwrap().gains = self.prefs.gains;
            self.seek(2.0);
            assert!(self.error.is_empty(), "{}", self.error);
        }

        if !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(Key::N)) {
                self.step_visual(false);
            }
            if ctx.input(|i| i.key_pressed(Key::P)) {
                self.step_visual(true);
            }
            if ctx.input(|i| i.key_pressed(Key::F5)) {
                self.rescan(vec![]);
            }
            if ctx.input(|i| i.key_pressed(Key::F11)) {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
                self.focus = !full;
            }
            if ctx.input(|i| i.key_pressed(Key::V) && i.modifiers.ctrl && i.modifiers.shift) {
                self.prefs.studio.pop = true;
                self.dirty = true;
            }
        }

        #[cfg(feature = "smoke")]
        if std::env::var_os("MANDO_TRACE").is_some() && self.eq {
            let t = ctx.input(|i| i.time);
            match self.prefs.visual {
                107 if t > 2.0 => self.select_visual(108),
                108 if t > 3.0 => self.select_visual(self.studio.smoke_import()),
                i if i == self.studio.smoke_import() && t > 4.0 => {
                    self.prefs.studio.blend = 0.;
                    self.select_visual(109)
                }
                _ => (),
            }
        }
        self.tick_visual(ctx);
        #[cfg(feature = "smoke")]
        let hide = self.eq;
        #[cfg(feature = "smoke")]
        {
            self.eq = false;
        }
        self.draw(ctx);
        #[cfg(feature = "smoke")]
        {
            self.eq = hide;
        }
        self.show_studio(ctx);
        if self.import.draw(ctx, &self.prefs.roots) {
            self.rescan(vec![]);
        }
        if !self.art.busy() {
            if let Some((tracks, apple)) = self.import.pending.take() {
                self.art.missing(self.config.clone(), tracks, apple);
            }
        }
        if self.art.draw(ctx, &self.config) {
            self.thumbs = Default::default();
            if let Some(t) = &self.now {
                self.cover = t
                    .artwork(&self.config)
                    .map(|img| ctx.load_texture("cover", img, TextureOptions::LINEAR));
            }
        }
        self.popout(ctx);
        #[cfg(feature = "smoke")]
        {
            ctx.request_repaint();

            if ctx.input(|i| i.time) > 7. {
                std::process::exit(14);
            }
            if ctx.input(|i| i.time) > 5.0 {
                assert!(self.studio.message.is_empty(), "{}", self.studio.message);
                assert!(self.studio.texture.is_some(), "{}", self.studio.message);
                assert!(self.prefs.studio.pop);
                assert!(!self.prefs.studio.fullscreen);
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
                for event in ctx.input(|i| i.events.clone()) {
                    if let Event::Screenshot { image, .. } = event {
                        let data: Vec<_> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                        image::save_buffer(
                            "target/smoke.png",
                            &data,
                            image.width() as u32,
                            image.height() as u32,
                            image::ColorType::Rgba8,
                        )
                        .unwrap();
                        assert!(self.playing(), "{}", self.error);
                        assert!(self.sink.as_ref().unwrap().get_pos().as_secs_f32() > 2.);
                        assert!(self
                            .controls
                            .lock()
                            .unwrap()
                            .wave
                            .iter()
                            .any(|v| v.abs() > 0.001));
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                }
            }
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            self.save();
        }
        if self.sink.as_ref().is_some_and(|s| !s.is_paused()) {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.save();
    }
}
fn main() -> eframe::Result {
    let profile = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("MandoNative");
    let files: Vec<_> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .map(|p| std::path::absolute(&p).unwrap_or(p))
        .collect();
    let instance = match instance::Instance::claim(&profile, &files) {
        Ok(Some(i)) => i,
        Ok(None) => return Ok(()),
        Err(e) => {
            rfd::MessageDialog::new()
                .set_title("Mando Play Music")
                .set_description(format!("Cannot access the native profile. {e}"))
                .show();
            return Ok(());
        }
    };
    let mut viewport = ViewportBuilder::default()
        .with_inner_size([1150., 760.])
        .with_min_inner_size([930., 610.]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../../build/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    eframe::run_native(
        "Mando Play Music | Native",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| {
            Ok(Box::new(Player::new(
                &cc.egui_ctx,
                instance,
                profile.join("settings.json"),
                files,
            )))
        }),
    )
}

#[cfg(test)]
mod library_tests {
    use super::*;
    use std::fs;

    fn with_player(test: impl FnOnce(&mut Player, &Context, &[PathBuf])) {
        let dir = std::env::temp_dir().join(format!("mando-queue-{}", rand::random::<u128>()));
        let root = dir.join("library");
        fs::create_dir_all(&root).unwrap();
        let files = [dir.join("Z.opus"), root.join("A.opus"), dir.join("B.OPUS")];
        for path in files.iter().chain([root.join("unrelated.opus")].iter()) {
            fs::write(path, include_bytes!("../tests/fixtures/tone.opus")).unwrap();
        }
        let config = dir.join("settings.json");
        Settings {
            roots: vec![root],
            ..Default::default()
        }
        .save(&config)
        .unwrap();
        let ctx = Context::default();
        let instance = instance::Instance::claim(&dir, &[]).unwrap().unwrap();
        let mut player = Player::new(&ctx, instance, config, files.to_vec());
        test(&mut player, &ctx, &files);
        drop(player);
        fs::remove_dir_all(dir).unwrap();
    }

    fn finish_scan(p: &mut Player) {
        p.tracks = p
            .loading
            .take()
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
    }

    #[test]
    fn startup_opens_only_selected_files_before_scan_and_keeps_roots() {
        with_player(|p, ctx, files| {
            assert!(p.poll_open(ctx));
            assert_eq!(p.queue, files);
            finish_scan(p);
            assert_eq!(p.tracks.len(), 2);
            assert!(!p.poll_open(ctx));
            p.move_cursor(true);
            assert_eq!(p.queue[p.cursor], files[2]);
            p.move_cursor(false);
            p.move_cursor(false);
            assert_eq!(p.queue[p.cursor], files[1]);
            p.now = Some(Track::read(files[1].clone()));
            p.toggle_shuffle();
            p.toggle_shuffle();
            assert_eq!(p.queue, files);
            assert_eq!(p.cursor, 1);
            p.prefs.volume = 0.3;
            p.save();
            let saved = Settings::load(&p.config);
            assert_eq!(saved.volume, 0.3);
            assert_eq!(saved.roots, [files[1].parent().unwrap()]);
        });
    }

    #[test]
    fn forwarded_selection_replaces_playlist_without_changing_filters() {
        with_player(|p, ctx, files| {
            finish_scan(p);
            assert!(p.poll_open(ctx));
            p.active_list = Some("Old playlist".into());
            p.query = "filter".into();
            p.prefs.shuffle = true;
            let request = [
                files[2].clone(),
                files[0].clone(),
                files[2].clone(),
                p.config.clone(),
            ];
            assert!(
                instance::Instance::claim(p.config.parent().unwrap(), &request)
                    .unwrap()
                    .is_none()
            );
            std::thread::sleep(Duration::from_millis(275));
            assert!(p.poll_open(ctx));
            assert!(p.active_list.is_none());
            assert_eq!(p.query, "filter");
            assert!(p.loading.is_none());
            p.toggle_shuffle();
            assert_eq!(p.queue, request[..2]);
            assert_eq!(p.cursor, 0);
            p.save();
            assert_eq!(
                Settings::load(&p.config).roots,
                [files[1].parent().unwrap()]
            );
        });
    }

    #[test]
    fn removing_a_saved_source_preserves_files_and_playlists() {
        with_player(|p, _, files| {
            finish_scan(p);
            p.rescan(vec![files[0].clone()]);
            finish_scan(p);
            assert_eq!(p.tracks.len(), 3);
            p.prefs.lists.insert("Keep".into(), vec![files[0].clone()]);
            p.remove_source(1);
            finish_scan(p);
            p.save();
            assert_eq!(p.tracks.len(), 2);
            assert!(files[0].exists());
            let saved = Settings::load(&p.config);
            assert_eq!(saved.lists["Keep"], files[..1]);
            assert_eq!(saved.roots.len(), 1);
        });
    }
}
