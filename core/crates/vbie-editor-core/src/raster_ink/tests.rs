use super::*;
use crate::raster_artwork::RasterRegion;
use crate::raster_joints::owners;
use crate::raster_parts::outlined;

const SIDE: u32 = 200;
const YELLOW: [u8; 4] = [255, 210, 60, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const BROWN: [u8; 4] = [74, 44, 26, 255];

fn paint(color: impl Fn(u32, u32) -> [u8; 4]) -> Pixmap {
    let mut image = Pixmap::new(SIDE, SIDE).expect("pixmap");
    for (at, pixel) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        *pixel = color(at as u32 % SIDE, at as u32 / SIDE);
    }
    image
}

fn square(from: f32, to: f32) -> Vec<[f32; 2]> {
    vec![[from, from], [to, from], [to, to], [from, to]]
}

fn within(x: u32, y: u32, from: u32, to: u32) -> bool {
    (from..to).contains(&x) && (from..to).contains(&y)
}

/// A white board (60..140) with a 4 px brown stroke outside it, on a yellow body with a brown line (x 98..102)
/// that runs into the stroke from above.
fn board() -> Pixmap {
    paint(|x, y| {
        if within(x, y, 60, 140) {
            WHITE
        } else if within(x, y, 56, 144) || ((98..102).contains(&x) && y < 60) {
            BROWN
        } else {
            YELLOW
        }
    })
}

#[test]
fn a_part_keeps_its_whole_stroke_wherever_the_rough_outline_cuts_it() {
    let image = board();
    // Short of the stroke, at its inner edge, mid-stroke, and past it.
    for (from, to) in [
        (70.0, 130.0),
        (68.0, 132.0),
        (64.0, 136.0),
        (60.0, 140.0),
        (58.0, 142.0),
        (53.0, 147.0),
    ] {
        let mut owner = owners(&image, &[square(0.0, 200.0), square(from, to)]);
        let stroke = claim_outlines(&image, &mut owner, &[None, Some(0)]);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let at = (y * SIDE + x) as usize;
                if within(x, y, 56, 144) {
                    assert_eq!(owner[at], 1, "outline {from}: {x},{y} belongs to the board");
                } else if !within(x, y, 53, 147) {
                    assert_eq!(owner[at], 0, "outline {from}: {x},{y} belongs to the body");
                }
                if within(x, y, 56, 144) && !within(x, y, 60, 140) {
                    assert!(stroke[at], "outline {from}: {x},{y} is stroke");
                }
            }
        }
    }
}

#[test]
fn a_grandparent_gives_up_the_stroke_and_a_sibling_does_not() {
    let image = board();
    let regions = [
        square(0.0, 200.0),
        square(150.0, 190.0),
        square(59.0, 141.0),
    ];
    let sliced = owners(&image, &regions);
    // The board hangs from part 1, whose parent owns the stroke.
    let mut chained = sliced.clone();
    claim_outlines(&image, &mut chained, &[None, Some(0), Some(1)]);
    assert_eq!(chained[(100 * SIDE + 57) as usize], 2);
    // Without an ancestor holding it, the stroke stays.
    let mut siblings = sliced.clone();
    claim_outlines(&image, &mut siblings, &[None, None, Some(1)]);
    assert!(siblings == sliced, "ownership changed");
}

#[test]
fn a_part_without_a_stroke_leaves_the_parents_nearby_line_alone() {
    // A yellow patch cut from a yellow body, 4 px from a line that belongs to the body.
    let image = paint(|x, _| {
        if (104..108).contains(&x) {
            BROWN
        } else {
            YELLOW
        }
    });
    let mut owner = owners(&image, &[square(0.0, 200.0), square(60.0, 100.0)]);
    let before = owner.clone();
    claim_outlines(&image, &mut owner, &[None, Some(0)]);
    assert!(owner == before, "ownership changed");
}

#[test]
fn a_dark_parent_or_an_unlined_part_changes_nothing() {
    let dark = paint(|x, y| if within(x, y, 60, 140) { WHITE } else { BROWN });
    let plain = paint(|x, y| if within(x, y, 60, 140) { WHITE } else { YELLOW });
    for image in [dark, plain] {
        let mut owner = owners(&image, &[square(0.0, 200.0), square(58.0, 142.0)]);
        let before = owner.clone();
        let stroke = claim_outlines(&image, &mut owner, &[None, Some(0)]);
        assert!(owner == before, "ownership changed");
        assert!(!stroke.contains(&true));
    }
}

const FACE: Option<usize> = Some(0);

