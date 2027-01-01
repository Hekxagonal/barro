use barro_mesh::{extract, MeshOptions};
use barro_sdf::{Node, Program, Vec3};

fn two_spheres(k: f32) -> Program {
    Program::compile(&Node::blend(
        Node::sphere(Vec3::new(-0.45, 0.0, 0.0), 0.6, 0),
        Node::sphere(Vec3::new(0.45, 0.1, 0.0), 0.5, 1),
        k,
    ))
}

#[test]
fn sphere_mesh_is_watertight_and_has_the_right_volume() {
    let r = 0.8f32;
    let program = Program::compile(&Node::sphere(Vec3::new(0.3, -0.2, 1.0), r, 0));
    let mesh = extract(&program, MeshOptions::new(64));
    assert!(mesh.is_watertight());
    let expected = 4.0 / 3.0 * std::f64::consts::PI * (r as f64).powi(3);
    let volume = mesh.signed_volume();
    assert!(volume > 0.0, "triangles must face outwards");
    assert!(
        (volume - expected).abs() / expected < 0.01,
        "{volume} vs {expected}"
    );
}

#[test]
fn vertices_lie_on_the_surface() {
    let program = two_spheres(0.3);
    let options = MeshOptions::new(64);
    let mesh = extract(&program, options);
    let cell = program.bounds().size().max_element() / options.resolution as f32;
    for p in &mesh.positions {
        let d = program.eval(Vec3::from(*p).into());
        assert!(d.abs() < cell, "vertex {p:?} is {d} away from the surface");
    }
}

#[test]
fn normals_point_outwards_and_are_unit() {
    let program = Program::compile(&Node::sphere(Vec3::ZERO, 1.0, 0));
    let mesh = extract(&program, MeshOptions::new(32));
    for (p, n) in mesh.positions.iter().zip(&mesh.normals) {
        let (p, n) = (Vec3::from(*p), Vec3::from(*n));
        assert!((n.length() - 1.0).abs() < 1e-3);
        assert!(n.dot(p.normalize()) > 0.99);
    }
}

#[test]
fn blended_spheres_are_one_watertight_piece() {
    for k in [0.0, 0.15, 0.4] {
        for resolution in [24, 64, 128] {
            let mesh = extract(&two_spheres(k), MeshOptions::new(resolution));
            assert!(mesh.is_watertight(), "k={k} resolution={resolution}");
            assert!(mesh.signed_volume() > 0.0);
        }
    }
}

#[test]
fn ellipsoid_and_sphere_blend_is_watertight() {
    let program = Program::compile(&Node::blend(
        Node::ellipsoid(Vec3::ZERO, Vec3::new(1.0, 0.25, 0.6), 0),
        Node::sphere(Vec3::new(0.0, 0.5, 0.0), 0.4, 1),
        0.2,
    ));
    let mesh = extract(&program, MeshOptions::default());
    assert!(mesh.is_watertight());
}

#[test]
fn every_vertex_has_a_part() {
    let mesh = extract(&two_spheres(0.3), MeshOptions::new(48));
    assert_eq!(mesh.parts.len(), mesh.positions.len());
    assert_eq!(mesh.normals.len(), mesh.positions.len());
    assert!(mesh.parts.contains(&0));
    assert!(mesh.parts.contains(&1));
}

mod export {
    use barro_mesh::export::{encode, Format};
    use barro_mesh::{extract, MeshOptions};
    use barro_sdf::{Node, Program, Vec3};

    /// 1 wide, 2 tall, 1.5 deep.
    fn egg() -> barro_mesh::Mesh {
        let program = Program::compile(&Node::ellipsoid(
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::new(0.5, 1.0, 0.75),
            0,
        ));
        extract(&program, MeshOptions::new(48))
    }

