use std::sync::Arc;

use barro_sdf::{ellipsoid, smax, smin, sphere, Field, Node, Program, Vec3, Vec3A, FIELD_BLOCK};
use proptest::prelude::*;

fn v3() -> impl Strategy<Value = Vec3A> {
    (-3.0f32..3.0, -3.0f32..3.0, -3.0f32..3.0).prop_map(|(x, y, z)| Vec3A::new(x, y, z))
}

/// Distance from `p` to the surface of an ellipsoid at the origin, by brute
/// force over a dense sampling of the surface.
fn ellipsoid_distance(p: Vec3A, radii: Vec3A) -> f32 {
    let (nu, nv) = (480, 240);
    let mut best = f32::MAX;
    for i in 0..nu {
        let u = i as f32 / nu as f32 * std::f32::consts::TAU;
        for j in 0..=nv {
            let v = j as f32 / nv as f32 * std::f32::consts::PI;
            let s = Vec3A::new(v.sin() * u.cos(), v.cos(), v.sin() * u.sin()) * radii;
            best = best.min((p - s).length());
        }
    }
    best
}

proptest! {
    #[test]
    fn smin_with_zero_k_is_min(a in -5.0f32..5.0, b in -5.0f32..5.0) {
        prop_assert_eq!(smin(a, b, 0.0), a.min(b));
    }

    #[test]
    fn smin_is_bounded_by_min(a in -5.0f32..5.0, b in -5.0f32..5.0, k in 0.001f32..2.0) {
        let s = smin(a, b, k);
        prop_assert!(s <= a.min(b));
        prop_assert!(s >= a.min(b) - k / 6.0 - 1e-6);
    }

    #[test]
    fn smin_is_symmetric(a in -5.0f32..5.0, b in -5.0f32..5.0, k in 0.0f32..2.0) {
        prop_assert_eq!(smin(a, b, k), smin(b, a, k));
    }

    #[test]
    fn smin_equals_min_outside_the_blend(a in -5.0f32..5.0, k in 0.001f32..2.0, gap in 0.0f32..3.0) {
        let b = a + k + gap;
        prop_assert_eq!(smin(a, b, k), a);
    }

    #[test]
    fn smax_is_bounded_by_max(a in -5.0f32..5.0, b in -5.0f32..5.0, k in 0.0f32..2.0) {
        prop_assert!(smax(a, b, k) >= a.max(b));
    }

    #[test]
    fn sphere_matches_analytic(p in v3(), c in v3(), r in 0.05f32..2.0) {
        let program = Program::compile(&Node::sphere(c.into(), r, 0));
        let expected = (p - c).length() - r;
        prop_assert!((program.eval(p) - expected).abs() < 1e-5);
        prop_assert_eq!(program.eval(p), sphere(p, c, r));
    }

    #[test]
    fn ellipsoid_with_equal_radii_is_a_sphere(p in v3(), r in 0.05f32..2.0) {
        prop_assume!(p.length() > 1e-3);
        let d = ellipsoid(p, Vec3A::ZERO, Vec3A::splat(1.0 / r), r);
        prop_assert!((d - (p.length() - r)).abs() < 1e-4);
    }

    #[test]
    fn ellipsoid_sign_is_exact(p in v3(), rx in 0.1f32..2.0, ry in 0.1f32..2.0, rz in 0.1f32..2.0) {
        let radii = Vec3A::new(rx, ry, rz);
        let implicit = (p / radii).length() - 1.0;
        prop_assume!(implicit.abs() > 1e-3);
        let d = ellipsoid(p, Vec3A::ZERO, 1.0 / radii, radii.min_element());
        prop_assert_eq!(d < 0.0, implicit < 0.0);
    }

    /// A blend of exact primitives never overestimates the distance to the
    /// hard union, which is what keeps sphere tracing from crossing the surface.
    #[test]
    fn blend_of_spheres_never_overestimates(
        p in v3(), c1 in v3(), c2 in v3(),
        r1 in 0.1f32..1.5, r2 in 0.1f32..1.5, k in 0.0f32..1.0,
    ) {
        let node = Node::blend(Node::sphere(c1.into(), r1, 0), Node::sphere(c2.into(), r2, 1), k);
        let program = Program::compile(&node);
        let union = sphere(p, c1, r1).min(sphere(p, c2, r2));
        prop_assert!(program.eval(p) <= union + 1e-5);
    }
}

/// The ellipsoid distance is an estimate. Outside the surface, scaled by the
/// program's `step_scale`, it must stay below the true distance.
#[test]
fn ellipsoid_scaled_by_step_scale_never_overestimates() {
    let shapes = [
        Vec3A::new(1.0, 0.5, 0.75),
        Vec3A::new(1.0, 0.2, 1.0),
        Vec3A::new(0.15, 1.2, 0.15),
        Vec3A::new(2.0, 0.1, 0.4),
    ];
    let mut worst = 0.0f32;
    for radii in shapes {
        let program = Program::compile(&Node::ellipsoid(Vec3::ZERO, radii.into(), 0));
        let scale = program.step_scale();
        let n = 9;
        for ix in 0..n {
            for iy in 0..n {
                for iz in 0..n {
                    let p = Vec3A::new(ix as f32, iy as f32, iz as f32) / (n - 1) as f32 * 2.6;
                    let d = program.eval(p);
                    if d <= 0.02 {
                        continue;
                    }
                    let truth = ellipsoid_distance(p, radii);
                    worst = worst.max(d / truth);
                    assert!(
                        d * scale <= truth + 5e-3,
                        "radii {radii:?} p {p:?}: estimate {d} (x{scale}) > true {truth}"
                    );
                }
            }
        }
    }
    println!("worst estimate/true ratio: {worst}");
}

/// Inside too: a ray that crosses a shape carved out steps by this distance,
/// and deep inside a flat ellipsoid the first estimate is several times off.
#[test]
fn ellipsoid_scaled_by_step_scale_never_overestimates_inside() {
    let shapes = [
        Vec3A::new(0.7, 0.26, 0.7),
        Vec3A::new(1.0, 0.5, 0.75),
        Vec3A::new(1.0, 0.1, 1.0),
        Vec3A::new(0.15, 1.2, 0.15),
        Vec3A::new(2.0, 0.1, 0.4),
    ];
    let mut worst = 0.0f32;
    for radii in shapes {
        let program = Program::compile(&Node::ellipsoid(Vec3::ZERO, radii.into(), 0));
        let scale = program.step_scale();
        let n = 8;
        for ix in 0..n {
            for iy in 0..n {
                for iz in 0..n {
                    let p = Vec3A::new(ix as f32, iy as f32, iz as f32) / n as f32 * radii;
                    let d = -program.eval(p);
                    if d <= 0.0 {
                        continue;
                    }
                    let truth = ellipsoid_distance(p, radii);
                    worst = worst.max(d / truth);
                    assert!(
                        d * scale <= truth + 5e-3,
                        "radii {radii:?} p {p:?}: estimate {d} (x{scale}) > true {truth}"
                    );
                }
            }
        }
    }
    println!("worst estimate/true ratio inside: {worst}");
}

#[test]
fn part_follows_the_closest_primitive() {
    let node = Node::blend(
        Node::sphere(Vec3::new(-1.0, 0.0, 0.0), 0.8, 3),
        Node::sphere(Vec3::new(1.0, 0.0, 0.0), 0.8, 7),
        0.3,
    );
    let program = Program::compile(&node);
    assert_eq!(program.sample(Vec3A::new(-1.5, 0.0, 0.0)).part, 3);
    assert_eq!(program.sample(Vec3A::new(1.5, 0.0, 0.0)).part, 7);
}

#[test]
fn mix_follows_the_blend() {
    let (red, blue) = (Vec3A::X, Vec3A::Z);
    let scene = |k| {
        Program::compile(&Node::blend(
            Node::sphere(Vec3::new(-0.5, 0.0, 0.0), 0.6, 0),
            Node::sphere(Vec3::new(0.5, 0.0, 0.0), 0.6, 1),
            k,
        ))
    };
    let smooth = scene(0.4);
    // Far from the fillet each side keeps its own value.
    assert_eq!(smooth.mix(Vec3A::new(-1.1, 0.0, 0.0), &[red, blue]), red);
    assert_eq!(smooth.mix(Vec3A::new(1.1, 0.0, 0.0), &[red, blue]), blue);
    // On the plane between the spheres the two are mixed half and half,
    // and the value changes continuously across it.
    let middle = smooth.mix(Vec3A::new(0.0, 0.5, 0.0), &[red, blue]);
    assert!((middle - (red + blue) * 0.5).length() < 1e-5);
    let (l, r) = (
        smooth.mix(Vec3A::new(-0.01, 0.5, 0.0), &[red, blue]),
        smooth.mix(Vec3A::new(0.01, 0.5, 0.0), &[red, blue]),
    );
    assert!((l - r).length() < 0.1);
    // A hard union does not mix.
    let hard = scene(0.0);
    assert_eq!(hard.mix(Vec3A::new(-0.01, 0.5, 0.0), &[red, blue]), red);
    assert_eq!(hard.mix(Vec3A::new(0.01, 0.5, 0.0), &[red, blue]), blue);
}

#[test]
fn long_chain_and_deep_tree_evaluate() {
    // A chain of 200 blends needs two stack slots, whatever side it grows on.
    let mut left = Node::sphere(Vec3::ZERO, 0.5, 0);
    let mut right = Node::sphere(Vec3::ZERO, 0.5, 0);
    for i in 1..200 {
        let s = Node::sphere(Vec3::new(i as f32 * 0.1, 0.0, 0.0), 0.5, 0);
        left = Node::blend(left, s.clone(), 0.1);
        right = Node::blend(s, right, 0.1);
    }
    let p = Vec3A::new(0.0, 2.0, 0.0);
    let a = Program::compile(&left).eval(p);
    let b = Program::compile(&right).eval(p);
    assert!(a.is_finite() && b.is_finite());

    // A balanced tree of 1024 leaves needs eleven.
    fn tree(depth: u32, x: &mut f32) -> Node {
        if depth == 0 {
            *x += 0.05;
            Node::sphere(Vec3::new(*x, 0.0, 0.0), 0.3, 0)
        } else {
            Node::blend(tree(depth - 1, x), tree(depth - 1, x), 0.05)
        }
    }
    let program = Program::compile(&tree(10, &mut 0.0));
    assert_eq!(program.len(), 2047);
    assert!(program.eval(p).is_finite());
}

#[test]
fn bounds_contain_the_blended_surface() {
    let node = Node::blend(
        Node::sphere(Vec3::new(-0.4, 0.0, 0.0), 0.5, 0),
        Node::ellipsoid(Vec3::new(0.4, 0.1, 0.0), Vec3::new(0.3, 0.6, 0.4), 1),
        0.4,
    );
    let program = Program::compile(&node);
    let b = program.bounds();
    // Every point just outside the box must be outside the shape.
    let n = 24;
    for i in 0..=n {
        for j in 0..=n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let s = b.size();
            for (axis, side) in [(0, 0.0), (0, 1.0), (1, 0.0), (1, 1.0), (2, 0.0), (2, 1.0)] {
                let t = match axis {
                    0 => Vec3::new(side, u, v),
                    1 => Vec3::new(u, side, v),
                    _ => Vec3::new(u, v, side),
                };
                let p = b.min + t * s;
                assert!(program.eval(p.into()) >= -1e-4, "inside at {p:?}");
            }
        }
    }
}

