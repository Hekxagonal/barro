//! Mesh extraction: turns a compiled SDF into a triangle mesh.
//!
//! The field is sampled on one uniform grid, skipping the blocks the surface
//! does not reach, and Surface Nets runs over it. A grid too large to hold
//! whole is kept as the small blocks the surface passes near, so that what
//! a mesh costs follows the surface of the model and not the box around it:
//! a long thin part can be as fine as a compact one. With `sharp`, every vertex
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

/// Most grid cells along the longest side of a model for [`extract`]: a
/// higher resolution is brought down to it.
pub const MAX_RESOLUTION: u32 = MAX_SAMPLES_PER_AXIS - 8;

/// Most grid cells along the longest side of a model for [`try_extract`],
/// which also refuses a grid whose surface does not fit: a thin part can
/// have this many, a compact one about [`MAX_RESOLUTION`].
pub const MAX_CELLS: u32 = 16_384;

/// A grid with more samples than this is not held whole: only its blocks
/// near the surface are.
const WHOLE_SAMPLES: usize = 160_000_000;

/// Most blocks near the surface [`try_extract`] keeps, 2 KB of samples each.
const MOST_BLOCKS: usize = 250_000;

/// Most blocks in the box of the model, near the surface or not.
const MOST_BLOCKS_IN_BOX: usize = 32_000_000;

/// The grid asked for is too fine for the model: its surface passes
/// through more of the grid than is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooFine {
    /// About the most cells along the longest side that do fit.
    pub cells: u32,
}

/// Extracts the zero level set of `program` with Surface Nets.
pub fn extract(program: &Program, options: MeshOptions) -> Mesh {
    extract_shifted(program, options, Vec3::ZERO)
}

/// Like [`extract_shifted`], with up to [`MAX_CELLS`] cells along the
/// longest side, and a refusal instead of a mesh that would not fit in
/// memory.
pub fn try_extract_shifted(
    program: &Program,
    options: MeshOptions,
    shift: Vec3,
) -> Result<Mesh, TooFine> {
    let resolution = options.resolution.clamp(4, MAX_CELLS);
    extract_at(program, resolution, options.sharp, shift, Kept::Bounded)
}

/// Like [`extract`], with the sampling grid moved by `shift` of a cell
/// (0 to 1) along each axis.
///
/// Surface Nets leaves an edge shared by four faces where two sheets of the
/// surface pinch inside one cell. Where that happens depends on how the grid
/// falls on the model, so sampling again a fraction of a cell away removes it.
pub fn extract_shifted(program: &Program, options: MeshOptions, shift: Vec3) -> Mesh {
    let resolution = options.resolution.clamp(4, MAX_RESOLUTION);
    extract_at(program, resolution, options.sharp, shift, Kept::AsFits)
        .expect("a grid of this size is never refused")
}

/// [`extract_shifted`] on the grid kept as blocks, whatever its size: the
/// same mesh, with its vertices in another order. For the tests.
#[doc(hidden)]
pub fn extract_in_blocks(program: &Program, options: MeshOptions, shift: Vec3) -> Mesh {
    let resolution = options.resolution.clamp(4, MAX_RESOLUTION);
    extract_at(program, resolution, options.sharp, shift, Kept::Blocks)
        .expect("a grid of this size is never refused")
}

/// How [`extract_at`] holds the grid.
#[derive(Clone, Copy, PartialEq)]
enum Kept {
    /// Whole when it is small enough, in blocks otherwise.
    AsFits,
    /// As [`Kept::AsFits`], refusing a surface that takes too many blocks.
    Bounded,
    /// As [`Kept::Bounded`], without making the mesh: only the refusal.
    Probe,
    Blocks,
}

