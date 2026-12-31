//! Turns the control points of a `sweep` into the chain of spheres the SDF uses.

use barro_sdf::Vec3;

/// A tube wound around the curve instead of lying on it.
pub struct Coil {
    /// Times it goes around from start to end; the sign is the hand.
    pub turns: f32,
    /// How far from the curve it goes, spread along the length like the radii.
    pub amplitude: Vec<f32>,
    /// A wave in one plane instead of a coil: it swings to one side of the
    /// curve and to the other, and begins on the curve.
    pub flat: bool,
    /// The side the coil starts on, or the wave swings to first. It is taken
    /// across the curve; without it, up, or front for a curve that starts
    /// upright.
    pub towards: Option<Vec3>,
    /// Angle added to the turn, in radians: a coil starts that far around,
    /// a wave that far into its swing.
    pub phase: f32,
}

/// Whether a coil can start towards `side` on a curve through `points`: not
/// when the curve itself starts that way.
pub fn crosses(points: &[Vec3], side: Vec3) -> bool {
    let along = (points[1] - points[0]).normalize_or_zero();
    side.normalize_or_zero().cross(along).length() > 0.05
}

/// Most turns of one coil: with more, the cones of a turn are too few for it
/// to look round.
pub const MOST_TURNS: f32 = 10.0;

/// Samples a curve through `points` (at least two, no two in a row equal),
/// with the radii of `radii` (at least one) spread evenly along its length.
pub fn sample(points: &[Vec3], radii: &[f32]) -> Vec<(Vec3, f32)> {
    wound(points, radii, None, None)
}

/// Moves the centre of a tube, given with its radius there, to where it may
/// be: out of a shape the tube lies on.
pub type Keep<'a> = &'a dyn Fn(Vec3, f32) -> Vec3;

/// The shape a ribbon lies on, at a point: how far out of it the point is,
/// and the way out.
pub type Ground<'a> = &'a dyn Fn(Vec3) -> (f32, Vec3);

/// Length of the curve through `points`.
pub fn length(points: &[Vec3]) -> f32 {
    let line = sample(points, &[1.0]);
    line.windows(2).map(|w| (w[1].0 - w[0].0).length()).sum()
}

/// [`sample`], with the tube wound around the curve when there is a `coil`.
pub fn wound(
    points: &[Vec3],
    radii: &[f32],
    coil: Option<&Coil>,
    keep: Option<Keep>,
) -> Vec<(Vec3, f32)> {
    let spans = points.len() - 1;
    let knots = radii.len().saturating_sub(1);
    // A straight sweep with at most two radii is exactly one capsule.
    if spans == 1 && knots <= 1 && coil.is_none() && keep.is_none() {
        let last = radii[radii.len() - 1];
        return vec![(points[0], radii[0]), (points[1], last)];
    }
    let (mut fine, _) = stepped(points, radii, coil);
    if let Some(keep) = keep {
        for (point, radius) in &mut fine {
            *point = keep(*point, *radius);
        }
    }
    let most = if coil.is_some() {
        MOST_COILED
    } else {
        MOST_CONES
    };
    cones(&fine, least(points, radii), most)
}

/// Strands side by side on one curve: a lock of hair, a ribbon, a braid.
pub struct Ribbon {
    /// How many strands, at least one.
    pub strands: usize,
    /// From the first strand to the last, spread along the length like the
    /// radii.
    pub width: Vec<f32>,
    /// How far the ribbon turns over about its curve from start to end, in
    /// radians.
    pub twist: f32,
    /// One flat body instead of strands: `width` is from edge to edge, and
    /// the strands are close enough to be one smooth face.
    pub band: bool,
}

/// The spheres of one tube, in order: centre and radius.
pub type Chain = Vec<(Vec3, f32)>;

/// Most strands of one lock.
pub const MOST_STRANDS: usize = 24;

