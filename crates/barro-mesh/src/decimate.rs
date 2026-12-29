//! Thinning a mesh: fewer triangles where the surface is flat, without
//! leaving needles.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::Mesh;

/// A quadric: the sum of the squared distances to a set of planes, as the ten
/// numbers of a symmetric 4x4 matrix.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);

impl Quadric {
    /// The squared distance to the plane `n . p + d = 0`, times `weight`.
    fn plane(n: [f64; 3], d: f64, weight: f64) -> Quadric {
        let [a, b, c] = n;
        Quadric(
            [
                a * a,
                a * b,
                a * c,
                a * d,
                b * b,
                b * c,
                b * d,
                c * c,
                c * d,
                d * d,
            ]
            .map(|v| v * weight),
        )
    }

    fn add(&mut self, other: &Quadric) {
        for (a, b) in self.0.iter_mut().zip(other.0) {
            *a += b;
        }
    }

    fn error(&self, p: [f64; 3]) -> f64 {
        let q = &self.0;
        let [x, y, z] = p;
        q[0] * x * x
            + 2.0 * q[1] * x * y
            + 2.0 * q[2] * x * z
            + 2.0 * q[3] * x
            + q[4] * y * y
            + 2.0 * q[5] * y * z
            + 2.0 * q[6] * y
            + q[7] * z * z
            + 2.0 * q[8] * z
            + q[9]
    }

    /// The point with the least error, when the planes pin one down.
    fn best(&self) -> Option<[f64; 3]> {
        let q = &self.0;
        let (a, b, c, d, e, f) = (q[0], q[1], q[2], q[4], q[5], q[7]);
        let det = a * (d * f - e * e) - b * (b * f - e * c) + c * (b * e - d * c);
        let scale = a.abs().max(d.abs()).max(f.abs());
        if det.abs() <= 1e-9 * scale * scale * scale {
            return None;
        }
        let (r0, r1, r2) = (-q[3], -q[6], -q[8]);
        Some([
            (r0 * (d * f - e * e) - b * (r1 * f - e * r2) + c * (r1 * e - d * r2)) / det,
            (a * (r1 * f - e * r2) - r0 * (b * f - e * c) + c * (b * r2 - r1 * c)) / det,
            (a * (d * r2 - r1 * e) - b * (b * r2 - r1 * c) + r0 * (b * e - d * c)) / det,
        ])
    }
}

/// A collapse waiting in the queue: the cheapest comes out first.
struct Candidate {
    cost: f64,
    a: u32,
    b: u32,
    /// How many times each end had changed when this was costed.
    stamps: (u32, u32),
    to: [f64; 3],
}

impl PartialEq for Candidate {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Candidate {}
impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| (other.a, other.b).cmp(&(self.a, self.b)))
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn shape_of(positions: &[[f64; 3]], face: [u32; 3]) -> f64 {
    let [p, q, r] = face.map(|v| positions[v as usize]);
    shape(p, q, r)
}

struct Work {
    positions: Vec<[f64; 3]>,
    quadrics: Vec<Quadric>,
    faces: Vec<[u32; 3]>,
    alive: Vec<bool>,
    /// Faces around each vertex.
    around: Vec<Vec<u32>>,
    stamps: Vec<u32>,
    queue: BinaryHeap<Candidate>,
    /// What a needle costs, as the square of a distance: see [`Work::needles`].
    shape: f64,
}

/// How far a triangle is from a well shaped one, times its area: zero down
/// to [`FAIR`], and growing with the square of its longest edge for a needle.
fn needle(p: [f64; 3], q: [f64; 3], r: [f64; 3]) -> f64 {
    let (u, v, w) = (sub(q, p), sub(r, p), sub(r, q));
    let n = cross(u, v);
    let area = 0.5 * dot(n, n).sqrt();
    let edges = dot(u, u) + dot(v, v) + dot(w, w);
    (edges / (4.0 * 3f64.sqrt()) - area / FAIR).max(0.0)
}

/// The shape of a triangle that costs nothing, where 1 is an equilateral one
/// and 0 a needle (4 * sqrt(3) * area over the sum of the squared edges).
const FAIR: f64 = 0.5;

/// The deviation a needle is worth, as a share of the typical edge of the
/// mesh before thinning. Measured on tubes, a hand and two figures at 200
/// cells: 0.3 leaves under 1% of the triangles below a shape of 0.3, where
/// there were 4% to 30%, and the surface is a few hundredths of a cell
/// farther from the triangles.
const NEEDLE: f64 = 0.3;

/// How far the normals around an edge spread, as 1 minus the length of their
/// mean, from which the surface counts as fully curved: about one degree
/// between neighbouring faces. Under it a needle costs in proportion.
const CURVED: f64 = 1e-4;

