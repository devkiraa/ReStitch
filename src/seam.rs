use crate::paper::Piece;
use image::{Rgba, RgbaImage};

type Color = Rgba<u8>;
#[derive(Clone, Copy)]
pub(crate) struct Tip {
    pub coord: i32,
    pub ink: Color,
}
struct Profile {
    rows: Vec<Option<[Tip; 2]>>,
    cols: Vec<Option<[Tip; 2]>>,
}

pub(crate) fn profile(img: &RgbaImage, transpose: bool) -> Vec<Option<[Tip; 2]>> {
    let (w, h) = if transpose {
        (img.height(), img.width())
    } else {
        img.dimensions()
    };
    (0..h)
        .map(|y| {
            let pixel = |x| {
                if transpose {
                    *img.get_pixel(y, x)
                } else {
                    *img.get_pixel(x, y)
                }
            };
            let l = (0..w).find(|&x| pixel(x)[3] > 0)?;
            let r = (l..w).rev().find(|&x| pixel(x)[3] > 0)?;
            let average = |start: u32, end: u32| {
                Rgba(std::array::from_fn(|k| {
                    ((start..=end).map(|x| pixel(x)[k] as u32).sum::<u32>() / (end - start + 1))
                        as u8
                }))
            };
            Some([
                Tip {
                    coord: l as i32,
                    ink: average((l + 2).min(r), (l + 10).min(r)),
                },
                Tip {
                    coord: r as i32,
                    ink: average(r.saturating_sub(10).max(l), r.saturating_sub(2).max(l)),
                },
            ])
        })
        .collect()
}

// Measure how well the colored bands and printed strokes continue across
// the tear. Keep the contour penalty to reject large gaps and overlaps.
fn score(a: &[Option<[Tip; 2]>], b: &[Option<[Tip; 2]>], dx: i32, dy: i32) -> i64 {
    let mut total = 0i64;
    let end = (a.len() as i32).min(dy + b.len() as i32);
    for row in dy.max(0)..end {
        let (Some([al, ar]), Some([bl, br])) = (a[row as usize], b[(row - dy) as usize]) else {
            continue;
        };
        let (gap, p, q) = if bl.coord + dx - ar.coord >= al.coord - br.coord - dx {
            (bl.coord + dx - ar.coord - 1, ar.ink, bl.ink)
        } else {
            (al.coord - br.coord - dx - 1, al.ink, br.ink)
        };
        if gap > 12 {
            continue;
        }
        let diff = (0..3).map(|k| p[k].abs_diff(q[k]) as i32).sum::<i32>() / 3;
        let fit = 50 - ((gap + 1).abs() * 4).min(100);
        let chroma = |c: Color| (c[0] as i32 - c[2] as i32).abs();
        let bonus = if chroma(p).min(chroma(q)) > 60 && diff < 50 {
            220
        } else {
            0
        };
        // Compare vertical ink transitions for baselines and picture detail.
        if row > 0
            && row > dy
            && gap.abs() < 5
            && let (Some(prev), Some(other)) = (a[row as usize - 1], b[(row - dy - 1) as usize])
        {
            let side = usize::from(bl.coord + dx - ar.coord >= al.coord - br.coord - dx);
            let u = p[1] as i32 - prev[side].ink[1] as i32;
            let v = q[1] as i32 - other[1 - side].ink[1] as i32;
            if u.abs() > 18 && v.abs() > 18 {
                total += if u.signum() == v.signum() { 12 } else { -8 }
            }
        }
        total += (fit + bonus - diff.min(90) * 2 / 3) as i64;
    }
    total
}

