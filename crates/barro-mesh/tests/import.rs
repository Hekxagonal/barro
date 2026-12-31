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

    // Only a file of this machine, of a kind that is read: said before
    // the path is looked for, so nothing is asked of another machine.
    for name in [
        "\\\\server\\share\\body.stl",
        "//server/share/body.stl",
        "\\/server/share/body.stl",
        "\\\\?\\C:\\models\\body.stl",
        "\\\\?\\UNC\\server\\share\\body.stl",
        "\\\\.\\C:\\models\\body.stl",
    ] {
        let refused = library.load(name, placement).unwrap_err();
        assert!(
            refused.contains("a path of the network or of a device")
                && refused.contains("`mesh(\"C:/models/body.glb\")`"),
            "{name}: {refused}"
        );
    }
    for (name, scheme) in [
        ("http://example.com/body.stl", "http"),
        ("https://example.com/body.glb", "https"),
        ("file:///C:/models/body.stl", "file"),
        ("smb://server/share/body.obj", "smb"),
    ] {
        let refused = library.load(name, placement).unwrap_err();
        assert!(
            refused.contains(&format!("is an address (`{scheme}:`)")),
            "{name}: {refused}"
        );
    }
    // A name in a folder of the network is as far away as the folder.
    for base in ["//server/share/scenes", "\\\\server\\share"] {
        let refused = Library::new(base).load("ball.stl", placement).unwrap_err();
        assert!(
            refused.contains("would be read from") && refused.contains("on the network"),
            "{base}: {refused}"
        );
    }
    for (name, said) in [
        ("body.fbx", "is a `.fbx`, which is not read"),
        ("body", "does not say what kind of file it is"),
        ("ball.stl.exe", "is a `.exe`, which is not read"),
        ("body.gltf", "save it as one `.glb`"),
    ] {
        let refused = library.load(name, placement).unwrap_err();
        assert!(
            refused.contains(said) && refused.contains("STL, OBJ and GLB are read"),
            "{name}: {refused}"
        );
    }
    // A drive and capital letters are neither.
    let whole = dir.join("Other.STL");
    std::fs::write(&whole, std::fs::read(dir.join("ball.stl")).unwrap()).unwrap();
    assert!(library.load(whole.to_str().unwrap(), placement).is_ok());
    assert!(library
        .load("missing.stl", placement)
        .unwrap_err()
        .contains("there is no file `missing.stl`"));

    // Eight fields are kept, and the one asked for longest ago goes first:
    // not the one read first.
    let library = Library::new(&dir);
    let at = |detail: u32| Placement {
        detail,
        ..placement
    };
    let first = library.load("ball.stl", at(32)).unwrap();
    let second = library.load("ball.stl", at(33)).unwrap();
    for detail in 34..40 {
        library.load("ball.stl", at(detail)).unwrap();
    }
    assert_eq!(library.kept().len(), 8);
    let again = library.load("ball.stl", at(32)).unwrap();
    assert!(std::sync::Arc::ptr_eq(&first.field, &again.field));
    library.load("ball.stl", at(40)).unwrap();
    assert_eq!(library.kept().len(), 8);
    let again = library.load("ball.stl", at(32)).unwrap();
    assert!(
        std::sync::Arc::ptr_eq(&first.field, &again.field),
        "used last, kept"
    );
    let again = library.load("ball.stl", at(33)).unwrap();
    assert!(
        !std::sync::Arc::ptr_eq(&second.field, &again.field),
        "used longest ago, read again"
    );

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

/// A binary glTF of this JSON and these bytes.
fn glb_of(json: &str, bin: &[u8]) -> Vec<u8> {
    let mut json = json.as_bytes().to_vec();
    json.resize(json.len().div_ceil(4) * 4, b' ');
    let mut bin = bin.to_vec();
    bin.resize(bin.len().div_ceil(4) * 4, 0);
    let mut bytes = b"glTF".to_vec();
    let word = |n: usize| (n as u32).to_le_bytes();
    bytes.extend(word(2));
    bytes.extend(word(12 + 8 + json.len() + 8 + bin.len()));
    bytes.extend(word(json.len()));
    bytes.extend(b"JSON");
    bytes.extend(json);
    bytes.extend(word(bin.len()));
    bytes.extend(b"BIN\0");
    bytes.extend(bin);
    bytes
}

