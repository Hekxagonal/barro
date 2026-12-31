//! Reads a mesh made elsewhere and turns it into a distance field.
//!
//! Everything in Barro reads a field; a mesh is not one. The triangles are
//! read (STL, OBJ or GLB), put at the size and the way up the scene wants,
//! and the distance to them is sampled once on a grid. The sign comes from
//! the winding number of the mesh, which also says what is inside a scan
//! with holes or a model made of shells that overlap.

use barro_sdf::{Field, Vec3, Vec3A};
use glam::{Mat4, Quat};
use rayon::prelude::*;

use crate::Mesh;

/// Most triangles a mesh to read may have.
pub const MOST_TRIANGLES: usize = 5_000_000;

/// Largest file that is read, in bytes.
pub const MOST_BYTES: u64 = 200 * 1024 * 1024;

/// Fewest and most cells along the longest side of a mesh.
pub const DETAIL: (u32, u32) = (32, 256);

/// Most samples of one field: a grid that would have more gets larger cells.
const MOST_SAMPLES: usize = 8_000_000;

/// Triangles of a mesh, with every corner that is in the same place made one.
#[derive(Clone, Debug, Default)]
pub struct Soup {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

/// How a mesh is put in the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// How tall it is made, in scene units; `None` makes its longest side 2.
    pub height: Option<f32>,
    /// The direction that is up in the file.
    pub up: Vec3,
    /// Turned by this much about the way up, in radians.
    pub turn: f32,
    /// Cells along its longest side, or along the longest side of the box
    /// of `only`.
    pub detail: u32,
    /// Only this box of it is kept, when given.
    pub only: Option<Region>,
}

/// A box of the scene: the piece of a mesh that is read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub low: Vec3,
    pub high: Vec3,
    /// Where the middle of the whole mesh is in the scene; `None` when it
    /// stands on the ground, over the origin.
    pub at: Option<Vec3>,
}

impl Default for Placement {
    fn default() -> Self {
        Placement {
            height: None,
            up: Vec3::Y,
            turn: 0.0,
            detail: 128,
            only: None,
        }
    }
}

/// The direction that is usually up in a file of this kind: Z in an STL,
/// which comes from printing and CAD, and Y in the others.
pub fn usual_up(extension: &str) -> Vec3 {
    if extension.eq_ignore_ascii_case("stl") {
        Vec3::Z
    } else {
        Vec3::Y
    }
}

/// A mesh as a field, centred on the origin, and what is worth telling
/// about it.
#[derive(Debug)]
pub struct Imported {
    pub field: Field,
    pub triangles: usize,
    /// Edges with a hole next to them. The mesh still has an inside: it is
    /// where most of the mesh is around a point.
    pub open_edges: usize,
    /// Units of the file for each unit of the scene.
    pub unit: f32,
    /// Width, height and depth in the scene, of the whole mesh.
    pub size: [f32; 3],
    /// The box that was kept, from its lowest to its highest corner in the
    /// scene, when only a piece was asked for.
    pub region: Option<[[f32; 3]; 2]>,
}

/// The kinds of file that are read, by the end of their name.
pub const EXTENSIONS: [&str; 3] = ["stl", "obj", "glb"];

/// Reads the triangles of a file by its extension: `stl`, `obj` or `glb`.
pub fn read(bytes: &[u8], extension: &str) -> Result<Soup, String> {
    let (positions, indices) = match extension.to_ascii_lowercase().as_str() {
        "stl" => stl(bytes)?,
        "obj" => obj(bytes)?,
        "glb" => glb(bytes)?,
        "gltf" => {
            return Err(
                "a `.gltf` keeps its triangles in other files: save it as one `.glb`".to_string(),
            )
        }
        other => {
            return Err(format!(
                "`.{other}` is not a mesh that can be read: use STL, OBJ or GLB"
            ))
        }
    };
    if indices.len() / 3 > MOST_TRIANGLES {
        return Err(format!(
            "the mesh has {} triangles, and the most is {MOST_TRIANGLES}: thin it first",
            indices.len() / 3
        ));
    }
    let soup = weld(&positions, &indices);
    if soup.indices.is_empty() {
        return Err("the file has no triangle".to_string());
    }
    Ok(soup)
}

