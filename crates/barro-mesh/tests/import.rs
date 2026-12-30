use barro_mesh::export::{encode_scaled, Format};
use barro_mesh::import::{read, to_field, Placement, Soup};
use barro_mesh::{extract, Mesh, MeshOptions};
use barro_sdf::{Node, Program, Vec3, Vec3A};

/// Points all through the box from `-half` to `half`, always the same.
fn scattered(count: usize, half: Vec3) -> impl Iterator<Item = Vec3A> {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
    };
    (0..count).map(move |_| Vec3A::new(next() * half.x, next() * half.y, next() * half.z))
}

fn ball(radius: f32) -> (Program, Mesh) {
    let program = Program::compile(&Node::sphere(Vec3::new(0.3, -0.2, 1.0), radius, 0));
    let mesh = extract(&program, MeshOptions::new(96));
    (program, mesh)
}

#[test]
fn a_sphere_comes_back_from_every_format_within_a_cell() {
    let radius = 0.8;
    let (_, mesh) = ball(radius);
    for format in [Format::Stl, Format::Obj, Format::Glb] {
        let (bytes, _) = encode_scaled(&mesh, format, 25.0).unwrap();
        let soup = read(&bytes, format.extension()).unwrap();
        // Every corner of the file is one vertex again; a text format
        // rounds, and now and then makes one of two.
        let lost = mesh.positions.len() - soup.positions.len();
        assert!(
            lost < 10 && (lost == 0 || format == Format::Obj),
            "{format:?}"
        );
        assert!(
            mesh.indices.len() - soup.indices.len() <= 18 * lost,
            "{format:?}"
        );
        let placement = Placement {
            height: Some(2.0 * radius),
            up: if format.z_up() { Vec3::Z } else { Vec3::Y },
            ..Placement::default()
        };
        let imported = to_field(&soup, placement).unwrap();
        assert_eq!(imported.open_edges, 0);
        assert_eq!(imported.triangles, soup.indices.len() / 3);
        let field = &imported.field;
        let cell = field.cell();
        assert!((cell - 2.0 * radius / 128.0).abs() < 1e-3 * cell);
        // GLB is in metres, the others in millimetres.
        let unit = if format == Format::Glb { 0.025 } else { 25.0 };
        assert!((imported.unit - unit).abs() < 0.01 * unit, "{format:?}");
        // A true distance as far from the surface as the grid leaves room.
        let reach = radius + field.margin();
        assert!(field.margin() > 0.2 * radius);
        for p in scattered(4000, Vec3::splat(reach)) {
            let (exact, read) = (p.length() - radius, field.eval(p));
            if exact.abs() < field.margin() {
                assert!(
                    (exact - read).abs() < cell,
                    "{format:?} at {p}: {read} for {exact}"
                );
            } else {
                assert!(read.abs() <= exact.abs() + cell && (read > 0.0) == (exact > 0.0));
            }
        }
        // Outside the grid the value is a lower bound of the distance.
        for p in scattered(500, Vec3::splat(4.0)) {
            let (exact, read) = (p.length() - radius, field.eval(p));
            assert!(
                read.abs() <= exact.abs() + cell,
                "{format:?} at {p}: {read} for {exact}"
            );
            assert!(exact.abs() < cell || (read > 0.0) == (exact > 0.0));
        }
    }
}

