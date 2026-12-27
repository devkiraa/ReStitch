use image::{
    RgbaImage,
    imageops::{FilterType, resize},
};

#[derive(Clone, Copy, PartialEq)]
pub struct Options {
    pub scale: u32,
    pub text: Text,
}
#[derive(Clone, Copy, PartialEq)]
#[repr(u8)]
pub enum Text {
    Off,
    Clean,
    Read,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            scale: 1,
            text: Text::Off,
        }
    }
}
fn light(c: &image::Rgba<u8>) -> u8 {
    ((54 * c[0] as u32 + 183 * c[1] as u32 + 19 * c[2] as u32) >> 8) as u8
}

// Estimate paper brightness from the lighter pixels in each tile.
// Interpolate between tile centers to avoid visible boundaries.
fn clean(img: &mut RgbaImage, opt: Options) {
    let step = opt.scale;
    let (w, h) = img.dimensions();
    let tile = if opt.text == Text::Read {
        20 * step
    } else {
        32 * step
    };
    let cols = w.div_ceil(tile);
    let rows = h.div_ceil(tile);
    let mut paper = Vec::new();
    for ty in 0..rows {
        for tx in 0..cols {
            let mut samples = Vec::with_capacity(1024);
            for y in ty * tile..h.min((ty + 1) * tile) {
                for x in tx * tile..w.min((tx + 1) * tile) {
                    let c = img.get_pixel(x, y);
                    if c[3] > 128 {
                        samples.push(light(c))
                    }
                }
            }
            let k = samples.len() * 85 / 100;
            let (white, ink) = if samples.len() < 16 {
                (235., 80.)
            } else {
                let white = (*samples.select_nth_unstable(k).1 as f32).max(165.);
                let low = samples.len() / 20;
                (
                    white,
                    (white - *samples.select_nth_unstable(low).1 as f32).clamp(45., 130.),
                )
            };
            paper.push([white, ink]);
        }
    }
    let luma: Vec<_> = img
        .pixels()
        .map(|p| if p[3] == 0 { 230 } else { light(p) })
        .collect();
    for (x, y, c) in img.enumerate_pixels_mut() {
        if c[3] == 0 {
            continue;
        }
        let at = |u: u32, v: u32| luma[(v * w + u) as usize] as f32;
        let l = at(x, y);
        let blur = (at(x.saturating_sub(step), y)
            + at((x + step).min(w - 1), y)
            + at(x, y.saturating_sub(step))
            + at(x, (y + step).min(h - 1)))
            * 0.25;
        let u = ((x as f32 + 0.5) / tile as f32 - 0.5).max(0.);
        let v = ((y as f32 + 0.5) / tile as f32 - 0.5).max(0.);
        let interp = |channel: usize| {
            let row = |j: u32| {
                let start = j.min(rows - 1) * cols;
                let a = paper[(start + u as u32) as usize][channel];
                let b = paper[(start + (u as u32 + 1).min(cols - 1)) as usize][channel];
                a + (b - a) * u.fract()
            };
            row(v as u32) * (1. - v.fract()) + row(v as u32 + 1) * v.fract()
        };
        let base = interp(0);
        if opt.text == Text::Read {
            // Smooth transition between paper and ink instead of a brittle
            // black/white cutoff. Keep the original coverage of torn edges.
            let density = base - l + (blur - l).clamp(-24., 24.) * 0.18;
            let span = interp(1);
            let t = ((density - 0.055 * span) / (1.55 * span)).clamp(0., 1.);
            let value = (255. - 245. * t * (0.67 + 0.33 * t * (3. - 2. * t))).round() as u8;
            c.0 = [value, value, value, c[3]];
            continue;
        }
        let range = c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
        let neutral = ((70. - range as f32) / 42.).clamp(0., 1.);
        let detail = (l - blur).clamp(-30., 30.);
        let ink = (base - l - 5.).max(0.);
        let text = (248. - ink * 1.85 + detail * 0.7).clamp(12., 253.);
        for k in 0..3 {
            let color = c[k] as f32;
            c[k] = (color + (text - color) * neutral * 0.86 + detail * 0.25 * (1. - neutral))
                .round()
                .clamp(0., 255.) as u8;
        }
    }
}

