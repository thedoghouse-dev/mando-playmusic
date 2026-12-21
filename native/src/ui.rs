use super::*;
pub const GREEN: Color32 = Color32::from_rgb(194, 237, 145);
const MUTED: Color32 = Color32::from_rgb(152, 169, 145);
fn time(s: f32) -> String {
    format!("{}:{:02}", s as u32 / 60, s as u32 % 60)
}
fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.).color(MUTED)
}
fn action(text: &str) -> Button<'_> {
    Button::new(
        RichText::new(text)
            .strong()
            .color(Color32::from_rgb(24, 39, 18)),
    )
    .fill(GREEN)
    .corner_radius(6.)
}
fn line(ui: &mut Ui, w: f32, text: &str, color: Color32) -> Response {
    ui.allocate_ui_with_layout(vec2(w, 24.), Layout::left_to_right(Align::Center), |ui| {
        ui.set_width(w);
        ui.add(
            Label::new(RichText::new(text).color(color))
                .truncate()
                .sense(Sense::click()),
        )
    })
    .inner
    .on_hover_text(text)
}
impl Player {
    pub fn draw(&mut self, ctx: &Context) {
        TopBottomPanel::bottom("player")
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(23, 29, 22))
                    .inner_margin(14),
            )
            .show(ctx, |ui| {
                if !self.error.is_empty() {
                    ui.horizontal(|ui| {
                        ui.colored_label(Color32::LIGHT_RED, &self.error);
                        if ui.small_button("Dismiss").clicked() {
                            self.error.clear();
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if let Some(img) = &self.cover {
                        ui.image((img.id(), vec2(54., 54.)));
                    } else {
                        ui.label(RichText::new("♫").size(32.).color(GREEN));
                    }
                    ui.allocate_ui_with_layout(
                        vec2(164., 56.),
                        Layout::top_down(Align::Min),
                        |ui| {
                            let (title, artist) = self
                                .now
                                .as_ref()
                                .map_or(("Ready to play", "Choose a song"), |t| {
                                    (t.title.as_str(), t.artist.as_str())
                                });
                            ui.add(Label::new(RichText::new(title).strong()).truncate());
                            ui.add(Label::new(small(artist)).truncate());
                        },
                    );
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 248.).max(365.));
                        ui.horizontal_centered_buttons(self, ctx);
                        let duration = self.now.as_ref().map_or(0., |t| t.seconds);
                        let mut pos = self.sink.as_ref().map_or(0., |s| s.get_pos().as_secs_f32());
                        if duration > 0. {
                            ui.horizontal(|ui| {
                                ui.label(small(time(pos)));
                                ui.spacing_mut().slider_width = ui.available_width() - 62.;
                                if ui
                                    .add(Slider::new(&mut pos, 0.0..=duration).show_value(false))
                                    .changed()
                                {
                                    self.seek(pos);
                                }
                                ui.label(small(time(duration)));
                            });
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .selectable_label(self.eq || self.prefs.enabled, "EQ")
                            .on_hover_text("Equalizer (E)")
                            .clicked()
                        {
                            self.eq = !self.eq;
                        }
                        ui.spacing_mut().slider_width = 88.;
                        if ui
                            .add(Slider::new(&mut self.prefs.volume, 0.0..=1.).show_value(false))
                            .on_hover_text("Volume")
                            .changed()
                        {
                            self.muted = false;
                            self.dirty = true;
                        }
                        if ui
                            .button(if self.muted { "Unmute" } else { "Mute" })
                            .clicked()
                        {
                            self.muted = !self.muted;
                        }
                        if let Some(s) = &self.sink {
                            s.set_volume(if self.muted { 0. } else { self.prefs.volume });
                        }
                    });
                });
            });
        let mut remove = None;
        Window::new("Library sources")
            .open(&mut self.manage_sources)
            .default_width(480.)
            .show(ctx, |ui| {
                ui.label(
                    "Removing a source stops scanning it. Files on disk and playlists stay intact.",
                );
                if self.prefs.roots.is_empty() {
                    ui.label("No saved files or folders.");
                }
                ScrollArea::vertical().max_height(320.).show(ui, |ui| {
                    for (i, path) in self.prefs.roots.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.button("Remove").clicked() {
                                remove = Some(i);
                            }
                            ui.add(Label::new(path.display().to_string()).wrap());
                        });
                    }
                });
            });
        if let Some(i) = remove {
            self.remove_source(i);
        }
        if !self.focus {
            SidePanel::left("nav")
                .exact_width(186.)
                .resizable(false)
                .frame(
                    Frame::new()
                        .fill(Color32::from_rgb(21, 25, 20))
                        .inner_margin(15),
                )
                .show(ctx, |ui| {
                    ui.add_space(10.);
                    ui.label(RichText::new("♫  Mando.").strong().size(27.).color(GREEN));
                    ui.add_space(20.);
                    ui.label(small("LIBRARY"));
                    for (view, title) in [
                        (View::All, "All music"),
                        (View::Albums, "Albums"),
                        (View::Favorites, "Favorites"),
                    ] {
                        if ui.selectable_label(self.view == view, title).clicked() {
                            self.view = view;
                            self.query.clear();
                            self.genre.clear();
                        }
                    }
                    ui.add_space(10.);
                    ui.label(small("PLAYLISTS"));
                    ui.horizontal(|ui| {
                        let field = ui.add(
                            TextEdit::singleline(&mut self.list_name)
                                .hint_text("New playlist")
                                .desired_width(113.),
                        );
                        if (ui.button("+").clicked()
                            || field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                            && !self.list_name.trim().is_empty()
                        {
                            let name = self.list_name.trim().to_owned();
                            self.prefs.lists.entry(name).or_default();
                            self.list_name.clear();
                            self.dirty = true;
                        }
                    });
                    ScrollArea::vertical()
                        .max_height((ui.available_height() - 252.).max(60.))
                        .show(ui, |ui| {
                            for name in self.prefs.lists.keys() {
                                let v = View::Playlist(name.clone());
                                if ui.selectable_label(self.view == v, name).clicked() {
                                    self.rename = name.clone();
                                    self.view = v;
                                    self.genre.clear();
                                    self.query.clear();
                                }
                            }
                        });
                    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                        ui.label(small(format!(
                            "{} track{}  /  Native Rust",
                            self.tracks.len(),
                            if self.tracks.len() == 1 { "" } else { "s" }
                        )));
                        if ui.button("Spatial audio").clicked() {
                            self.tracking.open = true;
                        }
                        if ui.button("Import into library").clicked() {
                            self.import.open = true;
                        }
                        ui.horizontal(|ui| {
                            if ui
                                .button("Rescan")
                                .on_hover_text("Rescan library (F5)")
                                .clicked()
                            {
                                self.rescan(vec![]);
                            }
                            if ui
                                .button("Sources")
                                .on_hover_text("Manage library sources")
                                .clicked()
                            {
                                self.manage_sources = true;
                            }
                        });
                        if ui.button("Add files").clicked() {
                            if let Some(files) = rfd::FileDialog::new().pick_files() {
                                self.rescan(files);
                            }
                        }
                        if ui.add(action("+  Add folder")).clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.rescan(vec![dir]);
                            }
                        }
                    });
                });
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .inner_margin(20)
                    .fill(Color32::from_rgb(16, 20, 16)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Your music, in motion.").size(23.).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button(if self.focus { "Exit focus" } else { "Focus" })
                            .clicked()
                        {
                            self.focus = !self.focus;
                        }
                        if ui
                            .button(if self.prefs.studio.pop {
                                "Show window"
                            } else {
                                "Pop out"
                            })
                            .clicked()
                        {
                            self.prefs.studio.pop = true;
                            ctx.send_viewport_cmd_to(
                                ViewportId::from_hash_of("visual-output"),
                                ViewportCommand::Minimized(false),
                            );
                            self.dirty = true;
                            ctx.send_viewport_cmd_to(
                                ViewportId::from_hash_of("visual-output"),
                                ViewportCommand::Focus,
                            );
                        }
                        if ui.button("Visuals").clicked() {
                            self.studio.open = true;
                        }
                        if ui.button("Next").on_hover_text("Next preset (N)").clicked() {
                            self.step_visual(false);
                        }
                        if self.now.is_none() && ui.button("Try demo").clicked() {
                            self.demo();
                        }
                    });
                });
                self.snapshot().draw(ui, self.focus);
                if !self.focus {
                    self.library(ui, ctx);
                }
            });
        if self.eq {
            self.equalizer(ctx);
        }
    }
    pub fn snapshot(&self) -> VisualFrame {
        let opt = &self.prefs.studio;
        VisualFrame {
            index: self.prefs.visual,
            selected: opt.selected.clone(),
            sensitivity: opt.sensitivity,
            palette: opt.palette,
            texture: self.studio.texture.clone(),
            wave: if self.playing() {
                self.controls.lock().unwrap().wave.clone()
            } else {
                vec![]
            },
        }
    }
    fn library(&mut self, ui: &mut Ui, ctx: &Context) {
        ui.add_space(6.);
        ui.horizontal(|ui| {
            let title = match &self.view {
                View::All => "All music",
                View::Albums => "Albums",
                View::Album(_, a) => a,
                View::Favorites => "Favorites",
                View::Playlist(name) => name,
            };
            ui.add(Label::new(RichText::new(title).size(19.)).truncate());
            if self.loading.is_some() {
                ui.spinner();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(
                    TextEdit::singleline(&mut self.query)
                        .desired_width(158.)
                        .hint_text("Search music"),
                );
                ComboBox::from_id_salt("genre")
                    .selected_text(if self.genre.is_empty() {
                        "All genres"
                    } else {
                        &self.genre
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.genre, String::new(), "All genres");
                        for g in self
                            .tracks
                            .iter()
                            .map(|t| &t.genre)
                            .filter(|s| !s.is_empty())
                            .collect::<std::collections::BTreeSet<_>>()
                        {
                            ui.selectable_value(&mut self.genre, g.clone(), g);
                        }
                    });
            });
        });
        if self.view == View::Albums {
            ui.menu_button("Find missing covers", |ui| {
                ui.label("Search missing albums and save unique exact matches.");
                for (name, apple) in [("MusicBrainz + Cover Art Archive", false), ("iTunes", true)]
                {
                    if ui.button(name).clicked() {
                        self.art
                            .missing(self.config.clone(), self.tracks.clone(), apple);
                        ui.close_menu();
                    }
                }
            });
        }
        if let View::Playlist(name) = self.view.clone() {
            ui.horizontal(|ui| {
                ui.add(TextEdit::singleline(&mut self.rename).desired_width(150.));
                let new = self.rename.trim().to_string();
                if ui
                    .add_enabled(
                        !new.is_empty() && !self.prefs.lists.contains_key(&new),
                        Button::new("Rename"),
                    )
                    .clicked()
                {
                    if let Some(list) = self.prefs.lists.remove(&name) {
                        if self.active_list.as_ref() == Some(&name) {
                            self.active_list = Some(new.clone());
                        }
                        self.prefs.lists.insert(new.clone(), list);
                        self.view = View::Playlist(new);
                        self.dirty = true;
                    }
                }
                ui.menu_button("Delete playlist", |ui| {
                    if ui.button("Remove playlist and keep music").clicked() {
                        self.prefs.lists.remove(&name);
                        if self.active_list.as_ref() == Some(&name) {
                            self.active_list = None;
                        }
                        self.view = View::All;
                        self.dirty = true;
                        ui.close_menu();
                    }
                });
            });
        }
        if let View::Album(a, b) = &self.view {
            ui.horizontal(|ui| {
                if ui.button("Find cover art").clicked() {
                    self.art.find(a, b);
                }
                ui.small("MusicBrainz / Cover Art Archive or iTunes");
            });
        }
        let rows = self.visible();
        if let View::Playlist(name) = &self.view {
            if self.query.is_empty() && self.genre.is_empty() && self.loading.is_none() {
                if let Some(list) = self.prefs.lists.get_mut(name) {
                    let missing = list.len().saturating_sub(rows.len());
                    if missing != 0 {
                        ui.collapsing(
                            format!("{missing} unavailable • reconnect the music folder to play"),
                            |ui| {
                                let found: std::collections::HashSet<_> =
                                    rows.iter().map(|&i| &self.tracks[i].path).collect();
                                let mut remove = None;
                                ScrollArea::vertical()
                                    .id_salt("offline")
                                    .max_height(90.)
                                    .show(ui, |ui| {
                                        for (i, path) in list
                                            .iter()
                                            .enumerate()
                                            .filter(|(_, path)| !found.contains(path))
                                        {
                                            ui.horizontal(|ui| {
                                                if ui.small_button("Remove").clicked() {
                                                    remove = Some(i);
                                                }
                                                ui.add(
                                                    Label::new(small(
                                                        path.file_name()
                                                            .unwrap_or_default()
                                                            .to_string_lossy(),
                                                    ))
                                                    .truncate(),
                                                )
                                                .on_hover_text(path.display().to_string());
                                            });
                                        }
                                    });
                                if let Some(index) = remove {
                                    list.remove(index);
                                    self.dirty = true;
                                }
                            },
                        );
                    }
                }
            }
        }
        if rows.is_empty() {
            ui.add_space(20.);
            ui.vertical_centered(|ui| {
                ui.label(if self.loading.is_some() {
                    "Reading audio tags..."
                } else if self.tracks.is_empty() {
                    "Drop music here or add a folder to start."
                } else if matches!(self.view, View::Playlist(_)) {
                    "Use + beside a song to add it to a playlist."
                } else {
                    "No matching tracks."
                });
            });
            return;
        }
        if self.view == View::Albums {
            let mut albums = std::collections::BTreeMap::new();
            for i in rows {
                let t = &self.tracks[i];
                albums.entry((t.group(), &t.album)).or_insert((t, 0)).1 += 1;
            }
            let albums: Vec<_> = albums.into_iter().collect();
            ScrollArea::vertical().show_rows(ui, 50., albums.len(), |ui, range| {
                for i in range {
                    let ((artist, album), (t, count)) = albums[i];
                    ui.horizontal(|ui| {
                        self.thumbs.show(ui, t, &self.config, 46.);
                        if ui
                            .selectable_label(false, format!("{album}   /   {artist}    ({count})"))
                            .clicked()
                        {
                            self.view = View::Album(artist.into(), album.clone());
                        }
                    });
                }
            });
            return;
        }
        let mut start = None;
        let reorder = match &self.view {
            View::Playlist(name) if self.query.is_empty() && self.genre.is_empty() => {
                Some(name.clone())
            }
            _ => None,
        };
        let mut dropped = None;
        let w = (ui.available_width() - if reorder.is_some() { 220. } else { 190. }) / 3.;
        ui.horizontal(|ui| {
            if ui.add(action("Play all")).clicked() {
                self.dirty |= self.prefs.shuffle;
                self.prefs.shuffle = false;
                start = Some(0);
            }
            ui.label(small(format!(
                "{} song{}",
                rows.len(),
                if rows.len() == 1 { "" } else { "s" }
            )));
            if matches!(self.view, View::Playlist(_)) {
                ui.label(small(if reorder.is_some() {
                    "Drag handles to reorder"
                } else {
                    "Clear filters to reorder"
                }));
            }
            if ui.button("Shuffle play").clicked() {
                self.prefs.shuffle = true;
                self.dirty = true;
                start = Some(rand::random::<usize>() % rows.len());
            }
            if !matches!(self.view, View::Playlist(_) | View::Album(..)) {
                let sorts = ["Artist", "Title", "Album", "Genre", "Duration"];
                ComboBox::from_id_salt("order")
                    .selected_text(sorts[self.prefs.sort.min(4)])
                    .show_ui(ui, |ui| {
                        for (i, name) in sorts.into_iter().enumerate() {
                            self.dirty |=
                                ui.selectable_value(&mut self.prefs.sort, i, name).changed();
                        }
                    });
            }
            if matches!(self.view, View::Album(..)) {
                ui.menu_button("Add album to playlist", |ui| {
                    if self.prefs.lists.is_empty() {
                        ui.label("Create a playlist in the sidebar.");
                    }
                    for (name, list) in &mut self.prefs.lists {
                        if ui.button(name).clicked() {
                            for &i in &rows {
                                let path = &self.tracks[i].path;
                                if !list.contains(path) {
                                    list.push(path.clone());
                                }
                            }
                            self.dirty = true;
                            ui.close_menu();
                        }
                    }
                });
            }
        });
        ui.separator();
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, 30., rows.len(), |ui, range| {
                for n in range {
                    let t = &self.tracks[rows[n]];
                    let active = self.now.as_ref().is_some_and(|x| x.path == t.path);
                    let row = ui.push_id(n, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(name) = &reorder {
                                reorder::grip(ui, name, &t.path);
                            }
                            if ui
                                .selectable_label(self.prefs.favorites.contains(&t.path), "♥")
                                .on_hover_text("Favorite")
                                .clicked()
                            {
                                if !self.prefs.favorites.remove(&t.path) {
                                    self.prefs.favorites.insert(t.path.clone());
                                }
                                self.dirty = true;
                            }
                            self.thumbs.show(ui, t, &self.config, 28.);
                            if line(
                                ui,
                                w * 1.2,
                                &t.title,
                                if active { GREEN } else { Color32::WHITE },
                            )
                            .clicked()
                            {
                                start = Some(n);
                            }
                            if line(ui, w * 0.9, &t.artist, MUTED).clicked() {
                                self.query = t.artist.clone();
                            }
                            if line(ui, w * 0.9, &t.album, MUTED).clicked() {
                                self.view = View::Album(t.group().into(), t.album.clone());
                            }
                            ui.label(small(time(t.seconds)));
                            ui.menu_button("+", |ui| {
                                if let Some(name) = &reorder {
                                    if let Some(list) = self.prefs.lists.get_mut(name) {
                                        if let Some(j) = list.iter().position(|p| p == &t.path) {
                                            for (label, to) in [
                                                ("Move up", j.saturating_sub(1)),
                                                ("Move down", (j + 1).min(list.len() - 1)),
                                            ] {
                                                if ui
                                                    .add_enabled(to != j, Button::new(label))
                                                    .clicked()
                                                {
                                                    list.swap(j, to);
                                                    self.dirty = true;
                                                    ui.close_menu();
                                                }
                                            }
                                        }
                                    }
                                }
                                if self.prefs.lists.is_empty() {
                                    ui.label("Create a playlist in the sidebar.");
                                }
                                for (name, list) in &mut self.prefs.lists {
                                    let included = list.contains(&t.path);
                                    if ui
                                        .button(format!(
                                            "{} {name}",
                                            if included { "Remove from" } else { "Add to" }
                                        ))
                                        .clicked()
                                    {
                                        if included {
                                            list.retain(|p| p != &t.path);
                                        } else {
                                            list.push(t.path.clone());
                                        }
                                        self.dirty = true;
                                        ui.close_menu();
                                    }
                                }
                            });
                        })
                    });
                    if let Some(name) = &reorder {
                        if let Some(target) =
                            reorder::destination(ui, row.response.rect, name, &t.path)
                        {
                            dropped = Some(target);
                        }
                    }
                }
            });
        if let (Some(name), Some(drop)) = (reorder, dropped) {
            if let Some(list) = self.prefs.lists.get_mut(&name) {
                if drop.apply(list) {
                    self.dirty = true;
                    ctx.request_repaint();
                }
            }
        }
        if let Some(i) = start {
            self.start(ctx, rows, i);
        }
    }
    fn equalizer(&mut self, ctx: &Context) {
        let before = (self.prefs.enabled, self.prefs.gains);
        Window::new("Equalizer")
            .default_pos(ctx.screen_rect().center() - vec2(210., 165.))
            .frame(Frame::window(&ctx.style()).inner_margin(18))
            .open(&mut self.eq)
            .resizable(false)
            .collapsible(false)
            .default_width(420.)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.prefs.enabled, "Enable EQ");
                    let current = audio::PRESETS
                        .iter()
                        .find(|(_, v)| v == &self.prefs.gains)
                        .map_or("Custom", |p| p.0);
                    ComboBox::from_id_salt("preset")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for (name, gains) in audio::PRESETS {
                                if ui.selectable_label(name == current, name).clicked() {
                                    self.prefs.gains = gains;
                                    self.prefs.enabled = true;
                                }
                            }
                        });
                    if ui.button("Reset to flat").clicked() {
                        self.prefs.gains = [0; 6];
                    }
                });
                ui.add_space(12.);
                ui.horizontal(|ui| {
                    for (i, level) in self.prefs.gains.iter_mut().enumerate() {
                        ui.push_id(i, |ui| {
                            ui.allocate_ui_with_layout(
                                vec2(56., 200.),
                                Layout::top_down(Align::Center),
                                |ui| {
                                    ui.set_width(56.);
                                    ui.colored_label(GREEN, format!("{level:+}"));
                                    ui.spacing_mut().slider_width = 148.;
                                    if ui
                                        .horizontal(|ui| {
                                            ui.add_space(15.);
                                            ui.add(
                                                Slider::new(level, -12..=12)
                                                    .vertical()
                                                    .show_value(false),
                                            )
                                        })
                                        .inner
                                        .changed()
                                    {
                                        self.prefs.enabled = true;
                                    }
                                    ui.label(small(["60", "200", "600", "2k", "6k", "14k"][i]));
                                },
                            )
                        });
                    }
                });
                ui.label(small("Frequency (Hz)    /    Gain (dB)"));
            });
        if before != (self.prefs.enabled, self.prefs.gains) {
            self.controls.lock().unwrap().gains = if self.prefs.enabled {
                self.prefs.gains
            } else {
                [0; 6]
            };
            self.dirty = true;
        }
    }
}
trait Transport {
    fn horizontal_centered_buttons(&mut self, p: &mut Player, ctx: &Context);
}
impl Transport for Ui {
    fn horizontal_centered_buttons(&mut self, p: &mut Player, ctx: &Context) {
        self.horizontal(|ui| {
            ui.add_space(((ui.available_width() - 358.) / 2.).max(0.));
            if ui.selectable_label(p.prefs.shuffle, "Shuffle").clicked() {
                p.toggle_shuffle();
            }
            if ui.button("Prev").clicked() {
                p.advance(ctx, true);
            }
            if ui
                .add(action(if p.playing() { "Pause" } else { "Play" }))
                .clicked()
            {
                p.toggle(ctx);
            }
            if ui.button("Next").clicked() {
                p.advance(ctx, false);
            }
            if ui.selectable_label(p.prefs.repeat, "Repeat").clicked() {
                p.prefs.repeat = !p.prefs.repeat;
                p.dirty = true;
            }
        });
    }
}