/// Makes one vertex of all that are in the same place, and drops the
/// triangles without an area.
fn weld(positions: &[[f32; 3]], indices: &[u32]) -> Soup {
    let mut seen = std::collections::HashMap::with_capacity(positions.len());
    let mut soup = Soup::default();
    let mut remap = Vec::with_capacity(positions.len());
    for p in positions {
        // Zero is one place whatever its sign.
        let key = p.map(|v| (v + 0.0).to_bits());
        let next = soup.positions.len() as u32;
        let id = *seen.entry(key).or_insert(next);
        if id == next {
            soup.positions.push(*p);
        }
        remap.push(id);
    }
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| remap[i as usize]);
        if a != b && b != c && c != a {
            soup.indices.extend([a, b, c]);
        }
    }
    soup
}

type Raw = (Vec<[f32; 3]>, Vec<u32>);

fn stl(bytes: &[u8]) -> Result<Raw, String> {
    let count = bytes
        .get(80..84)
        .map(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize);
    // Where the triangles of the binary form end, when the file is that long.
    let end = count
        .and_then(|n| n.checked_mul(50)?.checked_add(84))
        .filter(|end| *end <= bytes.len());
    let text = std::str::from_utf8(bytes)
        .ok()
        .filter(|text| text.trim_start().starts_with("solid"));
    // The count says which form it is, not the header: a binary file may
    // start with `solid` too, and some writers leave bytes after the last
    // triangle.
    let binary = match end {
        Some(end) if end == bytes.len() => Some(end),
        Some(end) if text.is_none() && count != Some(0) => Some(end),
        _ => None,
    };
    let mut positions = Vec::new();
    if let Some(end) = binary {
        for facet in bytes[84..end].as_chunks::<50>().0 {
            for corner in facet[12..48].as_chunks::<12>().0 {
                let v = |i: usize| {
                    f32::from_le_bytes([corner[i], corner[i + 1], corner[i + 2], corner[i + 3]])
                };
                positions.push([v(0), v(4), v(8)]);
            }
        }
    } else {
        let text =
            text.ok_or("this is not an STL file: it is neither the binary nor the text form")?;
        let mut words = text.split_ascii_whitespace();
        while let Some(word) = words.next() {
            if word != "vertex" {
                continue;
            }
            let mut p = [0.0f32; 3];
            for v in &mut p {
                *v = words
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or("a `vertex` of the STL has no three numbers")?;
            }
            positions.push(p);
        }
        positions.truncate(positions.len() / 3 * 3);
    }
    check(&positions)?;
    let indices = (0..positions.len() as u32).collect();
    Ok((positions, indices))
}

fn obj(bytes: &[u8]) -> Result<Raw, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "this OBJ file is not text")?;
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let mut words = line.split_ascii_whitespace();
        match words.next() {
            Some("v") => {
                let mut p = [0.0f32; 3];
                for v in &mut p {
                    *v = words.next().and_then(|n| n.parse().ok()).ok_or_else(|| {
                        format!("line {} of the OBJ: a `v` has three numbers", number + 1)
                    })?;
                }
                positions.push(p);
            }
            Some("f") => {
                let corners: Vec<u32> = words
                    .map(|word| {
                        let index: i64 = word
                            .split('/')
                            .next()
                            .and_then(|n| n.parse().ok())
                            .ok_or(())?;
                        // A negative index counts back from the last vertex.
                        let at = if index < 0 {
                            positions.len() as i64 + index
                        } else {
                            index - 1
                        };
                        if at < 0 || at >= positions.len() as i64 {
                            return Err(());
                        }
                        Ok(at as u32)
                    })
                    .collect::<Result<_, ()>>()
                    .map_err(|_| {
                        format!(
                            "line {} of the OBJ: a face names a vertex that is not there",
                            number + 1
                        )
                    })?;
                for i in 2..corners.len() {
                    indices.extend([corners[0], corners[i - 1], corners[i]]);
                }
            }
            _ => {}
        }
    }
    check(&positions)?;
    Ok((positions, indices))
}

