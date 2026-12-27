use crate::{
    matching::{self, Mode},
    paper::{self, Piece},
    seam,
};
use image::RgbaImage;

#[derive(Clone, Default)]
pub struct Page {
    pub parts: Vec<Piece>,
    pub originals: Vec<std::sync::Arc<RgbaImage>>,
    pub angles: Vec<i32>,
    pub ids: Vec<usize>,
    pub joined_layout: Option<Vec<(i32, i32, i32)>>,
    pub strength: Option<f64>,
}

impl Page {
    pub fn layout(&self) -> Vec<(i32, i32, i32)> {
        self.parts
            .iter()
            .zip(&self.angles)
            .map(|(p, &a)| (p.x, p.y, a))
            .collect()
    }
    pub fn confidence(&self) -> &'static str {
        if self.parts.len() == 1 {
            return "Single piece";
        }
        match self.strength {
            None => "Manual grouping",
            Some(s) if s >= 1.65 => "High confidence",
            Some(s) if s >= 1.2 => "Medium confidence",
            Some(_) => "Review matches",
        }
    }
    pub fn match_hint(&self) -> String {
        if self.parts.len() == 1 {
            "This piece is on its own page.".into()
        } else if let Some(strength) = self.strength {
            format!(
                "Weakest link scores {strength:.2}× the minimum for grouping. Check the print and seams."
            )
        } else {
            "You changed this page's pieces. Its original match score no longer applies.".into()
        }
    }

    fn move_piece(&mut self, i: usize, to: &mut Self) {
        to.parts.push(self.parts.remove(i));
        to.originals.push(self.originals.remove(i));
        to.angles.push(self.angles.remove(i));
        to.ids.push(self.ids.remove(i));
        for p in [self, to] {
            p.joined_layout = None;
            p.strength = None;
        }
    }
    fn join(&mut self, mode: Mode) -> Result<(), String> {
        if self.parts.len() == 1 {
            return Ok(());
        }
        if mode == Mode::Fixed {
            if self.joined_layout.as_ref() != Some(&self.layout()) {
                matching::arrange(&mut self.parts, mode)?;
            }
        } else {
            // A rejoin always starts with the unrotated source pixels.
            let mut candidate: Vec<_> = self
                .parts
                .iter()
                .zip(&self.originals)
                .map(|(piece, src)| Piece {
                    pixels: (**src).clone(),
                    textured: piece.textured,
                    x: 0,
                    y: 0,
                })
                .collect();
            let turns = matching::arrange(&mut candidate, mode)?;
            for (piece, &angle) in candidate.iter_mut().zip(&turns) {
                if angle != 0 {
                    piece.pixels = paper::rotate(&piece.pixels, angle)
                }
            }
            if turns.iter().all(|d| d.abs() <= 10) {
                seam::register(&mut candidate)
            }
            self.parts = candidate;
            self.angles = turns.into_iter().map(|d| d.rem_euclid(360)).collect();
            if matching::sideways(&self.parts)
                && !(self.parts.len() == 2 && matching::bands(&self.parts[0], &self.parts[1]))
            {
                self.rotate();
            }
        }
        self.joined_layout = Some(self.layout());
        Ok(())
    }
    pub fn rotate(&mut self) {
        let joined = self.joined_layout.as_ref() == Some(&self.layout());
        for (p, angle) in self.parts.iter_mut().zip(&mut self.angles) {
            (p.x, p.y) = (-p.y - p.pixels.height() as i32, p.x);
            *angle = (*angle + 90) % 360;
            p.pixels = image::imageops::rotate90(&p.pixels);
        }
        if joined {
            self.joined_layout = Some(self.layout())
        }
    }
}

#[derive(Clone)]
pub struct Book {
    pub pages: Vec<Page>,
    pub current: usize,
    pub grouped: bool,
}
impl Default for Book {
    fn default() -> Self {
        Self::new(vec![])
    }
}
impl Book {
    pub fn new(parts: Vec<Piece>) -> Self {
        let n = parts.len();
        let page = Page {
            originals: parts.iter().map(|p| p.pixels.clone().into()).collect(),
            parts,
            angles: vec![0; n],
            ids: (1..=n).collect(),
            ..Default::default()
        };
        Self {
            pages: vec![page],
            current: 0,
            grouped: false,
        }
    }
    pub fn active(&self) -> &Page {
        &self.pages[self.current]
    }
    pub fn active_mut(&mut self) -> &mut Page {
        &mut self.pages[self.current]
    }
    pub fn count(&self) -> usize {
        self.pages.iter().map(|p| p.parts.len()).sum()
    }
    pub fn join(&mut self, mode: Mode) -> Result<(), String> {
        if self.grouped {
            return self.active_mut().join(mode);
        }
        if self.active().parts.is_empty() {
            return Err("Open an image or folder first.".into());
        }
        let mut source = self.pages.pop().unwrap();
        let groups = matching::groups(&source.parts, mode);
        if crate::jobs::cancelled() {
            return Err("Cancelled".into());
        }
        // Transfer ownership once, keeping source order within each group.
        let ids = source.ids.clone();
        let total = groups.len();
        for (i, group) in groups.into_iter().enumerate() {
            if crate::jobs::cancelled() {
                return Err("Cancelled".into());
            }
            crate::progress(total + i, total * 2);
            let mut page = Page::default();
            for index in group.indices {
                let k = source.ids.iter().position(|&id| id == ids[index]).unwrap();
                source.move_piece(k, &mut page);
            }
            page.strength = Some(group.strength);
            if page.join(mode).is_ok() {
                self.pages.push(page);
            } else {
                // Never present a failed assembly as a successful join.
                while !page.parts.is_empty() {
                    let mut separate = Page::default();
                    page.move_piece(0, &mut separate);
                    self.pages.push(separate);
                }
            }
        }
        self.pages.sort_by_key(|p| std::cmp::Reverse(p.parts.len()));
        self.grouped = true;
        Ok(())
    }

    // None means the whole page. The slot just past the end creates a page.
    pub fn transfer(&mut self, piece: Option<usize>, target: usize) -> Result<(), String> {
        let n = self.active().parts.len();
        let count = if piece.is_some() { 1 } else { n };
        if target == self.current
            || target > self.pages.len()
            || piece.is_some_and(|i| i >= n)
            || n == 0
            || (target == self.pages.len() && count == n)
        {
            return Err("Choose a different page.".into());
        }
        if target == self.pages.len() {
            self.pages.push(Page::default())
        }
        let mut moving = Page::default();
        for _ in 0..count {
            self.active_mut()
                .move_piece(piece.unwrap_or(0), &mut moving);
        }
        let dest = &mut self.pages[target];
        // Place the incoming group beside the target, preserving internal spacing.
        let right = dest
            .parts
            .iter()
            .map(|p| p.x + p.pixels.width() as i32)
            .max()
            .unwrap_or(-20);
        let top = dest.parts.iter().map(|p| p.y).min().unwrap_or(0);
        let dx = right + 20 - moving.parts.iter().map(|p| p.x).min().unwrap();
        let dy = top - moving.parts.iter().map(|p| p.y).min().unwrap();
        for p in &mut moving.parts {
            p.x += dx;
            p.y += dy;
        }
        while !moving.parts.is_empty() {
            moving.move_piece(0, dest);
        }
        let empty = self.active().parts.is_empty();
        if empty {
            self.pages.remove(self.current);
        }
        self.current = target - usize::from(empty && self.current < target);
        self.grouped = true;
        Ok(())
    }
}
