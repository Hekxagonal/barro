//! Mesh extraction: turns a compiled SDF into a triangle mesh.
//!
//! Phase 0 samples the field on one uniform grid and runs Surface Nets over it.
//! The mesh only appears at the end of the pipeline; nothing upstream knows
//! about triangles.

pub mod export;

use std::collections::HashMap;

use barro_sdf::{PartId, Program, Vec3, Vec3A};
use fast_surface_nets::ndshape::{RuntimeShape, Shape};
use fast_surface_nets::{surface_nets, SurfaceNetsBuffer};
use rayon::prelude::*;

/// Indexed triangle mesh. Triangles are counter-clockwise seen from outside.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    /// Unit normals, taken from the gradient of the field (smooth shading).
    pub normals: Vec<[f32; 3]>,
    /// Closest named part at each vertex.
    pub parts: Vec<PartId>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct MeshOptions {
    /// Grid cells along the longest side of the model's bounding box.
    pub resolution: u32,
}

impl Default for MeshOptions {
    fn default() -> Self {
        Self { resolution: 96 }
    }
}

/// Hard cap of samples per axis, so a bad option cannot ask for gigabytes.
const MAX_SAMPLES_PER_AXIS: u32 = 1024;

/// Extracts the zero level set of `program` with Surface Nets.
pub fn extract(program: &Program, options: MeshOptions) -> Mesh {
    extract_shifted(program, options, Vec3::ZERO)
}

/// Like [`extract`], with the sampling grid moved by `shift` of a cell
/// (0 to 1) along each axis.
///
/// Surface Nets leaves an edge shared by four faces where two sheets of the
/// surface pinch inside one cell. Where that happens depends on how the grid
/// falls on the model, so sampling again a fraction of a cell away removes it.
pub fn extract_shifted(program: &Program, options: MeshOptions, shift: Vec3) -> Mesh {
    let bounds = program.bounds();
    let longest = bounds.size().max_element();
    if program.is_empty() || !longest.is_finite() || longest <= 0.0 {
        return Mesh::default();
    }
    let resolution = options.resolution.clamp(4, MAX_SAMPLES_PER_AXIS - 8);
    let cell = longest / resolution as f32;

    // Two cells of margin on every side: Surface Nets needs the surface to
    // stay strictly inside the sampled volume to close the mesh.
    let margin = 2.0 * cell;
    let origin = bounds.min - (Vec3::splat(margin) + shift.clamp(Vec3::ZERO, Vec3::ONE) * cell);
    let extent = bounds.size() + Vec3::splat(2.0 * margin + cell);
    let dims = (extent / cell).ceil().as_uvec3() + 1;
    let dims = dims.min(glam::UVec3::splat(MAX_SAMPLES_PER_AXIS));
    let (nx, ny, nz) = (dims.x as usize, dims.y as usize, dims.z as usize);

    // Sample the field, one Z slab per task.
    // Surface Nets only reads the values of the cells the surface crosses.
    let band = 3.0 * cell;
    let origin_a = Vec3A::from(origin);
    let mut field = vec![0.0f32; nx * ny * nz];
    field
        .par_chunks_mut(nx * ny)
        .enumerate()
        .for_each(|(z, slab)| {
            for y in 0..ny {
                for x in 0..nx {
                    let p = origin_a + Vec3A::new(x as f32, y as f32, z as f32) * cell;
                    slab[x + nx * y] = program.eval_near(p, band);
                }
            }
        });

    separate_touching_sheets(&mut field, [nx, ny, nz], cell);

    let shape = RuntimeShape::<u32, 3>::new([dims.x, dims.y, dims.z]);
    debug_assert_eq!(shape.usize(), field.len());
    let mut buffer = SurfaceNetsBuffer::default();
    surface_nets(
        &field,
        &shape,
        [0; 3],
        [dims.x - 1, dims.y - 1, dims.z - 1],
        &mut buffer,
    );

    let positions: Vec<[f32; 3]> = buffer
        .positions
        .iter()
        .map(|p| (origin_a + Vec3A::from(*p) * cell).to_array())
        .collect();

    // Normals and parts come from the field itself, not from the grid, so
    // shading stays smooth at any resolution.
    let (normals, parts): (Vec<[f32; 3]>, Vec<PartId>) = positions
        .par_iter()
        .map(|p| {
            let p = Vec3A::from(*p);
            (
                program.normal(p, cell * 0.5).to_array(),
                program.sample(p).part,
            )
        })
        .unzip();

    Mesh {
        positions,
        normals,
        parts,
        indices: buffer.indices,
    }
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Volume enclosed by the mesh. Positive when the triangles face outwards.
    pub fn signed_volume(&self) -> f64 {
        self.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| {
                    let p = self.positions[i as usize];
                    [p[0] as f64, p[1] as f64, p[2] as f64]
                });
                (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 6.0
            })
            .sum()
    }

    /// True when the mesh is a closed, consistently oriented 2-manifold: every
    /// edge is used by exactly two triangles, once in each direction.
    pub fn is_watertight(&self) -> bool {
        !self.is_empty() && self.edge_defects() == (0, 0)
    }

    /// Edges that keep the mesh from being a clean closed surface, as
    /// (open, pinched). An open edge has a face on one side only, or faces
    /// that disagree on which side is out: the mesh has a hole. A pinched
    /// edge is shared by four or more faces that do agree: the surface is
    /// closed but touches itself along that edge.
    pub fn edge_defects(&self) -> (usize, usize) {
        let mut edges: HashMap<(u32, u32), (u32, i32)> = HashMap::new();
        let mut open = 0;
        for t in self.indices.as_chunks::<3>().0 {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                if a == b {
                    open += 1;
                    continue;
                }
                let entry = edges.entry((a.min(b), a.max(b))).or_default();
                entry.0 += 1;
                entry.1 += if a < b { 1 } else { -1 };
            }
        }
        let mut pinched = 0;
        for (uses, balance) in edges.values() {
            if *balance != 0 || uses % 2 == 1 {
                open += 1;
            } else if *uses > 2 {
                pinched += 1;
            }
        }
        (open, pinched)
    }
}