fn check(positions: &[[f32; 3]]) -> Result<(), String> {
    if positions.iter().flatten().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err("the mesh has a vertex that is not a number".to_string())
    }
}

/// The triangles of every mesh of a binary glTF, each where its node puts it.
fn glb(bytes: &[u8]) -> Result<Raw, String> {
    const BROKEN: &str = "this GLB file is cut short or damaged";
    let word = |at: usize| {
        bytes
            .get(at..at + 4)
            .map(|n| u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize)
            .ok_or(BROKEN)
    };
    if bytes.get(..4) != Some(b"glTF") {
        return Err("this is not a GLB file".to_string());
    }
    if word(4)? != 2 {
        return Err("only version 2 of glTF is read".to_string());
    }
    let (mut json, mut bin) = (None, None);
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let (len, kind) = (word(at)?, word(at + 4)?);
        let end = at.checked_add(8 + len).ok_or(BROKEN)?;
        let chunk = bytes.get(at + 8..end).ok_or(BROKEN)?;
        match kind {
            0x4E4F_534A => json = Some(chunk),
            0x004E_4942 => bin = Some(chunk),
            _ => {}
        }
        at = end;
    }
    let doc: serde_json::Value =
        serde_json::from_slice(json.ok_or(BROKEN)?).map_err(|_| BROKEN.to_string())?;
    let list = |name: &str| doc[name].as_array().map_or(&[][..], |list| list.as_slice());
    let (nodes, meshes) = (list("nodes"), list("meshes"));
    let (accessors, views) = (list("accessors"), list("bufferViews"));
    let number = |value: &serde_json::Value| value.as_u64().and_then(|n| usize::try_from(n).ok());

    // One accessor as numbers, `width` to an element.
    let read = |index: usize, width: usize| -> Result<Vec<f64>, String> {
        let accessor = accessors.get(index).ok_or(BROKEN)?;
        if !accessor["sparse"].is_null() {
            return Err("this GLB keeps its vertices in a sparse form, which is not read: export it again without it".to_string());
        }
        let view = number(&accessor["bufferView"])
            .and_then(|i| views.get(i))
            .ok_or(BROKEN)?;
        if let Some(name) = view["extensions"]
            .as_object()
            .and_then(|extensions| extensions.keys().next())
        {
            return Err(if name.contains("meshopt") {
                "this GLB is compressed (meshopt), which is not read: export it again without compression".to_string()
            } else {
                format!("this GLB keeps its vertices through the extension `{name}`, which is not read: export it again without it")
            });
        }
        if number(&view["buffer"]) != Some(0) {
            return Err(
                "this GLB keeps its triangles in another file: save it as one `.glb`".to_string(),
            );
        }
        let data = bin.ok_or(BROKEN)?;
        let kind = number(&accessor["componentType"]).ok_or(BROKEN)?;
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err(BROKEN.to_string()),
        };
        let count = number(&accessor["count"]).ok_or(BROKEN)?;
        let start = number(&view["byteOffset"])
            .unwrap_or(0)
            .checked_add(number(&accessor["byteOffset"]).unwrap_or(0))
            .ok_or(BROKEN)?;
        let stride = number(&view["byteStride"])
            .filter(|s| *s > 0)
            .unwrap_or(size * width);
        // What the file says it holds is checked against what it has before
        // any room is made for it: a count is only a number someone wrote.
        let last = count.checked_sub(1).map_or(Some(start), |before| {
            before
                .checked_mul(stride)?
                .checked_add(start)?
                .checked_add(size * width)
        });
        if stride < size * width || last.is_none_or(|last| last > data.len()) {
            return Err(BROKEN.to_string());
        }
        let normalized = accessor["normalized"].as_bool().unwrap_or(false);
        let mut out = Vec::with_capacity(count * width);
        for i in 0..count {
            for j in 0..width {
                let at = start + i * stride + j * size;
                let b = data.get(at..at + size).ok_or(BROKEN)?;
                let (value, most) = match kind {
                    5120 => (b[0] as i8 as f64, 127.0),
                    5121 => (b[0] as f64, 255.0),
                    5122 => (i16::from_le_bytes([b[0], b[1]]) as f64, 32767.0),
                    5123 => (u16::from_le_bytes([b[0], b[1]]) as f64, 65535.0),
                    5125 => (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64, 1.0),
                    _ => (f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64, 1.0),
                };
                out.push(if normalized && kind != 5126 {
                    (value / most).max(-1.0)
                } else {
                    value
                });
            }
        }
        Ok(out)
    };

    let matrix = |node: &serde_json::Value| -> Mat4 {
        let floats = |name: &str, n: usize| -> Option<Vec<f32>> {
            let list = node[name].as_array()?;
            let values: Vec<f32> = list
                .iter()
                .filter_map(|v| v.as_f64())
                .map(|v| v as f32)
                .collect();
            (values.len() == n).then_some(values)
        };
        if let Some(m) = floats("matrix", 16) {
            return Mat4::from_cols_slice(&m);
        }
        let t = floats("translation", 3).map_or(Vec3::ZERO, |t| Vec3::from_slice(&t));
        let r = floats("rotation", 4).map_or(Quat::IDENTITY, |r| Quat::from_slice(&r).normalize());
        let s = floats("scale", 3).map_or(Vec3::ONE, |s| Vec3::from_slice(&s));
        Mat4::from_scale_rotation_translation(s, r, t)
    };

    // The nodes no other node holds, or the ones the scene names.
    let children = |node: &serde_json::Value| -> Vec<usize> {
        node["children"]
            .as_array()
            .map_or(Vec::new(), |list| list.iter().filter_map(number).collect())
    };
    let scene = number(&doc["scene"]).unwrap_or(0);
    let mut roots: Vec<usize> = doc["scenes"][scene]["nodes"]
        .as_array()
        .map_or(Vec::new(), |list| list.iter().filter_map(number).collect());
    if roots.is_empty() {
        let held: std::collections::HashSet<usize> = nodes.iter().flat_map(children).collect();
        roots = (0..nodes.len()).filter(|i| !held.contains(i)).collect();
    }

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    // What is not a surface and was left out: points and lines.
    let mut left_out = 0usize;
    let mut seen = vec![false; nodes.len()];
    let mut pending: Vec<(usize, Mat4)> = roots.into_iter().map(|i| (i, Mat4::IDENTITY)).collect();
    while let Some((index, parent)) = pending.pop() {
        let node = nodes.get(index).ok_or(BROKEN)?;
        // A node has one parent: one that is reached twice is held by two
        // nodes, or by itself, and the walk would never end.
        if std::mem::replace(&mut seen[index], true) {
            return Err(
                "this GLB is damaged: one of its nodes is held by two others, or by itself"
                    .to_string(),
            );
        }
        let world = parent * matrix(node);
        pending.extend(children(node).into_iter().map(|c| (c, world)));
        let Some(mesh) = number(&node["mesh"]).and_then(|i| meshes.get(i)) else {
            continue;
        };
        for primitive in mesh["primitives"]
            .as_array()
            .map_or(&[][..], |p| p.as_slice())
        {
            if !primitive["extensions"]["KHR_draco_mesh_compression"].is_null() {
                return Err("this GLB is compressed (Draco), which is not read: export it again without compression".to_string());
            }
            // Only triangles are a surface: alone, in a strip or in a fan.
            let mode = number(&primitive["mode"]).unwrap_or(4);
            if !(4..=6).contains(&mode) {
                left_out += 1;
                continue;
            }
            let Some(position) = number(&primitive["attributes"]["POSITION"]) else {
                continue;
            };
            let first = positions.len() as u32;
            let corners = read(position, 3)?;
            positions.extend(corners.as_chunks::<3>().0.iter().map(|p| {
                world
                    .transform_point3(Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32))
                    .to_array()
            }));
            if positions.len() > 3 * MOST_TRIANGLES {
                return Err(format!(
                    "the mesh has more than {} vertices: thin it first",
                    3 * MOST_TRIANGLES
                ));
            }
            let count = positions.len() as u32 - first;
            let corners: Vec<u32> = match number(&primitive["indices"]) {
                Some(accessor) => read(accessor, 1)?.iter().map(|i| *i as u32).collect(),
                None => (0..count).collect(),
            };
            if corners.iter().any(|i| *i >= count) {
                return Err(BROKEN.to_string());
            }
            let mut faces: Vec<u32> = match mode {
                // A strip: each corner makes a triangle with the two before
                // it, every other one the other way round.
                5 => corners
                    .windows(3)
                    .enumerate()
                    .flat_map(|(i, w)| {
                        if i % 2 == 0 {
                            [w[0], w[1], w[2]]
                        } else {
                            [w[1], w[0], w[2]]
                        }
                    })
                    .collect(),
                // A fan: each corner makes one with the first and the one before.
                6 => corners
                    .windows(2)
                    .skip(1)
                    .flat_map(|w| [corners[0], w[0], w[1]])
                    .collect(),
                _ => corners,
            };
            faces.truncate(faces.len() / 3 * 3);
            // A node that mirrors turns its triangles inside out.
            if world.determinant() < 0.0 {
                faces
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .for_each(|t| t.swap(1, 2));
            }
            indices.extend(faces.iter().map(|i| first + i));
            if indices.len() / 3 > MOST_TRIANGLES {
                return Err(format!(
                    "the mesh has more than {MOST_TRIANGLES} triangles: thin it first"
                ));
            }
        }
    }
    if indices.is_empty() && left_out > 0 {
        return Err(
            "this GLB has only points and lines, which are not a surface: export it with its faces"
                .to_string(),
        );
    }
    check(&positions)?;
    Ok((positions, indices))
}

