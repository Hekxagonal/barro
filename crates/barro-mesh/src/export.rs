//! Writes a mesh to the file formats other programs read.
//!
//! The model is relative: its real size only exists here, from the target
//! height. STL and 3MF are in millimetres with Z up and the piece sitting on
//! `z = 0`, as slicers expect. OBJ is in millimetres and GLB in metres (its
//! unit by specification), both with Y up like the model.

use std::fmt::Write as _;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use barro_sdf::Program;

use crate::{try_extract_shifted, Mesh, MeshOptions, TooFine, MAX_CELLS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Stl,
    ThreeMf,
    Glb,
    Obj,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Stl, Format::ThreeMf, Format::Glb, Format::Obj];

    /// The format of a file extension, without the dot, in any case.
    pub fn from_extension(extension: &str) -> Option<Format> {
        match extension.to_ascii_lowercase().as_str() {
            "stl" => Some(Format::Stl),
            "3mf" => Some(Format::ThreeMf),
            "glb" => Some(Format::Glb),
            "obj" => Some(Format::Obj),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::Stl => "stl",
            Format::ThreeMf => "3mf",
            Format::Glb => "glb",
            Format::Obj => "obj",
        }
    }

    /// True for the formats written with Z up, for slicers.
    pub fn z_up(self) -> bool {
        matches!(self, Format::Stl | Format::ThreeMf)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ExportOptions {
    pub format: Format,
    /// Height of the piece, in millimetres. Everything else scales with it.
    pub height_mm: f32,
    /// Millimetres per model unit, when the scene knows its real size: the
    /// piece is then as tall as that makes it, and `height_mm` is not read.
    pub mm_per_unit: Option<f32>,
    /// Grid cells along the longest side of the model.
    pub resolution: u32,
    /// Side of a grid cell in millimetres, instead of `resolution`: the same
    /// detail for a piece of any size. What a grid costs follows the surface
    /// of the piece, so a long thin one can have up to [`MAX_CELLS`] cells
    /// along its length; a cell too small for the piece is refused, with the
    /// smallest one that it can have.
    pub cell_mm: Option<f32>,
    /// Most triangles the file may have. A mesh with more is thinned where
    /// the surface is flat; `None` keeps every triangle of the grid.
    pub max_triangles: Option<usize>,
}

/// What was written.
#[derive(Clone, Debug)]
pub struct Report {
    pub triangles: usize,
    /// Triangles the mesh had before it was thinned, when it was.
    pub thinned_from: Option<usize>,
    pub vertices: usize,
    /// Closed, consistently oriented and not touching itself: ready to slice.
    pub watertight: bool,
    /// Edges with a hole next to them. A slicer may refuse the file.
    pub open_edges: usize,
    /// Edges where the closed surface touches itself. Slicers usually cope.
    pub pinched_edges: usize,
    /// Solid pieces in the file. More than one is parts that do not touch,
    /// or a part thinner than a cell of the grid, which the grid breaks up.
    pub pieces: usize,
    /// Width (X), depth (Z of the model) and height (Y of the model) of the
    /// mesh, in millimetres. The height is the one asked for, less what the
    /// grid lost of a tip thinner than its cells.
    pub size_mm: [f32; 3],
    /// Millimetres per model unit: the height asked for over the true height
    /// of the surface. It does not change with the resolution.
    pub mm_per_unit: f32,
    pub bytes: u64,
}

impl Report {
    /// What to tell whoever asked for the file when it is not one solid: a
    /// closed mesh in loose pieces is not what "watertight" promises.
    pub fn loose(&self) -> Option<String> {
        (self.pieces > 1).then(|| {
            format!(
                "in {} separate pieces: parts that do not touch, or one thinner than a cell of the grid, which a smaller cell keeps whole",
                self.pieces
            )
        })
    }
}

/// A mesh ready to write, and how clean it is.
struct Built {
    mesh: Mesh,
    thinned_from: Option<usize>,
    open_edges: usize,
    pinched_edges: usize,
}

/// Meshes `program` with sharp vertices at `resolution` cells, and thins the
/// mesh to `max_triangles` when it has more.
fn build(
    program: &Program,
    resolution: u32,
    max_triangles: Option<usize>,
) -> Result<Built, TooFine> {
    // A pinched edge depends on where the grid falls on the model: other
    // placements are tried, and the cleanest mesh is kept.
    const SHIFTS: [[f32; 3]; 8] = [
        [0.0, 0.0, 0.0],
        [0.37, 0.37, 0.37],
        [0.71, 0.19, 0.53],
        [0.19, 0.53, 0.71],
        [0.53, 0.71, 0.19],
        [0.29, 0.83, 0.11],
        [0.61, 0.07, 0.43],
        [0.89, 0.41, 0.67],
    ];
    let mesh_options = MeshOptions {
        resolution,
        sharp: true,
    };
    let mut best: Option<(Mesh, (usize, usize))> = None;
    for shift in SHIFTS {
        let mesh = try_extract_shifted(program, mesh_options, shift.into())?;
        let defects = mesh.edge_defects();
        if best.as_ref().is_none_or(|(_, kept)| defects < *kept) {
            best = Some((mesh, defects));
        }
        if defects == (0, 0) {
            break;
        }
    }
    let (mut mesh, (mut open_edges, mut pinched_edges)) =
        best.expect("at least one placement was tried");
    let mut thinned_from = None;
    if let Some(budget) = max_triangles.filter(|b| *b < mesh.triangle_count()) {
        let mut thin = crate::decimate(&mesh, budget);
        // Back onto the surface, by less than the cell the vertices came from.
        let cell = program.bounds().size().max_element() / resolution.max(1) as f32;
        thin.refit(program, cell);
        let defects = thin.edge_defects();
        // Thinning must not cost a clean mesh.
        if defects <= (open_edges, pinched_edges) && thin.triangle_count() < mesh.triangle_count() {
            thinned_from = Some(mesh.triangle_count());
            (mesh, (open_edges, pinched_edges)) = (thin, defects);
        }
    }
    Ok(Built {
        mesh,
        thinned_from,
        open_edges,
        pinched_edges,
    })
}

/// [`build`] for `what`, with a grid its surface does not fit in said in
/// millimetres.
fn build_piece(
    program: &Program,
    resolution: u32,
    options: &ExportOptions,
    mm_per_unit: f32,
    what: &str,
) -> io::Result<Built> {
    build(program, resolution, options.max_triangles).map_err(|fits| {
        let longest_mm = program.bounds().size().max_element() * mm_per_unit;
        let asked = longest_mm / resolution as f32;
        let smallest = smallest_cell(longest_mm, fits.cells);
        invalid(&format!(
            "a cell of {asked:.3} mm is too small for {what}: the surface is too large for that many cells. The smallest cell for it is about {smallest} mm; for a smaller one, export it in parts, each on a grid of its own"
        ))
    })
}

/// The side of a cell, in millimetres, when `cells` of them go along
/// `longest_mm`, rounded up to two digits that mean something.
fn smallest_cell(longest_mm: f32, cells: u32) -> String {
    let cell = longest_mm / cells.max(1) as f32;
    let digits = (1 - cell.log10().floor() as i32).clamp(0, 6);
    let unit = 10f32.powi(digits);
    format!("{:.*}", digits as usize, (cell * unit).ceil() / unit)
}

impl Built {
    fn report(&self, mm_per_unit: f32, bytes: u64) -> Report {
        let (min, max) = corners(&self.mesh);
        Report {
            triangles: self.mesh.triangle_count(),
            thinned_from: self.thinned_from,
            vertices: self.mesh.positions.len(),
            watertight: self.open_edges == 0 && self.pinched_edges == 0,
            open_edges: self.open_edges,
            pinched_edges: self.pinched_edges,
            pieces: self.mesh.solids(),
            size_mm: [
                (max[0] - min[0]) * mm_per_unit,
                (max[2] - min[2]) * mm_per_unit,
                (max[1] - min[1]) * mm_per_unit,
            ],
            mm_per_unit,
            bytes,
        }
    }
}

/// The scale that makes `whole` `height_mm` tall, in millimetres per unit,
/// or the one the scene already knows, and the height its lowest point is at. Both come from the surface, not
/// from a mesh: a grid that loses a thin tip makes a shorter mesh, and must
/// not make a larger piece.
fn scale(whole: &Program, options: &ExportOptions) -> io::Result<(f32, f32)> {
    let height_mm = options.height_mm;
    let known = options.mm_per_unit.filter(|s| s.is_finite() && *s > 0.0);
    if known.is_none() && !(height_mm.is_finite() && height_mm > 0.0) {
        return Err(invalid("the height must be greater than zero"));
    }
    let extent = whole
        .extent()
        .filter(|extent| extent.size().y > 0.0)
        .ok_or_else(|| invalid("the model has no surface to export"))?;
    Ok((known.unwrap_or(height_mm / extent.size().y), extent.min.y))
}

/// Grid cells along the longest side of `program`: the ones asked for, or as
/// many as cells of `cell_mm` it takes. `what` names the piece in the error.
fn cells(
    program: &Program,
    options: &ExportOptions,
    mm_per_unit: f32,
    what: &str,
) -> io::Result<u32> {
    let Some(cell_mm) = options.cell_mm else {
        return Ok(options.resolution);
    };
    if !(cell_mm.is_finite() && cell_mm > 0.0) {
        return Err(invalid("the cell must be greater than zero"));
    }
    let longest_mm = program.bounds().size().max_element() * mm_per_unit;
    let cells = (longest_mm / cell_mm).ceil();
    if cells > MAX_CELLS as f32 {
        return Err(invalid(&format!(
            "a cell of {cell_mm} mm asks for {cells} cells along the longest side of {what}, and the most is {MAX_CELLS}: use a cell of at least {} mm",
            smallest_cell(longest_mm, MAX_CELLS)
        )));
    }
    // A piece of a few cells is still meshed with enough of them to close.
    Ok((cells as u32).max(8))
}

/// Meshes `program` at full resolution and writes it to `path`, scaled to
/// `height_mm` tall.
pub fn export(program: &Program, path: &Path, options: ExportOptions) -> io::Result<Report> {
    let (mm_per_unit, _) = scale(program, &options)?;
    let resolution = cells(program, &options, mm_per_unit, "the model")?;
    let built = build_piece(program, resolution, &options, mm_per_unit, "the model")?;
    let (bytes, _) = encode_scaled(&built.mesh, options.format, mm_per_unit)?;
    std::fs::write(path, &bytes)?;
    Ok(built.report(mm_per_unit, bytes.len() as u64))
}

/// A part to write on its own.
pub struct Piece<'a> {
    pub name: &'a str,
    pub program: &'a Program,
}

