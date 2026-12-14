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
    let mesh = extract(&program, MeshOptions { resolution: 64 });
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
    let options = MeshOptions { resolution: 64 };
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
    let mesh = extract(&program, MeshOptions { resolution: 32 });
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
            let mesh = extract(&two_spheres(k), MeshOptions { resolution });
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
    let mesh = extract(&two_spheres(0.3), MeshOptions { resolution: 48 });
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
        extract(&program, MeshOptions { resolution: 48 })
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
        let mesh = extract(&program, MeshOptions { resolution });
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
    let options = MeshOptions { resolution: 40 };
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
            let mesh = extract(&program, MeshOptions { resolution });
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
                let mesh = extract(&program, MeshOptions { resolution });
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
