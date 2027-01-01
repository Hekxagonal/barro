//! Distance functions of the primitives and the smooth boolean operators.

use crate::Pattern;
use glam::Vec3A;

/// Exact distance to a sphere.
#[inline]
pub fn sphere(p: Vec3A, center: Vec3A, radius: f32) -> f32 {
    (p - center).length() - radius
}

/// Distance to an axis-aligned ellipsoid.
///
/// There is no closed form for the exact distance. This is the usual first-order
/// estimate `f / |grad f|`: the zero set and the sign are exact, and the value is
/// close to the true distance near the surface. It is *not* a strict lower bound,
/// so sphere tracing must take a shortened step (see `Program::step_scale`).
///
/// Deep inside a flat ellipsoid that estimate grows with the long radii, to
/// several times the distance. So inside it is held to the way out straight
/// along each axis, which the distance never passes: a ray that crosses the
/// inside of a shape carved out would otherwise step past the edge it left.
#[inline]
pub fn ellipsoid(p: Vec3A, center: Vec3A, inv_radii: Vec3A, min_radius: f32) -> f32 {
    let s = (p - center) * inv_radii;
    let k0 = s.length();
    let k1 = (s * inv_radii).length();
    if k1 < 1e-12 {
        return -min_radius;
    }
    let first = k0 * (k0 - 1.0) / k1;
    if k0 >= 1.0 {
        return first;
    }
    let squares = s * s;
    let others = Vec3A::splat(squares.element_sum()) - squares;
    let out = ((Vec3A::ONE - others).max(Vec3A::ZERO).powf(0.5) - s.abs()) / inv_radii;
    first.max(-out.min_element())
}

/// Exact distance to a box along the axes with round edges: `inner` is its
/// half-size less the radius `round` of the edges.
#[inline]
pub fn rounded_box(p: Vec3A, center: Vec3A, inner: Vec3A, round: f32) -> f32 {
    let q = (p - center).abs() - inner;
    q.max(Vec3A::ZERO).length() + q.max_element().min(0.0) - round
}

/// Polynomial smooth minimum: the smooth union of two distances.
///
/// `k` is the width of the blend, in the same units as the distances. With
/// `k == 0` it is exactly `min`. The result is never above `min(a, b)` and at
/// most `k / 6` below it.
///
/// The blend is cubic: where it ends, the curvature of the surface is the one
/// of the part alone. A quadratic one swells more and ends in a visible line.
#[inline]
pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * h * k / 6.0
}

/// The union of two distances with a curve of width `k` where they meet: a
/// fillet ([`smin`]) when `k` is positive, the same curve turned into the
/// shapes when it is negative, which leaves a groove between them. A groove
/// takes off `-k / 6` at most.
#[inline]
pub fn join(a: f32, b: f32, k: f32) -> f32 {
    if k < 0.0 {
        let hard = a.min(b);
        2.0 * hard - smin(a, b, -k)
    } else {
        smin(a, b, k)
    }
}

/// How much of a fillet there is at `p`, from 0 to 1: whole up to half of
/// `radius` from `at`, none from `radius` on. `mirrored` adds the same place on
/// the other side of X.
#[inline]
pub fn spot(p: Vec3A, at: Vec3A, radius: f32, mirrored: bool) -> f32 {
    let fade = |at: Vec3A| {
        let t = (2.0 - 2.0 * (p - at).length() / radius).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let here = fade(at);
    if mirrored {
        1.0 - (1.0 - here) * (1.0 - fade(Vec3A::new(-at.x, at.y, at.z)))
    } else {
        here
    }
}

/// Smooth maximum, the dual of [`smin`]. Base of the smooth intersection and
/// of the smooth subtraction.
#[inline]
pub fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

/// Mixes the corner of a lattice cell into 32 well-spread bits.
#[inline]
fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

/// Gradient noise (Perlin's): smooth, zero on the lattice points, between -1
/// and 1, with bumps about one unit wide. The same `seed` gives the same
/// relief. The viewer's shader computes the very same function.
pub fn noise(p: Vec3A, seed: u32) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let (x, y, z) = (cell.x as i32, cell.y as i32, cell.z as i32);
    // Dot product of the offset with one of twelve directions.
    let grad = |dx: i32, dy: i32, dz: i32| {
        let h = hash(x + dx, y + dy, z + dz, seed) & 15;
        let d = f - Vec3A::new(dx as f32, dy as f32, dz as f32);
        let u = if h < 8 { d.x } else { d.y };
        let v = if h < 4 {
            d.y
        } else if h == 12 || h == 14 {
            d.x
        } else {
            d.z
        };
        (if h & 1 == 0 { u } else { -u }) + (if h & 2 == 0 { v } else { -v })
    };
    let t = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = lerp(grad(0, 0, 0), grad(1, 0, 0), t.x);
    let x10 = lerp(grad(0, 1, 0), grad(1, 1, 0), t.x);
    let x01 = lerp(grad(0, 0, 1), grad(1, 0, 1), t.x);
    let x11 = lerp(grad(0, 1, 1), grad(1, 1, 1), t.x);
    lerp(lerp(x00, x10, t.y), lerp(x01, x11, t.y), t.z)
}

/// The nearest and the second nearest of the points scattered one per cell of
/// the lattice, and where the nearest is. `jitter` is how far from the middle
/// of its cell a point may be: 1 for anywhere in it.
fn scattered(p: Vec3A, seed: u32, jitter: f32) -> (f32, f32, Vec3A) {
    let cell = p.floor();
    let (x, y, z) = (cell.x as i32, cell.y as i32, cell.z as i32);
    let (mut first, mut second, mut site) = (f32::MAX, f32::MAX, p);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let h = hash(x + dx, y + dy, z + dz, seed);
                let spread = Vec3A::new(
                    (h & 1023) as f32,
                    ((h >> 10) & 1023) as f32,
                    ((h >> 20) & 1023) as f32,
                ) / 1023.0;
                let at = cell
                    + Vec3A::new(dx as f32, dy as f32, dz as f32)
                    + 0.5
                    + (spread - 0.5) * jitter;
                let d = (p - at).length();
                if d < first {
                    (second, first, site) = (first, d, at);
                } else if d < second {
                    second = d;
                }
            }
        }
    }
    (first, second, site)
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What a relief adds to the distance at `p`, for a pattern one unit wide
/// and one high: between -1, the surface one out, and 1, one in. The viewer's
/// shader computes the very same function.
pub fn relief(pattern: Pattern, p: Vec3A, along: Vec3A, seed: u32) -> f32 {
    match pattern {
        Pattern::Fine => noise(p, seed),
        Pattern::Stripes => -(std::f32::consts::TAU * p.dot(along)).cos(),
        // A groove where two plates meet.
        Pattern::Cells => {
            let (first, second, _) = scattered(p, seed, 1.0);
            1.0 - smoothstep(0.0, 0.3, second - first)
        }
        // A dome around each point.
        Pattern::Bumps => {
            let (first, _, _) = scattered(p, seed, 0.5);
            let t = (first / 0.42).min(1.0);
            -(1.0 - t * t) * (1.0 - t * t)
        }
        // A plate that rises towards `along` and drops to the next one.
        Pattern::Scales => {
            let (first, second, site) = scattered(p, seed, 0.6);
            let rise = ((p - site).dot(along) + 0.5).clamp(0.0, 1.0);
            -smoothstep(0.0, 0.25, second - first) * rise
        }
    }
}
