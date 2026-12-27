use crate::{
    paper::{Piece, rotate},
    seam::{Tip, profile},
};

type Line = Vec<Option<[Tip; 2]>>;
pub(crate) struct Shape([Line; 2], image::RgbaImage);
#[derive(Debug, Clone, Copy, Default)]
struct Match {
    i: usize,
    j: usize,
    x: i32,
    y: i32,
    score: i32,
    torn: bool,
}

// Sweep a pair of opposing sides. Large displacements from the estimated
// contact surface can be caused by stray fibers or small shadows.
fn scan(a: &Line, b: &Line, vertical: bool, sign: i32, out: &mut Vec<Match>) {
    let mut ds = Vec::new();
    let min = (a.len().min(b.len()) / 8).clamp(25, 80) as i32;
    for shift in ((min - b.len() as i32)..=(a.len() as i32 - min)).step_by(2) {
        ds.clear();
        for r in (shift.max(0)..(a.len() as i32).min(shift + b.len() as i32)).step_by(2) {
            if let (Some(left), Some(right)) = (a[r as usize], b[(r - shift) as usize]) {
                ds.push((left[1].coord - right[0].coord + 1, left[1], right[0]));
            }
        }
        let n = ds.len();
        if n < min as usize / 2 {
            continue;
        }
        // Use the upper quantile to find first contact without letting one stray pixel dictate it.
        let q = n - 1 - n / 12;
        let d = ds.select_nth_unstable_by_key(q, |v| v.0).1.0;
        let mut score = 0;
        let mut continuity = 0;
        let mut range = [(i32::MAX, i32::MIN); 2];
        for &(dist, l, r) in &ds {
            let delta = dist - d;
            if delta > 12 {
                score -= (delta - 12).min(50);
                continue;
            }
            if delta.abs() > 12 {
                continue;
            }
            for (v, span) in [l.coord, r.coord].iter().zip(&mut range) {
                span.0 = span.0.min(*v);
                span.1 = span.1.max(*v)
            }
            let diff = (0..3)
                .map(|k| l.ink[k].abs_diff(r.ink[k]) as i32)
                .sum::<i32>()
                / 3;
            // Reward dark stroke continuation as well as similar colored artwork.
            if delta.abs() <= 4 && diff < 24 && l.ink[1] < 155 && r.ink[1] < 155 {
                continuity += 1
            }
            let chroma = |p: Tip| p.ink[0].abs_diff(p.ink[2]);
            let bonus = if chroma(l) > 50 && chroma(r) > 50 && diff < 45 {
                16
            } else {
                0
            };
            score += (18 + bonus - diff.min(100) / 4) * (13 - delta.abs()) / 13;
        }
        score += continuity.min(score.max(0) / 30);
        let torn = range.iter().all(|&(lo, hi)| hi - lo >= 14);
        if !torn {
            score /= 5
        }
        if score > 70 {
            let (x, y) = if vertical { (shift, d) } else { (d, shift) };
            out.push(Match {
                x: x * sign,
                y: y * sign,
                torn,
                score,
                ..Default::default()
            })
        }
    }
}

fn overlap(a: &Shape, b: &Shape, dx: i32, dy: i32) -> i32 {
    let mut area = 0;
    for r in (dy.max(0)..(a.0[0].len() as i32).min(dy + b.0[0].len() as i32)).step_by(5) {
        if let (Some(l), Some(t)) = (a.0[0][r as usize], b.0[0][(r - dy) as usize]) {
            for x in (l[0].coord.max(t[0].coord + dx) + 4..l[1].coord.min(t[1].coord + dx) - 3)
                .step_by(5)
            {
                if a.1.get_pixel(x as u32, r as u32)[3] > 0
                    && b.1.get_pixel((x - dx) as u32, (r - dy) as u32)[3] > 0
                {
                    area += 3
                }
                if area > 3000 {
                    return area;
                }
            }
        }
    }
    area
}
pub(crate) fn profiles(parts: &[Piece], angles: &[i32]) -> Vec<Shape> {
    parts
        .iter()
        .zip(angles)
        .map(|(p, &a)| {
            let img = rotate(&p.pixels, a);
            Shape([profile(&img, false), profile(&img, true)], img)
        })
        .collect()
}

fn compare(a: &Shape, b: &Shape) -> Vec<Match> {
    let mut ms = vec![];
    for k in 0..2 {
        scan(&a.0[k], &b.0[k], k == 1, 1, &mut ms);
        scan(&b.0[k], &a.0[k], k == 1, -1, &mut ms);
    }
    ms
}

