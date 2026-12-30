use barro_render::{render_grid, render_view, RenderOptions, View};
use barro_sdf::{Node, Program, Vec3};

const OPTIONS: RenderOptions = RenderOptions {
    mode: barro_render::Mode::Clay,
    size: 96,
    supersample: 1,
};

fn is_background(p: &image::Rgb<u8>) -> bool {
    p.0.iter().all(|&c| c > 235)
}

#[test]
fn sphere_covers_the_expected_area() {
    // The view frames the model with an 8% margin, so the disc of a sphere has
    // radius 1 / 1.08 of the half image.
    let program = Program::compile(&Node::sphere(Vec3::ZERO, 1.0, 0));
    let image = render_view(&program, View::Front, OPTIONS);
    let covered = image.pixels().filter(|p| !is_background(p)).count() as f32;
    let r = 48.0 / 1.08;
    let expected = std::f32::consts::PI * r * r;
    assert!(
        (covered - expected).abs() / expected < 0.05,
        "{covered} vs {expected}"
    );
    assert!(!is_background(image.get_pixel(48, 48)));
    assert!(is_background(image.get_pixel(2, 2)));
}

#[test]
fn views_look_from_the_documented_sides() {
    // A big sphere at the origin and a small one on an axis: the image is
    // centred on the pair, so the centroid of the pixels leans to the big one.
    let lean = |axis: Vec3, view| {
        let program = Program::compile(&Node::blend(
            Node::sphere(Vec3::ZERO, 0.3, 0),
            Node::sphere(axis, 0.1, 1),
            0.0,
        ));
        let image = render_view(&program, view, OPTIONS);
        let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
        for (x, y, p) in image.enumerate_pixels() {
            if !is_background(p) {
                sx += x as f32;
                sy += y as f32;
                n += 1.0;
            }
        }
        (sx / n - 48.0, sy / n - 48.0)
    };
    assert!(
        lean(Vec3::X, View::Front).0 < 0.0,
        "+X is to the right in the front view"
    );
    assert!(
        lean(Vec3::Y, View::Front).1 > 0.0,
        "+Y is up in the front view"
    );
    assert!(
        lean(Vec3::Z, View::Side).0 > 0.0,
        "+Z is to the left in the side view"
    );
    assert!(
        lean(Vec3::Y, View::Side).1 > 0.0,
        "+Y is up in the side view"
    );
    assert!(
        lean(Vec3::X, View::Top).0 < 0.0,
        "+X is to the right in the top view"
    );
    assert!(
        lean(Vec3::Z, View::Top).1 < 0.0,
        "+Z is at the bottom in the top view"
    );
}

#[test]
fn grid_holds_four_views() {
    let program = Program::compile(&Node::ellipsoid(Vec3::ZERO, Vec3::new(1.0, 0.4, 0.6), 0));
    let image = render_grid(&program, OPTIONS);
    assert_eq!(image.dimensions(), (194, 194));
    for (cx, cy) in [(48, 48), (146, 48), (48, 146), (146, 146)] {
        assert!(!is_background(image.get_pixel(cx, cy)));
    }
}

#[test]
fn render_is_deterministic() {
    let program = Program::compile(&Node::blend(
        Node::sphere(Vec3::new(-0.4, 0.0, 0.0), 0.6, 0),
        Node::ellipsoid(Vec3::new(0.4, 0.0, 0.0), Vec3::new(0.5, 0.3, 0.4), 1),
        0.25,
    ));
    let a = render_grid(&program, OPTIONS);
    let b = render_grid(&program, OPTIONS);
    assert_eq!(a.as_raw(), b.as_raw());
}

fn count(image: &image::RgbImage, wanted: impl Fn(&image::Rgb<u8>) -> bool) -> usize {
    image.pixels().filter(|p| wanted(p)).count()
}

#[test]
fn silhouette_is_black_on_white_with_the_area_of_the_shape() {
    let program = Program::compile(&Node::sphere(Vec3::ZERO, 1.0, 0));
    let options = RenderOptions {
        mode: barro_render::Mode::Silhouette,
        ..OPTIONS
    };
    let image = render_view(&program, View::Front, options);
    let black = count(&image, |p| p.0 == [0, 0, 0]);
    let white = count(&image, |p| p.0 == [255, 255, 255]);
    assert_eq!(black + white, 96 * 96, "nothing but black and white");
    // A disc of radius 1 in a frame of half side 1.08.
    let expected = std::f32::consts::PI / (2.0 * 1.08f32).powi(2) * 96.0 * 96.0;
    assert!(
        (black as f32 - expected).abs() < 0.03 * expected,
        "{black} vs {expected}"
    );
}

#[test]
fn parts_mode_paints_each_part_in_its_colour() {
    let node = Node::blend(
        Node::sphere(Vec3::new(-1.0, 0.0, 0.0), 0.8, 0),
        Node::sphere(Vec3::new(1.0, 0.0, 0.0), 0.8, 1),
        0.0,
    );
    let options = RenderOptions {
        mode: barro_render::Mode::Parts,
        ..OPTIONS
    };
    let image = render_view(&Program::compile(&node), View::Front, options);
    // Part 0 is orange (more red than blue), part 1 is blue.
    let left = image.get_pixel(24, 48).0;
    let right = image.get_pixel(72, 48).0;
    assert!(left[0] > left[2] + 40, "{left:?}");
    assert!(right[2] > right[0] + 40, "{right:?}");
    assert_eq!(barro_render::part_color_name(1), "blue");
    assert_eq!(barro_render::part_color(13), barro_render::part_color(1));
}