/// Triangles in a tree of boxes, to find the nearest one and how much of the
/// mesh surrounds a point without looking at all of them.
struct Tree {
    /// Corners of every triangle, in the order of the leaves.
    tris: Vec<[Vec3A; 3]>,
    nodes: Vec<Branch>,
}

struct Branch {
    min: Vec3A,
    max: Vec3A,
    /// Triangles of a leaf, or the two branches below: the first is the
    /// next in the list.
    first: u32,
    count: u32,
    second: u32,
    /// What its triangles look like from far away: the sum of their areas,
    /// each along its normal, at the middle of them.
    middle: Vec3A,
    facing: Vec3A,
    radius: f32,
}

const LEAF: usize = 8;

/// From how many radii away a branch is taken as one.
const FAR: f32 = 2.5;

impl Tree {
    fn new(mut tris: Vec<[Vec3A; 3]>) -> Tree {
        let mut nodes = Vec::with_capacity(tris.len() / 2 + 1);
        Self::branch(&mut tris, 0, &mut nodes);
        Tree { tris, nodes }
    }

    fn branch(tris: &mut [[Vec3A; 3]], first: usize, nodes: &mut Vec<Branch>) -> usize {
        let mut min = Vec3A::splat(f32::MAX);
        let mut max = Vec3A::splat(f32::MIN);
        let mut facing = Vec3A::ZERO;
        let mut middle = Vec3A::ZERO;
        let mut area = 0.0;
        for [a, b, c] in tris.iter() {
            min = min.min(*a).min(*b).min(*c);
            max = max.max(*a).max(*b).max(*c);
            let normal = (*b - *a).cross(*c - *a) * 0.5;
            facing += normal;
            middle += (*a + *b + *c) * (normal.length() / 3.0);
            area += normal.length();
        }
        let middle = if area > 0.0 {
            middle / area
        } else {
            (min + max) * 0.5
        };
        let radius = (max - middle).max(middle - min).length();
        let index = nodes.len();
        nodes.push(Branch {
            min,
            max,
            first: first as u32,
            count: tris.len() as u32,
            second: 0,
            middle,
            facing,
            radius,
        });
        if tris.len() > LEAF {
            let size = max - min;
            let axis = if size.x >= size.y && size.x >= size.z {
                0
            } else if size.y >= size.z {
                1
            } else {
                2
            };
            let half = tris.len() / 2;
            let centre = |t: &[Vec3A; 3]| t[0][axis] + t[1][axis] + t[2][axis];
            tris.select_nth_unstable_by(half, |a, b| centre(a).total_cmp(&centre(b)));
            let (low, high) = tris.split_at_mut(half);
            Self::branch(low, first, nodes);
            let second = Self::branch(high, first + half, nodes);
            nodes[index].count = 0;
            nodes[index].second = second as u32;
        }
        index
    }

