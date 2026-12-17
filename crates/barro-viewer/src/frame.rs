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
//! f32 step scale  f32 moved  f32 slack  f32 min scale  f32 0  f32 0
//! f32 instructions[16 * instructions]     see `barro_sdf::Program::bytecode`
//! f32 records[12 * records]               cones, segments of strokes, points of fillets
//! ```

use barro_mesh::Mesh;
use barro_sdf::Program;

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
    let mut out = Vec::with_capacity(64 + (code.ops.len() + code.cones.len()) * 4);
    out.extend_from_slice(SDF_MAGIC);
    out.extend_from_slice(&revision.to_le_bytes());
    out.extend_from_slice(&((code.ops.len() / 16) as u32).to_le_bytes());
    out.extend_from_slice(&((code.cones.len() / 12) as u32).to_le_bytes());
    for value in header.iter().chain(&code.ops).chain(&code.cones) {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

/// `colors` and `curvature` hold four bytes per vertex of `mesh`.
pub fn encode(revision: u32, mesh: &Mesh, colors: &[u8], curvature: &[u8]) -> Vec<u8> {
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
    out
}