fn radius() -> impl Strategy<Value = f32> {
    0.05f32..1.0
}

proptest! {
    #[test]
    fn capsule_with_equal_radii_is_a_thick_segment(p in v3(), a in v3(), b in v3(), r in radius()) {
        prop_assume!((b - a).length() > 1e-3);
        let program = Program::compile(&Node::capsule(a.into(), b.into(), r, r, 0));
        let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        let expected = (p - (a + (b - a) * t)).length() - r;
        prop_assert!((program.eval(p) - expected).abs() < 1e-4);
    }

    /// A capsule is the union of the spheres between its two ends.
    #[test]
    fn capsule_matches_the_union_of_its_spheres(p in v3(), a in v3(), b in v3(), ra in radius(), rb in radius()) {
        let program = Program::compile(&Node::capsule(a.into(), b.into(), ra, rb, 0));
        let n = 4000;
        let brute = (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                (p - a.lerp(b, t)).length() - (ra + (rb - ra) * t)
            })
            .fold(f32::MAX, f32::min);
        prop_assume!(brute > 0.0);
        prop_assert!((program.eval(p) - brute).abs() < 2e-3, "{} vs {}", program.eval(p), brute);
    }

    #[test]
    fn capsule_never_changes_faster_than_distance(p in v3(), q in v3(), a in v3(), b in v3(), ra in radius(), rb in radius()) {
        let program = Program::compile(&Node::capsule(a.into(), b.into(), ra, rb, 0));
        prop_assert!((program.eval(p) - program.eval(q)).abs() <= (p - q).length() + 1e-4);
    }

    #[test]
    fn mirrored_shape_is_the_shape_at_the_mirrored_point(p in v3(), a in v3(), b in v3(), k in 0.0f32..0.5) {
        let node = Node::carve(
            Node::blend(Node::ellipsoid(a.into(), Vec3::new(0.5, 0.3, 0.7), 0), Node::capsule(a.into(), b.into(), 0.3, 0.1, 1), k),
            Node::sweep(vec![(b.into(), 0.2), (Vec3::ZERO, 0.1), (a.into(), 0.15)], 2),
            k,
        );
        let mirrored = Program::compile(&node.mirrored_x());
        let original = Program::compile(&node);
        let flipped = Vec3A::new(-p.x, p.y, p.z);
        prop_assert!((mirrored.eval(p) - original.eval(flipped)).abs() < 1e-5);
    }

    /// The cheap evaluation must agree with the full one near the surface and
    /// stay on the safe side everywhere else.
    #[test]
    fn eval_near_is_exact_inside_the_band(p in v3(), c in v3(), k in 0.0f32..0.4, band in 0.01f32..0.5) {
        let wave = |z: f32| (0..=12).map(|i| {
            let t = i as f32 / 12.0;
            (Vec3::new(t * 3.0 - 1.5, (t * 6.0).sin() * 0.4, z), 0.12 + 0.1 * t)
        }).collect::<Vec<_>>();
        let node = Node::carve(
            Node::blend(Node::sweep(wave(-1.0), 0), Node::blend(Node::sphere(c.into(), 0.5, 1), Node::sweep(wave(1.2), 2), k), k),
            Node::sweep(vec![(Vec3::new(-2.0, 1.0, 0.0), 0.2), (Vec3::new(2.0, 1.0, 0.0), 0.2)], 3),
            k * 0.5,
        );
        let program = Program::compile(&node);
        let (full, near) = (program.eval(p), program.eval_near(p, band));
        if full.abs() < band {
            prop_assert_eq!(full, near);
        } else {
            prop_assert_eq!(full > 0.0, near > 0.0);
            prop_assert!(near.abs() <= full.abs() + 1e-6);
        }
    }
}

#[test]
fn carve_removes_and_flat_base_cuts() {
    let body = Node::sphere(Vec3::ZERO, 1.0, 0);
    let hole = Node::sphere(Vec3::new(0.0, 0.0, 1.0), 0.4, 1);
    let carved = Program::compile(&Node::carve(body.clone(), hole, 0.05));
    assert!(
        carved.eval(Vec3A::new(0.0, 0.0, 0.8)) > 0.0,
        "the hole is empty"
    );
    assert!(
        carved.eval(Vec3A::new(0.0, 0.0, 0.3)) < 0.0,
        "the rest is still there"
    );
    assert_eq!(
        carved.sample(Vec3A::new(0.0, 0.0, 0.62)).part,
        1,
        "the cavity belongs to the carver"
    );
    assert_eq!(carved.sample(Vec3A::new(0.0, 1.0, 0.0)).part, 0);

    let cut = Program::compile(&Node::flat_base(body, -0.5));
    assert!(
        cut.eval(Vec3A::new(0.0, -0.7, 0.0)) > 0.0,
        "below the plane is empty"
    );
    assert!(
        (cut.eval(Vec3A::new(0.0, -0.4, 0.0)) + 0.1).abs() < 1e-6,
        "0.1 above the cut"
    );
    assert_eq!(cut.bounds().min.y, -0.5);
    assert_eq!(cut.bounds().max.y, 1.0);
}

#[test]
fn sweep_is_the_union_of_its_capsules() {
    let points = vec![
        (Vec3::new(0.0, 0.0, 0.0), 0.3),
        (Vec3::new(0.2, 0.8, 0.0), 0.4),
        (Vec3::new(0.0, 1.6, 0.3), 0.2),
    ];
    let sweep = Program::compile(&Node::sweep(points.clone(), 0));
    let chain = Program::compile(&Node::blend(
        Node::capsule(points[0].0, points[1].0, points[0].1, points[1].1, 0),
        Node::capsule(points[1].0, points[2].0, points[1].1, points[2].1, 0),
        0.0,
    ));
    for i in 0..500 {
        let t = i as f32 * 0.731;
        let p = Vec3A::new(t.sin(), (t * 0.37).cos() * 1.5 + 0.8, (t * 1.9).sin());
        assert_eq!(sweep.eval(p), chain.eval(p));
    }
}

use barro_sdf::{fillet_fade, noise, relief, sample_grid, Brush, Pattern, Spot, Warp};

const UP: Vec3 = Vec3::Y;
const SIDE: Vec3 = Vec3::X;

/// A cheap, repeatable stream of points in a box of half side `half`.
fn scattered(count: usize, half: f32) -> impl Iterator<Item = Vec3A> {
    let mut state = 0x2545_f491u32;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state as f32 / u32::MAX as f32 * 2.0 - 1.0) * half
    };
    (0..count).map(move |_| Vec3A::new(next(), next(), next()))
}

/// Every deformation at once, over a shape with ellipsoids and a sweep.
fn sculpted() -> Node {
    let body = Node::blend_points(
        Node::ellipsoid(Vec3::new(0.0, 0.6, 0.0), Vec3::new(0.5, 0.7, 0.4), 0),
        Node::sweep(
            vec![
                (Vec3::new(0.3, 0.2, 0.0), 0.2),
                (Vec3::new(0.9, 0.6, 0.1), 0.15),
                (Vec3::new(1.2, 1.2, 0.1), 0.1),
            ],
            1,
        ),
        vec![
            (Vec3::new(0.45, 0.5, 0.0), 0.2),
            (Vec3::new(0.35, 0.0, 0.0), 0.05),
        ],
    );
    let twisted = Node::warp(body, Warp::Twist { angle: 0.9 }, Vec3::ZERO, UP, SIDE, 1.3);
    let bent = Node::warp(
        twisted,
        Warp::Bend { angle: 0.5 },
        Vec3::ZERO,
        UP,
        Vec3::Z,
        1.3,
    );
    let tapered = Node::warp(
        bent,
        Warp::Taper { from: 1.0, to: 0.6 },
        Vec3::ZERO,
        UP,
        SIDE,
        1.3,
    );
    let brushed = Node::brush(
        Node::brush(
            tapered,
            Brush::Inflate,
            vec![Vec3::new(0.0, 0.6, 0.4)],
            0.3,
            0.08,
            Vec3::Z,
        ),
        Brush::Crease,
        vec![
            Vec3::new(-0.3, 0.9, 0.3),
            Vec3::new(0.0, 0.95, 0.35),
            Vec3::new(0.3, 0.9, 0.3),
        ],
        0.1,
        0.04,
        Vec3::Z,
    );
    let rough = Node::noise(brushed, 0.12, 0.01, 7);
    let plated = Node::noise(rough, 0.2, 0.02, 3).patterned(Pattern::Cells, Vec3::Y);
    let rough = Node::smooth(
        plated,
        Vec3::new(-0.2, 0.9, 0.3),
        Vec3::new(0.3, 0.7, 0.3),
        0.3,
        0.03,
    );
    let spot = Spot {
        at: Vec3::new(0.0, 0.9, 0.3),
        r: 0.4,
        mirrored: false,
    };
    Node::blend_at(rough.clone(), rough.mirrored_x(), 0.05, spot)
}

#[test]
fn twist_turns_the_tip_and_leaves_the_base() {
    let ball = |y: f32| Node::sphere(Vec3::new(0.5, y, 0.0), 0.2, 0);
    let quarter = std::f32::consts::FRAC_PI_2;
    let twist = |node| {
        Program::compile(&Node::warp(
            node,
            Warp::Twist { angle: quarter },
            Vec3::ZERO,
            UP,
            SIDE,
            1.0,
        ))
    };
    // At the tip the ball has gone a quarter of a turn around the axis.
    let tip = twist(ball(1.0));
    assert!((tip.eval(Vec3A::new(0.0, 1.0, 0.5)) + 0.2).abs() < 1e-4);
    assert!(tip.eval(Vec3A::new(0.5, 1.0, 0.0)) > 0.2);
    // At the base it has not moved.
    let base = twist(ball(0.0));
    assert!((base.eval(Vec3A::new(0.5, 0.0, 0.0)) + 0.2).abs() < 1e-4);
}

#[test]
fn bend_curves_the_axis_into_an_arc() {
    let quarter = std::f32::consts::FRAC_PI_2;
    let straight = Node::capsule(Vec3::ZERO, Vec3::new(0.0, 2.0, 0.0), 0.2, 0.2, 0);
    let bent = Node::warp(
        straight,
        Warp::Bend { angle: quarter },
        Vec3::ZERO,
        UP,
        SIDE,
        2.0,
    );
    let program = Program::compile(&bent);
    // An arc of a quarter of a circle, as long as the axis was.
    let radius = 2.0 / quarter;
    let on_axis = [
        Vec3A::ZERO,
        Vec3A::new(radius * (1.0 - 0.5f32.sqrt()), radius * 0.5f32.sqrt(), 0.0),
        Vec3A::new(radius, radius, 0.0),
    ];
    for p in on_axis {
        assert!(
            (program.eval(p) + 0.2).abs() < 1e-3,
            "{p} gave {}",
            program.eval(p)
        );
    }
    // Where the tip used to be there is nothing now.
    assert!(program.eval(Vec3A::new(0.0, 2.0, 0.0)) > 0.2);
    // The box follows the shape.
    let bounds = bent.bounds();
    assert!(bounds.max.x >= radius + 0.2 && bounds.max.y >= radius + 0.2);
    assert!(
        bounds.max.y < 2.0,
        "the bent box is still as tall as the straight one"
    );
}