#[test]
fn curvature_mode_tells_bumps_from_creases() {
    // A big ball with a small bump on the front, and a groove next to it.
    let ball = Node::sphere(Vec3::ZERO, 1.0, 0);
    let bump = Node::sphere(Vec3::new(-0.4, 0.0, 0.95), 0.12, 1);
    let groove = Node::sphere(Vec3::new(0.4, 0.0, 1.0), 0.15, 2);
    let node = Node::carve(Node::blend(ball, bump, 0.02), groove, 0.02);
    let options = RenderOptions {
        size: 192,
        supersample: 1,
        mode: barro_render::Mode::Curvature,
    };
    let image = render_view(&Program::compile(&node), View::Front, options);
    let at = |x: f32, y: f32| {
        let scale = 192.0 / (2.0 * 1.08);
        image
            .get_pixel(((x + 1.08) * scale) as u32, ((1.08 - y) * scale) as u32)
            .0
    };
    let (bump, groove, plain) = (at(-0.4, 0.0), at(0.4, 0.0), at(0.0, 0.55));
    assert!(bump[0] > bump[2] + 60, "the bump is red: {bump:?}");
    assert!(groove[2] > groove[0] + 60, "the groove is blue: {groove:?}");
    assert!(
        plain[0].abs_diff(plain[2]) < 40,
        "the rest is grey: {plain:?}"
    );
}

#[test]
fn compare_puts_both_versions_at_one_scale() {
    let small = Program::compile(&Node::sphere(Vec3::ZERO, 0.5, 0));
    let big = Program::compile(&Node::sphere(Vec3::ZERO, 1.0, 0));
    let image = barro_render::render_compare(&small, &big, OPTIONS);
    assert_eq!(image.dimensions(), (96 * 2 + 2, 96 * 2 + 2));
    let filled = |ox: u32, oy: u32| {
        (0..96u32 * 96)
            .filter(|i| !is_background(image.get_pixel(ox + i % 96, oy + i / 96)))
            .count() as f32
    };
    let ratio = filled(0, 98) / filled(0, 0);
    assert!(
        (ratio - 4.0).abs() < 0.3,
        "twice the radius is four times the area: {ratio}"
    );
    assert_eq!(&barro_render::png(&image)[1..4], b"PNG");
}

#[test]
fn a_close_grid_is_centred_on_the_place_and_keeps_the_rest_of_the_model() {
    use barro_sdf::Aabb;
    let knob = Node::sphere(Vec3::new(0.9, 0.6, 0.6), 0.1, 1);
    let place = knob.bounds();
    let model = Node::blend(Node::sphere(Vec3::ZERO, 1.0, 0), knob, 0.0);
    let program = Program::compile(&model);
    let options = RenderOptions {
        mode: barro_render::Mode::Parts,
        ..OPTIONS
    };
    let (image, closer) = barro_render::render_grid_close(&program, options, &place);
    assert_eq!(image.dimensions(), (96 * 2 + 2, 96 * 2 + 2));
    assert!(closer > 3.0 && closer < 6.0, "{closer}");
    let knob_colour = barro_render::part_color(1);
    let near = |p: &image::Rgb<u8>, c: [u8; 3]| (0..3).all(|i| p.0[i].abs_diff(c[i]) < 90);
    // The knob is in the middle of the front, side and top views, and the
    // ball it sits on is still there around it.
    for (ox, oy) in [(0, 0), (98, 0), (98, 98)] {
        assert!(near(image.get_pixel(ox + 48, oy + 48), knob_colour));
        let ball = (0..96u32 * 96)
            .map(|i| image.get_pixel(ox + i % 96, oy + i / 96))
            .filter(|p| !is_background(p) && !near(p, knob_colour))
            .count();
        assert!(ball > 96 * 96 / 4, "{ball}");
    }
    // A place as large as the model, or larger, is the plain grid.
    let all = Aabb::new(Vec3::splat(-5.0), Vec3::splat(5.0));
    let (_, closer) = barro_render::render_grid_close(&program, options, &all);
    assert_eq!(closer, 1.0);
}

#[test]
fn a_mesh_that_was_read_is_grey_beside_the_clay() {
    use barro_sdf::{sample_grid, Field, Vec3A, REFERENCE};
    let ball = Program::compile(&Node::sphere(Vec3::ZERO, 0.5, 0));
    let (cell, side) = (1.0 / 32.0, 49usize);
    let origin = Vec3A::splat(-0.5 * (side - 1) as f32 * cell);
    let values = sample_grid(&ball, origin, cell, [side; 3], f32::INFINITY);
    let field = std::sync::Arc::new(Field::new(origin.into(), cell, [side as u32; 3], values));
    let program = Program::compile(&Node::blend(
        Node::grid(field, Vec3::new(-0.6, 0.0, 0.0), REFERENCE),
        Node::sphere(Vec3::new(0.6, 0.0, 0.0), 0.5, 0),
        0.0,
    ));
    let image = render_view(&program, View::Front, OPTIONS);
    // Left of the middle the mesh, right of it the clay.
    let (mesh, clay) = (image.get_pixel(26, 48).0, image.get_pixel(70, 48).0);
    let warmth = |p: [u8; 3]| p[0] as i32 - p[2] as i32;
    assert!(warmth(mesh) < 0, "the mesh is a cool grey: {mesh:?}");
    assert!(warmth(clay) > 20, "the clay is warm: {clay:?}");
    assert_eq!(
        barro_render::part_color_name(REFERENCE),
        "grey",
        "and has its own name in the legend"
    );
}