    fn f32_at(bytes: &[u8], offset: usize) -> f32 {
        f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    #[test]
    fn stl_is_in_millimetres_with_z_up_on_the_bed() {
        let mesh = egg();
        let (bytes, size) = encode(&mesh, Format::Stl, 80.0).unwrap();
        let triangles = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
        assert_eq!(triangles, mesh.triangle_count());
        assert_eq!(bytes.len(), 84 + triangles * 50);
        assert_eq!(size[2], 80.0);
        assert!(
            (size[0] - 40.0).abs() < 1.0 && (size[1] - 60.0).abs() < 1.0,
            "{size:?}"
        );

        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for t in 0..triangles {
            let base = 84 + t * 50;
            let normal = [0, 4, 8].map(|o| f32_at(&bytes, base + o));
            assert!((normal.iter().map(|c| c * c).sum::<f32>() - 1.0).abs() < 1e-3);
            for vertex in 0..3 {
                for axis in 0..3 {
                    let v = f32_at(&bytes, base + 12 + vertex * 12 + axis * 4);
                    min[axis] = min[axis].min(v);
                    max[axis] = max[axis].max(v);
                }
            }
        }
        assert!(
            min[2].abs() < 1e-4 && (max[2] - 80.0).abs() < 1e-3,
            "sits on z = 0, 80 mm tall"
        );
        assert!((max[0] - min[0] - 40.0).abs() < 1.0, "X stays the width");
        assert!((max[1] - min[1] - 60.0).abs() < 1.0, "the depth goes to Y");
    }

    #[test]
    fn obj_keeps_y_up_and_lists_every_face() {
        let mesh = egg();
        let (bytes, _) = encode(&mesh, Format::Obj, 80.0).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        let count = |prefix: &str| text.lines().filter(|l| l.starts_with(prefix)).count();
        assert_eq!(count("v "), mesh.positions.len());
        assert_eq!(count("vn "), mesh.positions.len());
        assert_eq!(count("f "), mesh.triangle_count());
        let ys: Vec<f32> = text
            .lines()
            .filter(|l| l.starts_with("v "))
            .map(|l| l.split(' ').nth(2).unwrap().parse().unwrap())
            .collect();
        let (low, high) = ys
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), y| (l.min(*y), h.max(*y)));
        assert!((high - low - 80.0).abs() < 1e-2);
    }

    #[test]
    fn glb_is_a_valid_container_in_metres() {
        let mesh = egg();
        let (bytes, _) = encode(&mesh, Format::Glb, 80.0).unwrap();
        assert_eq!(&bytes[..4], b"glTF");
        let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()) as usize;
        assert_eq!(u32_at(8), bytes.len());
        let json_len = u32_at(12);
        assert_eq!(json_len % 4, 0);
        assert_eq!(&bytes[16..20], b"JSON");
        let json: serde_json::Value = serde_json::from_slice(&bytes[20..20 + json_len]).unwrap();
        let bin_len = u32_at(20 + json_len);
        assert_eq!(&bytes[24 + json_len..28 + json_len], b"BIN\0");
        assert_eq!(28 + json_len + bin_len, bytes.len());
        assert_eq!(json["buffers"][0]["byteLength"], bin_len);
        assert_eq!(json["accessors"][0]["count"], mesh.positions.len());
        assert_eq!(json["accessors"][2]["count"], mesh.indices.len());
        let height = json["accessors"][0]["max"][1].as_f64().unwrap()
            - json["accessors"][0]["min"][1].as_f64().unwrap();
        assert!((height - 0.08).abs() < 1e-5, "{height}");
    }

    #[test]
    fn three_mf_is_a_zip_with_the_model_in_millimetres() {
        let mesh = egg();
        let (bytes, _) = encode(&mesh, Format::ThreeMf, 80.0).unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        for name in ["[Content_Types].xml", "_rels/.rels", "3D/3dmodel.model"] {
            assert!(archive.by_name(name).is_ok(), "{name} is missing");
        }
        let mut model = String::new();
        std::io::Read::read_to_string(
            &mut archive.by_name("3D/3dmodel.model").unwrap(),
            &mut model,
        )
        .unwrap();
        assert!(model.contains("unit=\"millimeter\""));
        assert_eq!(model.matches("<vertex ").count(), mesh.positions.len());
        assert_eq!(model.matches("<triangle ").count(), mesh.triangle_count());
    }

    #[test]
    fn bad_input_is_refused() {
        assert!(encode(&barro_mesh::Mesh::default(), Format::Stl, 80.0).is_err());
        assert!(encode(&egg(), Format::Stl, 0.0).is_err());
        assert_eq!(Format::from_extension("3MF"), Some(Format::ThreeMf));
        assert_eq!(Format::from_extension("ply"), None);
    }
}

#[test]
fn every_shape_of_the_language_meshes_watertight() {
    let node = Node::flat_base(
        Node::carve(
            Node::blend(
                Node::sweep(
                    vec![
                        (Vec3::new(0.0, 0.0, 0.0), 0.5),
                        (Vec3::new(0.1, 0.8, 0.0), 0.6),
                        (Vec3::new(0.0, 1.6, 0.2), 0.3),
                    ],
                    0,
                ),
                Node::capsule(
                    Vec3::new(0.3, 0.8, 0.0),
                    Vec3::new(1.2, 1.0, 0.0),
                    0.2,
                    0.08,
                    1,
                ),
                0.15,
            ),
            Node::sphere(Vec3::new(0.0, 1.0, 0.6), 0.25, 2),
            0.05,
        ),
        -0.3,
    );
    let node = Node::blend(node.clone(), node.mirrored_x(), 0.0);
    let program = Program::compile(&node);
    for resolution in [48, 128] {
        let mesh = extract(&program, MeshOptions::new(resolution));
        assert!(mesh.is_watertight(), "resolution {resolution}");
        assert!(
            mesh.parts.contains(&2),
            "the cavity is tagged with the carving part"
        );
    }
}

