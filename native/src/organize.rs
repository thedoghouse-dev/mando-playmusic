use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
};
fn clean(text: &str) -> String {
    let name: String = text
        .chars()
        .take(90)
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim().trim_end_matches(['.', ' ']);
    let stem = name.split('.').next().unwrap_or("").to_uppercase();
    if name.is_empty() {
        "Unknown".into()
    } else if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem.starts_with("LPT") && stem.len() == 4
        || stem.starts_with("COM") && stem.len() == 4
    {
        format!("_{name}")
    } else {
        name.into()
    }
}
fn destination(t: &Track) -> PathBuf {
    let mut p = PathBuf::from(clean(t.group())).join(clean(&t.album));
    if t.disc > 1 || t.multidisc {
        p.push(format!("Disc {}", t.disc.max(1)));
    }
    let prefix = if t.number == 0 {
        String::new()
    } else {
        format!("{:02} - ", t.number)
    };
    p.join(format!(
        "{prefix}{}.{}",
        clean(&t.title),
        t.path.extension().unwrap_or_default().to_string_lossy()
    ))
}
fn digest(p: &Path) -> io::Result<Vec<u8>> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(p)?, &mut hash)?;
    Ok(hash.finalize().to_vec())
}
fn copy(t: &Track, root: &Path) -> io::Result<bool> {
    let rel = destination(t);
    let mut dir = root.to_owned();
    for part in rel.parent().unwrap().components() {
        dir.push(part);
        if !dir.exists() {
            fs::create_dir(&dir)?;
        }
        if !dir.canonicalize()?.starts_with(root) {
            return Err(io::Error::other("Destination outside library"));
        }
    }
    let original = digest(&t.path)?;
    for n in 1..=10000 {
        let path = if n == 1 {
            root.join(&rel)
        } else {
            dir.join(format!(
                "{} ({n}).{}",
                rel.file_stem().unwrap().to_string_lossy(),
                rel.extension().unwrap().to_string_lossy()
            ))
        };
        if path.exists() {
            if path.is_file() && digest(&path)? == original {
                return Ok(false);
            }
            continue;
        }
        let mut file = File::create_new(&path)?;
        let result = (|| {
            io::copy(&mut File::open(&t.path)?, &mut file)?;
            file.flush()?;
            drop(file);
            if digest(&path)? != original {
                return Err(io::Error::other("Copy verification failed"));
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(path);
            return result.map(|_| false);
        }
        let cover = dir.join("cover.png");
        if !cover.exists() {
            if let Some(img) = t.cover() {
                let bytes: Vec<_> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
                if let Ok(mut f) = File::create_new(cover) {
                    let _ = image::write_buffer_with_format(
                        &mut f,
                        &bytes,
                        img.width() as u32,
                        img.height() as u32,
                        image::ColorType::Rgba8,
                        image::ImageFormat::Png,
                    );
                }
            }
        }
        return Ok(true);
    }
    Err(io::Error::other("No available file name"))
}
enum Event {
    Progress(String),
    Complete(String, Vec<Track>),
}
#[derive(Default)]
pub struct Import {
    pub open: bool,
    root: PathBuf,
    scan: Option<Receiver<Vec<Track>>>,
    plan: Vec<Track>,
    job: Option<Receiver<Event>>,
    stop: Arc<AtomicBool>,
    status: String,
    lookup: bool,
    apple: bool,
    pub pending: Option<(Vec<Track>, bool)>,
}
impl Import {
    fn run(&mut self) {
        let tracks = std::mem::take(&mut self.plan);
        let root = self.root.clone();
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        self.stop = Arc::default();
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            let mut imported = Vec::new();
            let (mut copied, mut skipped, mut errors) = (0, 0, Vec::new());
            for (i, t) in tracks.iter().enumerate() {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let _ = tx.send(Event::Progress(format!(
                    "{} / {}   {}",
                    i + 1,
                    tracks.len(),
                    t.title
                )));
                match copy(t, &root) {
                    Ok(true) => {
                        copied += 1;
                        imported.push(t.clone());
                    }
                    Ok(false) => skipped += 1,
                    Err(e) => errors.push(format!("{}: {e}", t.path.display())),
                }
            }
            let _ = tx.send(Event::Complete(
                format!(
                    "{copied} copied, {skipped} duplicates, {} errors.\n{}",
                    errors.len(),
                    errors.join("\n")
                ),
                imported,
            ));
        });
    }
    pub fn draw(&mut self, ctx: &Context, roots: &[PathBuf]) -> bool {
        let mut refresh = false;
        if let Some(rx) = &self.scan {
            ctx.request_repaint_after(Duration::from_millis(100));
            if let Ok(tracks) = rx.try_recv() {
                self.scan = None;
                let multi: std::collections::HashSet<_> = tracks
                    .iter()
                    .filter(|t| t.disc > 1)
                    .map(|t| (t.group().to_owned(), t.album.clone()))
                    .collect();
                self.plan = tracks;
                for t in &mut self.plan {
                    t.multidisc = multi.contains(&(t.group().to_owned(), t.album.clone()));
                }
                self.status = format!("{} files ready to copy", self.plan.len());
            }
        }
        if let Some(rx) = &self.job {
            ctx.request_repaint_after(Duration::from_millis(100));
            for event in rx.try_iter() {
                match event {
                    Event::Progress(s) => self.status = s,
                    Event::Complete(s, imported) => {
                        if self.lookup && !imported.is_empty() && !self.stop.load(Ordering::Relaxed)
                        {
                            self.pending = Some((imported, self.apple));
                        }
                        self.lookup = false;
                        self.status = s;
                        refresh = true;
                    }
                }
            }
            if refresh {
                self.job = None;
            }
        }
        if !self.open {
            return refresh;
        }
        let mut open = true;
        Window::new("Import into library")
            .open(&mut open)
            .default_width(490.)
            .show(ctx, |ui| {
                ui.label("Copy tracks into Artist / Album folders. Original files stay in place.");
                if self.job.is_none() && self.scan.is_none() {
                    let folders: Vec<_> = roots
                        .iter()
                        .filter_map(|p| p.canonicalize().ok().filter(|x| x.is_dir()))
                        .collect();
                    if folders.is_empty() {
                        ui.label("Add a destination folder to the library first.");
                        return;
                    }
                    if !folders.contains(&self.root) {
                        self.root = folders[0].clone();
                        self.plan.clear();
                    }
                    ComboBox::from_id_salt("destination")
                        .selected_text(self.root.display().to_string())
                        .show_ui(ui, |ui| {
                            for dir in folders {
                                if ui
                                    .selectable_value(
                                        &mut self.root,
                                        dir.clone(),
                                        dir.display().to_string(),
                                    )
                                    .changed()
                                {
                                    self.plan.clear();
                                    self.status.clear();
                                }
                            }
                        });
                    if ui.button("Choose source folder").clicked() {
                        if let Some(src) = rfd::FileDialog::new()
                            .pick_folder()
                            .and_then(|p| p.canonicalize().ok())
                        {
                            self.plan.clear();
                            if src.starts_with(&self.root) || self.root.starts_with(&src) {
                                self.status =
                                    "Choose separate source and destination folders.".into();
                            } else {
                                self.scan = Some(scan(vec![src]));
                                self.status = "Reading tags...".into();
                            }
                        }
                    }
                    if !self.plan.is_empty() {
                        for t in self.plan.iter().take(5) {
                            ui.small(destination(t).display().to_string());
                        }
                        ui.checkbox(&mut self.lookup, "Find missing covers after copying");
                        if self.lookup {
                            ui.horizontal(|ui| {
                                ui.label("Send imported artist and album names to");
                                ui.radio_value(&mut self.apple, false, "MusicBrainz");
                                ui.radio_value(&mut self.apple, true, "iTunes");
                            });
                        }
                        if ui.button("Copy into library").clicked() {
                            self.run();
                        }
                    }
                } else {
                    ui.spinner();
                    if self.job.is_some() && ui.button("Stop after current file").clicked() {
                        self.stop.store(true, Ordering::Relaxed);
                    }
                }
                ScrollArea::vertical().max_height(150.).show(ui, |ui| {
                    ui.label(&self.status);
                });
            });
        self.open = open;
        refresh
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn avoids_duplicates_and_overwrites() {
        let root = std::env::temp_dir().join(format!("mando-test-{}", rand::random::<u64>()));
        fs::create_dir(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let t = Track {
            path: root.join("original.wav"),
            artist: "..".into(),
            album: "A/B".into(),
            title: "Track".into(),
            ..Default::default()
        };
        fs::write(&t.path, b"recording").unwrap();
        assert!(copy(&t, &root).unwrap());
        assert!(!copy(&t, &root).unwrap());
        fs::write(&t.path, b"another").unwrap();
        assert!(copy(&t, &root).unwrap());
        assert_eq!(fs::read(root.join(destination(&t))).unwrap(), b"recording");
        fs::remove_dir_all(root).unwrap();
    }
}
