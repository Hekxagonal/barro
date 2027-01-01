//! Signed distance field core of Barro.
//!
//! A shape is a function that returns the signed distance to its surface:
//! negative inside, positive outside. Shapes are described as a [`Node`] tree
//! and compiled into a [`Program`], a flat list of stack instructions that is
//! evaluated without allocating per point.
//!
//! Axes follow the Barro convention: X right, Y up, +Z is the front of the model.

mod aabb;
mod extent;
mod field;
mod fillet;
mod grid;
mod ops;
mod program;

use std::sync::Arc;

pub use aabb::Aabb;
pub use field::Field;
pub use fillet::{bond, fillet_fade};
pub use glam::{Vec3, Vec3A};
pub use grid::sample_grid;
pub use ops::{ellipsoid, join, noise, relief, rounded_box, smax, smin, sphere};
pub use program::{Bytecode, Program, Sample, FIELD_BLOCK, MAX_DEPTH, MAX_SMOOTHS, MAX_WARPS};

/// Index of a named part of the scene. Every primitive carries the id of the
/// part that created it, so the surface can be coloured and inspected by part.
pub type PartId = u16;

/// The part of a mesh made elsewhere, whatever its name in the scene: a
/// reference to build on, drawn in a colour of its own.
pub const REFERENCE: PartId = PartId::MAX;

/// How a [`Node::Warp`] moves the shape. Every warp works along an axis that
/// starts at the base of the shape and is `len` long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Warp {
    /// Turns the shape around the axis: nothing at the base, `angle` radians
    /// at the tip.
    Twist { angle: f32 },
    /// Curves the axis into an arc of `angle` radians (more than zero) towards
    /// the side; the base stays where it is.
    Bend { angle: f32 },
    /// Scales the section across the axis, from `from` at the base to `to` at
    /// the tip. Both are more than zero.
    Taper { from: f32, to: f32 },
    /// Pulls what is within `len` of the origin along the axis: by `by` at
    /// the origin, by nothing at the edge of that ball. `by` is more than
    /// zero and no more than [`GRAB_MOST`] of `len`.
    Grab { by: f32 },
}

/// The most a [`Warp::Grab`] pulls, as a share of its radius: beyond it the
/// shape would fold over itself.
pub const GRAB_MOST: f32 = 0.4;

/// How much of a [`Warp::Grab`] is left at `t` radii from its middle.
fn grab_weight(t: f32) -> f32 {
    let u = (1.0 - t * t).max(0.0);
    u * u
}

/// The steepest [`grab_weight`] gets.
const GRAB_SLOPE: f32 = 1.54;

/// Where a brush or a relief works: inside `shape` in full, fading to
/// nothing over `fade` outside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub shape: Box<Node>,
    pub fade: f32,
}

/// What a [`Node::Brush`] does to the surface near its stroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    /// Swells the surface into a soft bump (a dent with a negative amount).
    Inflate,
    /// Presses the surface down to a plane.
    Flatten,
    /// Raises a sharp ridge.
    Pinch,
    /// Cuts a sharp groove.
    Crease,
    /// Raises a band with a flat top and a soft edge (a recess with a
    /// negative amount).
    Layer,
}

/// Where the flat top of a [`Brush::Layer`] ends, as a share of the radius of
/// the brush: the edge comes down over the rest.
pub const LAYER_TOP: f32 = 0.6;

