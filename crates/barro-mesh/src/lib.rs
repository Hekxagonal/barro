//! Mesh extraction: turns a compiled SDF into a triangle mesh.
//!
//! Phase 0 samples the field on one uniform grid and runs Surface Nets over it.
//! The mesh only appears at the end of the pipeline; nothing upstream knows
//! about triangles.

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
    let origin = bounds.min - Vec3::splat(margin);
    let extent = bounds.size() + Vec3::splat(2.0 * margin);
    let dims = (extent / cell).ceil().as_uvec3() + 1;
    let dims = dims.min(glam::UVec3::splat(MAX_SAMPLES_PER_AXIS));
    let (nx, ny, nz) = (dims.x as usize, dims.y as usize, dims.z as usize);

    // Sample the field, one Z slab per task.
    let origin_a = Vec3A::from(origin);
    let mut field = vec![0.0f32; nx * ny * nz];
    field
        .par_chunks_mut(nx * ny)
        .enumerate()
        .for_each(|(z, slab)| {
            for y in 0..ny {
                for x in 0..nx {
                    let p = origin_a + Vec3A::new(x as f32, y as f32, z as f32) * cell;
                    slab[x + nx * y] = program.eval(p);
                }
            }
        });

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
        if self.is_empty() {
            return false;
        }
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        let mut uses: HashMap<(u32, u32), u32> = HashMap::new();
        for t in self.indices.as_chunks::<3>().0 {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                if a == b {
                    return false;
                }
                let key = (a.min(b), a.max(b));
                *edges.entry(key).or_default() += if a < b { 1 } else { -1 };
                *uses.entry(key).or_default() += 1;
            }
        }
        uses.values().all(|&n| n == 2) && edges.values().all(|&n| n == 0)
    }
}