fn circle(radius: f32) -> Vec<[f32; 2]> {
    (0..32)
        .map(|step| {
            let turn = step as f32 * std::f32::consts::TAU / 32.0;
            [100.0 + radius * turn.cos(), 100.0 + radius * turn.sin()]
        })
        .collect()
}

/// Distance of a pixel's center from the middle of the picture.
fn from_middle(x: u32, y: u32) -> f32 {
    (x as f32 - 99.5).hypot(y as f32 - 99.5)
}

fn unchanged(image: &Pixmap, outlines: &[Vec<[f32; 2]>], parents: &[Option<usize>]) {
    let mut owner = owners(image, outlines);
    let before = owner.clone();
    let stroke = claim_outlines(image, &mut owner, parents);
    assert!(owner == before, "ownership changed");
    assert!(!stroke.contains(&true));
}

fn regions(outlines: &[Vec<[f32; 2]>], parents: &[Option<usize>]) -> Vec<RasterRegion> {
    let normal = |&[x, y]: &[f32; 2]| [x / SIDE as f32, y / SIDE as f32];
    outlines
        .iter()
        .zip(parents)
        .map(|(outline, &parent)| RasterRegion {
            name: "part".into(),
            outline: outline.iter().map(normal).collect(),
            pivot: None,
            parent,
        })
        .collect()
}

#[test]
fn a_pupil_is_not_the_outline_of_its_shine() {
    // Four times the usual side: `owners` leaves a pupil this thin some pixels only when it is drawn larger.
    let side = SIDE * 4;
    let mut image = Pixmap::new(side, side).expect("pixmap");
    for (at, pixel) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (at as u32 % side, at as u32 / side);
        *pixel = match (x as f32 - 399.5).hypot(y as f32 - 399.5) {
            r if r < 8.0 => WHITE,
            r if r < 18.0 => BROWN,
            r if r < 50.0 => WHITE,
            _ => YELLOW,
        };
    }
    // Outlines in units of the usual side.
    let outlines = [square(0.0, 200.0), circle(12.5), circle(4.75), circle(2.25)];
    let parents = [None, FACE, Some(1), Some(2)];
    let scaled = outlines
        .clone()
        .map(|outline| outline.iter().map(|[x, y]| [x * 4.0, y * 4.0]).collect());
    let mut owner = owners(&image, &scaled);
    let before = owner.clone();
    claim_outlines(&image, &mut owner, &parents);
    let pupil = |owner: &[u8]| owner.iter().filter(|&&part| part == 2).count();
    assert!(pupil(&before) > 0 && pupil(&owner) * 2 >= pupil(&before));
    let parts = outlined(&image, &regions(&outlines, &parents)).expect("every part has pixels");
    assert_eq!(parts.len(), 4);
}

#[test]
fn a_dark_strap_keeps_the_ink_around_a_bell() {
    let image = paint(|x, y| match from_middle(x, y) {
        r if r < 5.0 => YELLOW,
        _ if (94..106).contains(&y) => BROWN,
        _ => WHITE,
    });
    let strap = vec![[0.0, 94.0], [200.0, 94.0], [200.0, 106.0], [0.0, 106.0]];
    unchanged(
        &image,
        &[square(0.0, 200.0), strap, circle(5.0)],
        &[None, FACE, Some(1)],
    );
}

#[test]
fn a_dark_band_drawn_on_a_light_parent_keeps_its_ink() {
    // The band is no part of its own, so its light parent has plenty of other pixels: only the ink running on
    // past the bell on both sides tells it from an outline.
    let image = paint(|x, y| match from_middle(x, y) {
        r if r < 5.0 => WHITE,
        _ if (92..108).contains(&y) => BROWN,
        _ => YELLOW,
    });
    unchanged(&image, &[square(0.0, 200.0), circle(5.0)], &[None, FACE]);
}

#[test]
fn an_unlined_part_leaves_a_line_it_touches() {
    // The line runs along one side of the white patch.
    let image = paint(|x, y| {
        if within(x, y, 60, 140) {
            WHITE
        } else if (140..144).contains(&x) {
            BROWN
        } else {
            YELLOW
        }
    });
    unchanged(
        &image,
        &[square(0.0, 200.0), square(60.0, 140.0)],
        &[None, FACE],
    );
}

#[test]
fn an_unlined_part_leaves_two_lines_meeting_at_its_corner() {
    let image = paint(|x, y| {
        if within(x, y, 60, 140) {
            WHITE
        } else if (140..144).contains(&x) || (140..144).contains(&y) {
            BROWN
        } else {
            YELLOW
        }
    });
    unchanged(
        &image,
        &[square(0.0, 200.0), square(60.0, 140.0)],
        &[None, FACE],
    );
}