fn extract_at(
    program: &Program,
    resolution: u32,
    sharp: bool,
    shift: Vec3,
    kept: Kept,
) -> Result<Mesh, TooFine> {
    // A grid that was never refused is not refused now.
    let bounded = matches!(kept, Kept::Bounded | Kept::Probe) && resolution > MAX_RESOLUTION;
    let bounds = program.bounds();
    let longest = bounds.size().max_element();
    if program.is_empty() || !longest.is_finite() || longest <= 0.0 {
        return Ok(Mesh::default());
    }
    let cell = longest / resolution as f32;

    // Two cells of margin on every side: Surface Nets needs the surface to
    // stay strictly inside the sampled volume to close the mesh.
    let margin = 2.0 * cell;
    let origin = bounds.min - (Vec3::splat(margin) + shift.clamp(Vec3::ZERO, Vec3::ONE) * cell);
    let extent = bounds.size() + Vec3::splat(2.0 * margin + cell);
    let dims = (extent / cell).ceil().as_uvec3() + 1;
    let origin_a = Vec3A::from(origin);
    // Surface Nets only reads the values of the cells the surface crosses.
    let band = 3.0 * cell;
    let samples = dims.x as usize * dims.y as usize * dims.z as usize;
    if matches!(kept, Kept::Blocks | Kept::Probe)
        || samples > WHOLE_SAMPLES
        || dims.max_element() > MAX_SAMPLES_PER_AXIS
    {
        // What fits, from what this grid takes: the blocks of the box grow
        // with the cube of the cells along a side, the ones near the
        // surface with the square.
        let room = |most: usize, have: f64, power: f64| {
            let fit = resolution as f64 * (most as f64 / have).powf(power) * 0.97;
            (fit as u32).max(MAX_RESOLUTION)
        };
        let in_box = dims
            .to_array()
            .iter()
            .map(|n| (*n as usize).div_ceil(BLOCK) as f64)
            .product::<f64>();
        if bounded && in_box > MOST_BLOCKS_IN_BOX as f64 {
            // The box is too large to look at: the surface is looked at on
            // the finest grid whose box is not.
            let cells = room(MOST_BLOCKS_IN_BOX, in_box, 1.0 / 3.0);
            return Err(
                match extract_at(program, cells, sharp, shift, Kept::Probe) {
                    Err(fewer) => fewer,
                    Ok(_) => TooFine { cells },
                },
            );
        }
        let grid = Blocks::cull(program, origin_a, cell, band, dims);
        if bounded && grid.near.len() > MOST_BLOCKS {
            let cells = room(MOST_BLOCKS, grid.near.len() as f64, 0.5);
            return Err(TooFine { cells });
        }
        if kept == Kept::Probe {
            return Ok(Mesh::default());
        }
        let (positions, indices) = grid.mesh(sharp);
        return Ok(finish(program, positions, indices, cell));
    }
    let dims = dims.min(glam::UVec3::splat(MAX_SAMPLES_PER_AXIS));
    let (nx, ny, nz) = (dims.x as usize, dims.y as usize, dims.z as usize);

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

    let positions: Vec<[f32; 3]> = if sharp {
        let hermite = Hermite { program, cell };
        buffer
            .surface_points
            .par_iter()
            .zip(&buffer.positions)
            .map(|(corner, smooth)| {
                let smooth = origin_a + Vec3A::from(*smooth) * cell;
                let [x, y, z] = corner.map(|c| c as usize);
                let corners: [(Vec3A, f32); 8] = std::array::from_fn(|i| {
                    let (dx, dy, dz) = (i & 1, i >> 1 & 1, i >> 2);
                    let value = field[x + dx + nx * (y + dy + ny * (z + dz))];
                    let at = Vec3A::new((x + dx) as f32, (y + dy) as f32, (z + dz) as f32);
                    (origin_a + at * cell, value)
                });
                hermite.vertex(corners, smooth).to_array()
            })
            .collect()
    } else {
        buffer
            .positions
            .iter()
            .map(|p| (origin_a + Vec3A::from(*p) * cell).to_array())
            .collect()
    };

    Ok(finish(program, positions, buffer.indices, cell))
}

/// The mesh of these vertices and triangles, with the normal and the part of
/// each vertex.
fn finish(program: &Program, positions: Vec<[f32; 3]>, indices: Vec<u32>, cell: f32) -> Mesh {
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
        indices,
    }
}

