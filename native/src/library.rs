use lofty::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
};
use walkdir::WalkDir;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub roots: Vec<PathBuf>,
    pub favorites: HashSet<PathBuf>,
    pub lists: BTreeMap<String, Vec<PathBuf>>,
    pub volume: f32,
    pub spatial: bool,
    pub enabled: bool,
    pub gains: [i8; 6],
    pub shuffle: bool,
    pub repeat: bool,
    pub visual: usize,
    pub sort: usize,
    pub studio: crate::studio::Options,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            roots: vec![],
            favorites: Default::default(),
            lists: Default::default(),
            volume: 0.75,
            spatial: true,
            enabled: false,
            gains: [0; 6],
            shuffle: false,
            repeat: false,
            visual: 0,
            sort: 0,
            studio: Default::default(),
        }
    }
}
impl Settings {
    pub fn load(file: &Path) -> Self {
        let mut s: Self = fs::read(file)
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        s.gains = s.gains.map(|v| v.clamp(-12, 12));
        s.volume = s.volume.clamp(0., 1.);
        if s.studio.selected == "Tidal" && (1..=2).contains(&s.visual) {
            s.studio.selected = ["Aurora", "Pulse", "Orbit"][s.visual].into();
        }
        s.studio.sensitivity = s.studio.sensitivity.clamp(0.1, 3.);
        s.studio.seconds = s.studio.seconds.clamp(5., 120.);
        s.studio.blend = s.studio.blend.clamp(0., 8.);
        s
    }
    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(p) = file.parent() {
            fs::create_dir_all(p)?;
        }
        let tmp = file.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, file)
    }
}
#[derive(Clone, Default)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub disc: u32,
    pub multidisc: bool,
    pub genre: String,
    pub seconds: f32,
    pub number: u32,
    pub search: String,
}
impl Track {
    pub fn group(&self) -> &str {
        if self.album_artist.is_empty() {
            &self.artist
        } else {
            &self.album_artist
        }
    }
    pub fn artwork(&self, config: &Path) -> Option<eframe::egui::ColorImage> {
        self.cover().or_else(|| {
            image::open(crate::art::path(config, self.group(), &self.album))
                .ok()
                .map(|i| crate::art::color(&i.to_rgba8()))
        })
    }
    pub fn read(path: PathBuf) -> Self {
        let mut t = Self {
            title: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            album: path
                .parent()
                .and_then(Path::file_name)
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            artist: "Unknown artist".into(),
            path,
            ..Default::default()
        };
        if let Some((a, b)) = t.title.split_once(" - ") {
            if let Ok(n) = a.parse() {
                t.number = n;
                t.title = b.to_string();
            } else {
                t.artist = a.into();
                t.title = b.into();
            }
        }
        let mut album_dir = t.path.parent();
        if let Some(n) = t
            .album
            .to_lowercase()
            .strip_prefix("disc")
            .and_then(|v| v.trim().parse::<u32>().ok())
        {
            t.disc = n;
            album_dir = album_dir.and_then(Path::parent);
            t.album = album_dir
                .and_then(Path::file_name)
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
        }
        if t.artist == "Unknown artist" {
            if let Some(a) = album_dir.and_then(Path::parent).and_then(Path::file_name) {
                t.artist = a.to_string_lossy().into_owned();
            }
        }
        if let Ok(file) = lofty::read_from_path(&t.path) {
            t.seconds = file.properties().duration().as_secs_f32();
            if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
                if let Some(v) = tag.title() {
                    t.title = v.into_owned();
                }
                if let Some(v) = tag.artist() {
                    t.artist = v.into_owned();
                }
                if let Some(v) = tag.album() {
                    t.album = v.into_owned();
                }
                t.number = tag.track().unwrap_or(t.number);
                t.disc = tag.disk().unwrap_or(t.disc);
                t.multidisc = tag.disk_total().unwrap_or_default() > 1;
                t.album_artist = tag
                    .get_string(&lofty::tag::ItemKey::AlbumArtist)
                    .unwrap_or("")
                    .into();
                t.genre = tag.genre().unwrap_or_default().into_owned();
            }
        }
        if t.seconds <= 0. && crate::stream::handles(&t.path) {
            if let Ok(source) = crate::stream::Stream::open(&t.path) {
                t.seconds = rodio::Source::total_duration(&source)
                    .unwrap_or_default()
                    .as_secs_f32();
            }
        }
        t.search = format!("{} {} {} {}", t.title, t.artist, t.album, t.genre).to_lowercase();
        t
    }
    pub fn cover(&self) -> Option<eframe::egui::ColorImage> {
        let img = lofty::read_from_path(&self.path)
            .ok()
            .and_then(|file| {
                let tag = file.primary_tag().or_else(|| file.first_tag())?;
                image::load_from_memory(tag.pictures().first()?.data()).ok()
            })
            .or_else(|| {
                [
                    "cover.jpg",
                    "folder.jpg",
                    "cover.png",
                    "front.jpg",
                    "front.png",
                    "folder.png",
                ]
                .iter()
                .find_map(|f| image::open(self.path.parent()?.join(f)).ok())
            })?;
        let img = img.thumbnail(256, 256).to_rgba8();
        Some(eframe::egui::ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            &img,
        ))
    }
}
pub fn scan(roots: Vec<PathBuf>) -> mpsc::Receiver<Vec<Track>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut paths = HashSet::new();
        let mut tracks = Vec::new();
        for root in roots {
            for entry in WalkDir::new(root)
                .into_iter()
                .flatten()
                .filter(|e| e.file_type().is_file())
            {
                let path = entry.into_path();
                if matches!(
                    path.extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase()
                        .as_str(),
                    "mp3"
                        | "wav"
                        | "ogg"
                        | "flac"
                        | "m4a"
                        | "aac"
                        | "mp4"
                        | "aif"
                        | "aiff"
                        | "oga"
                        | "opus"
                        | "webm"
                        | "mka"
                        | "caf"
                ) && paths.insert(path.clone())
                {
                    tracks.push(Track::read(path));
                }
            }
        }
        tracks.sort_by(|a, b| {
            (a.group(), &a.album, a.disc, a.number, &a.title).cmp(&(
                b.group(),
                &b.album,
                b.disc,
                b.number,
                &b.title,
            ))
        });
        let _ = tx.send(tracks);
    });
    rx
}
