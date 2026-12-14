//! Distance functions of the primitives and the smooth boolean operators.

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
#[inline]
pub fn ellipsoid(p: Vec3A, center: Vec3A, inv_radii: Vec3A, min_radius: f32) -> f32 {
    let q = p - center;
    let k0 = (q * inv_radii).length();
    let k1 = (q * inv_radii * inv_radii).length();
    if k1 < 1e-12 {
        -min_radius
    } else {
        k0 * (k0 - 1.0) / k1
    }
}

/// Polynomial smooth minimum: the smooth union of two distances.
///
/// `k` is the width of the blend, in the same units as the distances. With
/// `k == 0` it is exactly `min`. The result is never above `min(a, b)` and at
/// most `k / 4` below it.
#[inline]
pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// Smooth maximum, the dual of [`smin`]. Base of the smooth intersection and
/// of the smooth subtraction.
#[inline]
pub fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}