/// What [`export_in_place`] wrote.
#[derive(Clone, Debug)]
pub struct InPlace {
    /// Millimetres per model unit, the same for every part.
    pub mm_per_unit: f32,
    /// The files, in the order of the parts: one for all of them, or one
    /// for each part in a format that holds a single mesh.
    pub files: Vec<PathBuf>,
    /// Each part by name; `bytes` is the size of the file it is in.
    pub parts: Vec<(String, Report)>,
}

/// Meshes each of `pieces` on a grid of its own and writes them where they
/// are in `whole`, all at the scale that makes `whole` `height_mm` tall: put
/// together again they are the model.
///
/// GLB, OBJ and 3MF hold one object for each part, under its name, in the
/// file `path`. STL holds a single mesh: each part goes to a file of its own,
/// `path` with the name of the part added, unless there is only one part.
/// In the formats with Z up the lowest point of `whole` is on `z = 0`, so a
/// part that does not touch the bed in the model does not touch it here.
///
/// `resolution` counts cells along the longest side of each part, and
/// `max_triangles` is for each part.
pub fn export_in_place(
    pieces: &[Piece],
    whole: &Program,
    path: &Path,
    options: ExportOptions,
) -> io::Result<InPlace> {
    if pieces.is_empty() {
        return Err(invalid("there is no part to export"));
    }
    let (mm_per_unit, floor) = scale(whole, &options)?;
    let mut built = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let what = format!("`{}`", piece.name);
        let resolution = cells(piece.program, &options, mm_per_unit, &what)?;
        let part = build_piece(piece.program, resolution, &options, mm_per_unit, &what)?;
        if part.mesh.is_empty() {
            return Err(invalid(&format!("{what} has no surface to export")));
        }
        built.push(part);
    }
    let objects: Vec<Object> = pieces
        .iter()
        .zip(&built)
        .map(|(piece, part)| Object {
            name: piece.name,
            positions: placed(&part.mesh, options.format, mm_per_unit, floor),
            mesh: &part.mesh,
        })
        .collect();

    let mut files = Vec::new();
    let mut sizes = Vec::new();
    if options.format == Format::Stl && objects.len() > 1 {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        for object in &objects {
            let safe: String = object
                .name
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let file = path.with_file_name(format!("{stem}-{safe}.stl"));
            let bytes = write(options.format, std::slice::from_ref(object))?;
            std::fs::write(&file, &bytes)?;
            files.push(file);
            sizes.push(bytes.len() as u64);
        }
    } else {
        let bytes = write(options.format, &objects)?;
        std::fs::write(path, &bytes)?;
        files.push(path.to_path_buf());
        sizes = vec![bytes.len() as u64; objects.len()];
    }
    Ok(InPlace {
        mm_per_unit,
        files,
        parts: pieces
            .iter()
            .zip(&built)
            .zip(sizes)
            .map(|((piece, part), bytes)| (piece.name.to_string(), part.report(mm_per_unit, bytes)))
            .collect(),
    })
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}

