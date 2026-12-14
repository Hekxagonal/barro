//! Colour of each named part in the viewport.

use barro_mesh::Mesh;
use barro_sdf::{Program, Vec3A};

/// Twelve muted colours that stay apart from each other on a lit surface.
const PALETTE: [[u8; 3]; 12] = [
    [0xd9, 0x8a, 0x5f],
    [0x5f, 0x9e, 0xd9],
    [0x8f, 0xbf, 0x6a],
    [0xc9, 0x7f, 0xc4],
    [0xe0, 0xbd, 0x55],
    [0x58, 0xbd, 0xb0],
    [0xd9, 0x6f, 0x7d],
    [0x8d, 0x8f, 0xe0],
    [0xb8, 0xa0, 0x7a],
    [0x6f, 0xc4, 0x8c],
    [0xe3, 0x9b, 0xa8],
    [0x9a, 0xb3, 0xc9],
];

pub fn rgb(part: u16) -> [u8; 3] {
    PALETTE[part as usize % PALETTE.len()]
}

pub fn hex(part: u16) -> String {
    let [r, g, b] = rgb(part);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// RGBA of every vertex of `mesh`. Where two parts are blended, their colours
/// are blended the same way, so the seam is as smooth as the surface.
pub fn vertex_colors(program: &Program, mesh: &Mesh) -> Vec<u8> {
    let last = mesh.parts.iter().copied().max().unwrap_or(0);
    let table: Vec<Vec3A> = (0..=last)
        .map(|part| Vec3A::from(rgb(part).map(|c| c as f32)))
        .collect();
    let mut colors = Vec::with_capacity(mesh.positions.len() * 4);
    for position in &mesh.positions {
        let color = program.mix(Vec3A::from(*position), &table);
        colors.extend(color.to_array().map(|c| (c + 0.5).clamp(0.0, 255.0) as u8));
        colors.push(255);
    }
    colors
}
