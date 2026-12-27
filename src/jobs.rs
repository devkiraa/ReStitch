use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, atomic::AtomicBool};
thread_local! {static STOP:std::cell::RefCell<Arc<AtomicBool>>=std::cell::RefCell::new(Arc::default());}
pub fn cancelled() -> bool {
    STOP.with(|v| v.borrow().load(Ordering::Relaxed))
}
static DONE: AtomicUsize = AtomicUsize::new(0);
pub fn progress(i: usize, n: usize) {
    DONE.store(i * 100 / n.max(1), Ordering::Relaxed);
}
#[derive(Clone)]
pub enum Job {
    Save(PathBuf),
    Open(PathBuf),
    Auto,
    Load(PathBuf),
    Detect,
    Join(bool),
    Preview,
    Pdf(PathBuf),
    Png(PathBuf),
    Corners,
    Flatten(flatten::Corners),
}
impl Job {
    pub(super) fn run(self, d: &mut Desk, ctx: &Context) {
        match self {
            Self::Save(path) => {
                d.status = match project::save(d, &path) {
                    Ok(()) => format!("Saved {}", path.display()),
                    Err(e) => e.to_string(),
                }
            }
            Self::Open(path) => match project::open(&path, ctx) {
                Ok(new) => *d = new,
                Err(e) => d.status = e.to_string(),
            },
            Self::Load(p) => {
                if p.extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("restitch") || e.eq_ignore_ascii_case("shreader")
                }) {
                    Self::Open(p).run(d, ctx)
                } else {
                    d.load(ctx, Some(p))
                }
            }
            Self::Auto => match input::decode(d.source.as_ref().unwrap()) {
                Ok(img) => {
                    let img = img.thumbnail(1100, 1100).into_rgba8();
                    if let Some(c) = assist::perspective(&img) {
                        if d.book.grouped || !d.undo.is_empty() || !d.locks.is_empty() {
                            d.correction = Some((texture(ctx, &img), c));
                        } else {
                            Self::Flatten(c).run(d, ctx);
                        }
                    } else {
                        d.status = "No reliable rectangle. Adjust the corners manually.".into();
                        d.correction = Some((texture(ctx, &img), flatten::FULL))
                    }
                }
                Err(e) => d.status = e.to_string(),
            },
            Self::Detect => d.detect(ctx),
            Self::Join(auto) => {
                let before = d.state();
                d.align(ctx, auto);
                if cancelled() {
                    return;
                }
                d.record(before)
            }
            Self::Preview => d.make_preview(ctx),
            Self::Pdf(path) => {
                d.status = match pdf::encode(&d.book.pages, d.repair, d.enhancement)
                    .and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string()))
                {
                    Ok(()) => format!("Saved {} pages to {}", d.book.pages.len(), path.display()),
                    Err(e) => e,
                }
            }
            Self::Png(path) => {
                d.status = match d.export_png(&path) {
                    Ok(()) => format!("Saved {}", path.display()),
                    Err(e) => e,
                }
            }
            Self::Corners => match input::decode(d.source.as_ref().unwrap()) {
                Ok(img) => {
                    d.correction = Some((
                        texture(ctx, &img.thumbnail(2000, 2000).into_rgba8()),
                        d.corners.unwrap_or(flatten::FULL),
                    ))
                }
                Err(e) => d.status = e.to_string(),
            },
            Self::Flatten(c) => {
                let mut next = Desk {
                    source: d.source.clone(),
                    threshold: d.threshold,
                    corners: (c != flatten::FULL).then_some(c),
                    ..Default::default()
                };
                next.detect(ctx);
                if next.book.count() > 0 {
                    next.path = d.path.clone();
                    next.mode = d.mode;
                    next.transparent = d.transparent;
                    *d = next;
                } else {
                    d.status = next.status;
                }
            }
        }
        if d.preview && d.composite.is_none() && d.book.count() > 0 {
            progress(9, 10);
            d.make_preview(ctx)
        }
    }
}

