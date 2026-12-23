use barro_render::outline::{
    agreement, differences, figures, fit, match_text, name_views, overlays, Kind, Mask,
    OutlineError, Place, Placement,
};
use barro_render::{render_turnaround, RenderOptions, View};
use barro_sdf::{Node, Program, Vec3};
use image::{DynamicImage, Rgba, RgbaImage};

const BODY: u16 = 0;
const HEAD: u16 = 1;
const EARS: u16 = 2;
const BELLY: u16 = 3;

/// What changes from the figure of the sheet to the model compared with it.
#[derive(Clone, Copy, Default)]
struct Change {
    no_ears: bool,
    deep_belly: bool,
    scale: f32,
    moved: Vec3,
}

/// A small figure with a snout, so that its two sides differ.
fn figure(change: Change) -> Program {
    let s = if change.scale > 0.0 {
        change.scale
    } else {
        1.0
    };
    let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z) * s + change.moved;
    let mut node = Node::ellipsoid(at(0.0, 1.0, 0.0), Vec3::new(0.6, 0.8, 0.5) * s, BODY);
    let belly = if change.deep_belly {
        Node::sphere(at(0.0, 0.9, 0.75), 0.45 * s, BELLY)
    } else {
        Node::sphere(at(0.0, 0.9, 0.3), 0.4 * s, BELLY)
    };
    node = Node::blend(node, belly, 0.05 * s);
    node = Node::blend(
        node,
        Node::sphere(at(0.0, 2.1, 0.0), 0.55 * s, HEAD),
        0.1 * s,
    );
    node = Node::blend(
        node,
        Node::sphere(at(0.0, 2.0, 0.5), 0.25 * s, HEAD),
        0.05 * s,
    );
    if !change.no_ears {
        for x in [-0.4, 0.4] {
            node = Node::blend(node, Node::sphere(at(x, 2.7, 0.0), 0.2 * s, EARS), 0.05 * s);
        }
    }
    Program::compile(&node)
}

/// The figures of the turnaround of a program: front, right, back, left.
fn sheet_of(program: &Program) -> Vec<Mask> {
    let options = RenderOptions {
        size: 512,
        ..RenderOptions::default()
    };
    let sheet = DynamicImage::ImageRgb8(render_turnaround(program, options));
    let sheet = figures(&sheet, "sheet.png").expect("the turnaround is a good sheet");
    assert_eq!(sheet.figures.len(), 4);
    sheet.figures.into_iter().map(|f| f.mask).collect()
}

const NAMES: [View; 4] = [View::Front, View::Side, View::Back, View::Left];

fn named(masks: &[Mask]) -> Vec<(View, &Mask)> {
    NAMES.into_iter().zip(masks).collect()
}

fn name(part: u16) -> Option<String> {
    ["body", "head", "ears", "belly"]
        .get(part as usize)
        .map(|n| n.to_string())
}

fn disc(image: &mut RgbaImage, cx: i64, cy: i64, radius: i64, color: Rgba<u8>) {
    for y in cy - radius..=cy + radius {
        for x in cx - radius..=cx + radius {
            let inside = (x - cx).pow(2) + (y - cy).pow(2) <= radius * radius;
            if inside && x >= 0 && y >= 0 && x < image.width() as i64 && y < image.height() as i64 {
                image.put_pixel(x as u32, y as u32, color);
            }
        }
    }
}

const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
const GREY: Rgba<u8> = Rgba([128, 128, 128, 255]);
const CLEAR: Rgba<u8> = Rgba([0, 0, 0, 0]);

fn cut(image: RgbaImage) -> Result<Vec<Mask>, OutlineError> {
    figures(&DynamicImage::ImageRgba8(image), "sheet.png")
        .map(|sheet| sheet.figures.into_iter().map(|f| f.mask).collect())
}

#[test]
fn a_transparent_and_a_plain_background_give_the_same_mask() {
    let mut clear = RgbaImage::from_pixel(200, 160, CLEAR);
    let mut plain = RgbaImage::from_pixel(200, 160, WHITE);
    disc(&mut clear, 90, 80, 50, GREY);
    disc(&mut plain, 90, 80, 50, GREY);
    let (clear, plain) = (cut(clear).unwrap(), cut(plain).unwrap());
    assert_eq!(clear.len(), 1);
    assert_eq!(clear, plain);
    assert_eq!((clear[0].width(), clear[0].height()), (101, 101));
}