#[test]
fn taper_narrows_the_tip() {
    let rod = Node::capsule(Vec3::ZERO, Vec3::new(0.0, 2.0, 0.0), 0.3, 0.3, 0);
    let tapered = Node::warp(
        rod,
        Warp::Taper { from: 1.0, to: 0.5 },
        Vec3::ZERO,
        UP,
        SIDE,
        2.0,
    );
    let program = Program::compile(&tapered);
    assert!(program.eval(Vec3A::new(0.3, 0.0, 0.0)).abs() < 1e-4);
    assert!(program.eval(Vec3A::new(0.15, 2.0, 0.0)).abs() < 1e-4);
    assert!(program.eval(Vec3A::new(0.3, 2.0, 0.0)) > 0.05);
}

#[test]
fn brushes_move_the_surface_only_near_the_stroke() {
    let ball = Node::sphere(Vec3::ZERO, 1.0, 0);
    let top = Vec3::new(0.0, 1.0, 0.0);
    let dab = |brush, amount| {
        Program::compile(&Node::brush(
            ball.clone(),
            brush,
            vec![top],
            0.5,
            amount,
            UP,
        ))
    };
    let surface = |program: &Program| {
        // Height of the surface above the centre of the ball.
        let (mut lo, mut hi) = (0.0f32, 2.0f32);
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if program.eval(Vec3A::new(0.0, mid, 0.0)) < 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    };
    assert!((surface(&dab(Brush::Inflate, 0.1)) - 1.1).abs() < 1e-3);
    assert!((surface(&dab(Brush::Pinch, 0.1)) - 1.1).abs() < 1e-3);
    assert!((surface(&dab(Brush::Crease, 0.1)) - 0.9).abs() < 1e-3);
    assert!((surface(&dab(Brush::Flatten, 0.1)) - 0.9).abs() < 1e-3);
    for brush in [Brush::Inflate, Brush::Pinch, Brush::Crease, Brush::Flatten] {
        let program = dab(brush, 0.1);
        for p in [
            Vec3A::new(0.0, -1.0, 0.0),
            Vec3A::new(1.0, 0.0, 0.0),
            Vec3A::new(0.0, 0.2, 0.9),
        ] {
            assert_eq!(program.eval(p), p.length() - 1.0, "{brush:?} reached {p}");
        }
    }
    // A flattened area is flat: the same height a little to the side.
    let flat = dab(Brush::Flatten, 0.1);
    assert!(flat.eval(Vec3A::new(0.08, 0.9, 0.0)).abs() < 5e-3);
}

#[test]
fn noise_is_smooth_bounded_and_repeatable() {
    let mut largest = 0.0f32;
    for p in scattered(4000, 20.0) {
        let n = noise(p, 3);
        assert!(n.abs() <= 1.0, "noise({p}) = {n}");
        assert_eq!(n, noise(p, 3));
        assert!((noise(p + Vec3A::splat(1e-3), 3) - n).abs() < 0.01);
        largest = largest.max(n.abs());
    }
    assert!(largest > 0.5, "the relief is too faint: {largest}");
    assert_ne!(
        noise(Vec3A::new(0.3, 0.4, 0.5), 1),
        noise(Vec3A::new(0.3, 0.4, 0.5), 2)
    );

    let ball = Node::sphere(Vec3::ZERO, 1.0, 0);
    let rough = Program::compile(&Node::noise(ball, 0.1, 0.02, 0));
    for p in scattered(500, 1.5) {
        assert!((rough.eval(p) - (p.length() - 1.0)).abs() <= 0.02 + 1e-6);
    }
}

#[test]
fn a_mirrored_deformation_is_the_deformation_at_the_mirrored_point() {
    let node = sculpted();
    let (program, mirrored) = (
        Program::compile(&node),
        Program::compile(&node.mirrored_x()),
    );
    for p in scattered(500, 1.8) {
        let flipped = Vec3A::new(-p.x, p.y, p.z);
        assert!((program.eval(p) - mirrored.eval(flipped)).abs() < 1e-5);
    }
}

#[test]
fn deformed_shapes_stay_inside_their_bounds() {
    let node = sculpted();
    let program = Program::compile(&node);
    let bounds = node.bounds();
    for p in scattered(20000, 2.5) {
        if program.eval(p) < 0.0 {
            let (min, max) = (Vec3A::from(bounds.min), Vec3A::from(bounds.max));
            assert!(
                p.cmpge(min).all() && p.cmple(max).all(),
                "{p} is solid and outside the box"
            );
        }
    }
}

#[test]
fn eval_near_matches_eval_inside_the_band_of_a_deformed_shape() {
    let program = Program::compile(&sculpted());
    let band = 0.1;
    for p in scattered(20000, 2.0) {
        let (exact, near) = (program.eval(p), program.eval_near(p, band));
        if exact.abs() < band {
            assert_eq!(exact, near, "at {p}");
        } else {
            assert_eq!(exact < 0.0, near < 0.0, "at {p}");
            assert!(
                near.abs() <= exact.abs() + 1e-5,
                "at {p}: {near} is beyond {exact}"
            );
        }
    }
}

#[test]
fn a_safe_step_never_crosses_a_deformed_surface() {
    let program = Program::compile(&sculpted());
    let (scale, moved) = (program.step_scale(), program.moved());
    assert!(scale > 0.0 && scale < 1.0);
    assert!(moved > 0.15 && moved < 0.32, "{moved}");
    // A grid is off by what it reads between its samples, and what is
    // sculpted on it adds to that.
    let grid = Node::grid(sampled(&lumpy(), 40.0), Vec3::new(0.1, 0.0, -0.2), 0);
    let on_grid = Program::compile(&Node::brush(
        Node::blend(grid, Node::sphere(Vec3::new(0.9, 0.3, 0.0), 0.4, 1), 0.2),
        Brush::Inflate,
        vec![Vec3::new(0.0, 0.8, 0.3)],
        0.4,
        0.08,
        Vec3::Y,
    ));
    assert!(on_grid.moved() > 0.08 + 0.02 && on_grid.moved() < 0.2);
    // A surface moved out is nearer than its primitives say, by that much.
    let grid = Node::grid(sampled(&lumpy(), 40.0), Vec3::ZERO, 0);
    let moved_out = Program::compile(&Node::offset(
        Node::keep(
            Node::blend(grid, Node::sphere(Vec3::new(0.9, 0.3, 0.0), 0.4, 1), 0.2),
            Node::ellipsoid(Vec3::new(0.3, 0.2, 0.0), Vec3::new(1.0, 0.7, 0.6), 2),
        ),
        0.07,
        Some(5),
    ));
    assert!(moved_out.moved() > 0.07 + 0.02 && moved_out.moved() < 0.15);
    for program in [program, on_grid, moved_out] {
        let (scale, moved) = (program.step_scale(), program.moved());
        let mut steps = 0;
        for p in scattered(6000, 2.0) {
            // What the brushes and the relief can hide is taken off first; the
            // rest shrinks with the warps.
            let safe = (program.eval(p) - 2.0 * moved) * scale;
            if safe <= 0.0 {
                continue;
            }
            // Anywhere within the step, the point is still outside.
            for q in scattered(6, 1.0) {
                let step = q.normalize_or_zero() * safe;
                assert!(
                    program.eval(p + step) > 0.0,
                    "a step of {safe} from {p} went inside"
                );
                steps += 1;
            }
        }
        assert!(steps > 5000);
    }
}

/// A body and a limb: distances that are exact outside.
fn lumpy() -> Node {
    Node::blend(
        Node::sphere(Vec3::new(0.0, 0.1, 0.0), 0.6, 3),
        Node::capsule(
            Vec3::new(0.2, 0.3, 0.1),
            Vec3::new(0.7, 0.9, 0.2),
            0.25,
            0.12,
            4,
        ),
        0.0,
    )
}

/// `node` as a field: sampled with `cells` along its longest side, and an
/// eighth of that side of room around it.
fn sampled(node: &Node, cells: f32) -> Arc<Field> {
    let program = Program::compile(node);
    let bounds = program.bounds();
    let cell = bounds.size().max_element() / cells;
    let pad = (cells / 8.0).ceil();
    let origin = Vec3A::from(bounds.min) - Vec3A::splat(pad * cell);
    let dims = (Vec3A::from(bounds.size()) / cell).ceil() + Vec3A::splat(2.0 * pad + 1.0);
    let dims = [dims.x as usize, dims.y as usize, dims.z as usize];
    let values = sample_grid(&program, origin, cell, dims, f32::INFINITY);
    Arc::new(Field::new(
        origin.into(),
        cell,
        dims.map(|n| n as u32),
        values,
    ))
}

#[test]
fn a_grid_reads_the_shape_it_was_sampled_from() {
    let shape = lumpy();
    let exact = Program::compile(&shape);
    let field = sampled(&shape, 64.0);
    let at = Vec3::new(0.4, -0.3, 0.2);
    let node = Node::grid(field.clone(), at, 7);
    let grid = Program::compile(&node);
    let (cell, margin) = (field.cell(), field.margin());
    assert!(margin > 6.0 * cell);
    assert!((grid.moved() - field.slack()).abs() < 1e-6 && field.slack() < cell);
    assert_eq!(grid.step_scale(), 1.0);

    // The box and the farthest points of the solid, within a cell.
    let (bounds, solid) = (exact.bounds(), node.bounds());
    let (low, high) = (bounds.min + at - solid.min, solid.max - bounds.max - at);
    assert!(low.abs().max_element() < 1.5 * cell && high.abs().max_element() < 1.5 * cell);
    for extreme in field.extremes() {
        assert!(exact.eval(extreme.into()).abs() < 1.5 * cell);
    }

    let moved = Vec3A::from(at);
    let mut near = 0;
    for p in scattered(20_000, 1.6) {
        let (was, read) = (exact.eval(p), grid.eval(p + moved));
        assert_eq!(grid.sample(p + moved).part, 7);
        if was.abs() < margin && was > -0.2 {
            // Inside, where the two parts meet, the union is no distance
            // and bends more than a grid follows.
            assert!(
                (was - read).abs() < field.slack(),
                "at {p}: {read} for {was}"
            );
            near += 1;
        } else {
            // Far from the surface, and outside the grid: the side, and
            // never more than the distance.
            assert!((was < 0.0) == (read < 0.0) && read.abs() <= was.abs() + cell);
        }
    }
    assert!(near > 500, "{near}");

    // Nothing jumps where the grid ends.
    let step = Vec3A::new(0.31, 0.57, 0.76) * (0.02 * cell);
    for p in scattered(4000, 1.3) {
        let (a, b) = (grid.eval(p + moved), grid.eval(p + moved + step));
        assert!((a - b).abs() <= 2.0 * step.length() + 1e-5, "at {p}");
    }

    // Mirrored, it is itself at the mirrored point.
    let mirrored = Program::compile(&node.mirrored_x());
    for p in scattered(300, 1.2) {
        let other = Vec3A::new(-p.x, p.y, p.z);
        assert_eq!(mirrored.eval(p), grid.eval(other));
    }
    let b = node.mirrored_x().bounds();
    assert_eq!((b.min.x, b.max.x), (-solid.max.x, -solid.min.x));
}