/// The strands of a ribbon on the curve through `points`, wound when there
/// is a `coil`: the middle of the ribbon, which is where it is anchored, and
/// then each strand, all with the radii of `radii`.
///
/// The strands lie across the curve they follow, so the ribbon keeps its
/// width where the curve turns. A wave has them in its own plane, a coil
/// along the line it goes around, as a ringlet, and a plain curve towards
/// the side asked for. On a `ground` they lie along its surface instead.
pub fn ribbon(
    points: &[Vec3],
    radii: &[f32],
    coil: Option<&Coil>,
    ribbon: &Ribbon,
    keep: Option<Keep>,
    ground: Option<Ground>,
) -> (Chain, Vec<Chain>) {
    let (fine, across) = stepped(points, radii, coil);
    let across = settled(&fine, across, ribbon, keep, ground);
    let least = least(points, radii);
    let strand = |share: f32| {
        cones(
            &beside(&fine, &across, ribbon, keep, share),
            least,
            MOST_STRAND,
        )
    };
    let strands = (0..ribbon.strands)
        .map(|i| {
            if ribbon.strands == 1 {
                strand(0.0)
            } else {
                strand(i as f32 / (ribbon.strands - 1) as f32 - 0.5)
            }
        })
        .collect();
    (strand(0.0), strands)
}

/// The directions `across` a ribbon, laid flat on the `ground` it lies on.
///
/// Where the middle of the ribbon is on the ground, its width goes along the
/// surface, across the line, whichever way the line turns on its way. Where
/// it is clear of the ground it keeps the lie it had where it left, carried
/// along the line without turning about it, as hair hangs from a head. A
/// ribbon that never comes near the ground lies as it was given.
fn settled(
    fine: &[(Vec3, f32)],
    across: Vec<Vec3>,
    ribbon: &Ribbon,
    keep: Option<Keep>,
    ground: Option<Ground>,
) -> Vec<Vec3> {
    let Some(ground) = ground else {
        return across;
    };
    let last = fine.len() - 1;
    let heading =
        |i: usize| (fine[(i + 1).min(last)].0 - fine[i.saturating_sub(1)].0).normalize_or_zero();
    let flat: Vec<(Vec3, f32)> = fine
        .iter()
        .enumerate()
        .map(|(i, (point, radius))| {
            let along = heading(i);
            let middle = keep.map_or(*point, |keep| keep(*point, *radius));
            let (away, out) = ground(middle);
            let wide = radius_at(&ribbon.width, i as f32 / last as f32).max(*radius);
            let near = 2.0 * radius;
            let weight = 1.0 - ((away - near) / wide.max(1e-6)).clamp(0.0, 1.0);
            let weight = weight * weight * (3.0 - 2.0 * weight);
            match out.cross(along).try_normalize() {
                Some(side) => (side, weight),
                // The line stands on the surface there: no side is flat.
                None => (Vec3::ZERO, 0.0),
            }
        })
        .collect();
    // One hand for the whole ribbon, the one nearer to how it was given.
    let agree: f32 = flat
        .iter()
        .zip(&across)
        .map(|((side, weight), given)| weight * side.dot(*given))
        .sum();
    let hand = if agree < 0.0 { -1.0 } else { 1.0 };
    let carry = |side: Vec3, i: usize| {
        let along = heading(i);
        (side - along * side.dot(along))
            .try_normalize()
            .unwrap_or(side)
    };
    let mut sides: Vec<Option<Vec3>> = Vec::with_capacity(flat.len());
    let mut before: Option<Vec3> = None;
    for (i, (side, weight)) in flat.iter().enumerate() {
        let now = match before {
            None if *weight == 0.0 => None,
            None => Some(*side * hand),
            Some(before) => {
                let carried = carry(before, i);
                Some(
                    carried
                        .lerp(*side * hand, *weight)
                        .try_normalize()
                        .unwrap_or(carried),
                )
            }
        };
        before = now.or(before);
        sides.push(now);
    }
    // The start of a line that comes down to the ground later.
    let Some(first) = sides.iter().position(Option::is_some) else {
        return across;
    };
    for i in (0..first).rev() {
        sides[i] = sides[i + 1].map(|side| carry(side, i));
    }
    sides
        .into_iter()
        .zip(across)
        .map(|(side, given)| side.unwrap_or(given))
        .collect()
}

