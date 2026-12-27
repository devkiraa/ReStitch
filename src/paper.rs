use image::{Rgba, RgbaImage};
use std::collections::VecDeque;

#[derive(Clone)]
pub struct Piece {
    pub textured: bool,
    pub pixels: RgbaImage,
    pub x: i32,
    pub y: i32,
}

fn neighbors(i: usize, w: usize) -> [usize; 4] {
    [i - 1, i + 1, i - w, i + w]
}

pub fn split(src: &RgbaImage, threshold: u8) -> Result<Vec<Piece>, String> {
    let w = src.width() as usize + 2;
    let (mut mask, adaptive) = crate::background::mask(src, threshold);
    let mut out: Vec<Piece> = vec![];
    let mut area = 0;
    for start in 0..mask.len() {
        if !mask[start] {
            continue;
        }
        let mut queue = VecDeque::from([start]);
        mask[start] = false;
        let mut ids = vec![];
        let (mut l, mut r, t, mut b) = (start % w, start % w, start / w, start / w);
        while let Some(i) = queue.pop_front() {
            ids.push(i);
            l = l.min(i % w);
            r = r.max(i % w);
            b = b.max(i / w);
            for j in neighbors(i, w) {
                if mask[j] {
                    mask[j] = false;
                    queue.push_back(j)
                }
            }
        }
        if ids.len() < (src.len() / 16000).max(64) {
            continue;
        }
        if out.iter().any(|p| {
            let x = (start % w - 1) as i32 - p.x;
            let y = (t - 1) as i32 - p.y;
            p.pixels
                .get_pixel_checked(x as u32, y as u32)
                .is_some_and(|c| c[3] > 0)
        }) {
            continue;
        }
        let (pw, ph) = (r - l + 1, b - t + 1);
        area += pw * ph;
        if area > 24000000 || out.len() >= 80 {
            return Err("Too many regions. Adjust the threshold or use fewer pieces.".into());
        }
        // Flood the exterior only, leaving enclosed ink inside the paper.
        let stride = pw + 2;
        let mut state = vec![0u8; stride * (ph + 2)];
        for i in ids {
            state[(i / w - t + 1) * stride + i % w - l + 1] = 1;
        }
        if adaptive {
            crate::background::bridge(
                &mut state,
                pw,
                ph,
                (src.width().min(src.height()) as usize / 24).clamp(6, 50),
            );
        }
        queue.push_back(0);
        state[0] = 2;
        while let Some(i) = queue.pop_front() {
            let (x, y) = (i % stride, i / stride);
            for j in [
                i.saturating_sub(1),
                i + 1,
                i.saturating_sub(stride),
                i + stride,
            ] {
                if j < state.len()
                    && x.abs_diff(j % stride) + y.abs_diff(j / stride) == 1
                    && state[j] == 0
                {
                    state[j] = 2;
                    queue.push_back(j)
                }
            }
        }
        let pixels = RgbaImage::from_fn(pw as u32, ph as u32, |x, y| {
            if state[(y as usize + 1) * stride + x as usize + 1] == 2 {
                Rgba([0; 4])
            } else {
                *src.get_pixel(l as u32 - 1 + x, t as u32 - 1 + y)
            }
        });
        out.push(Piece {
            textured: adaptive,
            pixels,
            x: l as i32 - 1,
            y: t as i32 - 1,
        });
    }
    if out.is_empty() {
        return Err("No paper detected. Lower the threshold.".into());
    }
    Ok(out)
}

#[cfg(test)]
pub fn join(parts: &[Piece], transparent: bool) -> Result<RgbaImage, String> {
    compose(parts, transparent, false).map(|v| v.0)
}
pub fn compose(
    parts: &[Piece],
    transparent: bool,
    repair: bool,
) -> Result<(RgbaImage, i32, i32), String> {
    // Ignore transparent padding introduced by deskewing the pieces.
    let (mut l, mut t, mut r, mut b) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for p in parts {
        for (x, y, c) in p.pixels.enumerate_pixels() {
            if c[3] == 0 {
                continue;
            }
            let (x, y) = (p.x + x as i32, p.y + y as i32);
            l = l.min(x);
            t = t.min(y);
            r = r.max(x);
            b = b.max(y);
        }
    }
    if r < l {
        return Err("No pieces".into());
    }
    let w = r as i64 - l as i64 + 1;
    let h = b as i64 - t as i64 + 1;
    if w * h > 40000000 {
        return Err("Move the pieces closer together before saving.".into());
    }
    let mut page = RgbaImage::from_pixel(
        w as u32,
        h as u32,
        Rgba(if transparent { [0; 4] } else { [255; 4] }),
    );
    for p in parts {
        image::imageops::overlay(&mut page, &p.pixels, (p.x - l).into(), (p.y - t).into())
    }
    if repair {
        let mut labels = vec![0; w as usize * h as usize];
        for (i, p) in parts.iter().enumerate() {
            for (x, y, c) in p.pixels.enumerate_pixels() {
                if c[3] > 0 {
                    labels[(y as i32 + p.y - t) as usize * w as usize
                        + (x as i32 + p.x - l) as usize] = i as u8 + 1
                }
            }
        }
        crate::seam::repair(&mut page, &labels, parts.iter().all(|p| p.textured));
    }
    Ok((page, l, t))
}

pub fn rotate(src: &RgbaImage, degrees: i32) -> RgbaImage {
    let (s, c) = (degrees as f64).to_radians().sin_cos();
    let (w, h) = (src.width() as f64, src.height() as f64);
    let nw = (w * c.abs() + h * s.abs() - 1e-8).ceil() as u32;
    let nh = (w * s.abs() + h * c.abs() - 1e-8).ceil() as u32;
    RgbaImage::from_fn(nw, nh, |i, j| {
        let x = i as f64 + 0.5 - nw as f64 / 2.;
        let y = j as f64 + 0.5 - nh as f64 / 2.;
        let (a, b) = (x * c + y * s + w / 2., y * c - x * s + h / 2.);
        if a >= 0. && b >= 0. && a < w && b < h {
            *src.get_pixel(a as u32, b as u32)
        } else {
            Rgba([0; 4])
        }
    })
}

#[test]
fn quarter_turns_preserve_pixels() {
    let img = RgbaImage::from_fn(7, 4, |x, y| Rgba([x as u8, y as u8, 0, 255]));
    assert_eq!(rotate(&img, 90), image::imageops::rotate90(&img));
    assert_eq!(rotate(&img, -90), image::imageops::rotate270(&img));
}
#[test]
fn blank_mat_has_no_pieces() {
    let img = RgbaImage::from_pixel(80, 80, Rgba([10, 60, 120, 255]));
    assert!(split(&img, 40).is_err());
}