    /// Square of the distance from `p` to the nearest triangle, when it is
    /// under `within`.
    fn nearest(&self, p: Vec3A, mut within: f32) -> f32 {
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let index = stack[top] as usize;
            let node = &self.nodes[index];
            let to_box = |n: &Branch| (n.min - p).max(p - n.max).max(Vec3A::ZERO).length_squared();
            if to_box(node) >= within {
                continue;
            }
            if node.count > 0 {
                let leaf = node.first as usize..(node.first + node.count) as usize;
                for tri in &self.tris[leaf] {
                    within = within.min(to_triangle(p, tri));
                }
                continue;
            }
            // The nearer branch first: it makes the other one easy to skip.
            let (a, b) = (index + 1, node.second as usize);
            let (da, db) = (to_box(&self.nodes[a]), to_box(&self.nodes[b]));
            let (near, far) = if da <= db { (a, b) } else { (b, a) };
            stack[top] = far as u32;
            stack[top + 1] = near as u32;
            top += 2;
        }
        within
    }

    /// How many times the mesh goes around `p`: 1 inside a closed mesh that
    /// faces out, 0 outside it, and in between where it has a hole.
    fn winding(&self, p: Vec3A) -> f32 {
        let mut total = 0.0f32;
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let index = stack[top] as usize;
            let node = &self.nodes[index];
            let to = node.middle - p;
            let far = to.length();
            if far > FAR * node.radius {
                total += node.facing.dot(to) / (far * far * far);
                continue;
            }
            if node.count > 0 {
                let leaf = node.first as usize..(node.first + node.count) as usize;
                for [a, b, c] in &self.tris[leaf] {
                    let (a, b, c) = (*a - p, *b - p, *c - p);
                    let (la, lb, lc) = (a.length(), b.length(), c.length());
                    let over = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
                    total += 2.0 * a.dot(b.cross(c)).atan2(over);
                }
                continue;
            }
            stack[top] = index as u32 + 1;
            stack[top + 1] = node.second;
            top += 2;
        }
        total / (4.0 * std::f32::consts::PI)
    }

    /// Whether `p` is inside the mesh: where most of it is around the
    /// point. That holds where the mesh has a hole or goes through itself,
    /// and for a shell that faces in as much as for one that faces out; a
    /// shell that faces in inside one that faces out is a hollow in it.
    fn inside(&self, p: Vec3A) -> bool {
        self.winding(p).abs() > 0.5
    }
}

