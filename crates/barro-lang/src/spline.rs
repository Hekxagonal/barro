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

    // The tube at even steps of length, fine enough to measure how it bends.
    const STEPS: usize = 256;
    let mut cursor = 0;
    let fine: Vec<(Vec3, f32)> = (0..=STEPS)
        .map(|i| {
            let t = i as f32 / STEPS as f32;
            let target = t * total;
            while cursor + 2 < lengths.len() && lengths[cursor + 1] < target {
                cursor += 1;
            }
            let span = (lengths[cursor + 1] - lengths[cursor]).max(1e-12);
            let f = ((target - lengths[cursor]) / span).clamp(0.0, 1.0);
            (line[cursor].lerp(line[cursor + 1], f), radius_at(radii, t))
        })
        .collect();

    // How much the outline turns up to each step, in radians: the turn of the
    // centre line plus the change of the slope of the profile. Each cone is
    // straight, so the joint between two shows as a band when it turns much.
    let step = total / STEPS as f32;
    let heading = |i: usize| (fine[i + 1].0 - fine[i].0).normalize_or_zero();
    let slope = |i: usize| ((fine[i + 1].1 - fine[i].1) / step.max(1e-12)).atan();
    let mut turned = vec![0.0f32; STEPS + 1];
    for i in 1..STEPS {
        let turn = heading(i - 1).dot(heading(i)).clamp(-1.0, 1.0).acos();
        turned[i] = turned[i - 1] + turn + (slope(i) - slope(i - 1)).abs();
    }
    turned[STEPS] = turned[STEPS - 1];
    let turn = turned[STEPS];

    let least = if spans == 1 {
        knots * 6
    } else {
        (spans * 12).max(knots * 6)
    };
    let segments = least
        .max((turn / MOST_TURN).ceil() as usize)
        .clamp(1, MOST_CONES);

    // Cones are spent half evenly along the length and half where it turns.
    let measure = |i: usize| {
        let even = i as f32 / STEPS as f32;
        if turn > 1e-4 {
            0.5 * even + 0.5 * turned[i] / turn
        } else {
            even
        }
    };
    let mut cursor = 0;
    (0..=segments)
        .map(|i| {
            if i == segments {
                return fine[STEPS];
            }
            let target = i as f32 / segments as f32;
            while cursor + 2 <= STEPS && measure(cursor + 1) < target {
                cursor += 1;
            }
            let (low, high) = (measure(cursor), measure(cursor + 1));
            let f = ((target - low) / (high - low).max(1e-12)).clamp(0.0, 1.0);
            let (a, b) = (fine[cursor], fine[cursor + 1]);
            (a.0.lerp(b.0, f), a.1 + (b.1 - a.1) * f)
        })
        .collect()
}

/// Most that the outline of a sweep turns from one cone to the next, in
/// radians (about 3 degrees), while there are cones left to spend.
const MOST_TURN: f32 = 0.05;
/// Most cones of one sweep.
const MOST_CONES: usize = 128;

/// Radius at fraction `t` of the length.
fn radius_at(radii: &[f32], t: f32) -> f32 {
    match radii.len() {
        1 => radii[0],
        2 => radii[0] + (radii[1] - radii[0]) * t,
        n => {
            let u = t.clamp(0.0, 1.0) * (n - 1) as f32;
            let i = (u.floor() as usize).min(n - 2);
            let f = u - i as f32;
            let rise = radii[i + 1] - radii[i];
            let (m0, m1) = (slope_at(radii, i), slope_at(radii, i + 1));
            let (f2, f3) = (f * f, f * f * f);
            radii[i] + m0 * (f3 - 2.0 * f2 + f) + rise * (3.0 * f2 - 2.0 * f3) + m1 * (f3 - f2)
        }
    }
}

/// Slope of the profile at radius `i`, per stretch between two radii.
///
/// At an end it is the slope of the stretch beside it, so that a tip that
/// narrows keeps narrowing to the end instead of levelling off into a knob.
/// Inside it is the mean of the two stretches, held back so that the profile
/// never passes the radii it was given: flat where they turn from growing to
/// shrinking, and at most three times the gentler stretch.
fn slope_at(radii: &[f32], i: usize) -> f32 {
    let n = radii.len();
    if i == 0 {
        return radii[1] - radii[0];
    }
    if i == n - 1 {
        return radii[n - 1] - radii[n - 2];
    }
    let (before, after) = (radii[i] - radii[i - 1], radii[i + 1] - radii[i]);
    if before * after <= 0.0 {
        return 0.0;
    }
    let most = 3.0 * before.abs().min(after.abs());
    (0.5 * (before + after)).clamp(-most, most)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tip_that_narrows_keeps_narrowing_to_the_end() {
        let radii = [0.065, 0.09, 0.05];
        let mut last = radius_at(&radii, 0.5);
        for i in 1..=50 {
            let radius = radius_at(&radii, 0.5 + 0.01 * i as f32);
            assert!(radius < last, "it stops narrowing at {i}");
            last = radius;
        }
        // The last hundredth still falls about as fast as the whole stretch.
        let fall = radius_at(&radii, 0.99) - radius_at(&radii, 1.0);
        assert!(
            fall > 0.7 * (0.09 - 0.05) / 50.0,
            "the tip levels off: {fall}"
        );
    }

    #[test]
    fn the_profile_never_passes_the_radii_it_was_given() {
        for radii in [
            &[0.22, 0.12, 0.1, 0.16][..],
            &[0.065, 0.09, 0.05],
            &[0.1, 0.5, 0.5, 0.1, 0.4],
        ] {
            let stretches = radii.len() - 1;
            for i in 0..=400 {
                let t = i as f32 / 400.0;
                let stretch = ((t * stretches as f32) as usize).min(stretches - 1);
                let (a, b) = (radii[stretch], radii[stretch + 1]);
                let radius = radius_at(radii, t);
                assert!(
                    radius >= a.min(b) - 1e-5 && radius <= a.max(b) + 1e-5,
                    "{radius} at {t} is outside {a} to {b}"
                );
            }
        }
    }

    #[test]
    fn a_sweep_spends_more_cones_where_it_turns() {
        let line = [Vec3::ZERO, Vec3::Y, Vec3::Y * 2.0];
        let plain = sample(&line, &[0.2]);
        assert_eq!(plain.len(), 25);
        let waisted = sample(&line, &[0.4, 0.1, 0.4]);
        let hook = [
            Vec3::ZERO,
            Vec3::Y,
            Vec3::new(0.3, 1.2, 0.0),
            Vec3::new(0.3, 0.2, 0.0),
        ];
        let hooked = sample(&hook, &[0.2, 0.02]).len();
        assert!(hooked > 37 && hooked <= MOST_CONES + 1, "{hooked}");
        // The outline never turns much from one cone to the next.
        let slopes: Vec<f32> = waisted
            .windows(2)
            .map(|w| ((w[1].1 - w[0].1) / (w[1].0 - w[0].0).length()).atan())
            .collect();
        for pair in slopes.windows(2) {
            assert!((pair[1] - pair[0]).abs() < 2.0 * MOST_TURN);
        }
        // The ends stay where they were asked.
        assert_eq!(waisted[0], (Vec3::ZERO, 0.4));
        assert_eq!(waisted[waisted.len() - 1], (Vec3::Y * 2.0, 0.4));
    }
}
