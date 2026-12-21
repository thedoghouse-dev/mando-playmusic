use super::*;
use std::path::Path;

#[derive(Clone)]
struct Drag {
    playlist: String,
    path: PathBuf,
}
pub struct Drop {
    from: PathBuf,
    to: PathBuf,
    after: bool,
}
impl Drop {
    pub fn apply(self, list: &mut Vec<PathBuf>) -> bool {
        let Some(from) = list.iter().position(|p| *p == self.from) else {
            return false;
        };
        let Some(target) = list.iter().position(|p| *p == self.to) else {
            return false;
        };
        let to = target + usize::from(self.after) - usize::from(from < target);
        if from == to {
            return false;
        }

        let moved = list.remove(from);
        list.insert(to, moved);
        true
    }
}

pub fn grip(ui: &mut Ui, name: &str, path: &Path) -> Response {
    let id = ui.make_persistent_id(("move-track", name, path));
    ui.dnd_drag_source(
        id,
        Drag {
            playlist: name.into(),
            path: path.into(),
        },
        |ui| {
            let (rect, response) = ui.allocate_exact_size(vec2(20., 26.), Sense::hover());
            let color = if ui.ctx().is_being_dragged(id) || response.contains_pointer() {
                crate::ui::GREEN
            } else {
                Color32::GRAY
            };
            for x in [-2.5, 2.5] {
                for y in [-5., 0., 5.] {
                    ui.painter()
                        .circle_filled(rect.center() + vec2(x, y), 1.4, color);
                }
            }
        },
    )
    .response
    .on_hover_text("Drag to reorder")
}

pub fn destination(ui: &Ui, row: Rect, name: &str, path: &Path) -> Option<Drop> {
    let drag = DragAndDrop::payload::<Drag>(ui.ctx())?;
    if drag.playlist != name {
        return None;
    }
    let pointer = ui.ctx().pointer_interact_pos()?;
    let bounds = Rect::from_x_y_ranges(ui.max_rect().x_range(), row.y_range())
        .expand2(vec2(0., ui.spacing().item_spacing.y / 2.));
    if !bounds.intersect(ui.clip_rect()).contains(pointer) {
        return None;
    }
    let after = pointer.y >= row.center().y;
    let y = if after { bounds.bottom() } else { bounds.top() };
    ui.painter()
        .hline(bounds.x_range(), y, Stroke::new(2_f32, crate::ui::GREEN));
    if ui.input(|i| i.pointer.primary_released()) {
        DragAndDrop::clear_payload(ui.ctx());
        return Some(Drop {
            from: drag.path.clone(),
            to: path.into(),
            after,
        });
    }
    let edge = ui.clip_rect();
    let scroll = if pointer.y < edge.top() + 24. {
        1.
    } else if pointer.y > edge.bottom() - 24. {
        -1.
    } else {
        0.
    };
    if scroll != 0. {
        ui.scroll_with_delta(vec2(0., scroll * 8.));
        ui.ctx().request_repaint();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_in_both_directions() {
        let ctx = Context::default();
        let mut list = vec![PathBuf::from("a"), "b".into(), "c".into()];
        let mut handles = Vec::new();
        let mut frame = |events: Vec<Event>, list: &mut Vec<PathBuf>| {
            handles.clear();
            let _ = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        let mut moved = None;
                        for path in list.iter() {
                            let row = ui.horizontal(|ui| {
                                handles.push(grip(ui, "test", path).rect.center());
                                ui.label(path.to_string_lossy());
                            });
                            if let Some(drop) = destination(ui, row.response.rect, "test", path) {
                                moved = Some(drop);
                            }
                        }
                        if let Some(drop) = moved {
                            assert!(drop.apply(list));
                        }
                    });
                },
            );
            handles.clone()
        };
        let points = frame(vec![], &mut list);
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for (from, to, expected) in [
            (points[0], points[2] + vec2(45., 7.), ["b", "c", "a"]),
            (points[2], points[0] + vec2(45., -7.), ["a", "b", "c"]),
        ] {
            frame(
                vec![Event::PointerMoved(from), press(from, true)],
                &mut list,
            );
            frame(vec![Event::PointerMoved(to)], &mut list);
            frame(vec![], &mut list);
            frame(vec![press(to, false)], &mut list);
            assert_eq!(list, expected.map(PathBuf::from));
            frame(vec![], &mut list);
        }
    }
}