/// Makes the distances true where the mesh has a hole. Across a hole the
/// side changes with no triangle there: the inside ends at a surface that
/// is not in the file, and a distance to the nearest triangle alone would
/// jump from far outside to far inside in one cell. Every place where that
/// happens between two samples is found, and no sample keeps a distance
/// larger than the one to the nearest of them.
fn close(
    tree: &Tree,
    values: &mut [f32],
    [nx, ny, nz]: [usize; 3],
    cell: f32,
    point: &(impl Fn(usize) -> Vec3A + Sync),
) {
    // Two samples a cell apart with a triangle between them are, together,
    // no further from it than that cell.
    let apart = |a: f32, b: f32| (a < 0.0) != (b < 0.0) && a.abs() + b.abs() > 1.001 * cell;
    let steps = [(nx, 1), (ny, nx), (nz, nx * ny)];
    let seen: &[f32] = values;
    let caps: Vec<[Vec3A; 3]> = (0..seen.len())
        .into_par_iter()
        .flat_map_iter(|i| {
            let at = [i % nx, i / nx % ny, i / (nx * ny)];
            steps
                .into_iter()
                .zip(at)
                .filter(|((len, _), at)| at + 1 < *len)
                .map(move |((_, step), _)| i + step)
                .filter(move |j| apart(seen[i], seen[*j]))
                .map(move |j| {
                    // Where between the two the side changes.
                    let (mut from, mut to) = (point(i), point(j));
                    let inside = seen[i] < 0.0;
                    for _ in 0..6 {
                        let middle = (from + to) * 0.5;
                        if tree.inside(middle) == inside {
                            from = middle;
                        } else {
                            to = middle;
                        }
                    }
                    [(from + to) * 0.5; 3]
                })
        })
        .collect();
    if caps.is_empty() {
        return;
    }
    let caps = Tree::new(caps);
    values.par_iter_mut().enumerate().for_each(|(i, value)| {
        let far = *value * *value;
        let near = caps.nearest(point(i), far);
        if near < far {
            *value = near.sqrt().copysign(*value);
        }
    });
}

