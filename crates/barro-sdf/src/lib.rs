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
pub use program::{Program, Sample, MAX_DEPTH};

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
    /// Two spheres and the cone tangent to both.
    Capsule {
        a: Vec3,
        b: Vec3,
        ra: f32,
        rb: f32,
        part: PartId,
    },
    /// A chain of capsules through `points` (position and radius). At least two.
    Sweep {
        points: Vec<(Vec3, f32)>,
        part: PartId,
    },
    /// Smooth union. `k` is the fillet radius in model units; `k == 0` is a hard union.
    Blend { a: Box<Node>, b: Box<Node>, k: f32 },
    /// Smooth subtraction: `a` without `b`.
    Carve { a: Box<Node>, b: Box<Node>, k: f32 },
    /// What is left of `a` above the horizontal plane at height `y`.
    FlatBase { a: Box<Node>, y: f32 },
    /// A shell of `a`: what is deeper than `wall` under the surface is removed.
    Hollow { a: Box<Node>, wall: f32 },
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

    pub fn capsule(a: Vec3, b: Vec3, ra: f32, rb: f32, part: PartId) -> Self {
        Node::Capsule { a, b, ra, rb, part }
    }

    pub fn sweep(points: Vec<(Vec3, f32)>, part: PartId) -> Self {
        debug_assert!(points.len() >= 2);
        Node::Sweep { points, part }
    }

    pub fn blend(a: Node, b: Node, k: f32) -> Self {
        Node::Blend {
            a: Box::new(a),
            b: Box::new(b),
            k,
        }
    }

    pub fn carve(a: Node, b: Node, k: f32) -> Self {
        Node::Carve {
            a: Box::new(a),
            b: Box::new(b),
            k,
        }
    }

    pub fn flat_base(a: Node, y: f32) -> Self {
        Node::FlatBase { a: Box::new(a), y }
    }

    pub fn hollow(a: Node, wall: f32) -> Self {
        Node::Hollow {
            a: Box::new(a),
            wall: wall.max(0.0),
        }
    }

    /// Box that contains the whole surface of this node.
    pub fn bounds(&self) -> Aabb {
        let ball = |c: Vec3, r: f32| Aabb::from_center_half(c, Vec3::splat(r));
        match self {
            Node::Sphere { center, radius, .. } => ball(*center, *radius),
            Node::Ellipsoid { center, radii, .. } => Aabb::from_center_half(*center, *radii),
            Node::Capsule { a, b, ra, rb, .. } => ball(*a, *ra).union(&ball(*b, *rb)),
            Node::Sweep { points, .. } => points
                .iter()
                .map(|(p, r)| ball(*p, *r))
                .reduce(|a, b| a.union(&b))
                .unwrap_or(Aabb::new(Vec3::ZERO, Vec3::ZERO)),
            // The fillet of a smooth union bulges at most k/4 beyond the hard union.
            Node::Blend { a, b, k } => a.bounds().union(&b.bounds()).expanded(k * 0.25),
            Node::Carve { a, .. } | Node::Hollow { a, .. } => a.bounds(),
            Node::FlatBase { a, y } => {
                let mut bounds = a.bounds();
                bounds.min.y = bounds.min.y.max(*y).min(bounds.max.y);
                bounds
            }
        }
    }

    /// The same shape reflected across the plane `x = 0`.
    pub fn mirrored_x(&self) -> Node {
        let flip = |p: &Vec3| Vec3::new(-p.x, p.y, p.z);
        match self {
            Node::Sphere {
                center,
                radius,
                part,
            } => Node::sphere(flip(center), *radius, *part),
            Node::Ellipsoid {
                center,
                radii,
                part,
            } => Node::ellipsoid(flip(center), *radii, *part),
            Node::Capsule { a, b, ra, rb, part } => {
                Node::capsule(flip(a), flip(b), *ra, *rb, *part)
            }
            Node::Sweep { points, part } => {
                Node::sweep(points.iter().map(|(p, r)| (flip(p), *r)).collect(), *part)
            }
            Node::Blend { a, b, k } => Node::blend(a.mirrored_x(), b.mirrored_x(), *k),
            Node::Carve { a, b, k } => Node::carve(a.mirrored_x(), b.mirrored_x(), *k),
            Node::FlatBase { a, y } => Node::flat_base(a.mirrored_x(), *y),
            Node::Hollow { a, wall } => Node::hollow(a.mirrored_x(), *wall),
        }
    }

    /// Stack slots needed to evaluate this node. Must not exceed [`MAX_DEPTH`].
    pub fn depth(&self) -> usize {
        match self {
            Node::Blend { a, b, .. } => {
                // The union is commutative, so the deeper side goes first.
                let (da, db) = (a.depth(), b.depth());
                if da == db {
                    da + 1
                } else {
                    da.max(db)
                }
            }
            Node::Carve { a, b, .. } => a.depth().max(b.depth() + 1),
            Node::FlatBase { a, .. } | Node::Hollow { a, .. } => a.depth(),
            _ => 1,
        }
    }
}