#[test]
fn pictures_that_cannot_be_cut_are_refused() {
    let gradient = RgbaImage::from_fn(200, 160, |x, _| Rgba([(x * 255 / 199) as u8, 90, 90, 255]));
    assert!(matches!(
        cut(gradient),
        Err(OutlineError::Background { .. })
    ));

    let mut border = RgbaImage::from_pixel(200, 160, WHITE);
    disc(&mut border, 60, 80, 30, GREY);
    disc(&mut border, 190, 80, 30, GREY);
    assert_eq!(
        cut(border),
        Err(OutlineError::Border {
            file: "sheet.png".into(),
            figure: 2,
            side: "on the right"
        })
    );

    let empty = RgbaImage::from_pixel(200, 160, WHITE);
    assert!(matches!(cut(empty), Err(OutlineError::Empty { .. })));

    let mut five = RgbaImage::from_pixel(600, 160, WHITE);
    for i in 0..5 {
        disc(&mut five, 60 + i * 120, 80, 40, GREY);
    }
    assert_eq!(
        cut(five),
        Err(OutlineError::TooMany {
            file: "sheet.png".into(),
            figures: 5
        })
    );
}

#[test]
fn a_sheet_is_cut_into_its_figures_from_left_to_right() {
    let mut sheet = RgbaImage::from_pixel(600, 200, WHITE);
    disc(&mut sheet, 100, 100, 60, GREY);
    disc(&mut sheet, 300, 100, 40, GREY);
    disc(&mut sheet, 500, 100, 50, GREY);
    // A small part floating over the second figure stays with it.
    disc(&mut sheet, 300, 40, 8, GREY);
    let found = cut(sheet).unwrap();
    assert_eq!(found.len(), 3);
    let sizes: Vec<_> = found.iter().map(|m| (m.width(), m.height())).collect();
    assert_eq!(sizes, [(121, 121), (81, 109), (101, 101)]);

    let mut rows = RgbaImage::from_pixel(300, 400, WHITE);
    disc(&mut rows, 150, 100, 60, GREY);
    disc(&mut rows, 150, 300, 60, GREY);
    assert!(matches!(cut(rows), Err(OutlineError::Rows { .. })));
}

#[test]
fn two_figures_whose_boxes_overlap_are_still_two() {
    // A tail that reaches under the next figure, as on a generated sheet.
    let mut sheet = RgbaImage::from_pixel(400, 300, WHITE);
    disc(&mut sheet, 100, 150, 60, GREY);
    for x in 100..230 {
        disc(&mut sheet, x, 260, 6, GREY);
    }
    disc(&mut sheet, 290, 120, 80, GREY);
    let found = cut(sheet).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[1].width(), 161);
}

#[test]
fn a_ring_keeps_its_hole() {
    let mut ring = RgbaImage::from_pixel(200, 200, WHITE);
    disc(&mut ring, 100, 100, 70, GREY);
    disc(&mut ring, 100, 100, 30, WHITE);
    let found = cut(ring).unwrap();
    assert_eq!(found.len(), 1);
    assert!(!found[0].get(70, 70));
    assert!(found[0].get(10, 70));
}

#[test]
fn back_and_left_are_the_mirror_images_of_front_and_side() {
    let program = figure(Change::default());
    for (view, opposite) in [(View::Front, View::Back), (View::Side, View::Left)] {
        let (a, b) = (
            Mask::from_program(&program, view),
            Mask::from_program(&program, opposite).mirrored(),
        );
        let differ = (0..a.height() as i64)
            .flat_map(|y| (0..a.width() as i64).map(move |x| (x, y)))
            .filter(|&(x, y)| a.get(x, y) != b.get(x, y))
            .count();
        assert!(differ * 500 < a.area(), "{view:?}: {differ} pixels differ");
    }
    // The snout points to the left of the side view and to the right of the left one.
    let side = Mask::from_program(&program, View::Side);
    let (left, _, right, _) = side.bounds().unwrap();
    assert!(256 - left > right - 256);
}

fn compare(
    masks: &[Mask],
    views: &[View],
    program: &Program,
) -> (
    Placement,
    Vec<Vec<barro_render::outline::Difference>>,
    String,
) {
    let set: Vec<(View, &Mask)> = views.iter().copied().zip(masks).collect();
    let placement = fit(&set, program).expect("the model is not empty");
    let laid = overlays(&set, program, &placement);
    let lines = differences(&laid, program, placement.height);
    let text = match_text(&laid, &lines, &placement, &name);
    (placement, lines, text)
}

