use barro_inspect::{inspect, Options, PartBox, Report};
use barro_sdf::{Node, Program, Vec3};

fn names() -> Vec<String> {
    ["body", "arm", "fin"].map(String::from).to_vec()
}

fn measure(node: &Node, height_mm: Option<f32>) -> Report {
    let options = Options {
        height_mm,
        ..Options::default()
    };
    inspect(&Program::compile(node), &names(), &[], options).expect("the model has a surface")
}

fn ball(x: f32, y: f32, z: f32, r: f32, part: u16) -> Node {
    Node::sphere(Vec3::new(x, y, z), r, part)
}

/// A ball cut flat at 60% of its radius under the centre.
fn sitting_ball() -> Node {
    Node::flat_base(ball(0.0, 0.0, 0.0, 1.0, 0), -0.6)
}

#[test]
fn a_sitting_ball_has_nothing_to_fix() {
    let report = measure(&sitting_ball(), Some(40.0));
    assert!(report.issues.is_empty(), "{:#?}", report.issues);
    // Its underside is steep everywhere: no supports.
    assert!(report.notes.is_empty(), "{:#?}", report.notes);
    assert!(report.overhang.supports.is_empty());
    assert!((report.size[1] - 1.6).abs() < 0.03, "{:?}", report.size);
    assert_eq!(report.size_mm.unwrap()[1], 40.0);
    assert_eq!(report.pieces.len(), 1);
    assert_eq!(report.cavities, 0);
    assert!(
        report.base.stands && report.base.contact_share > 0.3,
        "{:?}",
        report.base
    );
    // The cut is a disc of radius 0.8.
    assert!(
        (report.base.contact_size[0] - 1.6).abs() < 0.08,
        "{:?}",
        report.base
    );
    assert!(report.symmetry.mirrored_x);
    assert_eq!(report.overhang.island_count, 0);
    // Volume of the ball minus the cap that was cut off.
    let cap = std::f32::consts::PI * 0.4 * 0.4 * (3.0 - 0.4) / 3.0;
    let expected = 4.0 / 3.0 * std::f32::consts::PI - cap;
    assert!(
        (report.volume - expected).abs() < 0.03 * expected,
        "{}",
        report.volume
    );
    let cm3 = expected * 25.0f32.powi(3) / 1000.0;
    assert!((report.volume_cm3.unwrap() - cm3).abs() < 0.03 * cm3);
}

#[test]
fn a_round_bottom_is_reported() {
    let report = measure(&ball(0.0, 0.0, 0.0, 1.0, 0), None);
    assert_eq!(report.issues.len(), 1, "{:#?}", report.issues);
    assert!(
        report.issues[0].contains("flat_base"),
        "{:#?}",
        report.issues
    );
    assert!(report.size_mm.is_none() && report.wall.min_mm.is_none());
}

#[test]
fn loose_pieces_are_counted_with_their_gap() {
    let node = Node::blend(sitting_ball(), ball(1.5, 0.0, 0.0, 0.3, 1), 0.0);
    let report = measure(&node, None);
    assert_eq!(report.pieces.len(), 2);
    assert!(report.pieces[0].volume_share > 0.9);
    assert_eq!(report.pieces[1].part.as_deref(), Some("arm"));
    // From x = 1 to x = 1.2.
    assert!(
        (report.pieces[1].gap - 0.2).abs() < 0.05,
        "{}",
        report.pieces[1].gap
    );
    assert!(report.issues[0].contains("2 separate pieces") && report.issues[0].contains("`arm`"));
    assert!(!report.symmetry.mirrored_x);
}

