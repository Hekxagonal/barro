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

/// How far a piece that stands on one patch may go from it, up and sideways,
/// before the nozzle can knock it loose: the area of the patch times its
/// narrow side, over this, all in millimetres. Measured against a slicer
/// with square posts of 4 to 20 mm.
const ADHESION_MM2: f32 = 42.0;

/// The same for a patch among several, until its part joins the rest. The
/// slicer is stricter with these. Measured against it with four models, each
/// cut at two or three heights, and with test pieces. It refused feet up to
/// 57 and let through feet from 68 on, with one exception this number leaves
/// out: the tentacles of an octopus, refused at 70.
const JOINED_ADHESION_MM2: f32 = 62.0;

/// A patch that joins its neighbour within a layer or two of the printer is
/// not on its own for the slicer: under this height, in millimetres, it is
/// not looked at.
const MIN_RISE_MM: f32 = 0.3;

/// Side of the squares of the slice that finds what touches the bed, in
/// millimetres.
const FOOT_SLICE_MM: f32 = 0.25;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Height the piece will have, in millimetres. Turns every measure into
    /// millimetres and enables the print checks that need a real size.
    pub height_mm: Option<f32>,
    /// Millimetres per model unit, when the scene knows its real size: it
    /// is used instead of `height_mm`.
    pub mm_per_unit: Option<f32>,
    /// Walls thinner than this are reported.
    pub min_wall_mm: f32,
    /// Grid cells along the longest side of the model. Details smaller than
    /// one cell are not seen.
    pub resolution: u32,
    /// Judge the model as a piece to print: the bed, the walls, what hangs.
    /// Without it only loose pieces are an issue; everything is still
    /// measured.
    pub print: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            height_mm: None,
            mm_per_unit: None,
            min_wall_mm: DEFAULT_MIN_WALL_MM,
            resolution: 160,
            print: true,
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
    /// Millimetres per model unit, when a height was given: the height over
    /// the true height of the surface, which is the scale the export uses.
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
    /// How the model sits on the meshes it was built on, when there are any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<Fit>,
    /// False when the model is not made to be printed: `issues` and `notes`
    /// then say nothing about printing.
    pub print_checks: bool,
    /// What to fix, most serious first, in plain words. Empty when nothing
    /// was found.
    pub issues: Vec<String>,
    /// What the person who prints should know and that is not a defect of the
    /// model, such as the parts that need supports.
    pub notes: Vec<String>,
}