/// A square of four corners, as a GLB whose one primitive and one accessor
/// are written as asked.
fn square(primitive: &str, accessor: &str, nodes: &str) -> Vec<u8> {
    square_with(primitive, accessor, nodes, "")
}

fn square_with(primitive: &str, accessor: &str, nodes: &str, view: &str) -> Vec<u8> {
    let corners: [[f32; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
    ];
    let bin: Vec<u8> = corners
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scenes":[{{"nodes":[0]}}],"nodes":{nodes},
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}{primitive}}}]}}],
"buffers":[{{"byteLength":48}}],"bufferViews":[{{"buffer":0,"byteLength":48{view}}}],
"accessors":[{{"bufferView":0,"componentType":5126,"type":"VEC3"{accessor}}}]}}"#
    );
    glb_of(&json, &bin)
}

#[test]
fn a_damaged_glb_is_an_error_and_never_more() {
    const NODE: &str = r#"[{"mesh":0}]"#;
    let error = |bytes: &[u8]| read(bytes, "glb").unwrap_err();
    // The file as it should be: a strip of four corners is two triangles
    // that face the same way, and so is a fan.
    for mode in [5, 6] {
        let soup = read(
            &square(&format!(r#","mode":{mode}"#), r#","count":4"#, NODE),
            "glb",
        )
        .unwrap();
        assert_eq!(soup.indices.len(), 6, "mode {mode}");
        let facing: Vec<f32> = soup
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| Vec3::from(soup.positions[i as usize]));
                (b - a).cross(c - a).z
            })
            .collect();
        // The corners are in the order of a strip; a fan of them folds over.
        assert_eq!(facing[0] * facing[1] > 0.0, mode == 5, "mode {mode}");
        if mode == 6 {
            assert_eq!(soup.indices, [0, 1, 2, 0, 2, 3]);
        }
    }
    assert!(error(&square(r#","mode":1"#, r#","count":4"#, NODE)).contains("points and lines"));
    // A count the file does not hold, however large: no room is made for it.
    for count in [
        "5",
        "400000000",
        "4000000000000000000",
        "18446744073709551615",
    ] {
        let bytes = square("", &format!(r#","count":{count}"#), NODE);
        assert!(error(&bytes).contains("damaged"), "count {count}");
    }
    for offset in ["40", "18446744073709551615"] {
        let bytes = square("", &format!(r#","count":4,"byteOffset":{offset}"#), NODE);
        assert!(error(&bytes).contains("damaged"), "offset {offset}");
    }
    // A node that holds itself, or is held twice: the walk ends.
    let twice = r#"[{"children":[0,0]}]"#;
    assert!(error(&square("", r#","count":4"#, twice)).contains("held by two"));
    let ring = r#"[{"children":[1]},{"mesh":0,"children":[0]}]"#;
    assert!(error(&square("", r#","count":4"#, ring)).contains("held by two"));
    // A long chain of nodes is not damage.
    let chain: Vec<String> = (0..200)
        .map(|i| {
            if i < 199 {
                format!(r#"{{"children":[{}]}}"#, i + 1)
            } else {
                r#"{"mesh":0}"#.to_string()
            }
        })
        .collect();
    let soup = read(
        &square("", r#","count":3"#, &format!("[{}]", chain.join(","))),
        "glb",
    )
    .unwrap();
    assert_eq!(soup.indices.len(), 3);
    // What an extension keeps is said by its name.
    let with = |name: &str| {
        let view = format!(r#","extensions":{{"{name}":{{}}}}"#);
        error(&square_with("", r#","count":4"#, NODE, &view))
    };
    assert!(with("EXT_meshopt_compression").contains("meshopt"));
    assert!(with("ACME_packed").contains("`ACME_packed`"));
}

#[test]
fn a_binary_stl_is_known_by_its_count() {
    let (_, mesh) = ball(0.5);
    let (bytes, _) = encode_scaled(&mesh, Format::Stl, 1.0).unwrap();
    let triangles = read(&bytes, "stl").unwrap().indices.len();
    // Some writers start the header with `solid`, and some leave bytes after
    // the last triangle.
    let mut named = bytes.clone();
    named[..11].copy_from_slice(b"solid thing");
    assert_eq!(read(&named, "stl").unwrap().indices.len(), triangles);
    let mut longer = named.clone();
    longer.extend([0u8; 7]);
    assert_eq!(read(&longer, "stl").unwrap().indices.len(), triangles);
    // A count the file does not hold is not a binary STL.
    let mut short = bytes.clone();
    short.truncate(bytes.len() - 60);
    assert!(read(&short, "stl").unwrap_err().contains("not an STL"));
}

/// A cube of side one without its bottom, facing out.
fn open_box() -> Soup {
    let positions = (0..8)
        .map(|i| [i & 1, i >> 1 & 1, i >> 2].map(|bit| bit as f32 - 0.5))
        .collect();
    let quads = [
        [2, 6, 7, 3],
        [1, 3, 7, 5],
        [0, 4, 6, 2],
        [4, 5, 7, 6],
        [0, 2, 3, 1],
    ];
    let indices = quads
        .iter()
        .flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d])
        .collect();
    Soup { positions, indices }
}

#[test]
fn a_hole_is_closed_with_a_true_distance() {
    let placement = Placement {
        detail: 64,
        ..Placement::default()
    };
    // Facing out or in, it is the same solid.
    let mut inward = open_box();
    inward
        .indices
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .for_each(|t| t.swap(1, 2));
    for soup in [open_box(), inward] {
        // Two units to a side, open at y = -1.
        let imported = to_field(&soup, placement).unwrap();
        assert_eq!(imported.open_edges, 4);
        let field = std::sync::Arc::new(imported.field);
        let cell = field.cell();
        let at = |y: f32| field.eval(Vec3A::new(0.0, y, 0.0));
        // The inside ends at the hole, and the distance near it is the one
        // to there, not to the walls a whole unit away.
        assert!(at(-1.0).abs() < 1.5 * cell, "{}", at(-1.0));
        assert!((at(-0.9) + 0.1).abs() < 0.04, "{}", at(-0.9));
        assert!((at(-1.1) - 0.1).abs() < 0.04, "{}", at(-1.1));
        assert!((at(0.9) + 0.1).abs() < cell);
        // No jump anywhere: two places are never further apart in distance
        // than they are in space, give or take what is read between samples.
        let mut pairs = scattered(20000, Vec3::splat(1.2));
        while let (Some(p), Some(q)) = (pairs.next(), pairs.next()) {
            let q = p + q * (2.0 * cell / 1.2);
            let (a, b) = (field.eval(p), field.eval(q));
            assert!(
                (a - b).abs() <= (p - q).length() + cell,
                "{a} at {p}, {b} at {q}"
            );
        }
        // And a ray that steps by it never goes through the cap.
        let program = Program::compile(&Node::grid(field.clone(), Vec3::ZERO, 0));
        let moved = program.moved();
        let mut steps = 0;
        for p in scattered(6000, Vec3::splat(1.2)) {
            let safe = (program.eval(p) - 2.0 * moved) * program.step_scale();
            if safe <= 0.0 {
                continue;
            }
            for q in scattered(6, Vec3::ONE) {
                let step = q.normalize_or_zero() * safe;
                assert!(program.eval(p + step) > 0.0, "{safe} from {p}");
                steps += 1;
            }
        }
        assert!(steps > 3000, "{steps}");
    }
}

#[test]
fn a_box_of_a_mesh_is_read_in_finer_cells_where_the_whole_is() {
    use barro_mesh::import::Region;
    use barro_mesh::library::Library;

    let (_, mesh) = ball(0.8);
    let (bytes, _) = encode_scaled(&mesh, Format::Stl, 25.0).unwrap();
    let soup = read(&bytes, "stl").unwrap();
    // A ball of radius 1 on the ground: its middle is at (0, 1, 0).
    let whole = Placement {
        height: Some(2.0),
        up: Vec3::Z,
        ..Placement::default()
    };
    let only = |low: Vec3, high: Vec3, at: Option<Vec3>| Placement {
        only: Some(Region { low, high, at }),
        ..whole
    };
    let all = to_field(&soup, whole).unwrap();
    let top = only(Vec3::new(-0.5, 1.5, -0.5), Vec3::new(0.5, 2.3, 0.5), None);
    let piece = to_field(&soup, top).unwrap();

    // The size is the one of the whole mesh, and the box is cut to it.
    assert_eq!(piece.size, all.size);
    let [low, high] = piece.region.unwrap();
    assert_eq!(low, [-0.5, 1.5, -0.5]);
    assert!((high[1] - 2.0).abs() < 1e-4 && high[0] == 0.5, "{high:?}");
    assert_eq!(all.region, None);
    // The cells are spent on the box: its longest side is 1 of the 2.
    let (cell, coarse) = (piece.field.cell(), all.field.cell());
    assert!((cell - 1.0 / 128.0).abs() < 1e-3 * cell, "{cell}");
    assert!((coarse / cell - 2.0).abs() < 1e-3);
    assert!((piece.field.reach() - 0.125).abs() < 2.0 * cell);
    assert!(piece.field.margin() < cell, "its faces cut the mesh");

    // In the box it is the whole mesh, in the same place, only finer.
    let middle = Vec3A::new(0.0, 0.75, 0.0);
    let mut worst = 0.0f32;
    for p in scattered(20_000, Vec3::new(0.5, 0.25, 0.5)) {
        let p = p + middle;
        let exact = p.length() - 1.0;
        if exact.abs() < 0.1 {
            worst = worst.max((piece.field.eval(p) - exact).abs());
        }
        assert_eq!(piece.field.eval(p) < 0.0, exact < 0.0, "at {p}");
    }
    // As near as the facets of the file let it be.
    assert!(worst < 0.1 * cell, "{worst}");
    // Past the box the ball goes on for an eighth of it, inside as it is,
    // and then ends flat: the middle of the ball is outside the piece.
    assert!(piece.field.eval(Vec3A::new(0.0, 0.45, 0.0)) < 0.0);
    assert!(piece.field.eval(Vec3A::new(0.0, 0.2, 0.0)) > 0.0);
    assert!(all.field.eval(Vec3A::new(0.0, 0.2, 0.0)) < 0.0);

    // Put elsewhere, the box is told where the mesh is.
    let at = Vec3::new(3.0, 0.0, 0.0);
    let moved = to_field(
        &soup,
        only(
            Vec3::new(2.5, 0.5, -0.5),
            Vec3::new(3.5, 1.3, 0.5),
            Some(at),
        ),
    )
    .unwrap();
    assert_eq!(moved.field.cell(), cell);
    assert_eq!(moved.field.origin(), piece.field.origin());

    // What cannot be read says what to fix.
    let flat = to_field(&soup, only(Vec3::ONE, Vec3::new(2.0, 1.0, 2.0), None)).unwrap_err();
    assert!(flat.contains("has no size"), "{flat}");
    let away = to_field(&soup, only(Vec3::splat(5.0), Vec3::splat(6.0), None)).unwrap_err();
    assert!(
        away.contains("misses the mesh") && away.contains("(-1.000, 0.000, -1.000)"),
        "{away}"
    );
    let deep = Vec3::new(0.0, 1.0, 0.0);
    let inside = to_field(
        &soup,
        only(deep - Vec3::splat(0.05), deep + Vec3::splat(0.05), None),
    )
    .unwrap_err();
    assert!(
        inside.contains("has no surface of the mesh in it"),
        "{inside}"
    );

    // The same file, whole and in part, is two fields the reader keeps.
    let dir = std::env::temp_dir().join(format!("barro-region-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("ball.stl"), &bytes).unwrap();
    let library = Library::new(&dir);
    let (a, b) = (
        library.load("ball.stl", whole).unwrap(),
        library.load("ball.stl", top).unwrap(),
    );
    assert_ne!(a.field.id(), b.field.id());
    assert_eq!((a.region, a.size), (None, b.size));
    assert_eq!(b.region, piece.region);
    assert!(b.notes.is_empty(), "{:?}", b.notes);
    assert!(std::sync::Arc::ptr_eq(
        &b.field,
        &library.load("ball.stl", top).unwrap().field
    ));
    assert_eq!(library.kept().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}