/// The line of a ribbon that is `share` of its width (-0.5 to 0.5) to the
/// side of its middle, at every step of `fine`.
fn beside(
    fine: &[(Vec3, f32)],
    across: &[Vec3],
    ribbon: &Ribbon,
    keep: Option<Keep>,
    share: f32,
) -> Chain {
    let last = fine.len() - 1;
    let heading =
        |i: usize| (fine[(i + 1).min(last)].0 - fine[i.saturating_sub(1)].0).normalize_or_zero();
    fine.iter()
        .enumerate()
        .map(|(i, (point, radius))| {
            let t = i as f32 / last as f32;
            let (along, angle) = (heading(i), ribbon.twist * t);
            let side = across[i] * angle.cos() + along.cross(across[i]) * angle.sin();
            let wide = radius_at(&ribbon.width, t).max(0.0);
            let wide = if ribbon.band {
                (wide - 2.0 * radius).max(0.0)
            } else {
                wide
            };
            let at = *point + side * (wide * share);
            (keep.map_or(at, |keep| keep(at, *radius)), *radius)
        })
        .collect()
}

/// A triangle of a band: each corner and the radius there.
pub type Triangle = [(Vec3, f32); 3];

/// A band on the curve through `points`, as [`ribbon`] takes it: its middle,
/// which is where it is anchored, and the triangles of its face, `lanes`
/// side by side across it. One lane is a face that is straight across; more
/// let it bend across, around a shape it lies on.
pub fn band(
    points: &[Vec3],
    radii: &[f32],
    coil: Option<&Coil>,
    ribbon: &Ribbon,
    keep: Option<Keep>,
    ground: Option<Ground>,
    lanes: usize,
) -> (Chain, Vec<Triangle>) {
    let (fine, across) = stepped(points, radii, coil);
    let across = settled(&fine, across, ribbon, keep, ground);
    let lines: Vec<Chain> = (0..=lanes)
        .map(|k| beside(&fine, &across, ribbon, keep, k as f32 / lanes as f32 - 0.5))
        .collect();
    let middle = beside(&fine, &across, ribbon, keep, 0.0);
    // A row of triangles ends where an edge or the middle has turned enough,
    // or the profile has, and no row is longer than a twelfth of the band.
    let last = fine.len() - 1;
    let turn = |line: &Chain, i: usize| {
        let before = (line[i].0 - line[i - 1].0).normalize_or_zero();
        let after = (line[i + 1].0 - line[i].0).normalize_or_zero();
        before.dot(after).clamp(-1.0, 1.0).acos()
    };
    let steepness = |i: usize| {
        let step = (middle[i + 1].0 - middle[i].0).length().max(1e-12);
        ((middle[i + 1].1 - middle[i].1) / step).atan()
    };
    let rows = |most_turn: f32| {
        let mut rows = vec![0];
        let (mut turned, mut since) = (0.0f32, 0);
        for i in 1..last {
            let bend = turn(&lines[0], i)
                .max(turn(&lines[lanes], i))
                .max(turn(&middle, i));
            turned += bend + (steepness(i) - steepness(i - 1)).abs();
            since += 1;
            if turned >= most_turn || since * 12 >= last {
                rows.push(i);
                (turned, since) = (0.0, 0);
            }
        }
        rows.push(last);
        rows
    };
    let mut cuts = rows(MOST_TURN);
    if cuts.len() > MOST_ROWS + 1 {
        cuts = (0..=MOST_ROWS).map(|i| i * last / MOST_ROWS).collect();
    }
    let mut triangles = Vec::with_capacity(2 * lanes * (cuts.len() - 1));
    for row in cuts.windows(2) {
        for lane in lines.windows(2) {
            let (a, b) = (lane[0][row[0]], lane[1][row[0]]);
            let (c, d) = (lane[1][row[1]], lane[0][row[1]]);
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
    }
    (cones(&middle, least(points, radii), MOST_STRAND), triangles)
}

/// Most rows of triangles along a band.
const MOST_ROWS: usize = 160;

/// Fewest cones of the curve through `points` with the profile `radii`.
fn least(points: &[Vec3], radii: &[f32]) -> usize {
    let spans = points.len() - 1;
    let knots = radii.len().saturating_sub(1);
    if spans == 1 {
        knots * 6
    } else {
        (spans * 12).max(knots * 6)
    }
}

/// The tube at even steps of length, fine enough to measure how it bends and
/// wound when there is a `coil`, and at each step the direction across it in
/// which the strands of a ribbon lie.
fn stepped(points: &[Vec3], radii: &[f32], coil: Option<&Coil>) -> (Vec<(Vec3, f32)>, Vec<Vec3>) {
    let line = polyline(points);
    let mut lengths = vec![0.0f32];
    for pair in line.windows(2) {
        lengths.push(lengths[lengths.len() - 1] + (pair[1] - pair[0]).length());
    }
    let total = lengths[lengths.len() - 1];

    // A coil needs enough steps in each turn.
    let steps = coil.map_or(STEPS, |coil| {
        STEPS.max((coil.turns.abs() * 64.0).ceil() as usize)
    });
    let mut cursor = 0;
    let mut fine: Vec<(Vec3, f32)> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let target = t * total;
            while cursor + 2 < lengths.len() && lengths[cursor + 1] < target {
                cursor += 1;
            }
            let span = (lengths[cursor + 1] - lengths[cursor]).max(1e-12);
            let f = ((target - lengths[cursor]) / span).clamp(0.0, 1.0);
            (line[cursor].lerp(line[cursor + 1], f), radius_at(radii, t))
        })
        .collect();
    let across = wind(&mut fine, coil);
    (fine, across)
}