pub fn register(parts: &mut [Piece]) {
    if !parts.iter().all(|p| p.textured) {
        return;
    }
    let profiles: Vec<_> = parts
        .iter()
        .map(|p| Profile {
            rows: profile(&p.pixels, false),
            cols: profile(&p.pixels, true),
        })
        .collect();
    for radius in [6i32, 3, 1] {
        for i in 0..parts.len() {
            let mut best = (i64::MIN, 0, 0);
            for x in -radius..=radius {
                for y in -radius..=radius {
                    let mut value = -10 * (x * x + y * y) as i64;
                    for (j, p) in parts.iter().enumerate() {
                        if i == j {
                            continue;
                        }
                        let dx = p.x - parts[i].x - x;
                        let dy = p.y - parts[i].y - y;
                        if dx > profiles[i].cols.len() as i32 + 12
                            || -dx > profiles[j].cols.len() as i32 + 12
                            || dy > profiles[i].rows.len() as i32 + 12
                            || -dy > profiles[j].rows.len() as i32 + 12
                        {
                            continue;
                        }
                        value += score(&profiles[i].rows, &profiles[j].rows, dx, dy);
                        value += score(&profiles[i].cols, &profiles[j].cols, dy, dx);
                    }
                    if value > best.0 {
                        best = (value, x, y)
                    }
                }
            }
            parts[i].x += best.1;
            parts[i].y += best.2;
        }
    }
}

// Interpolate only between distinct source fragments, using the shortest
// crossing direction. Never use a filled pixel as evidence for another fill.
pub fn repair(page: &mut RgbaImage, labels: &[u8], feather: bool) {
    let (w, h) = (page.width() as i32, page.height() as i32);
    let limit = (w.min(h) / 25).clamp(10, 36);
    let index = |x: i32, y: i32| (x + y * w) as usize;
    let valid = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h;
    // Remove the one-pixel camera fringe only at internal seams.
    let mut clean = labels.to_vec();
    if feather {
        for y in 0..h {
            for x in 0..w {
                let i = index(x, y);
                let id = labels[i];
                if id == 0 {
                    continue;
                }
                for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
                    if !valid(x + dx, y + dy) || labels[index(x + dx, y + dy)] == id {
                        continue;
                    }
                    for k in 1..=limit - 3 {
                        let (u, v) = (x + dx * k, y + dy * k);
                        if !valid(u, v) {
                            break;
                        }
                        let next = labels[index(u, v)];
                        if next == 0 {
                            continue;
                        }
                        if next != id {
                            clean[i] = 0;
                        }
                        break;
                    }
                }
            }
        }
    }
    if feather && w.min(h) > 800 {
        let original = clean.clone();
        let radius = (w.min(h) / 320).clamp(2, 4);
        for y in radius..h - radius {
            for x in radius..w - radius {
                let id = labels[index(x, y)];
                if id == 0 || original[index(x, y)] != 0 {
                    continue;
                }
                for dy in 1 - radius..radius {
                    for dx in 1 - radius..radius {
                        let i = index(x + dx, y + dy);
                        if labels[i] == id {
                            clean[i] = 0;
                        }
                    }
                }
            }
        }
    }
    let labels = &clean;
    let mut distance = vec![u8::MAX; labels.len()];
    for (dx, dy) in [(1, 0), (0, 1), (1, 1), (-1, 1)] {
        for y in 0..h {
            for x in 0..w {
                let id = labels[index(x, y)];
                if id == 0 || !valid(x + dx, y + dy) || labels[index(x + dx, y + dy)] != 0 {
                    continue;
                }
                for n in 2..=limit {
                    let (u, v) = (x + n * dx, y + n * dy);
                    if !valid(u, v) {
                        break;
                    }
                    let other = labels[index(u, v)];
                    if other == 0 {
                        continue;
                    }
                    if other == id {
                        break;
                    }
                    let sample = |x: i32, y: i32, dx: i32, dy: i32| {
                        let (a, b) = if valid(x + dx, y + dy)
                            && labels[index(x + dx, y + dy)] == labels[index(x, y)]
                        {
                            (x + dx, y + dy)
                        } else {
                            (x, y)
                        };
                        *page.get_pixel(a as u32, b as u32)
                    };
                    let (p, q) = (sample(x, y, -dx, -dy), sample(u, v, dx, dy));
                    let cost = (if dx * dy == 0 { n * 4 } else { n * 6 }) as u8;
                    for k in 1..n {
                        let (a, b) = (x + k * dx, y + k * dy);
                        let i = index(a, b);
                        if cost >= distance[i] {
                            continue;
                        }
                        distance[i] = cost;
                        let color = std::array::from_fn(|c| {
                            ((p[c] as i32 * (n - k) + q[c] as i32 * k) / n) as u8
                        });
                        page.put_pixel(a as u32, b as u32, Rgba(color));
                    }
                    break;
                }
            }
        }
    }
}
