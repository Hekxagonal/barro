//! Binary mesh frame sent to the page.
//!
//! Little endian, every block aligned to four bytes so the page can create
//! typed arrays over the received buffer without copying:
//!
//! ```text
//! "BARR"  u32 revision  u32 vertices  u32 indices
//! f32 positions[3 * vertices]
//! f32 normals[3 * vertices]
//! u8  colors[4 * vertices]      RGBA, by part
//! u8  curvature[4 * vertices]   RGBA, ridges red and creases blue
//! u32 indices[indices]
//! ```

//!
//! And the frame with the model itself, as the program that computes its
//! distance field, for the page to draw without a mesh:
//!
//! ```text
//! "BSDF"  u32 revision  u32 instructions  u32 records
//! f32 box min[3]  f32 box max[3]
//! f32 step scale  f32 moved  f32 slack  f32 min scale  f32 blocks  f32 grids
//! f32 instructions[16 * instructions]     see `barro_sdf::Program::bytecode`
//! f32 records[12 * records]               cones, segments of strokes, points of fillets
//! u32 grids[4 * grids]                    of the meshes that were read
//! ```
//!
//! A grid is named and not sent: the low and the high half of its id, the
//! blocks of 512 words its samples take, and a word to spare. The page asks
//! for the samples of an id it does not have, [`encode_grid`], and keeps
//! them: a mesh is the same from one revision to the next, and its samples
//! are megabytes. In the storage of the shader they follow each other in
//! the order of this list.
//!
//! A mesh frame of a model built on a mesh that was read has two more blocks
//! at its end: `u8 clay[4 * vertices]`, the clay and the grey of that mesh,
//! and `u32 own`, how many of the indices are of the model itself. The ones
//! after them are of the meshes it is built on, which a page can leave out.

use barro_mesh::Mesh;
use barro_sdf::{Field, Program, FIELD_BLOCK};

pub const MAGIC: &[u8; 4] = b"BARR";
pub const SDF_MAGIC: &[u8; 4] = b"BSDF";

/// The frame of a model as a program; with `None`, of an empty scene.
pub fn encode_sdf(revision: u32, program: Option<&Program>) -> Vec<u8> {
    let code = program.map(Program::bytecode).unwrap_or_default();
    let mut header = [0.0f32; 12];
    if let Some(program) = program {
        let bounds = program.bounds();
        header[..3].copy_from_slice(&bounds.min.to_array());
        header[3..6].copy_from_slice(&bounds.max.to_array());
        header[6] = program.step_scale();
        header[7] = program.moved();
        header[8] = code.slack;
        header[9] = code.min_scale;
    }
    let blocks = |field: &Field| field.values().len().div_ceil(FIELD_BLOCK) as u32;
    header[10] = code.fields.iter().map(|f| blocks(f)).sum::<u32>() as f32;
    header[11] = code.fields.len() as f32;
    let mut out = Vec::with_capacity(64 + (code.ops.len() + code.cones.len()) * 4);
    out.extend_from_slice(SDF_MAGIC);
    out.extend_from_slice(&revision.to_le_bytes());
    out.extend_from_slice(&((code.ops.len() / 16) as u32).to_le_bytes());
    out.extend_from_slice(&((code.cones.len() / 12) as u32).to_le_bytes());
    for value in header.iter().chain(&code.ops).chain(&code.cones) {
        out.extend_from_slice(&value.to_le_bytes());
    }
    for field in &code.fields {
        let id = field.id();
        for word in [id as u32, (id >> 32) as u32, blocks(field), 0] {
            out.extend_from_slice(&word.to_le_bytes());
        }
    }
    out
}

/// The name of a grid in the address its samples are asked for at.
pub fn grid_name(field: &Field) -> String {
    format!("{:016x}", field.id())
}