/// The curve through `points` as a fine polyline, to measure it: [`FINE`]
/// steps for each span, or the two points of a straight one.
fn polyline(points: &[Vec3]) -> Vec<Vec3> {
    let spans = points.len() - 1;
    let mut line = vec![points[0]];
    if spans == 1 {
        line.push(points[1]);
        return line;
    }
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
    line
}

/// Steps of [`polyline`] in each span of a curve.
const FINE: usize = 24;

/// The points of a curve that is the first `share` (0 to 1) of the length of
/// the one through `points`: the points it passes up to there, and where it
/// is cut.
pub fn shortened(points: &[Vec3], share: f32) -> Vec<Vec3> {
    let line = polyline(points);
    let total: f32 = line.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    let target = total * share.clamp(0.0, 1.0);
    let mut walked = 0.0;
    for (i, pair) in line.windows(2).enumerate() {
        let step = (pair[1] - pair[0]).length();
        if walked + step >= target || i + 2 == line.len() {
            let cut = pair[0].lerp(
                pair[1],
                ((target - walked) / step.max(1e-12)).clamp(0.0, 1.0),
            );
            // The span the cut is in, and the points before it.
            let span = if points.len() == 2 { 0 } else { i / FINE };
            let mut kept = points[..=span].to_vec();
            if (cut - kept[span]).length() < 1e-4 * total.max(1e-6) {
                if span == 0 {
                    return vec![points[0], points[0].lerp(points[1], 1e-3)];
                }
                return kept;
            }
            kept.push(cut);
            return kept;
        }
        walked += step;
    }
    points.to_vec()
}