/// The lowest and the highest corner of the box of `mesh`.
fn corners(mesh: &Mesh) -> ([f32; 3], [f32; 3]) {
    let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &mesh.positions {
        for i in 0..3 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    (min, max)
}

/// The scale, in millimetres per unit, that makes `mesh` itself `height_mm`
/// tall.
fn scale_of(mesh: &Mesh, height_mm: f32) -> io::Result<f32> {
    if mesh.is_empty() {
        return Err(invalid("the model has no surface to export"));
    }
    if !(height_mm.is_finite() && height_mm > 0.0) {
        return Err(invalid("the height must be greater than zero"));
    }
    let (min, max) = corners(mesh);
    let height = max[1] - min[1];
    if height <= 0.0 {
        return Err(invalid("the model has no height"));
    }
    Ok(height_mm / height)
}

/// Encodes `mesh` scaled so that it is `height_mm` tall. Returns the file and
/// the size of the piece in millimetres (width, depth, height).
pub fn encode(mesh: &Mesh, format: Format, height_mm: f32) -> io::Result<(Vec<u8>, [f32; 3])> {
    encode_scaled(mesh, format, scale_of(mesh, height_mm)?)
}

/// Encodes `mesh` at `scale` millimetres per unit, sitting on the bed in the
/// formats with Z up. Returns the file and the size of the mesh in
/// millimetres (width, depth, height).
pub fn encode_scaled(mesh: &Mesh, format: Format, scale: f32) -> io::Result<(Vec<u8>, [f32; 3])> {
    if mesh.is_empty() {
        return Err(invalid("the model has no surface to export"));
    }
    if !(scale.is_finite() && scale > 0.0) {
        return Err(invalid("the height must be greater than zero"));
    }
    let (min, max) = corners(mesh);
    let size_mm = [
        (max[0] - min[0]) * scale,
        (max[2] - min[2]) * scale,
        (max[1] - min[1]) * scale,
    ];
    let object = Object {
        name: "model",
        positions: placed(mesh, format, scale, min[1]),
        mesh,
    };
    Ok((write(format, &[object])?, size_mm))
}

/// A mesh as it goes into a file.
struct Object<'a> {
    name: &'a str,
    /// In millimetres, in the axes of the format.
    positions: Vec<[f32; 3]>,
    mesh: &'a Mesh,
}