// A pair can be evaluated even when other fragments have no neighbors.
pub(crate) fn evidence(parts: &[Piece], angles: &[i32]) -> Vec<(usize, usize, f64, bool)> {
    let shapes = profiles(parts, angles);
    let mut out = Vec::new();
    for (i, a) in shapes.iter().enumerate() {
        crate::progress(i, shapes.len() * 2);
        for (j, b) in shapes.iter().enumerate().skip(i + 1) {
            if crate::jobs::cancelled() {
                return vec![];
            }
            let size = |s: &Shape| s.1.width().max(s.1.height());
            // Scale primarily by the smaller piece, but require extra support
            // when a short scrap can slide along a much longer boundary.
            let short = size(a).min(size(b)).max(100) as f64;
            let long = size(a).max(size(b)).max(100) as f64;
            let span = short * (2. * long / (short + long)).sqrt();
            if let Some(best) = compare(a, b)
                .iter()
                .filter(|m| m.torn)
                .max_by_key(|v| v.score)
            {
                let score = best.score - overlap(a, b, best.x, best.y);
                let strength = score as f64 / (span * 1.55);
                if strength < 1. {
                    continue;
                }
                let (supported, color) = support(a, b, best.x, best.y);
                if supported {
                    out.push((i, j, strength, color));
                }
            }
        }
    }
    out
}

