use super::*;
use image::Rgba;

fn piece(pixels: RgbaImage) -> Piece {
    Piece {
        pixels,
        textured: false,
        x: 0,
        y: 0,
    }
}

fn mixed() -> Book {
    // Two unrelated tears with the same paper color and dimensions.
    let half = |seed: u32, right: bool| {
        piece(RgbaImage::from_fn(140, 180, |x, y| {
            let cut = 100 + ((y * seed + 3 * y * y + 17 * y / 7) % 40);
            let x = x + if right { 100 } else { 0 };
            if (x >= cut) == right {
                if (25..40).contains(&y) || (80..100).contains(&y) {
                    if seed == 17 {
                        Rgba([20, 40, 150, 255])
                    } else {
                        Rgba([140, 20, 30, 255])
                    }
                } else {
                    Rgba([225, 210, 185, 255])
                }
            } else {
                Rgba([0; 4])
            }
        }))
    };
    let orphan = piece(RgbaImage::from_pixel(90, 120, Rgba([176, 190, 205, 255])));
    Book::new(vec![
        half(17, false),
        half(22, true),
        orphan,
        half(17, true),
        half(22, false),
    ])
}
fn check_ids(book: &Book, n: usize) {
    let mut ids = vec![];
    for page in &book.pages {
        assert!(!page.parts.is_empty());
        for len in [page.ids.len(), page.originals.len(), page.angles.len()] {
            assert_eq!(page.parts.len(), len)
        }
        ids.extend_from_slice(&page.ids);
    }
    ids.sort_unstable();
    assert_eq!(ids, (1..=n).collect::<Vec<_>>());
}

#[test]
fn mixed_pages_and_orphan() {
    for mode in [Mode::Auto, Mode::Fixed, Mode::Outline] {
        let mut book = mixed();
        book.join(mode).unwrap();
        check_ids(&book, 5);
        assert_eq!(
            book.pages.iter().map(|p| p.ids.clone()).collect::<Vec<_>>(),
            [vec![1, 4], vec![2, 5], vec![3]]
        );
        assert_eq!(book.pages[0].confidence(), "High confidence");
        let layout = book.active().layout();
        book.join(Mode::Fixed).unwrap();
        book.join(mode).unwrap();
        assert_eq!(book.active().layout(), layout);
        check_ids(&book, 5);
    }
}

#[test]
fn blank_edges_are_not_matches() {
    for mode in [Mode::Auto, Mode::Print, Mode::Fixed] {
        let mut book = Book::new(
            (0..3)
                .map(|i| {
                    piece(RgbaImage::from_pixel(
                        200 + i,
                        250,
                        Rgba([245, 244, 243, 255]),
                    ))
                })
                .collect(),
        );
        book.join(mode).unwrap();
        assert_eq!(book.pages.len(), 3);
        check_ids(&book, 3);
    }
}
#[test]
fn move_split_merge_preserves_pixels() {
    let mut book = mixed();
    book.join(Mode::Auto).unwrap();
    book.active_mut().rotate();
    let before = book.active().parts[1].pixels.clone();
    book.transfer(Some(1), 3).unwrap();
    assert_eq!(book.current, 3);
    assert_eq!(book.active().ids, [4]);
    assert!(book.active().parts[0].pixels == before);
    book.transfer(None, 0).unwrap();
    assert_eq!(book.pages.len(), 3);
    assert_eq!(book.active().ids, [1, 4]);
    assert_eq!(book.active().confidence(), "Manual grouping");
    book.transfer(Some(0), 1).unwrap();
    book.current = 0;
    book.transfer(None, 1).unwrap();
    assert_eq!(book.current, 0);
    assert_eq!(book.active().ids, [2, 5, 1, 4]);
    assert!(book.active().parts[3].pixels == before);
    assert!(book.transfer(Some(8), 1).is_err());
    check_ids(&book, 5);
}

#[test]
fn all_pages_pdf() {
    let mut book = mixed();
    book.join(Mode::Auto).unwrap();
    book.current = 1;
    let bytes = pdf::encode(&book.pages, true, Default::default()).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Count 3 "));
    assert_eq!(text.matches("/Subtype /Image").count(), 3);
    let offset = text
        .split("startxref\n")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let xref = std::str::from_utf8(&bytes[offset..]).unwrap();
    assert!(xref.starts_with("xref\n0 12"));
    for (i, row) in xref.lines().skip(3).take(11).enumerate() {
        let start = row[..10].parse::<usize>().unwrap();
        assert!(bytes[start..].starts_with(format!("{} 0 obj", i + 1).as_bytes()));
    }
    std::fs::write("target/mixed-pages.pdf", bytes).unwrap();
}