#[test]
fn thin_walls_are_found_where_they_are() {
    // A fin 0.04 thick on top of the ball: 1 mm when the piece is 50 mm tall.
    let fin = Node::ellipsoid(Vec3::new(0.0, 1.1, 0.0), Vec3::new(0.02, 0.45, 0.4), 2);
    let node = Node::blend(sitting_ball(), fin, 0.03);
    let report = inspect(
        &Program::compile(&node),
        &names(),
        &[],
        Options {
            height_mm: Some(50.0),
            resolution: 160,
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(
        report.wall.part.as_deref(),
        Some("fin"),
        "{:?}",
        report.wall
    );
    assert!(report.wall.min_mm.unwrap() < 1.2, "{:?}", report.wall);
    assert!(report.wall.at[1] > 1.0, "{:?}", report.wall);
    let issue = report
        .issues
        .iter()
        .find(|i| i.contains("walls as thin"))
        .expect("reported");
    assert!(
        issue.contains("in `fin`") && issue.contains("1.2 mm"),
        "{issue}"
    );

    // The same model printed much taller is fine, and so is the ball alone.
    let tall = inspect(
        &Program::compile(&node),
        &names(),
        &[],
        Options {
            height_mm: Some(400.0),
            resolution: 160,
            ..Options::default()
        },
    )
    .unwrap();
    assert!(
        !tall.issues.iter().any(|i| i.contains("walls")),
        "{:#?}",
        tall.issues
    );
    let solid = measure(&sitting_ball(), Some(50.0));
    assert!(solid.wall.min_mm.unwrap() > 10.0, "{:?}", solid.wall);
}

#[test]
fn hollow_makes_a_cavity_with_the_wall_asked_for() {
    let node = Node::hollow(sitting_ball(), 0.15);
    let report = measure(&node, None);
    assert_eq!((report.pieces.len(), report.cavities), (1, 1));
    assert!((report.wall.min - 0.15).abs() < 0.04, "{:?}", report.wall);
    let solid = measure(&sitting_ball(), None);
    assert!(
        report.volume < 0.5 * solid.volume,
        "{} of {}",
        report.volume,
        solid.volume
    );
    assert!(!report.issues.iter().any(|i| i.contains("separate pieces")));
}

#[test]
fn an_arm_that_hangs_starts_in_mid_air() {
    // A T: the arm sticks out sideways and its end droops below its root.
    let arm = Node::capsule(
        Vec3::new(0.0, 0.6, 0.0),
        Vec3::new(1.8, 0.1, 0.0),
        0.2,
        0.2,
        1,
    );
    let node = Node::blend(sitting_ball(), arm, 0.05);
    let report = measure(&node, None);
    assert_eq!(report.overhang.island_count, 1, "{:#?}", report.overhang);
    let island = &report.overhang.islands[0];
    assert_eq!(island.part.as_deref(), Some("arm"));
    assert!(island.at[0] > 1.5 && island.height > 0.3, "{island:?}");
    assert!(report
        .issues
        .iter()
        .any(|i| i.contains("mid-air") && i.contains("`arm`")));

    // Pointing up instead, it prints without help.
    let up = Node::capsule(
        Vec3::new(0.0, 0.6, 0.0),
        Vec3::new(0.9, 1.6, 0.0),
        0.2,
        0.2,
        1,
    );
    let report = measure(&Node::blend(sitting_ball(), up, 0.05), None);
    assert_eq!(report.overhang.island_count, 0, "{:#?}", report.overhang);
}

#[test]
fn a_thin_post_standing_alone_on_the_bed_is_reported() {
    // A staff beside the ball, held to it only near its top.
    let staff = Node::capsule(
        Vec3::new(1.4, -0.8, 0.0),
        Vec3::new(1.4, 0.7, 0.0),
        0.08,
        0.08,
        1,
    );
    let hand = Node::capsule(
        Vec3::new(0.6, 0.3, 0.0),
        Vec3::new(1.4, 0.6, 0.0),
        0.1,
        0.1,
        2,
    );
    let node = Node::flat_base(
        Node::blend(
            Node::blend(ball(0.0, 0.0, 0.0, 1.0, 0), staff, 0.02),
            hand,
            0.02,
        ),
        -0.6,
    );
    let report = measure(&node, Some(60.0));
    assert_eq!(report.base.slender.len(), 1, "{:#?}", report.base);
    let post = &report.base.slender[0];
    assert_eq!(post.part.as_deref(), Some("arm"));
    // 0.16 wide at 37.5 mm a unit, joined about 1.1 above the bed.
    assert!(
        (post.width_mm - 6.0).abs() < 1.2
            && post.rises_mm > 25.0
            && post.rises_mm < 50.0
            && post.reach_mm >= post.rises_mm,
        "{post:?}"
    );
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.contains("`arm` stands on the bed by a small patch") && i.contains("brim")),
        "{:#?}",
        report.issues
    );
    // Without a height there is no size to judge it by.
    let report = measure(&node, None);
    assert!(report.base.slender.is_empty() && report.issues.is_empty());
    // Twice as thick, it holds.
    let thick = Node::capsule(
        Vec3::new(1.4, -0.8, 0.0),
        Vec3::new(1.4, 0.7, 0.0),
        0.2,
        0.2,
        1,
    );
    let node = Node::flat_base(
        Node::blend(
            Node::blend(ball(0.0, 0.0, 0.0, 1.0, 0), thick, 0.02),
            hand_again(),
            0.02,
        ),
        -0.6,
    );
    let report = measure(&node, Some(60.0));
    assert!(report.base.slender.is_empty(), "{:#?}", report.base);
}

