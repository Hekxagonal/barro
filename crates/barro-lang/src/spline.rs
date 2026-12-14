//! Turns the control points of a `sweep` into the chain of spheres the SDF uses.

use barro_sdf::Vec3;

/// Samples a curve through `points` (at least two, no two in a row equal),
/// with the radii of `radii` (at least one) spread evenly along its length.
pub fn sample(points: &[Vec3], radii: &[f32]) -> Vec<(Vec3, f32)> {
    let spans = points.len() - 1;
    let knots = radii.len().saturating_sub(1);
    // A straight sweep with at most two radii is exactly one capsule.
    if spans == 1 && knots <= 1 {
        let last = radii[radii.len() - 1];
        return vec![(points[0], radii[0]), (points[1], last)];
    }

    // The curve as a fine polyline, to measure it.
    let mut line = vec![points[0]];
    if spans == 1 {
        line.push(points[1]);
    } else {
        const FINE: usize = 24;
        let at = |i: isize| -> Vec3 {
            if i < 0 {
                points[0] * 2.0 - points[1]
            } else if i as usize >= points.len() {
                points[spans] * 2.0 - points[spans - 1]
            } else {
                points[i as usize]
            }
        };
        for i in 0..spans as isize {
            for step in 1..=FINE {
                let t = step as f32 / FINE as f32;
                line.push(catmull_rom(at(i - 1), at(i), at(i + 1), at(i + 2), t));
            }
        }
    }
    let mut lengths = vec![0.0f32];
    for pair in line.windows(2) {
        lengths.push(lengths[lengths.len() - 1] + (pair[1] - pair[0]).length());
    }
    let total = lengths[lengths.len() - 1];

    let segments = if spans == 1 {
        knots * 6
    } else {
        (spans * 12).max(knots * 6)
    }
    .clamp(1, 128);

    let mut cursor = 0;
    (0..=segments)
        .map(|i| {
            let t = i as f32 / segments as f32;
            let target = t * total;
            while cursor + 2 < lengths.len() && lengths[cursor + 1] < target {
                cursor += 1;
            }
            let span = (lengths[cursor + 1] - lengths[cursor]).max(1e-12);
            let f = ((target - lengths[cursor]) / span).clamp(0.0, 1.0);
            (line[cursor].lerp(line[cursor + 1], f), radius_at(radii, t))
        })
        .collect()
}

/// Radius at fraction `t` of the length.
fn radius_at(radii: &[f32], t: f32) -> f32 {
    match radii.len() {
        1 => radii[0],
        2 => radii[0] + (radii[1] - radii[0]) * t,
        n => {
            let u = t.clamp(0.0, 1.0) * (n - 1) as f32;
            let i = (u.floor() as usize).min(n - 2);
            let f = u - i as f32;
            let (p0, p1, p2, p3) = (
                radii[i.saturating_sub(1)],
                radii[i],
                radii[i + 1],
                radii[(i + 2).min(n - 1)],
            );
            let value = 0.5
                * (2.0 * p1
                    + (p2 - p0) * f
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * f * f
                    + (3.0 * p1 - p0 - 3.0 * p2 + p3) * f * f * f);
            // A smooth curve through the radii may overshoot; keep it in range.
            let (low, high) = radii
                .iter()
                .fold((f32::MAX, f32::MIN), |(l, h), r| (l.min(*r), h.max(*r)));
            value.clamp(low, high)
        }
    }
}

/// Centripetal Catmull-Rom between `p1` and `p2`, `t` from 0 to 1.
fn catmull_rom(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let knot = |a: Vec3, b: Vec3| (b - a).length().sqrt().max(1e-6);
    let t0 = 0.0;
    let t1 = t0 + knot(p0, p1);
    let t2 = t1 + knot(p1, p2);
    let t3 = t2 + knot(p2, p3);
    let t = t1 + (t2 - t1) * t;
    let mix = |a: Vec3, b: Vec3, ta: f32, tb: f32| {
        a * ((tb - t) / (tb - ta)) + b * ((t - ta) / (tb - ta))
    };
    let a1 = mix(p0, p1, t0, t1);
    let a2 = mix(p1, p2, t1, t2);
    let a3 = mix(p2, p3, t2, t3);
    let b1 = mix(a1, a2, t0, t2);
    let b2 = mix(a2, a3, t1, t3);
    mix(b1, b2, t1, t2)
}
