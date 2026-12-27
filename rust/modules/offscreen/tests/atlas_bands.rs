// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_atlas::{make_atlas, make_atlas_bands, Typeface};
use std::path::Path;

#[test]
fn all_renderer_strikes_match_flat_atlas_and_metrics() {
    let font = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts/mono.ttf");
    for cw in (5..=32).chain([40, 48, 64, 80, 96]) {
        let flat = make_atlas(&font, cw).unwrap();
        let mut count = 0;
        let mut ptr = None;
        let glyphs = make_atlas_bands(&font, cw, |y, w, h, bytes| {
            assert_eq!(y, count * h);
            assert_eq!(bytes.len(), flat.pixels.len() / 6);
            assert_eq!(bytes.as_ptr(), *ptr.get_or_insert(bytes.as_ptr()));
            assert_eq!(bytes, &flat.pixels[y * w..(y + h) * w]);
            count += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(count, 6);
        let x = Typeface::from_glyphs(&glyphs);
        let y = Typeface::new(&flat);
        assert_eq!(
            x.metric.map(|v| v.map(f32::to_bits)),
            y.metric.map(|v| v.map(f32::to_bits))
        );
        assert_eq!(
            x.shape.map(|v| v.map(f32::to_bits)),
            y.shape.map(|v| v.map(f32::to_bits))
        );
        assert_eq!(x.lookup, y.lookup);
    }
}

#[test]
fn failing_upload_stops_before_emitting_later_bands() {
    let font = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts/mono.ttf");
    let mut count = 0;
    let result = make_atlas_bands(&font, 8, |_, _, _, _| {
        count += 1;
        if count == 2 {
            Err("injected".to_owned())
        } else {
            Ok(())
        }
    });
    assert_eq!(result.unwrap_err(), "injected");
    assert_eq!(count, 2);
}