fn hand_again() -> Node {
    Node::capsule(
        Vec3::new(0.6, 0.3, 0.0),
        Vec3::new(1.4, 0.6, 0.0),
        0.1,
        0.1,
        2,
    )
}

#[test]
fn a_flat_underside_in_the_air_is_noted_as_needing_supports() {
    // An arm straight out: nothing starts in mid-air, but its underside is flat.
    let arm = Node::capsule(
        Vec3::new(0.0, 0.6, 0.0),
        Vec3::new(1.8, 0.6, 0.0),
        0.2,
        0.2,
        1,
    );
    let node = Node::blend(sitting_ball(), arm, 0.05);
    let report = measure(&node, Some(60.0));
    assert_eq!(report.overhang.island_count, 0, "{:#?}", report.overhang);
    assert!(report.issues.is_empty(), "{:#?}", report.issues);
    let support = &report.overhang.supports[0];
    assert_eq!(support.part, "arm");
    assert!(
        support.area_mm2.unwrap() > 50.0 && support.height > 0.8,
        "{support:?}"
    );
    assert!(
        report.notes.len() == 1 && report.notes[0].contains("supports under `arm`"),
        "{:#?}",
        report.notes
    );
    // The same model without a height still names the part.
    let report = measure(&node, None);
    assert_eq!(report.overhang.supports[0].part, "arm");
    assert!(report.overhang.supports[0].area_mm2.is_none());
}

#[test]
fn a_top_heavy_piece_may_tip() {
    // A big ball far to the side of a small foot.
    let foot = Node::flat_base(ball(0.0, 0.0, 0.0, 0.4, 0), -0.2);
    let node = Node::blend(foot, ball(1.3, 0.9, 0.0, 0.9, 1), 0.3);
    let report = measure(&node, None);
    assert!(!report.base.stands, "{:?}", report.base);
    assert!(
        report.issues.iter().any(|i| i.contains("tip over")),
        "{:#?}",
        report.issues
    );
}

#[test]
fn parts_are_listed_with_their_share_of_the_height() {
    let program = Program::compile(&sitting_ball());
    let parts = [PartBox {
        name: "eye".to_string(),
        bounds: Node::sphere(Vec3::new(0.3, 0.5, 0.8), 0.2, 0).bounds(),
    }];
    let report = inspect(&program, &names(), &parts, Options::default()).unwrap();
    assert_eq!(report.parts[0].name, "eye");
    assert_eq!(report.parts[0].height_share, 0.25);
    assert_eq!(report.parts[0].center, [0.3, 0.5, 0.8]);
    let json = serde_json::to_string(&report).unwrap();
    assert!(
        json.contains("\"issues\":[]") && !json.contains("size_mm"),
        "{json}"
    );
}

#[test]
fn a_deep_groove_on_both_sides_is_still_mirrored() {
    let arms = Node::blend(
        ball(0.95, 0.8, 0.0, 0.35, 1),
        ball(-0.95, 0.8, 0.0, 0.35, 1),
        0.0,
    );
    let groove = |x: f32| {
        [
            (Vec3::new(x, 1.15, 0.0), 0.2),
            (Vec3::new(x, 0.45, 0.0), -0.9),
        ]
    };
    let points = [groove(0.95), groove(-0.95)].concat();
    let report = measure(
        &Node::blend_points(ball(0.0, 0.8, 0.0, 0.8, 0), arms, points),
        None,
    );
    assert!(report.symmetry.mirrored_x, "{}", report.symmetry.deviation);
}