#[test]
fn a_model_agrees_with_its_own_turnaround() {
    let program = figure(Change::default());
    let masks = sheet_of(&program);
    let (placement, lines, text) = compare(&masks, &NAMES, &program);
    for placed in &placement.views {
        assert!(
            placed.overlap >= 0.99,
            "{:?}: {}",
            placed.view,
            placed.overlap
        );
    }
    assert!(lines.iter().all(|l| l.is_empty()), "{text}");
    assert!(
        text.contains("the outlines agree at every height"),
        "{text}"
    );
    assert!((placement.height - 2.7).abs() < 0.03, "{text}");
    let pairs = agreement(&named(&masks));
    assert_eq!(pairs.len(), 2);
    assert!(pairs.iter().all(|pair| pair.2 >= 0.98));
}

#[test]
fn a_missing_part_is_listed_where_it_is_missing() {
    let masks = sheet_of(&figure(Change::default()));
    let program = figure(Change {
        no_ears: true,
        ..Change::default()
    });
    let (placement, lines, text) = compare(&masks[..3], &NAMES[..3], &program);
    // The rest still lines up: the reference keeps its own height.
    assert!((placement.height - 2.7).abs() < 0.06, "{text}");
    let first = &lines[0][0];
    assert_eq!(first.kind, Kind::Missing, "{text}");
    assert_eq!(first.place, Place::Above, "{text}");
    assert!(first.low > 2.5 && first.high > 2.8, "{text}");
    assert_eq!(first.part, Some(HEAD), "{text}");
    assert!(
        text.contains("the model has nothing: missing, above `head`"),
        "{text}"
    );
    assert!(text.contains("back: as the front"), "{text}");
}

#[test]
fn the_search_undoes_a_scale_and_a_move() {
    let masks = sheet_of(&figure(Change::default()));
    let program = figure(Change {
        scale: 1.3,
        moved: Vec3::new(0.7, -2.0, 0.4),
        ..Change::default()
    });
    let (placement, _, text) = compare(&masks[..3], &NAMES[..3], &program);
    for placed in &placement.views {
        assert!(placed.overlap >= 0.98, "{text}");
    }
    assert!((placement.height - 2.7 * 1.3).abs() < 0.05, "{text}");
}

#[test]
fn a_deeper_belly_is_excess_towards_the_front_in_the_side_view() {
    let masks = sheet_of(&figure(Change::default()));
    let program = figure(Change {
        deep_belly: true,
        ..Change::default()
    });
    let (_, lines, text) = compare(&masks[..3], &NAMES[..3], &program);
    assert!(lines[0].is_empty() && lines[2].is_empty(), "{text}");
    let first = &lines[1][0];
    assert_eq!(
        (first.kind, first.part),
        (Kind::Excess, Some(BELLY)),
        "{text}"
    );
    assert!(
        text.contains("in excess, mostly `belly`, towards the front"),
        "{text}"
    );
}

#[test]
fn a_side_named_the_wrong_way_round_is_pointed_out() {
    let program = figure(Change::default());
    let masks = sheet_of(&program);
    let wrong = [View::Front, View::Left, View::Back];
    let (_, _, text) = compare(&masks[..3], &wrong, &program);
    assert!(
        text.contains("the left view agrees more as \"right\""),
        "{text}"
    );
    let (_, _, text) = compare(&masks[..3], &NAMES[..3], &program);
    assert!(!text.contains("agrees more"), "{text}");
}

#[test]
fn the_placement_is_the_same_on_two_runs() {
    let masks = sheet_of(&figure(Change::default()));
    let program = figure(Change {
        no_ears: true,
        scale: 0.9,
        ..Change::default()
    });
    let set = named(&masks);
    assert_eq!(fit(&set, &program), fit(&set, &program));
}

#[test]
fn the_words_of_a_set_are_checked() {
    let views = name_views(&["front", "skip", "Back"], 3, "sheet.png").unwrap();
    assert_eq!(views, [Some(View::Front), None, Some(View::Back)]);
    let error = name_views(&["front", "right"], 3, "sheet.png").unwrap_err();
    assert_eq!(
        error.to_string(),
        "sheet.png has 3 figures and `views` names 2"
    );
    let error = name_views(&["three-quarter"], 1, "sheet.png").unwrap_err();
    assert_eq!(error.to_string(), "unknown view `three-quarter`");
    let error = name_views(&["front", "front"], 2, "sheet.png").unwrap_err();
    assert_eq!(error.to_string(), "`views` names \"front\" twice");
}