/// The vertices of `mesh` in millimetres, in the axes of `format`. In the
/// formats with Z up, the height `floor` of the model is the bed.
fn placed(mesh: &Mesh, format: Format, scale: f32, floor: f32) -> Vec<[f32; 3]> {
    // Y up to Z up is a quarter turn around X: the front of the model (+Z)
    // ends up facing -Y, the front of the print bed.
    mesh.positions
        .iter()
        .map(|p| {
            if format.z_up() {
                [p[0] * scale, -p[2] * scale, (p[1] - floor) * scale]
            } else {
                [p[0] * scale, p[1] * scale, p[2] * scale]
            }
        })
        .collect()
}

fn write(format: Format, objects: &[Object]) -> io::Result<Vec<u8>> {
    Ok(match format {
        Format::Stl => {
            // One mesh is all an STL holds: several are written as one.
            let mut positions = Vec::new();
            let mut indices = Vec::new();
            for object in objects {
                let base = positions.len() as u32;
                positions.extend_from_slice(&object.positions);
                indices.extend(object.mesh.indices.iter().map(|i| i + base));
            }
            stl(&positions, &indices)
        }
        Format::ThreeMf => three_mf(objects)?,
        Format::Obj => obj(objects),
        Format::Glb => glb(objects),
    })
}