/// The samples of a grid, as the shader reads them: `Field::packed`.
pub fn encode_grid(field: &Field) -> Vec<u8> {
    let words = field.packed(FIELD_BLOCK);
    let mut out = Vec::with_capacity(words.len() * 4);
    for word in &words {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out
}

/// `colors` and `curvature` hold four bytes per vertex of `mesh`, and so
/// does `clay` when it is not empty. `own` is how many of the indices are of
/// the model itself, and is only said in a frame with `clay`.
pub fn encode(
    revision: u32,
    mesh: &Mesh,
    colors: &[u8],
    curvature: &[u8],
    clay: &[u8],
    own: u32,
) -> Vec<u8> {
    debug_assert_eq!(colors.len(), mesh.positions.len() * 4);
    debug_assert_eq!(curvature.len(), mesh.positions.len() * 4);
    let vertices = mesh.positions.len();
    let mut out = Vec::with_capacity(16 + vertices * 32 + mesh.indices.len() * 4);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&revision.to_le_bytes());
    out.extend_from_slice(&(vertices as u32).to_le_bytes());
    out.extend_from_slice(&(mesh.indices.len() as u32).to_le_bytes());
    for block in [&mesh.positions, &mesh.normals] {
        for v in block {
            for c in v {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
    }
    out.extend_from_slice(colors);
    out.extend_from_slice(curvature);
    for i in &mesh.indices {
        out.extend_from_slice(&i.to_le_bytes());
    }
    out.extend_from_slice(clay);
    if !clay.is_empty() {
        out.extend_from_slice(&own.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette;
    use barro_mesh::MeshOptions;
    use barro_sdf::{sample_grid, Node, Vec3, Vec3A, REFERENCE};
    use std::sync::Arc;

    #[test]
    fn a_mesh_that_was_read_is_named_in_the_frame_and_is_grey_in_clay() {
        let ball = Program::compile(&Node::sphere(Vec3::ZERO, 0.5, 0));
        let (cell, side) = (1.0 / 16.0, 25usize);
        let origin = Vec3A::splat(-0.5 * (side - 1) as f32 * cell);
        let values = sample_grid(&ball, origin, cell, [side; 3], f32::INFINITY);
        let field = Arc::new(Field::new(origin.into(), cell, [side as u32; 3], values));
        let program = Program::compile(&Node::blend(
            Node::grid(field.clone(), Vec3::ZERO, REFERENCE),
            Node::sphere(Vec3::new(1.2, 0.0, 0.0), 0.4, 0),
            0.0,
        ));

        let code = program.bytecode();
        let frame = encode_sdf(7, Some(&program));
        let blocks = (side * side * side).div_ceil(FIELD_BLOCK);
        let before = 64 + code.ops.len() * 4 + code.cones.len() * 4;
        // The frame names the grid and does not carry it: a second program
        // on the same mesh costs sixteen bytes more, not megabytes.
        assert_eq!(frame.len(), before + 16);
        let number = |at: usize| f32::from_le_bytes(frame[at..at + 4].try_into().unwrap());
        assert_eq!(number(16 + 4 * 10), blocks as f32);
        assert_eq!(number(16 + 4 * 11), 1.0);
        let word = |at: usize| u32::from_le_bytes(frame[at..at + 4].try_into().unwrap());
        let id = u64::from(word(before)) | u64::from(word(before + 4)) << 32;
        assert_eq!(id, field.id());
        assert_eq!(grid_name(&field), format!("{id:016x}"));
        assert_eq!(word(before + 8), blocks as u32);
        // The same mesh somewhere else is the same grid, and another mesh
        // is another.
        let moved = Program::compile(&Node::grid(field.clone(), Vec3::X, REFERENCE));
        let again = encode_sdf(8, Some(&moved));
        assert_eq!(again[again.len() - 16..], frame[before..]);
        let other = sample_grid(&ball, origin, cell * 1.5, [side; 3], f32::INFINITY);
        let other = Field::new(origin.into(), cell * 1.5, [side as u32; 3], other);
        assert_ne!(other.id(), field.id());

        // Its samples are asked for apart: the first two, in the two halves
        // of the first word.
        let samples = encode_grid(&field);
        assert_eq!(samples.len(), blocks * FIELD_BLOCK * 2);
        let word = u32::from_le_bytes(samples[..4].try_into().unwrap());
        let (least, step) = field.packing();
        for (i, sample) in field.values()[..2].iter().enumerate() {
            let read = least + ((word >> (16 * i)) & 0xffff) as f32 * step;
            assert!((read - sample).abs() <= 0.5001 * step);
        }
        // A model without one has no samples, and its frame ends as before.
        let plain = encode_sdf(7, Some(&ball));
        let code = ball.bytecode();
        assert_eq!(plain.len(), 64 + code.ops.len() * 4 + code.cones.len() * 4);

        // In clay the mesh is grey and the rest is clay; alone, the model
        // has no colours of its own.
        let mesh = barro_mesh::extract(&program, MeshOptions::new(48));
        let clay = palette::clay_colors(&program, &mesh);
        assert_eq!(clay.len(), mesh.positions.len() * 4);
        let (mut grey, mut warm) = (0, 0);
        for (position, color) in mesh.positions.iter().zip(clay.chunks(4)) {
            let on_mesh = position[0] < 0.6;
            let is_grey = color[2] > color[0];
            assert_eq!(on_mesh, is_grey, "{position:?} {color:?}");
            grey += usize::from(is_grey);
            warm += usize::from(!is_grey);
        }
        assert!(grey > 100 && warm > 100);
        let alone = barro_mesh::extract(&ball, MeshOptions::new(24));
        assert!(palette::clay_colors(&ball, &alone).is_empty());
        let own = mesh.indices.len() as u32 - 3;
        let framed = encode(1, &mesh, &clay, &clay, &clay, own);
        assert_eq!(
            framed.len(),
            16 + mesh.positions.len() * 36 + mesh.indices.len() * 4 + 4
        );
        // After the clay, how many of the indices are of the model itself;
        // a frame without clay ends as it always did.
        assert_eq!(framed[framed.len() - 4..], own.to_le_bytes());
        let colors = palette::vertex_colors(&ball, &alone);
        let plain = encode(1, &alone, &colors, &colors, &[], 0);
        assert_eq!(
            plain.len(),
            16 + alone.positions.len() * 32 + alone.indices.len() * 4
        );
    }
}
