#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod assist;
mod background;
mod book;
mod editor;
mod enhance;
mod flatten;
mod input;
mod jobs;
mod project;
use jobs::{Job, progress};
mod matching;
mod paper;
mod pdf;
mod puzzle;
mod seam;

#[test]
fn sample() {
    let src = image::load_from_memory(include_bytes!("../sample.png"))
        .unwrap()
        .into_rgba8();
    let mut p = paper::split(&src, 14).unwrap();
    assert_eq!(p.len(), 4);
    matching::arrange(&mut p, Mode::Fixed).unwrap();
    let page = paper::join(&p, false).unwrap();
    assert_eq!(page.pixels().filter(|c| c.0 == [255; 4]).count(), 2);
    assert_eq!(
        page.pixels().filter(|c| c[0] < 100).count(),
        src.pixels().filter(|c| c[0] < 100 && c[0] != 23).count()
    );
    assert_eq!(page.dimensions(), (680, 460));
}

use book::Book;
use eframe::egui::{self, *};
use image::RgbaImage;
use matching::Mode;
use paper::Piece;
use std::path::PathBuf;

#[derive(Default, Clone)]
struct Desk {
    enhancement: enhance::Options,
    editor: editor::Editor,
    undo: Vec<project::State>,
    redo: Vec<project::State>,
    drag_before: Option<project::State>,
    locks: std::collections::BTreeSet<usize>,
    project: bool,
    no_snap: bool,
    show_gaps: bool,
    cancel: bool,
    source: Option<PathBuf>,
    path: PathBuf,
    threshold: u8,
    transparent: bool,
    repair: bool,
    mode: Mode,
    preview: bool,
    composite: Option<(TextureHandle, Rect)>,
    pending: Option<Job>,
    corners: Option<flatten::Corners>,
    correction: Option<(TextureHandle, flatten::Corners)>,
    zoom_factor: Option<f32>,
    read_zoom: bool,
    pan: bool,
    book: Book,
    drag_start: Option<(i32, i32)>,
    drop_targets: Vec<(usize, Rect)>,
    textures: Vec<TextureHandle>,
    selected: Option<usize>,
    status: String,
    zoom: f32,
    offset: Vec2,
    fit: bool,
}
fn texture(ctx: &Context, img: &RgbaImage) -> TextureHandle {
    ctx.load_texture(
        "paper",
        ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img),
        TextureOptions::LINEAR,
    )
}
impl Desk {
    fn detect(&mut self, ctx: &Context) {
        let mut before = None;
        let (parts, count) = match input::read_flat(
            self.source.as_deref(),
            self.threshold,
            self.corners.unwrap_or(flatten::FULL),
            &mut before,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.status = e;
                (vec![], 0)
            }
        };
        self.editor = editor::Editor {
            brush: 10.,
            ..Default::default()
        };
        self.undo.clear();
        self.redo.clear();
        self.locks.clear();
        self.drag_before = None;
        self.project = false;
        self.show_gaps = false;
        self.enhancement = Default::default();
        self.read_zoom = false;
        self.repair = true;
        self.book = Book::new(parts);
        if count > 0 {
            self.status = format!(
                "Files loaded  {}     •     Pieces detected  {}     •     Join to find pages",
                count,
                self.book.count()
            );
        }
        self.editor.before = before;
        self.refresh(ctx, false);
    }
    fn refresh(&mut self, ctx: &Context, preview: bool) {
        self.textures = self
            .book
            .active()
            .parts
            .iter()
            .map(|p| texture(ctx, &p.pixels))
            .collect();
        self.preview = preview;
        self.composite = None;
        self.clear_selection();
        self.editor.thumbs.clear();
        self.editor.compare = false;
        self.editor.tool = editor::Tool::Move;
        self.editor.brush = self.editor.brush.max(8.);
        self.fit = true;
    }
    fn load(&mut self, ctx: &Context, path: Option<PathBuf>) {
        self.threshold = 48;
        self.corners = None;
        self.correction = None;
        self.status = "Open an image or folder to start.".into();
        self.source = path;
        self.path = match &self.source {
            Some(p) if p.is_dir() => p.join("page.png"),
            Some(p) => p.clone(),
            None => PathBuf::new(),
        };
        self.detect(ctx);
    }
    fn align(&mut self, ctx: &Context, auto: bool) {
        if self
            .editor
            .groups
            .iter()
            .any(|g| self.book.active().ids.iter().any(|id| g.contains(id)))
        {
            self.status = "Ungroup pieces before rejoining.".into();
            return;
        }
        if self.pinned() {
            self.status = "Unlock this page’s pieces before rejoining.".into();
            return;
        }
        let mode = if auto { self.mode } else { Mode::Fixed };
        let initial = !self.book.grouped;
        if let Err(err) = self.book.join(mode) {
            self.status = err;
            return;
        }
        self.refresh(ctx, true);
        let singles = self
            .book
            .pages
            .iter()
            .filter(|p| p.parts.len() == 1)
            .count();
        self.status = if initial && self.book.pages.len() == 1 {
            format!("{} pieces on one page", self.book.count())
        } else if initial {
            format!(
                "{} pieces  •  {} pages  •  {} single-piece pages. Review the joins in Edit pieces.",
                self.book.count(),
                self.book.pages.len(),
                singles
            )
        } else {
            format!(
                "Page {}  •  {} pieces. Choose Edit pieces to adjust.",
                self.book.current + 1,
                self.book.active().parts.len()
            )
        };
    }
    fn rotate_page(&mut self, ctx: &Context) {
        if self.pinned() {
            self.status = "Unlock the pieces before rotating the page.".into();
            return;
        }
        self.book.active_mut().rotate();
        self.refresh(ctx, self.preview);
    }
    fn transfer(&mut self, ctx: &Context, piece: Option<usize>, target: usize) {
        if let Some(i) = piece
            && self
                .editor
                .groups
                .iter()
                .any(|g| g.contains(&self.book.active().ids[i]))
        {
            self.status = "Ungroup before moving a piece between pages.".into();
            return;
        }
        if piece.map_or_else(|| self.pinned(), |i| self.locked(i)) {
            self.status = "Unlock the piece before moving it.".into();
            return;
        }
        match self.book.transfer(piece, target) {
            Ok(()) => {
                self.refresh(ctx, false);
                self.status = format!(
                    "Page {}  •  {} pieces. Drag to adjust or join this page.",
                    self.book.current + 1,
                    self.book.active().parts.len()
                );
            }
            Err(err) => self.status = err,
        }
    }
    fn render(&self) -> Result<(RgbaImage, i32, i32), String> {
        enhance::render(
            self.book.active(),
            self.transparent,
            self.repair,
            self.enhancement,
        )
    }
    fn save_pdf(&mut self) {
        let dir = self
            .path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."));
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let name = (1..)
            .map(|n| format!("{stem}-pages-{n}.pdf"))
            .find(|s| !dir.join(s).exists())
            .unwrap();
        if let Some(mut path) = rfd::FileDialog::new()
            .set_directory(dir)
            .set_file_name(name)
            .add_filter("PDF document", &["pdf"])
            .save_file()
        {
            if !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
            {
                path.set_extension("pdf");
                if path.exists() {
                    self.status = "Choose a different PDF name.".into();
                    return;
                }
            }
            self.pending = Some(Job::Pdf(path));
        }
    }

    fn page_bar(&mut self, ui: &mut Ui) {
        self.drop_targets.clear();
        if !self.book.grouped {
            return;
        }
        let ctx = ui.ctx().clone();
        let active = self.book.current;
        let count = self.book.pages.len();
        if count == 1 {
            if !self.preview && self.book.active().parts.len() > 1 {
                ui.horizontal(|ui| {
                    ui.add_space(12.);
                    let r = ui.add_enabled(self.editor.many.len() == 1, Button::new("+ New page"));
                    self.drop_targets.push((1, r.rect));
                    if r.clicked()
                        && let Some(i) = self.selected
                    {
                        self.transfer(&ctx, Some(i), 1)
                    }
                });
            }
            return;
        }
        let mut switch = None;
        ui.horizontal(|ui| {
            ui.add_space(8.);
            if ui.add_enabled(active > 0, Button::new("◀")).clicked() {
                switch = Some(active - 1)
            }
            ui.label(RichText::new(format!("Page {} of {}", active + 1, count)).strong());
            if ui
                .add_enabled(active + 1 < count, Button::new("▶"))
                .clicked()
            {
                switch = Some(active + 1)
            }
            if count > 1 {
                ui.menu_button("Merge into…", |ui| {
                    ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                        for i in 0..count {
                            if i != active && ui.button(format!("Page {}", i + 1)).clicked() {
                                self.transfer(&ctx, None, i);
                                ui.close_menu();
                                break;
                            }
                        }
                    });
                });
            }
            if !self.preview
                && self.editor.many.len() == 1
                && let Some(piece) = self.selected
            {
                ui.menu_button("Move to…", |ui| {
                    ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                        if self.book.active().parts.len() > 1 && ui.button("New page").clicked() {
                            self.transfer(&ctx, Some(piece), count);
                            ui.close_menu();
                            return;
                        }
                        for i in 0..count {
                            if i != active && ui.button(format!("Page {}", i + 1)).clicked() {
                                self.transfer(&ctx, Some(piece), i);
                                ui.close_menu();
                                break;
                            }
                        }
                    });
                });
            }
        });
        let active = self.book.current;
        let n = self.book.pages.len();
        if self.editor.thumbs.len() != n {
            self.editor.thumbs = self
                .book
                .pages
                .iter()
                .map(|p| texture(&ctx, &editor::miniature(p, 96)))
                .collect()
        }
        ScrollArea::horizontal()
            .id_salt("pages")
            .max_height(66.)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(8.);
                    for i in 0..=n {
                        let new = i == n;
                        if new && (self.preview || self.book.active().parts.len() == 1) {
                            break;
                        }
                        let (label, hint) = if new {
                            (
                                "+ New page".into(),
                                "Select or drag a piece here to split the page.".into(),
                            )
                        } else {
                            let page = &self.book.pages[i];
                            let detail = if page.parts.len() == 1 {
                                format!("#{}", page.ids[0])
                            } else {
                                format!("{} pieces", page.parts.len())
                            };
                            (
                                format!("Page {}  ·  {detail}\n{}", i + 1, page.confidence()),
                                page.match_hint(),
                            )
                        };
                        let tab = if new {
                            Button::new(label)
                        } else {
                            let img = &self.editor.thumbs[i];
                            Button::image_and_text(
                                Image::new((img.id(), img.size_vec2() * 0.40)).max_height(38.),
                                label,
                            )
                        }
                        .min_size(vec2(130., 48.))
                        .selected(i == active);
                        let response = ui
                            .add_enabled(!new || self.editor.many.len() == 1, tab)
                            .on_hover_text(hint);
                        if i != active {
                            let r = response.rect.intersect(ui.clip_rect());
                            self.drop_targets.push((i, r));
                            if self.drag_start.is_some()
                                && ctx.pointer_latest_pos().is_some_and(|pos| r.contains(pos))
                            {
                                ui.painter().rect_stroke(
                                    r,
                                    3.,
                                    (2., Color32::WHITE),
                                    StrokeKind::Inside,
                                );
                            }
                        }
                        if response.clicked() {
                            if new {
                                if let Some(piece) = self.selected {
                                    self.transfer(&ctx, Some(piece), n);
                                }
                            } else {
                                switch = Some(i);
                            }
                        }
                        if i == active && self.fit {
                            response.scroll_to_me(Some(Align::Center));
                        }
                    }
                });
            });
        if let Some(i) = switch
            && i != active
            && i < self.book.pages.len()
        {
            self.book.current = i;
            self.refresh(&ctx, self.preview);
            self.status = format!(
                "Page {} of {}  •  {} pieces",
                i + 1,
                self.book.pages.len(),
                self.book.active().parts.len()
            );
        }
        ui.separator();
    }
    fn save_as(&mut self) {
        let directory = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("."));
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let name = (1..)
            .map(|n| format!("{stem}-joined-{n}.png"))
            .find(|s| !directory.join(s).exists())
            .unwrap();
        if let Some(dest) = rfd::FileDialog::new()
            .set_directory(directory)
            .set_file_name(name)
            .add_filter("PNG image", &["png"])
            .save_file()
        {
            let dest = if dest
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png"))
            {
                dest
            } else {
                let dest = dest.with_extension("png");
                if dest.exists() {
                    self.status = "This PNG already exists. Choose a different name.".into();
                    return;
                }
                dest
            };
            if self
                .source
                .as_ref()
                .is_some_and(|p| p.is_file() && p.canonicalize().ok() == dest.canonicalize().ok())
            {
                self.status = "Choose a new name to preserve the source photo.".into();
                return;
            }
            self.pending = Some(Job::Png(dest));
        }
    }
    fn export_png(&self, dest: &std::path::Path) -> Result<(), String> {
        self.render()?
            .0
            .save_with_format(dest, image::ImageFormat::Png)
            .map_err(|e| e.to_string())
    }
    fn turn(&mut self, ctx: &Context, i: usize, d: i32) {
        if self.locked(i) {
            return;
        }
        let page = self.book.active_mut();
        page.angles[i] = (page.angles[i] + d).rem_euclid(360);
        let p = &mut page.parts[i];
        let img = paper::rotate(&page.originals[i], page.angles[i]);
        p.x += p.pixels.width() as i32 / 2 - img.width() as i32 / 2;
        p.y += p.pixels.height() as i32 / 2 - img.height() as i32 / 2;
        self.textures[i] = texture(ctx, &img);
        p.pixels = img;
        self.editor.thumbs.clear();
    }
    fn make_preview(&mut self, ctx: &Context) {
        let result = if self.show_gaps {
            paper::compose(&self.book.active().parts, true, false)
        } else {
            self.render()
        };
        match result {
            Ok((mut img, x, y)) => {
                if self.show_gaps {
                    let n = assist::gaps(&mut img);
                    self.status = format!("{n} possible missing areas in amber. Preview only.");
                    if !self.transparent {
                        for p in img.pixels_mut() {
                            if p[3] == 0 {
                                *p = image::Rgba([255; 4])
                            }
                        }
                    }
                }
                let factor = if self.show_gaps {
                    1.
                } else {
                    self.enhancement.scale as f32
                };
                let b = Rect::from_min_size(
                    pos2(x as f32, y as f32),
                    vec2(img.width() as f32, img.height() as f32) / factor,
                );
                let max = ctx.input(|i| i.max_texture_side) as u32;
                let img = if img.width().max(img.height()) > max {
                    image::DynamicImage::ImageRgba8(img)
                        .thumbnail(max, max)
                        .into_rgba8()
                } else {
                    img
                };
                self.composite = Some((texture(ctx, &img), b));
            }
            Err(e) => {
                self.status = e;
                self.preview = false
            }
        }
    }
    fn canvas(&mut self, ui: &mut Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        if self.book.active().parts.is_empty() {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Drop an image or folder here",
                FontId::proportional(26.),
                Color32::WHITE,
            );
            return;
        }
        if self.preview && self.composite.is_none() && self.pending.is_none() && ui.is_enabled() {
            self.pending = Some(Job::Preview);
        }
        if self.fit {
            let mut bounds = Rect::NOTHING;
            for p in &self.book.active().parts {
                bounds = bounds.union(piece_rect(p))
            }
            if let Some((_, r)) = &self.composite
                && self.preview
            {
                bounds = *r
            }
            let scale = rect.size() / bounds.size();
            self.zoom = scale.x.min(scale.y) * 0.92;
            self.offset = rect.size() / 2. - bounds.center().to_vec2() * self.zoom;
            self.fit = false;
        }
        if !self.preview || self.enhancement.text != enhance::Text::Read {
            self.read_zoom = false;
        } else if self.read_zoom && self.composite.is_some() {
            self.zoom_factor = Some((4. / self.zoom).max(1.));
            self.read_zoom = false;
        }
        if let Some(factor) = self.zoom_factor.take() {
            let z = (self.zoom * factor).clamp(0.01, 12.);
            self.offset += (rect.size() / 2. - self.offset) * (1. - z / self.zoom);
            self.zoom = z;
        }
        let hand = self.preview || self.pan;
        if hand && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab)
        }
        if response.dragged_by(PointerButton::Secondary)
            || response.dragged_by(PointerButton::Middle)
            || (response.dragged_by(PointerButton::Primary)
                && (hand || (self.editor.tool == editor::Tool::Move && self.drag_start.is_none())))
        {
            self.offset += response.drag_delta()
        }
        if let Some(pos) = response.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            let zoom = (self.zoom * (scroll * 0.004).exp()).clamp(0.01, 12.);
            self.offset += (pos - rect.min - self.offset) * (1. - zoom / self.zoom);
            self.zoom = zoom;
        }
        let origin = rect.min + self.offset;
        if self.preview
            && let Some((texture, b)) = &self.composite
        {
            let r = Rect::from_min_size(origin + b.min.to_vec2() * self.zoom, b.size() * self.zoom);
            painter.image(
                texture.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            return;
        }
        self.composite = None;
        if !hand && ui.is_enabled() {
            self.interact(ui, &response, origin);
        }
        for (i, p) in self.book.active().parts.iter().enumerate() {
            let b = piece_rect(p);
            let r = Rect::from_min_size(origin + b.min.to_vec2() * self.zoom, b.size() * self.zoom);
            painter.image(
                self.textures[i].id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            if self.locked(i) {
                painter.rect_stroke(r, 1., (1., Color32::GRAY), StrokeKind::Inside);
            }
            if self.editor.many.contains(&i) {
                painter.rect_stroke(r.expand(2.), 1., (2., Color32::WHITE), StrokeKind::Outside);
            }
        }
    }
}
fn piece_rect(p: &Piece) -> Rect {
    Rect::from_min_size(
        pos2(p.x as f32, p.y as f32),
        vec2(p.pixels.width() as f32, p.pixels.height() as f32),
    )
}
fn fullscreen(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(
        !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)),
    ))
}
fn app_icon() -> RgbaImage {
    image::load_from_memory(include_bytes!(concat!(env!("OUT_DIR"), "/icon.png")))
        .unwrap()
        .into_rgba8()
}

