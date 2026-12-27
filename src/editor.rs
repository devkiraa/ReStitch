use super::*;
use std::collections::BTreeSet;
#[derive(Default, Clone, Copy, PartialEq)]
pub enum Tool {
    #[default]
    Move,
    Box,
    Erase,
    Split,
}
#[derive(Default, Clone)]
pub struct Editor {
    pub many: BTreeSet<usize>,
    pub groups: Vec<BTreeSet<usize>>,
    pub tool: Tool,
    pub brush: f32,
    pub points: Vec<Pos2>,
    pub compare: bool,
    pub before: Option<std::sync::Arc<RgbaImage>>,
    pub original: Option<TextureHandle>,
    pub thumbs: Vec<TextureHandle>,
}
pub fn miniature(page: &book::Page, size: u32) -> RgbaImage {
    let mut bounds = Rect::NOTHING;
    for p in &page.parts {
        bounds = bounds.union(piece_rect(p))
    }
    let scale = size as f32 / bounds.width().max(bounds.height());
    let mut out = RgbaImage::new(
        (bounds.width() * scale).ceil().max(1.) as u32,
        (bounds.height() * scale).ceil().max(1.) as u32,
    );
    for p in &page.parts {
        let pos = (piece_rect(p).min - bounds.min) * scale;
        let sz = piece_rect(p).size() * scale;
        let img = image::imageops::resize(
            &p.pixels,
            (sz.x.round() as u32).max(1),
            (sz.y.round() as u32).max(1),
            image::imageops::FilterType::Nearest,
        );
        image::imageops::overlay(&mut out, &img, pos.x.round() as i64, pos.y.round() as i64);
    }
    out
}
fn crop(img: RgbaImage, x: i32, y: i32, textured: bool) -> Option<Piece> {
    let (mut l, mut t, mut r, mut b) = (img.width(), img.height(), 0, 0);
    for (u, v, c) in img.enumerate_pixels() {
        if c[3] > 0 {
            l = l.min(u);
            t = t.min(v);
            r = r.max(u);
            b = b.max(v)
        }
    }
    (l <= r && t <= b).then(|| Piece {
        x: x + l as i32,
        y: y + t as i32,
        textured,
        pixels: image::imageops::crop_imm(&img, l, t, r - l + 1, b - t + 1).to_image(),
    })
}
impl Desk {
    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.drag_start = None;
        self.editor.many.clear();
        self.editor.points.clear();
    }
    pub fn select_piece(&mut self, i: usize, add: bool) {
        let ids = &self.book.active().ids;
        let group = self.editor.groups.iter().find(|g| g.contains(&ids[i]));
        let remove = add && self.editor.many.contains(&i);
        if !add {
            self.editor.many.clear()
        }
        for (j, id) in ids.iter().enumerate() {
            if j == i || group.is_some_and(|g| g.contains(id)) {
                if remove {
                    self.editor.many.remove(&j);
                } else {
                    self.editor.many.insert(j);
                }
            }
        }
        self.selected = if remove {
            self.editor.many.first().copied()
        } else {
            Some(i)
        };
    }
    pub fn selected_ids(&self) -> BTreeSet<usize> {
        self.editor
            .many
            .iter()
            .map(|&i| self.book.active().ids[i])
            .collect()
    }
    pub fn group(&mut self, join: bool) {
        let ids = self.selected_ids();
        self.editor.groups.retain(|g| g.is_disjoint(&ids));
        if join && ids.len() > 1 {
            self.editor.groups.push(ids)
        }
    }
    pub fn shift(&mut self, x: i32, y: i32) {
        if self.editor.many.iter().any(|&i| self.locked(i)) {
            return;
        }
        for &i in &self.editor.many {
            let p = &mut self.book.active_mut().parts[i];
            p.x += x;
            p.y += y
        }
    }
    pub fn modify(&mut self, ctx: &Context, i: usize, split: bool) {
        if self.locked(i) || self.editor.points.is_empty() {
            return;
        }
        let id = self.book.active().ids[i];
        if self.editor.groups.iter().any(|g| g.contains(&id)) {
            self.status = "Ungroup this piece first.".into();
            return;
        }
        let next = self.book.count() + 1;
        if split && next > 80 {
            self.status = "This project already contains 80 pieces.".into();
            return;
        }
        let p = &self.book.active().parts[i];
        let offset = vec2(p.x as f32, p.y as f32);
        let a = self.editor.points[0] - offset;
        let b = *self.editor.points.last().unwrap() - offset;
        let mut img = p.pixels.clone();
        let mut second = None;
        if split {
            if a.distance(b) < 3. {
                self.status = "Drag a line across the selected piece.".into();
                return;
            }
            let mut other = RgbaImage::new(img.width(), img.height());
            for (x, y, c) in img.enumerate_pixels_mut() {
                if (pos2(x as f32 + 0.5, y as f32 + 0.5) - a).dot((b - a).rot90()) > 0. {
                    other.put_pixel(x, y, *c);
                    *c = image::Rgba([0; 4])
                }
            }
            second = crop(other, p.x, p.y, p.textured);
            if second.is_none() {
                self.status = "The cut must cross paper.".into();
                return;
            }
        } else {
            let radius = self.editor.brush.max(1.) / self.zoom;
            let mut prev = a;
            for point in &self.editor.points {
                let end = *point - offset;
                let d = end - prev;
                let rect = Rect::from_two_pos(prev, end).expand(radius);
                for y in rect.top() as u32..(rect.bottom().ceil() as u32).min(img.height()) {
                    for x in rect.left() as u32..(rect.right().ceil() as u32).min(img.width()) {
                        let q = pos2(x as f32 + 0.5, y as f32 + 0.5);
                        let proj =
                            prev + d * ((q - prev).dot(d) / d.length_sq().max(0.001)).clamp(0., 1.);
                        if q.distance(proj) <= radius {
                            img.put_pixel(x, y, image::Rgba([0; 4]))
                        }
                    }
                }
                prev = end
            }
        }
        let Some(first) = crop(img, p.x, p.y, p.textured) else {
            self.status = "Keep some paper on both sides of a cut or outside the brush.".into();
            return;
        };
        let page = self.book.active_mut();
        page.parts[i] = first;
        page.originals[i] = page.parts[i].pixels.clone().into();
        page.angles[i] = 0;
        page.strength = None;
        page.joined_layout = None;
        if let Some(piece) = second {
            page.ids.push(next);
            page.angles.push(0);
            page.originals.push(piece.pixels.clone().into());
            page.parts.push(piece);
            self.status = "Split into two pieces. Choose Move to drag them apart.".into()
        }
        self.textures = page.parts.iter().map(|p| texture(ctx, &p.pixels)).collect();
        self.editor.thumbs.clear();
        self.composite = None;
    }
    pub fn tools(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(8.);
            for (tool, name, hint) in [
                (Tool::Move, "Move", "Ctrl-click to select several pieces"),
                (Tool::Box, "Box", "Drag a box over pieces"),
                (
                    Tool::Erase,
                    "Eraser",
                    "Select a piece and brush away pixels",
                ),
                (
                    Tool::Split,
                    "Split",
                    "Draw a straight cut through one piece",
                ),
            ] {
                if ui
                    .selectable_value(&mut self.editor.tool, tool, name)
                    .on_hover_text(hint)
                    .clicked()
                {
                    self.pan = false
                }
            }
            if self.editor.tool == Tool::Erase {
                ui.add(Slider::new(&mut self.editor.brush, 2.0..=40.).text("Radius"));
            } else if self.editor.many.len() > 1 {
                let grouped = self.editor.groups.contains(&self.selected_ids());
                if !grouped && ui.button("Group").clicked() {
                    self.group(true)
                }
                if grouped && ui.button("Ungroup").clicked() {
                    self.group(false)
                }
            }
        });
    }
    pub fn interact(&mut self, ui: &Ui, response: &Response, origin: Pos2) {
        let rect = response.rect;
        let tool = self.editor.tool;
        let pos = ui
            .input(|i| i.pointer.latest_pos())
            .unwrap_or(rect.center());
        let world = ((pos - origin) / self.zoom).to_pos2();
        let ctrl = ui.input(|i| i.modifiers.command);
        let start =
            response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
        let down = ui.input(|i| i.pointer.primary_down());
        if start {
            let hit = self.book.active().parts.iter().rposition(|p| {
                let v = world - pos2(p.x as f32, p.y as f32);
                v.x >= 0.
                    && v.y >= 0.
                    && p.pixels
                        .get_pixel_checked(v.x as u32, v.y as u32)
                        .is_some_and(|c| c[3] > 0)
            });
            if tool == Tool::Box {
                self.editor.points = vec![world];
            } else if matches!(tool, Tool::Erase | Tool::Split) {
                if let Some(i) = hit {
                    self.select_piece(i, false)
                }
                if let Some(i) = self.selected
                    && !self.locked(i)
                {
                    self.editor.points = vec![world]
                }
            } else if let Some(i) = hit {
                if ctrl || !self.editor.many.contains(&i) {
                    self.select_piece(i, ctrl)
                } else {
                    self.selected = Some(i)
                }
                if !ctrl && !self.editor.many.iter().any(|&j| self.locked(j)) {
                    let p = &self.book.active().parts[i];
                    self.drag_start = Some((p.x, p.y));
                }
            } else if !ctrl {
                self.clear_selection()
            }
        }
        let paint = ui.painter_at(rect);
        if tool == Tool::Erase && response.hovered() {
            paint.circle_stroke(pos, self.editor.brush, (1., Color32::WHITE));
        }
        if let Some(&first) = self.editor.points.first() {
            let screen = |v: Pos2| origin + v.to_vec2() * self.zoom;
            if tool == Tool::Box {
                paint.rect_stroke(
                    Rect::from_two_pos(screen(first), pos),
                    0.,
                    (1., Color32::WHITE),
                    StrokeKind::Inside,
                );
                if !down {
                    let area = Rect::from_two_pos(first, world);
                    if !ctrl {
                        self.clear_selection()
                    }
                    for i in 0..self.book.active().parts.len() {
                        if area.intersects(piece_rect(&self.book.active().parts[i]))
                            && !self.editor.many.contains(&i)
                        {
                            self.select_piece(i, true)
                        }
                    }
                }
            } else {
                self.editor.points.push(world);
                if tool == Tool::Split {
                    paint.line_segment([screen(first), pos], (2., Color32::WHITE));
                } else {
                    paint.add(Shape::line(
                        self.editor.points.iter().copied().map(screen).collect(),
                        (2. * self.editor.brush, Color32::from_white_alpha(90)),
                    ));
                }
                if !down && let Some(i) = self.selected {
                    self.modify(ui.ctx(), i, tool == Tool::Split)
                }
            }
            if !down {
                self.editor.points.clear()
            }
            return;
        }
        let Some(i) = self.selected else { return };
        if let Some((x, y)) = self.drag_start {
            let p = &self.book.active().parts[i];
            let (dx, dy) = (x - p.x, y - p.y);
            if response.dragged_by(PointerButton::Primary) {
                let v = (pos - ui.input(|i| i.pointer.press_origin().unwrap_or(pos))) / self.zoom;
                self.shift(dx + v.x.round() as i32, dy + v.y.round() as i32)
            }
            if !down {
                self.drag_start = None;
                if !rect.contains(pos) {
                    self.shift(dx, dy);
                    if self.editor.many.len() == 1
                        && let Some(&(target, _)) =
                            self.drop_targets.iter().find(|(_, r)| r.contains(pos))
                    {
                        self.transfer(ui.ctx(), Some(i), target)
                    }
                } else if (dx, dy) != (0, 0)
                    && self.editor.many.len() == 1
                    && !self.no_snap
                    && !ui.input(|i| i.modifiers.alt)
                    && matching::snap(
                        &mut self.book.active_mut().parts,
                        i,
                        (14. / self.zoom).clamp(3., 40.) as i32,
                    )
                {
                    self.status = "Edges snapped together".into()
                }
                self.editor.thumbs.clear()
            }
        }
        for (key, x, y) in [
            (Key::ArrowLeft, -1, 0),
            (Key::ArrowRight, 1, 0),
            (Key::ArrowUp, 0, -1),
            (Key::ArrowDown, 0, 1),
        ] {
            if ui.input(|input| input.key_pressed(key)) {
                self.shift(x, y);
                self.editor.thumbs.clear()
            }
        }
    }
}