#[test]
fn edge_defects_tell_a_hole_from_a_pinch() {
    // Two tetrahedra, both closed and facing out.
    let tetra = |v: [u32; 4]| {
        let [a, b, c, d] = v;
        vec![a, c, b, a, b, d, b, c, d, c, a, d]
    };
    let mut mesh = barro_mesh::Mesh {
        positions: vec![[0.0; 3]; 6],
        normals: vec![[0.0, 1.0, 0.0]; 6],
        parts: vec![0; 6],
        indices: tetra([0, 1, 2, 3]),
    };
    assert_eq!(mesh.edge_defects(), (0, 0));
    assert!(mesh.is_watertight());

    // A second one that shares the edge 0-1: closed, but pinched there.
    mesh.indices.extend(tetra([1, 0, 4, 5]));
    assert_eq!(mesh.edge_defects(), (0, 1));
    assert!(!mesh.is_watertight());

    // Without one face there is a hole with three edges around it.
    mesh.indices.truncate(9);
    assert_eq!(mesh.edge_defects(), (3, 0));
}

#[test]
fn a_shifted_grid_gives_the_same_shape() {
    let program = Program::compile(&Node::sphere(Vec3::ZERO, 1.0, 0));
    let options = MeshOptions::new(40);
    let sphere = 4.0 / 3.0 * std::f64::consts::PI;
    for shift in [Vec3::ZERO, Vec3::splat(0.37), Vec3::new(0.9, 0.1, 0.5)] {
        let mesh = barro_mesh::extract_shifted(&program, options, shift);
        assert!(mesh.is_watertight(), "{shift}");
        assert!(
            (mesh.signed_volume() - sphere).abs() < 0.03 * sphere,
            "{shift}"
        );
    }
}

/// Shapes that barely touch are where Surface Nets pinches the surface: two
/// sheets meet inside one cell and share an edge.
fn touching_shapes() -> Vec<Node> {
    let ball = |x: f32, y: f32, z: f32, r: f32| Node::sphere(Vec3::new(x, y, z), r, 0);
    vec![
        // Two balls that touch at one point, and almost touch.
        Node::blend(ball(-1.0, 0.0, 0.0, 1.0), ball(1.0, 0.03, 0.07, 1.0), 0.0),
        Node::blend(ball(-1.0, 0.0, 0.0, 0.99), ball(1.0, 0.1, 0.0, 0.99), 0.0),
        // A thin slot carved almost through, and a thin fin on a body.
        Node::carve(
            ball(0.0, 0.0, 0.0, 1.0),
            Node::ellipsoid(Vec3::new(0.0, 0.1, 0.9), Vec3::new(0.7, 0.04, 0.5), 1),
            0.02,
        ),
        Node::blend(
            Node::ellipsoid(Vec3::ZERO, Vec3::new(0.4, 0.6, 1.1), 0),
            Node::ellipsoid(Vec3::new(0.0, 0.6, -0.2), Vec3::new(0.03, 0.35, 0.5), 1),
            0.05,
        ),
    ]
}

#[test]
fn touching_shapes_never_leave_a_pinched_edge() {
    let mut meshes = 0;
    for (i, node) in touching_shapes().iter().enumerate() {
        let program = Program::compile(node);
        for resolution in (16..=120).step_by(4) {
            let mesh = extract(&program, MeshOptions::new(resolution));
            assert_eq!(
                mesh.edge_defects(),
                (0, 0),
                "shape {i} at resolution {resolution}"
            );
            meshes += 1;
        }
    }
    assert_eq!(meshes, 4 * 27);
}

/// The examples, and scenes written by agents that used to come out pinched.
#[test]
fn real_scenes_mesh_clean_at_any_resolution() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut seen = 0;
    for folder in [root.join("../../examples"), root.join("tests/scenes")] {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "barro") {
                continue;
            }
            let parsed = barro_lang::parse(&std::fs::read_to_string(&path).unwrap());
            let model = barro_lang::build(&parsed.definitions()).expect("the scene builds");
            let program = Program::compile(&model.root.expect("the scene has a shape"));
            for resolution in (24..=200).step_by(8) {
                let mesh = extract(&program, MeshOptions::new(resolution));
                assert_eq!(
                    mesh.edge_defects(),
                    (0, 0),
                    "{} at resolution {resolution}",
                    path.display()
                );
            }
            seen += 1;
        }
    }
    assert!(seen >= 6, "found {seen} scenes");
}

use barro_mesh::{decimate, Mesh};
use barro_sdf::Vec3A;

/// Mean and largest distance from the vertices to the surface.
fn off_surface(mesh: &Mesh, program: &Program) -> (f32, f32) {
    let distances = mesh
        .positions
        .iter()
        .map(|p| program.eval(Vec3A::from(*p)).abs());
    let (sum, worst) = distances.fold((0.0, 0.0f32), |(sum, worst), d| (sum + d, worst.max(d)));
    (sum / mesh.positions.len() as f32, worst)
}

/// A ball cut flat, with a hard junction and a groove: edges to keep sharp.
fn edged() -> Program {
    let ball = Node::blend(
        Node::sphere(Vec3::ZERO, 1.0, 0),
        Node::sphere(Vec3::new(0.9, 0.6, 0.0), 0.5, 1),
        0.0,
    );
    let grooved = Node::brush(
        ball,
        barro_sdf::Brush::Crease,
        vec![Vec3::new(-0.5, 0.3, 0.812), Vec3::new(0.0, 0.3, 0.954)],
        0.15,
        0.05,
        Vec3::Z,
    );
    Program::compile(&Node::flat_base(grooved, -0.6))
}