#[test]
fn a_grid_in_the_bytecode_says_where_its_samples_are() {
    let (first, second) = (sampled(&lumpy(), 20.0), sampled(&sculpted(), 16.0));
    let at = Vec3::new(0.5, 0.0, 0.0);
    let program = Program::compile(&Node::blend(
        Node::blend(
            Node::grid(first.clone(), Vec3::ZERO, 0),
            Node::grid(second.clone(), at, 1),
            0.1,
        ),
        // The same field again is not kept twice.
        Node::grid(first.clone(), at, 2),
        0.0,
    ));
    let code = program.bytecode();
    assert_eq!(code.fields.len(), 2);
    assert!(Arc::ptr_eq(&code.fields[0], &first) && Arc::ptr_eq(&code.fields[1], &second));
    let grids: Vec<&[f32]> = code.ops.chunks(16).filter(|op| op[0] == 22.0).collect();
    assert_eq!(grids.len(), 3);
    let blocks = first.values().len().div_ceil(FIELD_BLOCK) as f32;
    assert_eq!([grids[0][2], grids[1][2], grids[2][2]], [0.0, blocks, 0.0]);
    assert_eq!([grids[0][1], grids[1][1], grids[2][1]], [0.0, 1.0, 2.0]);
    for (op, (field, at)) in grids
        .iter()
        .zip([(&first, Vec3::ZERO), (&second, at), (&first, at)])
    {
        assert_eq!(op[3], field.margin());
        assert_eq!(Vec3::from_slice(&op[4..7]), field.origin() + at);
        assert_eq!(op[7], field.cell());
        assert_eq!(op[8..11], field.dims().map(|n| n as f32));
        // The samples travel in 16 bits: the least of them and the step.
        let (least, step) = field.packing();
        assert_eq!((op[11], op[12]), (least, step));
        let words = field.packed(FIELD_BLOCK);
        assert_eq!(words.len() % (FIELD_BLOCK / 2), 0);
        for (i, v) in field.values().iter().enumerate().step_by(97) {
            let bits = (words[i / 2] >> (16 * (i % 2))) & 0xffff;
            assert!((least + bits as f32 * step - v).abs() <= 0.5001 * step);
        }
        assert!(step < 1e-3 * field.cell(), "far finer than a cell");
    }
}

#[test]
fn offset_moves_a_surface_and_keep_cuts_by_another() {
    let ball = Node::sphere(Vec3::ZERO, 0.5, 1);
    let out = Program::compile(&Node::offset(ball.clone(), 0.1, None));
    let inward = Program::compile(&Node::offset(ball.clone(), -0.2, Some(7)));
    for p in scattered(500, 1.5) {
        let exact = p.length() - 0.5;
        assert!((out.eval(p) - (exact - 0.1)).abs() < 1e-6);
        assert!((inward.eval(p) - (exact + 0.2)).abs() < 1e-6);
    }
    // Painted, it is the part it was told; else the one it was.
    assert_eq!(out.leading_part(Vec3A::X), Some(1));
    assert_eq!(inward.leading_part(Vec3A::X), Some(7));
    assert_eq!(out.bounds().max, Vec3::splat(0.6));
    assert_eq!(inward.bounds().max, Vec3::splat(0.5));

    // A shell around the ball, kept where a box of sorts is: the inside of
    // the shell is cut with `carve`, as any other shape.
    let zone = Node::ellipsoid(Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.9, 0.3, 0.9), 2);
    let kept = Program::compile(&Node::keep(Node::offset(ball, 0.1, None), zone.clone()));
    let zone = Program::compile(&zone);
    for p in scattered(500, 1.5) {
        let expected = (p.length() - 0.6).max(zone.eval(p));
        assert!((kept.eval(p) - expected).abs() < 1e-6);
        assert_eq!(
            kept.leading_part(p),
            Some(1),
            "what is kept stays the part it was"
        );
    }
    assert!(kept.bounds().max.y <= 0.6 && kept.bounds().min.y >= 0.0);

    let code = kept.bytecode();
    let ops: Vec<&[f32]> = code.ops.chunks(16).collect();
    assert_eq!(
        ops.iter().map(|op| op[0]).collect::<Vec<_>>(),
        [1.0, 23.0, 2.0, 24.0]
    );
    assert_eq!((ops[1][1], ops[1][2]), (-1.0, 0.1));
    let painted = inward.bytecode();
    assert_eq!((painted.ops[16 + 1], painted.ops[16 + 2]), (7.0, -0.2));
}

#[test]
fn sample_grid_matches_point_by_point_sampling() {
    for node in [sculpted(), Node::sphere(Vec3::new(0.2, 0.1, -0.3), 0.9, 0)] {
        let program = Program::compile(&node);
        let bounds = program.bounds();
        let cell = bounds.size().max_element() / 70.0;
        let origin = Vec3A::from(bounds.min) - Vec3A::splat(2.0 * cell);
        let dims = (Vec3A::from(bounds.size()) / cell).ceil() + Vec3A::splat(5.0);
        let dims = [dims.x as usize, dims.y as usize, dims.z as usize];
        let band = 3.0 * cell;
        let field = sample_grid(&program, origin, cell, dims, band);
        assert_eq!(field.len(), dims[0] * dims[1] * dims[2]);
        for z in 0..dims[2] {
            for y in 0..dims[1] {
                for x in 0..dims[0] {
                    let p = origin + Vec3A::new(x as f32, y as f32, z as f32) * cell;
                    let (exact, sample) = (program.eval(p), field[x + dims[0] * (y + dims[1] * z)]);
                    if exact.abs() < band {
                        assert_eq!(exact, sample, "at {x} {y} {z}");
                    } else {
                        assert_eq!(exact < 0.0, sample < 0.0, "at {x} {y} {z}");
                    }
                }
            }
        }
    }
}

#[test]
fn bytecode_has_sixteen_numbers_per_instruction() {
    let program = Program::compile(&sculpted());
    let code = program.bytecode();
    assert_eq!(code.ops.len(), program.len() * 16);
    assert_eq!(code.cones.len() % 12, 0);
    assert!(!code.cones.is_empty());
    // Every instruction starts with a known opcode, and pushes and pops pair up.
    let mut open = 0i32;
    for op in code.ops.chunks(16) {
        assert!((1.0..=27.0).contains(&op[0]) && op[0].fract() == 0.0);
        match op[0] as u32 {
            9..=12 => open += 1,
            13 => open -= 1,
            18 => {
                // Its points are in the list, past the cones and the strokes.
                let (first, count) = (op[4] as usize, op[5] as usize);
                assert_eq!(count, 2);
                assert!((first + count) * 12 <= code.cones.len());
                let x: Vec<f32> = (first..first + count).map(|i| code.cones[12 * i]).collect();
                assert!(
                    x.iter().all(|x| (x.abs() - 0.4).abs() < 0.06),
                    "points at x = {x:?}"
                );
            }
            _ => {}
        }
        assert!(open >= 0);
    }
    assert_eq!(open, 0);
}

#[test]
fn a_blend_ends_without_a_line() {
    // The second derivative of the surface is continuous where the fillet
    // ends: a jump there is what the eye sees as an outline.
    let k = 0.2;
    let bend = |gap: f32| {
        let step = 2e-3;
        let at = |x: f32| smin(0.0, x, k) as f64;
        (at(gap + step) + at(gap - step) - 2.0 * at(gap)) / (step as f64).powi(2)
    };
    assert!(bend(0.5 * k).abs() > 1.0, "there is a fillet in the middle");
    assert!(
        bend(0.97 * k).abs() < 0.3,
        "and it fades out: {}",
        bend(0.97 * k)
    );
    assert!(smin(0.0, 0.0, k) >= -k / 6.0 - 1e-6);
}

/// A limb lying on a body: two capsules side by side, soft at one end only.
fn limb(mirrored: bool) -> Node {
    let body = Node::capsule(Vec3::ZERO, Vec3::new(0.0, 2.0, 0.0), 0.5, 0.5, 0);
    let arm = |x: f32| {
        Node::capsule(
            Vec3::new(x, 1.7, 0.0),
            Vec3::new(x, 0.3, 0.0),
            0.15,
            0.15,
            1,
        )
    };
    let arms = if mirrored {
        Node::blend(arm(0.55), arm(-0.55), 0.0)
    } else {
        arm(0.55)
    };
    let spot = Spot {
        at: Vec3::new(0.55, 1.7, 0.0),
        r: 0.4,
        mirrored,
    };
    Node::blend_at(body, arms, 0.2, spot)
}

#[test]
fn a_spot_is_smooth_there_and_hard_elsewhere() {
    let (one, both) = (
        Program::compile(&limb(false)),
        Program::compile(&limb(true)),
    );
    let hard = |p: Vec3A| {
        let body = (p - Vec3A::new(0.0, p.y.clamp(0.0, 2.0), 0.0)).length() - 0.5;
        let arm = |x: f32| (p - Vec3A::new(x, p.y.clamp(0.3, 1.7), 0.0)).length() - 0.15;
        (body, arm(0.55), arm(-0.55))
    };
    // In the groove between the two, at the shoulder and at the hand.
    let shoulder = Vec3A::new(0.48, 1.7, 0.15);
    let hand = Vec3A::new(0.48, 0.6, 0.15);
    let flip = |p: Vec3A| Vec3A::new(-p.x, p.y, p.z);
    let (body, arm, _) = hard(shoulder);
    assert!(one.eval(shoulder) < body.min(arm) - 0.02);
    let (body, arm, _) = hard(hand);
    assert!((one.eval(hand) - body.min(arm)).abs() < 1e-6);
    assert!((both.eval(flip(shoulder)) - both.eval(shoulder)).abs() < 1e-6);
    assert!((both.eval(flip(hand)) - both.eval(hand)).abs() < 1e-6);
    // Reflected as a whole, the spot goes with the shape.
    let other = Program::compile(&limb(false).mirrored_x());
    assert!((other.eval(flip(shoulder)) - one.eval(shoulder)).abs() < 1e-6);
}

#[test]
fn a_spot_keeps_the_ray_steps_safe() {
    // The widest fillet a spot can have, where it fades the fastest.
    let spot = Spot {
        at: Vec3::new(0.5, 0.5, 0.0),
        r: 0.4,
        mirrored: true,
    };
    let ball = |x: f32| Node::sphere(Vec3::new(x, 0.0, 0.0), 0.7, 0);
    let program = Program::compile(&Node::blend_at(ball(0.5), ball(-0.5), 0.4, spot));
    let scale = program.step_scale();
    assert!(scale > 0.6 && scale < 1.0);
    for p in scattered(20000, 1.5) {
        for q in scattered(4, 1.0) {
            let q = p + q * 0.02;
            let change = (program.eval(p) - program.eval(q)).abs();
            assert!(change * scale <= (p - q).length() + 1e-5, "at {p}");
        }
    }
}