/// Corrections a [`Warp::Grab`] makes to find the point it pulled: the
/// shader makes as many.
pub const GRAB_STEPS: usize = 4;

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
    /// A box along the axes, with round edges and corners.
    Box {
        center: Vec3,
        /// Half-size along X, Y and Z, to the faces.
        half: Vec3,
        /// Radius of the edges, at most the smallest of `half`; zero is sharp.
        round: f32,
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
        /// Where a further strand begins in `points`: no capsule joins the
        /// point before to it. Empty for one chain. Strands are a hard union
        /// that shares one box, so many of them cost one test when far.
        strands: Vec<u32>,
        part: PartId,
    },
    /// Triangles with a thickness: every point nearer a triangle than the
    /// radius there, which is given at each corner and goes evenly between
    /// them. A band is rows of them. At least one.
    Shell {
        triangles: Vec<[(Vec3, f32); 3]>,
        part: PartId,
    },
    /// A surface kept as distances on a grid: a mesh made elsewhere. The
    /// field is where it was sampled; `at` moves it from there.
    Grid {
        field: Arc<Field>,
        at: Vec3,
        part: PartId,
    },
    /// Smooth union. `k` is the fillet radius in model units; `k == 0` is a
    /// hard union, and a negative one turns the fillet into the shapes, a
    /// groove between the two. `soft` says where it is; when it changes from
    /// place to place, `k` is the widest it can get either way.
    Blend {
        a: Box<Node>,
        b: Box<Node>,
        k: f32,
        soft: Soft,
    },
    /// Smooth subtraction: `a` without `b`.
    Carve { a: Box<Node>, b: Box<Node>, k: f32 },
    /// What is left of `a` above the horizontal plane at height `y`.
    FlatBase { a: Box<Node>, y: f32 },
    /// A shell of `a`: what is deeper than `wall` under the surface is removed.
    Hollow { a: Box<Node>, wall: f32 },
    /// `a` with its surface `by` further out, or further in when negative.
    /// With `paint`, all of it becomes that part.
    Offset {
        a: Box<Node>,
        by: f32,
        paint: Option<PartId>,
    },
    /// What of `a` is inside `b`.
    Keep { a: Box<Node>, b: Box<Node> },
    /// `a` deformed along an axis. `axis` and `side` are unit vectors at a
    /// right angle; `origin` is the base of the axis.
    Warp {
        a: Box<Node>,
        warp: Warp,
        origin: Vec3,
        axis: Vec3,
        side: Vec3,
        len: f32,
    },
    /// `a` reflected across the plane `x = 0`.
    MirrorX { a: Box<Node> },
    /// `a` with the surface moved within `radius` of a stroke: the line
    /// through `points` (one point for a dab; at least one). `amount` is how
    /// far the surface moves at the stroke; `normal` is the way out of the
    /// surface at the first point, for [`Brush::Flatten`].
    Brush {
        a: Box<Node>,
        brush: Brush,
        points: Vec<Vec3>,
        radius: f32,
        amount: f32,
        normal: Vec3,
        /// How far from its two ends a stroke is whole: it fades to nothing
        /// at them. Zero for a dab, and for a stroke with blunt ends.
        fade: f32,
        /// The only place where the brush works, when there is one.
        within: Option<Mask>,
    },
    /// `a` with what is within `radius` of the stroke from `from` to `to`
    /// made smoother: the field there is its average over points `step`
    /// away, which rounds an edge, fills a groove and lowers a lump.
    Smooth {
        a: Box<Node>,
        from: Vec3,
        to: Vec3,
        radius: f32,
        step: f32,
    },
    /// `a` with a fine relief: bumps about `scale` wide and `amp` high.
    Noise {
        a: Box<Node>,
        scale: f32,
        amp: f32,
        seed: u32,
        /// What the relief draws, and the direction a pattern with one
        /// follows.
        pattern: Pattern,
        along: Vec3,
        /// The only place where the relief is, when there is one.
        within: Option<Mask>,
    },
}

/// What a relief draws on a surface. Each is a function of the point in
/// space, one unit wide: see [`relief`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// Smooth bumps and dips with no order: skin, bark, stone.
    Fine,
    /// Plates with a groove between them: a shell, dry mud, a giraffe.
    Cells,
    /// Round bumps apart from each other: warts, studs, pores when sunk.
    Bumps,
    /// Ridges one after the other along a direction.
    Stripes,
    /// Plates that rise towards a direction and end in a step: scales,
    /// shingles, feathers.
    Scales,
}

/// Where a smooth union has its fillet.
#[derive(Clone, Debug, PartialEq)]
pub enum Soft {
    /// The same `k` all around.
    Everywhere,
    /// Around one place; elsewhere the union is hard.
    At(Spot),
    /// A `k` for each of these places, changing evenly between them.
    Points(Vec<(Vec3, f32)>),
}