/// Samples along the side of a block of [`Blocks`].
const BLOCK: usize = 8;
const BLOCK_SAMPLES: usize = BLOCK * BLOCK * BLOCK;
/// In the table of [`Blocks`]: a block the surface does not come near, out
/// of the model and in it, and one that is near it and not numbered yet.
const FAR_OUT: u32 = u32::MAX;
const FAR_IN: u32 = u32::MAX - 1;
const NEAR: u32 = u32::MAX - 2;

/// A grid kept as the blocks of it that the surface passes near. What it
/// takes follows the area of the surface, in cells, whatever the box: a few
/// bytes for each block of the box and 2 KB for each block that is kept.
struct Blocks<'a> {
    program: &'a Program,
    origin: Vec3A,
    cell: f32,
    band: f32,
    /// Blocks along each axis.
    dims: [usize; 3],
    /// For each block of the box, its place in `near` or what it is far on.
    table: Vec<u32>,
    /// The blocks that are kept, by their place in the box.
    near: Vec<[u32; 3]>,
    /// Their samples, `BLOCK_SAMPLES` for each.
    samples: Vec<f32>,
}

/// One cell of a block with a vertex, where the vertex is, and where
/// Surface Nets has it, in cells.
type Vertex = (u16, [f32; 3], [f32; 3]);
/// A face between four cells: the cell it is the corner of, the axis of the
/// grid edge it crosses, and whether it faces back along that axis.
type Quad = ([u32; 3], u8, bool);

impl<'a> Blocks<'a> {
    /// Finds the blocks near the surface, as an octree: one sample at the
    /// centre of a group of blocks says whether the surface can reach it.
    fn cull(
        program: &'a Program,
        origin: Vec3A,
        cell: f32,
        band: f32,
        samples: glam::UVec3,
    ) -> Self {
        let dims = samples.to_array().map(|n| (n as usize).div_ceil(BLOCK));
        let [bx, by, bz] = dims;
        let mut grid = Blocks {
            program,
            origin,
            cell,
            band,
            dims,
            table: Vec::new(),
            near: Vec::new(),
            samples: Vec::new(),
        };
        let mut table = vec![NEAR; bx * by * bz];
        const GROUP: usize = 8;
        table
            .par_chunks_mut(bx * by * GROUP)
            .enumerate()
            .for_each(|(slab, blocks)| {
                let z0 = slab * GROUP;
                let depth = blocks.len() / (bx * by);
                for y0 in (0..by).step_by(GROUP) {
                    for x0 in (0..bx).step_by(GROUP) {
                        let size = [GROUP.min(bx - x0), GROUP.min(by - y0), depth];
                        grid.group(blocks, z0, [x0, y0, z0], size);
                    }
                }
            });
        for z in 0..bz {
            for y in 0..by {
                for x in 0..bx {
                    let block = &mut table[x + bx * (y + by * z)];
                    if *block == NEAR {
                        *block = grid.near.len() as u32;
                        grid.near.push([x as u32, y as u32, z as u32]);
                    }
                }
            }
        }
        grid.table = table;
        grid
    }

    /// Marks the blocks of a group of `size` blocks from `lo` that the
    /// surface cannot reach. `blocks` is the slab of the table from `z0`.
    fn group(&self, blocks: &mut [u32], z0: usize, lo: [usize; 3], size: [usize; 3]) {
        if size.contains(&0) {
            return;
        }
        let [bx, by, _] = self.dims;
        let half = Vec3A::from(size.map(|n| (n * BLOCK - 1) as f32)) * 0.5;
        let reach = half.length() * self.cell;
        let first = Vec3A::from(lo.map(|n| (n * BLOCK) as f32));
        let centre = self.origin + (first + half) * self.cell;
        let d = self.program.eval_near(centre, self.band + 2.0 * reach);
        // As `sample_grid` judges a block of samples.
        let sure = (d.abs() - 2.0 * self.program.moved()) * self.program.step_scale() - reach;
        if sure > self.band {
            let far = if d < 0.0 { FAR_IN } else { FAR_OUT };
            for z in lo[2]..lo[2] + size[2] {
                for y in lo[1]..lo[1] + size[1] {
                    let row = lo[0] + bx * (y + by * (z - z0));
                    blocks[row..row + size[0]].fill(far);
                }
            }
            return;
        }
        if size == [1, 1, 1] {
            return;
        }
        let split = |lo: usize, size: usize| {
            let first = size.div_ceil(2);
            [(lo, first), (lo + first, size - first)]
        };
        for (z, sz) in split(lo[2], size[2]) {
            for (y, sy) in split(lo[1], size[1]) {
                for (x, sx) in split(lo[0], size[0]) {
                    self.group(blocks, z0, [x, y, z], [sx, sy, sz]);
                }
            }
        }
    }