/// The width of the fillet these points give at `p`. Between two copies of
/// one shape the whole fillet shows: a sixth of it is taken off the distance.
fn width(points: &[(Vec3, f32)]) -> impl Fn(Vec3A) -> f32 {
    let ball = || Node::sphere(Vec3::ZERO, 0.5, 0);
    let one = Program::compile(&ball());
    let both = Program::compile(&Node::blend_points(ball(), ball(), points.to_vec()));
    move |p| 6.0 * (one.eval(p) - both.eval(p))
}

/// Points around a ring, with a fillet that goes from side to side.
fn ring(count: usize, low: f32, high: f32) -> Vec<(Vec3, f32)> {
    (0..count)
        .map(|i| {
            let angle = std::f32::consts::TAU * i as f32 / count as f32;
            let k = low + (high - low) * (0.5 + 0.5 * angle.sin());
            (Vec3::new(angle.cos() * 0.6, angle.sin() * 0.6, 0.1), k)
        })
        .collect()
}

#[test]
fn a_fillet_is_the_one_asked_for_at_each_point() {
    let two = vec![(Vec3::Y * 0.5, 1.0), (Vec3::NEG_Y * 0.5, 0.0)];
    for points in [
        two,
        ring(4, 0.06, 1.0),
        ring(8, 0.1, 0.9),
        ring(16, 0.0, 0.5),
    ] {
        let width = width(&points);
        for (p, k) in &points {
            let got = width((*p).into());
            assert!((got - k).abs() < 2e-4, "{got} at {p}, not {k}");
        }
    }
}

#[test]
fn a_fillet_stays_between_its_limits() {
    let mut random = scattered(4000, 1.0);
    for count in 2..=16 {
        let points: Vec<(Vec3, f32)> = random
            .by_ref()
            .take(2 * count)
            .collect::<Vec<_>>()
            .chunks(2)
            .map(|p| (p[0].into(), 0.5 * p[1].x.abs()))
            .collect();
        let high = points.iter().fold(0.0f32, |k, p| k.max(p.1));
        let width = width(&points);
        for p in scattered(500, 3.0) {
            let k = width(p);
            assert!(k > -1e-4 && k < 1.2 * high + 1e-4, "{k} at {p}");
        }
    }
}

/// A drop on a wall: what the fillet per point is for.
fn drop(join: impl Fn(Node, Node) -> Node) -> Node {
    join(
        Node::ellipsoid(Vec3::new(0.0, 0.0, -0.5), Vec3::new(1.2, 1.6, 0.5), 0),
        Node::sphere(Vec3::new(0.0, -0.45, 0.2), 0.5, 1),
    )
}

fn top_and_bottom() -> Vec<(Vec3, f32)> {
    vec![
        (Vec3::new(0.0, 0.05, 0.2), 1.0),
        (Vec3::new(0.0, -0.95, 0.2), 0.06),
    ]
}

#[test]
fn a_fillet_flows_on_one_side_and_folds_on_the_other() {
    let plain = |k: f32| Program::compile(&drop(|a, b| Node::blend(a, b, k)));
    let (soft, tight) = (plain(1.0), plain(0.06));
    let both = Program::compile(&drop(|a, b| Node::blend_points(a, b, top_and_bottom())));
    let (top, bottom) = (Vec3A::new(0.0, 0.05, 0.2), Vec3A::new(0.0, -0.95, 0.2));
    assert!((both.eval(top) - soft.eval(top)).abs() < 1e-4);
    assert!((both.eval(bottom) - tight.eval(bottom)).abs() < 1e-4);
    let side = Vec3A::new(0.5, -0.45, 0.1);
    assert!(both.eval(side) > soft.eval(side) + 1e-3);
    assert!(both.eval(side) < tight.eval(side) - 1e-3);

    // The same fillet everywhere is a plain blend.
    let even: Vec<_> = top_and_bottom().iter().map(|p| (p.0, 0.3)).collect();
    let even = Program::compile(&drop(|a, b| Node::blend_points(a, b, even.clone())));
    let plain = plain(0.3);
    for p in scattered(5000, 2.0) {
        assert!((even.eval(p) - plain.eval(p)).abs() < 1e-5);
    }
}

#[test]
fn a_fillet_per_point_stays_inside_its_box() {
    let node = drop(|a, b| Node::blend_points(a, b, top_and_bottom()));
    let (program, bounds) = (Program::compile(&node), node.bounds());
    for p in scattered(40000, 2.2) {
        if program.eval(p) < 0.0 {
            let (min, max) = (Vec3A::from(bounds.min), Vec3A::from(bounds.max));
            assert!(p.cmpge(min).all() && p.cmple(max).all(), "{p}");
        }
    }
}

#[test]
fn a_fillet_per_point_follows_its_shape() {
    let node = drop(|a, b| {
        let mut points = top_and_bottom();
        points.push((Vec3::new(0.5, -0.45, 0.2), 0.4));
        Node::blend_points(a, b, points)
    });
    let (one, other) = (
        Program::compile(&node),
        Program::compile(&node.mirrored_x()),
    );
    let bend = Warp::Bend { angle: 0.8 };
    let bent = Node::warp(node, bend, Vec3::new(0.0, -1.6, 0.0), UP, SIDE, 3.2);
    let after = Program::compile(&bent);
    for p in scattered(3000, 1.2) {
        let flipped = Vec3A::new(-p.x, p.y, p.z);
        assert!((other.eval(flipped) - one.eval(p)).abs() < 1e-5);
        // What was on the surface still is, once bent.
        if one.eval(p).abs() < 0.01 {
            let moved = after.eval(bent.moved(p.into()).into());
            assert!(moved.abs() < 0.03, "{moved} at {p}");
        }
    }
}

#[test]
fn a_fillet_per_point_keeps_the_ray_steps_safe() {
    // As steep as it may be, over two copies of one shape: there the whole
    // change of the fillet reaches the field.
    let mut points = ring(5, 0.0, 1.0);
    let scale = 0.98 / fillet_fade(&points);
    for (_, k) in &mut points {
        *k *= scale;
    }
    assert!((fillet_fade(&points) - 0.98).abs() < 1e-3);
    let ball = || Node::sphere(Vec3::ZERO, 0.7, 0);
    let program = Program::compile(&Node::blend_points(ball(), ball(), points));
    let scale = program.step_scale();
    assert!((scale - 1.0 / 1.98).abs() < 1e-3, "{scale}");
    for p in scattered(20000, 1.5) {
        for q in scattered(4, 1.0) {
            let q = p + q * 0.02;
            let change = (program.eval(p) - program.eval(q)).abs();
            assert!(change * scale <= (p - q).length() + 1e-5, "at {p}");
        }
    }
}

use barro_sdf::{bond, join, Soft};

fn two_balls(k: f32) -> Node {
    Node::blend(
        Node::sphere(Vec3::new(-0.45, 0.0, 0.0), 0.6, 0),
        Node::sphere(Vec3::new(0.45, 0.0, 0.0), 0.5, 1),
        k,
    )
}

#[test]
fn a_groove_is_the_fillet_turned_inward() {
    for (a, b) in [(0.0, 0.0), (0.1, 0.03), (-0.2, -0.15), (0.3, -0.1)] {
        let (out, hard, inward) = (join(a, b, 0.2), join(a, b, 0.0), join(a, b, -0.2));
        assert!((inward - hard - (hard - out)).abs() < 1e-6);
        assert!(inward >= hard && inward <= hard + 0.2 / 6.0 + 1e-6);
    }
    // It only takes off: the box is the one of the hard union.
    assert_eq!(two_balls(-0.3).bounds(), two_balls(0.0).bounds());
}

#[test]
fn a_groove_cuts_the_parts_apart_when_it_is_wide_enough() {
    let (a, b) = (
        Program::compile(&Node::sphere(Vec3::new(-0.45, 0.0, 0.0), 0.6, 0)),
        Program::compile(&Node::sphere(Vec3::new(0.45, 0.0, 0.0), 0.5, 1)),
    );
    // The balls overlap by 0.2, so half of it, 0.1, is the deepest place:
    // a sixth of `k` reaches it at 0.6.
    let bond = |k: f32| bond(&a, &b, k, &Soft::Everywhere);
    assert!((bond(0.0) - 0.1).abs() < 1e-3, "{}", bond(0.0));
    assert!(bond(-0.59) > 0.0 && bond(-0.61) < 0.0);
    assert!((bond(0.5) - bond(0.0)).abs() < 1e-6);
    // The same in the field: along the way from ball to ball.
    let solid = |k: f32| {
        let program = Program::compile(&two_balls(k));
        (0..=400).all(|i| program.eval(Vec3A::new(-0.45 + 0.9 * i as f32 / 400.0, 0.0, 0.0)) < 0.0)
    };
    assert!(solid(-0.59) && !solid(-0.61));
}

/// A fillet on one side and a groove on the other, with a sweep in it.
fn grooved() -> Node {
    let points = vec![
        (Vec3::new(0.0, 0.05, 0.2), 0.5),
        (Vec3::new(0.0, -0.95, 0.2), -0.3),
    ];
    let both = drop(|a, b| Node::blend_points(a, b, points.clone()));
    let tail = Node::sweep(
        vec![
            (Vec3::new(0.8, 0.6, -0.5), 0.25),
            (Vec3::new(1.6, 1.0, -0.4), 0.15),
        ],
        2,
    );
    Node::blend(both, tail, -0.3)
}

#[test]
fn a_fillet_can_turn_into_a_groove_around_a_junction() {
    let points = vec![(Vec3::Y * 0.5, 0.6), (Vec3::NEG_Y * 0.5, -0.4)];
    let node = |points: Vec<_>| {
        let ball = || Node::sphere(Vec3::ZERO, 0.5, 0);
        Program::compile(&Node::blend_points(ball(), ball(), points))
    };
    let (one, both) = (
        Program::compile(&Node::sphere(Vec3::ZERO, 0.5, 0)),
        node(points),
    );
    let width = |p: Vec3A| 6.0 * (one.eval(p) - both.eval(p));
    assert!((width(Vec3A::Y * 0.5) - 0.6).abs() < 1e-4);
    assert!((width(Vec3A::NEG_Y * 0.5) + 0.4).abs() < 1e-4);
    assert!((width(Vec3A::X * 0.5) - 0.1).abs() < 1e-3);
    for p in scattered(3000, 4.0) {
        let k = width(p);
        assert!(k < 1.2 * 0.6 + 1e-4 && k > -1.2 * 0.4 - 1e-4, "{k} at {p}");
    }
}