/// One place where a smooth union is smooth: whole up to half of `r` from the point
/// `at`, fading to nothing at `r`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: Vec3,
    pub r: f32,
    /// The same on the other side of X.
    pub mirrored: bool,
}

/// The frame of a warp: `x` is the side, `y` the axis.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Local {
    pub origin: Vec3A,
    pub x: Vec3A,
    pub y: Vec3A,
    pub z: Vec3A,
}

impl Local {
    pub fn new(origin: Vec3, axis: Vec3, side: Vec3) -> Local {
        let (x, y) = (Vec3A::from(side), Vec3A::from(axis));
        Local {
            origin: origin.into(),
            x,
            y,
            z: x.cross(y),
        }
    }

    #[inline]
    pub fn to_local(self, p: Vec3A) -> Vec3A {
        let d = p - self.origin;
        Vec3A::new(d.dot(self.x), d.dot(self.y), d.dot(self.z))
    }

    #[inline]
    pub fn to_world(self, q: Vec3A) -> Vec3A {
        self.origin + self.x * q.x + self.y * q.y + self.z * q.z
    }

    /// Box of `bounds` in this frame.
    fn local_box(&self, bounds: &Aabb) -> (Vec3A, Vec3A) {
        let mut min = Vec3A::splat(f32::MAX);
        let mut max = Vec3A::splat(f32::MIN);
        for corner in bounds.corners() {
            let q = self.to_local(corner.into());
            min = min.min(q);
            max = max.max(q);
        }
        (min, max)
    }

    /// Box, in the world, of the points `points` gives in this frame.
    fn world_box(&self, points: impl Iterator<Item = Vec3A>) -> Aabb {
        let mut min = Vec3A::splat(f32::MAX);
        let mut max = Vec3A::splat(f32::MIN);
        for q in points {
            let p = self.to_world(q);
            min = min.min(p);
            max = max.max(p);
        }
        Aabb::new(min.into(), max.into())
    }
}

/// The eight corners of the box from `min` to `max`.
fn corners(min: Vec3A, max: Vec3A) -> impl Iterator<Item = Vec3A> {
    (0..8).map(move |i| {
        Vec3A::new(
            if i & 1 == 0 { min.x } else { max.x },
            if i & 2 == 0 { min.y } else { max.y },
            if i & 4 == 0 { min.z } else { max.z },
        )
    })
}

impl Warp {
    /// Where the point `c` of the shape goes, in the frame of the warp.
    pub(crate) fn forward(&self, c: Vec3A, len: f32) -> Vec3A {
        match *self {
            Warp::Twist { angle } => {
                let (sin, cos) = (angle * (c.y / len).clamp(0.0, 1.0)).sin_cos();
                Vec3A::new(c.x * cos - c.z * sin, c.y, c.x * sin + c.z * cos)
            }
            Warp::Bend { angle } => {
                if c.y <= 0.0 {
                    return c;
                }
                let radius = len / angle;
                let (sin, cos) = (c.y.min(len) / radius).sin_cos();
                let past = (c.y - len).max(0.0);
                Vec3A::new(
                    radius - (radius - c.x) * cos + past * sin,
                    (radius - c.x) * sin + past * cos,
                    c.z,
                )
            }
            Warp::Taper { from, to } => {
                let s = from + (to - from) * (c.y / len).clamp(0.0, 1.0);
                Vec3A::new(c.x * s, c.y, c.z * s)
            }
            Warp::Grab { by } => c + Vec3A::Y * (by * grab_weight(c.length() / len)),
        }
    }

    /// What is known about distances read through the warp at the point
    /// `q`, which it sends to `c` with `scale` (see [`Warp::inverse`]): how
    /// far `q` is from anything the warp moves, how much it squeezes space
    /// right there, and how fast that grows with the distance from there.
    /// With these a distance is scaled only as much as it has to be, and
    /// smoothly, so the edge of a grab leaves no line on the surface.
    #[inline]
    pub(crate) fn slack(&self, q: Vec3A, c: Vec3A, len: f32, scale: f32) -> (f32, f32, f32) {
        match *self {
            Warp::Grab { by } => {
                let t = (c.length() / len).min(1.0);
                (
                    (q.length() - len).max(0.0),
                    by / len * 4.0 * t * (1.0 - t * t),
                    8.0 * by / (len * len * scale),
                )
            }
            _ => (0.0, 1.0 - scale, 0.0),
        }
    }