#[test]
#[ignore = "requires RESTITCH_PHOTO and RESTITCH_NEW"]
fn newspaper_with_extra_piece() {
    for (var, count) in [("RESTITCH_NEW", 13), ("RESTITCH_PHOTO", 6)] {
        let path = PathBuf::from(std::env::var_os(var).unwrap());
        let mut parts = input::read(Some(&path), 48).unwrap().0;
        parts.push(piece(RgbaImage::from_pixel(
            320,
            345,
            Rgba([222, 220, 216, 255]),
        )));
        let mut scrap = piece(RgbaImage::from_fn(290, 255, |x, y| {
            let jitter = (y * 37 + 11 * y * y) % 17;
            let inside =
                x > jitter + y / 4 && x < 280 - jitter - y / 3 && y > (x * 37 + x * x) % 19;
            if inside {
                Rgba([223, 216, 198, 255])
            } else {
                Rgba([0; 4])
            }
        }));
        scrap.textured = true;
        parts.push(scrap);
        let mut book = Book::new(parts);
        book.join(Mode::Auto).unwrap();
        check_ids(&book, count + 2);
        assert_eq!(
            book.pages.iter().map(|p| p.parts.len()).collect::<Vec<_>>(),
            [count, 1, 1]
        );
        assert_eq!(book.pages[1].ids, [count + 1]);
        assert_eq!(book.pages[2].ids, [count + 2]);
        std::fs::write(
            format!("target/{var}.pdf"),
            pdf::encode(&book.pages, true, Default::default()).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn canvas_drag_to_another_page() {
    let ctx = Context::default();
    let mut desk = Desk {
        book: mixed(),
        ..Default::default()
    };
    desk.align(&ctx, true);
    desk.preview = false;
    let frame = |desk: &mut Desk, events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(920., 680.))),
            events,
            ..Default::default()
        };
        let mut center = Pos2::ZERO;
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                desk.page_bar(ui);
                center = ui.available_rect_before_wrap().center();
                desk.canvas(ui);
            });
        });
        center
    };
    frame(&mut desk, vec![]);
    let start = frame(&mut desk, vec![]) - vec2(140., 0.);
    let click = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    frame(
        &mut desk,
        vec![Event::PointerMoved(start), click(start, true)],
    );
    assert_eq!(desk.selected, Some(0));
    let dest = desk
        .drop_targets
        .iter()
        .find(|(i, _)| *i == 1)
        .unwrap()
        .1
        .center();
    frame(&mut desk, vec![Event::PointerMoved(dest)]);
    frame(&mut desk, vec![click(dest, false)]);
    assert_eq!(desk.book.current, 1);
    assert_eq!(desk.book.active().ids, [2, 5, 1]);
    assert_eq!(desk.textures.len(), 3);
    check_ids(&desk.book, 5);
}

#[test]
fn many_singles_and_rotated_pairs() {
    let mut book = mixed();
    let mut parts = std::mem::take(&mut book.active_mut().parts);
    for (i, p) in parts.iter_mut().enumerate() {
        p.pixels = paper::rotate(&p.pixels, (i as i32 % 4) * 90);
    }
    for i in 0..14 {
        parts.push(piece(RgbaImage::from_pixel(
            60 + i,
            95,
            Rgba([184, 200, 199, 255]),
        )));
    }
    let mut book = Book::new(parts);
    book.join(Mode::Auto).unwrap();
    assert_eq!(book.pages.len(), 17);
    assert_eq!(book.pages[0].ids, [1, 4]);
    assert_eq!(book.pages[1].ids, [2, 5]);
    check_ids(&book, 19);
}

#[test]
fn background_join_and_preview() {
    let ctx = Context::default();
    let _ = ctx.run(RawInput::default(), |_| {});
    let desk = std::thread::spawn(move || {
        let mut d = Desk {
            book: mixed(),
            ..Default::default()
        };
        Job::Join(true).run(&mut d, &ctx);
        d
    })
    .join()
    .unwrap();
    assert!(desk.preview && desk.composite.is_some());
    check_ids(&desk.book, 5);
}

#[test]
fn processing_keeps_canvas_visible() {
    let ctx = Context::default();
    let mut desk = Desk {
        book: mixed(),
        ..Default::default()
    };
    desk.refresh(&ctx, false);
    let id = desk.textures[0].id();
    let output = ctx.run(RawInput::default(), |ctx| {
        desk.show(ctx, Some(("Joining", 40)))
    });
    assert!(output.shapes.iter().any(|s| s.shape.texture_id() == id));
    assert!(desk.pending.is_none());
}