pub fn recovery() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_STATE_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")))
        .map(|p| p.join("ReStitch").join("Recovery.restitch"))
}
pub(crate) fn save_recovery(d: &Desk, path: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    project::save(d, &tmp)?;
    std::fs::rename(tmp, path)
}
pub struct App {
    last: Option<project::State>,
    timer: std::time::Instant,
    writer: Option<std::thread::JoinHandle<std::io::Result<()>>>,
    stop: Arc<AtomicBool>,
    desk: Desk,
    task: Option<std::thread::JoinHandle<Desk>>,
    label: &'static str,
}
impl App {
    fn finish_ready(&mut self) {
        if self.task.as_ref().is_some_and(|t| t.is_finished()) {
            let result = self.task.take().unwrap().join();
            if self.stop.swap(false, Ordering::Relaxed) {
                self.desk.status = "Cancelled. Previous layout retained.".into();
                if self.desk.composite.is_none() {
                    self.desk.preview = false;
                }
                self.desk.cancel = false;
            } else {
                match result {
                    Ok(result) => self.desk = result,
                    Err(_) => {
                        self.desk.preview = false;
                        self.desk.status = "Processing failed. Previous layout retained.".into();
                    }
                }
            }
        }
    }
    pub fn new() -> Self {
        Self {
            last: None,
            timer: std::time::Instant::now(),
            writer: None,
            stop: Arc::default(),
            desk: Desk {
                status: "Open an image or folder to start.".into(),
                pending: std::env::args_os().nth(1).map(|p| Job::Load(p.into())),
                ..Default::default()
            },
            task: None,
            label: "",
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.finish_ready();
        if self.task.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(32));
            self.desk
                .show(ctx, Some((self.label, DONE.load(Ordering::Relaxed))));
            if self.desk.cancel {
                self.stop.store(true, Ordering::Relaxed);
                self.label = "Cancelling...";
            }
            return;
        }
        if self.writer.as_ref().is_some_and(|t| t.is_finished())
            && !matches!(self.writer.take().unwrap().join(), Ok(Ok(())))
        {
            self.last = None;
            self.desk.status = "Autosave failed. Save a project manually.".into();
        }
        if self.desk.book.count() > 0
            && self.desk.drag_start.is_none()
            && self.desk.editor.points.is_empty()
        {
            let period = std::time::Duration::from_secs(10);
            if self.timer.elapsed() >= period && self.writer.is_none() {
                self.timer = std::time::Instant::now();
                let state = self.desk.state();
                if self.last.as_ref() != Some(&state)
                    && let Some(path) = recovery()
                {
                    self.last = Some(state);
                    let copy = self.desk.clone();
                    self.writer = Some(std::thread::spawn(move || save_recovery(&copy, &path)));
                }
            }
            ctx.request_repaint_after(
                period
                    .saturating_sub(self.timer.elapsed())
                    .max(std::time::Duration::from_millis(250)),
            );
        }
        if self.desk.pending.is_none() {
            let d = &mut self.desk;
            if d.drag_start.is_none()
                && ctx.input(|i| {
                    i.modifiers.command && (i.key_pressed(Key::Z) || i.key_pressed(Key::Y))
                })
            {
                d.history(
                    ctx,
                    ctx.input(|i| i.key_pressed(Key::Z) && !i.modifiers.shift),
                );
            }
            let before = d.state();
            let depth = (d.undo.len(), d.redo.len());
            d.show(ctx, None);
            if d.drag_start.is_some() {
                d.drag_before.get_or_insert(before);
            } else if depth == (d.undo.len(), d.redo.len()) {
                let start = d.drag_before.take().unwrap_or(before);
                d.record(start)
            }
        }
        if let Some(job) = self.desk.pending.take() {
            self.label = match job {
                Job::Save(_) => "Saving project...",
                Job::Open(_) => "Opening project...",
                Job::Auto => "Finding perspective...",
                Job::Join(_) => "Matching pieces and assembling pages...",
                Job::Load(_) | Job::Detect => "Detecting pieces...",
                Job::Preview => "Rendering preview...",
                Job::Pdf(_) | Job::Png(_) => "Saving...",
                Job::Corners => "Opening original photo...",
                Job::Flatten(_) => "Correcting perspective and detecting pieces...",
            };
            progress(0, 1);
            let mut desk = self.desk.clone();
            ctx.request_repaint();
            let context = ctx.clone();
            let stop = self.stop.clone();
            self.task = Some(std::thread::spawn(move || {
                STOP.with(|v| v.replace(stop));
                job.run(&mut desk, &context);
                desk
            }));
        }
    }
}

#[test]
fn cancel_discards_worker_result() {
    let mut app = App::new();
    app.desk.status = "Before".into();
    app.desk.threshold = 47;
    let stop = app.stop.clone();
    app.task = Some(std::thread::spawn(move || {
        STOP.with(|v| v.replace(stop));
        while !cancelled() {
            std::thread::yield_now()
        }
        Desk {
            threshold: 92,
            ..Default::default()
        }
    }));
    app.stop.store(true, Ordering::Relaxed);
    while app.task.is_some() {
        app.finish_ready();
        std::thread::yield_now()
    }
    assert_eq!(app.desk.threshold, 47);
    assert!(app.desk.status.starts_with("Cancelled"));
    assert!(!app.stop.load(Ordering::Relaxed));
}