    /// The point of the shape that ends up at `q`: the inverse of
    /// [`Warp::forward`]. Also returns how much the warp scales distances
    /// there.
    #[inline]
    pub(crate) fn inverse(&self, q: Vec3A, len: f32) -> (Vec3A, f32) {
        match *self {
            Warp::Twist { angle } => {
                let (sin, cos) = (-angle * (q.y / len).clamp(0.0, 1.0)).sin_cos();
                (
                    Vec3A::new(q.x * cos - q.z * sin, q.y, q.x * sin + q.z * cos),
                    1.0,
                )
            }
            Warp::Bend { angle } => {
                let radius = len / angle;
                let (dx, dy) = (radius - q.x, q.y);
                let mut phi = dy.atan2(dx);
                if phi < 0.0 {
                    // Behind the base or past the tip, whichever is closer
                    // around the circle.
                    let turn = phi + std::f32::consts::TAU;
                    if turn - angle < std::f32::consts::TAU - turn {
                        phi = turn;
                    } else {
                        return (q, 1.0);
                    }
                }
                if phi <= angle {
                    let rho = (dx * dx + dy * dy).sqrt();
                    (Vec3A::new(radius - rho, phi * radius, q.z), 1.0)
                } else {
                    let (sin, cos) = angle.sin_cos();
                    (
                        Vec3A::new(
                            radius - (dx * cos + dy * sin),
                            len + dy * cos - dx * sin,
                            q.z,
                        ),
                        1.0,
                    )
                }
            }
            Warp::Taper { from, to } => {
                let s = from + (to - from) * (q.y / len).clamp(0.0, 1.0);
                (Vec3A::new(q.x / s, q.y, q.z / s), s)
            }
            Warp::Grab { by } => {
                // No formula gives the point that was pulled to `q`: start
                // from `q` and correct, which closes in fast while the pull
                // is within `GRAB_MOST`.
                let mut c = q;
                for _ in 0..GRAB_STEPS {
                    c = q - Vec3A::Y * (by * grab_weight(c.length() / len));
                }
                (c, 1.0 - GRAB_SLOPE * by / len)
            }
        }
    }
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

    pub fn rounded_box(center: Vec3, half: Vec3, round: f32, part: PartId) -> Self {
        Node::Box {
            center,
            half,
            round: round.clamp(0.0, half.min_element()),
            part,
        }
    }

    pub fn capsule(a: Vec3, b: Vec3, ra: f32, rb: f32, part: PartId) -> Self {
        Node::Capsule { a, b, ra, rb, part }
    }

    pub fn sweep(points: Vec<(Vec3, f32)>, part: PartId) -> Self {
        debug_assert!(points.len() >= 2);
        Node::Sweep {
            points,
            strands: Vec::new(),
            part,
        }
    }

    /// Several chains of capsules as one shape: the strands of a lock. Each
    /// has at least two points.
    pub fn strands(chains: Vec<Vec<(Vec3, f32)>>, part: PartId) -> Self {
        debug_assert!(!chains.is_empty() && chains.iter().all(|chain| chain.len() >= 2));
        let mut points = Vec::new();
        let mut strands = Vec::new();
        for chain in chains {
            if !points.is_empty() {
                strands.push(points.len() as u32);
            }
            points.extend(chain);
        }
        Node::Sweep {
            points,
            strands,
            part,
        }
    }

    pub fn shell(triangles: Vec<[(Vec3, f32); 3]>, part: PartId) -> Self {
        debug_assert!(!triangles.is_empty());
        Node::Shell { triangles, part }
    }

    /// The surface of `field`, moved by `at`.
    pub fn grid(field: Arc<Field>, at: Vec3, part: PartId) -> Self {
        Node::Grid { field, at, part }
    }

