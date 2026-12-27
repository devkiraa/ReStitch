use super::*;
use book::Page;
use std::collections::BTreeSet;
use std::io::{Read, Write};

#[derive(Clone, PartialEq)]
pub struct State {
    enhancement: crate::enhance::Options,
    pages: Vec<Vec<[i32; 4]>>,
    groups: Vec<BTreeSet<usize>>,
    images: Vec<(std::sync::Arc<RgbaImage>, bool)>,
    confidence: Vec<Option<f64>>,
    joined: Vec<bool>,
    current: usize,
    grouped: bool,
    locks: BTreeSet<usize>,
    repair: bool,
    transparent: bool,
}
impl Desk {
    pub fn state(&self) -> State {
        State {
            enhancement: self.enhancement,
            groups: self.editor.groups.clone(),
            images: self
                .book
                .pages
                .iter()
                .flat_map(|p| {
                    p.originals
                        .iter()
                        .cloned()
                        .zip(p.parts.iter().map(|p| p.textured))
                })
                .collect(),
            pages: self
                .book
                .pages
                .iter()
                .map(|p| {
                    p.ids
                        .iter()
                        .zip(p.layout())
                        .map(|(&id, (x, y, a))| [id as i32, x, y, a])
                        .collect()
                })
                .collect(),
            confidence: self.book.pages.iter().map(|p| p.strength).collect(),
            joined: self
                .book
                .pages
                .iter()
                .map(|p| p.joined_layout.as_ref() == Some(&p.layout()))
                .collect(),
            current: self.book.current,
            grouped: self.book.grouped,
            locks: self.locks.clone(),
            repair: self.repair,
            transparent: self.transparent,
        }
    }
    pub fn record(&mut self, before: State) {
        let mut after = self.state();
        after.current = before.current;
        if before != after {
            if self.undo.len() >= 60 {
                self.undo.remove(0);
            }
            self.undo.push(before);
            self.redo.clear();
        }
    }
    pub fn history(&mut self, ctx: &Context, back: bool) {
        let Some(s) = (if back {
            self.undo.pop()
        } else {
            self.redo.pop()
        }) else {
            return;
        };
        let now = self.state();
        if back {
            self.redo.push(now)
        } else {
            self.undo.push(now)
        }
        self.book.pages.clear();
        self.editor.groups = s.groups;
        let mut originals = s.images.into_iter();
        for (k, items) in s.pages.iter().enumerate() {
            let mut page = Page {
                strength: s.confidence[k],
                ..Default::default()
            };
            for &[id, x, y, a] in items {
                let (img, textured) = originals.next().unwrap();
                page.parts.push(Piece {
                    pixels: paper::rotate(&img, a),
                    textured,
                    x,
                    y,
                });
                page.originals.push(img);
                page.angles.push(a);
                page.ids.push(id as usize);
            }
            if s.joined[k] {
                page.joined_layout = Some(page.layout())
            }
            self.book.pages.push(page);
        }
        self.book.current = s.current;
        self.book.grouped = s.grouped;
        self.locks = s.locks;
        self.enhancement = s.enhancement;
        self.repair = s.repair;
        self.transparent = s.transparent;
        self.refresh(ctx, false);
        self.status = if back { "Undone" } else { "Redone" }.into();
    }
    pub fn locked(&self, i: usize) -> bool {
        self.locks.contains(&self.book.active().ids[i])
    }
    pub fn pinned(&self) -> bool {
        self.book
            .active()
            .ids
            .iter()
            .any(|id| self.locks.contains(id))
    }
}

