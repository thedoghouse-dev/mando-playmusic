use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Instant,
};
type Result<T> = std::result::Result<T, String>;
type Album = (String, String);
struct Hit {
    id: String,
    artist: String,
    title: String,
    year: String,
}
struct Service {
    apple: bool,
    client: reqwest::blocking::Client,
}
fn valid_id(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
fn quote(s: &str) -> String {
    format!("{:?}", s.trim())
}
impl Service {
    fn new() -> Result<Self> {
        let client = reqwest::blocking::Client::builder()
            .user_agent(concat!(
                "MandoPlayMusic/",
                env!("CARGO_PKG_VERSION"),
                " (https://github.com/thedoghouse-dev/mando-playmusic)"
            ))
            .https_only(true)
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            client,
            apple: false,
        })
    }
    fn bytes(&self, url: &str, params: &[(&str, &str)], max: u64) -> Result<Vec<u8>> {
        let res = self
            .client
            .get(url)
            .query(params)
            .send()
            .map_err(|e| format!("Artwork connection failed: {}", e.without_url()))?;
        if res.status().as_u16() == 404 {
            return Err("No front cover available".into());
        }
        if !res.status().is_success() {
            return Err(format!("Artwork service returned {}", res.status()));
        }
        let mut data = vec![];
        res.take(max + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        if data.len() as u64 > max {
            return Err("Artwork response too large".into());
        }
        Ok(data)
    }
    fn search(&self, artist: &str, title: &str) -> Result<Vec<Hit>> {
        if title.trim().is_empty() || title.len() > 400 || artist.len() > 400 {
            return Err("Enter a short album title and optional artist.".into());
        }
        static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
        let mut time = LAST.lock().unwrap();
        if let Some(t) = *time {
            std::thread::sleep(
                Duration::from_millis(if self.apple { 3200 } else { 1150 })
                    .saturating_sub(t.elapsed()),
            );
        }
        *time = Some(Instant::now());
        drop(time);
        if self.apple {
            let term = format!("{artist} {title}");
            let bytes = self.bytes(
                "https://itunes.apple.com/search",
                &[("term", &term), ("entity", "album"), ("limit", "8")],
                2 << 20,
            )?;
            let json: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            return Ok(json["results"]
                .as_array()
                .ok_or("Invalid search response")?
                .iter()
                .filter_map(|r| {
                    let url = r["artworkUrl100"]
                        .as_str()?
                        .replace("100x100bb", "500x500bb");
                    Some(Hit {
                        id: url,
                        artist: r["artistName"].as_str()?.into(),
                        title: r["collectionName"].as_str()?.into(),
                        year: r["releaseDate"].as_str()?.chars().take(4).collect(),
                    })
                })
                .collect());
        }
        let mut query = format!("releasegroup:{}", quote(title));
        if !artist.trim().is_empty() {
            query += &format!(" AND artist:{}", quote(artist));
        }
        let data = self.bytes(
            "https://musicbrainz.org/ws/2/release-group/",
            &[("query", &query), ("fmt", "json"), ("limit", "8")],
            2 << 20,
        )?;
        let response: serde_json::Value =
            serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        Ok(response["release-groups"]
            .as_array()
            .ok_or("Invalid search response")?
            .iter()
            .filter_map(|v| {
                let id = v["id"].as_str()?;
                if !valid_id(id) {
                    return None;
                }
                Some(Hit {
                    id: id.into(),
                    title: v["title"].as_str()?.into(),
                    year: v["first-release-date"].as_str().unwrap_or("").into(),
                    artist: v["artist-credit"]
                        .as_array()?
                        .iter()
                        .filter_map(|a| a["name"].as_str().or_else(|| a["artist"]["name"].as_str()))
                        .collect::<Vec<_>>()
                        .join(", "),
                })
            })
            .collect())
    }
    fn preview(&self, id: &str) -> Result<image::RgbaImage> {
        let url = if valid_id(id) {
            format!("https://coverartarchive.org/release-group/{id}/front-500")
        } else {
            let parsed = reqwest::Url::parse(id).map_err(|_| "Invalid cover")?;
            if !self.apple
                || parsed.scheme() != "https"
                || !parsed
                    .host_str()
                    .is_some_and(|h| h.ends_with(".mzstatic.com"))
            {
                return Err("Invalid cover source".into());
            }
            id.to_string()
        };
        let bytes = self.bytes(&url, &[], 12 << 20)?;
        let mut reader = image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| e.to_string())?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(80 << 20);
        reader.limits(limits);
        Ok(reader
            .decode()
            .map_err(|e| e.to_string())?
            .thumbnail(500, 500)
            .to_rgba8())
    }
}
pub fn path(config: &std::path::Path, artist: &str, album: &str) -> PathBuf {
    let hash = Sha256::digest(format!("{artist}\0{album}"));
    config
        .with_file_name("covers")
        .join(format!("{hash:x}.png"))
}
fn save(file: &std::path::Path, img: &image::RgbaImage) -> Result<()> {
    fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = file.with_extension("part");
    img.save_with_format(&tmp, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    fs::rename(tmp, file).map_err(|e| e.to_string())
}
pub fn color(img: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img)
}
enum Update {
    Results(Vec<Hit>),
    Preview(image::RgbaImage),
    Progress(String),
    Done(String),
}
#[derive(Default)]
pub struct Art {
    apple: bool,
    open: bool,
    target: Album,
    artist: String,
    title: String,
    status: String,
    hits: Vec<Hit>,
    preview: Option<(image::RgbaImage, TextureHandle)>,
    job: Option<Receiver<Result<Update>>>,
    stop: Arc<AtomicBool>,
    bulk: bool,
}
impl Art {
    pub fn find(&mut self, a: &str, b: &str) {
        self.open = true;
        if self.job.is_some() {
            return;
        }
        *self = Self {
            open: true,
            target: (a.into(), b.into()),
            artist: a.into(),
            title: b.into(),
            ..Default::default()
        };
    }
    fn run(
        &mut self,
        work: impl FnOnce(Service, mpsc::Sender<Result<Update>>, Arc<AtomicBool>) -> Result<Update>
            + Send
            + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        self.stop = Arc::default();
        let apple = self.apple;
        let stop = self.stop.clone();
        self.status = "Contacting artwork service...".into();
        self.preview = None;
        std::thread::spawn(move || {
            let result = Service::new().and_then(|mut s| {
                s.apple = apple;
                work(s, tx.clone(), stop)
            });
            let _ = tx.send(result);
        });
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn missing(&mut self, config: PathBuf, tracks: Vec<Track>, apple: bool) {
        self.open = true;
        if self.job.is_some() {
            return;
        }
        *self = Self {
            open: true,
            bulk: true,
            apple,
            ..Default::default()
        };
        self.run(move |service, tx, stop| {
            let mut groups = std::collections::BTreeMap::new();
            for track in &tracks {
                groups
                    .entry((track.group(), &track.album))
                    .or_insert_with(Vec::new)
                    .push(track);
            }
            let total = groups.len();
            let mut saved = 0;
            let mut checked = 0;
            for ((a, b), songs) in groups {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                checked += 1;
                let _ = tx.send(Ok(Update::Progress(format!(
                    "{checked} / {total}   {a} - {b}   ({saved} saved)"
                ))));
                let file = path(&config, a, b);
                if file.exists() || b.is_empty() || songs.iter().any(|t| t.cover().is_some()) {
                    continue;
                }
                let hits: Vec<_> = service
                    .search(a, b)?
                    .into_iter()
                    .filter(|h| {
                        h.artist.trim().to_lowercase() == a.trim().to_lowercase()
                            && h.title.trim().to_lowercase() == b.trim().to_lowercase()
                    })
                    .collect();
                if let [hit] = &hits[..] {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    match service.preview(&hit.id) {
                        Ok(img) => {
                            save(&file, &img)?;
                            saved += 1;
                        }
                        Err(e) if e == "No front cover available" => (),
                        Err(e) => return Err(e),
                    }
                }
            }
            Ok(Update::Done(format!(
                "Checked {checked} of {total} albums. Saved {saved} covers."
            )))
        });
    }
    pub fn draw(&mut self, ctx: &Context, config: &std::path::Path) -> bool {
        let mut refresh = false;
        if let Some(rx) = &self.job {
            ctx.request_repaint_after(Duration::from_millis(100));
            match rx.try_recv() {
                Ok(Ok(Update::Progress(s))) => self.status = s,
                Ok(result) => {
                    self.job = None;
                    match result {
                        Err(e) => {
                            self.status = e;
                            refresh = self.bulk;
                        }
                        Ok(Update::Results(h)) => {
                            self.status = format!("{} matches. Choose one to preview.", h.len());
                            self.hits = h;
                        }
                        Ok(Update::Preview(img)) => {
                            self.status.clear();
                            let tex = ctx.load_texture("preview", color(&img), Default::default());
                            self.preview = Some((img, tex));
                        }
                        Ok(Update::Done(s)) => {
                            self.status = s;
                            refresh = true;
                        }
                        _ => (),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.job = None;
                    self.status = "Artwork worker stopped".into();
                }
                _ => (),
            }
        }
        if !self.open {
            return refresh;
        }
        let mut open = true;
        Window::new("Album artwork").open(&mut open).default_width(460.).show(ctx,|ui|{
 if !self.bulk{
 ui.label(format!("Save to {} / {}",self.target.0,self.target.1));
 ui.horizontal(|ui|{ui.label("Artist");ui.text_edit_singleline(&mut self.artist);});
 ui.horizontal(|ui|{ui.label("Album");ui.text_edit_singleline(&mut self.title);});
 if ui.add_enabled(self.job.is_none(),Checkbox::new(&mut self.apple,"Use iTunes instead of MusicBrainz")).changed(){self.hits.clear();self.preview=None;}
 ui.small(if self.apple{"Search sends artist and album to Apple."}else{"Search sends artist and album to MusicBrainz. Images come from Cover Art Archive."});
 if ui.add_enabled(self.job.is_none(),Button::new("Search")).clicked(){
 let (a,b)=(self.artist.clone(),self.title.clone());self.hits.clear();
 self.run(move|s,_,_|Ok(Update::Results(s.search(&a,&b)?)));
 }
 let mut selection=None;
 ScrollArea::vertical().max_height(150.).show(ui,|ui|{
 for h in &self.hits{if ui.add_enabled(self.job.is_none(),Button::new(format!("{} - {}  {}",h.artist,h.title,h.year))).clicked(){selection=Some(h.id.clone());}}
 });
 if let Some(id)=selection{self.run(move|s,_,_|Ok(Update::Preview(s.preview(&id)?)));}
 if let Some((img,tex))=&self.preview{
 ui.image((tex.id(),Vec2::splat(180.)));
 if ui.button("Use this cover").clicked(){
 match save(&path(config,&self.target.0,&self.target.1),img){Ok(())=>{self.status="Saved in the native profile.".into();refresh=true;},Err(e)=>self.status=e}
 }
 }
 }
 if self.job.is_some(){ui.spinner();if self.bulk&&ui.button("Stop").clicked(){self.stop.store(true,Ordering::Relaxed);}}
 ui.label(&self.status);
 });
        self.open = open;
        refresh
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "contacts public cover services"]
    fn live_cover() {
        let mut service = Service::new().unwrap();
        service.apple = true;
        let hits = service.search("Daft Punk", "Discovery").unwrap();
        let img = service.preview(&hits[0].id).unwrap();
        assert!(img.width() > 10);
        let file = path(
            std::path::Path::new("target/test-profile/settings.json"),
            "Daft Punk",
            "Discovery",
        );
        save(&file, &img).unwrap();
        assert!(image::open(file).is_ok());
    }
}

#[derive(Default)]
pub struct Thumbs {
    cache: std::collections::HashMap<PathBuf, Option<TextureHandle>>,
    pending: Option<Receiver<(PathBuf, Option<ColorImage>)>>,
}
impl Thumbs {
    pub fn show(&mut self, ui: &mut Ui, t: &Track, config: &std::path::Path, size: f32) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((path, image)) => {
                    if self.cache.len() >= 384 {
                        self.cache.clear();
                    }
                    self.cache.insert(
                        path,
                        image.map(|img| ui.ctx().load_texture("art", img, TextureOptions::LINEAR)),
                    );
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                _ => (),
            }
        }
        if let Some(Some(tex)) = self.cache.get(&t.path) {
            ui.image((tex.id(), Vec2::splat(size)));
            return;
        }
        if !self.cache.contains_key(&t.path) && self.pending.is_none() {
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            let track = t.clone();
            let config = config.to_owned();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let image = track.artwork(&config);
                let _ = tx.send((track.path, image));
                ctx.request_repaint();
            });
        }
        ui.add_sized(Vec2::splat(size), Label::new("♫"));
    }
}