#[test]
fn a_groove_keeps_the_promises_of_the_field() {
    let program = Program::compile(&grooved());
    let (scale, moved, band) = (program.step_scale(), program.moved(), 0.1);
    assert!(moved > 0.1 && moved < 0.12, "{moved}");
    for p in scattered(20000, 2.0) {
        let (exact, near) = (program.eval(p), program.eval_near(p, band));
        if exact.abs() < band {
            assert_eq!(exact, near, "at {p}");
        } else {
            assert_eq!(exact < 0.0, near < 0.0, "at {p}");
        }
        let safe = (exact - 2.0 * moved) * scale;
        if safe > 0.0 {
            for q in scattered(6, 1.0) {
                assert!(program.eval(p + q.normalize_or_zero() * safe) > 0.0);
            }
        }
    }
    let code = program.bytecode();
    assert!(code.ops.chunks(16).any(|op| op[0] == 5.0 && op[2] == -0.3));
}

#[test]
fn a_stroke_fades_at_its_two_ends() {
    let ball = Node::sphere(Vec3::ZERO, 1.0, 0);
    // A quarter of a ring on the front of the ball.
    let points: Vec<Vec3> = (0..=20)
        .map(|i| {
            let angle = (i as f32 / 20.0 - 0.5) * 1.2;
            Vec3::new(angle.sin(), 0.0, angle.cos())
        })
        .collect();
    let (first, last) = (points[0], points[20]);
    let blunt = Node::brush(ball, Brush::Crease, points, 0.1, 0.02, Vec3::Z);
    let faded = blunt.clone().fading(0.15);
    let (blunt, faded) = (Program::compile(&blunt), Program::compile(&faded));

    // The same in the middle, nothing at the ends and past them, where the
    // blunt stroke still has its round cap.
    let middle = Vec3A::Z;
    assert!(blunt.eval(middle) > 0.02 && blunt.eval(middle) == faded.eval(middle));
    for end in [first, last] {
        let end = Vec3A::from(end);
        assert!(blunt.eval(end) > 0.02 && faded.eval(end).abs() < 1e-6);
        let past = (end * 2.0 - middle * 0.1).normalize();
        assert!(blunt.eval(past) > 0.0 && faded.eval(past).abs() < 1e-6);
    }
    // In between it only grows, with no step.
    let depth: Vec<f32> = (0..=30)
        .map(|i| {
            let angle = 0.6 - i as f32 * 0.006;
            faded.eval(Vec3A::new(angle.sin(), 0.0, angle.cos()))
        })
        .collect();
    assert!(
        depth
            .windows(2)
            .all(|w| w[1] >= w[0] && w[1] - w[0] < 0.004),
        "{depth:?}"
    );
    let whole = blunt.eval(Vec3A::new(0.42f32.sin(), 0.0, 0.42f32.cos()));
    assert!(
        (depth[30] - whole).abs() < 1e-5,
        "{} and {whole}",
        depth[30]
    );

    // The page gets the other end and the length of the fade.
    let code = faded.bytecode();
    let op = code
        .ops
        .chunks(16)
        .find(|op| op[0] == 14.0)
        .expect("a stroke");
    assert!((op[11] - 1.0 / 0.15).abs() < 1e-4);
    assert_eq!(&op[12..15], &last.to_array());
    let op = blunt
        .bytecode()
        .ops
        .chunks(16)
        .find(|op| op[0] == 14.0)
        .unwrap()
        .to_vec();
    assert_eq!(op[11], 0.0);
}

#[test]
fn the_region_of_a_brush_is_where_its_strokes_are() {
    let ball = Node::sphere(Vec3::ZERO, 1.0, 0);
    assert_eq!(ball.region(), ball.bounds());
    let (from, to) = (Vec3::new(-0.2, 0.0, 1.0), Vec3::new(0.2, 0.0, 1.0));
    let groove = Node::brush(ball, Brush::Crease, vec![from, to], 0.1, 0.02, Vec3::Z);
    let region = groove.region();
    assert!((region.min - Vec3::new(-0.3, -0.1, 0.9)).length() < 1e-5);
    assert!((region.max - Vec3::new(0.3, 0.1, 1.1)).length() < 1e-5);
    assert!(groove.bounds().size().x > 1.9);
}

#[test]
fn the_leading_part_is_the_one_of_the_nearest_shape() {
    let scene = Program::compile(&Node::blend(
        Node::sphere(Vec3::new(-0.5, 0.0, 0.0), 0.6, 3),
        Node::sphere(Vec3::new(0.5, 0.0, 0.0), 0.6, 7),
        0.4,
    ));
    assert_eq!(scene.leading_part(Vec3A::new(-1.1, 0.0, 0.0)), Some(3));
    assert_eq!(scene.leading_part(Vec3A::new(1.1, 0.0, 0.0)), Some(7));
    // On the plane between the two either side is right.
    let middle = scene.leading_part(Vec3A::new(0.0, 0.5, 0.0));
    assert!(middle == Some(3) || middle == Some(7));
}

#[test]
fn a_layer_raises_a_flat_band_and_sinks_a_flat_recess() {
    let ball = || Node::sphere(Vec3::ZERO, 1.0, 0);
    let at = vec![Vec3::new(0.0, 0.0, 1.0)];
    let raised = Program::compile(&Node::brush(
        ball(),
        Brush::Layer,
        at.clone(),
        0.4,
        0.05,
        Vec3::Z,
    ));
    // Over the flat top the surface is the ball's, 0.05 further out.
    for x in [0.0f32, 0.1, 0.2] {
        let p = Vec3A::new(x, 0.0, 1.0 - x * x).normalize() * 1.05;
        assert!(raised.eval(p).abs() < 2e-3, "{} at x = {x}", raised.eval(p));
    }
    // Past the edge nothing moved.
    let out = Vec3A::new(0.6, 0.0, 0.8);
    assert!(raised.eval(out).abs() < 1e-5);
    assert!(raised.bounds().max.z >= 1.05);
    assert!((raised.moved() - 0.05).abs() < 1e-6);

    let sunk = Program::compile(&Node::brush(ball(), Brush::Layer, at, 0.4, -0.05, Vec3::Z));
    assert!(sunk.eval(Vec3A::new(0.0, 0.0, 0.95)).abs() < 2e-3);
}

#[test]
fn a_safe_step_never_crosses_a_band() {
    let node = Node::brush(
        Node::sphere(Vec3::ZERO, 1.0, 0),
        Brush::Layer,
        vec![Vec3::new(-0.5, 0.0, 0.87), Vec3::new(0.5, 0.0, 0.87)],
        0.25,
        0.05,
        Vec3::Z,
    );
    let program = Program::compile(&node);
    let (scale, moved) = (program.step_scale(), program.moved());
    let mut steps = 0;
    for p in scattered(6000, 1.6) {
        let safe = (program.eval(p) - 2.0 * moved) * scale;
        if safe <= 0.0 {
            continue;
        }
        for q in scattered(6, 1.0) {
            let step = q.normalize_or_zero() * safe;
            assert!(program.eval(p + step) > 0.0, "{safe} from {p}");
            steps += 1;
        }
    }
    assert!(steps > 3000);
}

fn grabbed(by: f32) -> Node {
    // A ball with its front pulled forward.
    Node::warp(
        Node::sphere(Vec3::ZERO, 1.0, 0),
        Warp::Grab { by },
        Vec3::new(0.0, 0.0, 1.0),
        Vec3::Z,
        Vec3::X,
        0.6,
    )
}

#[test]
fn a_grab_pulls_what_is_near_and_leaves_the_rest() {
    let node = grabbed(0.2);
    let program = Program::compile(&node);
    // The middle of the region went the whole way, and an anchor there too.
    assert!(program.eval(Vec3A::new(0.0, 0.0, 1.2)).abs() < 1e-4);
    assert_eq!(
        node.moved(Vec3::new(0.0, 0.0, 1.0)),
        Vec3::new(0.0, 0.0, 1.2)
    );
    // Beyond the region nothing moved.
    for p in [
        Vec3A::new(0.0, 1.0, 0.0),
        Vec3A::new(0.0, 0.0, -1.0),
        Vec3A::new(0.8, 0.0, 0.6),
    ] {
        assert!(program.eval(p).abs() < 1e-5, "{p}");
    }
    assert!(node.bounds().max.z >= 1.2 && node.bounds().max.z < 1.25);
    // A point of the shape, moved, is on the surface: the way back finds it.
    for p in scattered(500, 1.0) {
        let on = p.normalize_or_zero();
        if on == Vec3A::ZERO {
            continue;
        }
        let there = Vec3A::from(node.moved(on.into()));
        assert!(program.eval(there).abs() < 2e-3, "{on} -> {there}");
    }
}

#[test]
fn a_safe_step_never_crosses_a_grabbed_surface() {
    // The most a grab pulls, and one over another.
    let twice = Node::warp(
        grabbed(0.24),
        Warp::Grab { by: 0.2 },
        Vec3::new(0.9, 0.3, 0.2),
        Vec3::new(0.6, 0.8, 0.0),
        Vec3::Z,
        0.5,
    );
    for node in [grabbed(0.24), grabbed(0.1), twice] {
        let program = Program::compile(&node);
        let scale = program.step_scale();
        let mut steps = 0;
        for p in scattered(8000, 1.8) {
            let safe = program.eval(p) * scale;
            if safe <= 0.0 {
                continue;
            }
            for q in scattered(6, 1.0) {
                let step = q.normalize_or_zero() * safe;
                assert!(
                    program.eval(p + step) > -1e-5,
                    "a step of {safe} from {p} went inside"
                );
                steps += 1;
            }
        }
        assert!(steps > 5000);
        // Far from the grab the distance is the true one, not a scaled one.
        let far = Vec3A::new(0.0, 0.0, -3.0);
        assert!((program.eval(far) - 2.0).abs() < 1e-5);
    }
}

#[test]
fn a_brush_and_a_relief_stay_within_their_mask() {
    // Two balls side by side, a groove across both, kept to the left one.
    let pair = || {
        Node::blend(
            Node::sphere(Vec3::new(-0.6, 0.0, 0.0), 1.0, 0),
            Node::sphere(Vec3::new(0.6, 0.0, 0.0), 1.0, 1),
            0.0,
        )
    };
    let left = || Node::sphere(Vec3::new(-0.6, 0.0, 0.0), 1.0, 0);
    let stroke = vec![Vec3::new(-1.0, 0.0, 0.92), Vec3::new(1.0, 0.0, 0.92)];
    let open = Program::compile(&Node::brush(
        pair(),
        Brush::Crease,
        stroke.clone(),
        0.1,
        0.03,
        Vec3::Z,
    ));
    let kept = Program::compile(
        &Node::brush(pair(), Brush::Crease, stroke, 0.1, 0.03, Vec3::Z).within(left(), 0.05),
    );
    let plain = Program::compile(&pair());
    // On the left ball the groove is as deep as without a mask.
    let on_left = Vec3A::new(-0.9, 0.0, (1.0f32 - 0.09).sqrt());
    assert!(open.eval(on_left) > 0.02);
    assert_eq!(kept.eval(on_left), open.eval(on_left));
    // On the right one, away from the left, it is not there.
    let on_right = Vec3A::new(1.0, 0.0, (1.0f32 - 0.16).sqrt());
    assert!(open.eval(on_right) > 0.02);
    assert_eq!(kept.eval(on_right), plain.eval(on_right));
    // Same number of stack slots at the end, and the bytecode says so.
    assert_eq!(
        kept.bytecode().ops.len(),
        open.bytecode().ops.len() + 2 * 16
    );

    // A relief only on the left ball.
    let rough = Program::compile(&Node::noise(pair(), 0.1, 0.02, 3).within(left(), 0.1));
    assert_eq!(rough.eval(on_right), plain.eval(on_right));
    let moved = scattered(400, 1.0)
        .map(|p| Vec3A::new(-0.6, 0.0, 0.0) + p.normalize_or_zero())
        .filter(|p| p.x < -0.6 && (rough.eval(*p) - plain.eval(*p)).abs() > 1e-3)
        .count();
    assert!(moved > 50, "{moved}");
    // A point far from everything still gets a distance that is never too
    // large, with the mask counted in.
    for p in scattered(2000, 3.0) {
        let (near, exact) = (kept.eval_near(p, 0.05), kept.eval(p));
        assert!(near.abs() <= exact.abs() + 1e-5 && (near < 0.0) == (exact < 0.0));
        if exact.abs() < 0.05 {
            assert_eq!(near, exact);
        }
    }
}

