use crate::paper::Piece;

struct Edges([Vec<i32>; 4]);

impl Edges {
    fn new(p: &Piece) -> Self {
        let (w, h) = p.pixels.dimensions();
        let mut e = [
            vec![-1; h as usize],
            vec![-1; h as usize],
            vec![-1; w as usize],
            vec![-1; w as usize],
        ];
        for (x, y, c) in p.pixels.enumerate_pixels() {
            if c[3] == 0 {
                continue;
            }
            let (x, y) = (x as usize, y as usize);
            if e[0][y] < 0 {
                e[0][y] = x as i32
            }
            e[1][y] = x as i32 + 1;
            if e[2][x] < 0 {
                e[2][x] = y as i32
            }
            e[3][x] = y as i32 + 1;
        }
        Self(e)
    }
}

#[derive(Default, Clone, Copy)]
struct Link {
    score: f64,
    dx: i32,
    dy: i32,
    quarter: usize,
    b: usize,
    parent: usize,
}

// Complementary contours differ by a nearly constant translation.
// Ignore smooth page borders and reward long, distinctive matches.
fn compare(a: &[i32], b: &[i32], vertical: bool, best: &mut Link) {
    let min = (a.len().min(b.len()) as i32 / 3).max(16);
    let mut bins = vec![0usize; a.iter().copied().max().unwrap_or(0).max(0) as usize + 1];
    let mut touched = Vec::new();
    let step = (a.len().min(b.len()) / 150).max(1);
    for shift in (min - b.len() as i32)..=(a.len() as i32 - min) {
        let lo = shift.max(0) as usize;
        let end = (a.len() as i32).min(b.len() as i32 + shift) as usize;
        let mut mode = 0;
        let mut votes = 0;
        for i in (lo..end).step_by(step) {
            let x = a[i];
            let y = b[(i as i32 - shift) as usize];
            if x < 0 || y < 0 {
                continue;
            }
            if x < y {
                continue;
            }
            let d = (x - y) as usize;
            if bins[d] == 0 {
                touched.push(d)
            }
            bins[d] += 1;
            if bins[d] > votes {
                mode = d;
                votes = bins[d]
            }
        }
        for d in touched.drain(..) {
            bins[d] = 0
        }
        if votes < 3 {
            continue;
        }
        let mut score = 0.;
        let mut variations = 0;
        let mut prev: Option<(i32, i32)> = None;
        for i in (lo..end).step_by(step) {
            let x = a[i];
            let y = b[(i as i32 - shift) as usize];
            if x < 0 || y < 0 {
                continue;
            }
            let error = (x - y - mode as i32).abs();
            if error <= 3 {
                if let Some((u, v)) = prev
                    && u.abs_diff(x) > 2
                    && v.abs_diff(y) > 2
                {
                    variations += 1
                }
                prev = Some((x, y));
                score += 1. / (1. + error as f64);
            }
        }
        if variations < 5 {
            continue;
        }
        score *= step as f64;

        if score > best.score {
            best.score = score;
            let delta = mode as i32;
            (best.dx, best.dy) = if vertical {
                (shift, delta)
            } else {
                (delta, shift)
            };
        }
    }
}

impl Edges {
    fn clockwise(&self) -> Self {
        let [l, r, t, b] = &self.0;
        let flip = |v: &Vec<i32>| {
            v.iter()
                .map(|&x| if x < 0 { -1 } else { l.len() as i32 - x })
                .collect()
        };
        Self([
            flip(b),
            flip(t),
            l.iter().rev().copied().collect(),
            r.iter().rev().copied().collect(),
        ])
    }
    // Long straight page margins create a peak when projected onto an axis.
    fn deskew(&self) -> i32 {
        let [l, r, t, b] = &self.0;
        let mut points = Vec::new();
        for e in [l, r] {
            for (y, &x) in e.iter().enumerate() {
                if x >= 0 {
                    points.push((x as f64, y as f64 + 0.5))
                }
            }
        }
        for e in [t, b] {
            for (x, &y) in e.iter().enumerate() {
                if y >= 0 {
                    points.push((x as f64 + 0.5, y as f64))
                }
            }
        }
        let size = l.len() + t.len() + 4;
        let mut bins = vec![0u32; size * 2];
        let mut best = (0, 0);
        for deg in -45i32..45 {
            let (s, c) = (deg as f64).to_radians().sin_cos();
            let mut score = 0;
            for axis in 0..2 {
                bins.fill(0);
                for &(x, y) in &points {
                    let v = if axis == 0 {
                        x * c - y * s
                    } else {
                        x * s + y * c
                    };
                    bins[(size as f64 + v).round() as usize] += 1;
                }
                score += bins
                    .windows(2)
                    .map(|v| v[0] + v[1])
                    .max()
                    .unwrap_or_default();
            }
            if score > best.0 || (score == best.0 && deg.abs() < i32::abs(best.1)) {
                best = (score, deg)
            }
        }
        if best.0 as usize > size / 5 {
            best.1
        } else {
            0
        }
    }
}

