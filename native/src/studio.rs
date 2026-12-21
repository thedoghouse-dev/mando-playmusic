use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    io::{Cursor, Read},
    sync::Arc,
    time::Instant,
};
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub native_only: bool,
    pub recover: bool,
    pub files: Vec<PathBuf>,
    pub excluded: HashSet<String>,
    pub selected: String,
    pub favorites: HashSet<String>,
    pub auto: bool,
    pub seconds: f64,
    pub blend: f64,
    pub sensitivity: f32,
    pub pop: bool,
    pub fullscreen: bool,
    pub pos: Option<[f32; 2]>,
    pub size: [f32; 2],
    pub beat: bool,
    pub palette: [[u8; 3]; 2],
}
impl Default for Options {
    fn default() -> Self {
        Self {
            native_only: false,
            recover: true,
            files: vec![],
            excluded: HashSet::new(),
            selected: "Tidal".into(),
            favorites: HashSet::new(),
            auto: false,
            seconds: 30.,
            blend: 2.,
            sensitivity: 1.,
            pop: false,
            fullscreen: false,
            pos: None,
            size: [960., 540.],
            beat: false,
            palette: [[50, 225, 210], [190, 225, 130]],
        }
    }
}
struct Preset {
    source: Arc<str>,
    textures: milk::Textures,
    name: String,
    data: Arc<[u8]>,
    pack: String,
}
enum WindowEvent {
    Close,
    Full(bool),
    Next(bool),
    Bounds(Option<[f32; 2]>, [f32; 2]),
    Resize(Vec2),
}
pub struct Studio {
    events: (std::sync::mpsc::Sender<WindowEvent>, Receiver<WindowEvent>),
    entries: Vec<Preset>,
    pub open: bool,
    filter: String,
    stars: bool,
    pack: String,
    fallback: Option<Arc<str>>,
    catalog_end: usize,
    worker: Option<milk::Worker>,
    pub texture: Option<TextureHandle>,
    last: Instant,
    sent: Instant,
    detector: signal::Detector,
    pub message: String,
    shader_notice: String,
    pub pop_size: Vec2,
    mouse: Instant,
    importing: Option<Receiver<Result<(PathBuf, Vec<Preset>), String>>>,
}
const MAX: usize = 2 << 20;
fn read_pack(bytes: &[u8], pack: &str) -> Result<Vec<Preset>, String> {
    let mut out = vec![];
    let mut total = 0;
    let mut textures = std::collections::BTreeMap::new();
    let mut pixels = 0u64;
    let mut add = |name: &str, data: Vec<u8>| -> Result<(), String> {
        if data.len() > MAX {
            return Err("Preset exceeds 2 MB".into());
        }
        total += data.len();
        if total > 256 << 20 || out.len() >= 30000 {
            return Err("Pack exceeds import limits".into());
        }
        let decoded = converted::decode_file(&data);
        for (name, data, json) in converted::presets(name, &decoded) {
            if data.len() > MAX
                || !String::from_utf8_lossy(&data[..data.len().min(4096)])
                    .to_ascii_lowercase()
                    .contains("[preset")
            {
                continue;
            }
            if out.len() >= 30000 {
                return Err("Too many presets".into());
            }
            let source = json.unwrap_or_else(|| {
                String::from_utf8(data.clone())
                    .unwrap_or_else(|_| data.iter().map(|&b| b as char).collect())
            });
            out.push(Preset {
                source: source.into(),
                textures: Default::default(),
                name: name.trim_end_matches(".milk").to_owned(),
                data: converted::infer_versions(data).into(),
                pack: pack.into(),
            });
        }
        Ok(())
    };
    if pack.to_lowercase().ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        if zip.len() > 50000 {
            return Err("Too many archive entries".into());
        }
        for i in 0..zip.len() {
            let f = zip.by_index(i).map_err(|e| e.to_string())?;
            let name = f.name().to_string();
            let lower = name.to_lowercase();
            let path = std::path::Path::new(&lower);
            if matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("png" | "jpg" | "jpeg" | "webp" | "bmp" | "dds" | "tga")
            ) && textures.len() < 64
                && f.size() <= 4 << 20
            {
                let mut bytes = Vec::new();
                f.take((4 << 20) + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| e.to_string())?;
                if bytes.len() > 4 << 20 {
                    continue;
                }
                if let Some(format) = image::guess_format(&bytes)
                    .ok()
                    .or_else(|| image::ImageFormat::from_path(path).ok())
                {
                    let reader = image::ImageReader::with_format(Cursor::new(&bytes), format);
                    if let Ok((w, h)) = reader.into_dimensions() {
                        if w <= 4096 && h <= 4096 && pixels + w as u64 * h as u64 <= 16_000_000 {
                            if let Ok(img) = image::load_from_memory_with_format(&bytes, format) {
                                pixels += w as u64 * h as u64;
                                textures.insert(
                                    path.file_stem()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                        .into_owned(),
                                    lactea::Image {
                                        width: w,
                                        height: h,
                                        rgba8: img.to_rgba8().into_raw(),
                                    },
                                );
                            }
                        }
                    }
                }
                continue;
            }
            if !(lower.ends_with(".milk") || lower.ends_with(".json")) || f.size() > MAX as u64 {
                continue;
            }
            let mut data = vec![];
            f.take((MAX + 1) as u64)
                .read_to_end(&mut data)
                .map_err(|e| e.to_string())?;
            add(&name, data)?;
        }
    } else {
        add(pack, bytes.to_vec())?;
    }
    if out.is_empty() {
        return Err("No compatible .milk presets found".into());
    }
    let textures = milk::Textures(Arc::new(textures));
    for entry in &mut out {
        entry.textures = textures.clone();
    }
    Ok(out)
}
fn load(file: &std::path::Path) -> Result<Vec<Preset>, String> {
    let f = File::open(file).map_err(|e| e.to_string())?;
    let mut bytes = vec![];
    f.take((128 << 20) + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 128 << 20 {
        return Err("Pack exceeds 128 MB".into());
    }
    read_pack(
        &bytes,
        &file.file_name().unwrap_or_default().to_string_lossy(),
    )
}
impl Studio {
    #[cfg(feature = "smoke")]
    pub fn smoke_import(&self) -> usize {
        self.catalog_end + 3
    }
    pub fn new(prefs: &mut Settings) -> Self {
        let mut entries: Vec<_> = ["Aurora", "Pulse", "Orbit"]
            .into_iter()
            .map(|name| Preset {
                source: Arc::from(""),
                textures: Default::default(),
                name: name.into(),
                data: Arc::from([]),
                pack: "Mando".into(),
            })
            .collect();
        entries.extend(read_pack(include_bytes!("../assets/Tidal.milk"), "Tidal.milk").unwrap());
        entries.extend(
            read_pack(
                include_bytes!("../../examples/Mando-Starter-Pack.zip"),
                "Mando Originals.zip",
            )
            .unwrap(),
        );
        entries.extend(read_pack(include_bytes!("../assets/Classic.zip"), "Classic.zip").unwrap());
        let mut extras =
            zip::ZipArchive::new(Cursor::new(include_bytes!("../assets/Additional.zip"))).unwrap();
        for name in ["Extra", "Extra2", "MD1"] {
            let mut bytes = vec![];
            extras
                .by_name(&format!("{name}.json"))
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            for mut entry in read_pack(&bytes, &format!("{name}.json")).unwrap() {
                entry.pack = format!("{name}.zip");
                entries.push(entry);
            }
        }
        let catalog_end = entries.len();
        #[cfg(feature = "smoke")]
        if std::env::var_os("MANDO_TRACE").is_some() {
            entries.extend(load(std::path::Path::new("target/collection/sample.zip")).unwrap());
        }
        let mut message = String::new();
        for file in &prefs.studio.files {
            if entries
                .iter()
                .any(|e| e.pack == file.file_name().unwrap_or_default().to_string_lossy())
            {
                continue;
            }
            match load(file) {
                Ok(list) => entries.extend(list),
                Err(e) => message = format!("{}: {e}", file.display()),
            }
        }
        prefs.visual = entries
            .iter()
            .position(|e| e.name == prefs.studio.selected)
            .unwrap_or(0);
        Self {
            events: std::sync::mpsc::channel(),
            entries,
            open: false,
            filter: String::new(),
            stars: false,
            pack: String::new(),
            fallback: None,
            catalog_end,
            worker: None,
            texture: None,
            last: Instant::now(),
            sent: Instant::now(),
            detector: Default::default(),
            message,
            shader_notice: String::new(),
            pop_size: vec2(960., 540.),
            mouse: Instant::now(),
            importing: None,
        }
    }
}
impl Player {
    pub fn select_visual(&mut self, index: usize) {
        self.studio.shader_notice.clear();
        self.prefs.visual = index;
        self.prefs.studio.selected = self.studio.entries[index].name.clone();
        self.studio.last = Instant::now();
        self.dirty = true;
        if index < 3 {
            self.studio.worker = None;
            self.studio.texture = None;
        }
    }
    pub fn step_visual(&mut self, back: bool) {
        let n = self.studio.entries.len();
        self.select_visual((self.prefs.visual + if back { n - 1 } else { 1 }) % n);
    }
    pub fn tick_visual(&mut self, ctx: &Context) {
        if let Some(rx) = &self.studio.importing {
            ctx.request_repaint_after(Duration::from_millis(100));
            if let Ok(result) = rx.try_recv() {
                self.studio.importing = None;
                match result {
                    Ok((path, entries)) => {
                        let first = self.studio.entries.len();
                        self.studio.message = format!("Added {} presets", entries.len());
                        self.studio.entries.extend(entries);
                        self.prefs.studio.files.push(path);
                        self.select_visual(first);
                    }
                    Err(e) => self.studio.message = e,
                }
            }
        }
        let rate = self.device.as_ref().map_or(44100, |dev| dev.3);
        let playing = self.playing();
        let controls = self.controls.clone();
        let snapshot = || {
            let audio = controls.lock().unwrap();
            signal::window(if playing { &audio.pcm } else { &[] }, audio.rate, rate)
        };
        let mut latest = None;
        let now = self.studio.last.elapsed().as_secs_f64();
        if self.prefs.studio.auto && playing {
            let onset = self.prefs.studio.beat
                && self.studio.detector.update(
                    latest.get_or_insert_with(snapshot),
                    rate,
                    self.prefs.studio.sensitivity,
                    Instant::now(),
                );
            if now >= self.prefs.studio.seconds
                && (!self.prefs.studio.beat || onset || now >= self.prefs.studio.seconds + 3.)
            {
                let n = self.studio.entries.len();
                if let Some(index) = (1..=n).map(|i| (i + self.prefs.visual) % n).find(|i| {
                    !self
                        .prefs
                        .studio
                        .excluded
                        .contains(&self.studio.entries[*i].pack)
                }) {
                    self.select_visual(index);
                }
            }
        }
        if self.prefs.visual < 3 {
            return;
        }

        let current = &self.studio.entries[self.prefs.visual];
        let fallback = self
            .studio
            .fallback
            .as_ref()
            .is_some_and(|source| Arc::ptr_eq(source, &current.source));
        let web = !self.prefs.studio.native_only && !fallback;
        let interval = if web { 16 } else { 30 };
        ctx.request_repaint_after(Duration::from_millis(interval));
        if self
            .studio
            .worker
            .as_ref()
            .is_some_and(|w| w.web != web || w.rate != rate)
        {
            self.studio.worker = None;
        }
        let worker = self.studio.worker.get_or_insert_with(|| {
            milk::Worker::with_mode(ctx.clone(), web, rate, self.prefs.studio.recover)
        });
        let result = worker.rx.try_recv();
        if result.is_ok()
            && worker
                .pending
                .take()
                .is_some_and(|p| !Arc::ptr_eq(&p, &current.source))
        {
            if matches!(result, Ok(Err(_))) {
                self.studio.worker = None;
            }
            return;
        }
        match result {
            Ok(Ok(frame)) => {
                if let Some(report) = frame
                    .report
                    .filter(|r| r.name == self.prefs.studio.selected)
                {
                    let mut messages = Vec::new();
                    for fallback in &report.shader_fallbacks {
                        messages.push(format!(
                            "{:?} shader replaced with {}. {}",
                            fallback.pass,
                            fallback.fallback,
                            fallback.reason.lines().next().unwrap_or("")
                        ));
                    }
                    if !report.unresolved_textures.is_empty() {
                        messages.push(format!(
                            "Missing textures: {}",
                            report.unresolved_textures.join(", ")
                        ));
                    }
                    self.studio.shader_notice = messages.join("\n");
                }
                let image = frame.image;
                match &mut self.studio.texture {
                    Some(t) => t.set(image, TextureOptions::LINEAR),
                    None => {
                        self.studio.texture =
                            Some(ctx.load_texture("MilkDrop", image, TextureOptions::LINEAR))
                    }
                }
            }
            Ok(Err(e)) if web => {
                self.studio.fallback = Some(current.source.clone());
                self.studio.worker = None;
                self.studio.message = format!("Using native rendering for {}. {e}", current.name);
                return;
            }
            Ok(Err(e)) => {
                self.studio.message = e;
                self.prefs.studio.auto = false;
                self.studio.open = true;
                self.select_visual(0);
                return;
            }
            _ => (),
        }
        if worker.pending.is_some() || self.studio.sent.elapsed() < Duration::from_millis(interval)
        {
            return;
        }
        let e = &self.studio.entries[self.prefs.visual];
        let size = if self.prefs.studio.pop {
            self.studio.pop_size
        } else {
            ctx.screen_rect().size()
        };
        let width = ((size.x * ctx.pixels_per_point() / 64.).round() as u32).clamp(6, 20) * 64;
        let height = (width as f32 * size.y / size.x.max(1.))
            .round()
            .clamp(144., 1080.) as u32;
        #[cfg(feature = "smoke")]
        let (width, height) = if std::env::var_os("MANDO_TRACE").is_some() {
            (320, 180)
        } else {
            (width, height)
        };
        let wave = if web {
            latest.unwrap_or_else(snapshot)
        } else if playing {
            let mut audio = self.controls.lock().unwrap();
            let rate = audio.rate.max(1) as f32 / 44100.;
            let frames = audio.pcm.len() / 2;
            let len = (frames as f32 / rate).min(8192.) as usize;
            let mut samples = Vec::with_capacity(2 * len);
            for i in 0..len {
                let pos = i as f32 * rate;
                let a = (pos as usize).min(frames - 1);
                let b = (a + 1).min(frames - 1);
                for ch in 0..2 {
                    let x = audio.pcm[2 * a + ch];
                    samples.push(x + (audio.pcm[2 * b + ch] - x) * pos.fract());
                }
            }
            audio.pcm.clear();
            samples
        } else {
            vec![0.; 1024]
        };
        if worker
            .tx
            .try_send(milk::Request {
                trusted: self.prefs.visual < self.studio.catalog_end,
                source: e.source.clone(),
                textures: e.textures.clone(),
                preset: e.data.clone(),
                name: e.name.clone(),
                wave,
                blend: self.prefs.studio.blend,
                sensitivity: self.prefs.studio.sensitivity,
                size: [width, height],
            })
            .is_ok()
        {
            worker.pending = Some(e.source.clone());
            self.studio.sent = Instant::now();
        }
    }
    pub fn show_studio(&mut self, ctx: &Context) {
        if !self.studio.open {
            return;
        }
        let mut open = true;
        let mut select = None;
        Window::new("Visualization Studio")
            .open(&mut open)
            .default_width(500.)
            .show(ctx, |ui| {
                let opts = &mut self.prefs.studio;
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            self.studio.importing.is_none(),
                            Button::new("Import preset or ZIP"),
                        )
                        .clicked()
                    {
                        if let Some(file) = rfd::FileDialog::new()
                            .add_filter("MilkDrop", &["milk", "zip", "json"])
                            .pick_file()
                        {
                            let file_name = file.file_name().unwrap_or_default().to_string_lossy();
                            if self
                                .studio
                                .entries
                                .iter()
                                .any(|p| p.pack.eq_ignore_ascii_case(&file_name))
                            {
                                self.studio.message = "Pack name already in use".into();
                            } else {
                                let target = self
                                    .config
                                    .with_file_name("packs")
                                    .join(file.file_name().unwrap_or_default());
                                let (tx, rx) = std::sync::mpsc::channel();
                                self.studio.importing = Some(rx);
                                self.studio.message = "Reading presets...".into();
                                std::thread::spawn(move || {
                                    let result = load(&file).and_then(|entries| {
                                        std::fs::create_dir_all(target.parent().unwrap())
                                            .map_err(|e| e.to_string())?;
                                        if target != file {
                                            std::fs::copy(&file, &target)
                                                .map_err(|e| e.to_string())?;
                                        }
                                        Ok((target, entries))
                                    });
                                    let _ = tx.send(result);
                                });
                            }
                        }
                    }
                    if ui.button("Restart renderer").clicked() {
                        self.studio.fallback = None;
                        self.studio.message.clear();
                        self.studio.worker = None;
                        self.studio.texture = None;
                    }
                    self.dirty |= ui.checkbox(&mut opts.pop, "Separate window").changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Renderer");
                    let old = opts.native_only;
                    ui.selectable_value(&mut opts.native_only, false, "Butterchurn (WebView2)");
                    ui.selectable_value(&mut opts.native_only, true, "Native (Lactea)");
                    if old != opts.native_only {
                        self.studio.worker = None;
                        self.studio.fallback = None;
                        self.studio.shader_notice.clear();
                        self.studio.message.clear();
                        self.dirty = true;
                    }
                });
                if !opts.native_only && ui.checkbox(&mut opts.recover,"Recover black MilkDrop frames").on_hover_text("After 0.75 seconds of solid black, show the imported preset before its final shader.").changed(){
                    self.studio.worker=None;
                    self.dirty=true;
                }
                ui.collapsing("Butterchurn and converter licenses", |ui| {
                    ScrollArea::vertical().max_height(160.).show(ui, |ui| {
                        ui.small(include_str!("../../node_modules/butterchurn/LICENSE"));
                        ui.small(include_str!(
                            "../../node_modules/milkdrop-preset-converter/LICENSE"
                        ));
                        ui.small(include_str!("../assets/acorn-LICENSE.txt"));
                    });
                });
                ui.collapsing("Packs in automatic rotation", |ui| {
                    for pack in self
                        .studio
                        .entries
                        .iter()
                        .map(|e| &e.pack)
                        .collect::<std::collections::BTreeSet<_>>()
                    {
                        let mut enabled = !opts.excluded.contains(pack);
                        if ui.checkbox(&mut enabled, pack).changed() {
                            if enabled {
                                opts.excluded.remove(pack);
                            } else {
                                opts.excluded.insert(pack.clone());
                            }
                            self.dirty = true;
                        }
                    }
                });
                ui.collapsing("Classic preset credits", |ui| {
                    ui.small(include_str!("../assets/Presets-LICENSE.txt"));
                });
                if !self.studio.shader_notice.is_empty() {
                    ui.colored_label(Color32::LIGHT_YELLOW, &self.studio.shader_notice);
                }
                if !self.studio.message.is_empty() {
                    ui.label(&self.studio.message);
                }
                ui.horizontal(|ui| {
                    self.dirty |= ui.checkbox(&mut opts.auto, "Auto").changed();
                    self.dirty |= ui
                        .add(Slider::new(&mut opts.seconds, 5.0..=120.).suffix(" s"))
                        .changed();
                    self.dirty |= ui.checkbox(&mut opts.beat, "On beat").changed();
                });
                self.dirty |= ui
                    .add(Slider::new(&mut opts.blend, 0.0..=8.).text("MilkDrop blend (s)"))
                    .changed();
                self.dirty |= ui
                    .add(Slider::new(&mut opts.sensitivity, 0.1..=3.).text("Sensitivity"))
                    .changed();
                ui.horizontal(|ui| {
                    ui.label("Mando colors");
                    for c in &mut opts.palette {
                        self.dirty |= ui.color_edit_button_srgb(c).changed();
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.studio.filter)
                            .hint_text("Search presets")
                            .desired_width(155.),
                    );
                    ui.checkbox(&mut self.studio.stars, "Favorites");
                    ComboBox::from_id_salt("packs")
                        .selected_text(if self.studio.pack.is_empty() {
                            "All packs"
                        } else {
                            &self.studio.pack
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.studio.pack, String::new(), "All packs");
                            for pack in self
                                .studio
                                .entries
                                .iter()
                                .map(|p| &p.pack)
                                .collect::<std::collections::BTreeSet<_>>()
                            {
                                ui.selectable_value(&mut self.studio.pack, pack.clone(), pack);
                            }
                        });
                });
                let q = self.studio.filter.to_lowercase();
                let list: Vec<_> = self
                    .studio
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| {
                        (self.studio.pack.is_empty() || self.studio.pack == e.pack)
                            && (!self.studio.stars || opts.favorites.contains(&e.name))
                            && e.name.to_lowercase().contains(&q)
                    })
                    .collect();
                ScrollArea::vertical().max_height(235.).show_rows(
                    ui,
                    28.,
                    list.len(),
                    |ui, rows| {
                        for r in rows {
                            let (i, e) = list[r];
                            ui.push_id(i, |ui| {
                                ui.horizontal(|ui| {
                                    if ui
                                        .selectable_label(opts.favorites.contains(&e.name), "♥")
                                        .clicked()
                                    {
                                        if !opts.favorites.remove(&e.name) {
                                            opts.favorites.insert(e.name.clone());
                                        }
                                        self.dirty = true;
                                    }
                                    if ui
                                        .selectable_label(i == self.prefs.visual, &e.name)
                                        .clicked()
                                    {
                                        select = Some(i);
                                    }
                                    ui.small(if i < 3 { "Mando" } else { "MilkDrop" });
                                })
                            });
                        }
                    },
                );
                opts.files.retain(|file| {
                    let mut keep = true;
                    ui.horizontal(|ui| {
                        ui.label(file.file_name().unwrap_or_default().to_string_lossy());
                        if ui.button("Remove").clicked() {
                            let mut index = 0;
                            let end = self.studio.catalog_end;
                            self.studio.entries.retain(|e| {
                                index += 1;
                                if index <= end {
                                    return true;
                                }
                                e.pack != file.file_name().unwrap_or_default().to_string_lossy()
                            });
                            keep = false;
                            select = Some(0);
                        }
                    });
                    keep
                });
            });
        self.studio.open = open;
        if let Some(i) = select {
            self.select_visual(i);
        }
    }

    pub fn popout(&mut self, ctx: &Context) {
        while let Ok(event) = self.studio.events.1.try_recv() {
            match event {
                WindowEvent::Close => self.prefs.studio.pop = false,
                WindowEvent::Next(back) => self.step_visual(back),
                WindowEvent::Full(full) => self.prefs.studio.fullscreen = full,
                WindowEvent::Bounds(pos, size) => {
                    self.prefs.studio.pos = pos;
                    self.prefs.studio.size = size;
                }
                WindowEvent::Resize(size) => {
                    self.studio.pop_size = size;
                    continue;
                }
            }
            self.dirty = true;
        }
        if !self.prefs.studio.pop {
            return;
        }
        let id = ViewportId::from_hash_of("visual-output");
        let opts = &self.prefs.studio;
        let mut builder = ViewportBuilder::default()
            .with_title("Mando Visualizer")
            .with_inner_size(opts.size)
            .with_min_inner_size([480., 270.])
            .with_fullscreen(opts.fullscreen);
        if let Some(pos) = opts.pos {
            builder = builder.with_position(pos);
        }

        let frame = self.snapshot();
        let full = opts.fullscreen;
        let stored_pos = opts.pos;
        let stored_size = opts.size;
        let mouse = self.studio.mouse;
        let pop_size = self.studio.pop_size;
        let tx = self.studio.events.0.clone();
        ctx.show_viewport_deferred(id, builder, move |child, _| {
            let send = |event| {
                let _ = tx.send(event);
                child.request_repaint_after_for(Duration::from_millis(2), ViewportId::ROOT);
            };
            if child.input(|i| i.viewport().close_requested()) {
                send(WindowEvent::Close);
                return;
            }
            #[cfg(feature = "smoke")]
            if child.input(|i| i.time) > 1.5 {
                if child.input(|i| i.time) > 8. {
                    std::process::exit(13);
                }
                let key = Id::new("capture-once");
                if !child.data(|d| d.get_temp::<bool>(key).unwrap_or(false)) {
                    child.data_mut(|d| d.insert_temp(key, true));
                    child.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
                }
                for event in child.input(|i| i.events.clone()) {
                    if let Event::Screenshot { image, .. } = event {
                        assert!(child.input(|i| i.viewport().fullscreen.unwrap_or(false)));
                        assert!(image.pixels.iter().any(|p| p.b() > 128 && p.g() > 128));
                        let bytes: Vec<_> =
                            image.pixels.iter().flat_map(|p| p.to_array()).collect();
                        image::save_buffer(
                            "target/display.png",
                            &bytes,
                            image.width() as u32,
                            image.height() as u32,
                            image::ColorType::Rgba8,
                        )
                        .unwrap();
                    }
                }
            }

            if child.input(|i| i.pointer.delta() != Vec2::ZERO) {
                child.data_mut(|d| d.insert_temp(Id::new("last-move"), Instant::now()));
            }
            if !full && !child.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
                let (outer, inner) =
                    child.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
                if let (Some(a), Some(b)) = (outer, inner) {
                    let pos = Some([a.min.x, a.min.y]);
                    let size = [b.width(), b.height()];
                    if b.width() >= 480.
                        && b.height() >= 270.
                        && (stored_pos != pos || stored_size != size)
                    {
                        send(WindowEvent::Bounds(pos, size));
                    }
                }
            }
            if child.input(|i| i.key_pressed(Key::N) || i.key_pressed(Key::ArrowRight)) {
                send(WindowEvent::Next(false));
            }
            if child.input(|i| i.key_pressed(Key::P) || i.key_pressed(Key::ArrowLeft)) {
                send(WindowEvent::Next(true));
            }
            let mut toggle = child.input(|i| {
                i.key_pressed(Key::F11)
                    || i.key_pressed(Key::F)
                    || i.pointer.button_double_clicked(PointerButton::Primary)
                    || full && i.key_pressed(Key::Escape)
            });
            CentralPanel::default()
                .frame(Frame::NONE)
                .show(child, |ui| {
                    if pop_size != ui.available_size() {
                        send(WindowEvent::Resize(ui.available_size()));
                    }
                    frame.draw(ui, true);
                });
            if !full
                || child
                    .data(|d| d.get_temp::<Instant>(Id::new("last-move")).unwrap_or(mouse))
                    .elapsed()
                    .as_secs_f32()
                    < 2.5
            {
                Area::new(Id::new("display-controls"))
                    .fixed_pos(pos2(14., 14.))
                    .show(child, |ui| {
                        Frame::popup(ui.style()).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("Prev").clicked() {
                                    send(WindowEvent::Next(true));
                                }
                                if ui.button("Next").clicked() {
                                    send(WindowEvent::Next(false));
                                }
                                if ui.button("Music controls").clicked() {
                                    child.send_viewport_cmd_to(
                                        ViewportId::ROOT,
                                        ViewportCommand::Minimized(false),
                                    );
                                    child.send_viewport_cmd_to(
                                        ViewportId::ROOT,
                                        ViewportCommand::Focus,
                                    );
                                }
                                toggle |= ui
                                    .button(if full {
                                        "Exit fullscreen"
                                    } else {
                                        "Fullscreen"
                                    })
                                    .clicked();
                            })
                        });
                    });
            }
            #[cfg(feature = "smoke")]
            if child.input(|i| i.time) > 0.5 && child.input(|i| i.time) < 1.4 && !full {
                toggle = true;
            }
            #[cfg(feature = "smoke")]
            if child.input(|i| i.time) > 2.0 && full {
                toggle = true;
            }
            if toggle {
                send(WindowEvent::Full(!full));
            }
            child.request_repaint_after(Duration::from_millis(35));
            child.request_repaint_after_for(Duration::from_millis(30), ViewportId::ROOT);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires GPU"]
    fn sparse_shader() {
        let source="PSVERSION=2\rPSVERSION_COMP=0\r[preset00]\rWarp_3 = `ret = tex2D(sampler_main,uv).xyz; }\rwarp_0=`shader_body {";
        let bytes: Vec<_> = std::iter::once(0xfeff)
            .chain(source.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        let presets = read_pack(&bytes, "legacy.MILK").unwrap();
        assert_eq!(render_pack(presets), (1, 1, 0));
    }
    #[test]
    #[ignore = "requires GPU"]
    fn render_classics() {
        let presets = read_pack(include_bytes!("../assets/Classic.zip"), "Classic.zip").unwrap();
        assert_eq!(render_pack(presets), (100, 169, 0));
    }
    #[test]
    #[ignore = "requires GPU and test packs from node test-packs.mjs"]
    fn external_packs() {
        for (name, count, passes) in [("Extra", 146, 239), ("Extra2", 122, 172), ("MD1", 87, 0)] {
            let file = format!("target/{name}.json");
            let presets = read_pack(&std::fs::read(&file).unwrap(), &file).unwrap();
            assert_eq!(presets.len(), count);
            let stats = render_pack(presets);
            println!("{name}: {stats:?}");
            assert_eq!(stats, (count, passes, 0));
        }
    }
    #[test]
    #[ignore = "requires GPU and reference.mjs output"]
    fn reference_frames() {
        for id in ["gradient", "conditional", "arithmetic"] {
            let file = format!("target/{id}.json");
            let p = read_pack(&std::fs::read(&file).unwrap(), &file)
                .unwrap()
                .pop()
                .unwrap();
            let worker = milk::Worker::start(Context::default());
            let expected = std::fs::read(format!("target/{id}.rgba")).unwrap();
            let mut error = 0u64;
            for _ in 0..3 {
                worker
                    .tx
                    .send(milk::Request {
                        trusted: true,
                        source: p.source.clone(),
                        textures: p.textures.clone(),
                        preset: p.data.clone(),
                        name: id.into(),
                        wave: (0..1024)
                            .flat_map(|i| [(40. * (i as f32 * 0.1).sin()).round() / 128.; 2])
                            .collect(),
                        blend: 0.,
                        sensitivity: 1.,
                        size: [320, 180],
                    })
                    .unwrap();
                let frame = worker
                    .rx
                    .recv_timeout(Duration::from_secs(20))
                    .unwrap()
                    .unwrap();
                assert_eq!(frame.image.pixels.len() * 4, expected.len());
                error = frame
                    .image
                    .pixels
                    .iter()
                    .zip(expected.chunks_exact(4))
                    .map(|(a, b)| {
                        a.to_array()[..3]
                            .iter()
                            .zip(b)
                            .map(|(x, y)| x.abs_diff(*y) as u64)
                            .sum::<u64>()
                    })
                    .sum();
            }
            let mae = error as f32 / (320. * 180. * 3.);
            println!("{id} mean RGB error {mae}");
            assert!(mae < 2.0);
        }
    }
    #[test]
    #[ignore = "requires reference frames from reference.mjs"]
    fn third_party_frames() {
        compare_catalog(false)
    }
    #[test]
    #[ignore = "requires WebView2 and reference frames"]
    fn webview_frames() {
        compare_catalog(true)
    }
    #[test]
    #[ignore = "requires WebView2 and fetch-test-presets.mjs inputs"]
    fn imported_webview() {
        let mut renderer = crate::bridge::Bridge::start().unwrap();
        for (index, ext) in (0..5).flat_map(|i| [(i, "milk"), (i, "json")]) {
            let path = format!("target/imports/{index}.{ext}");
            let preset = load(std::path::Path::new(&path)).unwrap().pop().unwrap();
            let request = milk::Request {
                trusted: false,
                source: preset.source,
                textures: preset.textures,
                preset: preset.data,
                name: preset.name,
                wave: (0..1024)
                    .flat_map(|i| [(40. * (i as f32 * 0.1).sin()).round() / 128.; 2])
                    .collect(),
                blend: 0.,
                sensitivity: 1.,
                size: [320, 180],
            };
            for frame in 1..=6 {
                let result = renderer
                    .draw(&request)
                    .unwrap_or_else(|e| panic!("{path}: {e}"));
                if frame == 6 {
                    let pixels: Vec<_> = result
                        .image
                        .pixels
                        .iter()
                        .flat_map(|p| p.to_array())
                        .collect();
                    println!(
                        "{} {}",
                        path,
                        pixels
                            .chunks_exact(4)
                            .filter(|p| p[0..3] != [0, 0, 0])
                            .count()
                    );
                    let reference =
                        std::fs::read(format!("target/imports/{index}.{ext}.ref")).unwrap();
                    assert!(pixels == reference, "Frame differs for {path}");
                    std::fs::write(format!("target/imports/{index}.{ext}.rgba"), pixels).unwrap();
                }
            }
        }
    }
    #[test]
    #[ignore = "requires WebView2"]
    fn imported_texture_and_equations() {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        let json = serde_json::json!({"baseVals":{"warp":0},"frame_eqs_str":"a.q1=Math.sin(a.time);","comp":"uniform sampler2D sampler_tile;\nshader_body { ret = texture(sampler_tile,uv).rgb; }"});
        zip.start_file("pack/test.json", opts).unwrap();
        zip.write_all(&serde_json::to_vec(&json).unwrap()).unwrap();
        let mut tex = Cursor::new(vec![]);
        image::RgbImage::from_pixel(16, 16, image::Rgb([200, 40, 85]))
            .write_to(&mut tex, image::ImageFormat::Png)
            .unwrap();
        zip.start_file("textures/Tile.png", opts).unwrap();
        zip.write_all(tex.get_ref()).unwrap();
        let preset = read_pack(zip.finish().unwrap().get_ref(), "import.zip")
            .unwrap()
            .pop()
            .unwrap();
        let mut req = milk::Request {
            trusted: false,
            source: preset.source,
            textures: preset.textures,
            preset: preset.data,
            name: preset.name,
            wave: vec![0.; 2048],
            blend: 0.,
            sensitivity: 1.,
            size: [320, 180],
        };
        let mut renderer = crate::bridge::Bridge::start().unwrap();
        renderer.rate = Some(48000);
        let frame = renderer.draw(&req).unwrap();
        assert_eq!(frame.image.pixels[2000].to_array(), [200, 40, 85, 255]);
        let original = req.source.clone();
        let textures = std::mem::take(&mut req.textures);
        req.source =
            serde_json::json!({"baseVals":{},"comp":"shader_body { ret = vec3(0.,1.,0.); }"})
                .to_string()
                .into();
        req.blend = 0.05;
        for _ in 0..12 {
            renderer.draw(&req).unwrap();
        }
        assert_eq!(
            renderer.draw(&req).unwrap().image.pixels[2000].to_array(),
            [0, 255, 0, 255]
        );
        req.source = original;
        req.textures = textures;
        req.blend = 0.;
        assert_eq!(
            renderer.draw(&req).unwrap().image.pixels[2000].to_array(),
            [200, 40, 85, 255]
        );
        for code in [
            "while(true){}",
            "for(var mdparser_idx1=0;mdparser_idx1<10;mdparser_idx1--){a.q1=0;}",
            "for(var mdparser_idx1=0;mdparser_idx1<10;mdparser_idx1++){window.alert(42);}",
        ] {
            req.source = serde_json::json!({"baseVals":{},"frame_eqs_str":code})
                .to_string()
                .into();
            assert!(renderer.draw(&req).is_err());
        }
        req.source = serde_json::json!({"baseVals":{},"frame_eqs_str":"window.alert(42);"})
            .to_string()
            .into();
        assert!(renderer
            .draw(&req)
            .err()
            .unwrap()
            .to_string()
            .contains("Unsupported equation"));
    }
    fn compare_catalog(webview: bool) {
        use std::io::{Read, Write};
        let mut csv = std::fs::File::create(if webview {
            "target/webview.csv"
        } else {
            "target/parity.csv"
        })
        .unwrap();
        writeln!(
            csv,
            "pack,preset,mean_absolute_rgb_error,identical_pixels,total_pixels"
        )
        .unwrap();
        let mut exact = 0;
        let mut count = 0;
        let mut sum = 0.;
        let mut bridge = webview.then(|| crate::bridge::Bridge::start().unwrap());
        let mut gpu = milk::Gpu::new([320, 180]).unwrap();
        let catalog = Studio::new(&mut Settings::default());
        for pack in ["Classic", "Extra", "Extra2", "MD1"] {
            let mut presets: Vec<_> = catalog
                .entries
                .iter()
                .filter(|p| p.pack == format!("{pack}.zip"))
                .collect();
            presets.sort_by(|a, b| a.name.cmp(&b.name));
            let names: Vec<String> = serde_json::from_slice(
                &std::fs::read(format!("target/edge/{pack}.names")).unwrap(),
            )
            .unwrap();
            let mut reference = std::fs::File::open(format!("target/edge/{pack}.rgba")).unwrap();
            assert_eq!(presets.len(), names.len());
            for (p, name) in presets.into_iter().zip(names) {
                assert_eq!(name.trim_end_matches(".milk"), p.name);
                let mut expected = vec![0; 320 * 180 * 4];
                reference.read_exact(&mut expected).unwrap();
                if !webview {
                    gpu.restart().unwrap();
                }
                for i in 0..6 {
                    let req = milk::Request {
                        trusted: true,
                        source: p.source.clone(),
                        textures: p.textures.clone(),
                        preset: p.data.clone(),
                        name: p.name.clone(),
                        wave: (0..1024)
                            .flat_map(|i| [(40. * (i as f32 * 0.1).sin()).round() / 128.; 2])
                            .collect(),
                        blend: 0.,
                        sensitivity: 1.,
                        size: [320, 180],
                    };
                    let frame = if let Some(bridge) = &mut bridge {
                        bridge.draw(&req).unwrap()
                    } else {
                        gpu.draw(req).unwrap()
                    };
                    if i != 5 {
                        continue;
                    }
                    let mut different = 0;
                    let mut error = 0u64;
                    for (pixel, reference) in
                        frame.image.pixels.iter().zip(expected.chunks_exact(4))
                    {
                        let rgb = pixel.to_array();
                        if rgb[..3] != reference[..3] {
                            different += 1
                        }
                        for j in 0..3 {
                            error += rgb[j].abs_diff(reference[j]) as u64;
                        }
                    }
                    let mean = error as f64 / (320. * 180. * 3.);
                    writeln!(
                        csv,
                        "{pack},\"{}\",{mean:.5},{},57600",
                        name.replace('"', "\"\""),
                        57600 - different
                    )
                    .unwrap();
                    sum += mean;
                    count += 1;
                    if different == 0 {
                        exact += 1;
                    }
                }
            }
        }
        assert_eq!(count, 455);
        if webview {
            assert_eq!(
                exact, count,
                "WebView2 frame mismatch, see target/webview.csv"
            );
        }
        println!(
            "Pixel-identical frames: {exact}/{count}, average RGB error {}",
            sum / count as f64
        );
    }
    fn render_pack(presets: Vec<Preset>) -> (usize, usize, usize) {
        let mut fallback = 0;
        let worker = milk::Worker::start(Context::default());
        let mut count = 0;
        let mut shaders = 0;
        for p in presets {
            let req = milk::Request {
                trusted: true,
                source: p.source,
                textures: p.textures,
                preset: p.data,
                name: p.name.clone(),
                wave: (0..512).map(|i| (i as f32 * 0.1).sin() * 0.3).collect(),
                blend: 0.,
                sensitivity: 1.,
                size: [320, 180],
            };
            worker.tx.send(req).unwrap();
            match worker.rx.recv_timeout(Duration::from_secs(20)).unwrap() {
                Ok(frame) => {
                    let report = frame.report.expect("new preset was not loaded");
                    if !report.shader_fallbacks.is_empty() {
                        fallback += 1;
                        println!("{}: {:?}", report.name, report.shader_fallbacks);
                    }
                    shaders += [report.warp, report.comp]
                        .iter()
                        .filter(|s| matches!(s, lactea::ShaderOutcome::User))
                        .count();
                    count += 1;
                }
                Err(e) => println!("Failed {}: {e}", p.name),
            }
        }
        (count, shaders, fallback)
    }
    #[test]
    fn archived_textures() {
        use lactea::TextureProvider;
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("preset.milk", opts).unwrap();
        zip.write_all(b"[preset00]\nfDecay=0.98").unwrap();
        for ext in ["bmp", "tga"] {
            let mut bytes = Cursor::new(vec![]);
            image::RgbImage::from_pixel(2, 2, image::Rgb([20, 60, 90]))
                .write_to(&mut bytes, image::ImageFormat::from_extension(ext).unwrap())
                .unwrap();
            zip.start_file(format!("Textures/Tile{ext}.{ext}"), opts)
                .unwrap();
            zip.write_all(bytes.get_ref()).unwrap();
        }
        let buf = zip.finish().unwrap();
        let mut presets = read_pack(buf.get_ref(), "legacy.zip").unwrap();
        for key in ["TileBmp", "Textures/TILETGA.TGA"] {
            let texture = presets[0].textures.load(key).unwrap();
            assert_eq!(&texture.rgba8[..4], &[20, 60, 90, 255]);
        }
    }
    #[test]
    fn classic_catalog() {
        let presets = read_pack(include_bytes!("../assets/Classic.zip"), "Classic.zip").unwrap();
        assert_eq!(presets.len(), 100);
        assert!(read_pack(b"bad", "bad.milk").is_err());
    }
    #[test]
    #[ignore = "run collection.py first, then reference.mjs --collection"]
    fn collection_frames() {
        let extended = std::env::var_os("MANDO_EXTENDED").is_some();
        let frames = if extended { 120 } else { 30 };
        let dynamic = extended || std::env::var_os("MANDO_PULSED").is_some();
        let folder = std::path::Path::new("target/collection");
        let output = if extended {
            folder.join("extended")
        } else if dynamic {
            folder.join("pulse")
        } else {
            folder.to_path_buf()
        };
        std::fs::create_dir_all(&output).unwrap();
        let mut failures = Vec::new();

        let presets = load(&folder.join("sample.zip")).unwrap();
        assert_eq!(presets.len(), 160);
        let mut renderer = crate::bridge::Bridge::start().unwrap();
        for preset in presets {
            let i = preset.name[..3].parse::<usize>().unwrap();
            if extended && !matches!(i, 98 | 100) {
                continue;
            }
            let stem = output.join(i.to_string());
            for ext in ["rgba", "milk", "ref", "composite"] {
                let path = stem.with_extension(ext);
                if path.exists() {
                    std::fs::remove_file(path).unwrap();
                }
            }
            let mut request = milk::Request {
                trusted: false,
                source: preset.source,
                textures: preset.textures,
                preset: preset.data,
                name: preset.name,
                wave: (0..1024)
                    .flat_map(|i| [(40. * (i as f32 * 0.1).sin()).round() / 128.; 2])
                    .collect(),
                blend: 0.,
                sensitivity: 1.,
                size: [320, 180],
            };
            for frame in 1..=frames {
                if dynamic {
                    for (j, pair) in request.wave.chunks_exact_mut(2).enumerate() {
                        let t = ((frame - 1) * 1470 + j) as f64;
                        let x = (60. * (t * 0.013).sin()
                            + 40. * (t * 0.13).sin()
                            + 20. * (t * 1.3).sin())
                            * (1. - ((frame - 1) % 15) as f64 / 16.);
                        pair.fill(x.round() as f32 / 128.);
                    }
                }
                match renderer.draw(&request) {
                    Ok(result) if frame == frames || (extended && frame % 10 == 0) => {
                        let pixels: Vec<_> = result
                            .image
                            .pixels
                            .iter()
                            .flat_map(|p| p.to_array())
                            .collect();
                        let file = if extended {
                            output.join(format!("{i}-{frame}.rgba"))
                        } else {
                            stem.with_extension("rgba")
                        };
                        std::fs::write(file, pixels).unwrap();
                        std::fs::write(stem.with_extension("milk"), request.source.as_bytes())
                            .unwrap();
                    }
                    Ok(_) => (),
                    Err(e) => {
                        failures.push(format!("{i}: {e}"));
                        break;
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }
}
