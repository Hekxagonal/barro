//! Mesh extraction: turns a compiled SDF into a triangle mesh.
//!
//! The field is sampled on one uniform grid, skipping the blocks the surface
//! does not reach, and Surface Nets runs over it. With `sharp`, every vertex
//! is then placed as Dual Contouring does, so creases and cut edges stay
//! crisp. [`decimate`] thins the result where the surface is flat. The mesh
//! only appears at the end of the pipeline; nothing upstream knows about
//! triangles.

mod decimate;
pub mod export;
pub mod import;
pub mod library;

pub use decimate::decimate;

use std::collections::HashMap;

use barro_sdf::{sample_grid, PartId, Program, Vec3, Vec3A};
use fast_surface_nets::ndshape::{RuntimeShape, Shape};
use fast_surface_nets::{surface_nets, SurfaceNetsBuffer};
use glam::Mat3A;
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
    /// Places each vertex where the planes of the surface around it meet
    /// (Dual Contouring) instead of at the average of the crossings (Surface
    /// Nets). Keeps creases, ridges and cut edges sharp, for about twice the
    /// time.
    pub sharp: bool,
}

impl MeshOptions {
    /// Smooth vertices at `resolution` cells along the longest side.
    pub fn new(resolution: u32) -> Self {
        Self {
            resolution,
            sharp: false,
        }
    }
}

impl Default for MeshOptions {
    fn default() -> Self {
        Self::new(96)
    }
}

/// Hard cap of samples per axis, so a bad option cannot ask for gigabytes.
const MAX_SAMPLES_PER_AXIS: u32 = 1024;

/// Most grid cells along the longest side of a model: a higher resolution is
/// brought down to it.
pub const MAX_RESOLUTION: u32 = MAX_SAMPLES_PER_AXIS - 8;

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
    let resolution = options.resolution.clamp(4, MAX_RESOLUTION);
    let cell = longest / resolution as f32;

    // Two cells of margin on every side: Surface Nets needs the surface to
    // stay strictly inside the sampled volume to close the mesh.
    let margin = 2.0 * cell;
    let origin = bounds.min - (Vec3::splat(margin) + shift.clamp(Vec3::ZERO, Vec3::ONE) * cell);
    let extent = bounds.size() + Vec3::splat(2.0 * margin + cell);
    let dims = (extent / cell).ceil().as_uvec3() + 1;
    let dims = dims.min(glam::UVec3::splat(MAX_SAMPLES_PER_AXIS));
    let (nx, ny, nz) = (dims.x as usize, dims.y as usize, dims.z as usize);

    // Surface Nets only reads the values of the cells the surface crosses.
    let band = 3.0 * cell;
    let origin_a = Vec3A::from(origin);
    let mut field = sample_grid(program, origin_a, cell, [nx, ny, nz], band);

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

    let positions: Vec<[f32; 3]> = if options.sharp {
        let hermite = Hermite {
            program,
            field: &field,
            nx,
            ny,
            origin: origin_a,
            cell,
        };
        buffer
            .surface_points
            .par_iter()
            .zip(&buffer.positions)
            .map(|(corner, smooth)| {
                let smooth = origin_a + Vec3A::from(*smooth) * cell;
                hermite.vertex(*corner, smooth).to_array()
            })
            .collect()
    } else {
        buffer
            .positions
            .iter()
            .map(|p| (origin_a + Vec3A::from(*p) * cell).to_array())
            .collect()
    };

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

/// The sampled field, to place a vertex from the crossings of its cell.
struct Hermite<'a> {
    program: &'a Program,
    field: &'a [f32],
    nx: usize,
    ny: usize,
    origin: Vec3A,
    cell: f32,
}