#[test]
fn a_touching_sibling_does_not_take_the_outline_first() {
    const PINK: [u8; 4] = [250, 140, 120, 255];
    let image = paint(|x, y| match from_middle(x, y) {
        r if r < 30.0 => WHITE,
        r if r < 34.0 => BROWN,
        _ if (80..120).contains(&x) && (130..150).contains(&y) => PINK,
        _ => YELLOW,
    });
    let blush = vec![[80.0, 134.0], [120.0, 134.0], [120.0, 150.0], [80.0, 150.0]];
    let mut owner = owners(&image, &[square(0.0, 200.0), blush, circle(30.0)]);
    claim_outlines(&image, &mut owner, &[None, FACE, FACE]);
    for (at, &part) in owner.iter().enumerate() {
        let (x, y) = (at as u32 % SIDE, at as u32 / SIDE);
        if (31.0..33.0).contains(&from_middle(x, y)) {
            assert_eq!(part, 2, "{x},{y} is the eye's outline");
        }
    }
}

#[test]
fn a_blended_stroke_moves_whole_and_stays_opaque() {
    // A round board with a 5 px stroke, blended over about 1 px on both sides.
    let mix = |a: [u8; 4], b: [u8; 4], t: f32| -> [u8; 4] {
        std::array::from_fn(|c| (f32::from(a[c]) * (1.0 - t) + f32::from(b[c]) * t).round() as u8)
    };
    let image = paint(|x, y| {
        let r = from_middle(x, y);
        let inside = mix(WHITE, BROWN, (r - 39.5).clamp(0.0, 1.0));
        mix(inside, YELLOW, (r - 44.5).clamp(0.0, 1.0))
    });
    let outlines = [square(0.0, 200.0), circle(41.0)];
    let mut owner = owners(&image, &outlines);
    claim_outlines(&image, &mut owner, &[None, FACE]);
    for (at, &part) in owner.iter().enumerate() {
        let r = from_middle(at as u32 % SIDE, at as u32 / SIDE);
        if r < 45.2 {
            assert_eq!(
                part, 1,
                "radius {r} is the board, its stroke or the blend past it"
            );
        } else if r > 47.0 {
            assert_eq!(part, 0, "radius {r} is the body");
        }
    }
    let parts = outlined(&image, &regions(&outlines, &[None, FACE])).expect("parts");
    let board = &parts[1].image;
    let middle = [board.width() as f32 / 2.0, board.height() as f32 / 2.0];
    for (at, pixel) in board.data().as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (at as u32 % board.width(), at as u32 / board.width());
        let r = (x as f32 + 0.5 - middle[0]).hypot(y as f32 + 0.5 - middle[1]);
        if r < 44.0 {
            assert_eq!(pixel[3], 255, "radius {r} is not feathered");
        }
    }
}

#[test]
fn a_strip_of_the_parent_beside_the_background_is_not_a_leftover() {
    // The body goes on behind the board and shows 6 px of itself on the far side, then ends.
    let image = paint(|x, y| {
        if within(x, y, 60, 140) {
            WHITE
        } else if within(x, y, 56, 144) {
            BROWN
        } else if (10..150).contains(&x) && (56..144).contains(&y) {
            YELLOW
        } else {
            [0; 4]
        }
    });
    let mut owner = owners(&image, &[square(0.0, 200.0), square(60.0, 140.0)]);
    claim_outlines(&image, &mut owner, &[None, FACE]);
    assert_eq!(owner[(100 * SIDE + 142) as usize], 1);
    assert_eq!(owner[(100 * SIDE + 147) as usize], 0);
}

#[test]
fn a_parts_own_dark_band_does_not_cost_it_its_outline() {
    // A board that is mostly one thick dark band, which meets the stroke on both sides.
    let image = paint(|x, y| {
        if within(x, y, 60, 140) && !(75..125).contains(&y) {
            WHITE
        } else if within(x, y, 56, 144) {
            BROWN
        } else {
            YELLOW
        }
    });
    let mut owner = owners(&image, &[square(0.0, 200.0), square(58.0, 142.0)]);
    claim_outlines(&image, &mut owner, &[None, FACE]);
    for (x, y) in [(100, 57), (100, 142), (57, 66), (142, 134)] {
        assert_eq!(
            owner[(y * SIDE + x) as usize],
            1,
            "{x},{y} is the board's stroke"
        );
    }
}

