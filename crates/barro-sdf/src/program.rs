//! Stack bytecode: a [`Node`] tree flattened into a list of instructions.

use std::sync::Arc;

use glam::{Vec3, Vec3A};

use crate::fillet::{Curve, Fillet, REACH};
use crate::{
    ops, Aabb, Brush, Field, Local, Mask, Node, PartId, Pattern, Soft, Spot, Warp, LAYER_TOP,
};

/// Deepest stack a program can use. [`Node::depth`] says what a tree needs;
/// a tree that needs more must be refused before it is compiled.
pub const MAX_DEPTH: usize = 32;

/// Most deformations that can be nested inside each other, see [`Node::warps`].
pub const MAX_WARPS: usize = 8;

/// Most smooths that can be one over another, see [`Node::smooths`].
pub const MAX_SMOOTHS: usize = 4;

/// A program as plain numbers, for an evaluator that is not this one (the
/// viewer's shader). Every instruction is sixteen numbers: the opcode, the
/// part, two values and three groups of four. `cones` has twelve per cone
/// then twelve per segment of a brush stroke (start, one over the length
/// squared, the way to the other end) and then twelve per point of a blend
/// with a fillet for each (point, weight), twelve per triangle of a shell and
/// twelve per box of a group of cones or triangles (min, max).
/// The layout of each instruction is in `Program::bytecode`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bytecode {
    pub ops: Vec<f32>,
    pub cones: Vec<f32>,
    /// The fields of the grids, in the order their instructions count on:
    /// the samples of each, one field after the other, each starting at a
    /// multiple of [`FIELD_BLOCK`]. A block is an even number of samples,
    /// as they travel two to a word.
    pub fields: Vec<Arc<Field>>,
    /// A sweep whose box is farther than `band / min_scale + slack` cannot
    /// change a value below `band`: the distance to the box will do.
    pub slack: f32,
    pub min_scale: f32,
}

/// The samples of a field start at a multiple of this in the list of all the
/// samples of a program, so that a number with 24 bits says where.
pub const FIELD_BLOCK: usize = 1024;

