//! Writes a mesh to the file formats other programs read.
//!
//! The model is relative: its real size only exists here, from the target
//! height. STL and 3MF are in millimetres with Z up and the piece sitting on
//! `z = 0`, as slicers expect. OBJ is in millimetres and GLB in metres (its
//! unit by specification), both with Y up like the model.

use std::fmt::Write as _;
use std::io::{self, Write as _};
use std::path::Path;

use barro_sdf::Program;

use crate::{extract_shifted, Mesh, MeshOptions};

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
    /// Grid cells along the longest side of the model.
    pub resolution: u32,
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
    /// Width (X), depth (Z of the model) and height (Y of the model) of the
    /// mesh, in millimetres. The height is the one asked for, less what the
    /// grid lost of a tip thinner than its cells.
    pub size_mm: [f32; 3],
    /// Millimetres per model unit: the height asked for over the true height
    /// of the surface. It does not change with the resolution.
    pub mm_per_unit: f32,
    pub bytes: u64,
}

/// Meshes `program` at full resolution and writes it to `path`.
pub fn export(program: &Program, path: &Path, options: ExportOptions) -> io::Result<Report> {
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
        resolution: options.resolution,
        sharp: true,
    };
    let mut best: Option<(Mesh, (usize, usize))> = None;
    for shift in SHIFTS {
        let mesh = extract_shifted(program, mesh_options, shift.into());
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
    if let Some(budget) = options.max_triangles.filter(|b| *b < mesh.triangle_count()) {
        let mut thin = crate::decimate(&mesh, budget);
        // Back onto the surface, by less than the cell the vertices came from.
        let cell = program.bounds().size().max_element() / options.resolution.max(1) as f32;
        thin.refit(program, cell);
        let defects = thin.edge_defects();
        // Thinning must not cost a clean mesh.
        if defects <= (open_edges, pinched_edges) && thin.triangle_count() < mesh.triangle_count() {
            thinned_from = Some(mesh.triangle_count());
            (mesh, (open_edges, pinched_edges)) = (thin, defects);
        }
    }
    // The scale comes from the surface, not from the mesh: a grid that loses
    // a thin tip makes a shorter mesh, and must not make a larger piece.
    let mm_per_unit = match program.extent() {
        Some(extent) if extent.size().y > 0.0 && options.height_mm.is_finite() => {
            options.height_mm / extent.size().y
        }
        _ => scale_of(&mesh, options.height_mm)?,
    };
    let (bytes, size_mm) = encode_scaled(&mesh, options.format, mm_per_unit)?;
    std::fs::write(path, &bytes)?;
    Ok(Report {
        triangles: mesh.triangle_count(),
        thinned_from,
        vertices: mesh.positions.len(),
        watertight: open_edges == 0 && pinched_edges == 0,
        open_edges,
        pinched_edges,
        size_mm,
        mm_per_unit,
        bytes: bytes.len() as u64,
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

/// Encodes `mesh` at `scale` millimetres per unit. Returns the file and the
/// size of the mesh in millimetres (width, depth, height).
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

    // Y up to Z up is a quarter turn around X: the front of the model (+Z)
    // ends up facing -Y, the front of the print bed.
    let positions: Vec<[f32; 3]> = mesh
        .positions
        .iter()
        .map(|p| {
            if format.z_up() {
                [p[0] * scale, -p[2] * scale, (p[1] - min[1]) * scale]
            } else {
                [p[0] * scale, p[1] * scale, p[2] * scale]
            }
        })
        .collect();

    let bytes = match format {
        Format::Stl => stl(&positions, &mesh.indices),
        Format::ThreeMf => three_mf(&positions, &mesh.indices)?,
        Format::Obj => obj(&positions, &mesh.normals, &mesh.indices),
        Format::Glb => glb(&positions, &mesh.normals, &mesh.indices),
    };
    Ok((bytes, size_mm))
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

fn obj(positions: &[[f32; 3]], normals: &[[f32; 3]], indices: &[u32]) -> Vec<u8> {
    let mut out = String::with_capacity(positions.len() * 60 + indices.len() * 12);
    out.push_str("# Barro, units: millimetres, Y up\no model\n");
    for p in positions {
        let _ = writeln!(out, "v {:.4} {:.4} {:.4}", p[0], p[1], p[2]);
    }
    for n in normals {
        let _ = writeln!(out, "vn {:.4} {:.4} {:.4}", n[0], n[1], n[2]);
    }
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| i + 1);
        let _ = writeln!(out, "f {a}//{a} {b}//{b} {c}//{c}");
    }
    out.into_bytes()
}

fn glb(positions_mm: &[[f32; 3]], normals: &[[f32; 3]], indices: &[u32]) -> Vec<u8> {
    let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut bin = Vec::with_capacity(positions_mm.len() * 24 + indices.len() * 4);
    for p in positions_mm {
        for i in 0..3 {
            // glTF is in metres.
            let v = p[i] / 1000.0;
            min[i] = min[i].min(v);
            max[i] = max[i].max(v);
            bin.extend_from_slice(&v.to_le_bytes());
        }
    }
    for value in normals.iter().flatten() {
        bin.extend_from_slice(&value.to_le_bytes());
    }
    for i in indices {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let vertices = positions_mm.len();
    let block = vertices * 12;
    let mut json = format!(
        concat!(
            r#"{{"asset":{{"version":"2.0","generator":"Barro"}},"scene":0,"scenes":[{{"nodes":[0]}}],"#,
            r#""nodes":[{{"mesh":0,"name":"model"}}],"#,
            r#""meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}},"indices":2,"material":0}}]}}],"#,
            r#""materials":[{{"pbrMetallicRoughness":{{"baseColorFactor":[0.8,0.66,0.56,1],"metallicFactor":0,"roughnessFactor":0.8}}}}],"#,
            r#""accessors":[{{"bufferView":0,"componentType":5126,"count":{v},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}},"#,
            r#"{{"bufferView":1,"componentType":5126,"count":{v},"type":"VEC3"}},"#,
            r#"{{"bufferView":2,"componentType":5125,"count":{i},"type":"SCALAR"}}],"#,
            r#""bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{b},"target":34962}},"#,
            r#"{{"buffer":0,"byteOffset":{b},"byteLength":{b},"target":34962}},"#,
            r#"{{"buffer":0,"byteOffset":{o},"byteLength":{l},"target":34963}}],"#,
            r#""buffers":[{{"byteLength":{total}}}]}}"#
        ),
        min[0], min[1], min[2], max[0], max[1], max[2],
        v = vertices,
        i = indices.len(),
        b = block,
        o = block * 2,
        l = indices.len() * 4,
        total = bin.len(),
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

fn three_mf(positions: &[[f32; 3]], indices: &[u32]) -> io::Result<Vec<u8>> {
    let mut model = String::with_capacity(positions.len() * 48 + indices.len() * 16 + 512);
    model.push_str(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<model unit=\"millimeter\" xml:lang=\"en-US\" ",
        "xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n",
        "<metadata name=\"Application\">Barro</metadata>\n",
        "<resources>\n<object id=\"1\" type=\"model\">\n<mesh>\n<vertices>\n"
    ));
    for p in positions {
        let _ = writeln!(
            model,
            "<vertex x=\"{:.4}\" y=\"{:.4}\" z=\"{:.4}\"/>",
            p[0], p[1], p[2]
        );
    }
    model.push_str("</vertices>\n<triangles>\n");
    for t in indices.as_chunks::<3>().0 {
        let _ = writeln!(
            model,
            "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
            t[0], t[1], t[2]
        );
    }
    model.push_str(concat!(
        "</triangles>\n</mesh>\n</object>\n</resources>\n",
        "<build>\n<item objectid=\"1\"/>\n</build>\n</model>\n"
    ));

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