#[test]
fn a_model_that_is_not_printed_is_not_judged_for_printing() {
    // A round ball in the air with a thin fin: every print check would fail.
    let fin = Node::capsule(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.6, 0.0, 0.0),
        0.02,
        0.02,
        2,
    );
    let node = Node::blend(ball(0.0, 0.0, 0.0, 1.0, 0), fin, 0.01);
    let printed = measure(&node, Some(40.0));
    assert!(printed.print_checks && !printed.issues.is_empty());

    let options = Options {
        height_mm: Some(40.0),
        print: false,
        ..Options::default()
    };
    let shown = inspect(&Program::compile(&node), &names(), &[], options).unwrap();
    assert!(!shown.print_checks);
    assert!(
        shown.issues.is_empty() && shown.notes.is_empty(),
        "{:#?}",
        shown.issues
    );
    // It is measured all the same.
    assert_eq!(shown.size_mm, printed.size_mm);
    assert_eq!(shown.wall.min_mm, printed.wall.min_mm);

    // Loose pieces are a defect of any model.
    let loose = Node::blend(
        ball(0.0, 0.0, 0.0, 1.0, 0),
        ball(3.0, 0.0, 0.0, 0.3, 1),
        0.0,
    );
    let shown = inspect(&Program::compile(&loose), &names(), &[], options).unwrap();
    assert!(
        shown.issues.len() == 1 && shown.issues[0].contains("separate pieces"),
        "{:#?}",
        shown.issues
    );
}

#[test]
fn a_small_foot_that_goes_far_before_it_joins_is_reported_though_it_rises_little() {
    // A toe on the bed beside the body, held by a thin limb that lies low.
    let toe = ball(1.6, -0.55, 0.0, 0.12, 1);
    let limb = Node::capsule(
        Vec3::new(1.6, -0.5, 0.0),
        Vec3::new(0.7, -0.2, 0.0),
        0.07,
        0.07,
        2,
    );
    let node = Node::flat_base(
        Node::blend(
            Node::blend(ball(0.0, 0.0, 0.0, 1.0, 0), limb, 0.02),
            toe,
            0.02,
        ),
        -0.6,
    );
    let report = measure(&node, Some(60.0));
    assert_eq!(report.base.slender.len(), 1, "{:#?}", report.base);
    let foot = &report.base.slender[0];
    // The patch is about 8 mm across; the limb reaches the body within 15 mm
    // of height, some 25 mm away.
    assert!(
        foot.width_mm > 5.0 && foot.width_mm < 11.0 && foot.rises_mm < 15.0 && foot.reach_mm > 15.0,
        "{foot:?}"
    );
    assert!(
        report
            .issues
            .iter()
            .any(|i| i.contains("stands on the bed by a small patch") && i.contains("from it")),
        "{:#?}",
        report.issues
    );
}

/// A strand that tapers to a tip thinner than a cell of any grid in use.
fn strand() -> Node {
    Node::sweep(
        vec![
            (Vec3::new(0.1, 1.6, 0.0), 0.003),
            (Vec3::new(0.1, 1.4, 0.0), 0.0004),
        ],
        0,
    )
}

#[test]
fn the_scale_of_a_thin_part_is_the_one_of_its_true_height() {
    // From the round end at 1.603 to the tip at 1.3996.
    let height = 0.2034;
    let report = measure(&strand(), Some(200.0));
    let scale = report.mm_per_unit.unwrap();
    assert!(
        (scale * height / 200.0 - 1.0).abs() < 1e-3,
        "{scale} mm per unit makes the strand {} mm tall",
        scale * height
    );
    assert_eq!(report.size_mm.unwrap()[1], 200.0);
    // Enough digits to put the piece back where it was.
    assert!((scale - 200.0 / height).abs() < 0.05, "{scale}");
}