pub fn solve(parts: &mut [Piece], angles: Vec<i32>) -> Result<Vec<i32>, String> {
    let shapes = profiles(parts, &angles);
    let n = parts.len();
    let mut links = vec![];
    for i in 0..n {
        for j in i + 1..n {
            if crate::jobs::cancelled() {
                return Err("Cancelled".into());
            }
            let mut ms = compare(&shapes[i], &shapes[j]);
            ms.sort_by_key(|m| -m.score);
            let mut good: Vec<Match> = vec![];
            for mut m in ms {
                if good
                    .iter()
                    .any(|t| (t.x - m.x).abs() + (t.y - m.y).abs() < 28)
                {
                    continue;
                }
                m.i = i;
                m.j = j;
                good.push(m);
                if good.len() >= 12 {
                    break;
                }
            }
            links.extend(good)
        }
    }
    links.sort_by_key(|m| -m.score);
    // Keep competing layouts so an accidental early match can be
    // displaced by a group with more consistent neighboring seams.
    #[derive(Clone)]
    struct Layout {
        parent: Vec<Option<usize>>,
        pos: Vec<(i32, i32)>,
        used: u32,
        bounds: [i32; 4],
        score: i32,
    }
    let mut pairs = vec![vec![vec![]; n]; n];
    for l in &links {
        pairs[l.i][l.j].push((l.x, l.y, l.score));
        pairs[l.j][l.i].push((-l.x, -l.y, l.score));
    }
    let root = links.first().ok_or("No matching edges")?.i;
    let mut layouts = vec![Layout {
        parent: vec![None; n],
        pos: vec![(0, 0); n],
        used: 1 << root,
        bounds: [
            0,
            0,
            shapes[root].1.width() as i32,
            shapes[root].1.height() as i32,
        ],
        score: 0,
    }];
    let mut cache = std::collections::HashMap::new();
    for _ in 1..n {
        if crate::jobs::cancelled() {
            return Err("Cancelled".into());
        }
        let mut next = vec![];
        for (index, state) in layouts.iter().enumerate() {
            let placed = |k: usize| state.used & (1 << k) != 0;
            for m in &links {
                if placed(m.i) == placed(m.j) {
                    continue;
                }
                let (i, j, s) = if placed(m.i) {
                    (m.i, m.j, 1)
                } else {
                    (m.j, m.i, -1)
                };
                let (x, y) = (state.pos[i].0 + s * m.x, state.pos[i].1 + s * m.y);
                let mut score = m.score;
                let [l, t, r, b] = state.bounds;
                let bounds = [
                    l.min(x),
                    t.min(y),
                    r.max(x + shapes[j].1.width() as i32),
                    b.max(y + shapes[j].1.height() as i32),
                ];
                for k in 0..n {
                    if !placed(k) {
                        continue;
                    }
                    let (dx, dy) = (x - state.pos[k].0, y - state.pos[k].1);
                    if dx > shapes[k].1.width() as i32 + 40
                        || dy > shapes[k].1.height() as i32 + 40
                        || -dx > shapes[j].1.width() as i32 + 40
                        || -dy > shapes[j].1.height() as i32 + 40
                    {
                        continue;
                    }
                    score -= *cache
                        .entry((k, j, dx, dy))
                        .or_insert_with(|| overlap(&shapes[k], &shapes[j], dx, dy));
                    if k != i
                        && let Some((_, _, v)) = pairs[k][j]
                            .iter()
                            .find(|(u, v, _)| (dx - u).abs() + (dy - v).abs() < 40)
                    {
                        score += v * 2 / 3
                    }
                }
                if score < -300 {
                    continue;
                }
                let extent = bounds[2] - bounds[0] + bounds[3] - bounds[1];
                let value = state.score + score;
                next.push((value - extent * 2, index, i, j, x, y, bounds, value));
            }
        }
        next.sort_unstable_by_key(|entry| -entry.0);
        let mut keep: Vec<Layout> = vec![];
        for (_, index, i, j, x, y, bounds, score) in next {
            let mut s = layouts[index].clone();
            s.pos[j] = (x, y);
            s.used |= 1 << j;
            if keep.iter().any(|t| {
                t.used == s.used
                    && t.pos
                        .iter()
                        .zip(&s.pos)
                        .all(|(p, q)| (p.0 - q.0).abs() + (p.1 - q.1).abs() < 44)
            }) {
                continue;
            }
            s.parent[j] = Some(i);
            s.bounds = bounds;
            s.score = score;
            keep.push(s);
            if keep.len() == 28 {
                break;
            }
        }
        if keep.is_empty() {
            return Err("No reliable layout. Try separating the pieces further.".into());
        }
        layouts = keep;
    }
    let Layout {
        mut pos, parent, ..
    } = layouts.remove(0);
    settle(&shapes, &mut pos, &parent);
    for (p, (x, y)) in parts.iter_mut().zip(pos) {
        p.x = x;
        p.y = y
    }
    Ok(angles)
}
// A signed distance field distinguishes a nearly flush seam from a
// collision, including along concave contours invisible to row extrema.
struct Field {
    w: i32,
    h: i32,
    dist: Vec<i16>,
    edge: Vec<(i32, i32)>,
}
const PAD: i32 = 36;
impl Field {
    fn new(s: &Shape) -> Self {
        let w = s.1.width() as i32 + PAD * 2;
        let h = s.1.height() as i32 + PAD * 2;
        let stride = w as usize;
        let mut inside = vec![false; (w * h) as usize];
        let mut dist = vec![120i16; inside.len()];
        let mut edge = vec![];
        for (x, y, p) in s.1.enumerate_pixels() {
            inside[((y as i32 + PAD) * w + x as i32 + PAD) as usize] = p[3] > 0
        }
        for i in stride + 1..inside.len() - stride - 1 {
            if inside[i]
                && (!inside[i - 1] || !inside[i + 1] || !inside[i - stride] || !inside[i + stride])
            {
                dist[i] = 0;
                edge.push(((i % stride) as i32 - PAD, (i / stride) as i32 - PAD))
            }
            dist[i] = dist[i]
                .min(dist[i - 1] + 3)
                .min(dist[i - stride] + 3)
                .min(dist[i - stride - 1] + 4)
                .min(dist[i - stride + 1] + 4);
        }
        for i in (stride + 1..inside.len() - stride - 1).rev() {
            dist[i] = dist[i]
                .min(dist[i + 1] + 3)
                .min(dist[i + stride] + 3)
                .min(dist[i + stride - 1] + 4)
                .min(dist[i + stride + 1] + 4);
        }
        for (d, on) in dist.iter_mut().zip(inside) {
            if on {
                *d = -*d
            }
        }
        Self { w, h, dist, edge }
    }
    // At a close seam, reward continuation of ink and image gradients.
    // Samples are taken just inside each paper edge to skip white fibers.
    fn continuity(a: &Shape, b: &Shape, x: i32, y: i32) -> i32 {
        let mut score = 0;
        for (k, dx, dy) in [(0, x, y), (1, y, x)] {
            let (rows, other) = (&a.0[k], &b.0[k]);
            let end = (rows.len() as i32).min(dy + other.len() as i32);
            for r in (dy.max(0)..end).step_by(3) {
                let (Some([l, p]), Some([q, t])) = (rows[r as usize], other[(r - dy) as usize])
                else {
                    continue;
                };
                let (gap, a, b) = if q.coord + dx - p.coord >= l.coord - t.coord - dx {
                    (q.coord + dx - p.coord, p.ink, q.ink)
                } else {
                    (l.coord - t.coord - dx, l.ink, t.ink)
                };
                if gap.abs() > 14 {
                    continue;
                }
                let diff = (0..3).map(|i| a[i].abs_diff(b[i]) as i32).sum::<i32>() / 3;
                if a[1].min(b[1]) < 165 || a[0].abs_diff(a[2]).max(b[0].abs_diff(b[2])) > 55 {
                    score += (45 - diff.min(130)) * (15 - gap.abs()) / 15;
                }
            }
        }
        score
    }
    fn contact(&self, b: &Self, x: i32, y: i32) -> i32 {
        if x > self.w - PAD || y > self.h - PAD || x < PAD - b.w || y < PAD - b.h {
            return 0;
        }
        let mut sum = 0;
        for &(u, v) in b.edge.iter().step_by(6) {
            let (i, j) = (u + x + PAD, v + y + PAD);
            if i < 0 || j < 0 || i >= self.w || j >= self.h {
                continue;
            }
            let d = self.dist[(j * self.w + i) as usize] as i32 + 12;
            sum += match d {
                ..=-15 => 45 + d,
                -14..=12 => 60 - 2 * d.abs(),
                13..=110 => 40 - d / 3,
                _ => 0,
            }
        }
        sum
    }
}