// Interpolate once in the source coordinate system. The coarse assembly still
// determines the silhouette, overlaps and any repaired seam pixels.
fn weights(t: f32) -> [f32; 4] {
    let a = -0.65;
    let left = a * t * (1. - t) * (1. - t);
    let right = a * (1. - t) * t * t;
    let mid = 1. + t * t * ((a + 2.) * t - a - 3.);
    [left, mid, 1. - left - mid - right, right]
}
fn sample(src: &RgbaImage, x: f32, y: f32) -> Option<image::Rgba<u8>> {
    if x < 1. || y < 1. || x >= src.width() as f32 - 2. || y >= src.height() as f32 - 2. {
        return None;
    }
    let wx = weights(x.fract());
    let wy = weights(y.fract());
    let mut sum = [0.; 3];
    for (j, fy) in wy.iter().enumerate() {
        for (i, fx) in wx.iter().enumerate() {
            let p = src.get_pixel(x as u32 + i as u32 - 1, y as u32 + j as u32 - 1);
            if p[3] != 255 {
                return None;
            }
            let f = fx * fy;
            for ch in 0..3 {
                sum[ch] += f * p[ch] as f32;
            }
        }
    }
    Some(image::Rgba([
        sum[0].round() as u8,
        sum[1].round() as u8,
        sum[2].round() as u8,
        255,
    ]))
}
pub fn render(
    page: &crate::book::Page,
    transparent: bool,
    repair: bool,
    opt: Options,
) -> Result<(RgbaImage, i32, i32), String> {
    let (raw, l, t) =
        crate::paper::compose(&page.parts, transparent || opt.text != Text::Off, repair)?;
    if opt == Options::default() {
        return Ok((raw, l, t));
    }
    let s = opt.scale;
    let (w, h) = raw.dimensions();
    check_size(w, h, s)?;
    let mut result = if page.angles.iter().any(|angle| angle % 90 != 0) {
        resample_rotations(page, raw, l, t, s)?
    } else {
        rescale(raw, s)
    };
    if opt.text != Text::Off {
        clean(&mut result, opt);
        // Keep the background out of the paper estimate even for opaque exports.
        if !transparent {
            for c in result.pixels_mut() {
                let alpha = c[3] as u32;
                for k in 0..3 {
                    c[k] = ((c[k] as u32 * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
                }
                c[3] = 255;
            }
        }
    }
    Ok((result, l, t))
}

fn resample_rotations(
    page: &crate::book::Page,
    raw: RgbaImage,
    l: i32,
    t: i32,
    s: u32,
) -> Result<RgbaImage, String> {
    let (w, h) = raw.dimensions();
    // Track only the visible fragment. Never paint over a later fragment or
    // replace interpolated gaps with background from an earlier one.
    let mut owner = vec![0u8; raw.len() / 4];
    for (k, p) in page.parts.iter().enumerate() {
        for (u, v, c) in p.pixels.enumerate_pixels() {
            if c[3] == 0 {
                continue;
            }
            let x = (p.x - l + u as i32) as u32;
            let y = (p.y - t + v as i32) as u32;
            owner[(y * w + x) as usize] = if c[3] == 255 && raw.get_pixel(x, y) == c {
                k as u8 + 1
            } else {
                0
            };
        }
    }
    let mut result = rescale(raw, s);
    for (k, p) in page.parts.iter().enumerate() {
        let angle = page.angles[k];
        if angle % 90 == 0 {
            continue;
        }
        let src = &page.originals[k];
        let (sin, cos) = (angle as f32).to_radians().sin_cos();
        let (pw, ph) = p.pixels.dimensions();
        let (ox, oy) = (p.x - l, p.y - t);
        for j in oy.max(0)..(oy + ph as i32).min(h as i32) {
            if crate::jobs::cancelled() {
                return Err("Cancelled".into());
            }
            for i in ox.max(0)..(ox + pw as i32).min(w as i32) {
                if owner[(j as u32 * w + i as u32) as usize] != k as u8 + 1 {
                    continue;
                }
                for dy in 0..s {
                    let y = (j - oy) as f32 + (dy as f32 + 0.5) / s as f32 - ph as f32 * 0.5;
                    for dx in 0..s {
                        let x = (i - ox) as f32 + (dx as f32 + 0.5) / s as f32 - pw as f32 * 0.5;
                        let u = x * cos + y * sin + (src.width() - 1) as f32 * 0.5;
                        let v = y * cos - x * sin + (src.height() - 1) as f32 * 0.5;
                        if let Some(c) = sample(src, u, v) {
                            result.put_pixel(i as u32 * s + dx, j as u32 * s + dy, c);
                        }
                    }
                }
            }
        }
    }
    Ok(result)
}

fn check_size(w: u32, h: u32, s: u32) -> Result<(), String> {
    if !matches!(s, 1 | 2 | 4) || w as u64 * h as u64 * s as u64 * s as u64 > 40_000_000 {
        return Err("Output exceeds 40 megapixels. Choose a smaller scale.".into());
    }
    Ok(())
}

fn rescale(mut img: RgbaImage, s: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    if s == 1 {
        return img;
    }
    // Premultiply so transparent padding never bleeds black into the paper.
    for c in img.pixels_mut() {
        if c[3] < 255 {
            for k in 0..3 {
                c[k] = ((c[k] as u16 * c[3] as u16 + 127) / 255) as u8
            }
        }
    }
    let mut out = resize(&img, w * s, h * s, FilterType::CatmullRom);
    for c in out.pixels_mut() {
        if c[3] == 0 {
            c.0 = [0; 4]
        } else if c[3] < 255 {
            for k in 0..3 {
                c[k] = ((c[k] as u32 * 255 + c[3] as u32 / 2) / c[3] as u32).min(255) as u8
            }
        }
    }
    out
}
#[test]
fn cleanup_and_scale() {
    let apply = |img: RgbaImage, options: Options| {
        render(
            &crate::Book::new(vec![crate::Piece {
                x: 0,
                y: 0,
                pixels: img,
                textured: false,
            }])
            .pages[0],
            true,
            false,
            options,
        )
        .map(|v| v.0)
    };
    let img = RgbaImage::from_fn(80, 50, |x, _| {
        image::Rgba(match x {
            1..=9 => [0; 4],
            25..=28 => [125, 125, 125, 255],
            60..=70 => [220, 40, 10, 255],
            _ => [218, 210, 202, 255],
        })
    });
    assert!(apply(img.clone(), Options::default()).unwrap() == img);
    for scale in [1, 2, 4] {
        let out = apply(
            img.clone(),
            Options {
                scale,
                text: Text::Clean,
            },
        )
        .unwrap();
        assert_eq!(out.dimensions(), (80 * scale, 50 * scale));
        assert!(out.get_pixel(26 * scale, 20)[0] < 125);
        assert!(out.get_pixel(40 * scale, 20)[0] > 218);
        assert_eq!(out.get_pixel(65 * scale, 20).0, [220, 40, 10, 255]);
        assert_eq!(out.get_pixel(5 * scale, 20)[3], 0);
    }
}

#[test]
fn reading_mode_preserves_thin_strokes_and_space() {
    let img = RgbaImage::from_fn(80, 40, |x, y| {
        let paper = 190 + x as u8 / 2;
        let l = if x % 8 == 2 || x % 8 == 4 {
            paper - 44
        } else {
            paper
        };
        image::Rgba(if x < 10 && y < 10 {
            [0; 4]
        } else {
            [l, l, l, 255]
        })
    });
    let book = crate::Book::new(vec![crate::Piece {
        x: 0,
        y: 0,
        pixels: img,
        textured: false,
    }]);
    for scale in [1, 2, 4] {
        let options = Options {
            scale,
            text: Text::Read,
        };
        let render_on = |transparent| {
            render(book.active(), transparent, false, options)
                .unwrap()
                .0
        };
        let clear = render_on(true);
        let white = render_on(false);
        assert_eq!(clear.get_pixel(0, 0)[3], 0);
        assert_eq!(white.get_pixel(0, 0).0, [255; 4]);
        for x in [18, 58] {
            let ink = clear.get_pixel(x * scale + scale / 2, 20 * scale);
            let gap = clear.get_pixel((x + 1) * scale + scale / 2, 20 * scale);
            assert_eq!(ink, white.get_pixel(x * scale + scale / 2, 20 * scale));
            assert!(gap[0] as i32 - ink[0] as i32 > 90);
        }
    }
}

#[test]
fn tilted_print_uses_original_pixels_without_overwriting_other_pieces() {
    let piece = |pixels| crate::Piece {
        x: 0,
        y: 0,
        pixels,
        textured: false,
    };
    let src = RgbaImage::from_fn(21, 21, |x, _| image::Rgba([x as u8 * 10, 0, 0, 255]));
    let top = image::Rgba([30, 60, 90, 255]);
    let mut book = crate::Book::new(vec![
        piece(src.clone()),
        piece(RgbaImage::from_pixel(5, 5, top)),
    ]);
    let page = book.active_mut();
    page.parts[0].pixels = crate::paper::rotate(&src, 30);
    page.angles[0] = 30;
    let center = page.parts[0].pixels.width() as i32 / 2;
    page.parts[1].x = center + 2;
    page.parts[1].y = center - 2;
    let (out, l, t) = render(
        page,
        true,
        false,
        Options {
            scale: 4,
            text: Text::Off,
        },
    )
    .unwrap();
    let x = (center - l) as u32 * 4;
    let y = (center - t) as u32 * 4;
    assert!(out.get_pixel(x, y)[0] < 100 && out.get_pixel(x + 3, y + 3)[0] > 100);
    assert_eq!(*out.get_pixel(x + 16, y), top);
}
