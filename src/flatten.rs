use eframe::egui::*;
use image::RgbaImage;

pub type Corners = [Pos2; 4];
pub const FULL: Corners = [pos2(0., 0.), pos2(1., 0.), pos2(1., 1.), pos2(0., 1.)];

pub fn valid(c: Corners) -> bool {
    (0..4).all(|i| {
        let a = c[(i + 1) % 4] - c[i];
        let b = c[(i + 2) % 4] - c[(i + 1) % 4];
        a.x * b.y - a.y * b.x > 0.004
    })
}

// Map a unit rectangle back into the photographed plane by homography.
pub fn rectify(src: RgbaImage, c: Corners) -> RgbaImage {
    if c == FULL {
        return src;
    }
    let scale = vec2((src.width() - 1) as f32, (src.height() - 1) as f32);
    let [a, b, d, e] = c.map(|p| p.to_vec2() * scale);
    let cross = |v: Vec2, u: Vec2| v.x * u.y - v.y * u.x;
    let t = a - b + d - e;
    let det = cross(b - d, e - d);
    if det.abs() < 0.001 {
        return src;
    }
    let g = cross(t, e - d) / det;
    let h = cross(b - d, t) / det;
    let width = ((b - a).length().max((d - e).length()).round() as u32 + 1).clamp(2, 2500);
    let height = ((e - a).length().max((d - b).length()).round() as u32 + 1).clamp(2, 2500);
    RgbaImage::from_fn(width, height, |x, y| {
        let u = x as f32 / (width - 1) as f32;
        let v = y as f32 / (height - 1) as f32;
        let p = (a + (b * (1. + g) - a) * u + (e * (1. + h) - a) * v) / (1. + g * u + h * v);
        image::imageops::interpolate_bilinear(&src, p.x.clamp(0., scale.x), p.y.clamp(0., scale.y))
            .unwrap()
    })
}

pub fn editor(ui: &mut Ui, img: &TextureHandle, c: &mut Corners) {
    let size = img.size_vec2();
    let space = ui.available_size() - Vec2::splat(36.);
    let (rect, _) = ui.allocate_exact_size(
        size * (space.x / size.x).min(space.y / size.y).max(0.01),
        Sense::hover(),
    );
    let rect = rect.translate(Vec2::splat(18.));
    let paint = ui.painter();
    paint.image(
        img.id(),
        rect,
        Rect::from_min_max(FULL[0], FULL[2]),
        Color32::WHITE,
    );
    let pts = c.map(|p| rect.min + p.to_vec2() * rect.size());
    for (i, &p) in pts.iter().enumerate() {
        let r = ui
            .interact(
                Rect::from_center_size(p, Vec2::splat(32.)),
                ui.id().with(i),
                Sense::drag(),
            )
            .on_hover_cursor(CursorIcon::Grab);
        if r.dragged()
            && let Some(q) = r.interact_pointer_pos()
        {
            c[i] = ((rect.clamp(q) - rect.min) / rect.size()).to_pos2();
        }
        paint.line_segment([p, pts[(i + 1) % 4]], (2., Color32::WHITE));
        paint.circle(p, 10., Color32::BLACK, (2., Color32::WHITE));
        paint.text(
            p,
            Align2::CENTER_CENTER,
            (i + 1).to_string(),
            FontId::proportional(12.),
            Color32::WHITE,
        );
    }
}
#[test]
fn trapezoid() {
    let img = RgbaImage::from_fn(101, 101, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
    let mut c = FULL;
    c[0].x = 0.2;
    c[1].x = 0.8;
    let out = rectify(img, c);
    assert_eq!(out.get_pixel(0, 0)[0], 20);
    assert_eq!(out.get_pixel(out.width() - 1, out.height() - 1)[0], 100);
    assert!(out.get_pixel(out.width() / 2, out.height() / 2)[1].abs_diff(38) <= 1);
    c.swap(0, 1);
    assert!(!valid(c));
}