pub struct VisualFrame {
    index: usize,
    selected: String,
    sensitivity: f32,
    palette: [[u8; 3]; 2],
    texture: Option<TextureHandle>,
    wave: Vec<f32>,
}
impl VisualFrame {
    pub fn draw(&self, ui: &mut Ui, full: bool) {
        let h = if full {
            ui.available_height()
        } else {
            (ui.available_height() * 0.38).clamp(120., 290.)
        };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        let p = ui.painter_at(r);
        let wave = &self.wave;
        let t = ui.input(|i| i.time) as f32;
        p.rect_filled(r, 12., Color32::from_rgb(8, 32, 28));
        if let Some(tex) = &self.texture {
            p.image(
                tex.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        } else {
            for j in 0..24 {
                let k = j as f32 / 24.;
                let points = (0..256)
                    .map(|i| {
                        let x = i as f32 / 255.;
                        let a = x * std::f32::consts::TAU;
                        let y = wave.get(i * 2).copied().unwrap_or(0.) * self.sensitivity;
                        let v = y * 0.34
                            + (a * 2. + k * 4. + t).sin() * 0.11
                            + (a * 3. - t * 0.6 + k).cos() * 0.06;
                        match self.index {
                            2 => {
                                r.center()
                                    + Vec2::angled(a + t * 0.08) * h * (0.18 + k * 0.21 + v * 0.45)
                            }
                            1 => pos2(
                                r.left() + x * r.width(),
                                r.center().y + h * (y * 0.65 + (k - 0.5) * 0.18),
                            ),
                            _ => pos2(
                                r.left() + x * r.width(),
                                r.center().y + h * (v + (k - 0.5) * 0.43),
                            ),
                        }
                    })
                    .collect();
                p.add(Shape::line(
                    points,
                    Stroke::new(
                        1.4_f32,
                        Color32::from_rgba_unmultiplied(
                            lerp(self.palette[0][0] as f32..=self.palette[1][0] as f32, k) as u8,
                            lerp(self.palette[0][1] as f32..=self.palette[1][1] as f32, k) as u8,
                            lerp(self.palette[0][2] as f32..=self.palette[1][2] as f32, k) as u8,
                            145,
                        ),
                    ),
                ));
            }
        }
        p.text(
            r.left_top() + vec2(16., 14.),
            Align2::LEFT_TOP,
            format!(
                "{}   /   {}",
                if self.index >= 3 { "MILKDROP" } else { "MANDO" },
                self.selected
            ),
            FontId::proportional(10.),
            GREEN,
        );
    }
}
