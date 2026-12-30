//! Colour of each named part in the viewport.

use barro_mesh::Mesh;
use barro_sdf::{Program, Vec3A};

pub fn rgb(part: u16) -> [u8; 3] {
    barro_render::part_color(part)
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

/// RGBA of every vertex of `mesh` in clay, when the model is built on a mesh
/// that was read: the clay, and the grey of that mesh. Empty otherwise.
pub fn clay_colors(program: &Program, mesh: &Mesh) -> Vec<u8> {
    if !program.has_field() {
        return Vec::new();
    }
    // The clay of the renders, which is in linear light, as sRGB.
    let clay = Vec3A::new(221.0, 200.0, 186.0);
    let mut table = vec![clay; barro_sdf::REFERENCE as usize + 1];
    table[barro_sdf::REFERENCE as usize] = Vec3A::from(rgb(barro_sdf::REFERENCE).map(f32::from));
    let mut colors = Vec::with_capacity(mesh.positions.len() * 4);
    for position in &mesh.positions {
        let color = program.mix(Vec3A::from(*position), &table);
        colors.extend(color.to_array().map(|c| (c + 0.5).clamp(0.0, 255.0) as u8));
        colors.push(255);
    }
    colors
}

/// RGBA of every vertex of `mesh` in the curvature view.
pub fn curvature_colors(program: &Program, mesh: &Mesh) -> Vec<u8> {
    let mut colors = Vec::with_capacity(mesh.positions.len() * 4);
    for position in &mesh.positions {
        colors.extend(barro_render::curvature_color(
            program,
            Vec3A::from(*position),
        ));
        colors.push(255);
    }
    colors
}