#[test]
fn project_roundtrip_and_undo() {
    let ctx = Context::default();
    let mut d = Desk {
        book: mixed(),
        repair: true,
        ..Default::default()
    };
    let original = d.state();
    Job::Join(true).run(&mut d, &ctx);
    let joined = d.state();
    d.history(&ctx, true);
    assert!(d.state() == original);
    d.history(&ctx, false);
    assert!(d.state() == joined);
    d.rotate_page(&ctx);
    d.locks.insert(d.book.active().ids[0]);
    d.enhancement = enhance::Options {
        scale: 2,
        text: enhance::Text::Read,
    };
    let locked = d.state();
    d.turn(&ctx, 0, 90);
    d.transfer(&ctx, Some(0), 1);
    d.rotate_page(&ctx);
    d.align(&ctx, true);
    assert!(locked == d.state());
    let path = std::env::temp_dir().join(format!("restitch-{}.restitch", std::process::id()));
    project::save(&d, &path).unwrap();
    let loaded = project::open(&path, &ctx).unwrap();
    assert!(loaded.state() == locked);
    assert!(d.render().unwrap().0 == loaded.render().unwrap().0);
    std::fs::write(&path, b"invalid").unwrap();
    assert!(project::open(&path, &ctx).is_err());
    std::fs::remove_file(path).unwrap();
}
#[test]
fn readme_walkthrough() {
    let ctx = egui::Context::default();
    let mut desk = Desk::default();
    Job::Load(PathBuf::from("sample.png")).run(&mut desk, &ctx);
    desk.threshold = 14;
    Job::Detect.run(&mut desk, &ctx);
    assert_eq!(desk.book.count(), 4);
    Job::Join(true).run(&mut desk, &ctx);
    assert_eq!(desk.book.pages.len(), 1);
    let (page, _, _) = desk.render().unwrap();
    let expected = image::open("sample-reconstructed.png")
        .unwrap()
        .into_rgba8();
    assert_eq!(page.dimensions(), expected.dimensions());
    assert!(
        page == expected,
        "Sample no longer matches the README preview"
    );
}

#[test]
fn auto_detect_trapezoid() {
    let img = RgbaImage::from_fn(320, 300, |x, y| {
        if y > 20 && y < 280 && x > 70 - y / 6 && x < 250 + y / 6 {
            Rgba([235, 232, 216, 255])
        } else {
            Rgba([20, 30, 80, 255])
        }
    });
    let c = assist::perspective(&img).unwrap();
    assert!(c[0].x > c[3].x + 0.08 && flatten::valid(c));
    assert!(assist::perspective(&RgbaImage::new(100, 100)).is_none());
}
#[test]
fn gap_overlay_excludes_background() {
    let mut img = RgbaImage::from_fn(100, 100, |x, y| {
        if (10..90).contains(&x)
            && (10..90).contains(&y)
            && !((30..60).contains(&x) && (30..60).contains(&y))
        {
            Rgba([255; 4])
        } else {
            Rgba([0; 4])
        }
    });
    assert_eq!(assist::gaps(&mut img), 1);
    assert_eq!(img.get_pixel(0, 0)[3], 0);
    assert_eq!(img.get_pixel(40, 40)[3], 255);
}
#[test]
fn snap_to_torn_edge() {
    let mut b = mixed();
    b.join(Mode::Fixed).unwrap();
    let p = &mut b.active_mut().parts;
    let before = (p[1].x, p[1].y);
    p[1].x += 7;
    p[1].y -= 4;
    assert!(matching::snap(p, 1, 12));
    assert_eq!((p[1].x, p[1].y), before);
    p[1].x += 60;
    assert!(!matching::snap(p, 1, 12));
}
#[test]
fn conflicting_stock_separates() {
    let mut b = mixed();
    for c in b.active_mut().parts[3].pixels.pixels_mut() {
        if c[3] > 0 {
            *c = Rgba([12, 70, 220, 255]);
        }
    }
    let groups = matching::groups(&b.active().parts, Mode::Fixed);
    assert!(groups.iter().any(|g| g.indices == [3]));
}

