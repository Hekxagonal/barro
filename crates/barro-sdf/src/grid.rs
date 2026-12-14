//! Sampling a field on a grid without visiting every point.

use glam::Vec3A;
use rayon::prelude::*;

use crate::Program;

/// Side of the blocks the grid is first split into.
const BLOCK: usize = 16;

/// Samples `program` at the `dims[0] * dims[1] * dims[2]` points of a grid
/// that starts at `origin` and has `cell` between points. The sample of
/// `(x, y, z)` is at `x + dims[0] * (y + dims[1] * z)`.
///
/// Only the samples near the surface are evaluated. The grid is split into
/// blocks, as an octree: one sample at the centre of a block says how far the
/// surface is, and a block the surface cannot reach is filled without looking
/// inside. Wherever the distance is below `band` in absolute value the sample
/// is exact; farther away it has the right sign and is not larger, in absolute
/// value, than the true distance.
pub fn sample_grid(
    program: &Program,
    origin: Vec3A,
    cell: f32,
    dims: [usize; 3],
    band: f32,
) -> Vec<f32> {
    let [nx, ny, nz] = dims;
    let mut field = vec![0.0f32; nx * ny * nz];
    if field.is_empty() {
        return field;
    }
    let grid = Grid {
        program,
        origin,
        cell,
        nx,
        ny,
        band,
        // A sample is only a bound of the distance when the field never
        // changes faster than the distance itself.
        trust: program.step_scale(),
        moved: 2.0 * program.moved(),
    };
    field
        .par_chunks_mut(nx * ny * BLOCK)
        .enumerate()
        .for_each(|(slab, samples)| {
            let z0 = slab * BLOCK;
            let depth = samples.len() / (nx * ny);
            for y0 in (0..ny).step_by(BLOCK) {
                for x0 in (0..nx).step_by(BLOCK) {
                    let size = [BLOCK.min(nx - x0), BLOCK.min(ny - y0), depth];
                    grid.block(samples, z0, [x0, y0, z0], size);
                }
            }
        });
    field
}

struct Grid<'a> {
    program: &'a Program,
    origin: Vec3A,
    cell: f32,
    nx: usize,
    ny: usize,
    band: f32,
    trust: f32,
    moved: f32,
}

impl Grid<'_> {
    /// Fills the block of `size` samples that starts at `lo`. `samples` is the
    /// slab of the field that starts at the layer `z0`.
    fn block(&self, samples: &mut [f32], z0: usize, lo: [usize; 3], size: [usize; 3]) {
        if size.contains(&0) {
            return;
        }
        let at = |x: usize, y: usize, z: usize| x + self.nx * (y + self.ny * (z - z0));
        let point = |x: f32, y: f32, z: f32| self.origin + Vec3A::new(x, y, z) * self.cell;
        let longest = size[0].max(size[1]).max(size[2]);
        if longest <= 2 {
            for z in lo[2]..lo[2] + size[2] {
                for y in lo[1]..lo[1] + size[1] {
                    for x in lo[0]..lo[0] + size[0] {
                        samples[at(x, y, z)] = self
                            .program
                            .eval_near(point(x as f32, y as f32, z as f32), self.band);
                    }
                }
            }
            return;
        }

        // One sample at the centre: can the surface come this close?
        let half = Vec3A::new(
            (size[0] - 1) as f32,
            (size[1] - 1) as f32,
            (size[2] - 1) as f32,
        ) * 0.5;
        let reach = half.length() * self.cell;
        let centre = point(
            lo[0] as f32 + half.x,
            lo[1] as f32 + half.y,
            lo[2] as f32 + half.z,
        );
        let d = self.program.eval_near(centre, self.band + 2.0 * reach);
        // Brushes and relief move the surface by up to `moved` from where
        // the field away from them says it is.
        let sure = (d.abs() - self.moved) * self.trust - reach;
        if sure > self.band {
            let value = sure.copysign(d);
            for z in lo[2]..lo[2] + size[2] {
                for y in lo[1]..lo[1] + size[1] {
                    let row = at(lo[0], y, z);
                    samples[row..row + size[0]].fill(value);
                }
            }
            return;
        }

        let split = |lo: usize, size: usize| {
            let first = size.div_ceil(2);
            [(lo, first), (lo + first, size - first)]
        };
        for (z, sz) in split(lo[2], size[2]) {
            for (y, sy) in split(lo[1], size[1]) {
                for (x, sx) in split(lo[0], size[0]) {
                    self.block(samples, z0, [x, y, z], [sx, sy, sz]);
                }
            }
        }
    }
}