#[test]
fn the_extent_is_the_box_of_the_surface_whatever_its_thickness() {
    let close = |extent: barro_sdf::Aabb, min: Vec3, max: Vec3| {
        let off = (extent.min - min)
            .abs()
            .max_element()
            .max((extent.max - max).abs().max_element());
        assert!(off < 2e-5, "{extent:?} is {off} from {min} to {max}");
    };
    let ball = Node::sphere(Vec3::new(0.3, -0.2, 1.0), 0.8, 0);
    close(
        Program::compile(&ball).extent().unwrap(),
        Vec3::new(-0.5, -1.0, 0.2),
        Vec3::new(1.1, 0.6, 1.8),
    );
    // Cut flat under the centre: the bottom is the cut.
    let sitting = Node::flat_base(Node::sphere(Vec3::ZERO, 1.0, 0), -0.6);
    close(
        Program::compile(&sitting).extent().unwrap(),
        Vec3::new(-1.0, -0.6, -1.0),
        Vec3::ONE,
    );
    // A strand whose tip no grid would catch.
    let strand = Node::sweep(
        vec![
            (Vec3::new(0.1, 1.6, 0.0), 0.003),
            (Vec3::new(0.1, 1.4, 0.0), 0.0004),
        ],
        0,
    );
    close(
        Program::compile(&strand).extent().unwrap(),
        Vec3::new(0.097, 1.3996, -0.003),
        Vec3::new(0.103, 1.603, 0.003),
    );
    // The same strand standing out of a ball much larger than it.
    let spiked = Node::blend(
        Node::sphere(Vec3::new(0.0, 1.0, 0.0), 0.45, 0),
        strand,
        0.002,
    );
    let extent = Program::compile(&spiked).extent().unwrap();
    assert!((extent.max.y - 1.603).abs() < 2e-5, "{extent:?}");
    assert!((extent.min.y - 0.55).abs() < 2e-5, "{extent:?}");
}

#[test]
fn strands_are_the_union_of_their_chains() {
    // Chains that wander, cross and lie far apart, with thick and thin
    // places: every group of cones has its own box, and skipping one must
    // never change the distance, outside or inside.
    let mut seed = 7u32;
    let mut next = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    let chains: Vec<Vec<(Vec3, f32)>> = (0..9)
        .map(|_| {
            let mut at = Vec3::new(next() * 4.0 - 2.0, next() * 4.0 - 2.0, next() * 4.0 - 2.0);
            (0..37)
                .map(|_| {
                    at += Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5) * 0.3;
                    (at, 0.02 + 0.4 * next() * next())
                })
                .collect()
        })
        .collect();
    let lock = Program::compile(&Node::strands(chains.clone(), 0));
    let each: Vec<Program> = chains
        .iter()
        .map(|chain| Program::compile(&Node::sweep(chain.clone(), 0)))
        .collect();
    let mut inside = 0;
    for _ in 0..4000 {
        let p = Vec3A::new(next() * 6.0 - 3.0, next() * 6.0 - 3.0, next() * 6.0 - 3.0);
        let union = each.iter().fold(f32::MAX, |d, one| d.min(one.eval(p)));
        assert_eq!(lock.eval(p), union, "at {p}");
        inside += usize::from(union < 0.0);
    }
    assert!(inside > 20, "the points tried reach inside: {inside}");
    // No cone joins the end of a chain to the start of the next.
    let apart = vec![
        vec![(Vec3::ZERO, 0.1), (Vec3::X, 0.1)],
        vec![
            (Vec3::new(0.0, 5.0, 0.0), 0.1),
            (Vec3::new(1.0, 5.0, 0.0), 0.1),
        ],
    ];
    let two = Program::compile(&Node::strands(apart, 0));
    assert!((two.eval(Vec3A::new(0.5, 2.5, 0.0)) - 2.4).abs() < 1e-5);
    // And the mirror of strands is strands.
    let Node::Sweep { strands, .. } = Node::strands(chains, 0).mirrored_x() else {
        panic!("a sweep");
    };
    assert_eq!(strands.len(), 8);
}

#[test]
fn a_shell_is_triangles_with_a_thickness() {
    // One flat triangle, 0.1 thick each way: over its face the distance is
    // the height less the radius, beside an edge and off a corner it is
    // round.
    let flat = [
        (Vec3::ZERO, 0.1),
        (Vec3::new(2.0, 0.0, 0.0), 0.1),
        (Vec3::new(0.0, 0.0, 2.0), 0.1),
    ];
    let one = Program::compile(&Node::shell(vec![flat], 0));
    let at = |x: f32, y: f32, z: f32| one.eval(Vec3A::new(x, y, z));
    assert!((at(0.5, 0.7, 0.5) - 0.6).abs() < 1e-6);
    assert!((at(0.5, -0.03, 0.5) + 0.07).abs() < 1e-6);
    assert!((at(0.5, 0.3, -0.4) - 0.4).abs() < 1e-6);
    assert!((at(-0.3, 0.0, -0.4) - 0.4).abs() < 1e-6);
    assert!((at(1.5, 0.0, 1.5) - (0.5f32.sqrt() - 0.1)).abs() < 1e-6);
    // A triangle with no area is the tube along it, thick at one end.
    let line = [
        (Vec3::ZERO, 0.3),
        (Vec3::new(1.0, 0.0, 0.0), 0.2),
        (Vec3::new(2.0, 0.0, 0.0), 0.1),
    ];
    let tube = Program::compile(&Node::shell(vec![line], 0));
    assert!((tube.eval(Vec3A::new(1.0, 0.5, 0.0)) - 0.3).abs() < 1e-6);
    assert!((tube.eval(Vec3A::new(-1.0, 0.0, 0.0)) - 0.7).abs() < 1e-6);

    let mut seed = 11u32;
    let mut next = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32
    };
    // Strips that wander, as a band does, thick and thin: the field is the
    // distance to the nearest point of the nearest triangle less the radius
    // there, the boxes of the groups never change it, and far away the
    // cheaper field keeps its sign and is never farther.
    let mut triangles = Vec::new();
    for _ in 0..6 {
        let mut at = Vec3::new(next() * 4.0 - 2.0, next() * 4.0 - 2.0, next() * 4.0 - 2.0);
        let side = Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5) * 0.6;
        let mut row = [
            (at - side, 0.05 + 0.1 * next()),
            (at + side, 0.05 + 0.1 * next()),
        ];
        for _ in 0..30 {
            at += Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5) * 0.3;
            let after = [
                (at - side, 0.03 + 0.12 * next()),
                (at + side, 0.03 + 0.12 * next()),
            ];
            triangles.push([row[0], row[1], after[1]]);
            triangles.push([row[0], after[1], after[0]]);
            row = after;
        }
    }
    let shell = Program::compile(&Node::shell(triangles.clone(), 3));
    let each: Vec<Program> = triangles
        .iter()
        .map(|t| Program::compile(&Node::shell(vec![*t], 3)))
        .collect();
    let mut inside = 0;
    for _ in 0..3000 {
        let p = Vec3A::new(next() * 6.0 - 3.0, next() * 6.0 - 3.0, next() * 6.0 - 3.0);
        let union = each.iter().fold(f32::MAX, |d, one| d.min(one.eval(p)));
        let exact = shell.eval(p);
        assert_eq!(exact, union, "at {p}");
        inside += usize::from(union < 0.0);
        for band in [0.05, 0.4] {
            let near = shell.eval_near(p, band);
            if exact.abs() < band {
                assert_eq!(near, exact, "at {p}");
            } else {
                assert!(
                    near * exact > 0.0 && near.abs() <= exact.abs(),
                    "at {p}: {near} {exact}"
                );
            }
        }
    }
    assert!(inside > 20, "the points tried reach inside: {inside}");
    // By hand, for some triangles: the nearest of many points of the face.
    for t in triangles.iter().step_by(37) {
        let one = Program::compile(&Node::shell(vec![*t], 0));
        for _ in 0..20 {
            let p = Vec3::new(next() * 6.0 - 3.0, next() * 6.0 - 3.0, next() * 6.0 - 3.0);
            let mut best = (f32::MAX, 0.0);
            for i in 0..=60 {
                for j in 0..=60 - i {
                    let (u, v) = (i as f32 / 60.0, j as f32 / 60.0);
                    let q = t[0].0 + (t[1].0 - t[0].0) * u + (t[2].0 - t[0].0) * v;
                    let r = t[0].1 + (t[1].1 - t[0].1) * u + (t[2].1 - t[0].1) * v;
                    let d = (p - q).length();
                    if d < best.0 {
                        best = (d, r);
                    }
                }
            }
            let got = one.eval(Vec3A::from(p));
            assert!((got - (best.0 - best.1)).abs() < 0.02, "{got} {best:?}");
        }
    }
    // Its radius changes from corner to corner, so a step is a little
    // shorter than the field says, and such a step never goes inside.
    let scale = shell.step_scale();
    assert!(scale < 1.0 && scale > 0.3, "{scale}");
    let mut steps = 0;
    for _ in 0..4000 {
        let p = Vec3A::new(next() * 6.0 - 3.0, next() * 6.0 - 3.0, next() * 6.0 - 3.0);
        let safe = shell.eval(p) * scale;
        if safe <= 0.0 {
            continue;
        }
        let way = Vec3A::new(next() - 0.5, next() - 0.5, next() - 0.5).normalize_or_zero();
        assert!(
            shell.eval(p + way * safe) > -1e-5,
            "a step of {safe} from {p} went inside"
        );
        steps += 1;
    }
    assert!(steps > 3000);

    // In the numbers of the program its triangles come last, after the
    // cones, and its mirror is a shell.
    let both = Node::blend(
        Node::sweep(vec![(Vec3::ZERO, 0.1), (Vec3::Y, 0.1), (Vec3::X, 0.1)], 0),
        Node::shell(vec![flat, line], 1),
        0.0,
    );
    let code = Program::compile(&both).bytecode();
    let op = code
        .ops
        .chunks(16)
        .find(|op| op[0] == 19.0)
        .expect("a shell");
    assert_eq!((op[1], op[2], op[3]), (1.0, 2.0, 2.0));
    // Two cones, two triangles, and a box for the cones and one for the triangles.
    assert_eq!(code.cones.len(), 12 * 6);
    assert_eq!(
        (
            op[12],
            code.ops.chunks(16).find(|op| op[0] == 4.0).unwrap()[12]
        ),
        (5.0, 4.0)
    );
    assert_eq!(&code.cones[24..28], &[0.0, 0.0, 0.0, 0.1]);
    assert_eq!(&code.cones[44..48], &[2.0, 0.0, 0.0, 0.1]);
    let Node::Shell { triangles, .. } = Node::shell(vec![flat], 0).mirrored_x() else {
        panic!("a shell");
    };
    assert_eq!(triangles[0][1].0, Vec3::new(-2.0, 0.0, 0.0));
}