#[test]
fn a_fragment_the_mesh_broke_off_is_not_a_loose_piece() {
    // A ball with a long hair whose far half is thinner than a cell of the
    // check: the mesh loses stretches of it and keeps fragments.
    let hair = Node::sweep(
        vec![
            (Vec3::new(0.0, 0.9, 0.0), 0.05),
            (Vec3::new(0.3, 1.9, 0.0), 0.012),
            (Vec3::new(0.35, 2.1, 0.0), 0.02),
            (Vec3::new(0.4, 2.3, 0.0), 0.004),
        ],
        1,
    );
    let node = Node::blend(sitting_ball(), hair, 0.0);
    let report = measure(&node, None);
    assert!(report.pieces.len() > 1, "the mesh of the check is whole");
    assert!(
        report.pieces[1..].iter().all(|p| p.thin_link),
        "{:#?}",
        report.pieces
    );
    // Nothing tells the agent to move a part that is where it should be.
    assert!(
        !report.issues.iter().any(|i| i.contains("separate pieces")),
        "{:#?}",
        report.issues
    );
    let note = report
        .notes
        .iter()
        .find(|n| n.contains("thinner than a cell"));
    let note = note.unwrap_or_else(|| panic!("{:#?}", report.notes));
    assert!(
        note.contains("`arm`") && note.contains("keeps the model whole"),
        "{note}"
    );

    // A part that is apart is still one, beside a fragment or alone.
    let apart = Node::blend(node, ball(1.5, 0.0, 0.0, 0.3, 2), 0.0);
    let report = measure(&apart, None);
    let loose: Vec<_> = report.pieces.iter().filter(|p| !p.thin_link).collect();
    assert_eq!(loose.len(), 2, "{:#?}", report.pieces);
    assert!(
        report.issues[0].contains("2 separate pieces") && report.issues[0].contains("`fin`"),
        "{:#?}",
        report.issues
    );
    // Also a small one a cell and a half from the model: close is not joined.
    let bead = Node::blend(sitting_ball(), ball(1.05, 0.0, 0.0, 0.03, 2), 0.0);
    let report = measure(&bead, None);
    assert_eq!(report.pieces.len(), 2);
    assert!(!report.pieces[1].thin_link && report.issues[0].contains("`fin`"));
    // The distance is the one between the two, not between samples of them:
    // from x = 1 to x = 1.02.
    assert!(
        (report.pieces[1].gap - 0.02).abs() < 0.004,
        "{}",
        report.pieces[1].gap
    );
    // And as close as the mesh of the check can still tell two pieces, about
    // half a cell: the walk never crosses the gap between them.
    for hair in [0.015, 0.009, 0.007] {
        let bead = Node::blend(sitting_ball(), ball(1.03 + hair, 0.0, 0.0, 0.03, 2), 0.0);
        let report = measure(&bead, None);
        assert_eq!(report.pieces.len(), 2, "{hair}");
        assert!(!report.pieces[1].thin_link, "{hair}");
        assert!(
            (report.pieces[1].gap - hair).abs() < 0.003,
            "{hair}: {}",
            report.pieces[1].gap
        );
    }
}