/// A collapse may not leave a triangle with a shape under this, unless the
/// triangle was already that thin: a file with triangles of no area is one a
/// slicer has to repair.
const FLAT: f64 = 0.02;

/// The shape of a triangle, from 1 for an equilateral one to 0 for one with
/// no area.
fn shape(p: [f64; 3], q: [f64; 3], r: [f64; 3]) -> f64 {
    let (u, v, w) = (sub(q, p), sub(r, p), sub(r, q));
    let n = cross(u, v);
    let edges = dot(u, u) + dot(v, v) + dot(w, w);
    if edges <= 0.0 {
        return 0.0;
    }
    2.0 * 3f64.sqrt() * dot(n, n).sqrt() / edges
}

impl Work {
    fn normal(&self, face: [u32; 3]) -> [f64; 3] {
        let [a, b, c] = face.map(|v| self.positions[v as usize]);
        cross(sub(b, a), sub(c, a))
    }

    /// The vertices joined to `v` by an edge.
    fn neighbours(&self, v: u32) -> Vec<u32> {
        let mut found: Vec<u32> = self.around[v as usize]
            .iter()
            .flat_map(|f| self.faces[*f as usize])
            .filter(|w| *w != v)
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// How much worse the triangles around the edge `a`-`b` are shaped once
    /// both ends sit at `to`, where the surface curves. Never negative: a
    /// better shape is not paid for. On a flat area it is zero, since a thin
    /// triangle there is as good as any other.
    fn needles(&self, a: u32, b: u32, to: [f64; 3]) -> f64 {
        let mut worse = 0.0;
        // The normals of the faces around the edge, added up: as long as
        // their lengths together when they all point the same way.
        let (mut sum, mut lengths) = ([0.0; 3], 0.0);
        for (moved, other) in [(a, b), (b, a)] {
            for f in &self.around[moved as usize] {
                let face = self.faces[*f as usize];
                let [p, q, r] = face.map(|v| self.positions[v as usize]);
                let n = cross(sub(q, p), sub(r, p));
                if moved == a || !face.contains(&other) {
                    sum = [sum[0] + n[0], sum[1] + n[1], sum[2] + n[2]];
                    lengths += dot(n, n).sqrt();
                }
                if face.contains(&other) {
                    continue;
                }
                let [p2, q2, r2] = face.map(|v| {
                    if v == moved {
                        to
                    } else {
                        self.positions[v as usize]
                    }
                });
                worse += needle(p2, q2, r2) - needle(p, q, r);
            }
        }
        if lengths <= 0.0 {
            return 0.0;
        }
        let spread = 1.0 - dot(sum, sum).sqrt() / lengths;
        worse.max(0.0) * (spread / CURVED).clamp(0.0, 1.0)
    }

    fn consider(&mut self, a: u32, b: u32) {
        let (a, b) = (a.min(b), a.max(b));
        let mut q = self.quadrics[a as usize];
        q.add(&self.quadrics[b as usize]);
        let (pa, pb) = (self.positions[a as usize], self.positions[b as usize]);
        let middle = [0, 1, 2].map(|i| 0.5 * (pa[i] + pb[i]));
        // The best point of the quadric, unless it runs away from the edge.
        let reach = dot(sub(pb, pa), sub(pb, pa));
        let to = q
            .best()
            .filter(|p| dot(sub(*p, middle), sub(*p, middle)) <= 4.0 * reach)
            .unwrap_or_else(|| {
                [pa, pb, middle]
                    .into_iter()
                    .min_by(|x, y| q.error(*x).total_cmp(&q.error(*y)))
                    .unwrap()
            });
        let cost = q.error(to).max(0.0) + self.shape * self.needles(a, b, to);
        self.queue.push(Candidate {
            cost,
            a,
            b,
            stamps: (self.stamps[a as usize], self.stamps[b as usize]),
            to,
        });
    }

    /// Merges `b` into `a` at `to`, when that keeps the surface a clean
    /// closed one. Returns the faces removed.
    fn collapse(&mut self, a: u32, b: u32, to: [f64; 3]) -> usize {
        // The two ends may only share the corners of the faces on the edge:
        // anything else would pinch the surface.
        let shared: Vec<u32> = self.around[a as usize]
            .iter()
            .copied()
            .filter(|f| self.faces[*f as usize].contains(&b))
            .collect();
        let (na, nb) = (self.neighbours(a), self.neighbours(b));
        let common = na.iter().filter(|v| nb.binary_search(v).is_ok()).count();
        if shared.is_empty() || common != shared.len() {
            return 0;
        }
        // No face may flip or fold flat.
        for (moved, other) in [(a, b), (b, a)] {
            for f in &self.around[moved as usize] {
                let face = self.faces[*f as usize];
                if face.contains(&other) {
                    continue;
                }
                let before = self.normal(face);
                let [p, q, r] = face.map(|v| {
                    if v == moved {
                        to
                    } else {
                        self.positions[v as usize]
                    }
                });
                let after = cross(sub(q, p), sub(r, p));
                let (lb, la) = (dot(before, before).sqrt(), dot(after, after).sqrt());
                if la <= 1e-12 * lb.max(1e-300) || dot(before, after) < 0.3 * lb * la {
                    return 0;
                }
                let flat = shape(p, q, r);
                if flat < FLAT && flat < shape_of(&self.positions, face) {
                    return 0;
                }
            }
        }

        for f in &shared {
            self.alive[*f as usize] = false;
            for v in self.faces[*f as usize] {
                self.around[v as usize].retain(|g| g != f);
            }
        }
        let moved = std::mem::take(&mut self.around[b as usize]);
        for f in &moved {
            for v in &mut self.faces[*f as usize] {
                if *v == b {
                    *v = a;
                }
            }
        }
        self.around[a as usize].extend(moved);
        self.positions[a as usize] = to;
        let merged = self.quadrics[b as usize];
        self.quadrics[a as usize].add(&merged);
        self.stamps[a as usize] += 1;
        self.stamps[b as usize] += 1;
        for v in self.neighbours(a) {
            self.consider(a, v);
        }
        shared.len()
    }
}

/// A mesh with the shape of `mesh` and about `target` triangles: edges are
/// merged where that changes the surface the least (quadric error metrics),
/// so flat areas lose triangles first and creases keep theirs. A merge that
/// leaves long thin triangles costs more, so a tube is not thinned along its
/// length alone. A closed mesh stays closed. The result can have more triangles than `target` when no
/// other edge can go without folding the surface.
///
/// Normals and parts are the ones of the vertices that stay; call
/// [`Mesh::refit`] to take them from the field again.
pub fn decimate(mesh: &Mesh, target: usize) -> Mesh {
    let mut remaining = mesh.triangle_count();
    if remaining <= target {
        return mesh.clone();
    }
    let positions: Vec<[f64; 3]> = mesh.positions.iter().map(|p| p.map(|v| v as f64)).collect();
    let faces: Vec<[u32; 3]> = mesh.indices.as_chunks::<3>().0.to_vec();
    let mut work = Work {
        quadrics: vec![Quadric::default(); positions.len()],
        around: vec![Vec::new(); positions.len()],
        stamps: vec![0; positions.len()],
        alive: vec![true; faces.len()],
        queue: BinaryHeap::new(),
        shape: 0.0,
        positions,
        faces,
    };
    for f in 0..work.faces.len() {
        let face = work.faces[f];
        let n = work.normal(face);
        let area = dot(n, n).sqrt();
        if area > 0.0 {
            let n = n.map(|v| v / area);
            let d = -dot(n, work.positions[face[0] as usize]);
            let plane = Quadric::plane(n, d, area);
            for v in face {
                work.quadrics[v as usize].add(&plane);
            }
        }
        for v in face {
            work.around[v as usize].push(f as u32);
        }
    }
    // A needle is worth a deviation of a fraction of the edges of the mesh
    // as it came: along a tube, where nothing is lost by merging edges
    // lengthwise, triangles stay even until the budget asks for more.
    let surface: f64 = work
        .faces
        .iter()
        .map(|face| {
            let n = work.normal(*face);
            0.5 * dot(n, n).sqrt()
        })
        .sum();
    let edge = (surface / work.faces.len() as f64 * 4.0 / 3f64.sqrt()).sqrt();
    work.shape = (NEEDLE * edge) * (NEEDLE * edge);
    for f in 0..work.faces.len() {
        let [a, b, c] = work.faces[f];
        for (v, w) in [(a, b), (b, c), (c, a)] {
            if v < w {
                work.consider(v, w);
            }
        }
    }

    while remaining > target {
        let Some(next) = work.queue.pop() else {
            break;
        };
        let fresh = next.stamps == (work.stamps[next.a as usize], work.stamps[next.b as usize]);
        if fresh && !work.around[next.b as usize].is_empty() {
            remaining -= work.collapse(next.a, next.b, next.to);
        }
    }

    // What is left, with the vertices renumbered.
    let mut renumber = vec![u32::MAX; work.positions.len()];
    let mut out = Mesh::default();
    for (f, face) in work.faces.iter().enumerate() {
        if !work.alive[f] {
            continue;
        }
        for v in face {
            let old = *v as usize;
            if renumber[old] == u32::MAX {
                renumber[old] = out.positions.len() as u32;
                out.positions.push(work.positions[old].map(|c| c as f32));
                out.normals.push(mesh.normals[old]);
                out.parts.push(mesh.parts[old]);
            }
            out.indices.push(renumber[old]);
        }
    }
    out
}
