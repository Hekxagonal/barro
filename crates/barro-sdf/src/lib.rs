//! Signed distance field core of Barro.
//!
//! A shape is a function that returns the signed distance to its surface:
//! negative inside, positive outside. Shapes are described as a [`Node`] tree
//! and compiled into a [`Program`], a flat list of stack instructions that is
//! evaluated without allocating per point.
//!
//! Axes follow the Barro convention: X right, Y up, +Z is the front of the model.

mod aabb;
mod ops;
mod program;

pub use aabb::Aabb;
pub use glam::{Vec3, Vec3A};
pub use ops::{ellipsoid, smax, smin, sphere};
pub use program::{Program, Sample};

/// Index of a named part of the scene. Every primitive carries the id of the
/// part that created it, so the surface can be coloured and inspected by part.
pub type PartId = u16;

/// A shape, as a tree. Built by `barro-lang`, consumed by [`Program::compile`].
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Sphere {
        center: Vec3,
        radius: f32,
        part: PartId,
    },
    Ellipsoid {
        center: Vec3,
        /// Half-size along X, Y and Z.
        radii: Vec3,
        part: PartId,
    },
    /// Smooth union. `k` is the fillet radius in model units; `k == 0` is a hard union.
    Blend { a: Box<Node>, b: Box<Node>, k: f32 },
}

impl Node {
    pub fn sphere(center: Vec3, radius: f32, part: PartId) -> Self {
        Node::Sphere {
            center,
            radius,
            part,
        }
    }

    pub fn ellipsoid(center: Vec3, radii: Vec3, part: PartId) -> Self {
        Node::Ellipsoid {
            center,
            radii,
            part,
        }
    }

    pub fn blend(a: Node, b: Node, k: f32) -> Self {
        Node::Blend {
            a: Box::new(a),
            b: Box::new(b),
            k,
        }
    }

    /// Box that contains the whole surface of this node.
    pub fn bounds(&self) -> Aabb {
        match self {
            Node::Sphere { center, radius, .. } => {
                Aabb::from_center_half(*center, Vec3::splat(*radius))
            }
            Node::Ellipsoid { center, radii, .. } => Aabb::from_center_half(*center, *radii),
            // The fillet of a smooth union bulges at most k/4 beyond the hard union.
            Node::Blend { a, b, k } => a.bounds().union(&b.bounds()).expanded(k * 0.25),
        }
    }
}
