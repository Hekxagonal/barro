use barro_render::{render_grid, render_view, RenderOptions, View};
use barro_sdf::{Node, Program, Vec3};

const OPTIONS: RenderOptions = RenderOptions {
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