fn candidate(a: &Edges, b: &Edges) -> Link {
    let mut direct = Link::default();
    let mut reverse = Link::default();
    for k in [0, 2] {
        compare(&a.0[k + 1], &b.0[k], k == 2, &mut direct);
        compare(&b.0[k + 1], &a.0[k], k == 2, &mut reverse);
    }
    if reverse.score > direct.score {
        reverse.dx *= -1;
        reverse.dy *= -1;
        reverse
    } else {
        direct
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Mode {
    #[default]
    Auto,
    Print,
    Outline,
    Fixed,
}

enum Plan {
    Print(Vec<i32>),
    Outline {
        angles: Vec<i32>,
        edges: Vec<Vec<Edges>>,
        upright: bool,
    },
}

fn plan(parts: &[Piece], mode: Mode) -> Plan {
    let auto = mode != Mode::Fixed;
    let text: Vec<_> = parts
        .iter()
        .map(|p| {
            if mode == Mode::Auto && p.textured {
                line_angle(p)
            } else {
                0
            }
        })
        .collect();
    // A blank or separately scanned scrap must not disable the orientation
    // estimate for the rest of a photographed page.
    let mostly_textured = parts.iter().filter(|p| p.textured).count() * 3 >= parts.len() * 2;
    let mixed = mostly_textured && text.iter().any(|a| a.abs() > 10);
    if mode == Mode::Print
        || (mode == Mode::Auto && (mixed || (!mostly_textured && parts.len() >= 8)))
    {
        let estimates: Vec<_> = parts.iter().map(print_angle).collect();
        let reliable = estimates.iter().filter(|v| v.is_some()).count();
        if reliable * 3 >= parts.len() * 2 || mode == Mode::Print {
            let angles = estimates
                .into_iter()
                .zip(parts.iter())
                .map(|(a, p)| a.unwrap_or_else(|| Edges::new(p).deskew()))
                .collect();
            return Plan::Print(angles);
        }
    }
    let upright =
        mostly_textured && text.iter().all(|a| a.abs() <= 10) && text.iter().any(|a| *a != 0);
    let mut angles = vec![];
    let mut edges = vec![];
    for p in parts.iter() {
        let mut e = Edges::new(p);
        let angle = if upright && p.textured {
            text[angles.len()]
        } else if auto {
            e.deskew()
        } else {
            0
        };
        if angle != 0 {
            e = Edges::new(&Piece {
                textured: p.textured,
                pixels: crate::paper::rotate(&p.pixels, angle),
                x: 0,
                y: 0,
            });
        }
        angles.push(angle);
        let mut options = vec![e];
        if auto && !upright {
            for k in 0..3 {
                options.push(options[k].clockwise())
            }
        }
        edges.push(options);
    }
    Plan::Outline {
        angles,
        edges,
        upright,
    }
}

pub struct Group {
    pub indices: Vec<usize>,
    pub strength: f64,
}

// Normalize by fragment size so that a short shared corner of two large
// pieces does not count as a seam. A strength of 1 is the acceptance floor.
pub fn groups(parts: &[Piece], mode: Mode) -> Vec<Group> {
    let mut links = match plan(parts, mode) {
        Plan::Print(angles) => crate::puzzle::evidence(parts, &angles),
        Plan::Outline {
            edges,
            upright,
            angles,
        } => {
            let profiles = (mode != Mode::Outline).then(|| crate::puzzle::profiles(parts, &angles));
            let mut links = vec![];
            for (i, opts) in edges.iter().enumerate() {
                crate::progress(i, edges.len() * 2);
                let a = &opts[0];
                for (j, others) in edges.iter().enumerate().skip(i + 1) {
                    if crate::jobs::cancelled() {
                        return vec![];
                    }
                    let span = |e: &Edges| e.0[0].len().max(e.0[2].len());
                    let len = span(a).min(span(&others[0])).max(48) as f64;
                    let floor = if upright
                        || (mode == Mode::Fixed && parts[i].textured && parts[j].textured)
                    {
                        0.125
                    } else {
                        0.28
                    };
                    let mut score = 0.0_f64;
                    for (quarter, b) in others.iter().enumerate() {
                        let m = candidate(a, b);
                        if m.score >= 12. && contact(a, b, m.dx, m.dy, 0) > 0 {
                            let strength = m.score / (len * floor);
                            if strength < 1. {
                                continue;
                            }
                            if let Some(profiles) = &profiles {
                                let rotated;
                                let other = if quarter == 0 {
                                    &profiles[j]
                                } else {
                                    rotated = crate::puzzle::profiles(
                                        &parts[j..=j],
                                        &[angles[j] + 90 * quarter as i32],
                                    );
                                    &rotated[0]
                                };
                                if !crate::puzzle::support(&profiles[i], other, m.dx, m.dy).0 {
                                    continue;
                                }
                            }
                            score = score.max(strength);
                        }
                    }
                    links.push((i, j, score, false));
                }
            }
            links
        }
    };
    if matches!(mode, Mode::Auto | Mode::Print) {
        let mut used = vec![false; parts.len()];
        for &(i, j, score, _) in &links {
            if score >= 1. {
                used[i] = true;
                used[j] = true
            }
        }
        let free: Vec<_> = parts
            .iter()
            .enumerate()
            .filter(|(i, _)| !used[*i])
            .filter_map(|(i, p)| upright_piece(p).map(|v| (i, v)))
            .collect();
        for (k, (i, a)) in free.iter().enumerate() {
            for (j, b) in &free[k + 1..] {
                if crate::jobs::cancelled() {
                    return vec![];
                }
                if text_link(a, b).is_some() {
                    links.push((*i, *j, 1.2, false));
                }
            }
        }
    }
    let stocks: Vec<_> = parts.iter().map(crate::assist::stock).collect();
    for (a, b, strength, color) in &mut links {
        if *color {
            continue;
        }
        let diff = (0..3)
            .map(|k| (stocks[*a][k] - stocks[*b][k]).unsigned_abs())
            .sum::<u16>();
        if diff > 145 {
            *strength *= 0.22
        } else if diff > 95 {
            *strength *= 0.68
        }
    }
    // Maximum spanning forest. Unconnected vertices stay in their own pages.
    links.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut labels: Vec<_> = (0..parts.len()).collect();
    let mut groups: Vec<_> = (0..parts.len())
        .map(|i| Group {
            indices: vec![i],
            strength: f64::INFINITY,
        })
        .collect();
    for (i, j, score, _) in links {
        if score < 1. {
            break;
        }
        let (a, b) = (labels[i], labels[j]);
        if a == b || groups[a].indices.len() + groups[b].indices.len() > 16 {
            continue;
        }
        for v in std::mem::take(&mut groups[b].indices) {
            labels[v] = a;
            groups[a].indices.push(v);
        }
        groups[a].strength = score;
    }
    groups.retain(|g| !g.indices.is_empty());
    for g in &mut groups {
        g.indices.sort_unstable();
    }
    groups.sort_by_key(|g| (std::cmp::Reverse(g.indices.len()), g.indices[0]));
    groups
}

pub fn arrange(parts: &mut [Piece], mode: Mode) -> Result<Vec<i32>, String> {
    if !(2..=16).contains(&parts.len()) {
        return Err("Auto-fit works with 2 to 16 pieces.".into());
    }
    if parts.len() == 2
        && matches!(mode, Mode::Auto | Mode::Print)
        && let Some(a) = upright_piece(&parts[0])
        && let Some(b) = upright_piece(&parts[1])
        && let Some(m) = text_link(&a, &b)
    {
        (parts[0].x, parts[0].y) = (0, 0);
        (parts[1].x, parts[1].y) = (m.dx, m.dy);
        return Ok(vec![a.1, b.1]);
    }
    let (mut angles, edges, upright) = match plan(parts, mode) {
        Plan::Print(angles) => return crate::puzzle::solve(parts, angles),
        Plan::Outline {
            angles,
            edges,
            upright,
        } => (angles, edges, upright),
    };
    // Keep the best attachment to the assembled group for each free piece.
    let mut parents = vec![0; parts.len()];
    let mut pending = vec![Link::default(); parts.len()];
    let mut placed = vec![false; parts.len()];
    let mut positions = vec![(0, 0); parts.len()];
    let mut a = 0;
    let mut orientation = 0;
    placed[a] = true;
    for _ in 1..parts.len() {
        if crate::jobs::cancelled() {
            return Err("Cancelled".into());
        }
        for b in 0..parts.len() {
            if placed[b] {
                continue;
            }
            for (quarter, e) in edges[b].iter().enumerate() {
                let link = candidate(&edges[a][orientation], e);

                if link.score > pending[b].score {
                    pending[b] = Link {
                        b,
                        parent: a,
                        quarter,
                        dx: positions[a].0 + link.dx,
                        dy: positions[a].1 + link.dy,
                        ..link
                    };
                }
            }
        }
        let link = pending
            .iter()
            .filter(|l| l.score > 0. && !placed[l.b])
            .max_by(|x, y| x.score.total_cmp(&y.score))
            .ok_or("No distinct matching edges. Try manual alignment.")?;
        a = link.b;
        parents[a] = link.parent;
        orientation = link.quarter;
        placed[a] = true;
        positions[a] = (link.dx, link.dy);
        angles[a] += orientation as i32 * 90;
    }
    if upright {
        refine(&edges, &mut positions, &parents)
    }
    for (p, pos) in parts.iter_mut().zip(positions) {
        (p.x, p.y) = pos
    }
    Ok(angles)
}

// Printed lines concentrate dark pixels into a few rows on an upright page.
pub fn sideways(parts: &[Piece]) -> bool {
    let mut rows = 0.;
    let mut cols = 0.;
    for p in parts {
        let mut horizontal = vec![0u32; p.pixels.height() as usize];
        let mut vertical = vec![0u32; p.pixels.width() as usize];
        for (x, y, c) in p.pixels.enumerate_pixels() {
            if c[3] > 128 && c[0] as u16 + c[1] as u16 + (c[2] as u16) < 360 {
                horizontal[y as usize] += 1;
                vertical[x as usize] += 1;
            }
        }
        let concentration = |bins: Vec<u32>| {
            bins.len() as f64 * bins.iter().map(|&x| (x as f64).powi(2)).sum::<f64>()
        };
        rows += concentration(horizontal);
        cols += concentration(vertical);
    }
    cols > 1.2 * rows
}

// Estimate text baselines using horizontal bands of interior contrast.
// Exclude the silhouette so a long diagonal tear cannot dominate the vote.
fn line_angle(p: &Piece) -> i32 {
    let img = &p.pixels;
    let size = (img.width() + img.height()) as usize + 8;
    let mut pts = vec![];
    for (x, y, c) in img.enumerate_pixels() {
        if y < 2 || c[3] == 0 {
            continue;
        }
        let other = img.get_pixel(x, y - 2);
        if other[3] == 0 {
            continue;
        }
        let diff = c[1] as i32 - other[1] as i32;
        if diff.abs() >= 45 {
            pts.push((x as f64, y as f64, diff.signum()))
        }
    }
    let mut best = (0., 0);
    let mut bins = vec![0.; size * 2];
    for angle in -45..45 {
        let (s, c) = (angle as f64).to_radians().sin_cos();
        bins.fill(0.);
        for &(x, y, v) in pts.iter().step_by((pts.len() / 30000).max(1)) {
            let pos = size as f64 + x * s + y * c;
            bins[pos as usize] += (1. - pos.fract()) * v as f64;
            bins[pos as usize + 1] += pos.fract() * v as f64;
        }
        let score = bins.windows(2).map(|w| (w[0] + w[1]).powi(2)).sum::<f64>();
        if score > best.0 {
            best = (score, angle)
        }
    }
    best.1
}

// Score the shared boundary in both directions. Penalize deep intersections
// so that a short accidental seam cannot hide part of another piece.
fn contact(a: &Edges, b: &Edges, x: i32, y: i32, bias: i32) -> i32 {
    let mut score = 0;
    for (k, dx, dy) in [(0, x, y), (2, y, x)] {
        let lo = dy.max(0) as usize;
        let end = (a.0[k].len() as i32).min(b.0[k].len() as i32 + dy).max(0) as usize;
        for i in (lo..end).step_by(3) {
            let j = (i as i32 - dy) as usize;
            if a.0[k][i] < 0 || b.0[k][j] < 0 {
                continue;
            }
            let gap = (b.0[k][j] + dx - a.0[k + 1][i]).max(a.0[k][i] - b.0[k + 1][j] - dx);
            let gap = gap + bias;
            score += match gap {
                -1..=0 => 12,
                -5..=5 => 11 - gap.abs(),
                6..=12 => 13 - gap,
                ..=-6 => (gap + 5).max(-20),
                _ => 0,
            }
        }
    }
    score
}

fn refine(edges: &[Vec<Edges>], pos: &mut [(i32, i32)], parents: &[usize]) {
    let n = pos.len();
    for (step, bias) in [(8, 0), (4, 0), (2, 0), (1, 0), (1, 2), (1, 2)] {
        for single in [false, true] {
            for root in 1..n {
                let mut group = vec![false; n];
                for (i, member) in group.iter_mut().enumerate() {
                    let mut j = i;
                    while !single && j != 0 && j != root {
                        j = parents[j]
                    }
                    *member = j == root;
                }
                let mut best = (i32::MIN, 0, 0);
                for dx in -7..=7 {
                    for dy in -7..=7 {
                        let (x, y) = (dx * step, dy * step);
                        let mut score = 0;
                        for i in 0..n {
                            if !group[i] {
                                continue;
                            }
                            for j in 0..n {
                                if group[j] {
                                    continue;
                                }
                                score += contact(
                                    &edges[j][0],
                                    &edges[i][0],
                                    pos[i].0 + x - pos[j].0,
                                    pos[i].1 + y - pos[j].1,
                                    bias,
                                );
                            }
                        }
                        if score > best.0
                            || (score == best.0
                                && x.abs() + y.abs() < i32::abs(best.1) + i32::abs(best.2))
                        {
                            best = (score, x, y)
                        }
                    }
                }
                for (p, move_it) in pos.iter_mut().zip(group) {
                    if move_it {
                        p.0 += best.1;
                        p.1 += best.2
                    }
                }
            }
        }
    }
}

// Project directional gradients through a half-turn. The strongest
// repeating bands identify baselines even on sideways fragments.
fn print_angle(p: &Piece) -> Option<i32> {
    let im = &p.pixels;
    let size = (im.width() + im.height()) as usize + 8;
    let mut pts = Vec::new();
    for (x, y, c) in im.enumerate_pixels() {
        if x < 3 || y < 3 || c[3] == 0 {
            continue;
        }
        let a = im.get_pixel(x - 3, y);
        let b = im.get_pixel(x, y - 3);
        if a[3] == 0 || b[3] == 0 {
            continue;
        }
        let dx = c[1] as f32 - a[1] as f32;
        let dy = c[1] as f32 - b[1] as f32;
        if dx.abs() + dy.abs() > 55. {
            pts.push((x as f32, y as f32, dx, dy))
        }
    }
    let mut bins = vec![0f32; size * 2];
    let mut votes = vec![];
    for d in -90..90 {
        let (s, c) = (d as f32).to_radians().sin_cos();
        bins.fill(0.);
        for &(x, y, gx, gy) in pts.iter().step_by((pts.len() / 16000).max(1)) {
            let pos = size as f32 + x * s + y * c;
            let value = (gx * s + gy * c).clamp(-100., 100.);
            bins[pos as usize] += value * (1. - pos.fract());
            bins[pos as usize + 1] += value * pos.fract();
        }
        let sum = bins
            .windows(3)
            .map(|v| (v[0] + v[1] + v[2]).powi(2))
            .sum::<f32>();
        votes.push(((sum / 1e6) as i32, d));
    }
    if pts.len() < 100 {
        return None;
    }
    let best = votes.iter().copied().max()?;
    let mean = votes.iter().map(|v| v.0 as i64).sum::<i64>() / votes.len() as i64;
    (best.0 as i64 > mean * 2).then_some(best.1)
}

pub fn snap(parts: &mut [Piece], i: usize, radius: i32) -> bool {
    let b = &parts[i];
    let be = Edges::new(b);
    let mut best = (0., 0, 0);
    for (j, a) in parts.iter().enumerate() {
        if i == j
            || a.x > b.x + b.pixels.width() as i32 + radius
            || b.x > a.x + a.pixels.width() as i32 + radius
            || a.y > b.y + b.pixels.height() as i32 + radius
            || b.y > a.y + a.pixels.height() as i32 + radius
        {
            continue;
        }
        let ae = Edges::new(a);
        let link = candidate(&ae, &be);
        let (x, y) = (a.x + link.dx, a.y + link.dy);
        let dist = x.abs_diff(b.x).max(y.abs_diff(b.y));
        if dist <= radius as u32 && link.score >= 16. && contact(&ae, &be, link.dx, link.dy, 0) > 0
        {
            let score = link.score / (1. + dist as f64 / radius as f64);
            if score > best.0 {
                best = (score, x, y)
            }
        }
    }
    if best.0 == 0. {
        return false;
    }
    (parts[i].x, parts[i].y) = (best.1, best.2);
    true
}

// Compare row density in strips inside the paper. A torn-away glyph can
// leave little ink on the edge itself even when entire lines align.
pub(crate) fn bands(a: &Piece, b: &Piece) -> bool {
    let ae = Edges::new(a);
    let be = Edges::new(b);
    let mut data = vec![];
    for y in a.y.max(b.y)..(a.y + a.pixels.height() as i32).min(b.y + b.pixels.height() as i32) {
        let i = (y - a.y) as usize;
        let j = (y - b.y) as usize;
        if ae.0[0][i] < 0 || be.0[0][j] < 0 {
            continue;
        }
        let g1 = be.0[0][j] + b.x - ae.0[1][i] - a.x;
        let g2 = ae.0[0][i] + a.x - be.0[1][j] - b.x;
        if g1.max(g2).abs() > 10 {
            continue;
        }
        let ink = |p: &Piece, e: &Edges, k: usize, right: bool| {
            let l = e.0[0][k];
            let r = e.0[1][k];
            let (l, r) = if right {
                (l.max(r - 50), r - 2)
            } else {
                (l + 2, r.min(l + 50))
            };
            if r - l < 20 {
                return 0.;
            }
            (l..r)
                .map(|x| (168. - p.pixels.get_pixel(x as u32, k as u32)[1] as f64).max(0.))
                .sum::<f64>()
                / (r - l) as f64
        };
        data.push((ink(a, &ae, i, g1 > g2), ink(b, &be, j, g1 <= g2)));
    }
    let max = data
        .iter()
        .map(|(a, b)| a.min(*b) as i32)
        .max()
        .unwrap_or(0);
    let strong = data.iter().filter(|(a, b)| a.min(*b) > 15.).count();
    let n = data.len() as f64;
    let (mut a, mut b, mut aa, mut bb, mut ab) = (0., 0., 0., 0., 0.);
    for (x, y) in data {
        a += x;
        b += y;
        aa += x * x;
        bb += y * y;
        ab += x * y;
    }
    let denominator = ((aa * n - a * a) * (bb * n - b * b)).sqrt();
    n >= 55.
        && max >= 20
        && strong >= 4
        && denominator > 0.
        && (ab * n - a * b) / denominator >= 0.70
}

// Rescue only pairs with both a plausible contour and strong text alignment.
// Use the same placement for verification and actual assembly.
fn upright_piece(p: &Piece) -> Option<(Piece, i32, Edges)> {
    if !p.textured {
        return None;
    }
    let angle = line_angle(p);
    if angle.abs() > 10 {
        return None;
    }
    let piece = Piece {
        x: 0,
        y: 0,
        textured: true,
        pixels: crate::paper::rotate(&p.pixels, angle),
    };
    let e = Edges::new(&piece);
    Some((piece, angle, e))
}
fn text_link(a: &(Piece, i32, Edges), b: &(Piece, i32, Edges)) -> Option<Link> {
    let m = candidate(&a.2, &b.2);
    if m.score < 12. || m.score < 0.045 * a.2.0[0].len().min(b.2.0[0].len()) as f64 {
        return None;
    }
    let mut trial = [a.0.clone(), b.0.clone()];
    trial[1].x = m.dx;
    trial[1].y = m.dy;
    crate::seam::register(&mut trial);
    bands(&trial[0], &trial[1]).then_some(m)
}