/// The model against the meshes that were read: whether it goes into them
/// and how near it comes.
#[derive(Clone, Debug, Serialize)]
pub struct Fit {
    /// The parts it was measured against.
    pub against: Vec<String>,
    /// How deep the model goes into them at most. Zero when it does not.
    pub intrusion: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intrusion_mm: Option<f32>,
    /// The smallest gap between the model and them. Zero when it goes in.
    pub clearance: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clearance_mm: Option<f32>,
    /// Where the model is deepest in them, or nearest to them.
    pub at: [f32; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// Both numbers are no finer than this: what a mesh loses on its grid.
    pub precision: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub precision_mm: Option<f32>,
}

/// A mesh the model was built on, to measure the model against.
#[derive(Clone, Copy)]
pub struct Against<'a> {
    /// The meshes, as one field.
    pub program: &'a Program,
    /// The names of the parts that read them.
    pub names: &'a [String],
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
    /// The model joins it to the largest piece with something thinner than a
    /// cell of this check: the mesh of the check broke it off, not the model.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub thin_link: bool,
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
    /// Parts that stand on the bed by a small patch of their own and rise
    /// too far before they join the rest, the most slender first (at most
    /// 6). Only with a height.
    pub slender: Vec<Slender>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Slender {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub at: [f32; 3],
    /// Narrow side of the patch on the bed.
    pub width_mm: f32,
    pub area_mm2: f32,
    /// How far it rises before it joins another part that stands on the bed,
    /// or to its top.
    pub rises_mm: f32,
    /// How far from the patch its part goes before that, up and sideways: a
    /// tail that lies low goes far without rising.
    pub reach_mm: f32,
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
    /// Middle of the box of the part, in model units: where it is.
    pub center: [f32; 3],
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

/// `v` with `digits` significant digits: for a number that is multiplied
/// again, such as the scale, where two decimals are too few.
fn significant(v: f32, digits: i32) -> f32 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let unit = 10f64.powi(digits - 1 - (v.abs() as f64).log10().floor() as i32);
    ((v as f64 * unit).round() / unit) as f32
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
    inspect_against(program, names, parts, options, None)
}

/// How the surface of the model sits on `against`: the point of it that is
/// deepest in, or nearest. The mesh of the check only says where to look;
/// the best places are then put on the surface itself.
fn fit(
    program: &Program,
    positions: &[Vec3A],
    cell: f32,
    against: Against,
    mm_per_unit: Option<f32>,
    name_of: impl Fn(u16) -> Option<String>,
) -> Fit {
    let reference = against.program;
    let mut nearest: Vec<(f32, usize)> = positions
        .par_iter()
        .enumerate()
        .map(|(i, p)| (reference.eval(*p), i))
        .collect();
    let most = nearest.len().min(96);
    nearest.select_nth_unstable_by(most - 1, |a, b| a.0.total_cmp(&b.0));
    let (value, at) = nearest[..most]
        .iter()
        .map(|&(_, i)| {
            let mut p = positions[i];
            for _ in 0..3 {
                p -= program.normal(p, 0.25 * cell) * program.eval(p);
            }
            (reference.eval(p), p)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((f32::INFINITY, Vec3A::ZERO));
    // As fine as the grid that says where the surface is there: a piece
    // of a mesh read in finer cells is measured in them.
    let read = reference.eval(at);
    let precision = reference
        .grids()
        .into_iter()
        .map(|(field, put)| ((field.eval(at - put) - read).abs(), field.slack()))
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .map_or(0.0, |(_, slack)| slack);
    let (intrusion, clearance) = ((-value).max(0.0), value.max(0.0));
    Fit {
        against: against.names.to_vec(),
        intrusion: round(intrusion),
        intrusion_mm: mm_per_unit.map(|s| round(intrusion * s)),
        clearance: round(clearance),
        clearance_mm: mm_per_unit.map(|s| round(clearance * s)),
        at: round3(at),
        part: name_of(program.sample(at).part),
        precision: round(precision),
        precision_mm: mm_per_unit.map(|s| round(precision * s)),
    }
}

/// As [`inspect`], and with `against`, also how the model sits on the meshes
/// it was built on.
pub fn inspect_against(
    program: &Program,
    names: &[String],
    parts: &[PartBox],
    options: Options,
    against: Option<Against>,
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
    // The size that is reported, and the scale with it, is the one of the
    // surface itself: the mesh above loses what is thinner than its cells,
    // and the export, with another grid, would not agree with it.
    let measured = program
        .extent()
        .map_or(size, |extent| Vec3A::from(extent.size()));
    let mm_per_unit = options
        .mm_per_unit
        .filter(|s| s.is_finite() && *s > 0.0)
        .or(options
            .height_mm
            .filter(|h| h.is_finite() && *h > 0.0 && measured.y > 0.0)
            .map(|h| h / measured.y));

    let solids = solids(&mesh, &positions);
    let total_volume: f64 = solids.iter().map(|s| s.volume).sum();
    let cavities = solids.iter().filter(|s| s.volume < 0.0).count();
    let mut pieces: Vec<&Solid> = solids.iter().filter(|s| s.volume > 0.0).collect();
    pieces.sort_by(|a, b| b.volume.total_cmp(&a.volume));
    let solid_volume: f64 = pieces.iter().map(|s| s.volume).sum();
    let main = (pieces.len() > 1).then(|| Near::new(&positions, &pieces[0].vertices, cell));
    // Each piece is measured and walked on its own, so all at once.
    let piece_reports: Vec<Piece> = pieces
        .par_iter()
        .enumerate()
        .map(|(i, solid)| {
            let gap = if i == 0 {
                0.0
            } else {
                gap(&positions, &pieces[0].vertices, &solid.vertices)
            };
            Piece {
                volume_share: round((solid.volume / solid_volume.max(1e-12)) as f32),
                center: round3((solid.min + solid.max) * 0.5),
                size: round3(solid.max - solid.min),
                part: name_of(solid.part),
                gap: round(gap),
                thin_link: i > 0
                    && i <= MOST_WALKS
                    && main.as_ref().is_some_and(|main| {
                        joined_thinly(program, &mesh, &positions, &solid.vertices, main, cell)
                    }),
            }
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
    let grid = Grid::sample(program, min, max, resolution.min(96));
    let islands = islands(program, &grid);
    let slender: Vec<(Foot, f32)> = mm_per_unit.map_or(Vec::new(), |scale| {
        let mut slender: Vec<(Foot, f32)> = feet(program, &grid, FOOT_SLICE_MM / scale)
            .into_iter()
            .filter_map(|foot| {
                let (width, rises) = (foot.width * scale, foot.rises * scale);
                let reach = foot.reach * scale;
                let hold = if foot.alone {
                    ADHESION_MM2
                } else {
                    JOINED_ADHESION_MM2
                };
                let limit = foot.area * scale * scale * width / hold;
                (reach > limit && rises > MIN_RISE_MM).then_some((foot, reach / limit.max(1e-6)))
            })
            .collect();
        slender.sort_by(|a, b| b.1.total_cmp(&a.1));
        slender
    });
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

    let on_bed = bed_area / footprint;
    let mut issues = Vec::new();
    // Every piece but the main one; none when the mesh has no solid.
    let others = piece_reports.get(1..).unwrap_or_default();
    let apart = others.iter().filter(|p| !p.thin_link).count();
    if apart > 0 {
        let loose: Vec<String> = others
            .iter()
            .filter(|p| !p.thin_link)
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
            apart + 1,
            loose.join(", ")
        ));
    }
    // What the mesh of this check broke off is not loose in the model.
    let mut broken: Vec<String> = Vec::new();
    for piece in others.iter().filter(|p| p.thin_link) {
        let name = piece
            .part
            .as_ref()
            .map_or("a part".to_string(), |n| format!("`{n}`"));
        if !broken.contains(&name) {
            broken.push(name);
        }
    }
    let fragments = others.len() - apart;
    let broken = (fragments > 0).then(|| {
        format!(
            "{} of {} {} thinner than a cell of this check ({}), so its mesh shows {} apart from the model, which does join {}. An export with a cell under half that thickness keeps the model whole; for a print, thicken the part there",
            if fragments == 1 { "a stretch" } else { "stretches" },
            broken.join(", "),
            if fragments == 1 { "is" } else { "are" },
            round(cell),
            if fragments == 1 { "a fragment".to_string() } else { format!("{fragments} fragments") },
            if fragments == 1 { "it" } else { "them" },
        )
    });
    if !options.print {
        // Nothing below is a defect of a model that is not printed.
    } else if bed_area <= 0.0 {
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
    // A sliver on the bed is already said above, and is the same defect.
    let sliver = bed_area <= 0.0 || on_bed < 0.03;
    let sliver = sliver || !options.print;
    if let (Some(scale), Some((first, _)), false) = (mm_per_unit, slender.first(), sliver) {
        let mut parts: Vec<String> = Vec::new();
        for (foot, _) in &slender {
            let name = name_of(program.sample(foot.at).part)
                .map_or("a part".to_string(), |n| format!("`{n}`"));
            if !parts.contains(&name) && parts.len() < 4 {
                parts.push(name);
            }
        }
        let what = if slender.len() == 1 {
            format!(
                "{} stands on the bed by a small patch of its own, {:.1} mm wide, and goes {:.0} mm from it before it joins the rest",
                parts[0],
                first.width * scale,
                first.reach * scale
            )
        } else {
            format!(
                "{} small patches on the bed ({}) each carry a part on their own: the worst is {:.1} mm wide and its part goes {:.0} mm from it before it joins the rest",
                slender.len(),
                parts.join(", "),
                first.width * scale,
                first.reach * scale
            )
        };
        issues.push(format!(
            "{what}. The nozzle can knock it loose. Cut the base higher with `flat_base(y: ...)` until the patch widens or joins its neighbour, make the part thicker where it touches the bed, or tell the person to print with a brim"
        ));
    }
    if let (Some(limit), Some(scale), Some(share)) = (limit, mm_per_unit, share_below) {
        if thinnest.1 < limit && options.print {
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
    if !options.print {
    } else if !islands.is_empty() {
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

    let fit = against.map(|against| fit(program, &positions, cell, against, mm_per_unit, name_of));
    if let Some(fit) = &fit {
        let named = fit
            .against
            .iter()
            .map(|name| format!("`{name}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let length = |units: f32, mm: Option<f32>| match mm {
            Some(mm) => format!("{mm} mm"),
            None => format!("{units}"),
        };
        if fit.intrusion > fit.precision {
            let first = fit.against.first().map_or("body", String::as_str);
            issues.insert(
                0,
                format!(
                    "the model goes {} into {named} at ({}, {}, {}){}: cut the mesh out of it, as in `carve(piece, offset({first}, by: 0.01), k: 0)` where 0.01 is the gap to leave, or move it out. It only does not matter for a piece that is exported together with the mesh",
                    length(fit.intrusion, fit.intrusion_mm),
                    fit.at[0],
                    fit.at[1],
                    fit.at[2],
                    fit.part
                        .as_ref()
                        .map_or(String::new(), |part| format!(", in `{part}`")),
                ),
            );
        }
    }

    let mut notes = Vec::new();
    notes.extend(broken);
    if let Some(fit) = &fit {
        let length = |units: f32, mm: Option<f32>| match mm {
            Some(mm) => format!("{mm} mm"),
            None => format!("{units}"),
        };
        if fit.intrusion <= fit.precision {
            notes.push(format!(
                "the model does not go into {}: the smallest gap is {} at ({}, {}, {}), give or take {}, which is what the mesh loses on its grid (`detail`)",
                fit.against
                    .iter()
                    .map(|name| format!("`{name}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
                length(fit.clearance, fit.clearance_mm),
                fit.at[0],
                fit.at[1],
                fit.at[2],
                length(fit.precision, fit.precision_mm),
            ));
        }
    }
    let named: Vec<String> = supports
        .iter()
        .filter_map(|s| name_of(s.0))
        .take(6)
        .map(|name| format!("`{name}`"))
        .collect();
    if !named.is_empty() && options.print {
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

    let model_height = measured.y.max(1e-12);
    Some(Report {
        size: round3(measured),
        volume: round(
            solid_volume as f32 + solids.iter().map(|s| s.volume.min(0.0)).sum::<f64>() as f32,
        ),
        mm_per_unit: mm_per_unit.map(|s| significant(s, 6)),
        size_mm: mm_per_unit.map(|s| round3(measured * s)),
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
            slender: slender
                .iter()
                .take(6)
                .map(|(foot, _)| {
                    let scale = mm_per_unit.unwrap_or(1.0);
                    Slender {
                        part: name_of(program.sample(foot.at).part),
                        at: round3(foot.at),
                        width_mm: round(foot.width * scale),
                        area_mm2: round(foot.area * scale * scale),
                        rises_mm: round(foot.rises * scale),
                        reach_mm: round(foot.reach * scale),
                    }
                })
                .collect(),
        },
        symmetry: Symmetry {
            mirrored_x,
            deviation: round(deviation / model_height),
        },
        parts: parts
            .iter()
            .map(|part| PartSize {
                name: part.name.clone(),
                center: round3(Vec3A::from(part.bounds.center())),
                size: round3(Vec3A::from(part.bounds.size())),
                height_share: round(part.bounds.size().y / model_height),
            })
            .collect(),
        fit,
        print_checks: options.print,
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

/// Loose pieces looked into, to tell a fragment from a part that is apart.
const MOST_WALKS: usize = 24;

/// The vertices of a piece, to ask whether a point is close to it.
struct Near {
    cell: f32,
    buckets: HashMap<[i32; 3], Vec<Vec3A>>,
}

impl Near {
    fn new(positions: &[Vec3A], vertices: &[u32], cell: f32) -> Near {
        let mut buckets: HashMap<[i32; 3], Vec<Vec3A>> = HashMap::new();
        for v in vertices {
            let p = positions[*v as usize];
            buckets.entry(Near::key(p, cell)).or_default().push(p);
        }
        Near { cell, buckets }
    }

    fn key(p: Vec3A, cell: f32) -> [i32; 3] {
        (p / cell).floor().as_ivec3().to_array()
    }

    /// Whether a vertex is within `reach` of `p`.
    fn within(&self, p: Vec3A, reach: f32) -> bool {
        let [x, y, z] = Near::key(p, self.cell);
        let ring = (reach / self.cell).ceil() as i32;
        (-ring..=ring).any(|i| {
            (-ring..=ring).any(|j| {
                (-ring..=ring).any(|k| {
                    self.buckets
                        .get(&[x + i, y + j, z + k])
                        .is_some_and(|bucket| {
                            bucket.iter().any(|q| q.distance_squared(p) < reach * reach)
                        })
                })
            })
        })
    }
}

/// Whether the model joins a loose piece to the main one with something the
/// mesh of the check is too coarse to show, such as the thin end of a tube.
///
/// Walks from inside the piece through the inside of the model, in steps of
/// an eighth of a cell, and says yes when the walk comes to the main piece.
/// A piece that is apart keeps the walk inside itself.
fn joined_thinly(
    program: &Program,
    mesh: &Mesh,
    positions: &[Vec3A],
    piece: &[u32],
    main: &Near,
    cell: f32,
) -> bool {
    /// Most steps of one walk: a fragment and the thin stretch beside it.
    const BUDGET: usize = 150_000;
    let step = cell / 8.0;
    // How far out of the model a point may be and still count as in it: the
    // model is found again by going down the field, never exactly.
    let slack = 0.05 * step;
    // There when it is beside the main piece and has left its own behind: a
    // piece that is apart by a hair is beside the main one only where it is
    // beside itself too.
    // The walk only asks whether a place is in the model or within a step of
    // it, so the field that is exact that near and cheaper beyond will do:
    // it leaves out what of a sweep or a shell is far from the place.
    let reach = 2.0 * step;
    let field = |p: Vec3A| program.eval_near(p, reach);
    let normal = |p: Vec3A, eps: f32| {
        let (dx, dy, dz) = (Vec3A::X * eps, Vec3A::Y * eps, Vec3A::Z * eps);
        Vec3A::new(
            field(p + dx) - field(p - dx),
            field(p + dy) - field(p - dy),
            field(p + dz) - field(p - dz),
        )
        .try_normalize()
        .unwrap_or(Vec3A::Y)
    };
    let own = Near::new(positions, piece, cell);
    let there = |p: Vec3A| main.within(p, 0.25 * cell) && !own.within(p, cell);
    let origin = positions[piece[0] as usize];
    let at = |node: [i32; 3]| origin + Vec3A::from(node.map(|c| c as f32)) * step;
    // The place of the model a point of the lattice stands for: itself when
    // it is inside, and otherwise the model within a step of it, so that a
    // stretch thinner than the steps, with no point of the lattice inside
    // it, is still walked.
    let inside = |p: Vec3A| -> Option<Vec3A> {
        let mut q = p;
        for _ in 0..4 {
            let d = field(q);
            if d <= slack {
                return Some(q);
            }
            if d > 0.9 * step {
                return None;
            }
            q -= normal(q, 0.1 * step) * d;
            if q.distance(p) > step {
                return None;
            }
        }
        None
    };
    // Two places are joined when the model does not stop between them: a gap
    // between two pieces, however narrow, is not walked over.
    let joined = |a: Vec3A, b: Vec3A| {
        [0.25, 0.5, 0.75]
            .iter()
            .all(|t| field(a.lerp(b, *t)) <= slack)
    };
    let mut seen: HashMap<[i32; 3], Vec3A> = HashMap::new();
    let mut queue: std::collections::VecDeque<[i32; 3]> = std::collections::VecDeque::new();
    // Start just under the surface of the piece, at a few of its vertices.
    for v in piece.iter().step_by((piece.len() / 32).max(1)) {
        let (p, n) = (
            positions[*v as usize],
            Vec3A::from(mesh.normals[*v as usize]),
        );
        let node = ((p - n * step - origin) / step)
            .round()
            .as_ivec3()
            .to_array();
        if let (false, Some(place)) = (seen.contains_key(&node), inside(at(node))) {
            seen.insert(node, place);
            queue.push_back(node);
        }
    }
    while let Some(node) = queue.pop_front() {
        let place = seen[&node];
        if there(place) {
            return true;
        }
        if seen.len() > BUDGET {
            return false;
        }
        for (axis, way) in [(0, 1), (0, -1), (1, 1), (1, -1), (2, 1), (2, -1)] {
            let mut next = node;
            next[axis] += way;
            if seen.contains_key(&next) {
                continue;
            }
            if let Some(beside) = inside(at(next)).filter(|beside| joined(place, *beside)) {
                seen.insert(next, beside);
                queue.push_back(next);
            }
        }
    }
    false
}

/// Smallest distance between the vertices of two pieces.
///
/// A sample of each gives a first distance, which is never too small; then
/// only the vertices of each piece that are within it of the box of the
/// other can be closer, and those are all compared, unless they are so many
/// that a sample of them has to do.
fn gap(positions: &[Vec3A], a: &[u32], b: &[u32]) -> f32 {
    /// Most pairs compared.
    const PAIRS: usize = 400_000_000;
    let closest = |a: &[Vec3A], b: &[Vec3A]| -> f32 {
        a.par_iter()
            .map(|p| {
                b.iter()
                    .map(|q| p.distance_squared(*q))
                    .fold(f32::MAX, f32::min)
            })
            .reduce(|| f32::MAX, f32::min)
            .sqrt()
    };
    let points = |set: &[u32], stride: usize| -> Vec<Vec3A> {
        set.iter()
            .step_by(stride)
            .map(|i| positions[*i as usize])
            .collect()
    };
    let first = closest(
        &points(a, (a.len() / 1500).max(1)),
        &points(b, (b.len() / 1500).max(1)),
    );
    let (all_a, all_b) = (points(a, 1), points(b, 1));
    let bounds = |set: &[Vec3A]| {
        set.iter().fold((Vec3A::MAX, Vec3A::MIN), |(low, high), p| {
            (low.min(*p), high.max(*p))
        })
    };
    let beside = |set: &[Vec3A], (low, high): (Vec3A, Vec3A)| -> Vec<Vec3A> {
        set.iter()
            .filter(|p| (**p - p.clamp(low, high)).length() <= first)
            .copied()
            .collect()
    };
    let (near_a, near_b) = (
        beside(&all_a, bounds(&all_b)),
        beside(&all_b, bounds(&all_a)),
    );
    let pairs = near_a.len().saturating_mul(near_b.len());
    let stride = (pairs as f64 / PAIRS as f64).sqrt().ceil().max(1.0) as usize;
    let thin = |set: Vec<Vec3A>| -> Vec<Vec3A> { set.into_iter().step_by(stride).collect() };
    first.min(closest(&thin(near_a), &thin(near_b)))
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

/// The model as layers of cells, as a printer builds it: layers go up along
/// Y and each is an X by Z grid of cell centres.
struct Grid {
    solid: Vec<bool>,
    nx: usize,
    ny: usize,
    nz: usize,
    cell: f32,
    min: Vec3A,
}

impl Grid {
    fn sample(program: &Program, min: Vec3A, max: Vec3A, resolution: u32) -> Self {
        let cell = (max - min).max_element() / resolution as f32;
        let dims = ((max - min) / cell).ceil().as_uvec3().max(glam::UVec3::ONE);
        let (nx, ny, nz) = (dims.x as usize, dims.y as usize, dims.z as usize);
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
        Self {
            solid,
            nx,
            ny,
            nz,
            cell,
            min,
        }
    }

    fn layer(&self, y: usize) -> &[bool] {
        &self.solid[self.nx * self.nz * y..self.nx * self.nz * (y + 1)]
    }

    /// The cell and the eight around it, inside the layer.
    fn around(&self, x: usize, z: usize) -> impl Iterator<Item = (usize, usize)> {
        let (nx, nz) = (self.nx, self.nz);
        (z.saturating_sub(1)..=(z + 1).min(nz - 1))
            .flat_map(move |k| (x.saturating_sub(1)..=(x + 1).min(nx - 1)).map(move |i| (i, k)))
    }

    /// The first layer with material: it lies on the bed.
    fn first(&self) -> Option<usize> {
        (0..self.ny).find(|y| self.layer(*y).iter().any(|s| *s))
    }
}

/// A cell of a layer, by its place along X and along Z.
type Cell = (usize, usize);

/// What stands on the bed by one patch of its own.
struct Foot {
    /// A point inside it, just above the bed.
    at: Vec3A,
    /// Narrow side of the patch.
    width: f32,
    area: f32,
    /// How far it rises before it joins another foot, or to its top.
    rises: f32,
    /// How far from the patch the part goes before that: up and sideways.
    reach: f32,
    /// It is the only patch on the bed.
    alone: bool,
}

/// Follows every patch of the first layer upwards, layer by layer, until it
/// joins another one. The size of a patch comes from the mesh, which is finer
/// than the cells.
fn feet(program: &Program, grid: &Grid, fine: f32) -> Vec<Foot> {
    const NONE: u32 = u32::MAX;
    let (nx, nz) = (grid.nx, grid.nz);
    let Some(first) = grid.first() else {
        return Vec::new();
    };
    // Labels the patches of a layer; `below` gives each cell under it a group.
    let label = |y: usize, found: &mut dyn FnMut(&[Cell]) -> u32| -> Vec<u32> {
        let here = grid.layer(y);
        let mut labels = vec![NONE; nx * nz];
        let mut seen = vec![false; nx * nz];
        for start in 0..nx * nz {
            if !here[start] || seen[start] {
                continue;
            }
            let mut cells = Vec::new();
            let mut queue = vec![(start % nx, start / nx)];
            seen[start] = true;
            while let Some((x, z)) = queue.pop() {
                cells.push((x, z));
                for (i, k) in grid.around(x, z) {
                    if here[i + nx * k] && !seen[i + nx * k] {
                        seen[i + nx * k] = true;
                        queue.push((i, k));
                    }
                }
            }
            let id = found(&cells);
            for (x, z) in &cells {
                labels[x + nx * z] = id;
            }
        }
        labels
    };

    // The patches of the first layer.
    let mut patches: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut below = label(first, &mut |cells| {
        patches.push(cells.to_vec());
        patches.len() as u32 - 1
    });
    let count = patches.len();
    // Groups of patches that have joined; `joined` is the layer where a
    // patch first met another, `top` the last layer its group was seen in.
    let mut group: Vec<u32> = (0..count as u32).collect();
    fn find(group: &mut [u32], mut i: u32) -> u32 {
        while group[i as usize] != i {
            group[i as usize] = group[group[i as usize] as usize];
            i = group[i as usize];
        }
        i
    }
    let mut joined: Vec<Option<usize>> = vec![None; count];
    let mut top = vec![first; count];
    // The box, in cells, of all a group carries; `carried` keeps the one a
    // patch had when it first met another.
    let mut extent: Vec<[usize; 4]> = patches.iter().map(|cells| box_of(cells)).collect();
    let mut carried: Vec<Option<[usize; 4]>> = vec![None; count];
    for y in first + 1..grid.ny {
        let mut merges: Vec<Vec<u32>> = Vec::new();
        let labels = {
            let below = &below;
            let group = &mut group;
            let top = &mut top;
            let extent = &mut extent;
            label(y, &mut |cells| {
                let mut under: Vec<u32> = Vec::new();
                for (x, z) in cells {
                    for (i, k) in grid.around(*x, *z) {
                        let id = below[i + nx * k];
                        if id != NONE {
                            let root = find(group, id);
                            if !under.contains(&root) {
                                under.push(root);
                            }
                        }
                    }
                }
                let Some(&root) = under.first() else {
                    return NONE;
                };
                for r in &under {
                    top[*r as usize] = y;
                }
                if under.len() > 1 {
                    merges.push(under);
                } else {
                    extent[root as usize] = grow(extent[root as usize], box_of(cells));
                }
                root
            })
        };
        for under in merges {
            let roots: Vec<u32> = under.iter().map(|r| find(&mut group, *r)).collect();
            for patch in 0..count as u32 {
                let root = find(&mut group, patch);
                if roots.contains(&root) && joined[patch as usize].is_none() {
                    joined[patch as usize] = Some(y);
                    carried[patch as usize] = Some(extent[root as usize]);
                }
            }
            for r in &roots[1..] {
                let (a, b) = (find(&mut group, roots[0]), find(&mut group, *r));
                group[b as usize] = a;
                top[a as usize] = top[a as usize].max(top[b as usize]);
                extent[a as usize] = grow(extent[a as usize], extent[b as usize]);
            }
        }
        if labels.iter().all(|l| *l == NONE) {
            break;
        }
        below = labels;
    }

    // What touches the bed, from a fine slice just above it: two toes that
    // the cells see as one foot are two patches here.
    let floor = grid.min.y;
    let first_labels = {
        let mut labels = vec![NONE; nx * nz];
        for (id, cells) in patches.iter().enumerate() {
            for (x, z) in cells {
                labels[x + nx * z] = id as u32;
            }
        }
        labels
    };
    let flats = flats(program, grid, fine);

    // The largest flat patch over a patch of cells is followed through the
    // cells; a smaller one beside it, or one the cells do not see, is looked
    // at on its own, close up.
    let mut taken = vec![false; count];
    flats
        .iter()
        .map(|flat| {
            let at = (flat.inside - grid.min) / grid.cell;
            let (x, z) = (
                (at.x.max(0.0) as usize).min(nx - 1),
                (at.z.max(0.0) as usize).min(nz - 1),
            );
            let cells = grid
                .around(x, z)
                .map(|(i, k)| first_labels[i + nx * k])
                .find(|id| *id != NONE)
                .filter(|id| !std::mem::replace(&mut taken[*id as usize], true));
            let (rises, sideways) = match cells {
                Some(id) => {
                    let root = find(&mut group, id) as usize;
                    let until = joined[id as usize].unwrap_or(top[root] + 1);
                    let [x0, x1, z0, z1] = carried[id as usize].unwrap_or(extent[root]);
                    let far = |from: f32, lo: usize, hi: usize, origin: f32| {
                        (from - (origin + lo as f32 * grid.cell))
                            .abs()
                            .max((origin + (hi + 1) as f32 * grid.cell - from).abs())
                    };
                    (
                        (until - first) as f32 * grid.cell,
                        far(flat.inside.x, x0, x1, grid.min.x).hypot(far(
                            flat.inside.z,
                            z0,
                            z1,
                            grid.min.z,
                        )),
                    )
                }
                None => rise_of(program, floor, flat),
            };
            Foot {
                at: Vec3A::new(flat.inside.x, floor + grid.cell * 0.5, flat.inside.z),
                width: (flat.hi.x - flat.lo.x).min(flat.hi.z - flat.lo.z),
                area: flat.area,
                rises,
                reach: rises.hypot(sideways),
                alone: flats.len() == 1,
            }
        })
        .collect()
}

/// The box of some cells of a layer: the least and the most along X, then
/// along Z.
fn box_of(cells: &[Cell]) -> [usize; 4] {
    cells
        .iter()
        .fold([usize::MAX, 0, usize::MAX, 0], |b, (x, z)| {
            [b[0].min(*x), b[1].max(*x), b[2].min(*z), b[3].max(*z)]
        })
}

fn grow(a: [usize; 4], b: [usize; 4]) -> [usize; 4] {
    [
        a[0].min(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].max(b[3]),
    ]
}

/// A patch of the model on the bed.
struct Flat {
    area: f32,
    lo: Vec3A,
    hi: Vec3A,
    /// A point of the patch, the closest to its middle.
    inside: Vec3A,
}

/// The patches of the model on the bed, the largest first: a slice just above
/// the bed, in squares `fine` wide.
fn flats(program: &Program, grid: &Grid, fine: f32) -> Vec<Flat> {
    let size = Vec3A::new(grid.nx as f32, 0.0, grid.nz as f32) * grid.cell;
    let fine = fine.max(size.max_element() / 1000.0);
    let (nx, nz) = (
        (size.x / fine).ceil() as usize + 1,
        (size.z / fine).ceil() as usize + 1,
    );
    let point = |x: usize, z: usize| {
        Vec3A::new(
            grid.min.x + (x as f32 + 0.5) * fine,
            grid.min.y + fine * 0.4,
            grid.min.z + (z as f32 + 0.5) * fine,
        )
    };
    let mut solid = vec![false; nx * nz];
    solid.par_chunks_mut(nx).enumerate().for_each(|(z, row)| {
        for (x, cell) in row.iter_mut().enumerate() {
            *cell = program.eval(point(x, z)) < 0.0;
        }
    });
    let mut flats = Vec::new();
    let mut seen = vec![false; nx * nz];
    for start in 0..nx * nz {
        if !solid[start] || seen[start] {
            continue;
        }
        let mut cells = Vec::new();
        let mut queue = vec![(start % nx, start / nx)];
        seen[start] = true;
        while let Some((x, z)) = queue.pop() {
            cells.push((x, z));
            for (i, k) in [
                (x.wrapping_sub(1), z),
                (x + 1, z),
                (x, z.wrapping_sub(1)),
                (x, z + 1),
            ] {
                if i < nx && k < nz && solid[i + nx * k] && !seen[i + nx * k] {
                    seen[i + nx * k] = true;
                    queue.push((i, k));
                }
            }
        }
        let n = cells.len() as f32;
        let (sx, sz) = cells
            .iter()
            .fold((0.0, 0.0), |(a, b), (x, z)| (a + *x as f32, b + *z as f32));
        let far = |c: &Cell| (c.0 as f32 - sx / n).powi(2) + (c.1 as f32 - sz / n).powi(2);
        let Some(middle) = cells
            .iter()
            .copied()
            .min_by(|a, b| far(a).total_cmp(&far(b)))
        else {
            continue;
        };
        let (lo, hi) = cells.iter().fold(
            ((usize::MAX, usize::MAX), (0, 0)),
            |(lo, hi): (Cell, Cell), (x, z)| {
                ((lo.0.min(*x), lo.1.min(*z)), (hi.0.max(*x), hi.1.max(*z)))
            },
        );
        flats.push(Flat {
            area: n * fine * fine,
            lo: point(lo.0, lo.1) - Vec3A::new(fine, 0.0, fine) * 0.5,
            hi: point(hi.0, hi.1) + Vec3A::new(fine, 0.0, fine) * 0.5,
            inside: point(middle.0, middle.1),
        });
    }
    // The largest first, in an order that does not change from run to run.
    flats.sort_by(|a, b| {
        b.area
            .total_cmp(&a.area)
            .then(a.inside.x.total_cmp(&b.inside.x))
            .then(a.inside.z.total_cmp(&b.inside.z))
    });
    flats
}

/// How far a small patch rises as a thing of its own: slices are taken above
/// it, an eighth of its width apart, until the material over its centre
/// spreads well beyond the patch (it joined something) or ends. Looks no
/// further than three times its width. Returns the height, and how far
/// sideways the material went before that.
fn rise_of(program: &Program, floor: f32, flat: &Flat) -> (f32, f32) {
    let size = flat.hi - flat.lo;
    let width = size.x.min(size.z).max(1e-5);
    let reach = size.x.max(size.z);
    let cell = width / 6.0;
    let lo = Vec3A::new(flat.lo.x - reach, 0.0, flat.lo.z - reach);
    let nx = (((size.x + 2.0 * reach) / cell).ceil() as usize + 1).min(160);
    let nz = (((size.z + 2.0 * reach) / cell).ceil() as usize + 1).min(160);
    let start = (
        (((flat.inside.x - lo.x) / cell) as usize).min(nx - 1),
        (((flat.inside.z - lo.z) / cell) as usize).min(nz - 1),
    );
    let mut sideways = 0.0f32;
    for step in 1..=24 {
        let height = step as f32 * width / 8.0;
        let solid = |x: usize, z: usize| {
            let p = Vec3A::new(
                lo.x + (x as f32 + 0.5) * cell,
                floor + height,
                lo.z + (z as f32 + 0.5) * cell,
            );
            program.eval(p) < 0.0
        };
        if !solid(start.0, start.1) {
            return (height, sideways);
        }
        let mut widest = 0.0f32;
        let mut seen = vec![false; nx * nz];
        let mut queue = vec![start];
        seen[start.0 + nx * start.1] = true;
        while let Some((x, z)) = queue.pop() {
            if x == 0 || z == 0 || x == nx - 1 || z == nz - 1 {
                return (height, sideways);
            }
            widest =
                widest.max((x as f32 - start.0 as f32).hypot(z as f32 - start.1 as f32) * cell);
            for (i, k) in [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)] {
                if !seen[i + nx * k] {
                    seen[i + nx * k] = true;
                    if solid(i, k) {
                        queue.push((i, k));
                    }
                }
            }
        }
        sideways = sideways.max(widest);
    }
    (3.0 * width, sideways)
}

/// Places where printing would start in the air: a patch of material in a
/// layer with nothing under any of it, not even diagonally (a printer bridges
/// one cell sideways per layer, which is a 45 degree overhang).
fn islands(program: &Program, grid: &Grid) -> Vec<Start> {
    let (nx, ny, nz) = (grid.nx, grid.ny, grid.nz);
    let (min, cell) = (grid.min, grid.cell);
    let layer = |y: usize| grid.layer(y);
    let around = |x: usize, z: usize| grid.around(x, z);
    let Some(first) = grid.first() else {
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