/// Makes sure no face of the grid has its four corners alternating between
/// inside and outside.
///
/// On such a face two sheets of the surface cross the same pair of cells, and
/// Surface Nets joins them along one edge shared by four faces: a closed mesh
/// that touches itself, which slicers have to repair. Moving the weaker of the
/// two inside corners just outside pulls the sheets apart. The surface moves
/// by less than a cell, only there.
///
/// Corners only ever go from inside to outside, so this ends.
fn separate_touching_sheets(field: &mut [f32], [nx, ny, nz]: [usize; 3], cell: f32) {
    let outside = cell * 1e-4;
    let (dx, dy, dz) = (1, nx, nx * ny);
    // Steps to the two other corners of a face, for each of its orientations.
    let faces = [(dx, dy), (dy, dz), (dz, dx)];
    loop {
        let mut changed = false;
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let i = x + nx * y + nx * ny * z;
                    let has = [x + 1 < nx, y + 1 < ny, z + 1 < nz];
                    for (f, (u, v)) in faces.iter().enumerate() {
                        if !(has[f] && has[(f + 1) % 3]) {
                            continue;
                        }
                        // a and c are opposite corners, b and d the others.
                        let (a, b, c, d) = (i, i + u, i + u + v, i + v);
                        let inside = |k: usize| field[k] < 0.0;
                        let weaker = if inside(a) && inside(c) && !inside(b) && !inside(d) {
                            if field[a] > field[c] {
                                a
                            } else {
                                c
                            }
                        } else if inside(b) && inside(d) && !inside(a) && !inside(c) {
                            if field[b] > field[d] {
                                b
                            } else {
                                d
                            }
                        } else {
                            continue;
                        };
                        field[weaker] = outside;
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            return;
        }
    }
}