fn section(ui: &mut Ui, label: &str) {
    ui.add_space(4.);
    ui.label(
        RichText::new(label)
            .size(12.)
            .strong()
            .color(Color32::LIGHT_GRAY),
    );
}
impl Desk {
    fn show(&mut self, ctx: &Context, processing: Option<(&str, usize)>) {
        let busy = processing.is_some();
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            fullscreen(ctx);
            self.fit = true
        }
        if let Some((img, mut corners)) = self.correction.take() {
            let mut keep = true;
            TopBottomPanel::top("flatten").show(ctx,|ui|{
                ui.label("Check the four corners around a rectangular area. Leave a clear border around all pieces.");
                ui.horizontal(|ui|{
                    if ui.add_enabled(flatten::valid(corners),Button::new("Apply and detect again")).clicked(){
                        self.pending=Some(Job::Flatten(corners));keep=false;
                    }
                    if ui.button("Reset corners").clicked(){corners=flatten::FULL}
                    if ui.button("Cancel").clicked(){keep=false}
                    ui.label("Applying replaces current pages and edits.");
                });
            });
            CentralPanel::default().show(ctx, |ui| flatten::editor(ui, &img, &mut corners));
            if keep {
                self.correction = Some((img, corners))
            }
            return;
        }
        if !busy
            && let Some(path) =
                ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
        {
            self.pending = Some(Job::Load(path))
        }

        TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(27, 27, 27))
                    .inner_margin(Margin::symmetric(18, 12)),
            )
            .show(ctx, |ui| {
                if busy {
                    ui.disable()
                }
                ui.horizontal_centered(|ui| {
                    ui.set_height(38.);
                    ui.menu_button("Project", |ui| {
                        if let Some(p) = jobs::recovery().filter(|p| p.is_file())
                            && ui.button("Recover autosave").clicked()
                        {
                            self.pending = Some(Job::Open(p));
                            ui.close_menu()
                        }
                        if ui.button("Open project…").clicked() {
                            if let Some(p) = rfd::FileDialog::new()
                                .add_filter("ReStitch", &["restitch", "shreader"])
                                .pick_file()
                            {
                                self.pending = Some(Job::Open(p))
                            }
                            ui.close_menu()
                        }
                        if ui
                            .add_enabled(self.book.count() > 0, Button::new("Save project as…"))
                            .clicked()
                        {
                            if let Some(mut p) = rfd::FileDialog::new()
                                .add_filter("ReStitch", &["restitch"])
                                .set_file_name("Pages.restitch")
                                .save_file()
                            {
                                if !p
                                    .extension()
                                    .is_some_and(|e| e.eq_ignore_ascii_case("restitch"))
                                {
                                    p.set_extension("restitch");
                                    if p.exists() {
                                        self.status = "Choose another project name.".into();
                                        return;
                                    }
                                }
                                self.pending = Some(Job::Save(p))
                            }
                            ui.close_menu()
                        }
                    });
                    ui.menu_button("Edit", |ui| {
                        if ui.button("Full screen    F11").clicked() {
                            fullscreen(ctx);
                            ui.close_menu()
                        }
                        for (back, label) in [(true, "Undo     Ctrl+Z"), (false, "Redo     Ctrl+Y")]
                        {
                            if ui
                                .add_enabled(
                                    if back {
                                        !self.undo.is_empty()
                                    } else {
                                        !self.redo.is_empty()
                                    },
                                    Button::new(label),
                                )
                                .clicked()
                            {
                                self.history(ctx, back);
                                ui.close_menu()
                            }
                        }
                        ui.separator();
                        let mut snap = !self.no_snap;
                        ui.checkbox(&mut snap, "Magnetic snap")
                            .on_hover_text("Hold Alt when releasing a piece to bypass snapping.");
                        self.no_snap = !snap;
                        if ui
                            .add_enabled(
                                self.book.count() > 0,
                                Checkbox::new(&mut self.show_gaps, "Show possible gaps"),
                            )
                            .changed()
                        {
                            self.preview = true;
                            self.composite = None;
                            ui.close_menu()
                        }
                        if ui
                            .add_enabled(
                                self.source.as_ref().is_some_and(|p| p.is_file()) && !self.project,
                                Button::new("Auto perspective"),
                            )
                            .clicked()
                        {
                            self.pending = Some(Job::Auto);
                            ui.close_menu()
                        }
                    });
                    if ui.button("Open image").clicked()
                        && let Some(p) = rfd::FileDialog::new()
                            .add_filter("Image", input::EXTENSIONS)
                            .pick_file()
                    {
                        self.pending = Some(Job::Load(p))
                    }
                    if ui.button("Open folder").clicked()
                        && let Some(p) = rfd::FileDialog::new().pick_folder()
                    {
                        self.pending = Some(Job::Load(p))
                    }
                    if ui
                        .add_enabled(
                            !self.project && self.source.as_ref().is_some_and(|p| p.is_file()),
                            Button::new(if self.corners.is_some() {
                                "Edit perspective"
                            } else {
                                "Flatten"
                            }),
                        )
                        .on_disabled_hover_text("Open one photo to adjust its corners.")
                        .clicked()
                    {
                        self.pending = Some(Job::Corners)
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let save = Button::new(
                            RichText::new("Save page PNG…")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_gray(82))
                        .min_size(vec2(134., 36.));
                        if ui
                            .add_enabled(!self.book.active().parts.is_empty(), save)
                            .clicked()
                        {
                            self.save_as()
                        }
                        if ui
                            .add_enabled(
                                self.book.grouped,
                                Button::new("Save all PDF…").min_size(vec2(125., 36.)),
                            )
                            .on_disabled_hover_text("Join pieces first to identify pages.")
                            .on_hover_text("Save all pages in order on white backgrounds.")
                            .clicked()
                        {
                            self.save_pdf()
                        }
                    });
                });
            });
        TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(27, 27, 27))
                    .inner_margin(Margin::symmetric(16, 8)),
            )
            .show(ctx, |ui| {
                if let Some((label, amount)) = processing {
                    ui.horizontal(|ui| {
                        if !label.starts_with("Saving")
                            && (ui.small_button("Cancel").clicked()
                                || ui.input(|i| i.key_pressed(Key::Escape)))
                        {
                            self.cancel = true;
                        }
                        ui.add(Spinner::new().size(14.));
                        ui.label(RichText::new(label).size(13.));
                        ui.add(
                            ProgressBar::new((amount as f32 / 100.).max(0.08))
                                .desired_height(6.)
                                .animate(true)
                                .fill(Color32::LIGHT_GRAY),
                        );
                    });
                } else {
                    ui.label(RichText::new(&self.status).size(13.));
                }
            });
        if !(ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) && self.preview) {
            SidePanel::left("tools").resizable(false).exact_width(272.).frame(egui::Frame::new().fill(Color32::from_rgb(27,27,27)).inner_margin(18)).show(ctx,|ui|{
            if busy{ui.disable()}
            ui.vertical(|ui|{
                ui.spacing_mut().item_spacing.y=if ui.available_height()<550.{4.}else{8.};

                let name=self.source.as_ref().and_then(|p|p.file_name()).unwrap_or_default().to_string_lossy();
                let name=if name.is_empty(){"No file selected"}else{&name};
                ui.add(Label::new(RichText::new(name).size(16.).strong()).truncate()).on_hover_text(name);
                if self.book.grouped && self.book.pages.len()==1{
                    let page=self.book.active();
                    ui.label(format!("{} pieces  |  {}",self.book.count(),page.confidence())).on_hover_text(page.match_hint());
                }else{ui.label(format!("{} pieces detected",self.book.count()));}
                ui.separator();
                if self.source.is_none(){return}
                if !self.project{ui.menu_button("Background settings",|ui|{
                ui.set_width(226.);

                ui.label("Color tolerance");
                ui.spacing_mut().slider_width=ui.available_width()-55.;
                ui.add(Slider::new(&mut self.threshold,1..=200));
                if ui.add_sized([ui.available_width(),32.],Button::new("Detect again and reset")).on_hover_text("Start over from the original input. Clears all pages and edits.").clicked(){self.pending=Some(Job::Detect);ui.close_menu()}
                });}
                ui.separator();
                section(ui,"ASSEMBLY");
                ui.horizontal(|ui|{
                    ui.selectable_value(&mut self.mode,Mode::Auto,"Auto").on_hover_text("Choose a matching method from the detected pieces.");
                    ui.selectable_value(&mut self.mode,Mode::Print,"Print").on_hover_text("Align printed lines and compare colors and outlines.");
                    ui.selectable_value(&mut self.mode,Mode::Outline,"Outline").on_hover_text("Use the edges for pages with little or no text.");
                });
                let hint=if !self.book.grouped {"Join to find pages. Each unmatched piece gets its own page."}
                    else {"Joining affects this page only. In Edit pieces, drag a piece onto another page or + New page."};

                ui.add_enabled_ui(!self.book.grouped || self.book.active().parts.len()>1,|ui|{
                let join=Button::new(RichText::new("Auto-rotate and join").size(18.).strong().color(Color32::WHITE)).fill(Color32::from_gray(92)).corner_radius(9.);
                if ui.add_sized([ui.available_width(),52.],join).on_hover_text(hint).clicked(){self.pending=Some(Job::Join(true))}
                if ui.add_sized([ui.available_width(),34.],Button::new("Join without rotating")).clicked(){self.pending=Some(Job::Join(false))}
                });
                if ui.add_sized([ui.available_width(),34.],Button::new("Rotate page 90°")).clicked(){self.rotate_page(ctx)}
                if !self.preview && self.editor.many.len()==1 && let Some(i)=self.selected{
                    ui.horizontal(|ui|{
                        let id=self.book.active().ids[i];
                        ui.label(format!("Piece {id}    {}°",self.book.active().angles[i]));
                        if ui.button(if self.locked(i){"Unlock"}else{"Lock"}).clicked() && !self.locks.remove(&id){self.locks.insert(id);}
                    });
                    ui.horizontal(|ui|{
                        for deg in [-90,-1,1,90]{
                            if ui.add_enabled(!self.locked(i),Button::new(format!("{deg:+}°"))).clicked(){self.turn(ctx,i,deg)}
                        }
                    });
                }
                ui.separator();
                section(ui,"FINISH");
                let previous=self.enhancement;
                ui.horizontal(|ui|{
                    ui.label("Upscale");
                    for scale in [1,2,4]{
                        ui.selectable_value(&mut self.enhancement.scale,scale,format!("{scale}×"));
                    }
                });
                ui.horizontal(|ui|{
                    ui.label("Text");
                    ui.selectable_value(&mut self.enhancement.text,enhance::Text::Off,"Off");
                    ui.selectable_value(&mut self.enhancement.text,enhance::Text::Clean,"Clean").on_hover_text("Lighten paper and keep color in preview and export.");
                    if ui.selectable_value(&mut self.enhancement.text,enhance::Text::Read,"Read").on_hover_text("High-contrast grayscale for faint print. Applies to Preview, PNG and PDF. Click to zoom in.").clicked(){
                        self.read_zoom=true;
                        self.preview=true;
                        if self.show_gaps{self.show_gaps=false;self.composite=None;}
                    }
                });
                if self.enhancement!=previous{
                    self.show_gaps=false;
                    self.preview=true;
                    self.composite=None;
                }

                let change=ui.checkbox(&mut self.repair,"Close narrow gaps").on_hover_text("Uses nearby pixels to blend torn edges.").changed();
                if ui.checkbox(&mut self.transparent,"Transparent background").changed() || change{
                    self.preview=true;
                    self.composite=None;
                }
                ui.add_space(6.);
            });
        });
        }
        CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_gray(16)))
            .show(ctx, |ui| {
                if busy {
                    ui.disable()
                }
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 52.),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add_space(14.);
                        if ui
                            .selectable_value(&mut self.preview, false, "Edit pieces")
                            .clicked()
                        {
                            self.editor.compare = false;
                            self.fit = true
                        }
                        if ui
                            .selectable_value(&mut self.preview, true, "Preview")
                            .clicked()
                        {
                            self.fit = true
                        }
                        if self.editor.before.is_some()
                            && ui
                                .toggle_value(&mut self.editor.compare, "Compare")
                                .clicked()
                        {
                            self.preview = true;
                            self.fit = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(12.);
                            if ui.button("+").clicked() {
                                self.zoom_factor = Some(1.25)
                            }
                            if ui.button("-").clicked() {
                                self.zoom_factor = Some(0.8)
                            }
                            if !self.preview {
                                ui.toggle_value(&mut self.pan, "Pan");
                            }
                            if ui.button("Fit view").clicked() {
                                self.fit = true
                            }
                            ui.label(format!("{:.0}%", self.zoom * 100.));
                        });
                    },
                );
                if !self.preview && self.book.count() > 0 {
                    self.tools(ui)
                }
                self.page_bar(ui);
                if self.editor.compare
                    && let Some(img) = &self.editor.before
                {
                    let thumb = self
                        .editor
                        .original
                        .get_or_insert_with(|| texture(ctx, img))
                        .clone();
                    ui.columns(2, |cols| {
                        cols[0].label("Before");
                        let size = thumb.size_vec2();
                        let ratio = cols[0].available_size() / size;
                        cols[0].image((thumb.id(), size * ratio.x.min(ratio.y)));
                        cols[1].label("After");
                        self.canvas(&mut cols[1]);
                    });
                } else {
                    self.canvas(ui)
                }
            });
    }
}
fn main() -> eframe::Result {
    let icon = IconData {
        rgba: app_icon().into_raw(),
        width: 256,
        height: 256,
    };
    eframe::run_native(
        "ReStitch",
        eframe::NativeOptions {
            viewport: ViewportBuilder::default()
                .with_icon(icon)
                .with_title("ReStitch 1.1.1 — Paper Reconstruction")
                .with_inner_size([1200., 850.])
                .with_min_inner_size([870., 660.])
                .with_drag_and_drop(true),
            ..Default::default()
        },
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(Visuals::dark());
            cc.egui_ctx.style_mut(|style| {
                style.spacing.button_padding = vec2(10., 7.);
                style.spacing.interact_size.y = 25.;
                style.visuals.selection.bg_fill = Color32::from_gray(80);
                style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(60, 60, 60);
                style.visuals.override_text_color = Some(Color32::from_rgb(212, 212, 212));
                for t in [TextStyle::Body, TextStyle::Button] {
                    style.text_styles.insert(t, FontId::proportional(14.));
                }
            });
            Ok(Box::new(jobs::App::new()))
        }),
    )
}

