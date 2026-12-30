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
//! f32 step scale  f32 moved  f32 slack  f32 min scale  f32 blocks  f32 0
//! f32 instructions[16 * instructions]     see `barro_sdf::Program::bytecode`
//! f32 records[12 * records]               cones, segments of strokes, points of fillets
//! u32 samples[512 * blocks]               of the meshes that were read: `Field::packed`
//! ```
//!
//! A mesh frame of a model built on a mesh that was read has one more block
//! at its end, `u8 clay[4 * vertices]`: the clay, and the grey of that mesh.

use barro_mesh::Mesh;
use barro_sdf::{Program, FIELD_BLOCK};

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
    let samples: Vec<u32> = code
        .fields
        .iter()
        .flat_map(|field| field.packed(FIELD_BLOCK))
        .collect();
    header[10] = (samples.len() / (FIELD_BLOCK / 2)) as f32;
    let mut out = Vec::with_capacity(64 + (code.ops.len() + code.cones.len()) * 4);
    out.extend_from_slice(SDF_MAGIC);
    out.extend_from_slice(&revision.to_le_bytes());
    out.extend_from_slice(&((code.ops.len() / 16) as u32).to_le_bytes());
    out.extend_from_slice(&((code.cones.len() / 12) as u32).to_le_bytes());
    for value in header.iter().chain(&code.ops).chain(&code.cones) {
        out.extend_from_slice(&value.to_le_bytes());
    }
    for word in &samples {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out
}

/// `colors` and `curvature` hold four bytes per vertex of `mesh`, and so
/// does `clay` when it is not empty.
pub fn encode(revision: u32, mesh: &Mesh, colors: &[u8], curvature: &[u8], clay: &[u8]) -> Vec<u8> {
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
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette;
    use barro_mesh::MeshOptions;
    use barro_sdf::{sample_grid, Field, Node, Vec3, Vec3A, REFERENCE};
    use std::sync::Arc;

    #[test]
    fn a_mesh_that_was_read_travels_as_its_samples_and_is_grey_in_clay() {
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
        assert_eq!(frame.len(), before + blocks * FIELD_BLOCK * 2);
        let number = |at: usize| f32::from_le_bytes(frame[at..at + 4].try_into().unwrap());
        assert_eq!(number(16 + 4 * 10), blocks as f32);
        // The first two samples, in the two halves of the first word.
        let word = u32::from_le_bytes(frame[before..before + 4].try_into().unwrap());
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
        let framed = encode(1, &mesh, &clay, &clay, &clay);
        assert_eq!(
            framed.len(),
            16 + mesh.positions.len() * 36 + mesh.indices.len() * 4
        );
    }
}
