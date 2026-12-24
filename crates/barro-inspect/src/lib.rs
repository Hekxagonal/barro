//! Measures a model, so whoever is modelling can check what a picture does
//! not show: real size, loose pieces, walls too thin to print, areas that
//! would print in mid-air, whether it stands on the bed.
//!
//! Everything is measured on the SDF and on a preview mesh. The model has no
//! real size until a height in millimetres is given; without it the numbers
//! stay in model units and the print limits are not checked.

use std::collections::HashMap;

use barro_mesh::{extract, Mesh, MeshOptions};
use barro_sdf::{Aabb, Program, Vec3A};
use rayon::prelude::*;
use serde::Serialize;

/// Thinnest wall an FDM printer makes reliably, in millimetres.
pub const DEFAULT_MIN_WALL_MM: f32 = 1.2;

/// A surface facing down at less than 30 degrees from horizontal needs a
/// support: this is the cosine of that angle, against the normal.
const SUPPORT_NORMAL: f32 = 0.866;

/// Area facing down, on one part, that a printer bridges without a support.
const MIN_SUPPORT_MM2: f32 = 10.0;

/// Height above the bed, in millimetres, under which a surface facing down
/// is the round edge of what lies on the bed and prints without a support.
const SUPPORT_FROM_MM: f32 = 2.0;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Height the piece will have, in millimetres. Turns every measure into
    /// millimetres and enables the print checks that need a real size.
    pub height_mm: Option<f32>,
    /// Walls thinner than this are reported.
    pub min_wall_mm: f32,
    /// Grid cells along the longest side of the model. Details smaller than
    /// one cell are not seen.
    pub resolution: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            height_mm: None,
            min_wall_mm: DEFAULT_MIN_WALL_MM,
            resolution: 160,
        }
    }
}

/// A named part of the scene, with the box it occupies.
#[derive(Clone, Debug)]
pub struct PartBox {
    pub name: String,
    pub bounds: Aabb,
}

