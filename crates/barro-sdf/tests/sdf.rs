use barro_sdf::{ellipsoid, smax, smin, sphere, Node, Program, Vec3, Vec3A};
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
        prop_assert!(s >= a.min(b) - k * 0.25 - 1e-6);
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