#[test]
fn sharp_vertices_sit_on_the_surface_where_smooth_ones_cut_the_corner() {
    let program = edged();
    for resolution in [32, 64, 96] {
        let smooth = extract(&program, MeshOptions::new(resolution));
        let sharp = extract(
            &program,
            MeshOptions {
                resolution,
                sharp: true,
            },
        );
        assert_eq!(sharp.edge_defects(), (0, 0), "at resolution {resolution}");
        assert_eq!(sharp.indices, smooth.indices, "only the vertices move");
        let (smooth_mean, smooth_worst) = off_surface(&smooth, &program);
        let (sharp_mean, sharp_worst) = off_surface(&sharp, &program);
        assert!(
            sharp_mean < 0.1 * smooth_mean && sharp_worst < smooth_worst,
            "at {resolution}: sharp {sharp_mean} / {sharp_worst}, smooth {smooth_mean} / {smooth_worst}"
        );
    }
}

#[test]
fn real_scenes_mesh_clean_with_sharp_vertices() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for folder in [root.join("../../examples"), root.join("tests/scenes")] {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "barro") {
                continue;
            }
            let parsed = barro_lang::parse(&std::fs::read_to_string(&path).unwrap());
            let model = barro_lang::build(&parsed.definitions()).expect("the scene builds");
            let program = Program::compile(&model.root.expect("the scene has a shape"));
            for resolution in (24..=200).step_by(44) {
                let options = MeshOptions {
                    resolution,
                    sharp: true,
                };
                let mesh = extract(&program, options);
                assert_eq!(
                    mesh.edge_defects(),
                    (0, 0),
                    "{} at resolution {resolution}",
                    path.display()
                );
                assert!(mesh.signed_volume() > 0.0);
            }
        }
    }
}

#[test]
fn decimation_keeps_the_shape_closed_with_a_fraction_of_the_triangles() {
    for program in [two_spheres(0.3), edged()] {
        let options = MeshOptions {
            resolution: 96,
            sharp: true,
        };
        let full = extract(&program, options);
        let cell = program.bounds().size().max_element() / 96.0;
        for share in [0.5, 0.2, 0.05] {
            let target = (full.triangle_count() as f32 * share) as usize;
            let mut thin = decimate(&full, target);
            assert!(
                thin.triangle_count() <= target + 2 && thin.triangle_count() > target / 2,
                "asked for {target}, got {}",
                thin.triangle_count()
            );
            assert_eq!(thin.edge_defects(), (0, 0), "at {share}");
            assert_eq!(thin.positions.len(), thin.normals.len());
            assert_eq!(thin.positions.len(), thin.parts.len());
            let (before, after) = (full.signed_volume(), thin.signed_volume());
            assert!(
                (after - before).abs() < 0.01 * before,
                "at {share}: the volume went from {before} to {after}"
            );
            thin.refit(&program, cell);
            assert_eq!(thin.edge_defects(), (0, 0), "at {share}, refitted");
            let (mean, _) = off_surface(&thin, &program);
            assert!(mean < 0.02 * cell, "at {share}: vertices are {mean} off");
        }
        // Nothing to do when the mesh is already under the budget.
        assert_eq!(decimate(&full, full.triangle_count()).indices, full.indices);
    }
}

#[test]
fn decimation_takes_from_flat_areas_first() {
    // A ball with one flat face: after thinning, the flat face has few
    // vertices left and the round part has most of them.
    let program = Program::compile(&Node::flat_base(Node::sphere(Vec3::ZERO, 1.0, 0), 0.0));
    let full = extract(
        &program,
        MeshOptions {
            resolution: 80,
            sharp: true,
        },
    );
    let on_face = |mesh: &Mesh| {
        let inside = |p: &&[f32; 3]| p[1] < 1e-3 && p[0].hypot(p[2]) < 0.9;
        mesh.positions.iter().filter(inside).count() as f32 / mesh.positions.len() as f32
    };
    let thin = decimate(&full, full.triangle_count() / 5);
    assert!(on_face(&full) > 0.2);
    assert!(
        on_face(&thin) < 0.02,
        "{} of the vertices are still on the flat face",
        on_face(&thin)
    );
}