fn settle(shapes: &[Shape], pos: &mut [(i32, i32)], parent: &[Option<usize>]) {
    let fields: Vec<_> = shapes.iter().map(Field::new).collect();
    for step in [7, 5, 4, 3, 2, 1, 1] {
        for single in [false, true] {
            for root in 0..pos.len() {
                if crate::jobs::cancelled() {
                    return;
                }
                let group: Vec<_> = (0..pos.len())
                    .map(|mut i| {
                        while !single && i != root {
                            if let Some(p) = parent[i] {
                                i = p
                            } else {
                                break;
                            }
                        }
                        i == root
                    })
                    .collect();
                let mut best = (i32::MIN, 0, 0);
                for dx in -4i32..=4 {
                    for dy in -4i32..=4 {
                        let (x, y) = (dx * step, dy * step);
                        let mut value = -dx.abs() - dy.abs();
                        for i in 0..pos.len() {
                            if !group[i] {
                                continue;
                            }
                            for j in 0..pos.len() {
                                if group[j] {
                                    continue;
                                }
                                let (u, v) = (pos[i].0 + x - pos[j].0, pos[i].1 + y - pos[j].1);
                                if step <= 2
                                    && u.abs() < fields[i].w.max(fields[j].w)
                                    && v.abs() < fields[i].h.max(fields[j].h)
                                {
                                    value += Field::continuity(&shapes[j], &shapes[i], u, v);
                                }
                                value += fields[j].contact(&fields[i], u, v)
                                    + fields[i].contact(&fields[j], -u, -v);
                            }
                        }
                        if value > best.0 {
                            best = (value, x, y)
                        }
                    }
                }
                for (p, on) in pos.iter_mut().zip(group) {
                    if on {
                        p.0 += best.1;
                        p.1 += best.2
                    }
                }
            }
        }
    }
}

// Test the proposed translation before it can connect two page groups.
// Correlate deviations from the local paper tone, so two pale edges alone
// cannot establish continuity. Short overlaps need stronger evidence.
pub(crate) fn support(a: &Shape, b: &Shape, x: i32, y: i32) -> (bool, bool) {
    let mut n = 0;
    let mut tight = 0;
    let mut vivid = 0;
    let mut sums = [0f64; 5];
    for (k, dx, dy) in [(0, x, y), (1, y, x)] {
        let (rows, other) = (&a.0[k], &b.0[k]);
        let end = (rows.len() as i32).min(dy + other.len() as i32);
        for r in dy.max(0)..end {
            let (Some([l, p]), Some([q, t])) = (rows[r as usize], other[(r - dy) as usize]) else {
                continue;
            };
            let (gap, u, v) = if q.coord + dx - p.coord >= l.coord - t.coord - dx {
                (q.coord + dx - p.coord, p.ink, q.ink)
            } else {
                (l.coord - t.coord - dx, l.ink, t.ink)
            };
            if (gap - 1).abs() > 10 {
                continue;
            }
            n += 1;
            if (gap - 1).abs() <= 2 {
                tight += 1
            }
            if u[0].abs_diff(u[2]) > 55
                && v[0].abs_diff(v[2]) > 55
                && (0..3).map(|k| u[k].abs_diff(v[k]) as u16).sum::<u16>() < 120
            {
                vivid += 1
            }
            let (u, v) = (u[1] as f64, v[1] as f64);
            for (s, value) in sums.iter_mut().zip([u, v, u * u, v * v, u * v]) {
                *s += value
            }
        }
    }
    let [u, v, uu, vv, uv] = sums;
    let m = n as f64;
    let corr = (m * uv - u * v) / ((m * uu - u * u) * (m * vv - v * v)).sqrt().max(1.);
    let aligned_ink = n >= 48 && corr >= 0.55 || n >= 140 && corr >= 0.32;
    let color_band = vivid >= 12 && vivid * 16 >= n;
    let precise_fit = tight >= 32 && tight * 10 >= n * 9;
    let extended_fit = tight >= 190 && tight * 3 >= n;
    (
        aligned_ink || color_band || precise_fit || extended_fit,
        color_band,
    )
}