/// Picks the cones of a tube given at even steps: at least `least`, at most
/// `most`, and between the two as many as its turning asks for.
fn cones(fine: &[(Vec3, f32)], least: usize, most: usize) -> Vec<(Vec3, f32)> {
    let steps = fine.len() - 1;
    let total: f32 = fine.windows(2).map(|w| (w[1].0 - w[0].0).length()).sum();

    // How much the outline turns up to each step, in radians: the turn of the
    // centre line plus the change of the slope of the profile. Each cone is
    // straight, so the joint between two shows as a band when it turns much.
    let step = total / steps as f32;
    let heading = |i: usize| (fine[i + 1].0 - fine[i].0).normalize_or_zero();
    let slope = |i: usize| ((fine[i + 1].1 - fine[i].1) / step.max(1e-12)).atan();
    let mut turned = vec![0.0f32; steps + 1];
    for i in 1..steps {
        let turn = heading(i - 1).dot(heading(i)).clamp(-1.0, 1.0).acos();
        turned[i] = turned[i - 1] + turn + (slope(i) - slope(i - 1)).abs();
    }
    turned[steps] = turned[steps - 1];
    let turn = turned[steps];
    let segments = least.max((turn / MOST_TURN).ceil() as usize).clamp(1, most);

    // Cones are spent half evenly along the length and half where it turns.
    let measure = |i: usize| {
        let even = i as f32 / steps as f32;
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
                return fine[steps];
            }
            let target = i as f32 / segments as f32;
            while cursor + 2 <= steps && measure(cursor + 1) < target {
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
/// Most cones of a coiled one, which turns all the way.
const MOST_COILED: usize = 256;
/// Most cones of one strand of a ribbon: a lock is many of them.
const MOST_STRAND: usize = 96;
/// Steps along a curve, to measure how it bends.
const STEPS: usize = 256;

/// Moves the points of a curve, given at even steps, onto a coil around it
/// when there is one, and gives at each step the direction across the tube
/// in which the strands of a ribbon lie.
///
/// The side the coil starts on is carried along the curve without turning
/// about it, so the coil turns only as much as it was asked. It starts
/// towards the side asked for, or up, or in front of a curve that itself
/// starts up or down.
fn wind(fine: &mut [(Vec3, f32)], coil: Option<&Coil>) -> Vec<Vec3> {
    let last = fine.len() - 1;
    let centre: Vec<Vec3> = fine.iter().map(|(p, _)| *p).collect();
    let heading =
        |i: usize| (centre[(i + 1).min(last)] - centre[i.saturating_sub(1)]).normalize_or_zero();
    let across = |side: Vec3, along: Vec3| (side - along * side.dot(along)).normalize_or_zero();
    let start = heading(0);
    let first = coil
        .and_then(|coil| coil.towards)
        .unwrap_or(if start.y.abs() > 0.9 {
            Vec3::Z
        } else {
            Vec3::Y
        });
    let mut side = across(first, start);
    // The face of the ribbon at each step, and the side to fall back on.
    let mut faces = Vec::with_capacity(fine.len());
    for (i, (point, _)) in fine.iter_mut().enumerate() {
        let along = heading(i);
        let carried = across(side, along);
        if carried != Vec3::ZERO {
            side = carried;
        }
        let Some(coil) = coil else {
            faces.push((along.cross(side), side));
            continue;
        };
        let t = i as f32 / last as f32;
        let angle = std::f32::consts::TAU * coil.turns * t + coil.phase;
        let out = if coil.flat {
            side * angle.sin()
        } else {
            side * angle.cos() + along.cross(side) * angle.sin()
        };
        *point += out * radius_at(&coil.amplitude, t).max(0.0);
        // A wave is a ribbon in its own plane; a coil faces out, a ringlet.
        faces.push(if coil.flat {
            (along.cross(side), side)
        } else {
            (out, along)
        });
    }
    (0..=last)
        .map(|i| {
            let along =
                (fine[(i + 1).min(last)].0 - fine[i.saturating_sub(1)].0).normalize_or_zero();
            let (face, spare) = faces[i];
            face.cross(along).try_normalize().unwrap_or(spare)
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