#[test]
fn export_thins_a_mesh_over_the_budget() {
    use barro_mesh::export::{export, ExportOptions, Format};
    let program = two_spheres(0.3);
    let folder = std::env::temp_dir().join(format!("barro-thin-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let options = |max_triangles| ExportOptions {
        mm_per_unit: None,
        format: Format::Stl,
        height_mm: 40.0,
        resolution: 120,
        cell_mm: None,
        max_triangles,
    };
    let full = export(&program, &folder.join("full.stl"), options(None)).unwrap();
    let thin = export(&program, &folder.join("thin.stl"), options(Some(8000))).unwrap();
    assert!(full.watertight && thin.watertight);
    assert_eq!(full.thinned_from, None);
    assert_eq!(thin.thinned_from, Some(full.triangles));
    assert!(thin.triangles <= 8002 && thin.bytes < full.bytes / 3);
    // The scale is the one of the surface: a thinned mesh may have lost a
    // hair of its height, and is not stretched to make up for it.
    assert!((full.size_mm[2] - 40.0).abs() < 0.01, "{:?}", full.size_mm);
    assert!((thin.size_mm[2] - 40.0).abs() < 0.05, "{:?}", thin.size_mm);
    assert_eq!(full.mm_per_unit, thin.mm_per_unit);
    let roomy = export(
        &program,
        &folder.join("roomy.stl"),
        options(Some(10_000_000)),
    )
    .unwrap();
    assert_eq!(roomy.thinned_from, None);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Shape of each triangle, from 1 for an equilateral one down to 0 for a
/// needle: 4 * sqrt(3) * area over the sum of the squared edges.
fn qualities(mesh: &Mesh) -> Vec<f32> {
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| Vec3::from(mesh.positions[i as usize]));
            let edges =
                (b - a).length_squared() + (c - b).length_squared() + (a - c).length_squared();
            4.0 * 3f32.sqrt() * 0.5 * (b - a).cross(c - a).length() / edges.max(f32::MIN_POSITIVE)
        })
        .collect()
}

/// Four straight fingers on a palm: thin tubes, nearly flat along their length.
fn fingers() -> Program {
    let mut hand = Node::ellipsoid(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.45, 0.4, 0.12), 0);
    for (i, x) in [-0.33f32, -0.11, 0.11, 0.33].into_iter().enumerate() {
        let finger = Node::capsule(
            Vec3::new(x, 0.3, 0.0),
            Vec3::new(x * 1.2, 1.2 - x.abs() * 0.4, 0.02),
            0.095,
            0.075,
            i as u16 + 1,
        );
        hand = Node::blend(hand, finger, 0.06);
    }
    Program::compile(&hand)
}

#[test]
fn decimation_leaves_no_slivers_along_a_tube() {
    let program = fingers();
    let full = extract(
        &program,
        MeshOptions {
            resolution: 200,
            sharp: true,
        },
    );
    let cell = program.bounds().size().max_element() / 200.0;
    let mut thin = decimate(&full, full.triangle_count() / 15);
    thin.refit(&program, cell);
    assert_eq!(thin.edge_defects(), (0, 0));
    let quality = qualities(&thin);
    let slivers = quality.iter().filter(|q| **q < 0.3).count() as f32 / quality.len() as f32;
    let worst = quality.iter().copied().fold(f32::MAX, f32::min);
    assert!(worst > 0.02, "a triangle has a shape of {worst}");
    assert!(
        slivers < 0.01,
        "{:.1}% of the triangles are slivers",
        slivers * 100.0
    );
}

#[test]
fn the_scale_of_an_export_does_not_change_with_the_grid() {
    use barro_mesh::export::{export, ExportOptions, Format};
    // A strand that tapers to a tip thinner than a cell: from the round end
    // at 1.603 to the tip at 1.3996, around the line x = 0.1.
    let program = Program::compile(&Node::sweep(
        vec![
            (Vec3::new(0.1, 1.6, 0.0), 0.003),
            (Vec3::new(0.1, 1.4, 0.0), 0.0004),
        ],
        0,
    ));
    let scale = 200.0 / 0.2034;
    let folder = std::env::temp_dir().join(format!("barro-scale-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for resolution in [120, 200, 600] {
        let path = folder.join(format!("strand-{resolution}.obj"));
        let options = ExportOptions {
            mm_per_unit: None,
            format: Format::Obj,
            height_mm: 200.0,
            resolution,
            cell_mm: None,
            max_triangles: None,
        };
        let report = export(&program, &path, options).unwrap();
        assert!(
            (report.mm_per_unit - scale).abs() < 0.05,
            "at {resolution}: {} mm per unit, not {scale}",
            report.mm_per_unit
        );
        // The mesh is where the model is: around x = 0.1, times the scale.
        let text = std::fs::read_to_string(&path).unwrap();
        let xs: Vec<f32> = text
            .lines()
            .filter_map(|line| line.strip_prefix("v "))
            .map(|line| line.split(' ').next().unwrap().parse().unwrap())
            .collect();
        let (low, high) = xs
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(*x), hi.max(*x)));
        let middle = (low + high) / 2.0;
        assert!(
            (middle - 0.1 * scale).abs() < 0.1,
            "at {resolution}: the strand is around x = {middle} mm, not {}",
            0.1 * scale
        );
        // What the grid lost of the tip is missing from the mesh, not added
        // to the scale.
        assert!(report.size_mm[2] <= 200.01, "{:?}", report.size_mm);
    }
    std::fs::remove_dir_all(&folder).ok();
}

mod in_place {
    use barro_mesh::export::{export, export_in_place, ExportOptions, Format, Piece};
    use barro_sdf::{Node, Program, Vec3};