/// Pixels within 200 x 200 that an arm's stroke covers: 5 px above, below and right of a 60 x 40 arm that is open at
/// its shoulder on the left.
fn arm_stroke(x: u32, y: u32) -> bool {
    let arm = |x0: u32, x1: u32, y0: u32, y1: u32| (x0..x1).contains(&x) && (y0..y1).contains(&y);
    arm(70, 135, 75, 125) && !arm(70, 130, 80, 120)
}

#[test]
fn an_arm_in_the_bodys_color_gets_its_stroke_through_the_open_shoulder() {
    let image = paint(|x, y| if arm_stroke(x, y) { BROWN } else { YELLOW });
    for past in [-4.0, 0.0, 3.0] {
        let arm = vec![
            [70.0, 80.0 - past],
            [130.0 + past, 80.0 - past],
            [130.0 + past, 120.0 + past],
            [70.0, 120.0 + past],
        ];
        let mut owner = owners(&image, &[square(0.0, 200.0), arm]);
        claim_outlines(&image, &mut owner, &[None, FACE]);
        for (at, &part) in owner.iter().enumerate() {
            let (x, y) = (at as u32 % SIDE, at as u32 / SIDE);
            if arm_stroke(x, y) && x >= 80 {
                assert_eq!(part, 1, "outline {past}: {x},{y} is the arm's stroke");
            } else if !(60..=137).contains(&x) || !(73..127).contains(&y) {
                assert_eq!(part, 0, "outline {past}: {x},{y} is the body");
            }
        }
    }
}

#[test]
fn a_thick_dark_collar_keeps_the_ink_around_a_bell() {
    // Drawn so large that the collar is thinner than the widest stroke.
    let side = 1000;
    let mut image = Pixmap::new(side, side).expect("pixmap");
    for (at, pixel) in image
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (x, y) = (at as u32 % side, at as u32 / side);
        *pixel = if (x as f32 - 499.5).hypot(y as f32 - 499.5) < 9.0 {
            WHITE
        } else if (490..510).contains(&y) && (300..700).contains(&x) {
            BROWN
        } else {
            YELLOW
        };
    }
    let collar = vec![
        [300.0, 490.0],
        [700.0, 490.0],
        [700.0, 510.0],
        [300.0, 510.0],
    ];
    let bell = circle(9.0)
        .iter()
        .map(|[x, y]| [x + 400.0, y + 400.0])
        .collect();
    unchanged(
        &image,
        &[square(0.0, 1000.0), collar, bell],
        &[None, FACE, Some(1)],
    );
}

#[test]
fn a_lined_iris_keeps_its_outline_in_a_thin_eye_white() {
    const GREEN: [u8; 4] = [60, 170, 90, 255];
    let image = paint(|x, y| match from_middle(x, y) {
        r if r < 28.0 => GREEN,
        r if r < 32.0 => BROWN,
        r if r < 42.0 => WHITE,
        _ => YELLOW,
    });
    let mut owner = owners(&image, &[square(0.0, 200.0), circle(42.0), circle(29.0)]);
    claim_outlines(&image, &mut owner, &[None, FACE, Some(1)]);
    assert_eq!(owner[(100 * SIDE + 130) as usize], 2);
    assert!(owner.contains(&1), "the eye white keeps some pixels");
}

#[test]
fn an_eye_on_a_mostly_black_head_gets_its_outline() {
    let image = paint(|x, y| match from_middle(x, y) {
        r if r < 20.0 => YELLOW,
        r if r < 24.0 => BROWN,
        r if r < 50.0 => WHITE,
        _ => BROWN,
    });
    let mut owner = owners(&image, &[square(0.0, 200.0), circle(21.0)]);
    claim_outlines(&image, &mut owner, &[None, FACE]);
    for (at, &part) in owner.iter().enumerate() {
        let r = from_middle(at as u32 % SIDE, at as u32 / SIDE);
        if r < 24.0 {
            assert_eq!(part, 1, "radius {r} is the eye or its outline");
        } else if r > 27.0 {
            assert_eq!(part, 0, "radius {r} is the head");
        }
    }
}

#[test]
fn a_claim_may_not_empty_an_ancestor() {
    let image = Pixmap::new(4, 1).expect("pixmap");
    let scene = Scene {
        colors: image.data().as_chunks::<4>().0,
        ink: vec![false; 4],
        fringe: vec![false; 4],
        size: (4, 1),
        max_width: 4,
    };
    assert!(scene.leaves_ancestors(&[0, 1, 1, NONE], &[0, 1, 2, NONE]));
    assert!(!scene.leaves_ancestors(&[0, 1, 1, NONE], &[0, 2, 2, NONE]));
}