/// `text` as the inside of a JSON string or of an XML attribute.
fn escaped(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '"' | '\\' | '<' | '>' | '&' | '\'' => '_',
            c => c,
        })
        .collect()
}

fn stl(positions: &[[f32; 3]], indices: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(84 + indices.len() / 3 * 50);
    let mut header = [0u8; 80];
    header[..18].copy_from_slice(b"Barro binary STL  ");
    out.extend_from_slice(&header);
    out.extend_from_slice(&(indices.len() as u32 / 3).to_le_bytes());
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| positions[i as usize]);
        let (u, v) = (sub(b, a), sub(c, a));
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let n = if length > 0.0 {
            n.map(|c| c / length)
        } else {
            [0.0; 3]
        };
        for value in [n, a, b, c].iter().flatten() {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&[0, 0]);
    }
    out
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn obj(objects: &[Object]) -> Vec<u8> {
    let vertices: usize = objects.iter().map(|o| o.positions.len()).sum();
    let mut out = String::with_capacity(vertices * 100);
    out.push_str("# Barro, units: millimetres, Y up\n");
    let mut base = 1;
    for object in objects {
        let _ = writeln!(out, "o {}", escaped(object.name).replace(' ', "_"));
        for p in &object.positions {
            let _ = writeln!(out, "v {:.4} {:.4} {:.4}", p[0], p[1], p[2]);
        }
        for n in &object.mesh.normals {
            let _ = writeln!(out, "vn {:.4} {:.4} {:.4}", n[0], n[1], n[2]);
        }
        for t in object.mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| i + base);
            let _ = writeln!(out, "f {a}//{a} {b}//{b} {c}//{c}");
        }
        base += object.positions.len() as u32;
    }
    out.into_bytes()
}

