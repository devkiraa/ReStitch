use image::RgbaImage;

// Learn the background palette from a narrow band on all four sides.
// Only use the adaptive path when the border actually varies.
pub fn mask(src: &RgbaImage, tolerance: u8) -> (Vec<bool>, bool) {
    let (w, h) = (src.width() as usize, src.height() as usize);
    let stride = w + 2;
    let mut result = vec![false; stride * (h + 2)];
    let corner = src.get_pixel(0, 0);
    let band = (w.min(h) / 25).max(1);
    let mut palette = vec![0usize; 32 * 32 * 32];
    let key = |r: usize, g: usize, b: usize| (r * 32 + g) * 32 + b;
    let scale = (w.min(h) / 600).clamp(1, 4);
    let mut saturation = Vec::new();
    let mut different = 0;
    let mut count = 0;
    let differs = |p: &image::Rgba<u8>| (0..3).any(|i| p[i].abs_diff(corner[i]) > tolerance);
    for (x, y, p) in src.enumerate_pixels() {
        let (x, y) = (x as usize, y as usize);
        if x >= band && x < w - band && y >= band && y < h - band {
            continue;
        }
        count += 1;
        let hi = p[0].max(p[1]).max(p[2]) as u32;
        let lo = p[0].min(p[1]).min(p[2]) as u32;
        if scale >= 2 && hi > 30 {
            saturation.push((hi - lo) * 100 / hi)
        }
        different += usize::from((0..3).any(|i| p[i].abs_diff(corner[i]) > 48));
        palette[key(p[0] as usize / 8, p[1] as usize / 8, p[2] as usize / 8)] += 1;
    }
    let adaptive = corner[3] >= 128 && different * 50 > count && band >= 2;
    saturation.sort_unstable();
    let sat = saturation.get(saturation.len() / 20).copied().unwrap_or(0);
    if adaptive {
        let mut colors: Vec<_> = palette
            .iter()
            .enumerate()
            .filter(|&(_, n)| *n >= (count / 2000).max(2))
            .map(|(k, _)| [(k / 1024) as i32, ((k / 32) % 32) as i32, (k % 32) as i32])
            .collect();
        // Add recurring colors from the interior only if close to the border palette.
        if scale >= 2 {
            let mut interior = vec![0u32; palette.len()];
            for p in src.pixels() {
                interior[key(p[0] as usize / 8, p[1] as usize / 8, p[2] as usize / 8)] += 1;
            }
            let mut expanded = colors.clone();
            for (i, n) in interior.iter().enumerate() {
                if (*n as usize) < w * h / 2000 {
                    continue;
                }
                let c = [(i / 1024) as i32, ((i / 32) % 32) as i32, (i % 32) as i32];
                if colors
                    .iter()
                    .any(|refc| (0..3).map(|j| (c[j] - refc[j]).pow(2)).sum::<i32>() <= 12)
                {
                    expanded.push(c)
                }
            }
            colors = expanded;
        }
        let radius = (tolerance as i32 / 32).min(6);
        for [r, g, b] in colors {
            for i in (r - radius).max(0)..=(r + radius).min(31) {
                for j in (g - radius).max(0)..=(g + radius).min(31) {
                    for k in (b - radius).max(0)..=(b + radius).min(31) {
                        if (i - r).pow(2) + (j - g).pow(2) + (k - b).pow(2) <= radius * radius {
                            palette[key(i as usize, j as usize, k as usize)] = usize::MAX;
                        }
                    }
                }
            }
        }
    }
    for (x, y, p) in src.enumerate_pixels() {
        result[(y as usize + 1) * stride + x as usize + 1] = p[3] > 128
            && (corner[3] < 128
                || if adaptive {
                    let hi = p[0].max(p[1]).max(p[2]) as u32;
                    let lo = p[0].min(p[1]).min(p[2]) as u32;
                    (scale >= 2 && hi > 40 && (hi - lo) * 100 < hi * sat.saturating_sub(7))
                        || palette[key(p[0] as usize / 8, p[1] as usize / 8, p[2] as usize / 8)]
                            != usize::MAX
                } else {
                    differs(p)
                });
    }
    if adaptive {
        if scale >= 2 {
            // Preserve fine print and image texture even when its colors resemble the table.
            let mut light = vec![0u32; result.len()];
            let mut contrast = vec![0u32; result.len()];
            for y in 1..=h {
                let mut sum = 0;
                let mut bright = 0;
                for x in 1..=w {
                    let i = (y - 1) * w + x - 1;
                    let a = src.as_raw()[4 * i + 1];
                    bright += src.as_raw()[4 * i] as u32;
                    light[y * stride + x] = light[(y - 1) * stride + x] + bright;
                    if x > 2 && y > 2 {
                        sum += u32::from(
                            a.abs_diff(src.as_raw()[4 * (i - 2) + 1])
                                .min(a.abs_diff(src.as_raw()[4 * (i - 2 * w) + 1])),
                        );
                    }
                    contrast[y * stride + x] = contrast[(y - 1) * stride + x] + sum;
                }
            }
            let r = scale + 1;
            for y in r + 1..=h - r {
                for x in r + 1..=w - r {
                    let i = y * stride + x;
                    let value = contrast[i + r * stride + r] + contrast[i - r * stride - r]
                        - contrast[i + r * stride - r]
                        - contrast[i - r * stride + r];
                    let lum = light[i + r * stride + r] + light[i - r * stride - r]
                        - light[i + r * stride - r]
                        - light[i - r * stride + r];
                    if value > 4 * (r * r) as u32 * 6
                        && lum > 4 * (r * r) as u32 * 119
                        && src.as_raw()[4 * ((y - 1) * w + x - 1)] > 95
                    {
                        result[i] = true
                    }
                }
            }
        }
        // Remove isolated grain, then bridge ink gaps before exterior flood fill.
        // At low resolution, a line of dark type can look like a complete cut.
        // At higher resolution, wide closing would instead fuse nearby scraps.
        let passes: &[(usize, bool)] = if scale == 1 {
            &[(1, false), (1, true), (3, true), (3, false)]
        } else {
            &[
                (1, false),
                (1, true),
                (1, true),
                (1, false),
                (scale, false),
                (scale, true),
            ]
        };
        for &(radius, dilate) in passes {
            result = filter(&result, stride, radius, dilate);
        }
        split_necks(&mut result, stride, (w.min(h) / 59).clamp(4, 48));
    }
    (result, adaptive)
}

