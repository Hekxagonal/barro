//! The box the surface really fills, measured on the field itself.
//!
//! [`Program::bounds`] is a box that surely contains the surface, with room
//! to spare. A mesh gives a tighter one, but it depends on the grid: a tip
//! thinner than a cell is not in the mesh, and the piece comes out shorter.
//! The size of a model, and with it the scale of a piece to print, must not
//! change with the grid that happens to be used, so it is measured here.

use glam::Vec3A;
use rayon::prelude::*;

use crate::{sample_grid, Aabb, Program};

/// Cells along the longest side of the grid that finds where to look.
const CELLS: f32 = 96.0;

/// Samples of the grid moved onto the surface, for each of the six sides:
/// the ones farthest out.
const SEEDS: usize = 1024;

/// Points climbed from, for each of the six sides.
const CLIMBERS: usize = 12;

impl Program {
    /// The box of the surface: the lowest and the highest point it reaches
    /// along each axis, to about a millionth of the longest side. `None` for
    /// a model without a surface.
    ///
    /// A coarse grid finds the points near the surface; on each side the
    /// outermost of them are moved onto it, and from there the surface is
    /// climbed as far as it goes. A feature thinner than a cell of the grid
    /// is found all the same, since the samples next to it are moved onto
    /// it. What can be missed is a spike under a cell tall on a flat face
    /// thousands of cells wide, which no mesh would show either.
    pub fn extent(&self) -> Option<Aabb> {
        let bounds = self.bounds();
        let longest = bounds.size().max_element();
        if self.is_empty() || !longest.is_finite() || longest <= 0.0 {
            return None;
        }
        let cell = longest / CELLS;
        let origin = Vec3A::from(bounds.min) - Vec3A::splat(cell);
        let dims = ((bounds.size() / cell).ceil().as_uvec3() + 3).to_array();
        let [nx, ny, nz] = dims.map(|d| d as usize);
        // Every point of the surface has a sample within 0.87 of a cell, and
        // the field there is no larger than that distance, or a little
        // larger where space is stretched.
        let near = 1.5 * cell / self.step_scale().max(0.05);
        let field = sample_grid(self, origin, cell, [nx, ny, nz], near);

        let measure = Measure {
            program: self,
            bounds: bounds.expanded(cell),
            tolerance: longest * 2e-6,
            finest: longest * 2e-5,
            band: near + 2.0 * cell,
            cell,
        };
        let near_surface: Vec<u32> = (0..field.len() as u32)
            .into_par_iter()
            .filter(|i| field[*i as usize].abs() <= near)
            .collect();
        if near_surface.is_empty() {
            return None;
        }
        let point = |i: u32| {
            let i = i as usize;
            let at = Vec3A::new(
                (i % nx) as f32,
                (i / nx % ny) as f32,
                (i / (nx * ny)) as f32,
            );
            origin + at * cell
        };

        let sides: Vec<Option<f32>> = (0..6)
            .into_par_iter()
            .map(|side| {
                let towards = Vec3A::AXES[side / 2] * if side % 2 == 0 { -1.0 } else { 1.0 };
                let outer = |a: &Vec3A, b: &Vec3A| b.dot(towards).total_cmp(&a.dot(towards));
                // The samples farthest out are the ones next to the farthest
                // point of the surface, or as far out as it.
                let mut samples: Vec<Vec3A> = near_surface.iter().map(|i| point(*i)).collect();
                if samples.len() > SEEDS {
                    samples.select_nth_unstable_by(SEEDS - 1, outer);
                    samples.truncate(SEEDS);
                }
                let mut seeds: Vec<Vec3A> = samples
                    .into_iter()
                    .filter_map(|p| measure.onto(p, cell * 0.25))
                    .collect();
                seeds.sort_unstable_by(outer);
                seeds
                    .iter()
                    .take(CLIMBERS)
                    .map(|seed| measure.climb(*seed, towards).dot(towards))
                    .reduce(f32::max)
            })
            .collect();
        let sides: Vec<f32> = sides.into_iter().collect::<Option<_>>()?;
        Some(Aabb::new(
            glam::Vec3::new(-sides[0], -sides[2], -sides[4]),
            glam::Vec3::new(sides[1], sides[3], sides[5]),
        ))
    }
}

struct Measure<'a> {
    program: &'a Program,
    /// Nothing outside this box is the surface.
    bounds: Aabb,
    /// How close to the surface a point on it has to be, and the shortest
    /// step worth taking.
    tolerance: f32,
    /// The shortest step a slope is taken with: under it the field, in
    /// single precision, is noise.
    finest: f32,
    /// How far from the surface the field is asked for at most.
    band: f32,
    cell: f32,
}

impl Measure<'_> {
    /// The field at `p`, exact as far from the surface as a sample is taken.
    fn value(&self, p: Vec3A) -> f32 {
        self.program.eval_near(p, self.band)
    }

    /// The gradient of the field at `p`, not normalised.
    fn slope(&self, p: Vec3A, eps: f32) -> Vec3A {
        let at = |d: Vec3A| self.value(p + d) - self.value(p - d);
        Vec3A::new(at(Vec3A::X * eps), at(Vec3A::Y * eps), at(Vec3A::Z * eps)) / (2.0 * eps)
    }

    /// The point of the surface next to `p`, when there is one within a
    /// cell or so. `eps` is the step the slope is taken with: smaller than
    /// the feature `p` is on.
    fn onto(&self, mut p: Vec3A, eps: f32) -> Option<Vec3A> {
        for _ in 0..12 {
            let d = self.value(p);
            if d.abs() <= self.tolerance {
                let inside = p.cmpge(self.bounds.min.into()) & p.cmple(self.bounds.max.into());
                return inside.all().then_some(p);
            }
            let slope = self.slope(p, eps.max(self.finest));
            let steepness = slope.length();
            if !(steepness > 1e-6 && steepness.is_finite()) {
                return None;
            }
            // Never much farther than the distance says the surface is.
            p -= slope / steepness * (d / steepness.max(0.5));
        }
        None
    }

    /// Goes along the surface from `p` as far as it rises `towards`.
    fn climb(&self, mut p: Vec3A, towards: Vec3A) -> Vec3A {
        let mut step = self.cell;
        for _ in 0..400 {
            if step < self.tolerance {
                break;
            }
            let eps = (step * 0.05).max(self.finest);
            let normal = self.slope(p, eps).normalize_or_zero();
            let along = towards - normal * normal.dot(towards);
            // Along the surface and straight out: the second one finds a
            // tip, where the first has no direction to follow.
            let tries = [
                along.try_normalize().map(|along| p + along * step),
                Some(p + towards * step),
            ];
            let higher = tries
                .into_iter()
                .flatten()
                .filter_map(|q| self.onto(q, eps))
                .filter(|q| q.dot(towards) > p.dot(towards) + 0.25 * self.tolerance)
                .max_by(|a, b| a.dot(towards).total_cmp(&b.dot(towards)));
            match higher {
                Some(q) => {
                    p = q;
                    step = (step * 1.5).min(self.cell);
                }
                None => step *= 0.5,
            }
        }
        p
    }
}
