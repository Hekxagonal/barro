//! A fillet that is not the same all around a junction: its width is given at
//! a few places and changes evenly between them.

use glam::{Vec3, Vec3A};

use crate::ops::{smax, smin};

/// How far past the widest of the given fillets one can get between points,
/// as a multiple of it.
pub(crate) const REACH: f32 = 1.2;

/// The width of the fillet at any place: a sum of one smooth cone per point,
/// `base + sum(weight * sqrt(distance^2 + round))`, kept between zero and
/// [`REACH`] times the widest. It is exactly the given width at each point.
///
/// An average weighted by distance is simpler, but goes flat around each point
/// and leaves a wavy edge between them.
#[derive(Clone, Debug)]
pub(crate) struct Fillet {
    pub curve: Curve,
    /// Each point and its weight.
    pub pins: Vec<(Vec3A, f32)>,
}

/// The numbers of a [`Fillet`] that are not its points.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Curve {
    pub base: f32,
    /// Square of how rounded the tip of each cone is.
    pub round: f32,
    /// Narrowest and widest of the given fillets.
    pub low: f32,
    pub high: f32,
}

impl Curve {
    /// The width of the fillet at `p`.
    #[inline]
    pub fn at(&self, p: Vec3A, pins: &[(Vec3A, f32)]) -> f32 {
        let raw = pins.iter().fold(self.base, |k, (pin, weight)| {
            k + weight * ((p - *pin).length_squared() + self.round).sqrt()
        });
        // Soft limits that leave alone what is between `low` and `high`: a
        // hard one shows as a line where it starts.
        let k = smin(raw, REACH * self.high, (REACH - 1.0) * self.high);
        smax(k, 0.0, self.low)
    }
}

impl Fillet {
    /// The fillet that has the width `points[i].1` at `points[i].0`. The
    /// points must be in different places.
    pub fn fit(points: &[(Vec3, f32)]) -> Fillet {
        let n = points.len();
        let distance2 = |i: usize, j: usize| {
            let d = points[i].0.as_dvec3() - points[j].0.as_dvec3();
            d.length_squared()
        };
        let mut closest = f64::MAX;
        for i in 0..n {
            for j in 0..i {
                closest = closest.min(distance2(i, j));
            }
        }
        let round = 0.01 * closest;
        // One equation per point, and the weights add up to zero so that the
        // width does not run away far from the points. The last unknown is
        // the base.
        let mut rows = vec![vec![0.0f64; n + 2]; n + 1];
        for i in 0..n {
            for (j, value) in rows[i].iter_mut().enumerate().take(n) {
                *value = (distance2(i, j) + round).sqrt();
            }
            rows[i][n] = 1.0;
            rows[i][n + 1] = f64::from(points[i].1);
            rows[n][i] = 1.0;
        }
        let solution = solve(rows);
        let widths = points.iter().map(|p| p.1);
        Fillet {
            curve: Curve {
                base: solution[n] as f32,
                round: round as f32,
                low: widths.clone().fold(f32::MAX, f32::min),
                high: widths.fold(0.0, f32::max),
            },
            pins: points
                .iter()
                .zip(&solution)
                .map(|(p, w)| (p.0.into(), *w as f32))
                .collect(),
        }
    }

    /// How much the field can change because the width does, per unit of
    /// length: each cone has a slope of one at most, and a sixth of a change
    /// of the width reaches the field.
    pub fn fade(&self) -> f32 {
        self.pins.iter().map(|(_, w)| w.abs()).sum::<f32>() / 6.0
    }
}

/// How much a blend with a fillet per point adds to the rate of change of the
/// field. Above 1 the fillet changes too fast for rays to walk safely: such a
/// set of points must be refused.
pub fn fillet_fade(points: &[(Vec3, f32)]) -> f32 {
    Fillet::fit(points).fade()
}

/// Solves a linear system, one row per equation with the right side last.
fn solve(mut rows: Vec<Vec<f64>>) -> Vec<f64> {
    let n = rows.len();
    for column in 0..n {
        let pivot = (column..n)
            .max_by(|a, b| rows[*a][column].abs().total_cmp(&rows[*b][column].abs()))
            .unwrap_or(column);
        rows.swap(column, pivot);
        let (done, below) = rows.split_at_mut(column + 1);
        let lead = &done[column];
        for row in below {
            let factor = row[column] / lead[column];
            for (value, above) in row.iter_mut().zip(lead).skip(column) {
                *value -= factor * above;
            }
        }
    }
    let mut solution = vec![0.0; n];
    for i in (0..n).rev() {
        let known: f64 = (i + 1..n).map(|j| rows[i][j] * solution[j]).sum();
        solution[i] = (rows[i][n] - known) / rows[i][i];
    }
    solution
}