#[test]
fn a_scene_of_barro_comes_back_as_its_own_field() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/scenes/mouse.barro");
    let parsed = barro_lang::parse(&std::fs::read_to_string(path).unwrap());
    let model = barro_lang::build(&parsed.definitions()).expect("the scene builds");
    let program = Program::compile(&model.root.expect("the scene has a shape"));
    let options = MeshOptions {
        resolution: 160,
        sharp: true,
    };
    let mesh = extract(&program, options);
    let low = mesh
        .positions
        .iter()
        .fold(Vec3::MAX, |m, p| m.min((*p).into()));
    let high = mesh
        .positions
        .iter()
        .fold(Vec3::MIN, |m, p| m.max((*p).into()));
    let (bytes, _) = encode_scaled(&mesh, Format::Stl, 40.0).unwrap();
    let soup = read(&bytes, "stl").unwrap();
    let placement = Placement {
        height: Some(high.y - low.y),
        up: Vec3::Z,
        detail: 192,
        ..Placement::default()
    };
    let imported = to_field(&soup, placement).unwrap();
    let field = &imported.field;
    let middle = Vec3A::from((low + high) * 0.5);
    let cell = field.cell();
    // Away from its surface the scene is not a true distance: there only
    // the side is compared.
    for p in scattered(20_000, (high - low) * 0.5 + Vec3::splat(field.margin())) {
        let (exact, read) = (program.eval(p + middle), field.eval(p));
        assert!(
            exact.abs() < 2.0 * cell || (exact < 0.0) == (read < 0.0),
            "at {p}: {read} for {exact}"
        );
    }
    // The vertices of the mesh are on the surface.
    for p in mesh.positions.iter().step_by(7) {
        let read = field.eval(Vec3A::from(*p) - middle);
        assert!(read.abs() < cell, "at {p:?}: {read}");
    }
    // The farthest points of the solid are where the mesh ends.
    for (extreme, (way, bound)) in field.extremes().iter().zip([
        (Vec3::NEG_X, low - Vec3::from(middle)),
        (Vec3::X, high - Vec3::from(middle)),
        (Vec3::NEG_Y, low - Vec3::from(middle)),
        (Vec3::Y, high - Vec3::from(middle)),
        (Vec3::NEG_Z, low - Vec3::from(middle)),
        (Vec3::Z, high - Vec3::from(middle)),
    ]) {
        assert!((extreme.dot(way) - bound.dot(way)).abs() < 1.5 * cell);
        assert!(field.eval((*extreme).into()).abs() < 1.5 * cell);
    }
}

#[test]
fn a_mesh_with_a_hole_or_facing_in_still_has_an_inside() {
    let (_, mesh) = ball(0.8);
    let whole = Soup {
        positions: mesh.positions.clone(),
        indices: mesh.indices.clone(),
    };
    let middle = Vec3::new(0.3, -0.2, 1.0);

    // A cap of the sphere is cut off.
    let mut open = whole.clone();
    open.indices = whole
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|t| {
            t.iter()
                .any(|i| whole.positions[*i as usize][1] < middle.y + 0.6)
        })
        .flatten()
        .copied()
        .collect();
    let imported = to_field(&open, Placement::default()).unwrap();
    assert!(imported.open_edges > 0);
    let field = &imported.field;
    assert!(field.eval(Vec3A::ZERO) < -0.2);
    assert!(field.eval(Vec3A::new(0.0, -0.5, 0.0)) < 0.0);
    assert!(field.eval(Vec3A::new(1.2, 0.0, 0.0)) > 0.0);

    let mut inside_out = whole.clone();
    inside_out
        .indices
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .for_each(|t| t.swap(1, 2));
    let imported = to_field(&inside_out, Placement::default()).unwrap();
    assert_eq!(imported.open_edges, 0);
    // Its longest side is 2: a sphere of radius 1.
    let field = &imported.field;
    assert!(field.eval(Vec3A::ZERO) < -0.2);
    assert!(field.eval(Vec3A::new(0.0, 0.9, 0.0)).abs() - 0.1 < 2.0 * field.cell());
    assert!(field.eval(Vec3A::new(0.0, 1.1, 0.0)) > 0.0);
}

#[test]
fn shells_that_overlap_are_one_solid() {
    // Two closed spheres through each other, as a model made of pieces is.
    let (_, mesh) = ball(0.8);
    let mut soup = Soup {
        positions: mesh.positions.clone(),
        indices: mesh.indices.clone(),
    };
    let first = soup.positions.len() as u32;
    soup.positions
        .extend(mesh.positions.iter().map(|p| [p[0] + 0.7, p[1], p[2]]));
    soup.indices.extend(mesh.indices.iter().map(|i| i + first));
    let imported = to_field(&soup, Placement::default()).unwrap();
    let field = &imported.field;
    // 2.3 wide is made 2: in the middle of the overlap, and of each sphere,
    // where the surface of the other one goes by.
    for x in [-0.3, 0.0, 0.3] {
        assert!(field.eval(Vec3A::new(x, 0.0, 0.0)) < -0.05, "at {x}");
    }
    assert!(field.eval(Vec3A::new(0.0, 0.9, 0.0)) > 0.0);
}