#[test]
fn the_bytecode_gives_a_box_for_every_group_of_cones_and_triangles() {
    // Twenty cones and three triangles: three boxes and one, last in the list.
    let line: Vec<(Vec3, f32)> = (0..=20)
        .map(|i| (Vec3::new(i as f32 * 0.1, 0.0, 0.0), 0.05))
        .collect();
    let corner = |x: f32, z: f32| (Vec3::new(x, 1.0, z), 0.02);
    let face: Vec<[(Vec3, f32); 3]> = (0..3)
        .map(|i| {
            let x = i as f32;
            [corner(x, 0.0), corner(x + 1.0, 0.0), corner(x, 1.0)]
        })
        .collect();
    let scene = Node::blend(Node::sweep(line, 0), Node::shell(face, 1), 0.0);
    let code = Program::compile(&scene).bytecode();
    assert_eq!(code.cones.len(), (20 + 3 + 3 + 1) * 12);
    let record = |i: usize| &code.cones[12 * i..12 * i + 12];
    for op in code
        .ops
        .chunks(16)
        .filter(|op| op[0] == 4.0 || op[0] == 19.0)
    {
        let (first, count, boxes) = (op[2] as usize, op[3] as usize, op[12] as usize);
        assert_eq!(boxes, if op[0] == 4.0 { 23 } else { 26 });
        let groups = count.div_ceil(8);
        assert!((boxes + groups) * 12 <= code.cones.len());
        // The boxes are inside the box of the whole, and together reach it.
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for g in boxes..boxes + groups {
            for axis in 0..3 {
                min[axis] = min[axis].min(record(g)[axis]);
                max[axis] = max[axis].max(record(g)[4 + axis]);
            }
        }
        assert_eq!(min, op[4..7]);
        assert_eq!(max, op[8..11]);
        // The first box holds the start of the first cone or triangle.
        let start = record(first);
        let (min, max) = (&record(boxes)[..3], &record(boxes)[4..7]);
        assert!(start.iter().zip(min).all(|(s, min)| min <= s));
        assert!(start.iter().zip(max).all(|(s, max)| s <= max));
    }
}

#[test]
fn a_box_is_an_exact_distance_with_round_edges() {
    use barro_sdf::rounded_box;
    let (center, half) = (Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.4, 0.5, 0.6));
    let at = |x: f32, y: f32, z: f32| Vec3A::from(center) + Vec3A::new(x, y, z);
    for round in [0.0, 0.1, 0.4] {
        let program = Program::compile(&Node::rounded_box(center, half, round, 3));
        let d = |p: Vec3A| program.eval(p);
        // The faces are where the half-sizes put them, whatever the edges.
        assert!(d(at(0.4, 0.0, 0.0)).abs() < 1e-6, "{round}");
        assert!(d(at(0.0, -0.5, 0.0)).abs() < 1e-6, "{round}");
        assert!(d(at(0.0, 0.0, 0.6)).abs() < 1e-6, "{round}");
        assert!((d(at(1.4, 0.1, -0.2)) - 1.0).abs() < 1e-6, "{round}");
        // Inside, the way to the nearest face.
        assert!((d(at(0.0, 0.0, 0.0)) + 0.4).abs() < 1e-6, "{round}");
        assert!((d(at(0.0, 0.45, 0.0)) + 0.05).abs() < 1e-6, "{round}");
        // Off a corner, the way to the ball of its corner.
        let inner = half - Vec3::splat(round);
        let corner = (Vec3::new(1.0, 1.0, 1.0) - inner).length() - round;
        assert!((d(at(1.0, 1.0, 1.0)) - corner).abs() < 1e-6, "{round}");
        // The corner of the sharp box is cut back by the round one.
        let tip = d(at(0.4, 0.5, 0.6));
        assert!(
            (tip - round * (3f32.sqrt() - 1.0)).abs() < 1e-6,
            "{round}: {tip}"
        );
        // A distance: it never changes faster than the point moves.
        assert_eq!(program.step_scale(), 1.0);
        let mut seed = 7u32;
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 3.0 - 1.5
        };
        for _ in 0..500 {
            let (a, b) = (at(next(), next(), next()), at(next(), next(), next()));
            assert!((d(a) - d(b)).abs() <= (a - b).length() + 1e-5);
        }
        assert_eq!(program.sample(at(0.0, 0.0, 0.0)).part, 3);
        let bounds = program.bounds();
        assert!((bounds.min - (center - half)).length() < 1e-6);
        assert!((bounds.max - (center + half)).length() < 1e-6);
        // What the shader reads: the centre and the radius of the edges,
        // then the half-size less that radius.
        let code = program.bytecode();
        assert_eq!(code.ops.len(), 16);
        assert_eq!(&code.ops[..2], &[25.0, 3.0]);
        assert_eq!(&code.ops[4..8], &[1.0, 2.0, 3.0, round]);
        assert_eq!(&code.ops[8..11], &inner.to_array());
        assert_eq!(
            rounded_box(at(0.3, 0.7, 0.1), center.into(), inner.into(), round),
            d(at(0.3, 0.7, 0.1))
        );
    }
    // A radius larger than the thinnest side is brought down to it, and the
    // other side of X is the same box there.
    let pill = Node::rounded_box(center, half, 9.0, 0);
    assert!(matches!(pill, Node::Box { round, .. } if round == 0.4));
    let other = Program::compile(&pill.mirrored_x());
    assert!((other.eval(Vec3A::new(-1.0, 2.0, 3.0)) + 0.4).abs() < 1e-6);
    assert!(other.eval(Vec3A::new(1.0, 2.0, 3.0)) > 1.0);
}

#[test]
fn every_pattern_of_a_relief_is_bounded_repeatable_and_without_steps() {
    let along = Vec3A::new(0.6, 0.8, 0.0);
    for pattern in [
        Pattern::Fine,
        Pattern::Cells,
        Pattern::Bumps,
        Pattern::Stripes,
        Pattern::Scales,
    ] {
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for p in scattered(4000, 6.0) {
            let n = relief(pattern, p, along, 5);
            assert!(n.abs() <= 1.0 + 1e-5, "{pattern:?} at {p} is {n}");
            assert_eq!(n, relief(pattern, p, along, 5));
            // No step anywhere: a point a thousandth away reads about the same.
            let next = relief(pattern, p + Vec3A::splat(1e-3), along, 5);
            assert!(
                (next - n).abs() < 0.05,
                "{pattern:?} at {p}: {n} then {next}"
            );
            (low, high) = (low.min(n), high.max(n));
        }
        // It draws something: the values spread over most of what they may be.
        assert!(high - low > 0.8, "{pattern:?} from {low} to {high}");
    }
    // Plates stay where the surface was and bumps only raise it.
    for p in scattered(2000, 6.0) {
        assert!(relief(Pattern::Cells, p, along, 1) >= 0.0);
        assert!(relief(Pattern::Bumps, p, along, 1) <= 0.0);
        assert!(relief(Pattern::Scales, p, along, 1) <= 0.0);
    }
    assert_ne!(
        relief(Pattern::Cells, Vec3A::new(0.3, 0.4, 0.5), along, 1),
        relief(Pattern::Cells, Vec3A::new(0.3, 0.4, 0.5), along, 2)
    );
}

#[test]
fn a_smooth_fills_a_groove_near_its_stroke_and_leaves_the_rest() {
    let ball = Node::sphere(Vec3::ZERO, 1.0, 0);
    let grooved = Node::brush(
        ball,
        Brush::Crease,
        vec![Vec3::new(-0.5, 0.0, 0.87), Vec3::new(0.5, 0.0, 0.87)],
        0.08,
        0.03,
        Vec3::Z,
    );
    let rough = Program::compile(&grooved);
    let at = Vec3::new(-0.5, 0.0, 0.87);
    let soft = Program::compile(&Node::smooth(grooved.clone(), at, at, 0.3, 0.06));
    assert_eq!(soft.moved(), rough.moved() + 0.12);
    // The bottom of the groove, on the ball: it is sunk less where smoothed.
    let bottom = Vec3A::new(-0.5, 0.0, 0.866);
    assert!(rough.eval(bottom) > 0.02);
    assert!(soft.eval(bottom) < 0.6 * rough.eval(bottom));
    // The other end of the groove is out of reach: the very same field.
    for p in scattered(2000, 1.5) {
        if (p - Vec3A::from(at)).length() >= 0.3 {
            assert_eq!(soft.eval(p), rough.eval(p));
        }
    }
    assert_eq!(soft.sample(bottom).part, rough.sample(bottom).part);
    // Cheaper far away, the same near the surface, never past the truth.
    for p in scattered(3000, 1.6) {
        let (near, exact) = (soft.eval_near(p, 0.05), soft.eval(p));
        assert!(near.abs() <= exact.abs() + 1e-5 && (near < 0.0) == (exact < 0.0));
        if exact.abs() < 0.05 {
            assert_eq!(near, exact);
        }
    }
    // One over another, and under a warp: each leaves the point as it found it.
    let twice = Node::smooth(
        Node::smooth(grooved.clone(), at, at, 0.3, 0.06).mirrored_x(),
        at,
        Vec3::new(0.5, 0.0, 0.87),
        0.2,
        0.04,
    );
    assert_eq!(twice.smooths(), 2);
    let twice = Program::compile(&twice);
    for p in scattered(500, 1.5) {
        assert!(twice.eval(p).is_finite());
        if (p - Vec3A::new(0.0, 0.0, 0.87)).length() > 1.2 {
            assert_eq!(twice.eval(p), rough.eval(Vec3A::new(-p.x, p.y, p.z)));
        }
    }
}

#[test]
fn the_box_of_a_row_of_grabs_does_not_grow_with_each_of_them() {
    let mut node = Node::sphere(Vec3::ZERO, 1.0, 0);
    let pull = Vec3::new(0.3, 0.8, 0.5).normalize();
    for _ in 0..6 {
        node = Node::warp(
            node,
            Warp::Grab { by: 0.02 },
            Vec3::new(0.0, 1.0, 0.0),
            pull,
            pull.any_orthonormal_vector(),
            0.2,
        );
    }
    let size = node.bounds().size();
    assert!(size.max_element() < 2.5, "{size}");
}