    /// Where the sample `g` of the grid is kept, when its block is.
    fn slot(&self, g: [usize; 3]) -> Result<usize, f32> {
        let b = g.map(|n| n / BLOCK);
        if b[0] >= self.dims[0] || b[1] >= self.dims[1] || b[2] >= self.dims[2] {
            return Err(self.band);
        }
        match self.table[b[0] + self.dims[0] * (b[1] + self.dims[1] * b[2])] {
            FAR_OUT => Err(self.band),
            FAR_IN => Err(-self.band),
            block => {
                let [x, y, z] = g.map(|n| n % BLOCK);
                Ok(block as usize * BLOCK_SAMPLES + x + BLOCK * (y + BLOCK * z))
            }
        }
    }

    /// The sample `g` of the grid; far from the surface, only its side.
    fn sample(&self, g: [usize; 3]) -> f32 {
        match self.slot(g) {
            Ok(slot) => self.samples[slot],
            Err(far) => far,
        }
    }

    /// The vertices and the triangles of the surface, as Surface Nets makes
    /// them on the whole grid.
    fn mesh(mut self, sharp: bool) -> (Vec<[f32; 3]>, Vec<u32>) {
        let (program, origin, cell, band) = (self.program, self.origin, self.cell, self.band);
        let mut samples = vec![0.0f32; self.near.len() * BLOCK_SAMPLES];
        samples
            .par_chunks_mut(BLOCK_SAMPLES)
            .zip(&self.near)
            .for_each(|(block, at)| {
                // Each sample where the whole grid has it, to the last bit.
                let [x0, y0, z0] = at.map(|n| n as usize * BLOCK);
                for (i, sample) in block.iter_mut().enumerate() {
                    let (x, y, z) = (i % BLOCK, i / BLOCK % BLOCK, i / (BLOCK * BLOCK));
                    let g = Vec3A::new((x0 + x) as f32, (y0 + y) as f32, (z0 + z) as f32);
                    *sample = program.eval_near(origin + g * cell, band);
                }
            });
        self.samples = samples;
        self.separate_touching_sheets();

        let this = &self;
        let made: Vec<(Vec<Vertex>, Vec<Quad>)> = (0..self.near.len())
            .into_par_iter()
            .map(|block| this.block(block, sharp))
            .collect();
        // The vertex of each cell of each block, to join the blocks.
        const NONE: u32 = u32::MAX;
        let mut index = std::mem::take(&mut self.samples)
            .into_iter()
            .map(|_| NONE)
            .collect::<Vec<u32>>();
        let count = made.iter().map(|(v, _)| v.len()).sum();
        let (mut positions, mut smooth) = (Vec::with_capacity(count), Vec::with_capacity(count));
        for (block, (vertices, _)) in made.iter().enumerate() {
            for (cell, position, in_cells) in vertices {
                index[block * BLOCK_SAMPLES + *cell as usize] = positions.len() as u32;
                positions.push(*position);
                smooth.push(*in_cells);
            }
        }
        let vertex = |g: [u32; 3]| -> Option<u32> {
            let slot = self.slot(g.map(|n| n as usize)).ok()?;
            Some(index[slot]).filter(|v| *v != NONE)
        };
        let mut indices = Vec::with_capacity(6 * made.iter().map(|(_, q)| q.len()).sum::<usize>());
        for (p, axis, back) in made.iter().flat_map(|(_, quads)| quads) {
            // The four cells around the edge, as `fast_surface_nets` walks
            // them: back along the two other axes.
            let (b, c) = ((*axis as usize + 1) % 3, (*axis as usize + 2) % 3);
            if p[b] == 0 || p[c] == 0 {
                continue;
            }
            let step = |mut g: [u32; 3], axes: &[usize]| {
                for axis in axes {
                    g[*axis] -= 1;
                }
                g
            };
            let corners = [
                vertex(*p),
                vertex(step(*p, &[b])),
                vertex(step(*p, &[c])),
                vertex(step(*p, &[b, c])),
            ];
            let [Some(v1), Some(v2), Some(v3), Some(v4)] = corners else {
                continue;
            };
            let at = |v: u32| Vec3A::from(smooth[v as usize]);
            // Split along the shorter diagonal, as it is on the grid.
            let quad = if at(v1).distance_squared(at(v4)) < at(v2).distance_squared(at(v3)) {
                if *back {
                    [v1, v4, v2, v1, v3, v4]
                } else {
                    [v1, v2, v4, v1, v4, v3]
                }
            } else if *back {
                [v2, v3, v4, v2, v1, v3]
            } else {
                [v2, v4, v3, v2, v3, v1]
            };
            indices.extend_from_slice(&quad);
        }
        (positions, indices)
    }