#[test]
fn text_formats_are_read_as_they_are_written_by_hand() {
    let stl = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n";
    let soup = read(stl.as_bytes(), "STL").unwrap();
    assert_eq!((soup.positions.len(), soup.indices.len()), (3, 3));

    // A square, with the indices counted from the end, and a texture index.
    let obj = "# a square\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nf -4/1 -3/1 -2/1 -1/1\n";
    let soup = read(obj.as_bytes(), "obj").unwrap();
    assert_eq!((soup.positions.len(), soup.indices.len()), (4, 6));
    assert_eq!(soup.indices, [0, 1, 2, 0, 2, 3]);
}

#[test]
fn a_file_that_cannot_be_read_says_why() {
    let error = |bytes: &[u8], extension: &str| read(bytes, extension).unwrap_err();
    assert!(error(b"", "fbx").contains("STL, OBJ or GLB"));
    assert!(error(b"{}", "gltf").contains(".glb"));
    assert!(error(b"not a mesh", "stl").contains("not an STL"));
    assert!(error(b"glTF\x02\0\0\0", "glb").contains("damaged"));
    assert!(error(b"v 0 0 0\nf 1 2 3\n", "obj").contains("line 2"));
    assert!(error(b"v 0 0 0\n", "obj").contains("no triangle"));
    let (_, mesh) = ball(0.5);
    let (mut bytes, _) = encode_scaled(&mesh, Format::Glb, 1.0).unwrap();
    bytes.truncate(bytes.len() / 2);
    assert!(error(&bytes, "glb").contains("damaged"));
}

#[test]
fn a_library_reads_a_file_once_and_says_when_it_changed() {
    use barro_mesh::import::usual_up;
    use barro_mesh::library::Library;

    let dir = std::env::temp_dir().join(format!("barro-library-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let write = |radius: f32| {
        let (bytes, _) = encode_scaled(&ball(radius).1, Format::Stl, 25.0).unwrap();
        std::fs::write(dir.join("ball.stl"), bytes).unwrap();
    };
    write(0.8);
    let library = Library::new(&dir);
    let placement = Placement {
        height: Some(1.0),
        up: usual_up("STL"),
        detail: 48,
        ..Placement::default()
    };
    assert_eq!(placement.up, Vec3::Z);
    assert_eq!(usual_up("glb"), Vec3::Y);

    let first = library.load("ball.stl", placement).unwrap();
    assert!(first.notes.is_empty(), "{:?}", first.notes);
    assert_eq!(first.hash.len(), 8);
    assert!(first.file.ends_with("ball.stl") && first.bytes > 84);
    assert!((first.size[1] - 1.0).abs() < 1e-4);
    // The same file asked for the same way is the same field.
    let again = library.load("ball.stl", placement).unwrap();
    assert!(std::sync::Arc::ptr_eq(&first.field, &again.field));
    // Asked for another way, it is read again, and nothing changed.
    let taller = Placement {
        height: Some(2.0),
        ..placement
    };
    let other = library.load("ball.stl", taller).unwrap();
    assert!(!std::sync::Arc::ptr_eq(&first.field, &other.field));
    assert!(other.notes.is_empty());
    assert_eq!(other.hash, first.hash);

    // Another mesh under the same name: said once.
    write(0.5);
    let changed = library.load("ball.stl", placement).unwrap();
    assert_ne!(changed.hash, first.hash);
    assert!(
        changed.notes.iter().any(|n| n.contains("changed since")),
        "{:?}",
        changed.notes
    );
    let settled = library.load("ball.stl", placement).unwrap();
    assert!(settled.notes.is_empty(), "{:?}", settled.notes);

    let missing = library.load("nothing.stl", placement).unwrap_err();
    assert!(
        missing.contains("there is no file `nothing.stl`"),
        "{missing}"
    );
    std::fs::write(dir.join("notes.txt"), "not a mesh").unwrap();
    let unknown = library.load("notes.txt", placement).unwrap_err();
    assert!(unknown.contains("notes.txt"), "{unknown}");
    let _ = std::fs::remove_dir_all(&dir);
}
