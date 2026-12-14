//! Stack bytecode: a [`Node`] tree flattened into a list of instructions.

use glam::{Vec3, Vec3A};

use crate::{ops, Aabb, Node, PartId};

/// Deepest stack a program can need. Children are emitted deepest first, so a
/// program only reaches depth `n` with at least `2^(n-1)` primitives.
const STACK: usize = 32;

#[derive(Clone, Copy, Debug)]
enum Op {
    Sphere {
        center: Vec3A,
        radius: f32,
        part: PartId,
    },
    Ellipsoid {
        center: Vec3A,
        inv_radii: Vec3A,
        min_radius: f32,
        part: PartId,
    },
    /// Pops two samples, pushes their smooth union.
    Blend { k: f32 },
}

/// Distance at a point and the part whose surface is the closest there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub distance: f32,
    pub part: PartId,
}

/// A compiled shape. Cheap to evaluate, `Send + Sync`, shared between the
/// renderer, the mesher and the viewer.
#[derive(Clone, Debug)]
pub struct Program {
    ops: Vec<Op>,
    bounds: Aabb,
    step_scale: f32,
}

impl Program {
    pub fn compile(root: &Node) -> Program {
        let mut ops = Vec::new();
        emit(root, &mut ops);
        let exact = ops
            .iter()
            .all(|op| matches!(op, Op::Sphere { .. } | Op::Blend { .. }));
        Program {
            ops,
            bounds: root.bounds(),
            step_scale: if exact { 1.0 } else { 0.7 },
        }
    }

    /// Box that contains the whole surface.
    pub fn bounds(&self) -> Aabb {
        self.bounds
    }

    /// Fraction of the returned distance that is safe to advance along a ray.
    /// `1.0` when every primitive is an exact distance; lower when some are
    /// estimates that can overshoot.
    pub fn step_scale(&self) -> f32 {
        self.step_scale
    }

    pub fn len(&self) -> usize {
        self.ops.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// Signed distance at `p`.
    #[inline]
    pub fn eval(&self, p: Vec3A) -> f32 {
        self.sample(p).distance
    }

    /// Signed distance at `p` and the closest part.
    pub fn sample(&self, p: Vec3A) -> Sample {
        let mut stack = [Sample {
            distance: f32::MAX,
            part: 0,
        }; STACK];
        let mut top = 0;
        for op in &self.ops {
            match *op {
                Op::Sphere {
                    center,
                    radius,
                    part,
                } => {
                    stack[top] = Sample {
                        distance: ops::sphere(p, center, radius),
                        part,
                    };
                    top += 1;
                }
                Op::Ellipsoid {
                    center,
                    inv_radii,
                    min_radius,
                    part,
                } => {
                    stack[top] = Sample {
                        distance: ops::ellipsoid(p, center, inv_radii, min_radius),
                        part,
                    };
                    top += 1;
                }
                Op::Blend { k } => {
                    let b = stack[top - 1];
                    let a = stack[top - 2];
                    top -= 1;
                    stack[top - 1] = Sample {
                        distance: ops::smin(a.distance, b.distance, k),
                        part: if a.distance <= b.distance {
                            a.part
                        } else {
                            b.part
                        },
                    };
                }
            }
        }
        stack[0]
    }

    /// Blends one value per part (a colour, say) the same way the surface is
    /// blended at `p`: inside a fillet the values of both sides mix smoothly,
    /// away from it the value is the one of the closest part.
    pub fn mix(&self, p: Vec3A, values: &[Vec3A]) -> Vec3A {
        let value = |part: PartId| values.get(part as usize).copied().unwrap_or(Vec3A::ZERO);
        let mut stack = [(f32::MAX, Vec3A::ZERO); STACK];
        let mut top = 0;
        for op in &self.ops {
            match *op {
                Op::Sphere {
                    center,
                    radius,
                    part,
                } => {
                    stack[top] = (ops::sphere(p, center, radius), value(part));
                    top += 1;
                }
                Op::Ellipsoid {
                    center,
                    inv_radii,
                    min_radius,
                    part,
                } => {
                    stack[top] = (
                        ops::ellipsoid(p, center, inv_radii, min_radius),
                        value(part),
                    );
                    top += 1;
                }
                Op::Blend { k } => {
                    let (b, a) = (stack[top - 1], stack[top - 2]);
                    top -= 1;
                    let (near, far) = if a.0 <= b.0 { (a, b) } else { (b, a) };
                    // Share of the far side: 0 outside the fillet, 1/2 where
                    // the two distances are equal.
                    let share = if k > 0.0 {
                        let h = (k - (far.0 - near.0)).max(0.0) / k;
                        0.5 * h * h
                    } else {
                        0.0
                    };
                    stack[top - 1] = (ops::smin(a.0, b.0, k), near.1.lerp(far.1, share));
                }
            }
        }
        stack[0].1
    }

    /// Unit normal of the field at `p`, by central differences of step `eps`.
    pub fn normal(&self, p: Vec3A, eps: f32) -> Vec3A {
        let dx = Vec3A::new(eps, 0.0, 0.0);
        let dy = Vec3A::new(0.0, eps, 0.0);
        let dz = Vec3A::new(0.0, 0.0, eps);
        let g = Vec3A::new(
            self.eval(p + dx) - self.eval(p - dx),
            self.eval(p + dy) - self.eval(p - dy),
            self.eval(p + dz) - self.eval(p - dz),
        );
        g.try_normalize().unwrap_or(Vec3A::Y)
    }
}

/// Stack slots needed to evaluate `node`.
fn depth(node: &Node) -> usize {
    match node {
        Node::Sphere { .. } | Node::Ellipsoid { .. } => 1,
        Node::Blend { a, b, .. } => {
            let (da, db) = (depth(a), depth(b));
            if da == db {
                da + 1
            } else {
                da.max(db)
            }
        }
    }
}

fn emit(node: &Node, ops: &mut Vec<Op>) {
    match node {
        Node::Sphere {
            center,
            radius,
            part,
        } => ops.push(Op::Sphere {
            center: Vec3A::from(*center),
            radius: *radius,
            part: *part,
        }),
        Node::Ellipsoid {
            center,
            radii,
            part,
        } => ops.push(Op::Ellipsoid {
            center: Vec3A::from(*center),
            inv_radii: Vec3A::from(Vec3::ONE / *radii),
            min_radius: radii.min_element(),
            part: *part,
        }),
        Node::Blend { a, b, k } => {
            // The union is commutative: emitting the deeper side first keeps
            // the stack shallow (a chain of any length needs two slots).
            if depth(a) >= depth(b) {
                emit(a, ops);
                emit(b, ops);
            } else {
                emit(b, ops);
                emit(a, ops);
            }
            ops.push(Op::Blend { k: *k });
        }
    }
    debug_assert!(depth(node) <= STACK);
}