// Portable projects contain the detected RGBA cutouts, never executable paths.
pub fn save(d: &Desk, path: &std::path::Path) -> std::io::Result<()> {
    let mut out = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    out.write_all(b"SHR7")?;
    out.write_all(&[
        d.book.pages.len() as u8,
        d.book.current as u8,
        d.book.grouped as u8,
        d.repair as u8,
        d.transparent as u8,
        d.mode as u8,
    ])?;
    for p in &d.book.pages {
        out.write_all(&[
            p.parts.len() as u8,
            (p.joined_layout.as_ref() == Some(&p.layout())) as u8,
        ])?;
        out.write_all(&p.strength.unwrap_or(0.).to_le_bytes())?;
        for (i, img) in p.originals.iter().enumerate() {
            let id = p.ids[i];
            out.write_all(&[
                id as u8,
                d.locks.contains(&id) as u8,
                p.parts[i].textured as u8,
            ])?;
            for v in [
                img.width() as i32,
                img.height() as i32,
                p.parts[i].x,
                p.parts[i].y,
                p.angles[i],
            ] {
                out.write_all(&v.to_le_bytes())?;
            }
            out.write_all(img)?;
        }
    }
    out.write_all(&[d.editor.groups.len() as u8])?;
    for g in &d.editor.groups {
        out.write_all(&[g.len() as u8])?;
        for id in g {
            out.write_all(&[*id as u8])?
        }
    }
    if let Some(img) = &d.editor.before {
        out.write_all(&img.width().to_le_bytes())?;
        out.write_all(&img.height().to_le_bytes())?;
        out.write_all(img)?;
    } else {
        out.write_all(&[0; 8])?
    }
    if d.enhancement != Default::default() {
        out.write_all(&[d.enhancement.scale as u8, d.enhancement.text as u8])?;
    }
    std::fs::write(path, out.finish()?)
}
pub fn open(path: &std::path::Path, ctx: &Context) -> std::io::Result<Desk> {
    let mut r = flate2::read::ZlibDecoder::new(std::io::BufReader::new(std::fs::File::open(path)?));
    fn read<const N: usize>(r: &mut impl Read) -> std::io::Result<[u8; N]> {
        let mut b = [0; N];
        r.read_exact(&mut b)?;
        Ok(b)
    }
    let invalid = || std::io::Error::other("Invalid or unsupported ReStitch project");
    let magic = read::<4>(&mut r)?;
    if &magic != b"SHR7" && &magic != b"SHR6" {
        return Err(invalid());
    }
    let [n, current, grouped, repair, transparent, mode] = read(&mut r)?;
    if current >= n || n > 80 || (grouped == 0 && n > 1) {
        return Err(invalid());
    }
    let mut d = Desk {
        path: path.into(),
        source: Some(path.into()),
        project: true,
        repair: repair != 0,
        transparent: transparent != 0,
        mode: match mode {
            1 => Mode::Print,
            2 => Mode::Outline,
            _ => Mode::Auto,
        },
        ..Default::default()
    };
    d.book.pages.clear();
    d.book.current = current as usize;
    d.book.grouped = grouped != 0;
    let mut ids = BTreeSet::new();
    let mut area = 0u64;
    for _ in 0..n {
        let [count, joined] = read(&mut r)?;
        if count == 0 {
            return Err(invalid());
        }
        let score = f64::from_le_bytes(read(&mut r)?);
        let mut p = Page {
            strength: (score > 0.).then_some(score),
            ..Default::default()
        };
        for _ in 0..count {
            let [id, locked, textured] = read(&mut r)?;
            if !(1..=80).contains(&id) || !ids.insert(id) {
                return Err(invalid());
            }
            let mut vals = [0; 5];
            for v in &mut vals {
                *v = i32::from_le_bytes(read(&mut r)?)
            }
            let [w, h, x, y, a] = vals;
            if !(1..=4096).contains(&w)
                || !(1..=4096).contains(&h)
                || x.unsigned_abs() > 10000000
                || y.unsigned_abs() > 10000000
                || !(0..360).contains(&a)
            {
                return Err(invalid());
            }
            area += (w * h) as u64;
            let (sin, cos) = (a as f64).to_radians().sin_cos();
            area += ((w as f64 * cos.abs() + h as f64 * sin.abs())
                * (w as f64 * sin.abs() + h as f64 * cos.abs())) as u64;
            if area > 100000000 {
                return Err(invalid());
            }
            let mut img = RgbaImage::new(w as u32, h as u32);
            r.read_exact(img.as_mut())?;
            if !img.pixels().any(|p| p[3] > 0) {
                return Err(invalid());
            }
            p.parts.push(Piece {
                x,
                y,
                pixels: paper::rotate(&img, a),
                textured: textured != 0,
            });
            p.originals.push(img.into());
            p.ids.push(id as usize);
            p.angles.push(a);
            if locked != 0 {
                d.locks.insert(id as usize);
            }
        }
        if joined != 0 {
            p.joined_layout = Some(p.layout());
        }
        d.book.pages.push(p);
    }
    if &magic == b"SHR7" {
        let [count] = read(&mut r)?;
        let mut seen = BTreeSet::new();
        for _ in 0..count {
            let [len] = read(&mut r)?;
            let mut group = BTreeSet::new();
            for _ in 0..len {
                let [id] = read(&mut r)?;
                if !ids.contains(&id) || !seen.insert(id) {
                    return Err(invalid());
                }
                group.insert(id as usize);
            }
            if len < 2 {
                return Err(invalid());
            }
            d.editor.groups.push(group)
        }
        let w = u32::from_le_bytes(read(&mut r)?);
        let h = u32::from_le_bytes(read(&mut r)?);
        if w > 1800 || h > 1800 {
            return Err(invalid());
        }
        if w > 0 && h > 0 {
            let mut img = RgbaImage::new(w, h);
            r.read_exact(img.as_mut())?;
            d.editor.before = Some(img.into());
        }
    }
    let mut extra = [0];
    if r.read(&mut extra)? != 0 {
        if !matches!(extra[0], 1 | 2 | 4) {
            return Err(invalid());
        }
        let [clean] = read(&mut r)?;
        if clean > 2 || r.read(&mut [0])? != 0 {
            return Err(invalid());
        }
        d.enhancement = crate::enhance::Options {
            scale: extra[0] as u32,
            text: match clean {
                0 => crate::enhance::Text::Off,
                1 => crate::enhance::Text::Clean,
                _ => crate::enhance::Text::Read,
            },
        };
    }
    d.refresh(ctx, false);
    d.status = "Project opened".into();
    Ok(d)
}