    /// A ball on the bed and a smaller one above it, not touching: the whole
    /// is 3 tall, from -1 to 2.
    fn two_balls() -> (Program, Program, Program) {
        let low = Node::sphere(Vec3::new(0.0, 0.0, 0.0), 1.0, 0);
        let high = Node::sphere(Vec3::new(0.5, 1.6, 0.2), 0.4, 1);
        (
            Program::compile(&low),
            Program::compile(&high),
            Program::compile(&Node::blend(low, high, 0.0)),
        )
    }

    fn options(format: Format) -> ExportOptions {
        ExportOptions {
            mm_per_unit: None,
            format,
            height_mm: 60.0,
            resolution: 48,
            cell_mm: None,
            max_triangles: None,
        }
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("barro-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn glb_json(bytes: &[u8]) -> serde_json::Value {
        let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        serde_json::from_slice(&bytes[20..20 + length]).unwrap()
    }

    #[test]
    fn parts_keep_their_place_and_the_scale_of_the_whole_model() {
        let (low, high, whole) = two_balls();
        let pieces = [
            Piece {
                name: "low",
                program: &low,
            },
            Piece {
                name: "high",
                program: &high,
            },
        ];
        let folder = folder("in-place");
        let path = folder.join("balls.glb");
        let done = export_in_place(&pieces, &whole, &path, options(Format::Glb)).unwrap();
        // 60 mm for the 3 units of the whole model, not for each part.
        assert!(
            (done.mm_per_unit - 20.0).abs() < 1e-3,
            "{}",
            done.mm_per_unit
        );
        assert_eq!(done.files, vec![path.clone()]);
        assert_eq!(done.parts.len(), 2);
        assert!(done.parts.iter().all(|(_, report)| report.watertight));
        let (name, report) = &done.parts[1];
        assert_eq!(name, "high");
        assert!(
            (report.size_mm[2] - 16.0).abs() < 0.05,
            "{:?}",
            report.size_mm
        );

        let json = glb_json(&std::fs::read(&path).unwrap());
        assert_eq!(json["scenes"][0]["nodes"], serde_json::json!([0, 1]));
        assert_eq!(json["nodes"][0]["name"], "low");
        assert_eq!(json["nodes"][1]["name"], "high");
        assert_eq!(
            json["meshes"][1]["primitives"][0]["attributes"]["POSITION"],
            3
        );
        // The small ball is where it is in the model: around (0.5, 1.6, 0.2),
        // 0.4 of radius, at 20 mm a unit, in metres.
        let bound = |which: &str, axis: usize| json["accessors"][3][which][axis].as_f64().unwrap();
        for (axis, centre) in [0.5, 1.6, 0.2].into_iter().enumerate() {
            let (low, high) = (bound("min", axis), bound("max", axis));
            assert!(
                (low - (centre - 0.4) * 0.02).abs() < 2e-5
                    && (high - (centre + 0.4) * 0.02).abs() < 2e-5,
                "axis {axis}: {low} to {high}"
            );
        }
        // Every view lies inside the buffer and they do not overlap.
        let mut end = 0;
        for view in json["bufferViews"].as_array().unwrap() {
            assert_eq!(view["byteOffset"].as_u64().unwrap(), end);
            end += view["byteLength"].as_u64().unwrap();
        }
        assert_eq!(json["buffers"][0]["byteLength"].as_u64().unwrap(), end);
        std::fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn every_format_holds_each_part_under_its_name() {
        let (low, high, whole) = two_balls();
        let pieces = [
            Piece {
                name: "low",
                program: &low,
            },
            Piece {
                name: "high",
                program: &high,
            },
        ];
        let folder = folder("each-format");

        let path = folder.join("balls.obj");
        let done = export_in_place(&pieces, &whole, &path, options(Format::Obj)).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let objects: Vec<&str> = text.lines().filter(|l| l.starts_with("o ")).collect();
        assert_eq!(objects, ["o low", "o high"]);
        let vertices = text.lines().filter(|l| l.starts_with("v ")).count();
        assert_eq!(
            vertices,
            done.parts[0].1.vertices + done.parts[1].1.vertices
        );
        // The faces of the second object count on from the first.
        let last = text.lines().rfind(|l| l.starts_with("f ")).unwrap();
        let corner: usize = last.split(['/', ' ']).nth(1).unwrap().parse().unwrap();
        assert!(
            corner > done.parts[0].1.vertices && corner <= vertices,
            "{last}"
        );

        let path = folder.join("balls.3mf");
        export_in_place(&pieces, &whole, &path, options(Format::ThreeMf)).unwrap();
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut model = String::new();
        std::io::Read::read_to_string(
            &mut archive.by_name("3D/3dmodel.model").unwrap(),
            &mut model,
        )
        .unwrap();
        assert!(
            model.contains("<object id=\"1\" name=\"low\"")
                && model.contains("<object id=\"2\" name=\"high\"")
        );
        assert_eq!(model.matches("<item ").count(), 2);

        // An STL holds one mesh: a file for each part, the high one above
        // the bed by as much as it is above the bottom of the model.
        let path = folder.join("balls.stl");
        let done = export_in_place(&pieces, &whole, &path, options(Format::Stl)).unwrap();
        assert_eq!(
            done.files,
            vec![folder.join("balls-low.stl"), folder.join("balls-high.stl")]
        );
        let lowest = |file: &std::path::Path| {
            let bytes = std::fs::read(file).unwrap();
            let triangles = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
            (0..triangles * 3)
                .map(|corner| {
                    let at = 84 + corner / 3 * 50 + 12 + corner % 3 * 12 + 8;
                    f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
                })
                .fold(f32::MAX, f32::min)
        };
        assert!(
            lowest(&done.files[0]).abs() < 0.02,
            "{}",
            lowest(&done.files[0])
        );
        // From -1 up to 1.6 - 0.4, at 20 mm a unit.
        assert!(
            (lowest(&done.files[1]) - 44.0).abs() < 0.05,
            "{}",
            lowest(&done.files[1])
        );

        // One part alone goes to the file that was named.
        let path = folder.join("high.stl");
        let done = export_in_place(&pieces[1..], &whole, &path, options(Format::Stl)).unwrap();
        assert_eq!(done.files, vec![path.clone()]);
        assert!((lowest(&path) - 44.0).abs() < 0.05);
        std::fs::remove_dir_all(&folder).ok();
    }

    #[test]
    fn a_cell_in_millimetres_gives_every_part_the_same_detail() {
        let (low, high, whole) = two_balls();
        let pieces = [
            Piece {
                name: "low",
                program: &low,
            },
            Piece {
                name: "high",
                program: &high,
            },
        ];
        let folder = folder("cell");
        let path = folder.join("balls.glb");
        let by_cell = ExportOptions {
            mm_per_unit: None,
            cell_mm: Some(0.5),
            ..options(Format::Glb)
        };
        let done = export_in_place(&pieces, &whole, &path, by_cell).unwrap();
        // Triangles for each square millimetre: 2 r = 40 mm and 16 mm.
        let density = |index: usize, radius_mm: f32| {
            done.parts[index].1.triangles as f32
                / (4.0 * std::f32::consts::PI * radius_mm * radius_mm)
        };
        let (large, small) = (density(0, 20.0), density(1, 8.0));
        assert!(
            (large / small - 1.0).abs() < 0.1,
            "{large} and {small} triangles for each square millimetre"
        );
        // About three triangles for each square of 0.5 mm.
        assert!((10.0..14.0).contains(&large), "{large}");

        // By count, each part has the same number of cells whatever its size.
        let by_count = export_in_place(&pieces, &whole, &path, options(Format::Glb)).unwrap();
        let ratio = by_count.parts[0].1.triangles as f32 / by_count.parts[1].1.triangles as f32;
        assert!((0.8..1.25).contains(&ratio), "{ratio}");

        // The whole model takes a cell too.
        let whole_by_cell = export(&whole, &path, by_cell).unwrap();
        assert!(whole_by_cell.watertight);
        assert!(whole_by_cell.triangles > done.parts[0].1.triangles);

        // A cell too small for the piece is refused, with the smallest that fits.
        let too_small = ExportOptions {
            mm_per_unit: None,
            cell_mm: Some(0.01),
            ..options(Format::Glb)
        };
        let error = export_in_place(&pieces, &whole, &path, too_small).unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("`low`") && message.contains("The smallest cell for it is about 0.0"),
            "{message}"
        );
        assert!(export(&whole, &path, too_small).is_err());
        std::fs::remove_dir_all(&folder).ok();
    }
}

/// A loose lock of hair 1 long and 0.01 thick, three strands that narrow.
fn long_thin_lock() -> Program {
    let strand = |dx: f32| {
        Node::sweep(
            vec![
                (Vec3::new(dx, 1.0, 0.0), 0.005),
                (Vec3::new(dx + 0.02, 0.6, 0.01), 0.005),
                (Vec3::new(dx - 0.01, 0.3, 0.0), 0.004),
                (Vec3::new(dx, 0.0, 0.0), 0.002),
            ],
            0,
        )
    };
    Program::compile(&Node::blend(
        Node::blend(strand(-0.008), strand(0.0), 0.004),
        strand(0.008),
        0.004,
    ))
}

#[test]
fn a_grid_kept_in_blocks_gives_the_mesh_of_the_whole_grid() {
    let sorted = |mesh: &barro_mesh::Mesh| {
        let mut triangles: Vec<[[u32; 3]; 3]> = mesh
            .indices
            .chunks(3)
            .map(|t| {
                let mut corners =
                    [0, 1, 2].map(|i| mesh.positions[t[i] as usize].map(f32::to_bits));
                // The same triangle whatever corner it starts at.
                let first = (0..3).min_by_key(|i| corners[*i]).unwrap();
                corners.rotate_left(first);
                corners
            })
            .collect();
        triangles.sort();
        triangles
    };
    for (program, resolution) in [
        (two_spheres(0.3), 70),
        (long_thin_lock(), 400),
        // Two sheets that touch: the grid is changed before it is meshed.
        (
            Program::compile(&Node::blend(
                Node::sphere(Vec3::new(-0.5, 0.0, 0.0), 0.5, 0),
                Node::sphere(Vec3::new(0.51, 0.0, 0.0), 0.5, 1),
                0.0,
            )),
            37,
        ),
    ] {
        for sharp in [false, true] {
            let options = MeshOptions { resolution, sharp };
            let shift = Vec3::new(0.37, 0.19, 0.71);
            let whole = barro_mesh::extract_shifted(&program, options, shift);
            let blocks = barro_mesh::extract_in_blocks(&program, options, shift);
            assert!(whole.triangle_count() > 1000);
            assert_eq!(whole.positions.len(), blocks.positions.len());
            assert!(sorted(&whole) == sorted(&blocks), "{resolution} {sharp}");
            assert_eq!(whole.edge_defects(), blocks.edge_defects());
        }
    }
}

#[test]
fn a_long_thin_part_is_exported_with_a_small_cell() {
    use barro_mesh::export::{export, ExportOptions, Format};
    let lock = long_thin_lock();
    let folder = std::env::temp_dir().join(format!("barro-long-lock-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("lock.stl");
    // 750 mm long, as the lock of the issue: 0.4 mm was refused, with 1875
    // cells along it, and 0.25 mm takes 3000.
    let options = |cell_mm: f32| ExportOptions {
        format: Format::Stl,
        height_mm: 750.0,
        mm_per_unit: None,
        resolution: 200,
        cell_mm: Some(cell_mm),
        max_triangles: None,
    };
    let coarse = export(&lock, &path, options(0.75)).unwrap();
    let fine = export(&lock, &path, options(0.25)).unwrap();
    assert!(fine.watertight, "{fine:?}");
    assert_eq!(fine.pieces, 1, "{fine:?}");
    // Triangles follow the surface: 9 times as many for a cell 3 times
    // smaller, where the box has 27 times the cells.
    let ratio = fine.triangles as f32 / coarse.triangles as f32;
    assert!((7.5..10.5).contains(&ratio), "{ratio}");
    assert!((fine.size_mm[2] - 750.0).abs() < 0.5, "{fine:?}");

    // The limit that stays is about the surface: a cell this small is too
    // much for the lock, and the refusal says which cell is not.
    let error = export(&lock, &path, options(0.05)).unwrap_err().to_string();
    assert!(
        error.contains("too small for the model")
            && error.contains("The smallest cell for it is about 0."),
        "{error}"
    );
    let named: f32 = error
        .split("is about ")
        .nth(1)
        .and_then(|rest| rest.split(" mm").next())
        .and_then(|cell| cell.parse().ok())
        .unwrap_or_else(|| panic!("{error}"));
    assert!((0.05..0.15).contains(&named), "{error}");
    // And the cell it names is one that works.
    assert!(export(&lock, &path, options(named)).is_ok(), "{named}");
    std::fs::remove_dir_all(&folder).ok();
}

#[test]
fn an_export_says_when_the_grid_broke_the_model_into_pieces() {
    use barro_mesh::export::{export, ExportOptions, Format};
    // A ball with a hair that ends thinner than a coarse cell.
    let hair = Node::sweep(
        vec![
            (Vec3::new(0.0, 0.9, 0.0), 0.05),
            (Vec3::new(0.3, 1.9, 0.0), 0.012),
            (Vec3::new(0.35, 2.1, 0.0), 0.02),
            (Vec3::new(0.4, 2.3, 0.0), 0.004),
        ],
        1,
    );
    let ball = Node::sphere(Vec3::ZERO, 1.0, 0);
    let program = Program::compile(&Node::blend(ball.clone(), hair, 0.0));
    let folder = std::env::temp_dir().join(format!("barro-loose-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let options = |resolution| ExportOptions {
        mm_per_unit: None,
        format: Format::Stl,
        height_mm: 100.0,
        resolution,
        cell_mm: None,
        max_triangles: None,
    };
    let coarse = export(&program, &folder.join("coarse.stl"), options(120)).unwrap();
    // Every piece is closed, which is all that `watertight` says.
    assert!(coarse.watertight && coarse.pieces > 1, "{}", coarse.pieces);
    let said = coarse.loose().expect("loose pieces are told");
    assert!(
        said.contains(&format!("in {} separate pieces", coarse.pieces))
            && said.contains("a smaller cell keeps whole"),
        "{said}"
    );
    let fine = export(&program, &folder.join("fine.stl"), options(900)).unwrap();
    assert_eq!((fine.pieces, fine.loose()), (1, None));
    // A cavity is not a piece: a hollow ball is one solid.
    let shell = Program::compile(&Node::hollow(ball, 0.2));
    let hollow = export(&shell, &folder.join("hollow.stl"), options(80)).unwrap();
    assert_eq!(hollow.pieces, 1);
    std::fs::remove_dir_all(&folder).ok();
}