#[test]
#[ignore = "requires RESTITCH_WEBP"]
fn partial_newsprint() {
    let path = PathBuf::from(std::env::var_os("RESTITCH_WEBP").unwrap());
    let parts = input::read(Some(&path), 48).unwrap().0;
    assert_eq!(parts.len(), 7);
    for mode in [Mode::Auto, Mode::Print] {
        let mut book = Book::new(parts.clone());
        book.join(mode).unwrap();
        check_ids(&book, 7);
        assert_eq!(book.pages.len(), 6);
        assert_eq!(book.active().ids, [1, 2]);
        let pair = &book.active().parts;
        assert!(
            matching::bands(&pair[0], &pair[1]),
            "{:?}",
            book.active().layout()
        );
        if mode == Mode::Auto {
            for (name, text) in [
                ("plain", enhance::Text::Off),
                ("clean", enhance::Text::Clean),
                ("read", enhance::Text::Read),
            ] {
                let (img, _, _) = enhance::render(
                    book.active(),
                    true,
                    true,
                    enhance::Options { scale: 4, text },
                )
                .unwrap();
                img.save(format!("target/webp-{name}.png")).unwrap();
                if text == enhance::Text::Read {
                    let (white, _, _) = enhance::render(
                        book.active(),
                        false,
                        true,
                        enhance::Options { scale: 4, text },
                    )
                    .unwrap();
                    white.save("target/read-white.png").unwrap();
                    for (a, b) in img.pixels().zip(white.pixels()) {
                        if a[3] == 255 {
                            assert_eq!(a, b);
                        }
                        assert_eq!(b[3], 255);
                    }
                }
            }
        }
        paper::join(pair, true)
            .unwrap()
            .save("target/newsprint-pair.png")
            .unwrap();
    }
}

#[test]
fn erasing_splitting_history_and_recovery() {
    let ctx = Context::default();
    let img = RgbaImage::from_pixel(120, 100, Rgba([255; 4]));
    let mut d = Desk {
        book: Book::new(vec![piece(img.clone())]),
        zoom: 1.,
        ..Default::default()
    };
    d.refresh(&ctx, false);
    d.editor.before = Some(img.clone().into());
    d.editor.points = vec![pos2(12., 44.), pos2(30., 44.)];
    let before = d.state();
    d.modify(&ctx, 0, false);
    d.record(before.clone());
    assert_eq!(d.book.active().parts[0].pixels.get_pixel(12, 44)[3], 0);
    let erased = d.state();
    d.editor.points = vec![pos2(65., 0.), pos2(65., 100.)];
    d.modify(&ctx, 0, true);
    d.record(erased.clone());
    assert_eq!(d.book.count(), 2);
    assert_eq!(d.book.active().parts[0].pixels.width(), 65);
    assert_eq!(d.book.active().parts[1].x, 65);
    d.history(&ctx, true);
    assert!(d.state() == erased);
    d.history(&ctx, true);
    assert!(d.state() == before);
    d.history(&ctx, false);
    d.history(&ctx, false);
    d.select_piece(0, false);
    d.select_piece(1, true);
    d.group(true);
    d.clear_selection();
    d.select_piece(1, false);
    let dir = std::env::temp_dir().join(format!("restitch-recovery-{}", std::process::id()));
    let file = dir.join("test.restitch");
    jobs::save_recovery(&d, &file).unwrap();
    d.shift(8, 12);
    assert_eq!(d.book.active().parts[0].x, 8);
    assert_eq!(d.book.active().parts[1].x, 73);
    d.locks.insert(1);
    d.shift(1, 4);
    assert_eq!(d.book.active().parts[1].x, 73);
    jobs::save_recovery(&d, &file).unwrap();
    let loaded = project::open(&file, &ctx).unwrap();
    assert!(loaded.state() == d.state());
    assert!(loaded.editor.before.as_deref() == Some(&img));
    assert!(loaded.render().unwrap().0 == d.render().unwrap().0);
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
#[test]
fn compare_and_thumbnails() {
    let ctx = Context::default();
    let mut d = Desk {
        book: mixed(),
        ..Default::default()
    };
    d.editor.before = Some(editor::miniature(d.book.active(), 180).into());
    d.align(&ctx, true);
    d.make_preview(&ctx);
    d.editor.compare = true;
    let _ = ctx.run(RawInput::default(), |ctx| d.show(ctx, None));
    assert_eq!(d.editor.thumbs.len(), 3);
    assert!(d.editor.original.is_some() && d.composite.is_some());
}

#[test]
fn legacy_v6_project() {
    use std::io::Write;
    let path =
        std::env::temp_dir().join(format!("restitch-legacy-{}.restitch", std::process::id()));
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(b"SHR6").unwrap();
    z.write_all(&[1, 0, 1, 1, 0, 0, 1, 0]).unwrap();
    z.write_all(&[0; 8]).unwrap();
    z.write_all(&[1, 1, 0]).unwrap();
    for n in [4i32, 6, 20, -10, 90] {
        z.write_all(&n.to_le_bytes()).unwrap();
    }
    z.write_all(&[255; 96]).unwrap();
    std::fs::write(&path, z.finish().unwrap()).unwrap();
    let loaded = project::open(&path, &Context::default()).unwrap();
    assert!(loaded.locked(0));
    assert_eq!(loaded.book.active().layout(), [(20, -10, 90)]);
    assert_eq!(loaded.render().unwrap().0.dimensions(), (6, 4));
    std::fs::remove_file(path).unwrap();
}