    pub fn blend(a: Node, b: Node, k: f32) -> Self {
        Node::Blend {
            a: Box::new(a),
            b: Box::new(b),
            k,
            soft: Soft::Everywhere,
        }
    }

    /// A union that is smooth at `spot` and hard elsewhere. `k` must not be
    /// above the radius of the spot.
    pub fn blend_at(a: Node, b: Node, k: f32, spot: Spot) -> Self {
        debug_assert!(spot.r > 0.0 && k.abs() <= spot.r);
        Node::Blend {
            a: Box::new(a),
            b: Box::new(b),
            k,
            soft: Soft::At(spot),
        }
    }

    /// A union with the fillet `points[i].1` at the place `points[i].0`,
    /// changing evenly in between. From 2 to 16 points in different places,
    /// with a [`fillet_fade`] of 1 at most.
    pub fn blend_points(a: Node, b: Node, points: Vec<(Vec3, f32)>) -> Self {
        debug_assert!((2..=16).contains(&points.len()));
        let widest = points.iter().fold(0.0f32, |k, p| k.max(p.1.abs()));
        Node::Blend {
            a: Box::new(a),
            b: Box::new(b),
            k: fillet::REACH * widest,
            soft: Soft::Points(points),
        }
    }

    pub fn carve(a: Node, b: Node, k: f32) -> Self {
        Node::Carve {
            a: Box::new(a),
            b: Box::new(b),
            k,
        }
    }

    pub fn offset(a: Node, by: f32, paint: Option<PartId>) -> Self {
        Node::Offset {
            a: Box::new(a),
            by,
            paint,
        }
    }