impl Hermite<'_> {
    /// The vertex of the cell whose lowest corner is `corner`: the point
    /// closest to the tangent planes of the surface where it crosses the
    /// edges of the cell. `smooth` is where Surface Nets put it.
    fn vertex(&self, corner: [u32; 3], smooth: Vec3A) -> Vec3A {
        const EDGES: [(usize, usize); 12] = [
            (0, 1),
            (2, 3),
            (4, 5),
            (6, 7),
            (0, 2),
            (1, 3),
            (4, 6),
            (5, 7),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ];
        let [x, y, z] = corner.map(|c| c as usize);
        let corners: [(Vec3A, f32); 8] = std::array::from_fn(|i| {
            let (dx, dy, dz) = (i & 1, i >> 1 & 1, i >> 2);
            let value = self.field[x + dx + self.nx * (y + dy + self.ny * (z + dz))];
            let at = Vec3A::new((x + dx) as f32, (y + dy) as f32, (z + dz) as f32);
            (self.origin + at * self.cell, value)
        });

        let mut hits = [(Vec3A::ZERO, Vec3A::ZERO); 12];
        let mut count = 0;
        for (a, b) in EDGES {
            let ((mut lo, mut f_lo), (mut hi, mut f_hi)) = (corners[a], corners[b]);
            if (f_lo < 0.0) == (f_hi < 0.0) {
                continue;
            }
            // Where the surface crosses the edge: the straight guess, then
            // two looks at the field itself.
            let mut p = lo + (hi - lo) * (f_lo / (f_lo - f_hi));
            for _ in 0..2 {
                let f = self.program.eval(p);
                if (f < 0.0) == (f_lo < 0.0) {
                    (lo, f_lo) = (p, f);
                } else {
                    (hi, f_hi) = (p, f);
                }
                if f_lo == f_hi {
                    break;
                }
                p = lo + (hi - lo) * (f_lo / (f_lo - f_hi));
            }
            hits[count] = (p, self.program.normal(p, self.cell * 0.05));
            count += 1;
        }
        if count == 0 {
            return smooth;
        }
        let hits = &hits[..count];
        let mass = hits.iter().map(|(p, _)| *p).sum::<Vec3A>() / count as f32;

        // Least squares: the point closest to every plane, pulled a little
        // towards the middle of the crossings so it stays put where the planes
        // do not pin it down (a flat area, or along a straight edge).
        const PULL: f32 = 0.1;
        let mut a = Mat3A::from_diagonal(glam::Vec3::splat(PULL));
        let mut b = Vec3A::ZERO;
        for (p, n) in hits {
            a += Mat3A::from_cols(*n * n.x, *n * n.y, *n * n.z);
            b += *n * n.dot(*p - mass);
        }
        let mut vertex = mass + a.inverse() * b;
        if !vertex.is_finite() {
            return smooth;
        }
        // Each vertex stays in its own cell, so faces cannot cross.
        let (low, high) = (corners[0].0, corners[7].0);
        vertex = vertex.clamp(low, high);
        // Tangent planes meet a little outside a round surface (and inside a
        // hollow one): one step back onto it. On an edge the point is already
        // on the surface and stays.
        let d = self.program.eval(vertex);
        if d.abs() < self.cell {
            vertex -= self.program.normal(vertex, self.cell * 0.05) * d;
        }
        vertex.clamp(low, high)
    }
}

impl Mesh {
    /// Moves every vertex onto the surface of `program` and takes the normal
    /// and the part from the field there. For a mesh whose vertices were
    /// moved, such as one that went through [`decimate`]. No vertex moves by
    /// more than `reach`.
    pub fn refit(&mut self, program: &Program, reach: f32) {
        let eps = reach * 0.25;
        let fitted: Vec<([f32; 3], [f32; 3], PartId)> = self
            .positions
            .par_iter()
            .map(|p| {
                let mut p = Vec3A::from(*p);
                let d = program.eval(p);
                if d.abs() < reach {
                    p -= program.normal(p, eps) * d;
                }
                (
                    p.to_array(),
                    program.normal(p, eps).to_array(),
                    program.sample(p).part,
                )
            })
            .collect();
        for (i, (position, normal, part)) in fitted.into_iter().enumerate() {
            self.positions[i] = position;
            self.normals[i] = normal;
            self.parts[i] = part;
        }
    }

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

    /// Solid pieces of the mesh: surfaces that share no vertex with each
    /// other and enclose a volume. A cavity inside a solid is not one.
    pub fn solids(&self) -> usize {
        let mut parent: Vec<u32> = (0..self.positions.len() as u32).collect();
        fn find(parent: &mut [u32], mut i: u32) -> u32 {
            while parent[i as usize] != i {
                parent[i as usize] = parent[parent[i as usize] as usize];
                i = parent[i as usize];
            }
            i
        }
        for t in self.indices.as_chunks::<3>().0 {
            let a = find(&mut parent, t[0]);
            for &v in &t[1..] {
                let b = find(&mut parent, v);
                parent[b as usize] = a;
            }
        }
        let mut volumes: std::collections::HashMap<u32, f64> = std::collections::HashMap::new();
        for t in self.indices.as_chunks::<3>().0 {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| {
                let p = self.positions[i as usize];
                [p[0] as f64, p[1] as f64, p[2] as f64]
            });
            *volumes.entry(find(&mut parent, t[0])).or_default() +=
                (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 6.0;
        }
        volumes.values().filter(|volume| **volume > 0.0).count()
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
