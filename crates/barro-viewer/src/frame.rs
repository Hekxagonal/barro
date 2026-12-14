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

use barro_mesh::Mesh;

pub const MAGIC: &[u8; 4] = b"BARR";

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
