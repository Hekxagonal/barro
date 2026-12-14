//! Stack bytecode: a [`Node`] tree flattened into a list of instructions.

use glam::{Vec3, Vec3A};

use crate::{ops, Aabb, Node, PartId};

/// Deepest stack a program can use. [`Node::depth`] says what a tree needs;
/// a tree that needs more must be refused before it is compiled.
pub const MAX_DEPTH: usize = 32;

/// Two spheres and the cone tangent to both, ready to be evaluated.
#[derive(Clone, Copy, Debug)]
struct Cone {
    a: Vec3A,
    axis: Vec3A,
    len: f32,
    ra: f32,
    rb: f32,
    /// Sine and cosine of the half angle of the cone.
    sin: f32,
    cos: f32,
}

impl Cone {
    fn new(a: Vec3, b: Vec3, ra: f32, rb: f32) -> Cone {
        let (a, b) = (Vec3A::from(a), Vec3A::from(b));
        let len = (b - a).length();
        if len <= (ra - rb).abs() + 1e-6 {
            // One sphere contains the other: the shape is the bigger sphere.
            let (center, radius) = if ra >= rb { (a, ra) } else { (b, rb) };
            return Cone {
                a: center,
                axis: Vec3A::Y,
                len: 0.0,
                ra: radius,
                rb: radius,
                sin: 0.0,
                cos: 1.0,
            };
        }
        let sin = (ra - rb) / len;
        Cone {
            a,
            axis: (b - a) / len,
            len,
            ra,
            rb,
            sin,
            cos: (1.0 - sin * sin).sqrt(),
        }
    }

    /// Exact distance.
    #[inline]
    fn distance(&self, p: Vec3A) -> f32 {
        let pa = p - self.a;
        let y = pa.dot(self.axis);
        let x = (pa - self.axis * y).length();
        let k = y * self.cos - x * self.sin;
        if k < 0.0 {
            pa.length() - self.ra
        } else if k > self.cos * self.len {
            (pa - self.axis * self.len).length() - self.rb
        } else {
            x * self.cos + y * self.sin - self.ra
        }
    }
}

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
    Cone {
        cone: Cone,
        part: PartId,
    },
    /// Union of `count` cones of the program, starting at `first`.
    Sweep {
        first: u32,
        count: u32,
        min: Vec3A,
        max: Vec3A,
        part: PartId,
    },
    /// Pops two samples, pushes their smooth union.
    Blend {
        k: f32,
    },
    /// Pops `b` then `a`, pushes `a` without `b`.
    Carve {
        k: f32,
    },
    /// Cuts the top of the stack by the plane at height `y`.
    FlatBase {
        y: f32,
    },
    /// Keeps a shell `wall` thick of the top of the stack.
    Hollow {
        wall: f32,
    },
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
    cones: Vec<Cone>,
    bounds: Aabb,
    step_scale: f32,
    /// Widest blend of the program.
    max_k: f32,
}

impl Program {
    /// Compiles a tree. Panics if it is deeper than [`MAX_DEPTH`].
    pub fn compile(root: &Node) -> Program {
        assert!(root.depth() <= MAX_DEPTH, "shape tree is too deep");
        let mut program = Program {
            ops: Vec::new(),
            cones: Vec::new(),
            bounds: root.bounds(),
            step_scale: 1.0,
            max_k: 0.0,
        };
        program.emit(root);
        if program
            .ops
            .iter()
            .any(|op| matches!(op, Op::Ellipsoid { .. }))
        {
            program.step_scale = 0.7;
        }
        program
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
        self.run(p, f32::INFINITY, (), |_| (), |near, _, _| near).0
    }

    /// Signed distance at `p`, cheaper far from the surface.
    ///
    /// The result is the same as [`Program::eval`] wherever the distance is
    /// below `band` in absolute value. Farther away it has the same sign and
    /// may be smaller in absolute value, never larger: good for sphere tracing
    /// and for sampling a grid, where only values near the surface matter.
    #[inline]
    pub fn eval_near(&self, p: Vec3A, band: f32) -> f32 {
        self.run(p, band, (), |_| (), |near, _, _| near).0
    }

    /// Signed distance at `p` and the closest part.
    pub fn sample(&self, p: Vec3A) -> Sample {
        let (distance, part) = self.run(p, f32::INFINITY, 0, |part| part, |near, _, _| near);
        Sample { distance, part }
    }