    pub fn keep(a: Node, b: Node) -> Self {
        Node::Keep {
            a: Box::new(a),
            b: Box::new(b),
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

    /// `a` deformed by `warp` along the axis that starts at `origin` and is
    /// `len` long. `axis` and `side` must be unit vectors at a right angle.
    pub fn warp(a: Node, warp: Warp, origin: Vec3, axis: Vec3, side: Vec3, len: f32) -> Self {
        debug_assert!(len > 0.0);
        Node::Warp {
            a: Box::new(a),
            warp,
            origin,
            axis,
            side,
            len,
        }
    }

    pub fn brush(
        a: Node,
        brush: Brush,
        points: Vec<Vec3>,
        radius: f32,
        amount: f32,
        normal: Vec3,
    ) -> Self {
        debug_assert!(!points.is_empty());
        Node::Brush {
            a: Box::new(a),
            brush,
            points,
            radius,
            amount,
            normal,
            fade: 0.0,
            within: None,
        }
    }

    /// This brush or relief only inside `shape`, fading out over `fade`
    /// outside it.
    pub fn within(mut self, shape: Node, fade: f32) -> Self {
        if let Node::Brush { within, .. } | Node::Noise { within, .. } = &mut self {
            *within = Some(Mask {
                shape: Box::new(shape),
                fade: fade.max(1e-6),
            });
        }
        self
    }

    /// This brush with a stroke that fades to nothing at its two ends, and
    /// is whole `length` away from them, like a line drawn with a lifted hand.
    pub fn fading(mut self, length: f32) -> Self {
        if let Node::Brush { fade, .. } = &mut self {
            *fade = length.max(0.0);
        }
        self
    }

    pub fn smooth(a: Node, from: Vec3, to: Vec3, radius: f32, step: f32) -> Self {
        Node::Smooth {
            a: Box::new(a),
            from,
            to,
            radius,
            step,
        }
    }

    pub fn noise(a: Node, scale: f32, amp: f32, seed: u32) -> Self {
        Node::Noise {
            a: Box::new(a),
            scale,
            amp,
            seed,
            pattern: Pattern::Fine,
            along: Vec3::Y,
            within: None,
        }
    }

    /// This relief drawing `pattern`, which follows `along` when it has a
    /// direction.
    pub fn patterned(mut self, drawn: Pattern, direction: Vec3) -> Self {
        if let Node::Noise { pattern, along, .. } = &mut self {
            *pattern = drawn;
            *along = direction.normalize_or(Vec3::Y);
        }
        self
    }

    /// Box that contains the whole surface of this node.
    /// Where a part is, for a close look at it: the strokes of a brush, the
    /// box of anything else.
    pub fn region(&self) -> Aabb {
        match self {
            Node::Brush { points, radius, .. } => {
                let first = Aabb::new(points[0], points[0]);
                points
                    .iter()
                    .fold(first, |all, p| all.union(&Aabb::new(*p, *p)))
                    .expanded(*radius)
            }
            _ => self.bounds(),
        }
    }

    /// The grids this shape is made of, each with where it is: the meshes
    /// that are its material. A surface moved off a mesh by `Offset` is a
    /// new shape around it, and what a shape is cut by or kept in only
    /// bounds it, so neither counts.
    pub fn made_of(&self) -> Vec<(&Arc<Field>, Vec3)> {
        let mut grids = Vec::new();
        let mut pending = vec![self];
        while let Some(node) = pending.pop() {
            match node {
                Node::Grid { field, at, .. } => grids.push((field, *at)),
                Node::Blend { a, b, .. } => pending.extend([&**a, &**b]),
                Node::Carve { a, .. }
                | Node::Keep { a, .. }
                | Node::FlatBase { a, .. }
                | Node::Hollow { a, .. }
                | Node::Warp { a, .. }
                | Node::MirrorX { a }
                | Node::Brush { a, .. }
                | Node::Smooth { a, .. }
                | Node::Noise { a, .. } => pending.push(a),
                Node::Offset { .. }
                | Node::Sphere { .. }
                | Node::Ellipsoid { .. }
                | Node::Box { .. }
                | Node::Capsule { .. }
                | Node::Sweep { .. }
                | Node::Shell { .. } => {}
            }
        }
        grids
    }

    pub fn bounds(&self) -> Aabb {
        let ball = |c: Vec3, r: f32| Aabb::from_center_half(c, Vec3::splat(r));
        match self {
            Node::Sphere { center, radius, .. } => ball(*center, *radius),
            Node::Ellipsoid { center, radii, .. } => Aabb::from_center_half(*center, *radii),
            Node::Box { center, half, .. } => Aabb::from_center_half(*center, *half),
            Node::Capsule { a, b, ra, rb, .. } => ball(*a, *ra).union(&ball(*b, *rb)),
            Node::Sweep { points, .. } => points
                .iter()
                .map(|(p, r)| ball(*p, *r))
                .reduce(|a, b| a.union(&b))
                .unwrap_or(Aabb::new(Vec3::ZERO, Vec3::ZERO)),
            Node::Shell { triangles, .. } => triangles
                .iter()
                .flatten()
                .map(|(p, r)| ball(*p, *r))
                .reduce(|a, b| a.union(&b))
                .unwrap_or(Aabb::new(Vec3::ZERO, Vec3::ZERO)),
            Node::Grid { field, at, .. } => {
                let solid = field.solid();
                Aabb::new(solid.min + *at, solid.max + *at)
            }
            // The fillet of a smooth union bulges at most k/6 beyond the hard
            // union; a groove only takes off.
            Node::Blend { a, b, k, soft } => {
                let widest = match soft {
                    Soft::Points(points) => {
                        fillet::REACH * points.iter().fold(0.0f32, |k, p| k.max(p.1))
                    }
                    _ => k.max(0.0),
                };
                a.bounds().union(&b.bounds()).expanded(widest / 6.0)
            }
            Node::Carve { a, .. } | Node::Hollow { a, .. } => a.bounds(),
            Node::Offset { a, by, .. } => a.bounds().expanded(by.max(0.0)),
            Node::Keep { a, b } => {
                let (a, b) = (a.bounds(), b.bounds());
                let (min, max) = (a.min.max(b.min), a.max.min(b.max));
                // Apart, nothing is left: a point of `a` stands for it.
                Aabb::new(min.min(max), max)
            }
            Node::FlatBase { a, y } => {
                let mut bounds = a.bounds();
                bounds.min.y = bounds.min.y.max(*y).min(bounds.max.y);
                bounds
            }
            Node::Warp {
                a,
                warp,
                origin,
                axis,
                side,
                len,
            } => {
                let local = Local::new(*origin, *axis, *side);
                let (min, max) = local.local_box(&a.bounds());
                match warp {
                    Warp::Twist { .. } => {
                        let reach = min.abs().max(max.abs());
                        let r = reach.x.hypot(reach.z);
                        local.world_box(corners(Vec3A::new(-r, min.y, -r), Vec3A::new(r, max.y, r)))
                    }
                    Warp::Taper { from, to } => {
                        // The section is scaled by something between the two.
                        let (lo, hi) = (from.min(*to), from.max(*to));
                        let low = (min * lo).min(min * hi);
                        let high = (max * lo).max(max * hi);
                        local.world_box(corners(
                            Vec3A::new(low.x, min.y, low.z),
                            Vec3A::new(high.x, max.y, high.z),
                        ))
                    }
                    Warp::Grab { by } => {
                        // What was in the ball may be up to `by` further.
                        let (low, high) =
                            (min.max(Vec3A::splat(-*len)), max.min(Vec3A::splat(*len)));
                        if low.cmpgt(high).any() {
                            return a.bounds();
                        }
                        // Only that is boxed again: the box of the whole,
                        // turned to the pull and back, would grow with
                        // every grab of a row of them.
                        a.bounds()
                            .union(&local.world_box(corners(low, high + Vec3A::Y * *by)))
                    }
                    Warp::Bend { .. } => {
                        // The box bent, sampled finely along the axis.
                        const STEPS: usize = 32;
                        let points = (0..=STEPS).flat_map(|i| {
                            let y = min.y + (max.y - min.y) * i as f32 / STEPS as f32;
                            corners(Vec3A::new(min.x, y, min.z), Vec3A::new(max.x, y, max.z))
                        });
                        let bent = local.world_box(points.map(|c| warp.forward(c, *len)));
                        bent.expanded(0.02 * bent.size().max_element())
                    }
                }
            }
            Node::MirrorX { a } => {
                let b = a.bounds();
                Aabb::new(
                    Vec3::new(-b.max.x, b.min.y, b.min.z),
                    Vec3::new(-b.min.x, b.max.y, b.max.z),
                )
            }
            Node::Brush {
                a,
                brush,
                points,
                radius,
                amount,
                ..
            } => {
                let bounds = a.bounds();
                let grows = match brush {
                    Brush::Inflate | Brush::Pinch | Brush::Layer => amount.max(0.0),
                    Brush::Flatten | Brush::Crease => 0.0,
                };
                if grows == 0.0 {
                    return bounds;
                }
                // Only what is near the stroke can grow.
                let stroke = points
                    .iter()
                    .map(|p| Aabb::new(*p, *p))
                    .reduce(|a, b| a.union(&b))
                    .unwrap_or(bounds)
                    .expanded(*radius);
                match stroke.intersection(&bounds.expanded(grows)) {
                    Some(grown) => bounds.union(&grown),
                    None => bounds,
                }
            }
            Node::Noise { a, amp, .. } => a.bounds().expanded(amp.abs()),
            // An average can only fill what is within a step of the shape.
            Node::Smooth { a, .. } => a.bounds(),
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
            Node::Box {
                center,
                half,
                round,
                part,
            } => Node::rounded_box(flip(center), *half, *round, *part),
            Node::Capsule { a, b, ra, rb, part } => {
                Node::capsule(flip(a), flip(b), *ra, *rb, *part)
            }
            Node::Sweep {
                points,
                strands,
                part,
            } => Node::Sweep {
                points: points.iter().map(|(p, r)| (flip(p), *r)).collect(),
                strands: strands.clone(),
                part: *part,
            },
            Node::Shell { triangles, part } => Node::Shell {
                triangles: triangles
                    .iter()
                    .map(|corners| corners.map(|(p, r)| (flip(&p), r)))
                    .collect(),
                part: *part,
            },
            Node::Blend { a, b, k, soft } => Node::Blend {
                a: Box::new(a.mirrored_x()),
                b: Box::new(b.mirrored_x()),
                k: *k,
                soft: match soft {
                    Soft::Everywhere => Soft::Everywhere,
                    Soft::At(s) => Soft::At(Spot {
                        at: flip(&s.at),
                        ..*s
                    }),
                    Soft::Points(points) => {
                        Soft::Points(points.iter().map(|(p, k)| (flip(p), *k)).collect())
                    }
                },
            },
            Node::Carve { a, b, k } => Node::carve(a.mirrored_x(), b.mirrored_x(), *k),
            Node::FlatBase { a, y } => Node::flat_base(a.mirrored_x(), *y),
            Node::Hollow { a, wall } => Node::hollow(a.mirrored_x(), *wall),
            Node::Offset { a, by, paint } => Node::offset(a.mirrored_x(), *by, *paint),
            Node::Keep { a, b } => Node::keep(a.mirrored_x(), b.mirrored_x()),
            Node::MirrorX { a } => (**a).clone(),
            // A deformation is reflected as a whole, and so is a grid.
            Node::Warp { .. }
            | Node::Brush { .. }
            | Node::Smooth { .. }
            | Node::Noise { .. }
            | Node::Grid { .. } => Node::MirrorX {
                a: Box::new(self.clone()),
            },
        }
    }

    /// Where this node moves the point `p` of the shape it deforms: for a
    /// warp, where that point of `a` ends up; for any other node, `p`.
    pub fn moved(&self, p: Vec3) -> Vec3 {
        match self {
            Node::Warp {
                warp,
                origin,
                axis,
                side,
                len,
                ..
            } => {
                let local = Local::new(*origin, *axis, *side);
                local
                    .to_world(warp.forward(local.to_local(p.into()), *len))
                    .into()
            }
            _ => p,
        }
    }

    /// Deformations nested inside each other. Must not exceed [`MAX_WARPS`].
    pub fn warps(&self) -> usize {
        match self {
            Node::Blend { a, b, .. } | Node::Carve { a, b, .. } | Node::Keep { a, b } => {
                a.warps().max(b.warps())
            }
            Node::FlatBase { a, .. }
            | Node::Hollow { a, .. }
            | Node::Offset { a, .. }
            | Node::Smooth { a, .. } => a.warps(),
            Node::Brush { a, within, .. } | Node::Noise { a, within, .. } => a
                .warps()
                .max(within.as_ref().map_or(0, |mask| mask.shape.warps())),
            Node::Warp { a, .. } | Node::MirrorX { a } => a.warps() + 1,
            _ => 0,
        }
    }

    /// Smooths one over another. Must not exceed [`MAX_SMOOTHS`]: where
    /// they all meet, the shape under them is evaluated seven times for each.
    pub fn smooths(&self) -> usize {
        match self {
            Node::Blend { a, b, .. } | Node::Carve { a, b, .. } | Node::Keep { a, b } => {
                a.smooths().max(b.smooths())
            }
            Node::FlatBase { a, .. }
            | Node::Hollow { a, .. }
            | Node::Offset { a, .. }
            | Node::Warp { a, .. }
            | Node::MirrorX { a } => a.smooths(),
            Node::Brush { a, within, .. } | Node::Noise { a, within, .. } => a
                .smooths()
                .max(within.as_ref().map_or(0, |mask| mask.shape.smooths())),
            Node::Smooth { a, .. } => a.smooths() + 1,
            _ => 0,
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
            Node::Carve { a, b, .. } | Node::Keep { a, b } => a.depth().max(b.depth() + 1),
            Node::FlatBase { a, .. }
            | Node::Hollow { a, .. }
            | Node::Offset { a, .. }
            | Node::Smooth { a, .. }
            | Node::Warp { a, .. }
            | Node::MirrorX { a } => a.depth(),
            // The mask is measured while the shape waits on the stack.
            Node::Brush { a, within, .. } | Node::Noise { a, within, .. } => a
                .depth()
                .max(within.as_ref().map_or(0, |mask| mask.shape.depth() + 1)),
            _ => 1,
        }
    }
}