#[test]
fn a_piece_is_measured_against_the_mesh_it_was_built_on() {
    use barro_inspect::{inspect_against, Against};
    use barro_sdf::{sample_grid, Field, Vec3A, REFERENCE};

    // The mesh that was read: a ball of radius 1, on a grid.
    let (cell, side) = (1.0 / 24.0, 73usize);
    let origin = Vec3A::splat(-0.5 * (side - 1) as f32 * cell);
    let exact = Program::compile(&ball(0.0, 0.0, 0.0, 1.0, 0));
    let values = sample_grid(&exact, origin, cell, [side; 3], f32::INFINITY);
    let field = std::sync::Arc::new(Field::new(origin.into(), cell, [side as u32; 3], values));
    let body = Node::grid(field, Vec3::ZERO, REFERENCE);
    let reference = Program::compile(&body);
    let against = ["body".to_string()];
    let measure = |node: &Node, height_mm| {
        let options = Options {
            height_mm,
            print: false,
            ..Options::default()
        };
        let against = Against {
            program: &reference,
            names: &against,
        };
        inspect_against(
            &Program::compile(node),
            &names(),
            &[],
            options,
            Some(against),
        )
        .expect("the model has a surface")
    };

    // A cap around the top of it, with a gap of 0.05 left.
    let cap = Node::carve(
        Node::keep(
            Node::offset(body.clone(), 0.2, Some(1)),
            Node::ellipsoid(Vec3::new(0.0, 0.9, 0.0), Vec3::new(1.5, 0.6, 1.5), 2),
        ),
        Node::offset(body.clone(), 0.05, Some(1)),
        0.0,
    );
    let report = measure(&cap, None);
    let fit = report
        .fit
        .as_ref()
        .expect("there is a mesh to measure against");
    assert_eq!(fit.against, ["body"]);
    assert_eq!(fit.intrusion, 0.0);
    assert!((fit.clearance - 0.05).abs() < 0.004, "{fit:?}");
    assert!(
        fit.precision > 0.5 * cell && fit.precision < cell,
        "{fit:?}"
    );
    assert_eq!(fit.part.as_deref(), Some("arm"));
    assert!(fit.clearance_mm.is_none());
    assert!(report.issues.is_empty(), "{:#?}", report.issues);
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("does not go into `body`")),
        "{:#?}",
        report.notes
    );
    // With a height, the gap is in millimetres.
    let report = measure(&cap, Some(30.0));
    let fit = report.fit.as_ref().unwrap();
    let scale = report.mm_per_unit.unwrap();
    assert!((fit.clearance_mm.unwrap() - 0.05 * scale).abs() < 0.004 * scale);

    // A horn stuck into it goes in by what is under the surface.
    let horn = ball(0.0, 1.0, 0.0, 0.3, 2);
    let report = measure(&horn, None);
    let fit = report.fit.as_ref().unwrap();
    assert!(
        (fit.intrusion - 0.3).abs() < 0.01 && fit.clearance == 0.0,
        "{fit:?}"
    );
    assert!((fit.at[1] - 0.7).abs() < 0.02, "the deepest place: {fit:?}");
    assert!(
        report.issues[0].starts_with("the model goes 0.")
            && report.issues[0].contains("into `body`")
            && report.issues[0].contains("in `fin`")
            && report.issues[0].contains("offset(body, by: 0.01)"),
        "{:#?}",
        report.issues
    );

    // Without a mesh, nothing is said about one.
    assert!(
        inspect(&Program::compile(&horn), &names(), &[], Options::default())
            .unwrap()
            .fit
            .is_none()
    );
}

#[test]
fn a_piece_at_the_hole_of_an_open_mesh_is_measured_to_where_the_mesh_ends() {
    use barro_inspect::{inspect_against, Against};
    use barro_mesh::import::{to_field, Placement, Soup};

    // A box two units to a side without its bottom, open at y = -1: a body
    // cut at the neck, a scan with no base.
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
    let placement = Placement {
        detail: 64,
        ..Placement::default()
    };
    let imported = to_field(&Soup { positions, indices }, placement).unwrap();
    let cell = imported.field.cell();
    let mesh = Node::grid(
        std::sync::Arc::new(imported.field),
        Vec3::ZERO,
        barro_sdf::REFERENCE,
    );
    let reference = Program::compile(&mesh);
    let against = ["body".to_string()];
    let fit = |piece: Node| {
        let options = Options {
            print: false,
            ..Options::default()
        };
        let against = Against {
            program: &reference,
            names: &against,
        };
        inspect_against(
            &Program::compile(&piece),
            &names(),
            &[],
            options,
            Some(against),
        )
        .expect("the piece has a surface")
        .fit
        .expect("there is a mesh to measure against")
    };
    // A plug that goes 0.05 through the hole, far from every wall: that is
    // how deep it is in, not the distance to the nearest triangle.
    let plug = fit(ball(0.0, -1.25, 0.0, 0.3, 1));
    assert!((plug.intrusion - 0.05).abs() < cell, "{plug:?}");
    // And one that stops 0.1 short of it.
    let short = fit(ball(0.0, -1.4, 0.0, 0.3, 1));
    assert_eq!(short.intrusion, 0.0, "{short:?}");
    assert!((short.clearance - 0.1).abs() < cell, "{short:?}");
}