    /// The vertices of the cells of one block and the faces at its edges.
    fn block(&self, block: usize, sharp: bool) -> (Vec<Vertex>, Vec<Quad>) {
        const SIDE: usize = BLOCK + 1;
        let first = self.near[block].map(|n| n as usize * BLOCK);
        let own = &self.samples[block * BLOCK_SAMPLES..][..BLOCK_SAMPLES];
        // Its samples and one layer of the blocks after it.
        let mut local = [0.0f32; SIDE * SIDE * SIDE];
        for z in 0..SIDE {
            for y in 0..SIDE {
                for x in 0..SIDE {
                    local[x + SIDE * (y + SIDE * z)] = if x < BLOCK && y < BLOCK && z < BLOCK {
                        own[x + BLOCK * (y + BLOCK * z)]
                    } else {
                        self.sample([first[0] + x, first[1] + y, first[2] + z])
                    };
                }
            }
        }
        let hermite = Hermite {
            program: self.program,
            cell: self.cell,
        };
        let (mut vertices, mut quads) = (Vec::new(), Vec::new());
        for z in 0..BLOCK {
            for y in 0..BLOCK {
                for x in 0..BLOCK {
                    let g = [first[0] + x, first[1] + y, first[2] + z];
                    let corners: [(Vec3A, f32); 8] = std::array::from_fn(|i| {
                        let (dx, dy, dz) = (i & 1, i >> 1 & 1, i >> 2);
                        let value = local[x + dx + SIDE * (y + dy + SIDE * (z + dz))];
                        let at =
                            Vec3A::new((g[0] + dx) as f32, (g[1] + dy) as f32, (g[2] + dz) as f32);
                        (self.origin + at * self.cell, value)
                    });
                    let inside = corners.iter().filter(|(_, value)| *value < 0.0).count();
                    if inside == 0 || inside == 8 {
                        continue;
                    }
                    // Surface Nets: the average of where the surface crosses
                    // the edges of the cell, in cells from its lowest corner,
                    // with the arithmetic of `fast_surface_nets` so that the
                    // vertex is the one of the whole grid.
                    let corner =
                        |i: usize| Vec3A::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32);
                    let (mut sum, mut count) = (Vec3A::ZERO, 0);
                    // The edges in its order: the sum depends on it.
                    const EDGES: [(usize, usize); 12] = [
                        (0, 1),
                        (0, 2),
                        (0, 4),
                        (1, 3),
                        (1, 5),
                        (2, 3),
                        (2, 6),
                        (3, 7),
                        (4, 5),
                        (4, 6),
                        (5, 7),
                        (6, 7),
                    ];
                    for (a, b) in EDGES {
                        let (va, vb) = (corners[a].1, corners[b].1);
                        if (va < 0.0) != (vb < 0.0) {
                            let along = va / (va - vb);
                            sum += (1.0 - along) * corner(a) + along * corner(b);
                            count += 1;
                        }
                    }
                    let lowest = Vec3A::new(g[0] as f32, g[1] as f32, g[2] as f32);
                    let in_cells = (lowest + sum / count as f32).to_array();
                    let smooth = self.origin + Vec3A::from(in_cells) * self.cell;
                    let position = if sharp {
                        hermite.vertex(corners, smooth)
                    } else {
                        smooth
                    };
                    let cell = x + BLOCK * (y + BLOCK * z);
                    vertices.push((cell as u16, position.to_array(), in_cells));
                    for (axis, bit) in [1usize, 2, 4].into_iter().enumerate() {
                        let (here, there) = (corners[0].1 < 0.0, corners[bit].1 < 0.0);
                        if here != there {
                            quads.push((g.map(|n| n as u32), axis as u8, there));
                        }
                    }
                }
            }
        }
        (vertices, quads)
    }

    /// [`separate_touching_sheets`] over the blocks that are kept. A face
    /// with a corner in a block that is not kept is far from the surface.
    fn separate_touching_sheets(&mut self) {
        let outside = self.cell * 1e-4;
        const FACES: [(usize, usize); 3] = [(0, 1), (1, 2), (2, 0)];
        // Such a face is rare: most grids have none, which is seen at once.
        let this = &*self;
        let touching = |block: usize| {
            let first = this.near[block].map(|n| n as usize * BLOCK);
            (0..BLOCK_SAMPLES).any(|i| {
                let g = [
                    first[0] + i % BLOCK,
                    first[1] + i / BLOCK % BLOCK,
                    first[2] + i / (BLOCK * BLOCK),
                ];
                let inside = |g: [usize; 3]| this.slot(g).ok().map(|k| this.samples[k] < 0.0);
                FACES.iter().any(|(u, v)| {
                    let moved = |axes: &[usize]| {
                        let mut g = g;
                        for axis in axes {
                            g[*axis] += 1;
                        }
                        inside(g)
                    };
                    match (inside(g), moved(&[*u]), moved(&[*u, *v]), moved(&[*v])) {
                        (Some(a), Some(b), Some(c), Some(d)) => a == c && b == d && a != b,
                        _ => false,
                    }
                })
            })
        };
        if !(0..self.near.len()).into_par_iter().any(touching) {
            return;
        }
        loop {
            let mut changed = false;
            for block in 0..self.near.len() {
                let first = self.near[block].map(|n| n as usize * BLOCK);
                for z in 0..BLOCK {
                    for y in 0..BLOCK {
                        for x in 0..BLOCK {
                            let g = [first[0] + x, first[1] + y, first[2] + z];
                            let Ok(a) = self.slot(g) else { continue };
                            for (u, v) in FACES {
                                let moved = |axes: &[usize]| {
                                    let mut g = g;
                                    for axis in axes {
                                        g[*axis] += 1;
                                    }
                                    self.slot(g)
                                };
                                let (Ok(b), Ok(c), Ok(d)) =
                                    (moved(&[u]), moved(&[u, v]), moved(&[v]))
                                else {
                                    continue;
                                };
                                let field = &mut self.samples;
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
            }
            if !changed {
                return;
            }
        }
    }
}

/// Places a vertex from the crossings of its cell.
struct Hermite<'a> {
    program: &'a Program,
    cell: f32,
}

impl Hermite<'_> {
    /// The vertex of the cell with these `corners` and their samples: the
    /// point closest to the tangent planes of the surface where it crosses
    /// the edges of the cell. `smooth` is where Surface Nets put it.
    fn vertex(&self, corners: [(Vec3A, f32); 8], smooth: Vec3A) -> Vec3A {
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