    /// Blends one value per part (a colour, say) the same way the surface is
    /// blended at `p`: inside a fillet the values of both sides mix smoothly,
    /// away from it the value is the one of the closest part.
    pub fn mix(&self, p: Vec3A, values: &[Vec3A]) -> Vec3A {
        self.run(
            p,
            f32::INFINITY,
            Vec3A::ZERO,
            |part| values.get(part as usize).copied().unwrap_or(Vec3A::ZERO),
            |near, far, share| near.lerp(far, share),
        )
        .1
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

    /// Runs the program at `p`. Each primitive pushes its distance and the tag
    /// `leaf` gives to its part; the operators combine the distances and call
    /// `mix(dominant, other, share)` to combine the tags, where `share` is how
    /// much of the other side shows (0 away from a fillet, 1/2 in its middle).
    #[inline]
    fn run<T: Copy>(
        &self,
        p: Vec3A,
        band: f32,
        zero: T,
        leaf: impl Fn(PartId) -> T,
        mix: impl Fn(T, T, f32) -> T,
    ) -> (f32, T) {
        // A sweep farther than this cannot change any value below `band`.
        let far = band + 1.25 * self.max_k;
        let share = |k: f32, gap: f32| {
            if k > 0.0 {
                let h = (k - gap).max(0.0) / k;
                0.5 * h * h
            } else {
                0.0
            }
        };
        let mut stack = [(f32::MAX, zero); MAX_DEPTH];
        let mut top = 0;
        for op in &self.ops {
            match *op {
                Op::Sphere {
                    center,
                    radius,
                    part,
                } => {
                    stack[top] = (ops::sphere(p, center, radius), leaf(part));
                    top += 1;
                }
                Op::Ellipsoid {
                    center,
                    inv_radii,
                    min_radius,
                    part,
                } => {
                    stack[top] = (ops::ellipsoid(p, center, inv_radii, min_radius), leaf(part));
                    top += 1;
                }
                Op::Cone { cone, part } => {
                    stack[top] = (cone.distance(p), leaf(part));
                    top += 1;
                }
                Op::Sweep {
                    first,
                    count,
                    min,
                    max,
                    part,
                } => {
                    // Distance to the box of the sweep: a lower bound of the
                    // distance to the sweep itself.
                    let outside = (min - p).max(p - max).max(Vec3A::ZERO).length();
                    let distance = if outside > far {
                        outside
                    } else {
                        self.cones[first as usize..(first + count) as usize]
                            .iter()
                            .fold(f32::MAX, |d, cone| d.min(cone.distance(p)))
                    };
                    stack[top] = (distance, leaf(part));
                    top += 1;
                }
                Op::Blend { k } => {
                    let (b, a) = (stack[top - 1], stack[top - 2]);
                    top -= 1;
                    let (near, far) = if a.0 <= b.0 { (a, b) } else { (b, a) };
                    stack[top - 1] = (
                        ops::smin(a.0, b.0, k),
                        mix(near.1, far.1, share(k, far.0 - near.0)),
                    );
                }
                Op::Carve { k } => {
                    let (b, a) = (stack[top - 1], stack[top - 2]);
                    top -= 1;
                    // Inside the cavity the surface belongs to the carving shape.
                    let cut = (-b.0, b.1);
                    let (near, far) = if a.0 >= cut.0 { (a, cut) } else { (cut, a) };
                    stack[top - 1] = (
                        ops::smax(a.0, cut.0, k),
                        mix(near.1, far.1, share(k, near.0 - far.0)),
                    );
                }
                Op::FlatBase { y } => {
                    stack[top - 1].0 = stack[top - 1].0.max(y - p.y);
                }
                Op::Hollow { wall } => {
                    let d = stack[top - 1].0;
                    stack[top - 1].0 = d.max(-(d + wall));
                }
            }
        }
        stack[0]
    }

    fn emit(&mut self, node: &Node) {
        match node {
            Node::Sphere {
                center,
                radius,
                part,
            } => self.ops.push(Op::Sphere {
                center: Vec3A::from(*center),
                radius: *radius,
                part: *part,
            }),
            Node::Ellipsoid {
                center,
                radii,
                part,
            } => self.ops.push(Op::Ellipsoid {
                center: Vec3A::from(*center),
                inv_radii: Vec3A::from(Vec3::ONE / *radii),
                min_radius: radii.min_element(),
                part: *part,
            }),
            Node::Capsule { a, b, ra, rb, part } => self.ops.push(Op::Cone {
                cone: Cone::new(*a, *b, *ra, *rb),
                part: *part,
            }),
            Node::Sweep { points, part } => {
                let first = self.cones.len() as u32;
                for pair in points.windows(2) {
                    self.cones
                        .push(Cone::new(pair[0].0, pair[1].0, pair[0].1, pair[1].1));
                }
                let bounds = node.bounds();
                self.ops.push(Op::Sweep {
                    first,
                    count: self.cones.len() as u32 - first,
                    min: bounds.min.into(),
                    max: bounds.max.into(),
                    part: *part,
                });
            }
            Node::Blend { a, b, k } => {
                // Emitting the deeper side first keeps the stack shallow (a
                // chain of any length needs two slots).
                if a.depth() >= b.depth() {
                    self.emit(a);
                    self.emit(b);
                } else {
                    self.emit(b);
                    self.emit(a);
                }
                self.max_k = self.max_k.max(*k);
                self.ops.push(Op::Blend { k: *k });
            }
            Node::Carve { a, b, k } => {
                self.emit(a);
                self.emit(b);
                self.max_k = self.max_k.max(*k);
                self.ops.push(Op::Carve { k: *k });
            }
            Node::FlatBase { a, y } => {
                self.emit(a);
                self.ops.push(Op::FlatBase { y: *y });
            }
            Node::Hollow { a, wall } => {
                self.emit(a);
                self.ops.push(Op::Hollow { wall: *wall });
            }
        }
    }
}