/// Cones of a sweep that share a box.
const GROUP: usize = 8;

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

    /// Start and length, axis and start radius, end radius, sine and cosine.
    fn numbers(&self) -> [f32; 12] {
        let (a, axis) = (self.a.to_array(), self.axis.to_array());
        [
            a[0], a[1], a[2], self.len, axis[0], axis[1], axis[2], self.ra, self.rb, self.sin,
            self.cos, 0.0,
        ]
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

/// A triangle with a radius at each corner: the piece of a shell.
#[derive(Clone, Copy, Debug)]
struct Tri {
    corners: [Vec3A; 3],
    radii: [f32; 3],
}

impl Tri {
    /// Each corner and its radius.
    fn numbers(&self) -> [f32; 12] {
        let mut out = [0.0; 12];
        for i in 0..3 {
            out[4 * i..4 * i + 3].copy_from_slice(&self.corners[i].to_array());
            out[4 * i + 3] = self.radii[i];
        }
        out
    }

    /// How far `p` is from the nearest point of the triangle, less the
    /// radius there. A triangle with no area is the tube along its edges.
    #[inline]
    fn distance(&self, p: Vec3A) -> f32 {
        let [a, b, c] = self.corners;
        let [ra, rb, rc] = self.radii;
        let (ab, ac, ap) = (b - a, c - a, p - a);
        let n = ab.cross(ac);
        let n2 = n.length_squared();
        if n2 > 1e-14 {
            // Over the face, the nearest point is straight below.
            let wc = ab.cross(ap).dot(n) / n2;
            let wb = ap.cross(ac).dot(n) / n2;
            if wb >= 0.0 && wc >= 0.0 && wb + wc <= 1.0 {
                let radius = ra + (rb - ra) * wb + (rc - ra) * wc;
                return ap.dot(n).abs() / n2.sqrt() - radius;
            }
        }
        // Beside it, on the nearest of its edges: the square of the distance
        // and the radius at the nearest point of each.
        let edge = |a: Vec3A, b: Vec3A, ra: f32, rb: f32| {
            let along = b - a;
            let len2 = along.length_squared();
            let t = if len2 > 1e-12 {
                ((p - a).dot(along) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            ((p - (a + along * t)).length_squared(), ra + (rb - ra) * t)
        };
        let mut near = edge(a, b, ra, rb);
        for other in [edge(b, c, rb, rc), edge(c, a, rc, ra)] {
            if other.0 < near.0 {
                near = other;
            }
        }
        near.0.sqrt() - near.1
    }

    fn around(&self) -> (Vec3A, Vec3A) {
        let ball = |i: usize| {
            let r = Vec3A::splat(self.radii[i]);
            (self.corners[i] - r, self.corners[i] + r)
        };
        let (a, b, c) = (ball(0), ball(1), ball(2));
        (a.0.min(b.0).min(c.0), a.1.max(b.1).max(c.1))
    }
}

/// One straight piece of the stroke of a brush.
#[derive(Clone, Copy, Debug)]
struct Segment {
    from: Vec3A,
    /// To the other end, and one over its length squared (zero for a dab).
    along: Vec3A,
    inv_len2: f32,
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
    Box {
        center: Vec3A,
        /// Half-size less the radius of the edges.
        inner: Vec3A,
        round: f32,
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
        /// Where its boxes start in the program: one for every [`GROUP`]
        /// cones, in their order.
        boxes: u32,
        part: PartId,
    },
    /// Union of `count` triangles of the program, starting at `first`, with
    /// a box for every [`GROUP`] of them as a sweep has.
    Shell {
        first: u32,
        count: u32,
        min: Vec3A,
        max: Vec3A,
        boxes: u32,
        part: PartId,
    },
    /// What the field `field` of the program reads at the point less `at`.
    Grid {
        field: u32,
        at: Vec3A,
        part: PartId,
    },
    /// Pops two samples, pushes their smooth union.
    Blend {
        k: f32,
    },
    /// The same, smooth only around a point: see [`Spot`].
    BlendAt {
        k: f32,
        at: Vec3A,
        radius: f32,
        mirrored: bool,
    },
    /// The same, with a fillet that depends on the place: `count` pins of the
    /// program, starting at `first`. `k` is the widest it gets.
    BlendPoints {
        k: f32,
        first: u32,
        count: u32,
        curve: Curve,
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
    /// Moves the surface of the top of the stack `by` out, and makes it the
    /// part `paint` when there is one.
    Offset {
        by: f32,
        paint: Option<PartId>,
    },
    /// Pops `b` then `a`, pushes what of `a` is inside `b`.
    Keep,
    /// What follows, up to the matching [`Op::Pop`], is evaluated at the
    /// point this warp sends the current point to.
    Push {
        local: Local,
        len: f32,
        warp: Warp,
    },
    /// Like [`Op::Push`], at the point reflected across `x = 0`.
    PushMirror,
    /// Back to the point before the matching push.
    Pop,
    /// Takes the top of the stack as the mask of the brush or relief that
    /// comes next: whole where the distance is under `grow`, nothing
    /// `1 / inv_fade` further.
    Mask {
        grow: f32,
        inv_fade: f32,
    },
    /// Moves the surface of the top of the stack near a stroke: `count`
    /// segments of the program, starting at `first`.
    Brush {
        brush: Brush,
        first: u32,
        count: u32,
        /// First and last point of the stroke.
        from: Vec3A,
        to: Vec3A,
        /// One over the distance from an end at which the stroke is whole;
        /// zero for a stroke that does not fade.
        inv_fade: f32,
        radius: f32,
        amount: f32,
        normal: Vec3A,
    },
    /// What follows, up to the matching [`Op::Smoothed`], is averaged
    /// around the point where it is within `radius` of the stroke from `from`
    /// along `along`: it runs again at six points `step` away.
    Smooth {
        from: Vec3A,
        along: Vec3A,
        inv_len2: f32,
        radius: f32,
        step: f32,
    },
    /// The end of what [`Op::Smooth`] averages.
    Smoothed,
    /// Adds a fine relief to the top of the stack.
    Noise {
        inv_scale: f32,
        amp: f32,
        seed: u32,
        pattern: Pattern,
        along: Vec3A,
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
    /// The triangles of the shells.
    tris: Vec<Tri>,
    /// The box around each group of cones of a sweep.
    boxes: Vec<(Vec3A, Vec3A)>,
    segments: Vec<Segment>,
    /// Points of the fillets that change around a junction, and their weights.
    pins: Vec<(Vec3A, f32)>,
    /// The fields of the grids.
    fields: Vec<Arc<Field>>,
    bounds: Aabb,
    step_scale: f32,
    /// Widest blend of the program.
    max_k: f32,
    /// How far the brushes and the relief can move the surface.
    moved: f32,
    /// Smallest scale of a taper: distances inside it are that much bigger.
    min_scale: f32,
    /// How far outside a mask a brush still works, at most.
    reach: f32,
}

impl Program {
    /// Compiles a tree. Panics if it is deeper than [`MAX_DEPTH`].
    pub fn compile(root: &Node) -> Program {
        assert!(root.depth() <= MAX_DEPTH, "shape tree is too deep");
        let mut program = Program {
            ops: Vec::new(),
            cones: Vec::new(),
            tris: Vec::new(),
            boxes: Vec::new(),
            segments: Vec::new(),
            pins: Vec::new(),
            fields: Vec::new(),
            bounds: root.bounds(),
            step_scale: 1.0,
            max_k: 0.0,
            moved: 0.0,
            min_scale: 1.0,
            reach: 0.0,
        };
        assert!(root.warps() <= MAX_WARPS, "too many nested deformations");
        assert!(
            root.smooths() <= MAX_SMOOTHS,
            "too many smooths one over another"
        );
        program.emit(root);
        program.step_scale = (1.0 / stretch(root)).max(0.1);
        program.moved = moved(root);
        program
    }

    /// How far the brushes, the relief and the grooves of the program can move
    /// the surface, where the most of them pile up. The field away from them is a distance, give or
    /// take [`Program::step_scale`]; near them it can be off by this much.
    pub fn moved(&self) -> f32 {
        self.moved
    }

    /// The program as plain numbers. Each instruction is
    /// `[opcode, part, s0, s1, a.xyzw, b.xyzw, c.xyzw]`:
    ///
    /// | opcode | instruction | s0, s1 | a | b | c |
    /// | --- | --- | --- | --- | --- | --- |
    /// | 1 | sphere | | centre, radius | | |
    /// | 2 | ellipsoid | | centre, smallest radius | 1 / radii | |
    /// | 3 | cone | | start, length | axis, start radius | end radius, sin, cos |
    /// | 4 | sweep | first cone, count | box min | box max | first box of its groups |
    /// | 5, 6 | blend, carve | k | | | |
    /// | 7, 8 | flat base, hollow | y or wall | | | |
    /// | 9, 10, 11 | twist, bend, taper | length, angle or `from` | origin, `to` | side | axis |
    /// | 12, 13 | mirror, pop | | | | |
    /// | 14, 15 | brush (adds to the distance), flatten | radius, amount | first segment, count | first point | normal |
    /// | 16 | relief | 1 / scale, height | seed, pattern | direction | |
    /// | 17 | blend at a spot | k, 1 if mirrored | point, radius | | |
    /// | 18 | blend with a fillet per point | widest k | first record, count, base, rounding | lower limit and its softness, upper limit and its softness | |
    /// | 19 | shell | first triangle, count | box min | box max | first box of its groups |
    /// | 20 | grab | radius, `by` | origin | side | axis |
    /// | 21 | mask of the next brush or relief (takes the top of the stack) | where it starts to fade, 1 / fade | | | |
    /// | 22 | grid | first sample / [`FIELD_BLOCK`], margin | where the sample (0, 0, 0) is, cell | samples along x, y and z, least sample | step of a packed sample: see `Field::packed` |
    /// | 23 | offset | part it paints or -1, `by` | | | |
    /// | 24 | keep | | | | |
    /// | 25 | box | | centre, radius of the edges | half-size less that radius | |
    /// | 26 | smooth: averages what follows up to its end | radius, step | start of the stroke | the stroke, 1 / its length squared | |
    /// | 27 | end of a smooth | | | | |
    pub fn bytecode(&self) -> Bytecode {
        let mut ops = Vec::with_capacity(self.ops.len() * 16);
        // The boxes of the groups go last in the list, after the triangles.
        let first_box =
            (self.cones.len() + self.segments.len() + self.pins.len() + self.tris.len()) as u32;
        for op in &self.ops {
            let mut r = [0.0f32; 16];
            let v3 = |r: &mut [f32; 16], at: usize, v: Vec3A| {
                r[at..at + 3].copy_from_slice(&v.to_array());
            };
            match *op {
                Op::Sphere {
                    center,
                    radius,
                    part,
                } => {
                    (r[0], r[1], r[7]) = (1.0, part as f32, radius);
                    v3(&mut r, 4, center);
                }
                Op::Ellipsoid {
                    center,
                    inv_radii,
                    min_radius,
                    part,
                } => {
                    (r[0], r[1], r[7]) = (2.0, part as f32, min_radius);
                    v3(&mut r, 4, center);
                    v3(&mut r, 8, inv_radii);
                }
                Op::Box {
                    center,
                    inner,
                    round,
                    part,
                } => {
                    (r[0], r[1], r[7]) = (25.0, part as f32, round);
                    v3(&mut r, 4, center);
                    v3(&mut r, 8, inner);
                }
                Op::Cone { cone, part } => {
                    (r[0], r[1]) = (3.0, part as f32);
                    r[4..16].copy_from_slice(&cone.numbers());
                }
                Op::Sweep {
                    first,
                    count,
                    min,
                    max,
                    boxes,
                    part,
                } => {
                    (r[0], r[1], r[2], r[3]) = (4.0, part as f32, first as f32, count as f32);
                    v3(&mut r, 4, min);
                    v3(&mut r, 8, max);
                    r[12] = (first_box + boxes) as f32;
                }
                Op::Shell {
                    first,
                    count,
                    min,
                    max,
                    boxes,
                    part,
                } => {
                    // The triangles go after the pins.
                    let first =
                        (self.cones.len() + self.segments.len() + self.pins.len()) as u32 + first;
                    (r[0], r[1], r[2], r[3]) = (19.0, part as f32, first as f32, count as f32);
                    v3(&mut r, 4, min);
                    v3(&mut r, 8, max);
                    r[12] = (first_box + boxes) as f32;
                }
                Op::Grid { field, at, part } => {
                    let first: usize = self.fields[..field as usize]
                        .iter()
                        .map(|f| f.values().len().div_ceil(FIELD_BLOCK))
                        .sum();
                    let field = &self.fields[field as usize];
                    (r[0], r[1]) = (22.0, part as f32);
                    (r[2], r[3]) = (first as f32, field.margin());
                    v3(&mut r, 4, Vec3A::from(field.origin()) + at);
                    r[7] = field.cell();
                    let [nx, ny, nz] = field.dims();
                    (r[8], r[9], r[10]) = (nx as f32, ny as f32, nz as f32);
                    (r[11], r[12]) = field.packing();
                }
                Op::Blend { k } => (r[0], r[2]) = (5.0, k),
                Op::BlendAt {
                    k,
                    at,
                    radius,
                    mirrored,
                } => {
                    (r[0], r[2], r[3], r[7]) = (17.0, k, f32::from(u8::from(mirrored)), radius);
                    v3(&mut r, 4, at);
                }
                Op::BlendPoints {
                    k,
                    first,
                    count,
                    curve,
                } => {
                    // The pins go after the cones and the segments.
                    let first = self.cones.len() as u32 + self.segments.len() as u32 + first;
                    (r[0], r[2]) = (18.0, k);
                    (r[4], r[5]) = (first as f32, count as f32);
                    (r[6], r[7]) = (curve.base, curve.round);
                    (r[8], r[9]) = (curve.floor, curve.floor_soft);
                    (r[10], r[11]) = (curve.top, curve.top_soft);
                }
                Op::Carve { k } => (r[0], r[2]) = (6.0, k),
                Op::FlatBase { y } => (r[0], r[2]) = (7.0, y),
                Op::Hollow { wall } => (r[0], r[2]) = (8.0, wall),
                Op::Offset { by, paint } => {
                    (r[0], r[1], r[2]) = (23.0, paint.map_or(-1.0, f32::from), by);
                }
                Op::Keep => r[0] = 24.0,
                Op::Push { local, len, warp } => {
                    let (code, s1, w) = match warp {
                        Warp::Twist { angle } => (9.0, angle, 0.0),
                        Warp::Bend { angle } => (10.0, angle, 0.0),
                        Warp::Taper { from, to } => (11.0, from, to),
                        Warp::Grab { by } => (20.0, by, 0.0),
                    };
                    (r[0], r[2], r[3], r[7]) = (code, len, s1, w);
                    v3(&mut r, 4, local.origin);
                    v3(&mut r, 8, local.x);
                    v3(&mut r, 12, local.y);
                }
                Op::Mask { grow, inv_fade } => (r[0], r[2], r[3]) = (21.0, grow, inv_fade),
                Op::Smooth {
                    from,
                    along,
                    inv_len2,
                    radius,
                    step,
                } => {
                    (r[0], r[2], r[3], r[11]) = (26.0, radius, step, inv_len2);
                    v3(&mut r, 4, from);
                    v3(&mut r, 8, along);
                }
                Op::Smoothed => r[0] = 27.0,
                Op::PushMirror => r[0] = 12.0,
                Op::Pop => r[0] = 13.0,
                Op::Brush {
                    brush,
                    first,
                    count,
                    from,
                    to,
                    inv_fade,
                    radius,
                    amount,
                    normal,
                } => {
                    // The shader tells a soft falloff from a pointed one by
                    // the part slot, which a brush does not use.
                    (r[0], r[1]) = match brush {
                        Brush::Flatten => (15.0, 0.0),
                        Brush::Inflate => (14.0, 0.0),
                        Brush::Pinch | Brush::Crease => (14.0, 1.0),
                        Brush::Layer => (14.0, 2.0),
                    };
                    (r[2], r[3]) = (radius, amount);
                    // The segments go after the cones, in the same list.
                    (r[4], r[5]) = ((self.cones.len() as u32 + first) as f32, count as f32);
                    v3(&mut r, 8, from);
                    // A stroke has no use for the normal: its other end goes
                    // there.
                    if brush == Brush::Flatten {
                        v3(&mut r, 12, normal);
                    } else {
                        v3(&mut r, 12, to);
                        r[11] = inv_fade;
                    }
                }
                Op::Noise {
                    inv_scale,
                    amp,
                    seed,
                    pattern,
                    along,
                } => {
                    (r[0], r[2], r[3], r[4]) = (16.0, inv_scale, amp, seed as f32);
                    r[5] = match pattern {
                        Pattern::Fine => 0.0,
                        Pattern::Cells => 1.0,
                        Pattern::Bumps => 2.0,
                        Pattern::Stripes => 3.0,
                        Pattern::Scales => 4.0,
                    };
                    v3(&mut r, 8, along);
                }
            }
            ops.extend_from_slice(&r);
        }
        let segments = self.segments.iter().flat_map(|s| {
            let (a, b) = (s.from.to_array(), s.along.to_array());
            [
                a[0], a[1], a[2], s.inv_len2, b[0], b[1], b[2], 0.0, 0.0, 0.0, 0.0, 0.0,
            ]
        });
        let pins = self.pins.iter().flat_map(|(p, weight)| {
            let mut record = [0.0; 12];
            record[..3].copy_from_slice(&p.to_array());
            record[3] = *weight;
            record
        });
        let boxes = self.boxes.iter().flat_map(|(min, max)| {
            let mut record = [0.0; 12];
            record[..3].copy_from_slice(&min.to_array());
            record[4..7].copy_from_slice(&max.to_array());
            record
        });
        Bytecode {
            slack: (1.25 * self.max_k + self.moved + self.reach) / self.min_scale,
            min_scale: self.min_scale,
            ops,
            fields: self.fields.clone(),
            cones: self
                .cones
                .iter()
                .flat_map(Cone::numbers)
                .chain(segments)
                .chain(pins)
                .chain(self.tris.iter().flat_map(Tri::numbers))
                .chain(boxes)
                .collect(),
        }
    }

    /// Box that contains the whole surface.
    pub fn bounds(&self) -> Aabb {
        self.bounds
    }

    /// Fraction of the returned distance that is safe to advance along a ray.
    /// `1.0` when every primitive is an exact distance; lower when some are
    /// estimates that can overshoot, or when a warp stretches space. Brushes
    /// and relief are not counted here: see [`Program::moved`].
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

    /// The part with the largest share at `p`: the one whose colour leads
    /// what [`Program::mix`] gives there. `None` for an empty program.
    pub fn leading_part(&self, p: Vec3A) -> Option<PartId> {
        (!self.is_empty()).then(|| self.sample(p).part)
    }

    /// Blends one value per part (a colour, say) the same way the surface is
    /// blended at `p`: inside a fillet the values of both sides mix smoothly,
    /// away from it the value is the one of the closest part.
    /// Whether some shape of the program is a field read from a grid.
    pub fn has_field(&self) -> bool {
        !self.fields.is_empty()
    }

    /// The fields read from a grid that the program has.
    pub fn fields(&self) -> &[Arc<Field>] {
        &self.fields
    }

    /// Every grid the program reads, with where it is put: the field reads
    /// the point less that.
    pub fn grids(&self) -> Vec<(&Arc<Field>, Vec3A)> {
        self.ops
            .iter()
            .filter_map(|op| match op {
                Op::Grid { field, at, .. } => Some((&self.fields[*field as usize], *at)),
                _ => None,
            })
            .collect()
    }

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
        let far = (band + 1.25 * self.max_k + self.moved + self.reach) / self.min_scale;
        let mut p = p;
        // The point and the scale of distances before each open warp, and
        // how far the point is from what the warp moves.
        let mut warps = [(Vec3A::ZERO, 1.0f32, (0.0f32, 0.0f32, 0.0f32)); MAX_WARPS];
        // How much of the next brush or relief its mask lets through.
        let mut weight = 1.0f32;
        let mut open = 0;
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
        // For each open smooth: where it starts in the program, the point it
        // is at, how much of it there is there and its step; then how many
        // times what it averages ran, the sum of what it gave, and what it
        // gave at the point itself.
        let mut smooths = [(
            0usize,
            Vec3A::ZERO,
            0.0f32,
            0.0f32,
            0usize,
            0.0f32,
            (0.0f32, zero),
        ); MAX_SMOOTHS];
        let mut smoothing = 0;
        let mut at = 0;
        while at < self.ops.len() {
            let op = &self.ops[at];
            at += 1;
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
                Op::Box {
                    center,
                    inner,
                    round,
                    part,
                } => {
                    stack[top] = (ops::rounded_box(p, center, inner, round), leaf(part));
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
                    boxes,
                    part,
                } => {
                    // Distance to the box of the sweep: a lower bound of the
                    // distance to the sweep itself.
                    let outside = (min - p).max(p - max).max(Vec3A::ZERO).length();
                    let distance = if outside > far {
                        outside
                    } else {
                        // The same for each group of cones: one whose box is
                        // farther than the nearest cone so far cannot be the
                        // nearest. A lock of many strands is mostly skipped.
                        let cones = &self.cones[first as usize..(first + count) as usize];
                        let boxes = &self.boxes[boxes as usize..];
                        let mut nearest = f32::MAX;
                        for (group, (min, max)) in cones.chunks(GROUP).zip(boxes) {
                            let outside = (*min - p).max(p - *max).max(Vec3A::ZERO).length();
                            if outside > 0.0 && outside >= nearest {
                                continue;
                            }
                            // Farther than matters, its box will do.
                            if outside > far {
                                nearest = nearest.min(outside);
                                continue;
                            }
                            for cone in group {
                                nearest = nearest.min(cone.distance(p));
                            }
                        }
                        nearest
                    };
                    stack[top] = (distance, leaf(part));
                    top += 1;
                }
                Op::Shell {
                    first,
                    count,
                    min,
                    max,
                    boxes,
                    part,
                } => {
                    // As a sweep: the box when far, and a group of triangles
                    // only when its box is nearer than the nearest so far.
                    let outside = (min - p).max(p - max).max(Vec3A::ZERO).length();
                    let distance = if outside > far {
                        outside
                    } else {
                        let tris = &self.tris[first as usize..(first + count) as usize];
                        let boxes = &self.boxes[boxes as usize..];
                        let mut nearest = f32::MAX;
                        for (group, (min, max)) in tris.chunks(GROUP).zip(boxes) {
                            let outside = (*min - p).max(p - *max).max(Vec3A::ZERO).length();
                            if outside > 0.0 && outside >= nearest {
                                continue;
                            }
                            // Farther than matters, its box will do.
                            if outside > far {
                                nearest = nearest.min(outside);
                                continue;
                            }
                            for tri in group {
                                nearest = nearest.min(tri.distance(p));
                            }
                        }
                        nearest
                    };
                    stack[top] = (distance, leaf(part));
                    top += 1;
                }
                Op::Grid { field, at, part } => {
                    stack[top] = (self.fields[field as usize].eval(p - at), leaf(part));
                    top += 1;
                }
                Op::Blend { .. } | Op::BlendAt { .. } | Op::BlendPoints { .. } => {
                    let (b, a) = (stack[top - 1], stack[top - 2]);
                    top -= 1;
                    let (near, far) = if a.0 <= b.0 { (a, b) } else { (b, a) };
                    let k = match *op {
                        Op::Blend { k } => k,
                        Op::BlendAt {
                            k,
                            at,
                            radius,
                            mirrored,
                        } if far.0 - near.0 < k.abs() => k * ops::spot(p, at, radius, mirrored),
                        Op::BlendPoints {
                            k,
                            first,
                            count,
                            curve,
                        } if far.0 - near.0 < k => {
                            curve.at(p, &self.pins[first as usize..(first + count) as usize])
                        }
                        _ => 0.0,
                    };
                    stack[top - 1] = (
                        ops::join(a.0, b.0, k),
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
                Op::Offset { by, paint } => {
                    stack[top - 1].0 -= by;
                    if let Some(part) = paint {
                        stack[top - 1].1 = leaf(part);
                    }
                }
                Op::Keep => {
                    top -= 1;
                    stack[top - 1].0 = stack[top - 1].0.max(stack[top].0);
                }
                Op::Push { local, len, warp } => {
                    let at = local.to_local(p);
                    let (q, scale) = warp.inverse(at, len);
                    warps[open] = (p, scale, warp.slack(at, q, len, scale));
                    open += 1;
                    p = local.to_world(q);
                }
                Op::PushMirror => {
                    warps[open] = (p, 1.0, (0.0, 0.0, 0.0));
                    open += 1;
                    p.x = -p.x;
                }
                Op::Pop => {
                    open -= 1;
                    let (before, scale, (free, squeeze, grows)) = warps[open];
                    p = before;
                    let d = &mut stack[top - 1].0;
                    // Nothing moved within `free` of here: that much of the
                    // distance read is true. The rest is squeezed as it is
                    // here, and more the further it goes, up to the most the
                    // warp does.
                    let near = d.abs().min(free);
                    let rest = d.abs() - near;
                    let squeeze = (squeeze + grows * rest).min(1.0 - scale);
                    *d = (near + rest * (1.0 - squeeze)).copysign(*d);
                }
                Op::Smooth {
                    from,
                    along,
                    inv_len2,
                    radius,
                    step,
                } => {
                    let pa = p - from;
                    let t = (pa.dot(along) * inv_len2).clamp(0.0, 1.0);
                    let t = ((pa - along * t).length() / radius).min(1.0);
                    let whole = (1.0 - t * t) * (1.0 - t * t);
                    smooths[smoothing] = (at, p, whole, step, 0, 0.0, (0.0, zero));
                    smoothing += 1;
                }
                Op::Smoothed => {
                    let s = &mut smooths[smoothing - 1];
                    let here = stack[top - 1];
                    // Away from the stroke, what ran once is the answer.
                    if s.2 <= 0.0 {
                        smoothing -= 1;
                        continue;
                    }
                    // Too far from the surface for the average to matter: it
                    // is within a step of this, which cannot change the sign.
                    if s.4 == 0 && here.0.abs() > far {
                        stack[top - 1].0 -= s.3.copysign(here.0);
                        smoothing -= 1;
                        continue;
                    }
                    if s.4 == 0 {
                        s.6 = here;
                    }
                    s.5 += here.0;
                    s.4 += 1;
                    if s.4 <= 6 {
                        let axis = (s.4 - 1) / 2;
                        let side = if s.4 % 2 == 1 { s.3 } else { -s.3 };
                        let mut around = s.1;
                        around[axis] += side;
                        p = around;
                        top -= 1;
                        at = s.0;
                    } else {
                        p = s.1;
                        stack[top - 1] = (s.6 .0 + s.2 * (s.5 / 7.0 - s.6 .0), s.6 .1);
                        smoothing -= 1;
                    }
                }
                Op::Mask { grow, inv_fade } => {
                    top -= 1;
                    let e = ((stack[top].0 - grow) * inv_fade).clamp(0.0, 1.0);
                    weight = 1.0 - e * e * (3.0 - 2.0 * e);
                }
                Op::Brush {
                    brush,
                    first,
                    count,
                    from,
                    to,
                    inv_fade,
                    radius,
                    amount,
                    normal,
                } => {
                    let pa = p - from;
                    let d = &mut stack[top - 1].0;
                    if brush == Brush::Flatten {
                        // A disc on the plane, fading out a little above it.
                        let above = pa.dot(normal);
                        let t = (pa - normal * above).length() / radius;
                        let high = (above / radius - 1.0) * 2.0;
                        if t < 1.0 && high < 1.0 {
                            let high = high.max(0.0);
                            let fade = 1.0 - high * high * (3.0 - 2.0 * high);
                            let soft = (1.0 - t * t) * (1.0 - t * t) * fade;
                            *d += weight * soft * (d.max(above + amount) - *d);
                        }
                    } else {
                        let nearest = self.segments[first as usize..(first + count) as usize]
                            .iter()
                            .fold(f32::MAX, |nearest, s| {
                                let pa = p - s.from;
                                let on = s.along * (pa.dot(s.along) * s.inv_len2).clamp(0.0, 1.0);
                                nearest.min((pa - on).length_squared())
                            });
                        let t = nearest.sqrt() / radius;
                        if t < 1.0 {
                            // Round at the stroke for a bump, pointed for a
                            // ridge or a groove, flat with a soft edge for a
                            // band.
                            let shape = match brush {
                                Brush::Inflate => (1.0 - t * t).powi(2),
                                Brush::Layer => {
                                    let e = ((t - LAYER_TOP) / (1.0 - LAYER_TOP)).max(0.0);
                                    1.0 - e * e * (3.0 - 2.0 * e)
                                }
                                _ => (1.0 - t).powi(2),
                            };
                            let whole = if inv_fade > 0.0 {
                                let (begin, end) = (
                                    &self.segments[first as usize],
                                    &self.segments[(first + count - 1) as usize],
                                );
                                let reach = 1.2 * radius.max(1.0 / inv_fade);
                                let a = stroke_end(
                                    pa,
                                    begin.along * begin.inv_len2.sqrt(),
                                    inv_fade,
                                    reach,
                                );
                                let b = stroke_end(
                                    p - to,
                                    -end.along * end.inv_len2.sqrt(),
                                    inv_fade,
                                    reach,
                                );
                                a.min(b)
                            } else {
                                1.0
                            };
                            *d += weight * amount * shape * whole;
                        }
                    }
                    weight = 1.0;
                }
                Op::Noise {
                    inv_scale,
                    amp,
                    seed,
                    pattern,
                    along,
                } => {
                    let d = &mut stack[top - 1].0;
                    // Too far for the relief to matter, or to change the sign.
                    if d.abs() <= far {
                        *d += weight * amp * ops::relief(pattern, p * inv_scale, along, seed);
                    } else {
                        *d -= amp.abs().copysign(*d);
                    }
                    weight = 1.0;
                }
            }
        }
        stack[0]
    }

    /// The mask of the brush or relief that comes next, which moves the
    /// surface by `grow` at most: whole up to there outside the mask, so that
    /// a mask that ends at the surface does not cut what was raised.
    fn mask(&mut self, within: &Option<Mask>, grow: f32) {
        if let Some(mask) = within {
            self.emit(&mask.shape);
            self.ops.push(Op::Mask {
                grow,
                inv_fade: 1.0 / mask.fade,
            });
            self.reach = self.reach.max(grow + mask.fade);
        }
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
            Node::Box {
                center,
                half,
                round,
                part,
            } => self.ops.push(Op::Box {
                center: Vec3A::from(*center),
                inner: Vec3A::from(*half - Vec3::splat(*round)),
                round: *round,
                part: *part,
            }),
            Node::Capsule { a, b, ra, rb, part } => self.ops.push(Op::Cone {
                cone: Cone::new(*a, *b, *ra, *rb),
                part: *part,
            }),
            Node::Sweep {
                points,
                strands,
                part,
            } => {
                let first = self.cones.len() as u32;
                for (i, pair) in points.windows(2).enumerate() {
                    // No cone from the end of a strand to the start of the next.
                    if strands.contains(&(i as u32 + 1)) {
                        continue;
                    }
                    self.cones
                        .push(Cone::new(pair[0].0, pair[1].0, pair[0].1, pair[1].1));
                }
                let bounds = node.bounds();
                let boxes = self.boxes.len() as u32;
                for group in self.cones[first as usize..].chunks(GROUP) {
                    let around = |cone: &Cone| {
                        let b = cone.a + cone.axis * cone.len;
                        let (ra, rb) = (Vec3A::splat(cone.ra), Vec3A::splat(cone.rb));
                        ((cone.a - ra).min(b - rb), (cone.a + ra).max(b + rb))
                    };
                    let all = group.iter().map(around);
                    self.boxes.push(
                        all.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
                            .expect("a group has a cone"),
                    );
                }
                self.ops.push(Op::Sweep {
                    first,
                    boxes,
                    count: self.cones.len() as u32 - first,
                    min: bounds.min.into(),
                    max: bounds.max.into(),
                    part: *part,
                });
            }
            Node::Shell { triangles, part } => {
                let first = self.tris.len() as u32;
                self.tris.extend(triangles.iter().map(|corners| Tri {
                    corners: corners.map(|(p, _)| Vec3A::from(p)),
                    radii: corners.map(|(_, r)| r),
                }));
                let bounds = node.bounds();
                let boxes = self.boxes.len() as u32;
                for group in self.tris[first as usize..].chunks(GROUP) {
                    let all = group.iter().map(Tri::around);
                    self.boxes.push(
                        all.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
                            .expect("a group has a triangle"),
                    );
                }
                self.ops.push(Op::Shell {
                    first,
                    boxes,
                    count: self.tris.len() as u32 - first,
                    min: bounds.min.into(),
                    max: bounds.max.into(),
                    part: *part,
                });
            }
            Node::Grid { field, at, part } => {
                // The same field in two places of the tree is kept once.
                let known = self.fields.iter().position(|f| Arc::ptr_eq(f, field));
                let index = known.unwrap_or_else(|| {
                    self.fields.push(field.clone());
                    self.fields.len() - 1
                });
                self.ops.push(Op::Grid {
                    field: index as u32,
                    at: (*at).into(),
                    part: *part,
                });
            }
            Node::Blend { a, b, k, soft } => {
                // Emitting the deeper side first keeps the stack shallow (a
                // chain of any length needs two slots).
                if a.depth() >= b.depth() {
                    self.emit(a);
                    self.emit(b);
                } else {
                    self.emit(b);
                    self.emit(a);
                }
                self.max_k = self.max_k.max(k.abs());
                self.ops.push(match soft {
                    Soft::Everywhere => Op::Blend { k: *k },
                    Soft::At(Spot { at, r, mirrored }) => Op::BlendAt {
                        k: *k,
                        at: (*at).into(),
                        radius: *r,
                        mirrored: *mirrored,
                    },
                    Soft::Points(points) => {
                        let fillet = Fillet::fit(points);
                        let first = self.pins.len() as u32;
                        self.pins.extend(fillet.pins);
                        Op::BlendPoints {
                            k: *k,
                            first,
                            count: points.len() as u32,
                            curve: fillet.curve,
                        }
                    }
                });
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
            Node::Offset { a, by, paint } => {
                self.emit(a);
                self.ops.push(Op::Offset {
                    by: *by,
                    paint: *paint,
                });
            }
            Node::Keep { a, b } => {
                self.emit(a);
                self.emit(b);
                self.ops.push(Op::Keep);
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
                match *warp {
                    Warp::Taper { from, to } => {
                        self.min_scale = self.min_scale.min(from.min(to));
                    }
                    Warp::Grab { .. } => {
                        let scale = warp.inverse(Vec3A::ZERO, *len).1;
                        self.min_scale = self.min_scale.min(scale);
                    }
                    _ => {}
                }
                self.ops.push(Op::Push {
                    local,
                    len: *len,
                    warp: *warp,
                });
                self.emit(a);
                self.ops.push(Op::Pop);
            }
            Node::MirrorX { a } => {
                self.ops.push(Op::PushMirror);
                self.emit(a);
                self.ops.push(Op::Pop);
            }
            Node::Brush {
                a,
                brush,
                points,
                radius,
                amount,
                normal,
                fade,
                within,
            } => {
                self.emit(a);
                self.mask(within, push(*brush, *amount, *radius).abs());
                let first = self.segments.len() as u32;
                let segment = |from: Vec3, to: Vec3| {
                    let along = Vec3A::from(to - from);
                    let len2 = along.length_squared();
                    Segment {
                        from: from.into(),
                        along,
                        inv_len2: if len2 > 1e-12 { 1.0 / len2 } else { 0.0 },
                    }
                };
                if points.len() == 1 {
                    self.segments.push(segment(points[0], points[0]));
                }
                self.segments
                    .extend(points.windows(2).map(|w| segment(w[0], w[1])));
                let fades = points.len() > 1 && *fade > 0.0;
                let amount = push(*brush, *amount, *radius);
                self.ops.push(Op::Brush {
                    brush: *brush,
                    first,
                    count: self.segments.len() as u32 - first,
                    from: points[0].into(),
                    to: points[points.len() - 1].into(),
                    inv_fade: if fades { 1.0 / fade } else { 0.0 },
                    radius: *radius,
                    amount,
                    normal: (*normal).into(),
                });
            }
            Node::Smooth {
                a,
                from,
                to,
                radius,
                step,
            } => {
                let along = Vec3A::from(*to - *from);
                let len2 = along.length_squared();
                self.ops.push(Op::Smooth {
                    from: (*from).into(),
                    along,
                    inv_len2: if len2 > 0.0 { 1.0 / len2 } else { 0.0 },
                    radius: *radius,
                    step: *step,
                });
                self.emit(a);
                self.ops.push(Op::Smoothed);
            }
            Node::Noise {
                a,
                scale,
                amp,
                seed,
                pattern,
                along,
                within,
            } => {
                self.emit(a);
                self.mask(within, amp.abs());
                self.ops.push(Op::Noise {
                    inv_scale: 1.0 / scale,
                    amp: *amp,
                    seed: *seed,
                    pattern: *pattern,
                    along: (*along).into(),
                });
            }
        }
    }
}

/// How much faster than the distance the field of `node` can change: one for
/// exact distances, more under a warp, which moves its point faster than the
/// point it is given. Warps inside each other multiply; side by side, the
/// worst one counts.
fn stretch(node: &Node) -> f32 {
    match node {
        // What a grid reads between its samples is off by a length, which
        // is counted with what the brushes move: see `moved`.
        Node::Sphere { .. }
        | Node::Box { .. }
        | Node::Capsule { .. }
        | Node::Sweep { .. }
        | Node::Grid { .. } => 1.0,
        // The radius of a shell changes from corner to corner, and the field
        // with it: by as much as its steepest edge.
        Node::Shell { triangles, .. } => {
            let steepest = triangles
                .iter()
                .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
                .filter_map(|(a, b)| {
                    let len = (b.0 - a.0).length();
                    (len > 1e-6).then(|| (b.1 - a.1).abs() / len)
                })
                .fold(0.0, f32::max);
            1.0 + steepest.min(4.0)
        }
        // An estimate that can be this much over the distance.
        Node::Ellipsoid { .. } => 1.0 / 0.7,
        Node::Blend { a, b, k, soft } => {
            // A fillet that changes with the place also moves the field. That
            // of a spot changes by at most 3 of its `k` per radius, a sixth of
            // which reaches the field.
            let fade = match soft {
                Soft::Everywhere => 0.0,
                Soft::At(s) => 0.5 * k.abs() / s.r,
                Soft::Points(points) => Fillet::fit(points).fade(),
            };
            stretch(a).max(stretch(b)) + fade
        }
        Node::Carve { a, b, .. } | Node::Keep { a, b } => stretch(a).max(stretch(b)),
        Node::FlatBase { a, .. }
        | Node::Hollow { a, .. }
        | Node::Offset { a, .. }
        | Node::MirrorX { a }
        | Node::Brush { a, .. }
        | Node::Smooth { a, .. }
        | Node::Noise { a, .. } => stretch(a),
        Node::Warp {
            a,
            warp,
            origin,
            axis,
            side,
            len,
        } => {
            let local = Local::new(*origin, *axis, *side);
            // How far the shape reaches from the axis, and towards the side.
            let reach = a
                .bounds()
                .corners()
                .iter()
                .map(|c| local.to_local((*c).into()))
                .fold(Vec3A::ZERO, |reach, q| {
                    reach.max(Vec3A::new(q.x.hypot(q.z), q.x, 0.0))
                });
            let own = match *warp {
                Warp::Twist { angle } => (1.0 + (angle * reach.x / len).powi(2)).sqrt(),
                Warp::Bend { angle } => {
                    let radius = len / angle;
                    radius / (radius - reach.y).max(0.25 * radius)
                }
                Warp::Taper { from, to } => {
                    (1.0 + ((to - from) * reach.x / (len * from.min(to))).powi(2)).sqrt()
                }
                // The distance is already scaled where the shape is squeezed.
                Warp::Grab { .. } => 1.0,
            };
            own * stretch(a)
        }
    }
}

/// How much of a stroke there is near one of its ends, from 0 to 1. `q` is
/// measured from that end and `into` points along the stroke, away from it:
/// the stroke grows from nothing at the end to whole `1 / inv_fade` further
/// in. Far from the end it is whole whatever the side, so that a stroke that
/// curls back behind its own start is not cut there.
fn stroke_end(q: Vec3A, into: Vec3A, inv_fade: f32, reach: f32) -> f32 {
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    smooth(q.dot(into) * inv_fade).max(smooth(q.length() / reach - 1.0))
}

/// What a brush adds to the distance at its stroke: positive pushes the
/// surface in. The falloff is measured from where the surface ends up, so the
/// push is that much stronger than `amount` for the surface to move by
/// `amount` there.
fn push(brush: Brush, amount: f32, radius: f32) -> f32 {
    let ratio = (amount.abs() / radius).min(0.4);
    match brush {
        Brush::Inflate => -amount / (1.0 - ratio * ratio).powi(2),
        Brush::Pinch => -amount / (1.0 - ratio).powi(2),
        Brush::Crease => amount / (1.0 - ratio).powi(2),
        Brush::Flatten => amount,
        // The top is flat: it moves by the amount, no more.
        Brush::Layer => -amount,
    }
}

/// How far from the field of its primitives the field of `node` can be:
/// what its brushes, its relief and its grooves add, one on top of the other.
fn moved(node: &Node) -> f32 {
    match node {
        // A groove takes off a sixth of its width, like a brush.
        Node::Blend { a, b, k, soft } => {
            let groove = match soft {
                Soft::Points(points) => {
                    REACH * points.iter().fold(0.0f32, |groove, p| groove.max(-p.1))
                }
                _ => (-k).max(0.0),
            };
            moved(a).max(moved(b)) + groove / 6.0
        }
        Node::Carve { a, b, .. } | Node::Keep { a, b } => moved(a).max(moved(b)),
        // A surface moved out is that much nearer than its primitives say.
        Node::Offset { a, by, .. } => moved(a) + by.abs(),
        Node::FlatBase { a, .. }
        | Node::Hollow { a, .. }
        | Node::MirrorX { a }
        | Node::Warp { a, .. } => moved(a),
        Node::Brush {
            a,
            brush,
            radius,
            amount,
            ..
        } => moved(a) + push(*brush, *amount, *radius).abs(),
        Node::Noise { a, amp, .. } => moved(a) + amp.abs(),
        // The average is within a step of the field, and reads it a step
        // away.
        Node::Smooth { a, step, .. } => moved(a) + 2.0 * step,
        Node::Grid { field, .. } => field.slack(),
        _ => 0.0,
    }
}
