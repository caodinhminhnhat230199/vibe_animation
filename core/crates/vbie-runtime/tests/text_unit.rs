use vbie_draw::{Path, Verb};
use vbie_runtime::text::{
    FontData, MAX_FONT_BYTES, MAX_GLYPHS_PER_TEXT, MAX_OUTLINE_VERBS, MAX_TEXT_BYTES, RunSpec,
    TextLayoutSpec, layout_text,
};
use vbie_schema::{TextAlign, TextWrap};

fn roboto() -> FontData {
    let bytes = include_bytes!("../../../../fixtures/fonts/Roboto-Regular.ttf");
    let Some(f) = FontData::parse(bytes) else {
        panic!("Roboto-Regular.ttf should parse cleanly");
    };
    f
}

fn bounds(path: &Path) -> Option<(f32, f32, f32, f32)> {
    let mut xs = path.points.iter().map(|p| p[0]);
    let first_x = xs.next()?;
    let (mut min_x, mut max_x) = (first_x, first_x);
    for x in xs {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
    }
    let mut ys = path.points.iter().map(|p| p[1]);
    let first_y = ys.next()?;
    let (mut min_y, mut max_y) = (first_y, first_y);
    for y in ys {
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    Some((min_x, min_y, max_x, max_y))
}

#[test]
fn parses_valid_font_and_rejects_corrupt_or_oversized() {
    let f = roboto();
    assert!(f.units_per_em() > 0.0);
    assert!(f.ascender() > 0.0);
    assert!(f.descender() < 0.0);
    assert!(FontData::parse(&[]).is_none());
    assert!(FontData::parse(&[1, 2, 3, 4, 5]).is_none());
    let oversized = vec![0u8; MAX_FONT_BYTES + 1];
    assert!(FontData::parse(&oversized).is_none());
}

#[test]
fn shapes_latin_and_vietnamese_into_valid_cubic_paths() {
    let font = roboto();
    let out = layout_text(&TextLayoutSpec {
        width: 300.0,
        height: 80.0,
        align: TextAlign::Left,
        wrap: TextWrap::NoWrap,
        line_height: 1.2,
        letter_spacing: 0.0,
        runs: &[RunSpec {
            text: "Xin ch\u{00e0}o vbie! \u{0110}\u{1eb9}p l\u{1eaf}m.",
            font: Some(&font),
            font_size: 24.0,
        }],
    });
    assert_eq!(out.run_paths.len(), 1);
    let path = &out.run_paths[0];
    assert!(!path.verbs.is_empty());
    assert!(path.verbs.contains(&Verb::Cubic));
    assert!(out.content_width > 50.0 && out.content_height > 10.0);

    // Every verb matches expected point count (Move=1, Line=1, Cubic=3, Close=0).
    let expected_pts: usize = path
        .verbs
        .iter()
        .map(|v| match v {
            Verb::Move | Verb::Line => 1,
            Verb::Cubic => 3,
            Verb::Close => 0,
        })
        .sum();
    assert_eq!(path.points.len(), expected_pts);
    assert!(path.points.iter().flatten().all(|v| v.is_finite()));
}

#[test]
fn aligns_left_center_right_inside_box() {
    let font = roboto();
    let measure = |align| {
        let out = layout_text(&TextLayoutSpec {
            width: 240.0,
            height: 60.0,
            align,
            wrap: TextWrap::NoWrap,
            line_height: 1.2,
            letter_spacing: 0.0,
            runs: &[RunSpec {
                text: "Hi",
                font: Some(&font),
                font_size: 24.0,
            }],
        });
        bounds(&out.run_paths[0])
    };
    let Some((l0, _, l1, _)) = measure(TextAlign::Left) else {
        panic!("left missing bounds");
    };
    let Some((c0, _, c1, _)) = measure(TextAlign::Center) else {
        panic!("center missing bounds");
    };
    let Some((r0, _, r1, _)) = measure(TextAlign::Right) else {
        panic!("right missing bounds");
    };
    assert!(l0 < -110.0 && c0 > l0 && r0 > c0);
    assert!(r1 > 105.0 && c1 < r1 && l1 < c1);
    assert!((c0 + c1).abs() < 2.0, "centered box around x=0: {c0}..{c1}");
}

#[test]
fn wraps_words_and_explicit_newlines_with_char_fallback() {
    let font = roboto();
    let single = layout_text(&TextLayoutSpec {
        width: 80.0,
        height: 160.0,
        align: TextAlign::Left,
        wrap: TextWrap::NoWrap,
        line_height: 1.2,
        letter_spacing: 0.0,
        runs: &[RunSpec {
            text: "Alpha Beta Gamma",
            font: Some(&font),
            font_size: 20.0,
        }],
    });
    let wrapped = layout_text(&TextLayoutSpec {
        width: 80.0,
        height: 160.0,
        align: TextAlign::Left,
        wrap: TextWrap::Wrap,
        line_height: 1.2,
        letter_spacing: 0.0,
        runs: &[RunSpec {
            text: "Alpha\nBeta Gamma",
            font: Some(&font),
            font_size: 20.0,
        }],
    });
    assert!(wrapped.content_height > single.content_height * 2.0);
    assert!(wrapped.content_width <= 82.0);

    // Oversized single token without spaces wraps by character.
    let long_word = layout_text(&TextLayoutSpec {
        width: 50.0,
        height: 200.0,
        align: TextAlign::Left,
        wrap: TextWrap::Wrap,
        line_height: 1.2,
        letter_spacing: 0.0,
        runs: &[RunSpec {
            text: "MMMMMMMMMM",
            font: Some(&font),
            font_size: 20.0,
        }],
    });
    assert!(long_word.content_height > 40.0);
    assert!(long_word.content_width <= 55.0);
}

#[test]
fn respects_letter_spacing_line_height_and_multi_run() {
    let font = roboto();
    let tight = layout_text(&TextLayoutSpec {
        width: 400.0,
        height: 100.0,
        align: TextAlign::Left,
        wrap: TextWrap::NoWrap,
        line_height: 1.0,
        letter_spacing: 0.0,
        runs: &[
            RunSpec {
                text: "AA",
                font: Some(&font),
                font_size: 20.0,
            },
            RunSpec {
                text: "BB\nCC",
                font: Some(&font),
                font_size: 30.0,
            },
        ],
    });
    let spaced = layout_text(&TextLayoutSpec {
        width: 400.0,
        height: 100.0,
        align: TextAlign::Left,
        wrap: TextWrap::NoWrap,
        line_height: 2.0,
        letter_spacing: 8.0,
        runs: &[
            RunSpec {
                text: "AA",
                font: Some(&font),
                font_size: 20.0,
            },
            RunSpec {
                text: "BB\nCC",
                font: Some(&font),
                font_size: 30.0,
            },
        ],
    });
    assert_eq!(tight.run_paths.len(), 2);
    assert!(spaced.content_width > tight.content_width + 20.0);
    assert!(spaced.content_height > tight.content_height * 1.5);
    let Some((_, _, _, max_y_t)) = bounds(&tight.run_paths[1]) else {
        panic!("tight bounds");
    };
    let Some((_, _, _, max_y_s)) = bounds(&spaced.run_paths[1]) else {
        panic!("spaced bounds");
    };
    assert!(max_y_s > max_y_t);
}

#[test]
fn handles_empty_runs_auto_size_and_non_finite_metrics() {
    let empty = layout_text(&TextLayoutSpec {
        width: 0.0,
        height: 0.0,
        align: TextAlign::Left,
        wrap: TextWrap::NoWrap,
        line_height: 1.2,
        letter_spacing: 0.0,
        runs: &[],
    });
    assert!(empty.run_paths.is_empty());
    assert_eq!((empty.content_width, empty.content_height), (0.0, 0.0));

    let font = roboto();
    let auto_box = layout_text(&TextLayoutSpec {
        width: 0.0,
        height: 0.0,
        align: TextAlign::Center,
        wrap: TextWrap::Wrap,
        line_height: f32::NAN,
        letter_spacing: f32::INFINITY,
        runs: &[RunSpec {
            text: "Auto",
            font: Some(&font),
            font_size: -5.0,
        }],
    });
    assert_eq!(auto_box.run_paths.len(), 1);
    assert!(auto_box.content_width > 10.0);
    assert!(auto_box.content_height > 10.0);
    let Some((x0, _, x1, _)) = bounds(&auto_box.run_paths[0]) else {
        panic!("auto bounds");
    };
    assert!((x0 + x1).abs() < 3.0);
}

#[test]
fn letter_spacing_keeps_combining_marks_aligned_to_base_glyph() {
    let font = roboto();
    let plain = layout_text(&TextLayoutSpec {
        width: 300.0,
        height: 80.0,
        align: TextAlign::Left,
        wrap: TextWrap::NoWrap,
        line_height: 1.2,
        letter_spacing: 0.0,
        runs: &[RunSpec {
            text: "a\u{0301}b",
            font: Some(&font),
            font_size: 24.0,
        }],
    });
    let spaced = layout_text(&TextLayoutSpec {
        width: 300.0,
        height: 80.0,
        align: TextAlign::Left,
        wrap: TextWrap::NoWrap,
        line_height: 1.2,
        letter_spacing: 24.0,
        runs: &[RunSpec {
            text: "a\u{0301}b",
            font: Some(&font),
            font_size: 24.0,
        }],
    });
    // The acute accent renders above 'a' (near the left edge of the box) with or without letter_spacing,
    // while 'b' shifts by +24px. Find the highest subpath contour (the accent) and confirm its X did not shift +24px.
    let highest_x = |path: &Path| -> f32 {
        let mut best_y = f32::MAX;
        let mut best_x = 0.0;
        let mut pt_i = 0;
        for &v in &path.verbs {
            match v {
                Verb::Move | Verb::Line => {
                    let [px, py] = path.points[pt_i];
                    pt_i += 1;
                    if py < best_y {
                        best_y = py;
                        best_x = px;
                    }
                }
                Verb::Cubic => {
                    for p in &path.points[pt_i..pt_i + 3] {
                        if p[1] < best_y {
                            best_y = p[1];
                            best_x = p[0];
                        }
                    }
                    pt_i += 3;
                }
                Verb::Close => {}
            }
        }
        best_x
    };
    let (_, _, max_x_p, _) = bounds(&plain.run_paths[0]).unwrap_or_default();
    let (_, _, max_x_s, _) = bounds(&spaced.run_paths[0]).unwrap_or_default();
    assert!(max_x_s > max_x_p + 20.0);
    let accent_x_plain = highest_x(&plain.run_paths[0]);
    let accent_x_spaced = highest_x(&spaced.run_paths[0]);
    assert!(
        (accent_x_spaced - accent_x_plain).abs() < 1.0,
        "combining accent shifted horizontally under letterSpacing: {accent_x_plain} -> {accent_x_spaced}"
    );
}

#[test]
fn bounds_hostile_text_and_glyph_counts() {
    let font = roboto();
    let huge_str = "@".repeat(MAX_TEXT_BYTES + 2048);
    let out = layout_text(&TextLayoutSpec {
        width: 1000.0,
        height: 1000.0,
        align: TextAlign::Left,
        wrap: TextWrap::Wrap,
        line_height: 1.2,
        letter_spacing: 0.0,
        runs: &[RunSpec {
            text: &huge_str,
            font: Some(&font),
            font_size: 24.0,
        }],
    });
    assert_eq!(out.run_paths.len(), 1);
    assert!(out.run_paths[0].verbs.len() <= MAX_OUTLINE_VERBS);
    assert!(out.run_paths[0].verbs.len() > MAX_OUTLINE_VERBS - 128);
    let expected_pts: usize = out.run_paths[0]
        .verbs
        .iter()
        .map(|v| match v {
            Verb::Move | Verb::Line => 1,
            Verb::Cubic => 3,
            Verb::Close => 0,
        })
        .sum();
    assert_eq!(out.run_paths[0].points.len(), expected_pts);

    // 5,000 '.' glyphs cap cleanly at MAX_GLYPHS_PER_TEXT.
    let dots = ".".repeat(MAX_GLYPHS_PER_TEXT + 500);
    let dots_out = layout_text(&TextLayoutSpec {
        width: 1000.0,
        height: 1000.0,
        align: TextAlign::Left,
        wrap: TextWrap::NoWrap,
        line_height: 1.2,
        letter_spacing: 0.0,
        runs: &[RunSpec {
            text: &dots,
            font: Some(&font),
            font_size: 24.0,
        }],
    });
    let close_count = dots_out.run_paths[0]
        .verbs
        .iter()
        .filter(|v| matches!(v, Verb::Close))
        .count();
    assert_eq!(close_count, MAX_GLYPHS_PER_TEXT);

    // Missing font yields empty path without panic.
    let no_font = layout_text(&TextLayoutSpec {
        width: 100.0,
        height: 40.0,
        align: TextAlign::Center,
        wrap: TextWrap::NoWrap,
        line_height: 1.2,
        letter_spacing: 0.0,
        runs: &[RunSpec {
            text: "No font",
            font: None,
            font_size: 24.0,
        }],
    });
    assert_eq!(no_font.run_paths.len(), 1);
    assert!(no_font.run_paths[0].verbs.is_empty());
}
