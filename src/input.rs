use crate::paper::{self, Piece};
use std::path::{Path, PathBuf};

use image::ImageDecoder;

pub const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"];

pub fn decode(p: &Path) -> Result<image::DynamicImage, image::ImageError> {
    let mut decoder = image::ImageReader::open(p)?
        .with_guessed_format()?
        .into_decoder()?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    Ok(img)
}

fn files(path: &Path) -> Result<Vec<PathBuf>, String> {
    if !path.is_dir() {
        return Ok(vec![path.to_owned()]);
    }
    let mut paths = vec![];
    for entry in path.read_dir().map_err(|e| e.to_string())? {
        let p = entry.map_err(|e| e.to_string())?.path();
        let ext = p
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let exported = p
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .rsplit_once("-joined-")
            .is_some_and(|(_, n)| n.parse::<u32>().is_ok());
        if p.is_file() && EXTENSIONS.contains(&ext.as_str()) && !exported {
            paths.push(p)
        }
    }
    paths.sort();
    if paths.is_empty() {
        return Err("No PNG, JPEG, WebP, BMP or TIFF images in this folder.".into());
    }
    Ok(paths)
}

#[cfg(test)]
pub fn read(path: Option<&Path>, threshold: u8) -> Result<(Vec<Piece>, usize), String> {
    read_flat(path, threshold, crate::flatten::FULL, &mut None)
}
pub fn read_flat(
    path: Option<&Path>,
    threshold: u8,
    corners: crate::flatten::Corners,
    before: &mut Option<std::sync::Arc<image::RgbaImage>>,
) -> Result<(Vec<Piece>, usize), String> {
    let Some(path) = path else {
        return Ok((Vec::new(), 0));
    };
    let inputs = files(path)?;
    if inputs.len() > 80 {
        return Err("Choose a folder with at most 80 images.".into());
    }
    // Keep the same pixel scale across differently cropped scans.
    let mut largest = 2500;
    for p in &inputs {
        let (w, h) = image::image_dimensions(p).map_err(|e| format!("{}: {e}", p.display()))?;
        largest = largest.max(w).max(h);
    }
    let mut parts = vec![];
    let mut area = 0;
    let cols = (inputs.len() as f32).sqrt().ceil() as u32;
    let cell = 1600 / cols;
    let mut sheet = if inputs.len() > 1 {
        image::RgbaImage::new(cell * cols, cell * (inputs.len() as u32).div_ceil(cols))
    } else {
        image::RgbaImage::default()
    };
    for (i, p) in inputs.iter().enumerate() {
        if crate::jobs::cancelled() {
            return Err("Cancelled".into());
        }
        crate::progress(i, inputs.len());
        let img = decode(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let img = if largest > 2500 {
            let scale = |n: u32| ((n as f64 * 2500. / largest as f64).round() as u32).max(1);
            img.thumbnail_exact(scale(img.width()), scale(img.height()))
        } else {
            img
        };
        let tile = img.thumbnail(cell, cell).into_rgba8();
        if inputs.len() == 1 {
            sheet = tile
        } else {
            let x = i as u32 % cols * cell + (cell - tile.width()) / 2;
            let y = i as u32 / cols * cell + (cell - tile.height()) / 2;
            image::imageops::overlay(&mut sheet, &tile, x.into(), y.into());
        }
        let pieces = paper::split(
            &crate::flatten::rectify(img.into_rgba8(), corners),
            threshold,
        )
        .map_err(|e| format!("{}: {e}", p.display()))?;
        for piece in pieces {
            area += piece.pixels.len() / 4;
            if area > 24_000_000 || parts.len() >= 80 {
                return Err("Too many pieces or pixels. Try a smaller batch.".into());
            }
            parts.push(piece);
        }
    }
    if inputs.len() > 1 {
        let cols = (parts.len() as f64).sqrt().ceil() as i32;
        let w = parts.iter().map(|p| p.pixels.width()).max().unwrap() as i32 + 24;
        let h = parts.iter().map(|p| p.pixels.height()).max().unwrap() as i32 + 24;
        for (i, p) in parts.iter_mut().enumerate() {
            p.x = i as i32 % cols * w;
            p.y = i as i32 / cols * h;
        }
    }
    *before = Some(sheet.into());
    Ok((parts, inputs.len()))
}

#[test]
fn jpeg_phone_orientation() {
    use image::codecs::jpeg::JpegEncoder;
    let mut bytes = Vec::new();
    let img = image::RgbImage::new(48, 24);
    JpegEncoder::new(&mut bytes).encode_image(&img).unwrap();
    // Little-endian EXIF orientation 6 means rotate 90 degrees clockwise.
    let tag=b"\xff\xe1\x00\x22Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    bytes.splice(2..2, tag.iter().copied());
    let path = std::env::temp_dir().join(format!("restitch-exif-{}.jpg", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    let im = decode(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!((im.width(), im.height()), (24, 48));
}