fn filter(src: &[bool], w: usize, r: usize, dilate: bool) -> Vec<bool> {
    let h = src.len() / w;
    let mut tmp = vec![false; src.len()];
    let mut out = tmp.clone();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            tmp[i] = src[i - r.min(x - 1)..=i + r.min(w - 2 - x)].contains(&dilate) == dilate;
        }
    }
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            out[y * w + x] = (y.saturating_sub(r).max(1)..=(y + r).min(h - 2))
                .any(|j| tmp[j * w + x] == dilate)
                == dilate;
        }
    }
    out
}

pub fn bridge(result: &mut [u8], w: usize, h: usize, span: usize) {
    // Bridge narrow notches along diagonal tears as well as horizontal ones.
    let stride = w + 2;
    for (dx, dy) in [(1, 0), (0, 1), (1, 1), (-1, 1)] {
        for y in 1..=h {
            for x in 1..=w {
                let idx = y * stride + x;
                let step = dy * stride as isize + dx;
                if result[idx] == 0
                    || y + dy as usize > h
                    || !(1..=w).contains(&x.wrapping_add_signed(dx))
                    || result[idx.wrapping_add_signed(step)] != 0
                {
                    continue;
                }
                for j in 2..=span / dx.unsigned_abs().max(dy as usize) {
                    let nx = x.wrapping_add_signed(dx * j as isize);
                    if nx == 0 || nx > w || y + j * dy as usize > h {
                        break;
                    }
                    if result[idx.wrapping_add_signed(step * j as isize)] != 0 {
                        for k in 1..j {
                            result[idx.wrapping_add_signed(step * k as isize)] = 1
                        }
                        break;
                    }
                }
            }
        }
    }
}

// Erode to find substantial paper cores. Grow their labels inside the
// original silhouette and cut only where two different cores meet.
fn split_necks(mask: &mut [bool], w: usize, r: usize) {
    use std::collections::VecDeque;
    let mut filled = vec![true; mask.len()];
    let mut flood = vec![0usize];
    filled[0] = false;
    while let Some(i) = flood.pop() {
        for j in [i.saturating_sub(1), i + 1, i.saturating_sub(w), i + w] {
            if j < mask.len() && filled[j] && !mask[j] {
                filled[j] = false;
                flood.push(j)
            }
        }
    }
    let mut core = filter(&filled, w, r, false);
    let mut labels = vec![0u32; mask.len()];
    let mut queue = VecDeque::new();
    let mut id = 0;
    let neighbors = |i: usize| [i - 1, i + 1, i - w, i + w];
    for i in 0..mask.len() {
        if !core[i] || !mask[i] {
            continue;
        }
        core[i] = false;
        let mut seed = vec![i];
        let mut k = 0;
        while k < seed.len() {
            for j in neighbors(seed[k]) {
                if core[j] {
                    core[j] = false;
                    seed.push(j)
                }
            }
            k += 1;
        }
        if seed.len() < r * r {
            continue;
        }
        id += 1;
        for j in seed {
            labels[j] = id;
            queue.push_back(j);
        }
    }
    while let Some(i) = queue.pop_front() {
        for j in neighbors(i) {
            if filled[j] && labels[j] == 0 {
                labels[j] = labels[i];
                queue.push_back(j);
            }
        }
    }
    for i in 0..mask.len() {
        if mask[i] && labels[i] > 0 && neighbors(i).iter().any(|&j| labels[j] > labels[i]) {
            mask[i] = false;
        }
    }
}