#[test]
fn mixed_folder() {
    let dir = std::env::temp_dir().join(format!(
        "restitch-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let (pieces, _) = input::read(
        Some(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/sample.png"
        ))),
        14,
    )
    .unwrap();
    let ctx = Context::default();
    let mut desk = Desk::default();
    for angles in [[0, 90, 180, 270], [17, 135, 212, 296]] {
        for (i, (p, d)) in pieces.iter().zip(angles).enumerate() {
            let img = paper::rotate(&p.pixels, d);
            let mut mat = RgbaImage::new(img.width() + 20, img.height() + 20);
            image::imageops::overlay(&mut mat, &img, 10, 10);
            mat.save(dir.join(format!("{i}.png"))).unwrap();
        }
        desk.load(&ctx, Some(dir.clone()));
        assert_eq!(desk.book.active().parts.len(), 4, "{}", desk.status);
        desk.align(&ctx, true);
        let page = paper::join(&desk.book.active().parts, false).unwrap();
        println!(
            "angles {:?}, size {:?}",
            desk.book.active().angles,
            page.dimensions()
        );
        for (d, a) in angles.iter().zip(&desk.book.active().angles) {
            assert!((d + a + 180).rem_euclid(360).abs_diff(180) <= 1);
        }
        let count = page.pixels().filter(|p| p.0 != [255; 4]).count();
        assert!(count > 680 * 460 * 98 / 100);
        desk.rotate_page(&ctx);
        assert!(
            paper::join(&desk.book.active().parts, false).unwrap()
                == image::imageops::rotate90(&page)
        );
    }
    desk.export_png(&dir.join("page-joined-1.png")).unwrap();
    assert_eq!(input::read(Some(&dir), 48).unwrap().1, 4);
    for file in ["0.png", "1.png", "2.png", "3.png", "page-joined-1.png"] {
        std::fs::remove_file(dir.join(file)).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn one_photo_with_mixed_angles() {
    let (pieces, _) = input::read(
        Some(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/sample.png"
        ))),
        14,
    )
    .unwrap();
    let mut mat = RgbaImage::from_pixel(1000, 1000, image::Rgba([0, 70, 180, 255]));
    for (i, (piece, angle)) in pieces.iter().zip([17, 135, 212, 296]).enumerate() {
        let img = paper::rotate(&piece.pixels, angle);
        image::imageops::overlay(
            &mut mat,
            &img,
            20 + (i % 2) as i64 * 500,
            20 + (i / 2) as i64 * 500,
        );
    }
    let path = std::env::temp_dir().join(format!(
        "mixed-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    mat.save(&path).unwrap();
    let ctx = Context::default();
    let mut desk = Desk::default();
    desk.load(&ctx, Some(path.clone()));
    std::fs::remove_file(path).unwrap();
    assert_eq!(desk.book.active().parts.len(), 4);
    desk.align(&ctx, true);
    let first = desk.render().unwrap().0;
    desk.align(&ctx, false);
    assert!(first == desk.render().unwrap().0);
    desk.align(&ctx, true);
    assert!(first == desk.render().unwrap().0);
    desk.turn(&ctx, 0, 37);
    desk.align(&ctx, true);
    assert!(first == desk.render().unwrap().0);
    let page = paper::join(&desk.book.active().parts, false).unwrap();
    println!("{:?} {:?}", desk.book.active().angles, page.dimensions());
    assert!(page.width().abs_diff(680) <= 3 && page.height().abs_diff(460) <= 3);
}

#[test]
fn textured_table() {
    let mut mat = RgbaImage::from_fn(480, 640, |x, y| {
        let v = ((y * 13) % 24 + x / 6) as u8;
        image::Rgba([60 + v, 30 + v, 12 + v, 255])
    });
    for i in 0..6 {
        for y in 0..130 {
            for x in 0..140 {
                let shade = if (61..66).contains(&y) {
                    [58, 31, 17, 255]
                } else {
                    [225, 220, 211, 255]
                };
                mat.put_pixel(
                    40 + i % 2 * 220 + x,
                    50 + i / 2 * 190 + y,
                    image::Rgba(shade),
                );
            }
        }
    }
    let parts = paper::split(&mat, 48).unwrap();
    assert_eq!(parts.len(), 6);
    let cutouts = paper::join(&parts, true).unwrap();
    assert_eq!(cutouts.get_pixel(160, 80)[3], 0);
    assert_eq!(cutouts.get_pixel(50, 63)[3], 255);
}

#[test]
#[ignore = "requires RESTITCH_PHOTO pointing to the six-piece newspaper fixture"]
fn check_photo() {
    let path = std::env::var("RESTITCH_PHOTO").unwrap();
    let ctx = Context::default();
    let mut app = Desk::default();
    app.load(&ctx, Some(path.into()));
    assert_eq!(app.book.active().parts.len(), 6, "{}", app.status);
    paper::join(&app.book.active().parts, true)
        .unwrap()
        .save("target/cutouts.png")
        .unwrap();
    app.align(&ctx, true);
    assert_eq!(app.book.pages.len(), 1);
    let first = app.render().unwrap().0;
    let initial_angles = app.book.active().angles.clone();
    app.align(&ctx, false);
    assert_eq!(initial_angles, app.book.active().angles);
    let middle = app.render().unwrap().0;
    app.align(&ctx, true);
    let result = app.render().unwrap().0;
    assert!(first == result, "Auto join changed after switching modes");
    assert!(
        first == middle,
        "Fixed-angle join displaced the aligned pieces"
    );
    assert!((500..550).contains(&result.width()) && (840..890).contains(&result.height()));
    result.save("target/newspaper.png").unwrap();

    app.transparent = true;
    let page = app.render().unwrap().0;
    app.export_png(std::path::Path::new("target/newspaper-transparent.png"))
        .unwrap();
    assert!(
        image::open("target/newspaper-transparent.png")
            .unwrap()
            .into_rgba8()
            == page
    );
    // Flood the outside of the paper and count any remaining enclosed gaps.
    let w = page.width() as usize + 2;
    let mut clear = vec![true; w * (page.height() as usize + 2)];
    for (x, y, c) in page.enumerate_pixels() {
        clear[(y as usize + 1) * w + x as usize + 1] = c[3] == 0
    }
    let mut stack = vec![0usize];
    while let Some(i) = stack.pop() {
        if !clear[i] {
            continue;
        }
        clear[i] = false;
        for j in [i.saturating_sub(1), i + 1, i.saturating_sub(w), i + w] {
            if j < clear.len() && clear[j] {
                stack.push(j)
            }
        }
    }
    assert_eq!(clear.iter().filter(|x| **x).count(), 0);
}

#[test]
fn startup_is_empty() {
    let mut desk = Desk::default();
    desk.load(&Context::default(), None);
    assert!(
        desk.book.active().parts.is_empty()
            && desk.source.is_none()
            && desk.book.active().originals.is_empty()
    );
}

#[test]
#[ignore = "requires RESTITCH_NEW pointing to the 13-piece phone photo"]
fn phone() {
    let mut desk = Desk::default();
    let ctx = Context::default();
    desk.load(&ctx, Some(std::env::var_os("RESTITCH_NEW").unwrap().into()));
    assert_eq!(desk.book.active().parts.len(), 13, "{}", desk.status);
    paper::join(&desk.book.active().parts, true)
        .unwrap()
        .save("target/phone-cutouts.png")
        .unwrap();
    desk.align(&ctx, true);
    assert_eq!(desk.book.pages.len(), 1);
    assert!(desk.preview, "{}", desk.status);
    let image = desk.render().unwrap().0;
    let (w, h) = image.dimensions();
    assert!(w < h && (0.54..0.68).contains(&(w as f32 / h as f32)));
    let options = enhance::Options {
        scale: 2,
        text: enhance::Text::Clean,
    };
    desk.enhancement = options;
    desk.make_preview(&ctx);
    assert_eq!(
        desk.composite.as_ref().unwrap().1.size(),
        vec2(w as f32, h as f32)
    );
    let cleaned = desk.render().unwrap().0;
    assert_eq!(cleaned.dimensions(), (w * 2, h * 2));
    image::imageops::crop_imm(&cleaned, w * 14 / 10, h * 7 / 10, 540, 420)
        .to_image()
        .save("target/clean-preview.png")
        .unwrap();
    image::imageops::crop_imm(&image, w * 14 / 10 / 2, h * 7 / 10 / 2, 270, 210)
        .to_image()
        .save("target/original-preview.png")
        .unwrap();
    desk.enhancement = Default::default();
    // Masthead, QR, left headline and bottom photograph must keep their relative positions.
    let center = |i: usize| {
        let p = &desk.book.active().parts[i];
        (
            p.x + p.pixels.width() as i32 / 2,
            p.y + p.pixels.height() as i32 / 2,
        )
    };
    assert!(center(1).0 < center(0).0 && center(0).0 < center(3).0);
    assert!(center(4).0 < center(9).0 && center(9).0 < center(6).0);
    assert!(center(0).1 < center(9).1 && center(9).1 < center(12).1 && center(12).1 < center(7).1);
    image.save("target/phone-joined.png").unwrap();
    desk.transparent = true;
    let page = desk.render().unwrap().0;
    page.save("target/phone-transparent.png").unwrap();
    image::DynamicImage::ImageRgba8(page)
        .thumbnail(760, 960)
        .save("target/after.png")
        .unwrap();
    let first = desk.book.active().layout();
    desk.align(&ctx, false);
    desk.align(&ctx, true);
    assert_eq!(desk.book.active().layout(), first);
}

#[test]
fn extra_formats() {
    let img = image::RgbImage::from_fn(160, 160, |x, y| {
        if (20..140).contains(&x) && (20..140).contains(&y) {
            image::Rgb([240; 3])
        } else {
            image::Rgb([0, 50, 120])
        }
    });
    for ext in ["webp", "tiff", "bmp"] {
        let path =
            std::env::temp_dir().join(format!("restitch-format-{}.{}", std::process::id(), ext));
        img.save(&path).unwrap();
        let pieces = input::read(Some(&path), 48).unwrap().0;
        std::fs::remove_file(path).unwrap();
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].pixels.dimensions(), (120, 120));
    }
}

#[cfg(test)]
mod page_tests;
