use super::*;

// Estimate the support plane from four long, straight boundaries.
// Reject scattered fragments whose outer points do not support all sides.
pub fn perspective(img: &RgbaImage) -> Option<flatten::Corners> {
    let (w, h) = img.dimensions();
    if w < 50 || h < 50 {
        return None;
    }
    let (mask, _) = background::mask(img, 48);
    let mut c = flatten::FULL;
    let mut best = [f32::MAX; 4];
    let mut points = vec![];
    let stride = w as usize + 2;
    for y in 0..h {
        for x in 0..w {
            let i = (y as usize + 1) * stride + x as usize + 1;
            if !mask[i]
                || [i - 1, i + 1, i - stride, i + stride]
                    .iter()
                    .all(|&k| mask[k])
            {
                continue;
            }
            let p = pos2(x as f32 / w as f32, y as f32 / h as f32);
            points.push(p);
            for (k, q) in flatten::FULL.iter().enumerate() {
                let score = (p.x - q.x).abs() + (p.y - q.y).abs();
                if score < best[k] {
                    best[k] = score;
                    c[k] = p;
                }
            }
        }
    }
    if !flatten::valid(c) {
        return None;
    }
    for k in 0..4 {
        let v = c[(k + 1) % 4] - c[k];
        if v.length() < 0.24 {
            return None;
        }
        let mut bins = [false; 20];
        for &p in &points {
            let t = (p - c[k]).dot(v) / v.length_sq();
            if (0.0..1.).contains(&t) && p.distance(c[k] + v * t) < 0.009 {
                bins[(t * 20.) as usize] = true
            }
        }
        if bins.iter().filter(|&&x| x).count() < 16 {
            return None;
        }
    }
    let center = c.iter().map(|v| v.to_vec2()).fold(Vec2::ZERO, |a, b| a + b) / 4.;
    Some(c.map(|p| {
        (center + (p.to_vec2() - center) * 1.045)
            .clamp(Vec2::ZERO, Vec2::splat(1.))
            .to_pos2()
    }))
}

// Flood transparent regions and mark only sizeable enclosed holes.
pub fn gaps(img: &mut RgbaImage) -> usize {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut seen = vec![false; w * h];
    let mut count = 0;
    for start in 0..w * h {
        if seen[start] || img.as_raw()[start * 4 + 3] != 0 {
            continue;
        }
        let mut q = vec![start];
        seen[start] = true;
        let mut outside = false;
        let mut k = 0;
        while k < q.len() {
            let i = q[k];
            k += 1;
            let (x, y) = (i % w, i / w);
            if x == 0 || x + 1 == w || y == 0 || y + 1 == h {
                outside = true;
            }
            for j in [i.saturating_sub(1), i + 1, i.saturating_sub(w), i + w] {
                if j < w * h && !seen[j] && img.as_raw()[4 * j + 3] == 0 {
                    seen[j] = true;
                    q.push(j)
                }
            }
        }
        if !outside && q.len() > (w * h / 3000).max(64) {
            count += 1;
            for i in q {
                img.put_pixel(
                    (i % w) as u32,
                    (i / w) as u32,
                    image::Rgba([255, 171, 62, 255]),
                )
            }
        }
    }
    count
}

// Robust light paper tone, ignoring most ink and border shadows.
pub fn stock(p: &Piece) -> [i16; 3] {
    let mut colors = vec![];
    for c in p.pixels.pixels().step_by((p.pixels.len() / 12000).max(1)) {
        if c[3] > 128 {
            colors.push(c.0)
        }
    }
    if colors.is_empty() {
        return [0; 3];
    }
    colors.sort_unstable_by_key(|c| c[0] as u16 + c[1] as u16 + c[2] as u16);
    let v = colors[colors.len() * 4 / 5];
    [v[0] as i16, v[1] as i16, v[2] as i16]
}