/// Everything measured. Lengths are in model units unless the name says `mm`.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    /// Width (X), height (Y) and depth (Z).
    pub size: [f32; 3],
    pub volume: f32,
    /// Millimetres per model unit, when a height was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mm_per_unit: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_mm: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume_cm3: Option<f32>,
    /// Separate solids. One is a single piece; more means parts that do not
    /// touch, largest first.
    pub pieces: Vec<Piece>,
    /// Closed empty spaces inside the model, as `hollow` makes.
    pub cavities: usize,
    pub wall: Wall,
    pub overhang: Overhang,
    pub base: Base,
    pub symmetry: Symmetry,
    pub parts: Vec<PartSize>,
    /// What to fix, most serious first, in plain words. Empty when nothing
    /// was found.
    pub issues: Vec<String>,
    /// What the person who prints should know and that is not a defect of the
    /// model, such as the parts that need supports.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Piece {
    /// Share of the volume of the whole model, 0 to 1.
    pub volume_share: f32,
    pub center: [f32; 3],
    pub size: [f32; 3],
    /// Name of the part most of its surface belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// Distance to the largest piece. Zero for the largest piece itself.
    pub gap: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Wall {
    /// Thinnest wall found.
    pub min: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_mm: Option<f32>,
    /// Where it is.
    pub at: [f32; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// Share of the surface with a wall under the limit, 0 to 1. Only with a
    /// height.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share_below_limit: Option<f32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Overhang {
    /// Share of the surface that faces down at less than 45 degrees from
    /// horizontal, not counting what lies on the bed.
    pub area_share: f32,
    /// Places where printing would start in mid-air, lowest first (at most 6).
    pub islands: Vec<Island>,
    pub island_count: usize,
    /// Share of the surface that faces down at less than 30 degrees from
    /// horizontal: a printer does not make it without supports.
    pub support_share: f32,
    /// The parts that surface is on, the largest area first (at most 8).
    pub supports: Vec<Support>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Support {
    pub part: String,
    /// Share of the surface of the whole model.
    pub area_share: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area_mm2: Option<f32>,
    /// Height above the bed of the lowest point that needs a support.
    pub height: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Island {
    /// Lowest point of the island.
    pub at: [f32; 3],
    /// Height above the bed.
    pub height: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Base {
    /// Flat area lying on the bed, as a share of the footprint of the model.
    pub contact_share: f32,
    /// Width (X) and depth (Z) of that area.
    pub contact_size: [f32; 2],
    /// The centre of mass is over the contact area: the piece stands.
    pub stands: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Symmetry {
    /// The left side mirrors the right side.
    pub mirrored_x: bool,
    /// Largest difference between the two sides, as a share of the height.
    pub deviation: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct PartSize {
    pub name: String,
    pub size: [f32; 3],
    /// Height of the part over the height of the model.
    pub height_share: f32,
}

fn round(v: f32) -> f32 {
    let digits = if v.abs() >= 100.0 {
        1.0
    } else if v.abs() >= 1.0 {
        100.0
    } else {
        10_000.0
    };
    (v * digits).round() / digits
}

fn round3(v: Vec3A) -> [f32; 3] {
    [round(v.x), round(v.y), round(v.z)]
}

/// Measures `program`. `names` are the names of the parts, indexed by part id;
/// `parts` are the parts to list with their sizes.
pub fn inspect(
    program: &Program,
    names: &[String],
    parts: &[PartBox],
    options: Options,
) -> Option<Report> {
    let resolution = options.resolution.clamp(24, 256);
    let mesh = extract(program, MeshOptions::new(resolution));
    if mesh.is_empty() {
        return None;
    }
    let positions: Vec<Vec3A> = mesh.positions.iter().map(|p| Vec3A::from(*p)).collect();
    let (min, max) = positions
        .iter()
        .fold((Vec3A::MAX, Vec3A::MIN), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
    let size = max - min;
    let cell = program.bounds().size().max_element() / resolution as f32;
    let name_of = |part: u16| names.get(part as usize).cloned();
    let mm_per_unit = options
        .height_mm
        .filter(|h| h.is_finite() && *h > 0.0 && size.y > 0.0)
        .map(|h| h / size.y);

    let solids = solids(&mesh, &positions);
    let total_volume: f64 = solids.iter().map(|s| s.volume).sum();
    let cavities = solids.iter().filter(|s| s.volume < 0.0).count();
    let mut pieces: Vec<&Solid> = solids.iter().filter(|s| s.volume > 0.0).collect();
    pieces.sort_by(|a, b| b.volume.total_cmp(&a.volume));
    let solid_volume: f64 = pieces.iter().map(|s| s.volume).sum();
    let piece_reports: Vec<Piece> = pieces
        .iter()
        .enumerate()
        .map(|(i, solid)| Piece {
            volume_share: round((solid.volume / solid_volume.max(1e-12)) as f32),
            center: round3((solid.min + solid.max) * 0.5),
            size: round3(solid.max - solid.min),
            part: name_of(solid.part),
            gap: if i == 0 {
                0.0
            } else {
                round(gap(&positions, &pieces[0].vertices, &solid.vertices))
            },
        })
        .collect();

    let wall = walls(program, &mesh, &positions, cell, size.length());
    let limit = mm_per_unit.map(|scale| options.min_wall_mm / scale);
    let thinnest = wall
        .iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .copied()
        .unwrap_or((0, size.min_element()));
    let share_below = limit.map(|limit| {
        wall.iter().filter(|(_, t)| *t < limit).count() as f32 / wall.len().max(1) as f32
    });

    let Surface {
        area,
        overhang_share,
        bed_area,
        bed_min,
        bed_max,
        center_of_mass,
        steep,
    } = surface(&mesh, &positions, min.y, cell, total_volume, {
        // The round edge of a part lying on the bed rises too little to fall.
        let low = mm_per_unit.map_or(size.y * 0.03, |scale| SUPPORT_FROM_MM / scale);
        min.y + low.max(cell * 0.75)
    });
    // A patch under a few millimetres across bridges on its own.
    let smallest = match mm_per_unit {
        Some(scale) => MIN_SUPPORT_MM2 / (scale * scale),
        None => area * 0.003,
    };
    let mut supports: Vec<(u16, f32, f32)> = steep
        .into_iter()
        .filter(|(_, (hanging, _))| *hanging >= smallest)
        .map(|(part, (hanging, lowest))| (part, hanging, lowest))
        .collect();
    supports.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let support_share = supports.iter().map(|s| s.1).sum::<f32>() / area.max(1e-12);
    let islands = islands(program, min, max, resolution.min(96));
    let footprint = (size.x * size.z).max(1e-12);
    let contact = (bed_max - bed_min).max(Vec3A::ZERO);
    let stands = bed_area > 0.0
        && center_of_mass.x >= bed_min.x
        && center_of_mass.x <= bed_max.x
        && center_of_mass.z >= bed_min.z
        && center_of_mass.z <= bed_max.z;

    let stride = (positions.len() / 4000).max(1);
    let deviation = positions
        .par_iter()
        .step_by(stride)
        // One side against the other, not against zero: in a narrow groove the
        // mesh itself is a little off the surface.
        .map(|p| (program.eval(Vec3A::new(-p.x, p.y, p.z)) - program.eval(*p)).abs())
        .reduce(|| 0.0, f32::max);
    let mirrored_x = deviation < cell * 0.75;

    let mut issues = Vec::new();
    if pieces.len() > 1 {
        let loose: Vec<String> = piece_reports[1..]
            .iter()
            .take(4)
            .map(|p| {
                format!(
                    "{} ({} away)",
                    p.part
                        .as_ref()
                        .map_or("a piece".to_string(), |n| format!("`{n}`")),
                    p.gap
                )
            })
            .collect();
        issues.push(format!(
            "the model is {} separate pieces: {} not touching the main one. Move them closer or join them with `blend`",
            pieces.len(),
            loose.join(", ")
        ));
    }
    let on_bed = bed_area / footprint;
    if bed_area <= 0.0 {
        issues.push(
            "nothing flat touches the print bed. End the model with `flat_base()` so it sits on the bed"
                .to_string(),
        );
    } else if on_bed < 0.03 {
        issues.push(format!(
            "only a sliver touches the print bed ({:.3} by {:.3}, under 3% of the footprint): it will not stick or stand. Cut higher with `flat_base(y: ...)` or add a foot under it",
            contact.x, contact.z
        ));
    } else if !stands {
        issues.push(
            "the centre of mass is outside the area that touches the bed: the piece may tip over. Widen the base or move the mass over it"
                .to_string(),
        );
    }
    if let (Some(limit), Some(scale), Some(share)) = (limit, mm_per_unit, share_below) {
        if thinnest.1 < limit {
            let part = name_of(mesh.parts[thinnest.0])
                .map_or(String::new(), |name| format!(" in `{name}`"));
            issues.push(format!(
                "walls as thin as {:.2} mm{part} ({:.0}% of the surface is under the {} mm a printer needs). Make those parts {:.3} thick or more, or print taller",
                thinnest.1 * scale,
                (share * 100.0).max(1.0),
                options.min_wall_mm,
                limit
            ));
        }
    }
    if !islands.is_empty() {
        let first = &islands[0];
        let part = name_of(first.part).map_or(String::new(), |name| format!(" (`{name}`)"));
        issues.push(format!(
            "{} that would start printing in mid-air, the lowest at height {:.3}{part}. Connect them downwards, tilt them up, or expect to print with supports",
            if islands.len() == 1 {
                "1 place".to_string()
            } else {
                format!("{} places", islands.len())
            },
            first.at.y - min.y
        ));
    } else if overhang_share > 0.25 {
        issues.push(format!(
            "{:.0}% of the surface hangs at less than 45 degrees: it needs supports. Steeper undersides print cleanly",
            overhang_share * 100.0
        ));
    }

    let mut notes = Vec::new();
    let named: Vec<String> = supports
        .iter()
        .filter_map(|s| name_of(s.0))
        .take(6)
        .map(|name| format!("`{name}`"))
        .collect();
    if !named.is_empty() {
        let more = supports.len() - named.len();
        notes.push(format!(
            "prints with supports under {}{} ({:.0}% of the surface faces down at under 30 degrees). That is a valid choice for a figure: tell the person. To need fewer, rest the part on what is below it or tilt its underside steeper",
            named.join(", "),
            if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            },
            (support_share * 100.0).max(1.0)
        ));
    }

    let model_height = size.y.max(1e-12);
    Some(Report {
        size: round3(size),
        volume: round(
            solid_volume as f32 + solids.iter().map(|s| s.volume.min(0.0)).sum::<f64>() as f32,
        ),
        mm_per_unit: mm_per_unit.map(round),
        size_mm: mm_per_unit.map(|s| round3(size * s)),
        volume_cm3: mm_per_unit.map(|s| round(total_volume as f32 * s * s * s / 1000.0)),
        pieces: piece_reports,
        cavities,
        wall: Wall {
            min: round(thinnest.1),
            min_mm: mm_per_unit.map(|s| round(thinnest.1 * s)),
            at: round3(positions[thinnest.0]),
            part: name_of(mesh.parts[thinnest.0]),
            share_below_limit: share_below.map(round),
        },
        overhang: Overhang {
            area_share: round(overhang_share),
            island_count: islands.len(),
            islands: islands
                .iter()
                .take(6)
                .map(|island| Island {
                    at: round3(island.at),
                    height: round(island.at.y - min.y),
                    part: name_of(island.part),
                })
                .collect(),
            support_share: round(support_share),
            supports: supports
                .iter()
                .take(8)
                .filter_map(|(part, hanging, lowest)| {
                    Some(Support {
                        part: name_of(*part)?,
                        area_share: round(hanging / area.max(1e-12)),
                        area_mm2: mm_per_unit.map(|s| round(hanging * s * s)),
                        height: round(lowest - min.y),
                    })
                })
                .collect(),
        },
        base: Base {
            contact_share: round(on_bed.min(1.0)),
            contact_size: [round(contact.x), round(contact.z)],
            stands,
        },
        symmetry: Symmetry {
            mirrored_x,
            deviation: round(deviation / model_height),
        },
        parts: parts
            .iter()
            .map(|part| PartSize {
                name: part.name.clone(),
                size: round3(Vec3A::from(part.bounds.size())),
                height_share: round(part.bounds.size().y / model_height),
            })
            .collect(),
        issues,
        notes,
    })
}

/// A connected closed surface of the mesh.
struct Solid {
    /// Positive for a solid, negative for a cavity inside one.
    volume: f64,
    min: Vec3A,
    max: Vec3A,
    vertices: Vec<u32>,
    /// The part most of its vertices belong to.
    part: u16,
}

fn solids(mesh: &Mesh, positions: &[Vec3A]) -> Vec<Solid> {
    // Union-find over the vertices, joined by the triangles.
    let mut parent: Vec<u32> = (0..positions.len() as u32).collect();
    fn find(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    for t in mesh.indices.as_chunks::<3>().0 {
        let a = find(&mut parent, t[0]);
        for &v in &t[1..] {
            let b = find(&mut parent, v);
            parent[b as usize] = a;
        }
    }
    let mut index: HashMap<u32, usize> = HashMap::new();
    let mut solids: Vec<Solid> = Vec::new();
    let mut votes: Vec<HashMap<u16, u32>> = Vec::new();
    for v in 0..positions.len() as u32 {
        let root = find(&mut parent, v);
        let i = *index.entry(root).or_insert_with(|| {
            solids.push(Solid {
                volume: 0.0,
                min: Vec3A::MAX,
                max: Vec3A::MIN,
                vertices: Vec::new(),
                part: 0,
            });
            votes.push(HashMap::new());
            solids.len() - 1
        });
        let p = positions[v as usize];
        solids[i].min = solids[i].min.min(p);
        solids[i].max = solids[i].max.max(p);
        solids[i].vertices.push(v);
        *votes[i].entry(mesh.parts[v as usize]).or_default() += 1;
    }
    for t in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| positions[i as usize].as_dvec3());
        let i = index[&find(&mut parent, t[0])];
        solids[i].volume += a.dot(b.cross(c)) / 6.0;
    }
    for (solid, votes) in solids.iter_mut().zip(votes) {
        solid.part = votes
            .into_iter()
            .max_by_key(|(part, n)| (*n, std::cmp::Reverse(*part)))
            .map_or(0, |(part, _)| part);
    }
    solids
}

/// Smallest distance between two sets of vertices, on a sample of each.
fn gap(positions: &[Vec3A], a: &[u32], b: &[u32]) -> f32 {
    let sample = |set: &[u32]| -> Vec<Vec3A> {
        set.iter()
            .step_by((set.len() / 1500).max(1))
            .map(|i| positions[*i as usize])
            .collect()
    };
    let (a, b) = (sample(a), sample(b));
    a.par_iter()
        .map(|p| {
            b.iter()
                .map(|q| p.distance_squared(*q))
                .fold(f32::MAX, f32::min)
        })
        .reduce(|| f32::MAX, f32::min)
        .sqrt()
}

/// Thickness of the wall under a sample of the vertices: how far a ray going
/// straight in travels before it comes out again. Returns (vertex, thickness).
fn walls(
    program: &Program,
    mesh: &Mesh,
    positions: &[Vec3A],
    cell: f32,
    longest: f32,
) -> Vec<(usize, f32)> {
    let stride = (positions.len() / 12_000).max(1);
    (0..positions.len())
        .into_par_iter()
        .step_by(stride)
        .filter_map(|i| {
            let inward = -Vec3A::from(mesh.normals[i]);
            // The mesh vertex is within a fraction of a cell of the surface;
            // start a little inside so the ray does not leave at once.
            let mut t = cell * 0.3;
            while t < longest {
                let d = program.eval(positions[i] + inward * t);
                if d >= 0.0 {
                    break;
                }
                // The field is only an estimate deep inside some shapes, so
                // never stride more than a cell.
                t += (-d).clamp(cell * 0.15, cell);
            }
            // Under half a cell the mesh itself is not reliable.
            (t >= cell * 0.5).then_some((i, t))
        })
        .collect()
}

struct Surface {
    area: f32,
    /// Share of the area that faces down at less than 45 degrees.
    overhang_share: f32,
    bed_area: f32,
    bed_min: Vec3A,
    bed_max: Vec3A,
    center_of_mass: Vec3A,
    /// For each part, the area that faces down at less than 30 degrees, above
    /// the height where supports start to matter, and the lowest point of it.
    steep: HashMap<u16, (f32, f32)>,
}

/// One pass over the triangles: share of the area that overhangs, area lying
/// on the bed with its box, and the centre of mass.
fn surface(
    mesh: &Mesh,
    positions: &[Vec3A],
    floor: f32,
    cell: f32,
    volume: f64,
    support_from: f32,
) -> Surface {
    let (mut total, mut hanging, mut bed) = (0.0f64, 0.0f64, 0.0f64);
    let mut steep: HashMap<u16, (f32, f32)> = HashMap::new();
    let (mut bed_min, mut bed_max) = (Vec3A::MAX, Vec3A::MIN);
    let mut moment = glam::DVec3::ZERO;
    for t in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| positions[i as usize]);
        let cross = (b - a).cross(c - a);
        let area = cross.length() as f64 * 0.5;
        if area <= 0.0 {
            continue;
        }
        let normal = cross.normalize();
        total += area;
        let lowest = a.y.min(b.y).min(c.y);
        let highest = a.y.max(b.y).max(c.y);
        if highest < floor + cell * 0.3 && normal.y < -0.9 {
            bed += area;
            for p in [a, b, c] {
                bed_min = bed_min.min(p);
                bed_max = bed_max.max(p);
            }
        } else if normal.y < -std::f32::consts::FRAC_1_SQRT_2 && lowest > floor + cell * 0.75 {
            hanging += area;
            if normal.y < -SUPPORT_NORMAL && highest > support_from {
                let part = steep
                    .entry(mesh.parts[t[0] as usize])
                    .or_insert((0.0, f32::MAX));
                part.0 += area as f32;
                part.1 = part.1.min(lowest);
            }
        }
        // Centre of mass of the tetrahedron the triangle makes with the origin.
        let (a, b, c) = (a.as_dvec3(), b.as_dvec3(), c.as_dvec3());
        let signed = a.dot(b.cross(c)) / 6.0;
        moment += (a + b + c) * (signed / 4.0);
    }
    let center = if volume.abs() > 1e-12 {
        (moment / volume).as_vec3a()
    } else {
        Vec3A::ZERO
    };
    Surface {
        area: total as f32,
        overhang_share: (hanging / total.max(1e-12)) as f32,
        bed_area: bed as f32,
        bed_min,
        bed_max,
        center_of_mass: center,
        steep,
    }
}

struct Start {
    at: Vec3A,
    part: u16,
}

/// Places where printing would start in the air: a patch of material in a
/// layer with nothing under any of it, not even diagonally (a printer bridges
/// one cell sideways per layer, which is a 45 degree overhang).
fn islands(program: &Program, min: Vec3A, max: Vec3A, resolution: u32) -> Vec<Start> {
    let cell = (max - min).max_element() / resolution as f32;
    let dims = ((max - min) / cell).ceil().as_uvec3().max(glam::UVec3::ONE);
    let (nx, ny, nz) = (dims.x as usize, dims.y as usize, dims.z as usize);
    // Layers go up along Y; each is an X by Z grid of cell centres.
    let mut solid = vec![false; nx * ny * nz];
    solid
        .par_chunks_mut(nx * nz)
        .enumerate()
        .for_each(|(y, layer)| {
            for z in 0..nz {
                for x in 0..nx {
                    let p = min + (Vec3A::new(x as f32, y as f32, z as f32) + 0.5) * cell;
                    layer[x + nx * z] = program.eval(p) < 0.0;
                }
            }
        });
    let layer = |y: usize| &solid[nx * nz * y..nx * nz * (y + 1)];
    let around = |x: usize, z: usize| {
        (z.saturating_sub(1)..=(z + 1).min(nz - 1))
            .flat_map(move |k| (x.saturating_sub(1)..=(x + 1).min(nx - 1)).map(move |i| (i, k)))
    };
    // The first layer with material lies on the bed.
    let Some(first) = (0..ny).find(|y| layer(*y).iter().any(|s| *s)) else {
        return Vec::new();
    };
    let mut islands = Vec::new();
    let mut seen = vec![false; nx * nz];
    for y in first + 1..ny {
        let (here, below) = (layer(y), layer(y - 1));
        seen.fill(false);
        for start in 0..nx * nz {
            if !here[start] || seen[start] {
                continue;
            }
            // Flood one patch of this layer.
            let (mut supported, mut cells) = (false, Vec::new());
            let mut queue = vec![(start % nx, start / nx)];
            seen[start] = true;
            while let Some((x, z)) = queue.pop() {
                cells.push((x, z));
                for (i, k) in around(x, z) {
                    supported |= below[i + nx * k];
                    if here[i + nx * k] && !seen[i + nx * k] {
                        seen[i + nx * k] = true;
                        queue.push((i, k));
                    }
                }
            }
            if supported {
                continue;
            }
            let (sx, sz) = cells
                .iter()
                .fold((0.0, 0.0), |(a, b), (x, z)| (a + *x as f32, b + *z as f32));
            // The middle of a ring is empty: report the cell closest to it.
            let n = cells.len() as f32;
            let (cx, cz) = (sx / n, sz / n);
            let (x, z) = cells
                .iter()
                .copied()
                .min_by(|a, b| {
                    let far =
                        |c: &(usize, usize)| (c.0 as f32 - cx).powi(2) + (c.1 as f32 - cz).powi(2);
                    far(a).total_cmp(&far(b))
                })
                .unwrap_or((0, 0));
            let p = min + (Vec3A::new(x as f32, y as f32, z as f32) + 0.5) * cell;
            islands.push(Start {
                at: p,
                part: program.sample(p).part,
            });
        }
    }
    islands
}