fn glb(objects: &[Object]) -> Vec<u8> {
    let mut bin = Vec::new();
    let (mut nodes, mut meshes) = (Vec::new(), Vec::new());
    let (mut accessors, mut views) = (Vec::new(), Vec::new());
    for (i, object) in objects.iter().enumerate() {
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        let start = bin.len();
        for p in &object.positions {
            for axis in 0..3 {
                // glTF is in metres.
                let v = p[axis] / 1000.0;
                min[axis] = min[axis].min(v);
                max[axis] = max[axis].max(v);
                bin.extend_from_slice(&v.to_le_bytes());
            }
        }
        for value in object.mesh.normals.iter().flatten() {
            bin.extend_from_slice(&value.to_le_bytes());
        }
        for index in &object.mesh.indices {
            bin.extend_from_slice(&index.to_le_bytes());
        }
        let (vertices, indices) = (object.positions.len(), object.mesh.indices.len());
        let block = vertices * 12;
        nodes.push(format!(
            r#"{{"mesh":{i},"name":"{}"}}"#,
            escaped(object.name)
        ));
        meshes.push(format!(
            r#"{{"primitives":[{{"attributes":{{"POSITION":{},"NORMAL":{}}},"indices":{},"material":0}}]}}"#,
            3 * i,
            3 * i + 1,
            3 * i + 2
        ));
        accessors.push(format!(
            concat!(
                r#"{{"bufferView":{},"componentType":5126,"count":{v},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}},"#,
                r#"{{"bufferView":{},"componentType":5126,"count":{v},"type":"VEC3"}},"#,
                r#"{{"bufferView":{},"componentType":5125,"count":{n},"type":"SCALAR"}}"#
            ),
            3 * i,
            min[0],
            min[1],
            min[2],
            max[0],
            max[1],
            max[2],
            3 * i + 1,
            3 * i + 2,
            v = vertices,
            n = indices,
        ));
        views.push(format!(
            concat!(
                r#"{{"buffer":0,"byteOffset":{},"byteLength":{b},"target":34962}},"#,
                r#"{{"buffer":0,"byteOffset":{},"byteLength":{b},"target":34962}},"#,
                r#"{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34963}}"#
            ),
            start,
            start + block,
            start + 2 * block,
            indices * 4,
            b = block,
        ));
    }
    let scene: Vec<String> = (0..objects.len()).map(|i| i.to_string()).collect();
    let mut json = format!(
        concat!(
            r#"{{"asset":{{"version":"2.0","generator":"Barro"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"#,
            r#""nodes":[{}],"meshes":[{}],"#,
            r#""materials":[{{"pbrMetallicRoughness":{{"baseColorFactor":[0.8,0.66,0.56,1],"metallicFactor":0,"roughnessFactor":0.8}}}}],"#,
            r#""accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]}}"#
        ),
        scene.join(","),
        nodes.join(","),
        meshes.join(","),
        accessors.join(","),
        views.join(","),
        bin.len(),
    )
    .into_bytes();
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    let mut out = Vec::with_capacity(28 + json.len() + bin.len());
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&((28 + json.len() + bin.len()) as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

fn three_mf(objects: &[Object]) -> io::Result<Vec<u8>> {
    let vertices: usize = objects.iter().map(|o| o.positions.len()).sum();
    let mut model = String::with_capacity(vertices * 150 + 512);
    model.push_str(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<model unit=\"millimeter\" xml:lang=\"en-US\" ",
        "xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n",
        "<metadata name=\"Application\">Barro</metadata>\n",
        "<resources>\n"
    ));
    for (i, object) in objects.iter().enumerate() {
        let _ = writeln!(
            model,
            "<object id=\"{}\" name=\"{}\" type=\"model\">\n<mesh>\n<vertices>",
            i + 1,
            escaped(object.name)
        );
        for p in &object.positions {
            let _ = writeln!(
                model,
                "<vertex x=\"{:.4}\" y=\"{:.4}\" z=\"{:.4}\"/>",
                p[0], p[1], p[2]
            );
        }
        model.push_str("</vertices>\n<triangles>\n");
        for t in object.mesh.indices.as_chunks::<3>().0 {
            let _ = writeln!(
                model,
                "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
                t[0], t[1], t[2]
            );
        }
        model.push_str("</triangles>\n</mesh>\n</object>\n");
    }
    model.push_str("</resources>\n<build>\n");
    for i in 0..objects.len() {
        let _ = writeln!(model, "<item objectid=\"{}\"/>", i + 1);
    }
    model.push_str("</build>\n</model>\n");

    const CONTENT_TYPES: &str = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n",
        "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n",
        "<Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/>\n",
        "</Types>\n"
    );
    const RELS: &str = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n",
        "<Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" ",
        "Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/>\n",
        "</Relationships>\n"
    );

    let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, content) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", RELS),
        ("3D/3dmodel.model", model.as_str()),
    ] {
        zip.start_file(name, options).map_err(io::Error::other)?;
        zip.write_all(content.as_bytes())?;
    }
    Ok(zip.finish().map_err(io::Error::other)?.into_inner())
}