/// Square of the distance from `p` to a triangle.
fn to_triangle(p: Vec3A, [a, b, c]: &[Vec3A; 3]) -> f32 {
    let (ab, ac, ap) = (*b - *a, *c - *a, p - *a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.length_squared();
    }
    let bp = p - *b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return bp.length_squared();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return (ap - ab * (d1 / (d1 - d3))).length_squared();
    }
    let cp = p - *c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return cp.length_squared();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return (ap - ac * (d2 / (d2 - d6))).length_squared();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (bp - (*c - *b) * w).length_squared();
    }
    let denom = 1.0 / (va + vb + vc);
    (ap - ab * (vb * denom) - ac * (vc * denom)).length_squared()
}

/// The mesh as a field: at the size and the way up `placement` says, with
/// the middle of its box on the origin.
pub fn to_field(soup: &Soup, placement: Placement) -> Result<Imported, String> {
    if !(placement.up.is_finite() && placement.up.length() > 1e-6) {
        return Err("the way up cannot be zero".to_string());
    }
    let turn = Quat::from_rotation_y(placement.turn)
        * Quat::from_rotation_arc(placement.up.normalize(), Vec3::Y);
    let mut points: Vec<Vec3A> = soup
        .positions
        .iter()
        .map(|p| Vec3A::from(turn * Vec3::from(*p)))
        .collect();
    let low = points.iter().fold(Vec3A::splat(f32::MAX), |m, p| m.min(*p));
    let high = points.iter().fold(Vec3A::splat(f32::MIN), |m, p| m.max(*p));
    let size = high - low;
    let scale = match placement.height {
        Some(height) if size.y > 0.0 => height / size.y,
        Some(_) => return Err("the mesh is flat: it has no height to scale to".to_string()),
        None => 2.0 / size.max_element(),
    };
    if !(scale.is_finite() && scale > 0.0) {
        return Err("the mesh has no size".to_string());
    }
    let middle = (low + high) * 0.5;
    points.iter_mut().for_each(|p| *p = (*p - middle) * scale);
    let size = size * scale;
    let whole = size;
    let half = size * 0.5;

    let tris: Vec<[Vec3A; 3]> = soup
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| [t[0], t[1], t[2]].map(|i| points[i as usize]))
        .collect();
    let open_edges = Mesh {
        positions: Vec::new(),
        normals: Vec::new(),
        parts: Vec::new(),
        indices: soup.indices.clone(),
    }
    .edge_defects()
    .0;
    let triangles = tris.len();
    let tree = Tree::new(tris);

    // Only a box of it, when asked: the cells are spent there. The
    // distances and the side are still those of the whole mesh.
    let (low, size, region) = match placement.only {
        Some(only) => {
            let at = Vec3A::from(only.at.unwrap_or(Vec3::new(0.0, half.y, 0.0)));
            let (asked_low, asked_high) = (Vec3A::from(only.low), Vec3A::from(only.high));
            let low = (asked_low - at).max(-half);
            let high = (asked_high - at).min(half);
            let show = |p: Vec3A| format!("({:.3}, {:.3}, {:.3})", p.x, p.y, p.z);
            if !(asked_low.is_finite() && asked_high.is_finite())
                || (asked_high - asked_low).min_element() <= 0.0
            {
                return Err(
                    "the box of `only` has no size: give it a shape with a width, a height and a depth, such as `sphere(at: body.local(0.9, 0, 0), r: 0.15)`"
                        .to_string(),
                );
            }
            if (high - low).min_element() <= 0.0 {
                return Err(format!(
                    "the box of `only` misses the mesh: it goes from {} to {} and the mesh from {} to {}; put the shape of `only` on the piece to read",
                    show(asked_low),
                    show(asked_high),
                    show(at - half),
                    show(at + half)
                ));
            }
            (low, high - low, Some([low + at, high + at]))
        }
        None => (-half, size, None),
    };

    // Room around the mesh, so that what is built a little off its surface
    // still reads a true distance.
    let longest = size.max_element();
    let mut detail = placement.detail.clamp(DETAIL.0, DETAIL.1);
    let (cell, pad, dims) = loop {
        let cell = longest / detail as f32;
        let pad = ((0.125 * longest / cell).ceil() as u32).max(3);
        let dims = (size / cell).ceil().as_uvec3() + 1 + 2 * pad;
        let samples = dims.x as usize * dims.y as usize * dims.z as usize;
        if samples <= MOST_SAMPLES || detail <= DETAIL.0 {
            break (cell, pad, dims);
        }
        detail = (detail * 7 / 8).max(DETAIL.0);
    };
    let origin = low - Vec3A::splat(pad as f32 * cell);
    // The grid is centred on the mesh: what `ceil` added goes on both sides.
    let origin = origin - ((dims - 1 - 2 * pad).as_vec3a() * cell - size) * 0.5;
    let (nx, ny, nz) = (dims.x as usize, dims.y as usize, dims.z as usize);
    let point = |i: usize| {
        let (x, y, z) = (i % nx, i / nx % ny, i / (nx * ny));
        origin + Vec3A::new(x as f32, y as f32, z as f32) * cell
    };
    // The distance is only looked for this far: deep inside a round shape
    // every triangle is as near as the next, and none can be skipped.
    let band = pad as f32 * cell;
    let mut values = vec![0.0f32; nx * ny * nz];
    values
        .par_chunks_mut(nx)
        .enumerate()
        .for_each(|(row, out)| {
            // The last distance bounds the next: one cell further at most.
            let mut last = band;
            for (x, value) in out.iter_mut().enumerate() {
                let p = point(row * nx + x);
                let reach = (last + cell).min(band);
                last = tree.nearest(p, reach * reach * 1.0001).sqrt().min(band);
                *value = if tree.inside(p) { -last } else { last };
            }
        });
    close(&tree, &mut values, [nx, ny, nz], cell, &point);
    if let Some([from, to]) = region {
        // A box in the air, or deep inside the mesh, has no surface in it.
        let within = |i: usize| {
            let p = point(i);
            p.cmpge(low).all() && p.cmple(low + size).all()
        };
        let touched = (0..values.len())
            .into_par_iter()
            .any(|i| values[i].abs() <= cell && within(i));
        if !touched {
            return Err(format!(
                "the box of `only`, from ({:.3}, {:.3}, {:.3}) to ({:.3}, {:.3}, {:.3}), has no surface of the mesh in it: put the shape of `only` on the piece to read",
                from.x, from.y, from.z, to.x, to.y, to.z
            ));
        }
    }
    let field = Field::new(origin.into(), cell, dims.to_array(), values);
    Ok(Imported {
        // Its faces cut the mesh: the room around it is no measure of how
        // far the distances are true.
        field: match region {
            Some(_) => field.cut(band - 0.71 * cell),
            None => field,
        },
        triangles,
        open_edges,
        unit: 1.0 / scale,
        size: whole.to_array(),
        region: region.map(|corners| corners.map(|p| p.to_array())),
    })
}
