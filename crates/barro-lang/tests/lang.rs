use barro_lang::{build, parse, Diagnostic, Expr, Model};
use barro_sdf::{Program, Vec3A};

fn model(source: &str) -> Model {
    let parsed = parse(source);
    assert!(parsed.errors.is_empty(), "{:#?}", parsed.errors);
    build(&parsed.definitions()).unwrap_or_else(|e| panic!("{e:#?}"))
}

fn errors(source: &str) -> Vec<Diagnostic> {
    let parsed = parse(source);
    if !parsed.errors.is_empty() {
        return parsed.errors;
    }
    build(&parsed.definitions()).err().unwrap_or_default()
}

const TWO_SPHERES: &str = "
# two fused spheres
a = sphere(at: (-0.4, 0, 0), r: 0.6)
b = sphere(at: (0.45, 0.1, 0), r: 0.5)
both = blend(a, b, k: 0.3)
";

#[test]
fn parses_the_exit_criterion_scene() {
    let m = model(TWO_SPHERES);
    assert_eq!(m.parts, ["a", "b", "both"]);
    assert_eq!(m.roots, ["both"]);
    assert!(m.warnings.is_empty());
    let program = Program::compile(&m.root.unwrap());
    assert!(program.eval(Vec3A::new(-0.4, 0.0, 0.0)) < 0.0);
    assert!(program.eval(Vec3A::new(0.0, 2.0, 0.0)) > 0.0);
    assert_eq!(program.sample(Vec3A::new(-1.2, 0.0, 0.0)).part, 0);
    assert_eq!(program.sample(Vec3A::new(1.2, 0.0, 0.0)).part, 1);
}

#[test]
fn pipe_is_a_call_with_the_left_side_first() {
    let piped = parse("x = blend(a, b, k: 0.1) |> blend(c, k: 0.2)");
    let nested = parse("x = blend(blend(a, b, k: 0.1), c, k: 0.2)");
    assert!(piped.errors.is_empty(), "{:#?}", piped.errors);
    fn strip(e: &Expr) -> String {
        match e {
            Expr::Call { name, args } => format!(
                "{}({})",
                name.node,
                args.iter()
                    .map(|a| format!(
                        "{}{}",
                        a.name
                            .as_ref()
                            .map(|n| format!("{}:", n.node))
                            .unwrap_or_default(),
                        strip(&a.value.node)
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Expr::Ref(n) => n.clone(),
            Expr::Number(n) => n.to_string(),
            other => format!("{other:?}"),
        }
    }
    assert_eq!(
        strip(&piped.definitions()[0].value.node),
        strip(&nested.definitions()[0].value.node)
    );
}

#[test]
fn ellipsoid_accepts_size_in_both_spellings() {
    let a = model("h = ellipsoid(at: (0, 1, 0), size[0.4, 0.5, 0.45])");
    let b = model("h = ellipsoid(at: (0, 1, 0), size: (0.4, 0.5, 0.45))");
    assert_eq!(a.root, b.root);
    let program = Program::compile(&a.root.unwrap());
    assert!(program.eval(Vec3A::new(0.0, 1.49, 0.0)) < 0.0);
    assert!(program.eval(Vec3A::new(0.0, 1.51, 0.0)) > 0.0);
    assert!(program.eval(Vec3A::new(0.41, 1.0, 0.0)) > 0.0);
}

#[test]
fn definition_keeps_its_text_and_layout_does_not_matter() {
    let parsed = parse("a = sphere(\n  at: (0, 0, 0),  # centre\n  r: 1,\n)\nb = sphere(r: 2)");
    assert!(parsed.errors.is_empty(), "{:#?}", parsed.errors);
    assert_eq!(parsed.definitions().len(), 2);
    assert_eq!(parsed.definitions()[1].text(), "b = sphere(r: 2)");
}

#[test]
fn several_unused_parts_warn_and_are_all_shown() {
    let m = model("a = sphere(r: 1)\nb = sphere(at: (3, 0, 0), r: 1)");
    assert_eq!(m.roots, ["a", "b"]);
    assert_eq!(m.warnings.len(), 1);
    assert!(m.warnings[0].message.contains("`a`, `b`"));
    let program = Program::compile(&m.root.unwrap());
    assert!(program.eval(Vec3A::ZERO) < 0.0);
    assert!(program.eval(Vec3A::new(3.0, 0.0, 0.0)) < 0.0);
}

#[test]
fn blend_without_k_is_smooth_by_default() {
    let m = model("a = sphere(r: 1)\nb = sphere(at: (1.2, 0, 0), r: 0.4)\nc = blend(a, b)");
    let smooth = Program::compile(&m.root.unwrap());
    let hard = Program::compile(
        &model("a = sphere(r: 1)\nb = sphere(at: (1.2, 0, 0), r: 0.4)\nc = blend(a, b, k: 0)")
            .root
            .unwrap(),
    );
    // On the seam of the two spheres the smooth union is strictly lower.
    let seam = Vec3A::new(0.98, 0.3, 0.0);
    assert!(smooth.eval(seam) < hard.eval(seam));
}

#[test]
fn unknown_part_suggests_the_closest_name() {
    let e = errors("torso = sphere(r: 1)\nbody = blend(torso, tors0)");
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].message, "part `tors0` does not exist");
    assert_eq!(e[0].help.as_deref(), Some("did you mean `torso`?"));
    assert_eq!((e[0].line, e[0].column), (Some(2), Some(21)));
    assert_eq!(e[0].part.as_deref(), Some("body"));
}

#[test]
fn self_reference_is_an_error_with_a_new_name_suggested() {
    let e = errors("body = sphere(r: 1)\nbody = blend(body, sphere(r: 2))");
    // Both definitions are in the script; the scene (barro-core) keeps the last.
    assert!(
        e.iter()
            .any(|d| d.message == "`body` is used in its own definition"),
        "{e:#?}"
    );
}

#[test]
fn mutual_dependency_is_an_error() {
    let e = errors("a = blend(b, sphere(r: 1))\nb = blend(a, sphere(r: 1))");
    assert_eq!(e.len(), 1, "{e:#?}");
    assert!(e[0].message.contains("depend on each other"));
}

#[test]
fn every_error_of_a_script_comes_back_at_once() {
    let e = errors("a = sphere(r: 0)\nb = sphere(radius: 1)\nc = cube(r: 1)\nd = blend(a)");
    let messages: Vec<&str> = e.iter().map(|d| d.message.as_str()).collect();
    assert!(
        messages.iter().any(|m| m.contains("greater than zero")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("has no argument `radius`")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("needs `r`")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| m.contains("function `cube` does not exist")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("at least two shapes")),
        "{messages:?}"
    );
}

#[test]
fn syntax_errors_point_at_the_line_and_do_not_hide_the_next_ones() {
    let e = errors("a = sphere(r: 1\nb = sphere(r: 2)\nc = = 3\nd = sphere(r: 1)");
    assert!(e.len() >= 2, "{e:#?}");
    assert!(e.iter().all(|d| d.message.starts_with("syntax error")));
    assert!(e.iter().any(|d| d.line == Some(3)), "{e:#?}");
    let good = parse("a = sphere(r: 1)\nc = = 3\nd = sphere(r: 1)");
    assert_eq!(good.errors.len(), 1);
    assert_eq!(
        good.definitions().len(),
        2,
        "lines around the bad one still parse"
    );
}

#[test]
fn rendered_diagnostic_shows_the_source_line() {
    let e = errors("torso = sphere(r: 1)\nbody = blend(torso, tors0)");
    let text = e[0].render(false);
    assert!(text.contains("part `tors0` does not exist"), "{text}");
    assert!(text.contains("body = blend(torso, tors0)"), "{text}");
    assert!(text.contains("did you mean `torso`?"), "{text}");
}

#[test]
fn empty_script_is_an_empty_scene() {
    let m = model("# nothing yet\n");
    assert!(m.root.is_none());
    assert!(m.roots.is_empty());
}

fn program(source: &str) -> Program {
    Program::compile(&model(source).root.expect("the scene has a shape"))
}

fn inside(program: &Program, x: f32, y: f32, z: f32) -> bool {
    program.eval(Vec3A::new(x, y, z)) < 0.0
}

const CREATURE: &str = "
torso     = sweep(spline[(0,0,0),(0,1.2,0.1),(0,2,0)], radius[0.6,0.7,0.45])
neck      = sweep(from: torso.top, dir: up, len: 0.4, radius[0.25,0.2])
head      = ellipsoid(at: neck.end + up*0.35, size[0.4,0.5,0.45])
body      = blend(torso, neck, k:0.15) |> blend(head, k:0.1)
eye_l     = sphere(at: head.local(0.4,0.2,0.9), r:0.08)
figure    = carve(body, mirror_x(eye_l), k:0.03) |> flat_base()
";

#[test]
fn the_creature_of_the_plan_builds() {
    let m = model(CREATURE);
    assert_eq!(m.roots, ["figure"]);
    assert!(m.warnings.is_empty(), "{:#?}", m.warnings);
    let p = Program::compile(&m.root.unwrap());
    // torso.top is the tip of the torso (2 + 0.45), the neck ends 0.4 above
    // it and the head is centred 0.35 above that.
    assert!(inside(&p, 0.0, 3.2, 0.0), "centre of the head");
    assert!(inside(&p, 0.0, 2.6, 0.0), "the neck");
    assert!(!inside(&p, 0.0, 3.75, 0.0), "above the head");
    // Both eyes are carved out, in mirrored places.
    let eye = Vec3A::new(0.16, 3.3, 0.405);
    assert!(p.eval(eye) > 0.0 && p.eval(Vec3A::new(-eye.x, eye.y, eye.z)) > 0.0);
    assert!(inside(&p, 0.0, 3.3, 0.3), "between the eyes");
    // The base is flat: nothing below the cut, material right above it.
    let floor = p.bounds().min.y;
    assert!(floor > -0.6 && floor < -0.4, "{floor}");
    assert!(!inside(&p, 0.0, floor - 0.01, 0.0) && inside(&p, 0.0, floor + 0.01, 0.0));
}

#[test]
fn a_box_has_round_edges_and_the_anchors_of_any_part() {
    let boxed = |rest: &str| {
        let m = model(&format!("a = box(at: (1, 2, 3), size[0.5, 1, 2]{rest})"));
        let Some(barro_sdf::Node::Box {
            center,
            half,
            round,
            ..
        }) = m.nodes[0].clone()
        else {
            panic!("not a box")
        };
        assert_eq!(center.to_array(), [1.0, 2.0, 3.0]);
        assert_eq!(half.to_array(), [0.5, 1.0, 2.0]);
        round
    };
    // Soft when nothing is said: a fifth of the thinnest half-size.
    assert!((boxed("") - 0.1).abs() < 1e-6);
    assert_eq!(boxed(", round: 0.25"), 0.25);
    assert_eq!(boxed(", round: 0"), 0.0);
    assert_eq!(boxed(", round: 0.5"), 0.5);
    // One number is a cube, and the centre is the origin when left out.
    let m = model("a = box(size: 0.3)");
    assert!(matches!(
        m.nodes[0].clone(),
        Some(barro_sdf::Node::Box { center, half, .. })
            if center == barro_sdf::Vec3::ZERO && half == barro_sdf::Vec3::splat(0.3)
    ));
    // Its anchors are those of an ellipsoid of the same size: the faces.
    let at = |anchor: &str| {
        let source = format!(
            "a = box(at: (1, 2, 3), size[0.5, 1, 2])\nprobe = sphere(at: {anchor}, r: 0.01)\nm = blend(a, probe, k: 0)"
        );
        let Some(barro_sdf::Node::Sphere { center, .. }) = model(&source).nodes[1].clone() else {
            panic!("not a sphere")
        };
        center.to_array()
    };
    assert_eq!(at("a.top"), [1.0, 3.0, 3.0]);
    assert_eq!(at("a.left"), [0.5, 2.0, 3.0]);
    assert_eq!(at("a.front"), [1.0, 2.0, 5.0]);
    assert_eq!(at("a.center"), [1.0, 2.0, 3.0]);
    assert_eq!(at("a.local(1, 1, 1)"), [1.5, 3.0, 5.0]);

    let message = |source: &str| {
        let e = errors(source);
        assert!(!e.is_empty(), "{source} should fail");
        format!("{} {}", e[0].message, e[0].help.clone().unwrap_or_default())
    };
    assert!(message("a = box(at: (0, 0, 0))")
        .contains("box(at: (0, 1, 0), size[0.4, 0.5, 0.45], round: 0.05)"));
    assert!(message("a = box(size[0.5, 1, 2], round: 0.6)")
        .contains("from 0 to the smallest of `size`, which is 0.5, got 0.6"));
    assert!(message("a = box(size[0.5, 1, 2], round: -0.1)").contains("`round: 0` is a sharp box"));
    assert!(message("a = box(size[0.5, 1])").contains("`size` has three values, found 2"));
    assert!(message("a = box(size[0.5, 1, 0])").contains("greater than zero"));
    assert!(message("a = box(size[0.5, 1, 2], r: 0.1)").contains("`r`"));
}

#[test]
fn anchors_are_where_they_say() {
    let at = |anchor: &str| {
        let source = format!(
            "a = ellipsoid(at: (1, 2, 3), size[0.5, 1, 2])\nprobe = sphere(at: {anchor}, r: 0.01)\nm = blend(a, probe, k: 0)"
        );
        let Some(barro_sdf::Node::Sphere { center, .. }) = model(&source).nodes[1].clone() else {
            panic!("probe is a sphere");
        };
        center.to_array()
    };
    assert_eq!(at("a.top"), [1.0, 3.0, 3.0]);
    assert_eq!(at("a.bottom"), [1.0, 1.0, 3.0]);
    assert_eq!(at("a.left"), [0.5, 2.0, 3.0]);
    assert_eq!(at("a.right"), [1.5, 2.0, 3.0]);
    assert_eq!(at("a.front"), [1.0, 2.0, 5.0]);
    assert_eq!(at("a.back"), [1.0, 2.0, 1.0]);
    assert_eq!(at("a.center"), [1.0, 2.0, 3.0]);
    assert_eq!(at("a.local(1, -1, 0.5)"), [1.5, 1.0, 4.0]);
    assert_eq!(at("a.top + up * 0.5 - (1, 0, 0) / 2"), [0.5, 3.5, 3.0]);
    assert_eq!(at("(a.top.y, -a.left.x * 2, 4 - 1 - 2)"), [3.0, -1.0, 1.0]);
}

#[test]
fn axis_anchors_follow_the_centre_line() {
    let at = |anchor: &str| {
        let source = format!(
            "leg = capsule(from: (0, 0, 0), to: (0, 2, 0), radius[0.3, 0.1])\nprobe = sphere(at: {anchor}, r: 0.01)\nm = blend(leg, probe, k: 0)"
        );
        let Some(barro_sdf::Node::Sphere { center, .. }) = model(&source).nodes[1].clone() else {
            panic!("probe is a sphere");
        };
        center.to_array()
    };
    assert_eq!(at("leg.start"), [0.0, 0.0, 0.0]);
    assert_eq!(at("leg.end"), [0.0, 2.0, 0.0]);
    assert_eq!(at("leg.axis(0.25)"), [0.0, 0.5, 0.0]);
    assert_eq!(at("leg.axis(1.5)"), [0.0, 3.0, 0.0]);
    assert_eq!(at("leg.top"), [0.0, 2.1, 0.0], "the tip, not the box");
    assert_eq!(at("leg.bottom"), [0.0, -0.3, 0.0]);
    let e = errors("s = sphere(r: 1)\np = sphere(at: s.end, r: 0.1)");
    assert!(e[0].message.contains("needs a centre line"), "{e:#?}");
}

#[test]
fn sweep_follows_its_spline_and_profile() {
    let p = program("tail = sweep(spline[(0,0,0),(1,0,0),(2,1,0),(3,1,0)], radius[0.3, 0.1, 0.3])");
    // It passes through every control point.
    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (2.0, 1.0), (3.0, 1.0)] {
        assert!(inside(&p, x, y, 0.0), "({x}, {y})");
    }
    // Thick at the ends, thin in the middle of its length.
    assert!(inside(&p, 0.0, 0.25, 0.0) && inside(&p, 3.0, 1.25, 0.0));
    assert!(!inside(&p, 1.5, 0.5 + 0.2, 0.0), "the middle is thin");
    assert!(
        !inside(&p, 1.0, 1.0, 0.0),
        "the corner of the bounding box is empty"
    );
}

#[test]
fn a_sweep_winds_around_its_line() {
    // A spring around the Y axis: one turn for each 0.25 of height, starting
    // above the line, which for an upright line is in front of it.
    let spring =
        "s = sweep(from: (0, 0, 0), dir: up, len: 1, radius: 0.04, turns: 4, amplitude: 0.2)";
    let p = program(spring);
    assert!(!inside(&p, 0.0, 0.5, 0.0), "the line itself is empty");
    for turn in 0..=4 {
        let y = 0.25 * turn as f32;
        assert!(inside(&p, 0.0, y, 0.2), "turn {turn} passes in front");
        if turn < 4 {
            assert!(
                inside(&p, 0.0, y + 0.125, -0.2),
                "and half a turn on, behind"
            );
            assert!(
                !inside(&p, 0.0, y + 0.125, 0.2),
                "with nothing between two turns"
            );
        }
    }
    // Right-handed about the way it goes; a negative number is the other hand.
    assert!(inside(&p, 0.2, 0.0625, 0.0) && !inside(&p, -0.2, 0.0625, 0.0));
    let other = program(&spring.replace("turns: 4", "turns: -4"));
    assert!(inside(&other, -0.2, 0.0625, 0.0) && !inside(&other, 0.2, 0.0625, 0.0));
    // The tube is as thick as asked all the way: the coil is not flattened.
    for i in 0..=64 {
        let angle = std::f32::consts::TAU * 4.0 * i as f32 / 64.0;
        let at = Vec3A::new(0.2 * angle.sin(), i as f32 / 64.0, 0.2 * angle.cos());
        assert!((p.eval(at) + 0.04).abs() < 2e-3, "{i}: {}", p.eval(at));
    }

    // A profile that starts at zero begins on the line, and the anchors are on
    // the tube, not on the line.
    let at = |anchor: &str| {
        let source = format!(
            "tail = sweep(from: (0, 0, 0), dir: back, len: 1, radius: 0.03, turns: 1.5, amplitude[0, 0.1])\nprobe = sphere(at: {anchor}, r: 0.01)\nm = blend(tail, probe, k: 0)"
        );
        let Some(barro_sdf::Node::Sphere { center, .. }) = model(&source).nodes[1].clone() else {
            panic!("probe is a sphere");
        };
        center
    };
    assert!(at("tail.start").length() < 1e-5);
    // One turn and a half from above is below, at the full amplitude.
    let end = at("tail.end");
    assert!(
        (end - barro_sdf::Vec3::new(0.0, -0.1, -1.0)).length() < 1e-3,
        "{end}"
    );
    let third = at("tail.axis(0.5)");
    assert!(
        third.z < -0.2 && third.z > -0.8 && third.truncate().length() > 0.02,
        "{third}"
    );

    // It also goes around a curve, at the same distance from it.
    let curved = program("c = sweep(spline[(0, 0, 0), (1, 0, 0), (2, 1, 0), (3, 1, 0)], radius: 0.03, turns: 6, amplitude: 0.15)");
    let line =
        program("c = sweep(spline[(0, 0, 0), (1, 0, 0), (2, 1, 0), (3, 1, 0)], radius: 0.01)");
    let m = model("c = sweep(spline[(0, 0, 0), (1, 0, 0), (2, 1, 0), (3, 1, 0)], radius: 0.03, turns: 6, amplitude: 0.15)");
    let Some(barro_sdf::Node::Sweep { points, .. }) = &m.nodes[0] else {
        panic!("a sweep");
    };
    assert!(
        points.len() > 129,
        "a coil takes more cones: {}",
        points.len()
    );
    for (point, radius) in points {
        let away = line.eval(Vec3A::from(*point)) + 0.01;
        assert!((away - 0.15).abs() < 4e-3, "{away}");
        assert_eq!(*radius, 0.03);
    }
    assert!(!inside(&curved, 1.5, 0.45, 0.0));

    // The examples of the guide build, and say nothing.
    let guide = barro_lang::SPEC.split("## Coils").nth(1).unwrap();
    let mut script = String::from("body = sphere(r: 0.5)\n");
    let lines: Vec<&str> = guide.split("```").nth(1).unwrap().lines().collect();
    for (i, line) in lines.iter().filter(|l| !l.trim().is_empty()).enumerate() {
        script += &format!("s{i} = {line}\n");
    }
    let m = model(&format!("{script}all = blend(body, s0, s1, s2, k: 0)"));
    assert!(m.warnings.is_empty(), "{:#?}", m.warnings);
}

#[test]
fn a_coil_takes_a_side_a_phase_and_a_flat_wave() {
    let tube = "s = sweep(from: (0, 0, 0), dir: up, len: 1, radius: 0.03, turns: 2, amplitude: 0.2";
    // Without a side an upright coil starts in front; `towards` picks another.
    let front = program(&format!("{tube})"));
    assert!(inside(&front, 0.0, 0.0, 0.2) && !inside(&front, 0.2, 0.0, 0.0));
    let right = program(&format!("{tube}, towards: right)"));
    assert!(inside(&right, 0.2, 0.0, 0.0) && !inside(&right, 0.0, 0.0, 0.2));
    // A side that leans along the line is taken across it.
    let leaning = program(&format!("{tube}, towards: (1, 1, 0))"));
    assert!(inside(&leaning, 0.2, 0.0, 0.0));
    // A phase of a quarter turn starts where the plain coil is a quarter on.
    let turned = program(&format!("{tube}, phase: 90)"));
    assert!(inside(&turned, 0.2, 0.0, 0.0) && inside(&front, 0.2, 0.125, 0.0));
    // Three phases on one line are three strands that never meet.
    for (phase, x, z) in [
        (0.0f32, 0.0, 0.2),
        (120.0, 0.1732, -0.1),
        (240.0, -0.1732, -0.1),
    ] {
        let strand = program(&format!("{tube}, phase: {phase})"));
        assert!(inside(&strand, x, 0.0, z), "{phase}");
        assert_eq!(inside(&front, x, 0.0, z), phase == 0.0, "{phase}");
    }

    // A flat wave stays in the plane of its side and the line: two whole
    // waves, from the line to the right first, and nothing in front or behind.
    let wave = program(&format!("{tube}, flat, towards: right)"));
    assert!(
        inside(&wave, 0.0, 0.0, 0.0)
            && inside(&wave, 0.0, 0.5, 0.0)
            && inside(&wave, 0.0, 1.0, 0.0)
    );
    assert!(inside(&wave, 0.2, 0.125, 0.0) && inside(&wave, -0.2, 0.375, 0.0));
    assert!(inside(&wave, 0.2, 0.625, 0.0) && inside(&wave, -0.2, 0.875, 0.0));
    let m = model(&format!("{tube}, flat, towards: right)"));
    let Some(barro_sdf::Node::Sweep { points, .. }) = &m.nodes[0] else {
        panic!("a sweep");
    };
    assert!(points
        .iter()
        .all(|(p, _)| p.z.abs() < 1e-5 && p.x.abs() < 0.2001));
    // With a phase of 90 it begins at a crest.
    let crest = program(&format!("{tube}, flat, towards: right, phase: 90)"));
    assert!(inside(&crest, 0.2, 0.0, 0.0) && !inside(&crest, 0.0, 0.0, 0.0));
    // Waves do not touch each other however many there are: no warning.
    let many = model("s = sweep(from: (0, 0, 0), dir: up, len: 1, radius: 0.08, turns: 10, amplitude: 0.2, flat)");
    assert!(many.warnings.is_empty(), "{:#?}", many.warnings);

    let message = |source: &str| {
        let e = errors(source);
        assert!(!e.is_empty(), "{source} should fail");
        format!(
            "{} | {}",
            e[0].message,
            e[0].help.clone().unwrap_or_default()
        )
    };
    assert!(message(&format!("{tube}, towards: up)")).contains("points along the line"));
    assert!(message(&format!("{tube}, towards: (0, 0, 0))")).contains("`towards` cannot be zero"));
    assert!(message(&format!("{tube}, phase: right)")).contains("expected a number"));
    let plain = "s = sweep(from: (0, 0, 0), dir: up, len: 1, radius: 0.03";
    for word in ["flat", "towards: right", "phase: 90"] {
        let said = message(&format!("{plain}, {word})"));
        assert!(
            said.contains("shapes a coiled `sweep`") && said.contains("turns: 2.5"),
            "{said}"
        );
    }
}

#[test]
fn a_lock_is_strands_side_by_side_on_one_line() {
    // Three strands on an upright line, towards the right: at -0.1, 0 and 0.1.
    let upright = "l = lock(from: (0, 0, 0), dir: up, len: 1, strands: 3, width: 0.2, radius: 0.02, towards: right";
    let p = program(&format!("{upright})"));
    for x in [-0.1, 0.0, 0.1] {
        assert!(inside(&p, x, 0.5, 0.0), "a strand at {x}");
    }
    assert!(!inside(&p, 0.05, 0.5, 0.0), "nothing between two strands");
    assert!(!inside(&p, 0.0, 0.5, 0.1), "and nothing in front");
    // It is one shape, with no tube from the end of a strand to the next.
    let m = model(&format!("{upright})"));
    let Some(barro_sdf::Node::Sweep {
        points, strands, ..
    }) = &m.nodes[0]
    else {
        panic!("a lock is one sweep of several strands");
    };
    assert_eq!((points.len(), strands.as_slice()), (6, &[2, 4][..]));
    assert!(!inside(&p, -0.05, 0.75, 0.0) && !inside(&p, 0.05, 0.25, 0.0));
    // Without a side the strands of an upright lock lie to the front.
    let front = program(&format!("{})", upright.replace(", towards: right", "")));
    assert!(inside(&front, 0.0, 0.5, 0.1) && !inside(&front, 0.1, 0.5, 0.0));

    // A width that ends at nothing gathers the strands into a tip.
    let tip = program(&format!(
        "{})",
        upright.replace("width: 0.2", "width[0.2, 0]")
    ));
    assert!(inside(&tip, 0.1, 0.0, 0.0) && inside(&tip, 0.05, 0.5, 0.0));
    assert!(inside(&tip, 0.0, 1.0, 0.0) && !inside(&tip, 0.05, 1.0, 0.0));
    // A twist of a quarter turn leaves the last strands front and back.
    let turned = program(&format!("{upright}, twist: 90)"));
    assert!(inside(&turned, 0.1, 0.0, 0.0) && !inside(&turned, 0.1, 1.0, 0.0));
    assert!(inside(&turned, 0.0, 1.0, 0.1) && inside(&turned, 0.0, 1.0, -0.1));
    // Left out, the radius is what makes neighbours touch: 0.6 of their
    // distance.
    let m = model("l = lock(from: (0, 0, 0), dir: up, len: 1, strands: 5, width: 0.2)");
    let Some(barro_sdf::Node::Sweep {
        points, strands, ..
    }) = &m.nodes[0]
    else {
        panic!("a sweep");
    };
    assert_eq!(strands.len(), 4);
    assert!(points.iter().all(|(_, r)| (*r - 0.03).abs() < 1e-6));

    // A flat wave is a ribbon in the plane of the wave that keeps its width:
    // every point of a strand is as far from the middle as it was asked.
    let wave = "l = lock(from: (0, 0, 0), dir: up, len: 2, strands: 3, width: 0.1, radius: 0.01, turns: 2, amplitude: 0.2, flat, towards: right)";
    let m = model(wave);
    let Some(barro_sdf::Node::Sweep {
        points, strands, ..
    }) = &m.nodes[0]
    else {
        panic!("a sweep");
    };
    assert!(points.iter().all(|(p, _)| p.z.abs() < 1e-5));
    let middle = program(
        &wave
            .replace("lock(", "sweep(")
            .replace("strands: 3, width: 0.1, radius: 0.01", "radius: 0.001"),
    );
    let (first, last) = (
        &points[..strands[0] as usize],
        &points[strands[1] as usize..],
    );
    for (point, _) in first.iter().chain(last) {
        let away = middle.eval(Vec3A::from(*point)) + 0.001;
        assert!((away - 0.05).abs() < 3e-3, "{away}");
    }
    // A coil is a ringlet: its strands lie along the line it goes around,
    // leaning as much as the coil climbs, so that the ribbon keeps its width.
    let ringlet = model("l = lock(from: (0, 0, 0), dir: up, len: 2, strands: 3, width: 0.1, radius: 0.01, turns: 2, amplitude: 0.3)");
    let Some(barro_sdf::Node::Sweep {
        points, strands, ..
    }) = &ringlet.nodes[0]
    else {
        panic!("a sweep");
    };
    let (first, last) = (points[0].0, points[strands[1] as usize].0);
    assert!((last - first).y.abs() > 0.08, "{first} {last}");
    for (point, _) in points {
        assert!(
            (point.truncate().with_y(point.z).length() - 0.3).abs() < 0.01,
            "{point}"
        );
    }

    // It is anchored along its middle, and what is deformed follows.
    let at = |anchor: &str| {
        let source =
            format!("{upright})\nprobe = sphere(at: {anchor}, r: 0.01)\nm = blend(l, probe, k: 0)");
        let Some(barro_sdf::Node::Sphere { center, .. }) = model(&source).nodes[1].clone() else {
            panic!("probe is a sphere");
        };
        center.to_array()
    };
    assert_eq!(at("l.start"), [0.0, 0.0, 0.0]);
    assert_eq!(at("l.end"), [0.0, 1.0, 0.0]);
    let right = at("l.right");
    assert!((right[0] - 0.12).abs() < 1e-6 && right[1] == 0.0 && right[2] == 0.0);

    // The examples of the guide build, and say nothing.
    let guide = barro_lang::SPEC.split("## Locks").nth(1).unwrap();
    let mut script = String::new();
    let lines: Vec<&str> = guide.split("```").nth(1).unwrap().lines().collect();
    for (i, line) in lines.iter().filter(|l| !l.trim().is_empty()).enumerate() {
        script += &format!("s{i} = {line}\n");
    }
    let m = model(&format!("{script}all = blend(s0, s1, s2, k: 0)"));
    assert!(m.warnings.is_empty(), "{:#?}", m.warnings);

    let message = |source: &str| {
        let e = errors(source);
        assert!(!e.is_empty(), "{source} should fail");
        format!(
            "{} | {}",
            e[0].message,
            e[0].help.clone().unwrap_or_default()
        )
    };
    let lock = |rest: &str| format!("l = lock(from: (0, 0, 0), dir: up, len: 1, {rest})");
    assert!(message(&lock("strands: 3")).contains("`lock` needs `width`"));
    assert!(message(&lock("width: 0.2, strands: 1")).contains("one strand is a `sweep`"));
    assert!(message(&lock("width: 0.2, strands: 30")).contains("from 2 to 24, got 30"));
    assert!(message(&lock("width: 0.2, strands: 2.5")).contains("whole number"));
    assert!(message(&lock("width[0.2, -0.1]")).contains("width[0.12, 0.03]"));
    assert!(message(&lock("width: 0.2, towards: up")).contains("along the line the lock starts on"));
    assert!(message(&lock("width: 0.2, phase: 90")).contains("no `turns` and `amplitude`"));
    assert!(message("l = lock(width: 0.2)").contains("`lock` needs either `spline[...]`"));
    // And a sweep has no strands.
    assert!(
        message("s = sweep(from: (0, 0, 0), dir: up, len: 1, radius: 0.1, strands: 3)")
            .contains("strands")
    );
}

#[test]
fn a_lock_on_a_shape_keeps_its_width_on_the_surface() {
    // Hair from a parting: the line leaves the top sideways and then falls,
    // so no one side is across it and along the surface all the way.
    let source = |towards: &str| {
        format!(
            "ball = sphere(at: (0, 0, 0), r: 1)\n\
             hair = lock(spline[(0, 1, 0), (0.75, 0.7, 0), (1.05, 0, 0), (1.1, -2, 0)], strands: 5, width: 0.3, radius: 0.03{towards}, on: ball)"
        )
    };
    let strands = |source: &str| {
        let m = model(source);
        let found = m.nodes.iter().flatten().find_map(|node| match node {
            barro_sdf::Node::Sweep {
                points, strands, ..
            } if !strands.is_empty() => {
                // `strands` holds where each strand after the first starts.
                let mut cuts = vec![0];
                cuts.extend(strands.iter().map(|s| *s as usize));
                cuts.push(points.len());
                Some(
                    cuts.windows(2)
                        .map(|w| points[w[0]..w[1]].to_vec())
                        .collect::<Vec<_>>(),
                )
            }
            _ => None,
        });
        found.expect("a lock")
    };
    for towards in ["", ", towards: up", ", towards: front", ", towards: back"] {
        let chains = strands(&source(towards));
        assert_eq!(chains.len(), 5);
        // Over the ball every strand is on it, half sunk, or where the line
        // itself is: none stands off by the width, as one on its edge would.
        let (mut least, mut most, mut seen) = (f32::MAX, 0.0f32, 0);
        for (p, _) in chains.iter().flatten().filter(|(p, _)| p.y > 0.2) {
            least = least.min(p.length());
            most = most.max(p.length());
            seen += 1;
        }
        assert!(seen > 40, "{towards}: {seen}");
        assert!(
            least > 1.015 - 5e-3 && most < 1.05,
            "{towards}: {least} to {most}"
        );
        // The ribbon is still as wide: its edges are apart across the line.
        let edge = |chain: &Vec<(barro_sdf::Vec3, f32)>| {
            let at = chain
                .iter()
                .min_by(|a, b| (a.0.y - 0.7).abs().total_cmp(&(b.0.y - 0.7).abs()));
            at.expect("a strand").0
        };
        let apart = (edge(&chains[0]) - edge(&chains[4])).length();
        assert!(apart > 0.24 && apart < 0.36, "{towards}: {apart}");
    }
    // Below the ball it hangs as it left it, flat against the side, whatever
    // `towards` says; a lock that never comes near the ball lies as told.
    let side = |source: &str| {
        let chains = strands(source);
        let end = |chain: &Vec<(barro_sdf::Vec3, f32)>| chain[chain.len() - 1].0;
        (end(&chains[4]) - end(&chains[0])).normalize()
    };
    for towards in ["", ", towards: right", ", towards: front"] {
        let side = side(&source(towards));
        assert!(side.z.abs() > 0.95, "{towards}: {side:?}");
    }
    let far = "ball = sphere(at: (0, 0, 0), r: 1)\nhair = lock(spline[(3, 1, 0), (3, -1, 0)], strands: 5, width: 0.3, radius: 0.03, towards: right, on: ball)";
    assert!(side(far).x.abs() > 0.95, "{:?}", side(far));
}

#[test]
fn a_line_lies_on_a_shape_it_is_told_to() {
    let ball = "ball = sphere(at: (0, 0, 0), r: 1)\n";
    let chain = |source: &str| {
        let m = model(source);
        let node = m.nodes.iter().flatten().find_map(|node| match node {
            barro_sdf::Node::Sweep { points, .. } => Some(points.clone()),
            barro_sdf::Node::Capsule { a, b, ra, rb, .. } => Some(vec![(*a, *ra), (*b, *rb)]),
            _ => None,
        });
        node.expect("a sweep")
    };
    // A line straight through the ball goes over it instead: no point of it
    // is nearer the middle than the ball and half the tube, and it bulges
    // one way only, without a kink.
    let through = "s = sweep(spline[(-2, 0.1, 0), (2, 0.1, 0)], radius: 0.1";
    assert_eq!(chain(&format!("{ball}{through})")).len(), 2);
    let over = chain(&format!("{ball}{through}, on: ball)"));
    assert!(
        over.len() > 12,
        "it takes cones to go round: {}",
        over.len()
    );
    let nearest = over
        .iter()
        .map(|(p, _)| p.length())
        .fold(f32::MAX, f32::min);
    // The corner where it meets the ball is cut by a cone, a hair inside.
    assert!(nearest > 1.05 - 5e-3, "{nearest}");
    assert!(over.iter().any(|(p, _)| p.length() < 1.05 + 2e-3));
    assert!(over
        .iter()
        .all(|(p, _)| p.y >= 0.1 - 1e-4 && p.z.abs() < 1e-3));
    assert_eq!((over[0].0.x, over[over.len() - 1].0.x), (-2.0, 2.0));
    // `lift` is how far the centre stays out.
    let lifted = chain(&format!("{ball}{through}, on: ball, lift: 0.3)"));
    let nearest = lifted
        .iter()
        .map(|(p, _)| p.length())
        .fold(f32::MAX, f32::min);
    assert!((nearest - 1.3).abs() < 5e-3, "{nearest}");
    let sunk = chain(&format!("{ball}{through}, on: ball, lift: 0)"));
    let nearest = sunk
        .iter()
        .map(|(p, _)| p.length())
        .fold(f32::MAX, f32::min);
    assert!((nearest - 1.0).abs() < 5e-3, "{nearest}");
    // A line that is already out is left as it was.
    let out = "s = sweep(spline[(-2, 1.5, 0), (0, 1.6, 0), (2, 1.5, 0)], radius: 0.1";
    assert_eq!(
        chain(&format!("{ball}{out})")),
        chain(&format!("{ball}{out}, on: ball)"))
    );

    // Every strand of a lock is kept out, so the lock wraps the shape, and
    // a coil that would go into it is pressed against it.
    for rest in [
        "strands: 6, width: 0.6, radius: 0.03, towards: front",
        "strands: 3, width: 0.2, radius: 0.03, turns: 3, amplitude: 0.3",
    ] {
        let lock =
            format!("{ball}l = lock(spline[(-1.5, 0.2, 0), (0, 0.9, 0), (1.5, 0.2, 0)], {rest}");
        let free = chain(&format!("{lock})"));
        assert!(
            free.iter().any(|(p, _)| p.length() < 0.95),
            "{rest} goes in"
        );
        let held = chain(&format!("{lock}, on: ball)"));
        assert!(
            held.iter().all(|(p, _)| p.length() > 1.015 - 5e-3),
            "{rest}"
        );
    }
    // It lies on what the shape is by then, a joined and sculpted one too.
    let joined = "a = sphere(at: (0, 0, 0), r: 1)\nb = sphere(at: (1.2, 0, 0), r: 0.8)\nbody = blend(a, b, k: 0.3)\n";
    let on = program(&format!(
        "{joined}s = sweep(spline[(-2, 0.3, 0), (3, 0.3, 0)], radius: 0.05, on: body)"
    ));
    let body = program(joined);
    let m = model(&format!(
        "{joined}s = sweep(spline[(-2, 0.3, 0), (3, 0.3, 0)], radius: 0.05, on: body)"
    ));
    let points = m.nodes.iter().flatten().find_map(|node| match node {
        barro_sdf::Node::Sweep { points, .. } => Some(points.clone()),
        _ => None,
    });
    for (p, _) in points.expect("a sweep") {
        assert!(body.eval(Vec3A::from(p)) > 0.025 - 6e-3, "{p}");
    }
    assert!(inside(&on, 0.0, 1.03, 0.0));

    let message = |source: &str| {
        let e = errors(source);
        assert!(!e.is_empty(), "{source} should fail");
        format!(
            "{} | {}",
            e[0].message,
            e[0].help.clone().unwrap_or_default()
        )
    };
    assert!(message(&format!("{through}, lift: 0.1)")).contains("this one has no `on`"));
    assert!(
        message(&format!("{ball}{through}, on: ball, lift: -0.1)")).contains("out of the shape")
    );
    assert!(message(&format!("{ball}{through}, on: 3)")).contains("expected a shape"));
    assert!(message(&format!("{through}, on: nothing)")).contains("nothing"));
}

#[test]
fn copies_turn_about_an_axis_and_vary_with_a_seed() {
    type Chain = Vec<(barro_sdf::Vec3, f32)>;
    let chains = |source: &str| -> Vec<Chain> {
        let m = model(source);
        let (points, strands) = m
            .nodes
            .iter()
            .flatten()
            .find_map(|node| match node {
                barro_sdf::Node::Sweep {
                    points, strands, ..
                } => Some((points.clone(), strands.clone())),
                _ => None,
            })
            .expect("a sweep");
        let mut cuts: Vec<usize> = strands.iter().map(|at| *at as usize).collect();
        cuts.insert(0, 0);
        cuts.push(points.len());
        cuts.windows(2)
            .map(|w| points[w[0]..w[1]].to_vec())
            .collect()
    };
    // The same tube: the same ends, and every point of one on the line of
    // the other with its radius there. A turned copy may take a cone more.
    let near = |a: &Chain, b: &Chain| {
        let on = |p: &(barro_sdf::Vec3, f32), chain: &Chain| {
            chain.windows(2).any(|w| {
                let along = w[1].0 - w[0].0;
                let t = ((p.0 - w[0].0).dot(along) / along.length_squared()).clamp(0.0, 1.0);
                (w[0].0 + along * t - p.0).length() < 2e-3
                    && (w[0].1 + (w[1].1 - w[0].1) * t - p.1).abs() < 2e-3
            })
        };
        let ends = |a: &(barro_sdf::Vec3, f32), b: &(barro_sdf::Vec3, f32)| {
            (a.0 - b.0).length() < 1e-4 && (a.1 - b.1).abs() < 1e-6
        };
        a.len().abs_diff(b.len()) <= 2
            && ends(&a[0], &b[0])
            && ends(&a[a.len() - 1], &b[b.len() - 1])
            && a.iter().all(|p| on(p, b))
            && b.iter().all(|p| on(p, a))
    };
    let about_y = |chain: &Chain, degrees: f32| -> Chain {
        let (sin, cos) = degrees.to_radians().sin_cos();
        chain
            .iter()
            .map(|(p, r)| {
                let turned =
                    barro_sdf::Vec3::new(p.x * cos + p.z * sin, p.y, p.z * cos - p.x * sin);
                (turned, *r)
            })
            .collect()
    };
    let arm = "s = sweep(spline[(0.2, 0, 0), (1, 0.4, 0), (2, 0, 0.3)], radius[0.2, 0.05]";
    let plain = chains(&format!("{arm})")).remove(0);

    // All the way round: the first is the line as written and each of the
    // others is the one before, turned by a fourth of a turn.
    let ring = chains(&format!("{arm}, copies: 4, around: (0, 0, 0))"));
    assert_eq!(ring.len(), 4);
    for (i, chain) in ring.iter().enumerate() {
        assert!(near(chain, &about_y(&plain, 90.0 * i as f32)), "copy {i}");
    }
    // The axis goes through the point given.
    let moved = chains(&format!("{arm}, copies: 2, around: (1, 5, 0))"));
    let end = moved[1][moved[1].len() - 1].0;
    assert!(
        (end - barro_sdf::Vec3::new(0.0, 0.0, -0.3)).length() < 1e-4,
        "{end}"
    );
    // A fan has the line as written in its middle.
    let fan = chains(&format!("{arm}, copies: 3, around: (0, 0, 0), spread: 90)"));
    assert!(near(&fan[1], &plain));
    assert!(near(&fan[0], &about_y(&plain, -45.0)));
    assert!(near(&fan[2], &about_y(&plain, 45.0)));
    // Another axis: about front, a point on the right goes up.
    let wheel = chains(&format!(
        "{arm}, copies: 4, around: (0, 0, 0), axis: front)"
    ));
    let tip = wheel[1][wheel[1].len() - 1].0;
    assert!(
        (tip - barro_sdf::Vec3::new(0.0, 2.0, 0.3)).length() < 1e-4,
        "{tip}"
    );

    // A coil turns with its copy: the side it starts on is carried round.
    let curl = "s = sweep(spline[(0.2, 0, 0), (1, 0.4, 0), (2, 0, 0.3)], radius: 0.05, turns: 2, amplitude: 0.1";
    let one = chains(&format!("{curl})")).remove(0);
    for towards in ["", ", towards: front"] {
        let one = if towards.is_empty() {
            one.clone()
        } else {
            chains(&format!("{curl}{towards})")).remove(0)
        };
        let two = chains(&format!("{curl}{towards}, copies: 2, around: (0, 0, 0))"));
        assert!(near(&two[0], &one), "{towards}");
        assert!(near(&two[1], &about_y(&one, 180.0)), "{towards}");
    }

    // The copies of a lock are all its strands, in one part, and it is
    // anchored on the line as written.
    let lock =
        "l = lock(spline[(0.2, 0, 0), (1, 0.4, 0), (2, 0, 0.3)], strands: 4, width[0.2, 0.05]";
    let single = chains(&format!("{lock})"));
    let three = chains(&format!("{lock}, copies: 3, around: (0, 0, 0))"));
    assert_eq!(three.len(), 12);
    for (i, strand) in single.iter().enumerate() {
        assert!(near(&three[i], strand));
        assert!(near(&three[4 + i], &about_y(strand, 120.0)));
    }
    let probe = |rest: &str| {
        let source =
            format!("{lock}{rest})\nprobe = sphere(at: l.end, r: 0.01)\nm = blend(l, probe, k: 0)");
        let Some(barro_sdf::Node::Sphere { center, .. }) = model(&source).nodes[1].clone() else {
            panic!("probe is a sphere");
        };
        center
    };
    assert!(
        (probe("") - probe(", copies: 5, around: (0, 0, 0), spread: 80, vary: 1")).length() < 1e-5
    );

    // `vary` makes each copy its own: where it is in the fan, how long and
    // how thick it is. The same seed draws the same copies, another seed
    // others, and none strays far.
    let varied = |seed: u32| {
        chains(&format!(
            "{arm}, copies: 12, around: (0, 0, 0), vary: 0.6, seed: {seed})"
        ))
    };
    let (a, again, other) = (varied(1), varied(1), varied(2));
    assert_eq!(a, again);
    assert_ne!(a, other);
    let reach = |chain: &Chain| chain[chain.len() - 1].0.length();
    let (mut shortest, mut longest) = (f32::MAX, 0.0f32);
    for (i, chain) in a.iter().enumerate() {
        assert!(!near(chain, &about_y(&plain, 30.0 * i as f32)), "copy {i}");
        shortest = shortest.min(reach(chain));
        longest = longest.max(reach(chain));
        assert!((0.15..=0.25).contains(&chain[0].1), "{}", chain[0].1);
        // The start does not move from its place on the ring by much.
        assert!((chain[0].0.length() - 0.2).abs() < 1e-4);
    }
    assert!(longest < 2.4 && shortest > 1.2, "{shortest} {longest}");
    assert!(longest - shortest > 0.15, "{shortest} {longest}");

    // Varied copies still lie on the shape they are told to.
    let ball = "ball = sphere(at: (0, 0, 0), r: 1)\n";
    let hair = chains(&format!(
        "{ball}l = lock(spline[(0, 1.02, 0), (0.6, 0.7, 0), (1.05, -0.2, 0)], strands: 3, width[0.2, 0.05], radius: 0.03, turns: 2, amplitude: 0.1, flat, towards: front, on: ball, copies: 8, around: (0, 0, 0), vary: 1, seed: 7)"
    ));
    assert_eq!(hair.len(), 24);
    let nearest = hair
        .iter()
        .flatten()
        .map(|(p, _)| p.length())
        .fold(f32::MAX, f32::min);
    assert!(nearest > 1.0 + 0.5 * 0.03 * 0.75 - 6e-3, "{nearest}");

    let message = |source: &str| {
        let e = errors(source);
        assert!(!e.is_empty(), "{source} should fail");
        format!("{} {}", e[0].message, e[0].help.clone().unwrap_or_default())
    };
    assert!(message(&format!("{arm}, copies: 4)")).contains("needs `around`"));
    assert!(message(&format!("{arm}, spread: 90)")).contains("has no `copies`"));
    assert!(message(&format!("{arm}, seed: 2)")).contains("`seed` places the copies"));
    for count in ["1", "2.5", "65"] {
        assert!(
            message(&format!("{arm}, copies: {count}, around: (0, 0, 0))"))
                .contains("from 2 to 64")
        );
    }
    let fanned = format!("{arm}, copies: 4, around: (0, 0, 0)");
    assert!(message(&format!("{fanned}, spread: 0)")).contains("not zero"));
    assert!(message(&format!("{fanned}, spread: 400)")).contains("up to 360"));
    assert!(message(&format!("{fanned}, vary: 1.5)")).contains("from 0 to 1"));
    assert!(message(&format!("{fanned}, seed: -1)")).contains("whole number"));
    assert!(message(&format!("{fanned}, axis: (0, 0, 0))")).contains("cannot be zero"));
    let thick = "l = lock(from: (0.2, 0, 0), dir: right, len: 1, width: 0.5, strands: 24";
    assert!(
        message(&format!("{thick}, copies: 20, around: (0, 0, 0))")).contains("at most 16 copies")
    );
}

#[test]
fn copies_start_along_a_line_and_on_its_two_sides() {
    use barro_sdf::Vec3;
    type Chain = Vec<(Vec3, f32)>;
    let chains = |source: &str| -> Vec<Chain> {
        let m = model(source);
        let (points, strands) = m
            .nodes
            .iter()
            .flatten()
            .find_map(|node| match node {
                barro_sdf::Node::Sweep {
                    points, strands, ..
                } => Some((points.clone(), strands.clone())),
                _ => None,
            })
            .expect("a sweep");
        let mut cuts: Vec<usize> = strands.iter().map(|at| *at as usize).collect();
        cuts.insert(0, 0);
        cuts.push(points.len());
        cuts.windows(2)
            .map(|w| points[w[0]..w[1]].to_vec())
            .collect()
    };
    let ends = |chain: &Chain| (chain[0].0, chain[chain.len() - 1].0);
    let close = |a: Vec3, b: Vec3| (a - b).length() < 2e-3;
    let arm = "s = sweep(spline[(0.2, 0, 0), (1, 0.4, 0), (2, -0.3, 0.3)], radius[0.2, 0.05]";
    let (start, end) = ends(&chains(&format!("{arm})"))[0]);
    let reach = end - start;

    // In a row: each copy is the line as written, moved to its place on the
    // line of `along`, the first at one end and the last at the other.
    let row = chains(&format!(
        "{arm}, copies: 3, along[(0.2, 0, 0), (0.2, 0, 2)])"
    ));
    assert_eq!(row.len(), 3);
    for (i, chain) in row.iter().enumerate() {
        let (from, to) = ends(chain);
        assert!(close(from, Vec3::new(0.2, 0.0, i as f32)), "{i}: {from}");
        assert!(close(to - from, reach), "{i}: {}", to - from);
    }
    // The line as written need not start on it: it is moved there.
    let moved = chains(&format!("{arm}, copies: 2, along[(5, 1, 0), (5, 1, 2)])"));
    assert!(close(ends(&moved[1]).0, Vec3::new(5.0, 1.0, 2.0)));
    assert!(close(ends(&moved[1]).1 - ends(&moved[1]).0, reach));

    // On its two sides: every other copy is the mirror image across the
    // plane through the line and `axis`, which is `up`.
    let parting = chains(&format!(
        "{arm}, copies: 4, along[(0.2, 0, 0), (0.2, 0, 3)], both_sides)"
    ));
    for (i, chain) in parting.iter().enumerate() {
        let (from, to) = ends(chain);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        assert!(close(from, Vec3::new(0.2, 0.0, i as f32)), "{i}: {from}");
        assert!(
            close(to - from, Vec3::new(side * reach.x, reach.y, reach.z)),
            "{i}: {}",
            to - from
        );
    }
    // With another `axis` the sides are others: across a wall, up and down.
    let wall = chains(&format!(
        "{arm}, copies: 2, along[(0.2, 0, 0), (0.2, 0, 3)], axis: right, both_sides)"
    ));
    let (from, to) = ends(&wall[1]);
    assert!(close(to - from, Vec3::new(reach.x, -reach.y, reach.z)));

    // A line that bends takes the copies round with it, about `axis`: a
    // fringe written in the middle of a hairline points out all along it.
    // (The curve through these points is not a circle: its ends lean.)
    let fringe = chains(
        "s = sweep(spline[(0, 0, 1), (0, -0.2, 1.5)], radius: 0.05, copies: 5, along[(1, 0, 0), (0.7, 0, 0.7), (0, 0, 1), (-0.7, 0, 0.7), (-1, 0, 0)])",
    );
    for (i, chain) in fringe.iter().enumerate() {
        let (from, to) = ends(chain);
        let out = Vec3::new(from.x, 0.0, from.z).normalize();
        let way = to - from;
        assert!((way.y + 0.2).abs() < 1e-3, "{i}: {way}");
        assert!(
            Vec3::new(way.x, 0.0, way.z).normalize().dot(out) > 0.9,
            "{i}: {way} at {from}"
        );
    }
    // The one in the middle is the line as written, to a stretch of the curve.
    assert!((ends(&fringe[2]).1 - Vec3::new(0.0, -0.2, 1.5)).length() < 0.04);

    // `vary` and `seed` mean what they do about a point.
    let varied = |seed: u32| {
        chains(&format!(
            "{arm}, copies: 12, along[(0.2, 0, 0), (0.2, 0, 3)], vary: 0.6, seed: {seed})"
        ))
    };
    let (a, again, other) = (varied(1), varied(1), varied(2));
    assert_eq!(a, again);
    assert_ne!(a, other);
    assert!(a.iter().any(|chain| {
        let (from, to) = ends(chain);
        (to - from).length() < 0.9 * reach.length()
    }));
    // A copy stays on the line, whatever its chance.
    assert!(a
        .iter()
        .all(|chain| (-1e-3..=3.001).contains(&ends(chain).0.z)));

    // Each copy of a lock lies on the shape, on both sides.
    let ball = "ball = sphere(at: (0, 0, 0), r: 1)\n";
    let laid = chains(&format!(
        "{ball}l = lock(spline[(0, 1.02, 0), (0.6, 0.7, 0), (1.05, -0.2, 0)], strands: 3, width[0.2, 0.05], radius: 0.03, on: ball, copies: 8, along[(0, 1, 0.5), (0, 1.02, 0), (0, 1, -0.5)], both_sides, vary: 0.5)"
    ));
    assert_eq!(laid.len(), 24);
    assert!(laid.iter().flatten().all(|(p, _)| p.length() > 1.0));
    let sides = |x: fn(f32) -> bool| laid.iter().filter(|c| x(ends(c).1.x)).count();
    assert_eq!((sides(|x| x > 0.5), sides(|x| x < -0.5)), (12, 12));

    let message = |source: &str| {
        let e = errors(source);
        assert!(!e.is_empty(), "{source} should fail");
        format!("{} {}", e[0].message, e[0].help.clone().unwrap_or_default())
    };
    let line = "along[(0.2, 0, 0), (0.2, 0, 3)]";
    assert!(message(&format!("{arm}, {line})")).contains("`along` places the copies"));
    assert!(message(&format!("{arm}, both_sides)")).contains("has no `copies`"));
    assert!(
        message(&format!("{arm}, copies: 4, around: (0, 0, 0), both_sides)"))
            .contains("give the line with `along`")
    );
    assert!(
        message(&format!("{arm}, copies: 4, {line}, around: (0, 0, 0))"))
            .contains("keep one of the two")
    );
    assert!(message(&format!("{arm}, copies: 4, {line}, spread: 90)")).contains("`spread` turns"));
    assert!(message(&format!("{arm}, copies: 4, along: (0, 0, 0))")).contains("a list of points"));
    assert!(
        message(&format!("{arm}, copies: 4, along[(0, 0, 0)])")).contains("at least two points")
    );
    assert!(
        message(&format!("{arm}, copies: 4, along[(0, 0, 0), (0, 0, 0)])"))
            .contains("are the same")
    );
    // A line that goes up needs another direction to keep.
    let up = "along[(0.2, 0, 0), (0.2, 2, 0)]";
    assert!(message(&format!("{arm}, copies: 4, {up})")).contains("runs along `axis`"));
    assert_eq!(
        chains(&format!("{arm}, copies: 4, {up}, axis: back)")).len(),
        4
    );
    // The strands of all the copies are still counted.
    let thick = "l = lock(from: (0.2, 0, 0), dir: right, len: 1, width: 0.5, strands: 24";
    assert!(message(&format!("{thick}, copies: 20, {line})")).contains("at most 16 copies"));
}

#[test]
fn a_sweep_with_a_width_is_a_flat_band() {
    let field = |source: &str| program(source);
    // Straight down, 0.4 wide towards the right and 0.1 thick: in it across
    // its width, out of it beyond its thickness, and round at its edges.
    let band = field(
        "b = sweep(from: (0, 1, 0), dir: down, len: 2, radius: 0.05, width: 0.4, towards: right)",
    );
    assert!(inside(&band, 0.19, 0.0, 0.0) && inside(&band, -0.19, 0.0, 0.0));
    for x in [-0.15, -0.1, -0.03, 0.0, 0.07, 0.15] {
        assert!(inside(&band, x, 0.0, 0.0), "{x}");
        assert!(inside(&band, x, 0.0, 0.04), "{x}");
        assert!(!inside(&band, x, 0.0, 0.06), "{x}");
        // The face is smooth: no groove deeper than a hair between tubes.
        let face = band.eval(Vec3A::new(x, 0.0, 0.05));
        assert!(face.abs() < 0.0015, "{x}: {face}");
    }
    assert!(!inside(&band, 0.21, 0.0, 0.0) && !inside(&band, -0.21, 0.0, 0.0));
    assert!(band.eval(Vec3A::new(0.2, 0.0, 0.0)).abs() < 1e-4);
    // A tube of the same radius is a fourth as wide.
    let tube = field("b = sweep(from: (0, 1, 0), dir: down, len: 2, radius: 0.05)");
    assert!(!inside(&tube, 0.1, 0.0, 0.0));

    // `twist` turns it over: half way down a quarter turn, its width to the
    // front.
    let turned = field("b = sweep(from: (0, 1, 0), dir: down, len: 2, radius: 0.05, width: 0.4, towards: right, twist: 180)");
    assert!(inside(&turned, 0.0, 0.0, 0.15) && !inside(&turned, 0.15, 0.0, 0.0));
    assert!(inside(&turned, 0.15, 0.95, 0.0));

    // The width is a profile, and a band no wider than thick is the tube.
    let tip = field("b = sweep(from: (0, 1, 0), dir: down, len: 2, radius: 0.05, width[0.4, 0.1], towards: right)");
    assert!(inside(&tip, 0.15, 0.9, 0.0) && !inside(&tip, 0.1, -0.9, 0.0));
    assert!(inside(&tip, 0.03, -0.9, 0.0));

    // It waves, lies on a shape and is copied as any sweep.
    let m = model("ball = sphere(at: (0, 0, 0), r: 1)\nb = sweep(spline[(0, 1.02, 0), (0.6, 0.7, 0), (1.05, -0.2, 0)], radius: 0.03, width[0.2, 0.08], turns: 2, amplitude: 0.1, flat, towards: front, on: ball, copies: 6, around: (0, 0, 0), vary: 0.5)\nm = blend(ball, b, k: 0)");
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);

    let message = |source: &str| {
        let e = errors(source);
        assert!(!e.is_empty(), "{source} should fail");
        format!("{} {}", e[0].message, e[0].help.clone().unwrap_or_default())
    };
    let down = "b = sweep(from: (0, 1, 0), dir: down, len: 2, radius: 0.01";
    // However wide for its thickness, it is one shell of triangles: two
    // for a straight band, more where it turns.
    let wide = model(&format!("{down}, width: 3, towards: right)"));
    let Some(barro_sdf::Node::Shell { triangles, .. }) = &wide.nodes[0] else {
        panic!("a band is a shell");
    };
    assert!(triangles.len() <= 24, "{}", triangles.len());
    let Some(barro_sdf::Node::Shell { triangles, .. }) =
        &model(&format!("{down}, width: 0.2, towards: right, twist: 360)")).nodes[0]
    else {
        panic!("a band is a shell");
    };
    assert!(triangles.len() > 60, "{}", triangles.len());
    assert!(message(&format!("{down}, twist: 90)")).contains("has no `width`"));
    assert!(message(&format!("{down}, width: 0.1, strands: 3)")).contains("strands"));
    assert!(message(&format!("{down}, width: -1)")).contains("`width`"));
    assert!(message(&format!(
        "ball = sphere(at: (0, 0, 0), r: 0.5)\n{down}, width: 0.2, turns: 9, amplitude: 0.3, on: ball, copies: 64, around: (1, 0, 0))"
    ))
    .contains("copies of this band"));
}

#[test]
fn a_coil_says_how_to_fix() {
    let message = |source: &str| {
        let e = errors(source);
        assert!(!e.is_empty(), "{source} should fail");
        format!(
            "{} | {}",
            e[0].message,
            e[0].help.clone().unwrap_or_default()
        )
    };
    let coil =
        |rest: &str| format!("a = sweep(from: (0, 0, 0), dir: up, len: 1, radius: 0.04, {rest})");
    assert!(message(&coil("turns: 3")).contains("needs both `turns` and `amplitude`"));
    assert!(message(&coil("amplitude: 0.1")).contains("amplitude: 0.1)"));
    assert!(
        message(&coil("turns: 0, amplitude: 0.1")).contains("from -10 to 10 and not zero, got 0")
    );
    let many = message(&coil("turns: 14, amplitude: 0.1"));
    assert!(many.contains("got 14") && many.contains("do not fit in one sweep"));
    // It does not send anyone to chain two coils: the second would start
    // beside the end of the first, with its turn begun again.
    assert!(!many.contains(".end"), "{many}");
    assert!(message(&coil("turns: 2, amplitude: 0")).contains("at least one above"));
    assert!(message(&coil("turns: 2, amplitude[0.1, -0.1]")).contains("amplitude[0, 0.1, 0.04]"));
    assert!(message(&coil("turns: 2, amplitude: up")).contains("expected a number"));
    // Turns closer than the tube is thick: it builds, and says what it made.
    let m = model(&coil("turns: 10, amplitude: 0.2").replace("0.04", "0.08"));
    assert_eq!(m.warnings.len(), 1);
    let warning = format!(
        "{} | {}",
        m.warnings[0].message,
        m.warnings[0].help.clone().unwrap()
    );
    assert!(
        warning.contains("the turns are 0.100 apart and the tube is 0.160 thick")
            && warning.contains("fewer than 6.2 turns or a radius under 0.050"),
        "{warning}"
    );
    assert!(model(&coil("turns: 5, amplitude: 0.2")).warnings.is_empty());
    // A sweep without them is what it was: one capsule for a straight one.
    let m = model("a = sweep(from: (0, 0, 0), dir: up, len: 1, radius[0.2, 0.1])");
    let Some(barro_sdf::Node::Sweep { points, .. }) = &m.nodes[0] else {
        panic!("a sweep");
    };
    assert_eq!(points.len(), 2);
}

#[test]
fn definitions_can_hold_numbers_and_points() {
    let m = model("h = 1.5\ntip = (0, h, 0) + up * 0.5\nball = sphere(at: tip, r: h / 3)");
    assert_eq!(
        m.roots,
        ["ball"],
        "numbers and points are not parts of the model"
    );
    let p = Program::compile(&m.root.unwrap());
    assert!(inside(&p, 0.0, 2.0, 0.0) && inside(&p, 0.0, 2.45, 0.0) && !inside(&p, 0.0, 2.55, 0.0));
}

#[test]
fn new_errors_say_how_to_fix() {
    let message = |source: &str| {
        let e = errors(source);
        assert!(!e.is_empty(), "{source} should fail");
        format!(
            "{} | {}",
            e[0].message,
            e[0].help.clone().unwrap_or_default()
        )
    };
    assert!(
        message("a = sphere(r: 1)\nb = sphere(at: a.topp, r: 1)").contains("did you mean `top`?")
    );
    assert!(
        message("a = sphere(r: 1)\nb = sphere(at: a.local(1), r: 1)")
            .contains("`local` takes 3 numbers, got 1")
    );
    assert!(message("a = sphere(r: 1)\nb = a + a").contains("joined with `blend(a, b)`"));
    assert!(message("up = sphere(r: 1)").contains("is a direction"));
    assert!(message("a = sweep(radius[0.1])")
        .contains("needs either `spline[...]` or `from`, `dir` and `len`"));
    assert!(message("a = sweep(spline[(0,0,0)], radius[0.1])").contains("at least two points"));
    assert!(message("a = sweep(spline[(0,0,0),(0,0,0)], radius[0.1])").contains("are the same"));
    assert!(
        message("a = sweep(spline[(0,0,0),(0,1,0)], radius[0.1, 0])").contains("greater than zero")
    );
    assert!(message("a = sphere(r: 1)\nb = flat_base(a, y: 5)")
        .contains("goes from y = -1.000 to y = 1.000"));
    assert!(message("a = sphere(r: 1)\nb = carve(a)").contains("what to remove"));
    assert!(message("a = sphere(at: 3, r: 1)").contains("expected a point here, found a number"));
    assert!(message("a = sphere(at: (1, 2), r: 1)").contains("three numbers"));
    assert!(message("a = 1 / 0").contains("division by zero"));
}

#[test]
fn remove_is_a_statement() {
    let parsed = parse("a = sphere(r: 1)\nremove(a, b)\nremove = sphere(r: 2)");
    assert!(parsed.errors.is_empty(), "{:#?}", parsed.errors);
    assert_eq!(parsed.statements.len(), 3);
    let barro_lang::Statement::Remove(removal) = &parsed.statements[1] else {
        panic!("second statement is a removal");
    };
    let names: Vec<&str> = removal.names.iter().map(|n| n.node.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    assert!(!parsed.definitions()[1].uses("sphere") && parsed.definitions().len() == 2);
}

#[test]
fn spec_examples_are_valid() {
    // Every fenced block of the spec that defines parts must build.
    let example = barro_lang::SPEC.split("## Example").nth(1).unwrap();
    let script = example.split("```").nth(1).unwrap();
    let m = model(script);
    assert_eq!(m.roots, ["figure"]);
    // And the one-line shapes of the first section, with a torso to anchor to.
    let shapes = barro_lang::SPEC
        .split("## Shapes")
        .nth(1)
        .unwrap()
        .split("```")
        .nth(1)
        .unwrap();
    let mut script = String::from("torso = sphere(r: 1)\n");
    for (i, line) in shapes.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        script += &format!("s{i} = {line}\n");
    }
    assert_eq!(model(&script).nodes.len(), 7);
    // And the one-line deformations, each over a part of the kind it names.
    let block = |section: &str, nth: usize| {
        let text = barro_lang::SPEC.split(section).nth(1).unwrap();
        text.split("```").nth(nth).unwrap()
    };
    let sculpting = [
        block("## Deformations", 1),
        block("## Brushes", 1),
        block("## Relief", 1),
    ]
    .concat();
    let mut script = String::from(
        "tail = sweep(from: (0, 0, 0), dir: back, len: 1.5, radius[0.2, 0.08])
body = ellipsoid(at: (0, 1, 0), size[0.6, 1, 0.3])
leg = capsule(from: (0.5, 1, 0), to: (0.5, 0, 0), radius[0.2, 0.2])
head = ellipsoid(at: (0, 2, 0), size[0.5, 0.6, 0.5])
foot = ellipsoid(at: (0.5, 0, 0.1), size[0.25, 0.15, 0.4])
rock = sphere(at: (3, 0, 0), r: 1)
shell = ellipsoid(at: (-4, 0.6, 0), size[0.9, 0.6, 0.8])
",
    );
    let lines: Vec<&str> = sculpting.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 14);
    for (i, line) in lines.iter().enumerate() {
        script += &format!("s{i} = {line}\n");
    }
    let m = model(&script);
    assert!(m.warnings.len() == 1, "{:#?}", m.warnings);
    // Every deformation the spec shows changes the shape it is given.
    for (i, line) in lines.iter().enumerate() {
        let base = line.split(['(', ',']).nth(1).unwrap().trim();
        let node = |name: &str| {
            let at = m.parts.iter().position(|p| p == name).unwrap();
            Program::compile(m.nodes[at].as_ref().unwrap())
        };
        let (before, after) = (node(base), node(&format!("s{i}")));
        let b = before.bounds().expanded(0.1);
        let changed = (0..4000).any(|j| {
            let t = Vec3A::new(
                (j % 16) as f32 / 15.0,
                (j / 16 % 16) as f32 / 15.0,
                (j / 256) as f32 / 15.0,
            );
            let p = Vec3A::from(b.min) + Vec3A::from(b.size()) * t;
            (before.eval(p) - after.eval(p)).abs() > 1e-4
        });
        assert!(changed, "`{line}` left the shape as it was");
    }
    // And the face made of brushes, one over the other.
    let m = model(block("## Brushes", 3));
    assert_eq!(m.roots, ["face"]);
    assert!(m.warnings.is_empty(), "{:#?}", m.warnings);
    // And the two scenes that show the operations an agent reaches for last.
    for (section, nth, root) in [
        ("## Deformations", 3, "figure"),
        ("## Brushes", 5, "plated"),
    ] {
        let m = model(block(section, nth));
        assert_eq!(m.roots, [root]);
        assert!(m.warnings.is_empty(), "{:#?}", m.warnings);
    }
}

#[test]
fn the_recipes_of_the_skill_build_without_a_warning() {
    let skill = include_str!("../../../skills/barro/SKILL.md");
    // Every code block of the skill is a scene: cartoon recipes, then realistic
    // ones. A block marked `text` is not one: the request for an image model.
    let scripts: Vec<&str> = skill
        .split("```")
        .skip(1)
        .step_by(2)
        .filter(|block| !block.starts_with("text"))
        .collect();
    assert_eq!(scripts.len(), 11);
    for script in scripts {
        let m = model(script);
        assert_eq!(m.roots.len(), 1, "{script}");
        assert!(m.warnings.is_empty(), "{:#?}", m.warnings);
    }
}

#[test]
fn a_stroke_may_start_in_an_earlier_groove() {
    // The bottom of a groove has no normal to follow; the stroke still lands.
    let m = model(
        "head = ellipsoid(at: (0, 2, 0), size[0.22, 0.17, 0.2])
lip = crease(head, from: head.local(0, 0.3, 1), to: head.local(0, -0.35, 1), r: 0.05, by: 0.018)
mouth = crease(lip, from: head.local(0, -0.35, 1), to: head.local(0.75, -0.2, 0.6), r: 0.05, by: 0.018)
cross = crease(mouth, from: head.local(-0.4, 0, 1), to: head.local(0.4, 0, 1), r: 0.05, by: 0.018)",
    );
    assert!(m.warnings.is_empty(), "{:#?}", m.warnings);
}

#[test]
fn mirroring_a_groove_warns_only_when_the_copy_fills_it() {
    let paw = |x: f32| {
        model(&format!(
            "paw = sphere(at: ({x}, 0, 0), r: 0.5)
toe = crease(paw, from: paw.local(0, 0.6, 0.8), to: paw.local(0, -0.6, 0.8), r: 0.1, by: 0.03)
both = mirror_x(toe)"
        ))
        .warnings
        .len()
    };
    assert_eq!((paw(1.0), paw(0.1)), (0, 1));
}

#[test]
fn a_bent_limb_keeps_its_anchors() {
    let p = program(
        "tail = sweep(from: (0, 0, 0), dir: up, len: 2, radius[0.2])
curled = bend(tail, angle: 90, towards: front)
tip = sphere(at: curled.end, r: 0.3)
all = blend(curled, tip, k: 0)",
    );
    // A quarter of a circle as long as the tail was: the tip is here.
    let r = 2.0 / std::f32::consts::FRAC_PI_2;
    assert!((p.eval(Vec3A::new(0.0, r, r)) + 0.3).abs() < 1e-3);
    assert!(inside(&p, 0.0, 0.0, 0.0));
    assert!(!inside(&p, 0.0, 2.0, 0.0));
    // A negative angle bends the other way.
    let back = program(
        "tail = sweep(from: (0, 0, 0), dir: up, len: 2, radius[0.2])
curled = bend(tail, angle: -90, towards: front)",
    );
    assert!(inside(&back, 0.0, r, -r));
}

#[test]
fn twist_and_taper_follow_the_height_of_a_shape_without_a_centre_line() {
    let p = program(
        "block = ellipsoid(at: (0, 1, 0), size[0.6, 1, 0.2])
turned = twist(block, angle: 90)",
    );
    // The top has turned a quarter: wide along Z now, thin along X.
    assert!(inside(&p, 0.0, 1.6, 0.35) && !inside(&p, 0.35, 1.6, 0.0));
    assert!(inside(&p, 0.35, 0.4, 0.0) && !inside(&p, 0.0, 0.4, 0.35));

    let p = program(
        "post = capsule(from: (0, 0, 0), to: (0, 2, 0), radius[0.4, 0.4])
thin = taper(post, to: 0.5)",
    );
    assert!(inside(&p, 0.35, 0.0, 0.0) && !inside(&p, 0.3, 2.0, 0.0));
    assert!(inside(&p, 0.15, 2.0, 0.0));
}

#[test]
fn a_stroke_follows_the_surface() {
    // The ends are on the box of the head, well in front of its surface, and
    // a straight line between them would dive under it.
    let source = "head = sphere(at: (0, 0, 0), r: 1)
mouth = crease(head, from: head.local(-0.6, -0.3, 1), to: head.local(0.6, -0.3, 1), r: 0.1, by: 0.04)";
    let (head, creased) = (program("head = sphere(r: 1)"), program(source));
    // The point of the head right behind a point of the stroke.
    let depth = |x: f32| {
        let on = Vec3A::new(x, -0.3, 1.0).normalize();
        assert!(head.eval(on).abs() < 1e-5);
        creased.eval(on)
    };
    for i in 0..=8 {
        let x = -0.4 + i as f32 * 0.1;
        assert!(
            depth(x) > 0.03,
            "the groove is only {} deep at x = {x}",
            depth(x)
        );
    }
    // It fades towards its two ends instead of stopping short.
    let fading: Vec<f32> = (0..=6).map(|i| depth(0.42 + i as f32 * 0.03)).collect();
    assert!(fading.windows(2).all(|w| w[1] <= w[0] + 1e-3), "{fading:?}");
    assert!(
        fading[0] > 0.03 && fading[6] < fading[0] / 10.0,
        "{fading:?}"
    );
    assert!((depth(-0.5) - depth(0.5)).abs() < 1e-3);
    // Away from the stroke the head is untouched.
    assert_eq!(creased.eval(Vec3A::new(0.0, 1.0, 0.0)), 0.0);
}

#[test]
fn deformations_say_how_to_fix() {
    let message = |source: &str| {
        let e = errors(source);
        assert!(!e.is_empty(), "{source} should fail");
        format!(
            "{} | {}",
            e[0].message,
            e[0].help.clone().unwrap_or_default()
        )
    };
    let head = "head = sphere(r: 1)\n";
    let tail = "tail = sweep(from: (0, 0, 0), dir: up, len: 1, radius[0.3])\n";
    let with = |base: &str, line: &str| message(&format!("{base}x = {line}"));
    assert!(with(tail, "bend(tail)").contains("needs `angle` (in degrees)"));
    assert!(with(tail, "bend(tail, angle: 170)").contains("keep the angle under"));
    assert!(with(tail, "bend(tail, angle: 30, towards: up)").contains("along the axis"));
    assert!(with(tail, "twist(tail, angle: 3000)").contains("keep it under"));
    assert!(with(tail, "taper(tail)").contains("needs `to`"));
    assert!(with(tail, "taper(tail, to: 0)").contains("from 0.05 to 20"));
    assert!(with(tail, "twist(tail, angle: 30, towards: up)").contains("no argument `towards`"));
    assert!(with(tail, "twist(angle: 30)").contains("takes one shape, got 0"));
    assert!(with(head, "crease(head, r: 0.1)")
        .contains("one of: `at` (a dab), `from` and `to` (a straight stroke), `spline[...]`"));
    assert!(with(head, "crease(head, at: head.front)").contains("needs `r`"));
    assert!(with(head, "crease(head, at: head.front, r: 0.1, by: 0.5)")
        .contains("use `by: 0.300` at most; for more, `blend` or `carve`"));
    assert!(with(head, "pinch(head, at: head.front, r: 0.1, by: -0.01)")
        .contains("write `by: 0.01`; for a groove use `crease`"));
    assert!(
        with(head, "crease(head, at: head.front, r: 0.1, by: -0.02)")
            .contains("`crease` already sinks the surface: write `by: 0.02`")
    );
    assert!(with(head, "crease(head, at: head.front, r: 0.1, by: 0)").contains("leave `by` out"));
    assert!(with(
        head,
        "flatten(head, from: head.top, to: head.front, r: 0.1)"
    )
    .contains("`flatten` needs `at`"));
    assert!(with(head, "noise(head, scale: 0.1, amp: 0.2)").contains("at most 0.050"));
    assert!(with(head, "nose(head)").contains("did you mean `noise`?"));

    // A brush too deep for its width is widened, and says so.
    let m = model(
        "head = sphere(r: 1)
mouth = crease(head, at: head.front, r: 0.05, by: 0.04)",
    );
    assert_eq!(m.warnings.len(), 1);
    assert!(m.warnings[0]
        .message
        .contains("widened from `r: 0.05` to `r: 0.100`"));
    assert!(m.warnings[0]
        .help
        .as_deref()
        .unwrap()
        .contains("`by: 0.020` at most"));
    let p = Program::compile(m.nodes[1].as_ref().unwrap());
    // As deep as asked at the dab, and reaching as far as the wider brush.
    assert!((p.eval(Vec3A::new(0.0, 0.0, 0.96)) - 0.0).abs() < 2e-3);
    assert!(p.eval(Vec3A::new(0.07, 0.0, (1.0f32 - 0.07 * 0.07).sqrt())) > 1e-3);

    // A dent on one side, mirrored, is filled by the copy: say so.
    let m = model(
        "head = sphere(r: 1)
dent = inflate(head, at: head.local(0.6, 0, 0.8), r: 0.3, by: -0.1)
both = mirror_x(dent)",
    );
    assert_eq!(m.warnings.len(), 1);
    assert!(m.warnings[0]
        .message
        .contains("fills what the brush removed"));
    assert_eq!(m.warnings[0].part.as_deref(), Some("both"));
    let bump = model(
        "head = sphere(r: 1)
bump = inflate(head, at: head.local(0.6, 0, 0.8), r: 0.3, by: 0.1)
both = mirror_x(bump)",
    );
    assert!(bump.warnings.is_empty());
}

#[test]
fn hollow_keeps_a_shell() {
    let p = program("ball = sphere(r: 1)\nshell = hollow(ball, wall: 0.2)");
    assert!(inside(&p, 0.9, 0.0, 0.0), "inside the wall");
    assert!(
        !inside(&p, 0.0, 0.0, 0.0) && !inside(&p, 0.7, 0.0, 0.0),
        "the middle is empty"
    );
    assert!(!inside(&p, 1.1, 0.0, 0.0));
    let positional = program("ball = sphere(r: 1)\nshell = ball |> hollow(0.2)");
    assert!(inside(&positional, 0.0, 0.9, 0.0) && !inside(&positional, 0.0, 0.5, 0.0));

    let e = errors("ball = sphere(r: 1)\nshell = hollow(ball)");
    assert!(e[0].message.contains("needs `wall`"), "{e:#?}");
    let e = errors("ball = sphere(r: 1)\nshell = hollow(ball, wall: 1.5)");
    assert!(e[0].message.contains("leaves nothing hollow"), "{e:#?}");
    assert!(e[0].help.as_ref().unwrap().contains("0.250"), "{e:#?}");
}

#[test]
fn a_missing_part_is_never_suggested_as_itself() {
    let e = errors("ball = sphere(r: 1)\noops = blend(ball, nope)");
    assert_eq!(e[0].message, "part `nope` does not exist");
    assert!(!e[0].help.as_ref().unwrap().contains("oops"), "{e:#?}");
    let e = errors("ball = sphere(r: 1)\nboth = blend(ball, bal)");
    assert!(
        e[0].help.as_ref().unwrap().contains("did you mean `ball`"),
        "{e:#?}"
    );
}

#[test]
fn a_blend_can_be_smooth_in_one_place_only() {
    let scene = |join: &str| {
        format!(
            "body = capsule(from: (0, 0, 0), to: (0, 2, 0), radius: 0.5)
arm = capsule(from: (0.55, 1.7, 0), to: (0.55, 0.3, 0), radius: 0.15)
figure = {join}"
        )
    };
    let field = |join: &str| {
        let m = model(&scene(join));
        assert!(m.warnings.is_empty(), "{:#?}", m.warnings);
        Program::compile(&m.root.unwrap())
    };
    let hard = field("blend(body, mirror_x(arm), k: 0)");
    let spot = field("blend(body, mirror_x(arm), k: 0.15, at: arm.start, r: 0.4)");
    let one = field("blend(body, arm, k: 0.15, at: arm.start, r: 0.4)");
    for side in [1.0, -1.0] {
        let shoulder = Vec3A::new(0.48 * side, 1.7, 0.15);
        let hand = Vec3A::new(0.48 * side, 0.6, 0.15);
        assert!(spot.eval(shoulder) < hard.eval(shoulder) - 0.01);
        assert_eq!(spot.eval(hand), hard.eval(hand));
    }
    // One arm alone is joined on its side only.
    let other = Vec3A::new(-0.48, 1.7, 0.15);
    assert!((one.eval(other) - 0.0029).abs() < 0.01);

    // A spot where the parts do not meet does nothing, and says so.
    let m = model(&scene("blend(body, arm, k: 0.05, at: (3, 0, 0), r: 0.2)"));
    assert!(m.warnings[0].message.contains("do not meet"));
    for (join, says) in [
        ("blend(body, arm, k: 0.1, at: arm.start)", "also needs `r`"),
        ("blend(body, arm, k: 0.1, r: 0.2)", "also needs `at`"),
        (
            "blend(body, arm, k: 0.5, at: arm.start, r: 0.2)",
            "does not fit",
        ),
    ] {
        let found = errors(&scene(join));
        assert!(found[0].message.contains(says), "{found:#?}");
        assert!(found[0].help.is_some());
    }
}

#[test]
fn a_blend_can_have_a_fillet_for_each_point() {
    let scene = |join: &str| {
        format!(
            "wall = ellipsoid(at: (0, 0, -0.5), size[1.2, 1.6, 0.5])
drop = sphere(at: (0, -0.45, 0.2), r: 0.5)
cheek = sphere(at: (0.6, 0, 0), r: 0.3)
figure = {join}"
        )
    };
    let field = |join: &str| {
        let m = model(&scene(join));
        let seen = m.warnings.iter().filter(|w| w.message.contains("k["));
        assert_eq!(seen.count(), 0, "{:#?}", m.warnings);
        Program::compile(m.root.as_ref().unwrap())
    };
    let points = "(drop.top, 1.0), (drop.bottom, 0.06)";
    let short = field(&format!("blend(wall, drop, k[{points}])"));
    let long = field(&format!("blend(wall, drop, k: [{points}])"));
    let (soft, tight) = (
        field("blend(wall, drop, k: 1)"),
        field("blend(wall, drop, k: 0.06)"),
    );
    let (top, bottom) = (Vec3A::new(0.0, 0.05, 0.2), Vec3A::new(0.0, -0.95, 0.2));
    assert!((short.eval(top) - soft.eval(top)).abs() < 1e-4);
    assert!((short.eval(bottom) - tight.eval(bottom)).abs() < 1e-4);
    assert_eq!(short.eval(top), long.eval(top));

    // What is said of one cheek goes for its mirror image.
    let pair = field("blend(wall, mirror_x(cheek), k[(cheek.top, 0.4), (cheek.bottom, 0.02)])");
    // A point on each side says they differ.
    let differ = field("blend(wall, mirror_x(cheek), k[(cheek.top, 0.4), ((-0.6, 0.3, 0), 0.02)])");
    let (right, left) = (Vec3A::new(0.6, 0.35, 0.0), Vec3A::new(-0.6, 0.35, 0.0));
    assert!((pair.eval(right) - pair.eval(left)).abs() < 1e-5);
    assert!(differ.eval(right) < differ.eval(left) - 0.005);

    let m = model(&scene(
        "blend(wall, drop, k[((0, 9, 0), 0.5), ((0, 9.5, 0), 0.4)])",
    ));
    let far = m.warnings.iter().filter(|w| w.message.contains("far from"));
    assert_eq!(far.count(), 2, "{:#?}", m.warnings);

    // A fillet that swallows the parts builds, and says so; a long one is fine.
    let wide = |join: &str| {
        let m = model(&scene(join));
        let found = m.warnings.iter().find(|w| w.message.contains("too wide"));
        found.map(|w| w.help.clone().unwrap())
    };
    for join in [
        "blend(wall, drop, k: 1000)",
        "blend(wall, drop, k[(drop.top, 3), (drop.bottom, 0.05)])",
        "blend(wall, drop, k[(drop.top + up * 4, 15), (drop.bottom, 0.05)])",
    ] {
        assert!(wide(join).unwrap().contains("from 0.5 to 1"), "{join}");
    }
    for join in [
        "blend(wall, drop)",
        "blend(wall, drop, k: 2)",
        "blend(wall, drop, k[(drop.top, 2), (drop.bottom, 0.05)])",
    ] {
        assert!(wide(join).is_none(), "{join}");
    }

    let nine = ["(drop.top, 0.1)"; 9].join(", ");
    for (join, says) in [
        ("blend(wall, drop, k[0.1])", "needs 2 to 8 points, got 1"),
        (
            &*format!("blend(wall, drop, k[{nine}])"),
            "takes 2 to 8 points, got 9",
        ),
        (
            "blend(wall, drop, k[0.1, 0.2])",
            "each item of `k[...]` is a point and its fillet",
        ),
        (
            "blend(wall, drop, k[(0.1, 0.2), (drop.top, 0.1)])",
            "expected a point here",
        ),
        (
            "blend(wall, drop, k[(drop.top, up), (drop.bottom, 0.1)])",
            "expected a number here",
        ),
        (
            "blend(wall, drop, k[(drop.top, -0.1), (drop.bottom, 0.1)])",
            "`k` cannot be negative (-0.1)",
        ),
        (
            "blend(wall, drop, k[(drop.top, 0.1), (drop.top, 0.2)])",
            "two points of `k[...]` are in the same place",
        ),
        (
            "blend(wall, drop, k[(drop.top, 1), (drop.top + down * 0.1, 0)])",
            "the fillet goes from 1 to 0 in too short a distance (0.1)",
        ),
        (
            "blend(wall, drop, k[(drop.top, 0.5), (drop.bottom, 0.1)], at: drop.top, r: 1)",
            "`at` and `r` do not go with it",
        ),
        (
            "carve(wall, drop, k[(drop.top, 0.5), (drop.bottom, 0.1)])",
            "only `blend` takes a `k` for each point",
        ),
    ] {
        let found = errors(&scene(join));
        assert!(found[0].help.is_some() || says.starts_with("expected"));
        assert!(found[0].message.contains(says), "{join}: {found:#?}");
    }
}

#[test]
fn a_junction_can_curve_inward() {
    let scene = |join: &str| {
        format!(
            "a = sphere(at: (-0.45, 0, 0), r: 0.6)
b = sphere(at: (0.45, 0, 0), r: 0.5)
arm = capsule(from: (0.8, 0.3, 0), to: (1.4, 0.9, 0), radius: 0.2)
figure = {join}"
        )
    };
    let told = |join: &str| {
        let m = model(&scene(join));
        let program = Program::compile(m.root.as_ref().unwrap());
        let about = |w: &&barro_lang::Diagnostic| w.message.contains("part") && w.part.is_some();
        let said = m.warnings.iter().find(about);
        (
            program,
            said.map(|w| format!("{} {}", w.message, w.help.clone().unwrap())),
        )
    };
    // Above the junction, where a fillet fills and a groove digs.
    let seam = Vec3A::new(0.06, 0.32, 0.0);
    let (hard, _) = told("blend(a, b, k: 0)");
    let (filled, _) = told("blend(a, b, k: 0.3)");
    let (dug, said) = told("blend(a, b, k: 0.3, inward)");
    assert_eq!(said, None);
    assert!(dug.eval(seam) > hard.eval(seam) + 0.02);
    assert!(filled.eval(seam) < hard.eval(seam) - 0.02);
    let (piped, _) = told("a |> blend(b, inward, k: 0.3)");
    assert_eq!(piped.eval(seam), dug.eval(seam));

    // The parts overlap by 0.2: they come apart at 0.6.
    for holds in [
        "blend(a, b, k: 0.58, inward)",
        "blend(a, b, inward)",
        "blend(a, b, k: 0.3, at: (0, 0.4, 0), r: 0.4, inward)",
        "blend(a, b, k[((0, 0.4, 0), 0.5), ((0, -0.4, 0), 0.5, inward)])",
    ] {
        assert_eq!(told(holds).1, None, "{holds}");
    }
    for cut in [
        "blend(a, b, k: 0.62, inward)",
        "blend(a, b, k[((0, 0.4, 0), 0.7), ((0, -0.4, 0), 0.8)], inward)",
        "blend(a, b, k[((0, 0.4, 0), 0.7, inward), ((0, -0.4, 0), 0.8, inward)])",
    ] {
        let said = told(cut).1.unwrap();
        assert!(said.contains("cuts the parts apart"), "{said}");
        assert!(said.contains("`k` of 0.5"), "{said}");
        assert!(said.contains("is that what you want?"), "{said}");
    }
    let said = told("blend(a, arm, k: 0.1, inward)").1.unwrap();
    assert!(said.contains("do not overlap"), "{said}");

    for (join, says) in [
        ("blend(a, b, k: -0.3)", "`k` cannot be negative"),
        ("blend(a, b, k: -0.3, inward)", "`k` cannot be negative"),
        (
            "blend(a, b, k[(a.top, 0.3), (a.bottom, -0.3)])",
            "`k` cannot be negative",
        ),
        ("carve(a, b, k: 0.1, inward)", "only goes in a `blend`"),
        (
            "blend(a, b, k[((0, 0.1, 0), 1), ((0, 0, 0), 0.2, inward)])",
            "from 1 to 0.2 inward in too short",
        ),
        (
            "blend(a, b, k[(a.top, 0.3, up), (a.bottom, 0.3)])",
            "is a point and its fillet",
        ),
    ] {
        let found = errors(&scene(join));
        assert!(found[0].message.contains(says), "{join}: {found:#?}");
    }
    assert!(errors("inward = sphere(r: 1)")[0]
        .message
        .contains("cannot name a part"));
}

#[test]
fn the_scenes_of_the_parameter_reference_build_without_a_warning() {
    let page = include_str!("../../../docs/language.md");
    let scenes: Vec<&str> = page
        .split("```barro\n")
        .skip(1)
        .map(|rest| rest.split("```").next().unwrap())
        .collect();
    assert_eq!(scenes.len(), 13);
    for scene in scenes {
        let m = model(scene);
        assert_eq!(m.roots.len(), 1, "{scene}");
        assert!(m.warnings.is_empty(), "{scene}\n{:#?}", m.warnings);
    }
}

#[test]
fn surface_is_the_closest_place_of_the_surface() {
    let scene = |anchor: &str| {
        format!(
            "head = ellipsoid(at: (0, 1, 0), size[0.6, 0.5, 0.4])
ear = sphere(at: head.local(0.8, 0.9, 0), r: 0.2)
skull = blend(head, mirror_x(ear), k: 0.05)
rough = noise(skull, scale: 0.05, amp: 0.01)
p = {anchor}
dot = sphere(at: p, r: 0.05)
all = blend(rough, dot, k: 0)"
        )
    };
    let on = |shape: &str, anchor: &str| {
        let m = model(&scene(anchor));
        let field = |name: &str| {
            let i = m.parts.iter().position(|p| p == name).unwrap();
            Program::compile(m.nodes[i].as_ref().unwrap())
        };
        // The dot is a ball of radius 0.05 around the point.
        let (dot, shape) = (field("dot"), field(shape));
        let p = (0..3).fold(Vec3A::ZERO, |p, _| {
            p - dot.normal(p, 1e-3) * (dot.eval(p) + 0.05)
        });
        (p, shape.eval(p))
    };
    for (shape, anchor) in [
        ("head", "head.surface(0.4, 0.2, 1)"),
        ("head", "head.surface(1, 1, 1)"),
        ("head", "head.surface(0, 0, 0.2)"),
        ("skull", "skull.surface(0.3, -0.5, 1)"),
        ("skull", "skull.surface(-1, 1, 0)"),
    ] {
        let (p, d) = on(shape, anchor);
        assert!(d.abs() < 2e-3, "{anchor}: {d} at {p}");
    }
    // On an ellipsoid along an axis, it is the point of `local` on that axis.
    let (p, _) = on("head", "head.surface(0, 0, 3)");
    assert!((p - Vec3A::new(0.0, 1.0, 0.4)).length() < 2e-3, "{p}");
    // A fourth number goes out of the surface, or into it.
    assert!((on("head", "head.surface(0, 0, 1, 0.1)").1 - 0.1).abs() < 2e-3);
    assert!(on("head", "head.surface(0.4, 0.2, 1, -0.05)").1 < -0.03);
    // A relief leaves it within its height.
    assert!(on("rough", "rough.surface(0.3, 0.2, 1)").1.abs() < 0.012);

    for (anchor, says) in [
        (
            "head.surface(0.4, 0.2)",
            "`surface` takes 3 or 4 numbers, got 2",
        ),
        ("head.surface", "`surface` takes 3 or 4 numbers, got 0"),
        ("head.surfase(0, 0, 1)", "there is no anchor `surfase`"),
    ] {
        let found = errors(&scene(anchor));
        assert!(found[0].message.contains(says), "{anchor}: {found:#?}");
    }
    assert!(errors(&scene("head.surfase(0, 0, 1)"))[0]
        .help
        .as_ref()
        .unwrap()
        .contains("did you mean `surface`?"));
}

#[test]
fn a_stroke_can_curve_and_go_on_both_sides() {
    let head = "head = sphere(at: (0, 0, 0), r: 1)";
    let on = |x: f32, y: f32| Vec3A::new(x, y, 1.0).normalize();
    // A smile through three points: the middle of it is lower than a
    // straight line between its ends.
    let smile = program(&format!(
        "{head}
mouth = crease(head, spline[head.surface(-0.4, -0.2, 1), head.surface(0, -0.4, 1), head.surface(0.4, -0.2, 1)], r: 0.08, by: 0.02)"
    ));
    assert!(smile.eval(on(0.0, -0.4)) > 0.015);
    assert!(smile.eval(on(0.0, -0.2)).abs() < 0.004);
    // It is the same on its two halves, and gone at its ends.
    for x in [0.1, 0.2, 0.3, 0.4] {
        let y = -0.3;
        assert!((smile.eval(on(x, y)) - smile.eval(on(-x, y))).abs() < 1e-4);
    }
    assert!(smile.eval(on(0.4, -0.2)) < 0.002);

    // One brush on the two sides is the same as two brushes.
    let both = program(&format!(
        "{head}
cheeks = inflate(head, at: head.surface(0.5, -0.2, 0.8), r: 0.2, by: 0.05, both_sides)"
    ));
    let two = program(&format!(
        "{head}
cheek = inflate(head, at: head.surface(0.5, -0.2, 0.8), r: 0.2, by: 0.05)
cheeks = inflate(cheek, at: head.surface(-0.5, -0.2, 0.8), r: 0.2, by: 0.05)"
    ));
    for p in [on(0.5, -0.2), on(-0.5, -0.2), on(0.0, 0.5), on(-0.3, 0.1)] {
        assert!((both.eval(p) - two.eval(p)).abs() < 1e-5);
    }
    assert!(both.eval(on(-0.5, -0.2) * 1.02) < 0.0);

    let message = |brush: &str| {
        let diagnostics = errors(&format!("{head}\nface = {brush}"));
        let first = diagnostics.first().expect("an error");
        format!(
            "{} {}",
            first.message,
            first.help.clone().unwrap_or_default()
        )
    };
    assert!(message("crease(head, from: head.surface(-0.3, 0, 1), to: head.surface(0.3, 0, 1), r: 0.05, both_sides)")
        .contains("on the middle or crosses it"));
    assert!(message("crease(head, spline[head.front], r: 0.05)").contains("2 to 12 points"));
    assert!(
        message("crease(head, spline[head.front], from: head.top, r: 0.05)")
            .contains("needs one of")
    );
    assert!(message("flatten(head, spline[head.front, head.top], r: 0.05)").contains("needs `at`"));
    assert!(message("blend(head, both_sides)").contains("only goes in a brush"));
    assert!(errors("both_sides = sphere(r: 1)")[0]
        .message
        .contains("cannot name a part"));
}

#[test]
fn target_is_a_statement() {
    let parsed =
        parse("# a model to look at\ntarget display\na = sphere(r: 1)\ntarget = sphere(r: 2)");
    assert!(parsed.errors.is_empty(), "{:#?}", parsed.errors);
    assert_eq!(parsed.statements.len(), 3);
    let barro_lang::Statement::Target(line) = &parsed.statements[0] else {
        panic!("first statement is a target line");
    };
    assert_eq!(line.value.node, "display");
    assert_eq!(
        barro_lang::Target::from_name("display"),
        Some(barro_lang::Target::Display)
    );
    assert_eq!(barro_lang::Target::from_name("game"), None);
    // The other two are parts, one of them named `target`.
    assert_eq!(parsed.definitions().len(), 2);
}

#[test]
fn layer_raises_a_band_and_takes_half_the_depth_of_the_other_brushes() {
    let shell = "shell = ellipsoid(at: (0, 0.6, 0), size[0.9, 0.6, 0.8])\n";
    let m = model(&format!(
        "{shell}band = layer(shell, from: shell.local(-0.5, 0.2, 0.9), to: shell.local(0.5, 0.2, 0.9), r: 0.15, by: 0.02)
dip = layer(band, at: shell.top, r: 0.2, by: -0.03)
plain = layer(dip, at: shell.local(1, 0, 0), r: 0.2)"
    ));
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    // Deeper than a fifth of its radius, the brush is widened and says so.
    let m = model(&format!(
        "{shell}deep = layer(shell, at: shell.top, r: 0.1, by: 0.04)"
    ));
    assert_eq!(m.warnings.len(), 1);
    assert!(m.warnings[0].message.contains("0.2 of its radius"));
    let e = errors(&format!("{shell}x = layer(shell, r: 0.1)"));
    assert!(e[0].message.contains("needs one of"), "{}", e[0].message);
}

#[test]
fn grab_pulls_a_region_and_what_is_anchored_there_follows() {
    let head = "head = sphere(r: 1)\n";
    let p = program(&format!(
        "{head}snout = grab(head, at: head.front, r: 0.6, by: front * 0.2)"
    ));
    assert!(inside(&p, 0.0, 0.0, 1.15) && !inside(&p, 0.0, 0.0, 1.25));
    assert!(!inside(&p, 0.0, 1.05, 0.0) && inside(&p, 0.0, 0.95, 0.0));
    // On both sides, and the centre line of a limb goes with the pull.
    let p = program(&format!(
        "{head}cheeks = grab(head, at: head.right, r: 0.5, by: right * 0.15, both_sides)"
    ));
    assert!(inside(&p, 1.1, 0.0, 0.0) && inside(&p, -1.1, 0.0, 0.0));
    let p = program(
        "tail = sweep(from: (0, 0, 0), dir: up, len: 1, radius[0.2, 0.2])
bent = grab(tail, at: tail.end, r: 0.5, by: right * 0.2)
tip = sphere(at: bent.end, r: 0.3)
all = blend(bent, tip, k: 0)",
    );
    // The ball is around the end where the pull left it, 0.2 to the right.
    assert!(inside(&p, 0.45, 1.0, 0.0) && !inside(&p, -0.25, 1.0, 0.0));

    // Pulled further than 0.4 of its radius, it is widened and says so.
    let m = model(&format!(
        "{head}far = grab(head, at: head.front, r: 0.2, by: front * 0.2)"
    ));
    assert_eq!(m.warnings.len(), 1);
    assert!(m.warnings[0].message.contains("widened"));
    let message = |line: &str| {
        let e = errors(&format!("{head}x = {line}"));
        assert!(!e.is_empty(), "{line} should fail");
        e[0].message.clone()
    };
    assert!(message("grab(head, r: 0.3, by: front * 0.1)").contains("needs `at`"));
    assert!(message("grab(head, at: head.front, by: front * 0.1)").contains("needs `r`"));
    assert!(message("grab(head, at: head.front, r: 0.3)").contains("needs `by`"));
    assert!(message("grab(head, at: head.front, r: 0.3, by: (0, 0, 0))").contains("zero"));
    assert!(
        message("grab(head, at: (5, 0, 0), r: 0.3, by: front * 0.1)").contains("does not reach")
    );
    assert!(
        message("grab(head, at: head.front, r: 0.3, by: front * 0.1, both_sides)")
            .contains("on the middle")
    );
}

#[test]
fn within_keeps_a_brush_and_a_relief_inside_a_part() {
    let pair = "lobe = sphere(at: (-0.6, 0, 0), r: 1)
other = sphere(at: (0.6, 0, 0), r: 1)
both = blend(lobe, other, k: 0)\n";
    let stroke = "from: (-1, 0, 0.92), to: (1, 0, 0.92), r: 0.1, by: 0.03";
    let open = program(&format!("{pair}cut = crease(both, {stroke})"));
    let kept = program(&format!("{pair}cut = crease(both, {stroke}, within: lobe)"));
    // The groove is on the left ball and not on the right one.
    // Half way down the groove, on the top of each ball.
    let (l, r) = ((-0.6, 0.0, 0.985), (0.6, 0.0, 0.985));
    assert!(!inside(&open, l.0, l.1, l.2) && !inside(&open, r.0, r.1, r.2));
    assert!(!inside(&kept, l.0, l.1, l.2) && inside(&kept, r.0, r.1, r.2));
    let m = model(&format!(
        "{pair}skin = noise(both, scale: 0.1, amp: 0.01, within: lobe)"
    ));
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    // A mask the stroke never enters is a mistake, and says so.
    let e = errors(&format!(
        "{pair}far = sphere(at: (0, 5, 0), r: 0.5)
cut = crease(both, {stroke}, within: far)
all = blend(cut, far, k: 0)"
    ));
    assert!(e[0].message.contains("nowhere inside"), "{}", e[0].message);
    let e = errors(&format!("{pair}cut = crease(both, {stroke}, within: 3)"));
    assert!(!e.is_empty());
}

/// Reads a ball for any file: `height` across, or 2. Files named after what
/// goes wrong with them go wrong.
struct Balls;

impl barro_lang::Meshes for Balls {
    fn load(
        &self,
        file: &str,
        placing: &barro_lang::Placing,
    ) -> Result<barro_lang::LoadedMesh, String> {
        if file == "missing.stl" {
            return Err("the file `missing.stl` is not there".to_string());
        }
        let radius = 0.5 * placing.height.unwrap_or(2.0);
        let ball = Program::compile(&barro_sdf::Node::sphere(barro_sdf::Vec3::ZERO, radius, 0));
        let cell = 2.0 * radius / placing.detail as f32;
        let side = placing.detail as usize + 2 * (placing.detail as usize / 8) + 1;
        let origin = Vec3A::splat(-0.5 * (side - 1) as f32 * cell);
        let values = barro_sdf::sample_grid(&ball, origin, cell, [side; 3], f32::INFINITY);
        let field = barro_sdf::Field::new(origin.into(), cell, [side as u32; 3], values);
        Ok(barro_lang::LoadedMesh::new(
            std::sync::Arc::new(field),
            format!("/models/{file}"),
            84,
            "01234567".to_string(),
            12,
            1000.0,
            placing.up.unwrap_or(barro_sdf::Vec3::Z),
            [2.0 * radius; 3],
            (file == "holes.stl")
                .then(|| "the mesh has 8 open edges".to_string())
                .into_iter()
                .collect(),
        ))
    }
}

fn with_meshes(source: &str) -> Result<Model, Vec<Diagnostic>> {
    let parsed = parse(source);
    assert!(parsed.errors.is_empty(), "{:#?}", parsed.errors);
    barro_lang::build_with(&parsed.definitions(), Some(&Balls))
}

#[test]
fn a_mesh_is_a_reference_to_build_on_and_never_the_model() {
    let m = with_meshes(
        "
body = mesh(\"ball.stl\", height: 1, at: (0, 1, 0), detail: 64)
hat = sphere(at: body.top, r: 0.2)
strand = sweep(spline[(-1, 1.1, 0), (1, 1.1, 0)], radius: 0.04, on: body)
top = body.top
side = body.surface(1, 0, 0)
",
    )
    .unwrap();
    // Used by another part or not, the mesh is not a piece of the model.
    assert_eq!(m.roots, ["hat", "strand"]);
    assert_eq!(m.references, ["body"]);
    assert_eq!(m.meshes.len(), 1);
    let info = &m.meshes[0];
    assert_eq!(
        (info.part.as_str(), info.file.as_str()),
        ("body", "/models/ball.stl")
    );
    let whole = Program::compile(m.root.as_ref().unwrap());
    assert!(whole.eval(Vec3A::new(0.0, 1.0, 0.0)) > 0.2);
    let reference = Program::compile(m.reference.as_ref().unwrap());
    assert!((reference.eval(Vec3A::new(0.0, 1.0, 0.0)) + 0.5).abs() < 0.02);
    assert_eq!(
        reference.sample(Vec3A::new(0.0, 1.6, 0.0)).part,
        barro_sdf::REFERENCE
    );

    // It is anchored to like any part, on the surface the file has.
    let cell = 1.0 / 64.0;
    let hat = m.nodes[1].as_ref().unwrap().bounds().center();
    assert!((hat - barro_sdf::Vec3::new(0.0, 1.5, 0.0)).length() < 1.5 * cell);
    let model_of = |source: &str| with_meshes(source).unwrap();
    let side = model_of(
        "body = mesh(\"ball.stl\", height: 1, at: (0, 1, 0))\nmark = sphere(at: body.surface(1, 0, 0), r: 0.05)",
    );
    let mark = side.nodes[1].as_ref().unwrap().bounds().center();
    assert!(
        (mark - barro_sdf::Vec3::new(0.5, 1.0, 0.0)).length() < 0.01,
        "{mark}"
    );

    // A line lies on it: no point of the strand is inside the ball.
    let Some(barro_sdf::Node::Sweep { points, .. }) = &m.nodes[2] else {
        panic!("a sweep");
    };
    assert!(points.len() > 12);
    let nearest = points
        .iter()
        .map(|(p, _)| (*p - barro_sdf::Vec3::new(0.0, 1.0, 0.0)).length())
        .fold(f32::MAX, f32::min);
    assert!((nearest - 0.52).abs() < 0.01, "{nearest}");

    // What is carved by it, or grown from it, is a piece of the model.
    let cut = model_of(
        "body = mesh(\"ball.stl\", height: 1)\ncap = sphere(at: (0, 0.8, 0), r: 0.5)\nfitted = carve(cap, body, k: 0)",
    );
    assert_eq!(
        (cut.roots, cut.references),
        (vec!["fitted".to_string()], vec!["body".to_string()])
    );
    let fitted = Program::compile(cut.root.as_ref().unwrap());
    // Without `at` the mesh stands on the ground: its middle is half its
    // height up.
    assert!(fitted.eval(Vec3A::new(0.0, 0.8, 0.0)) > 0.0);
    assert!(fitted.eval(Vec3A::new(0.0, 1.15, 0.0)) < 0.0);
    let body = Program::compile(cut.reference.as_ref().unwrap());
    assert!(body.eval(Vec3A::new(0.0, 0.5, 0.0)) < -0.45);
    assert!(body.eval(Vec3A::new(0.0, -0.1, 0.0)) > 0.05);

    // Alone in the scene, there is a reference and no model.
    let alone = model_of("body = mesh(\"ball.stl\")");
    assert!(alone.root.is_none() && alone.roots.is_empty() && alone.reference.is_some());
    assert!(alone.warnings.is_empty());
}

#[test]
fn a_mesh_says_what_is_wrong_with_it() {
    let failed = |source: &str| {
        let errors = with_meshes(source).expect_err("an error");
        format!("{:?}", errors[0])
    };
    assert!(failed("a = mesh(\"missing.stl\")").contains("is not there"));
    assert!(failed("a = mesh()").contains("between quotes"));
    assert!(failed("a = mesh(body)").contains("between quotes"));
    assert!(failed("a = mesh(\"a.stl\", \"b.stl\")").contains("one file"));
    assert!(failed("a = mesh(\"a.stl\", detail: 1000)").contains("from 32 to 256"));
    assert!(failed("a = mesh(\"a.stl\", height: 0)").contains("greater than zero"));
    assert!(failed("a = mesh(\"a.stl\", up: (0, 0, 0))").contains("`up` cannot be zero"));
    assert!(failed("a = mesh(\"a.stl\", size: 2)").contains("height, up, turn, at, detail"));
    assert!(failed("a = sphere(r: \"big\")").contains("only names the file"));
    let many: String = (0..5)
        .map(|i| format!("m{i} = mesh(\"{i}.stl\")\n"))
        .collect();
    assert!(failed(&many).contains("4 meshes at most"));
    // Where no file can be read, the scene says so instead of building.
    let parsed = parse("a = mesh(\"a.stl\")");
    let errors = build(&parsed.definitions()).expect_err("an error");
    assert!(format!("{:?}", errors[0]).contains("no file can be read here"));

    // What the reader notes is a warning on the part.
    let noted = with_meshes("a = mesh(\"holes.stl\")").unwrap();
    assert_eq!(noted.warnings.len(), 1);
    assert!(format!("{:?}", noted.warnings[0]).contains("8 open edges"));

    // A name is taken as it is written.
    let parsed = parse("a = mesh(\"C:\\models\\my body.stl\", up: front)");
    assert!(parsed.errors.is_empty());
    let Expr::Call { args, .. } = &parsed.definitions()[0].value.node else {
        panic!("a call");
    };
    assert_eq!(
        args[0].value.node,
        Expr::Text("C:\\models\\my body.stl".to_string())
    );
    assert!(!parse("a = mesh(\"no end)\nb = sphere(r: 1)")
        .errors
        .is_empty());
}

#[test]
fn offset_and_keep_make_a_piece_that_fits_a_mesh() {
    // A shirt: the body moved out, kept around the chest, with the body and
    // a clearance cut out of it.
    let model = with_meshes(
        "body = mesh(\"body.stl\", height: 2)
chest = ellipsoid(at: body.center, size[1.4, 0.4, 1.4])
shirt = carve(keep(offset(body, by: 0.08), inside: chest), offset(body, 0.01), k: 0)",
    )
    .unwrap();
    assert!(model.warnings.is_empty(), "{:#?}", model.warnings);
    assert_eq!(model.roots, ["shirt"]);
    assert_eq!(model.references, ["body"]);
    let shirt = Program::compile(model.root.as_ref().unwrap());
    let body = Program::compile(model.reference.as_ref().unwrap());
    let shirt_id = model.parts.iter().position(|p| p == "shirt").unwrap() as u16;
    let mut inside = 0;
    for p in scattered(20000, 1.3) {
        // The body stands on the ground: its middle is at a height of 1.
        let p = p + Vec3A::Y;
        let (r, d) = ((p - Vec3A::Y).length(), shirt.eval(p));
        if d < 0.0 {
            inside += 1;
            // Never in the body, nor nearer to it than the clearance.
            assert!(body.eval(p) > 0.01 - 0.03, "{p}: {}", body.eval(p));
            assert!(r > 1.0 && r < 1.09 && (p.y - 1.0).abs() < 0.41, "{p}");
            assert_eq!(
                shirt.leading_part(p),
                Some(shirt_id),
                "it is the shirt, not the mesh"
            );
        }
    }
    assert!(inside > 100, "{inside}");
    // The piece is where it was kept, and its anchors follow.
    let bounds = shirt.bounds();
    assert!(bounds.max.y < 1.45 && bounds.min.y > 0.55, "{bounds:?}");

    let failed = |source: &str| {
        let errors = with_meshes(source).expect_err("an error");
        errors
            .iter()
            .map(|e| format!("{} {}", e.message, e.help.clone().unwrap_or_default()))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let body = "body = mesh(\"body.stl\", height: 2)\n";
    let far = failed(&format!("{body}a = offset(body, 0.9)"));
    assert!(
        far.contains("can be moved by") && far.contains("at most"),
        "{far}"
    );
    let gone = failed("b = sphere(r: 0.5)\na = offset(b, -0.6)");
    assert!(gone.contains("nothing is left"), "{gone}");
    let bare = failed("b = sphere(r: 0.5)\na = offset(b)");
    assert!(bare.contains("`offset` needs `by`"), "{bare}");
    let apart =
        failed("b = sphere(r: 0.5)\nc = sphere(at: (3, 0, 0), r: 0.5)\na = keep(b, inside: c)");
    assert!(apart.contains("nothing would be kept"), "{apart}");
    let alone = failed("b = sphere(r: 0.5)\na = keep(b)");
    assert!(
        alone.contains("`keep` takes one shape and `inside`"),
        "{alone}"
    );
}

/// Points all through the cube from `-half` to `half`, always the same.
fn scattered(count: usize, half: f32) -> impl Iterator<Item = Vec3A> {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        ((state >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0) * half
    };
    (0..count).map(move |_| Vec3A::new(next(), next(), next()))
}

#[test]
fn the_examples_of_the_meshes_group_build() {
    let section = barro_lang::SPEC.split("## Meshes").nth(1).unwrap();
    let script = section.split("```").nth(1).unwrap();
    let scene = format!("{script}look = blend(hat, strap, shirt, k: 0)\n");
    let model = with_meshes(&scene).unwrap();
    assert!(model.warnings.is_empty(), "{:#?}", model.warnings);
    assert_eq!(model.roots, ["look"]);
    assert_eq!(model.references, ["body"]);
    // What the text says of the limits is what the language keeps to.
    assert!(section.contains(&format!("reads {} at most", barro_lang::MOST_MESHES)));
    assert!(section.contains(&format!(
        "{} when left out, {} to {}",
        barro_lang::DEFAULT_DETAIL,
        barro_lang::DETAIL.0,
        barro_lang::DETAIL.1
    )));
}

#[test]
fn a_mesh_the_model_is_made_of_is_clay_like_any_part() {
    // Each of these works on the mesh itself: it is then a part of the
    // model, with its own name, and no longer a reference beside it.
    for made in [
        "inflate(body, at: body.local(0, 0.3, 1), r: 0.4, by: 0.1)",
        "blend(body, sphere(at: body.top, r: 0.3), k: 0.1)",
        "mirror_x(body)",
        "bend(body, angle: 20)",
        "flat_base(body, y: 0.2)",
        "hollow(body, wall: 0.1)",
        "carve(body, sphere(at: body.top, r: 0.3), k: 0.05)",
        "keep(body, inside: sphere(at: body.top, r: 0.8))",
        "noise(body, scale: 0.1, amp: 0.01)",
    ] {
        let model = with_meshes(&format!(
            "body = mesh(\"body.stl\", height: 2, detail: 48)\nfigure = {made}"
        ))
        .unwrap_or_else(|errors| panic!("{made}: {errors:#?}"));
        assert_eq!(model.roots, ["figure"], "{made}");
        assert!(model.references.is_empty(), "{made}");
        assert!(model.reference.is_none(), "{made}");
        // The mesh is still told about: where it came from and what it lost.
        assert_eq!(model.meshes.len(), 1, "{made}");
        let figure = Program::compile(model.root.as_ref().unwrap());
        assert_eq!(
            figure.leading_part(Vec3A::new(0.0, 0.5, 0.0)),
            Some(0),
            "{made}"
        );
    }
    // What is made around it, cut by it or laid on it leaves it a reference,
    // in the part that is for references.
    for around in [
        "offset(body, by: 0.1)",
        "carve(sphere(at: body.top, r: 0.5), body, k: 0)",
        "keep(sphere(at: body.top, r: 0.5), inside: body)",
        "sweep(spline[(-1.2, 1, 0), (1.2, 1, 0)], radius: 0.05, on: body)",
    ] {
        let model = with_meshes(&format!(
            "body = mesh(\"body.stl\", height: 2, detail: 48)\npiece = {around}"
        ))
        .unwrap_or_else(|errors| panic!("{around}: {errors:#?}"));
        assert_eq!(model.roots, ["piece"], "{around}");
        assert_eq!(model.references, ["body"], "{around}");
        let shown = Program::compile(model.reference.as_ref().unwrap());
        assert_eq!(
            shown.leading_part(Vec3A::new(0.0, 0.5, 0.0)),
            Some(barro_sdf::REFERENCE),
            "{around}"
        );
    }
    // One mesh sculpted and another only built on.
    let model = with_meshes(
        "body = mesh(\"body.stl\", height: 2, detail: 48)
stand = mesh(\"stand.stl\", height: 0.5, at: (0, -0.25, 0), detail: 48)
figure = inflate(body, at: body.local(0, 0.3, 1), r: 0.4, by: 0.1)",
    )
    .unwrap();
    assert_eq!(model.roots, ["figure"]);
    assert_eq!(model.references, ["stand"]);
}

#[test]
fn a_mesh_that_says_its_real_size_gives_the_scene_its_millimetres() {
    // A ball 1.7 tall that is really 1700 mm: a unit is a metre.
    let m = with_meshes(
        "body = mesh(\"ball.stl\", height: 1.7, mm: 1700)\nhat = sphere(at: body.top, r: 0.2)",
    )
    .unwrap();
    assert!((m.mm_per_unit.unwrap() - 1000.0).abs() < 0.01);
    assert!((m.meshes[0].mm_per_unit.unwrap() - 1000.0).abs() < 0.01);
    // Without it nothing is known, and the height is asked for as before.
    let plain = with_meshes("body = mesh(\"ball.stl\", height: 1.7)").unwrap();
    assert_eq!(
        (plain.mm_per_unit, plain.meshes[0].mm_per_unit),
        (None, None)
    );

    // Two meshes at the same size agree, said by one or by both.
    let two = with_meshes(
        "body = mesh(\"ball.stl\", height: 1.7, mm: 1700)\nhead = mesh(\"head.stl\", height: 0.25, mm: 250, at: (2, 1, 0))\nprop = mesh(\"prop.stl\", height: 0.5, at: (-2, 1, 0))",
    )
    .unwrap();
    assert!((two.mm_per_unit.unwrap() - 1000.0).abs() < 0.01);
    // Two that do not are an error that says both sizes and a way out.
    let errors = with_meshes(
        "body = mesh(\"ball.stl\", height: 1.7, mm: 1700)\nhead = mesh(\"head.stl\", height: 0.25, mm: 300, at: (2, 1, 0))",
    )
    .expect_err("two sizes");
    let error = &errors[0];
    assert!(
        error.message.contains("`head` makes a unit 1200")
            && error.message.contains("`body` makes it 1000")
            && error.message.contains("a scene has one size"),
        "{}",
        error.message
    );
    assert!(
        error.help.as_deref().unwrap().contains("mm: 250"),
        "{:?}",
        error.help
    );
    assert_eq!(error.part.as_deref(), Some("head"));

    let errors = with_meshes("body = mesh(\"ball.stl\", mm: 0)").expect_err("no size");
    assert!(
        errors[0].message.contains("greater than zero"),
        "{}",
        errors[0].message
    );
}

#[test]
fn a_mesh_worked_on_and_only_built_on_is_said_to_be_unseen() {
    let said = |source: &str| -> Vec<Diagnostic> {
        let model = with_meshes(source).unwrap();
        model
            .warnings
            .into_iter()
            .filter(|w| w.message.contains("worked on"))
            .collect()
    };
    let base = "body = mesh(\"ball.stl\", height: 1, detail: 64)\nfigure = inflate(body, at: body.surface(0, 0, 1), r: 0.2, by: 0.05)\n";
    // The shirt is cut from a shell of the figure, and the figure is in
    // nothing: what is drawn is the body as it was read.
    let warnings = said(&format!("{base}shirt = offset(figure, by: 0.02)"));
    assert_eq!(warnings.len(), 1, "{warnings:#?}");
    let warning = &warnings[0];
    assert!(
        warning
            .message
            .contains("`figure` is a mesh that was worked on"),
        "{}",
        warning.message
    );
    assert!(
        warning
            .help
            .as_deref()
            .unwrap()
            .contains("`blend(figure, shirt, k: 0)`"),
        "{:?}",
        warning.help
    );
    assert_eq!(warning.part.as_deref(), Some("figure"));
    // Of a chain of them, the last is the one to join.
    let chain = said(&format!(
        "{base}fuller = inflate(figure, at: body.surface(0, 0, -1), r: 0.2, by: 0.05)\nshirt = offset(fuller, by: 0.02)"
    ));
    assert_eq!(chain.len(), 1, "{chain:#?}");
    assert!(
        chain[0].message.contains("`fuller`"),
        "{}",
        chain[0].message
    );
    // Joined, it is seen; and a mesh left as it was read is a reference,
    // which is drawn anyway.
    assert!(said(&format!(
        "{base}shirt = offset(figure, by: 0.02)\nall = blend(figure, shirt, k: 0)"
    ))
    .is_empty());
    assert!(said(
        "body = mesh(\"ball.stl\", height: 1, detail: 64)\nshirt = offset(body, by: 0.02)"
    )
    .is_empty());
    assert!(said(base).is_empty());
}

/// Reads balls and keeps how each was asked for.
struct Asked(std::sync::Mutex<Vec<barro_lang::Placing>>);

impl barro_lang::Meshes for Asked {
    fn load(
        &self,
        file: &str,
        placing: &barro_lang::Placing,
    ) -> Result<barro_lang::LoadedMesh, String> {
        self.0.lock().unwrap().push(*placing);
        let read = Balls.load(file, placing)?;
        let region = placing
            .only
            .map(|only| [only.low.to_array(), only.high.to_array()]);
        Ok(read.of_region(region))
    }
}

#[test]
fn only_reads_the_box_around_a_shape_of_the_scene() {
    let build = |source: &str| {
        let asked = Asked(std::sync::Mutex::new(Vec::new()));
        let parsed = parse(source);
        assert!(parsed.errors.is_empty(), "{:#?}", parsed.errors);
        let built = barro_lang::build_with(&parsed.definitions(), Some(&asked));
        (built, asked.0.into_inner().unwrap())
    };
    let (model, asked) = build(
        "
body = mesh(\"ball.stl\", height: 2)
zone = sphere(at: body.local(1, 0, 0), r: 0.25)
hand = mesh(\"ball.stl\", height: 2, only: zone, detail: 256)
glove = carve(keep(offset(hand, by: 0.02), inside: zone), offset(hand, by: 0.005), k: 0)
",
    );
    let model = model.unwrap();
    assert_eq!(model.roots, ["glove"]);
    // The whole mesh is asked for whole, and the piece by the box of the
    // shape, with the mesh standing on the ground as it does without `at`.
    assert_eq!(asked[0].only, None);
    let only = asked[1].only.unwrap();
    assert_eq!(asked[1].detail, 256);
    assert_eq!(only.at, None);
    assert!((only.low - barro_sdf::Vec3::new(0.75, 0.75, -0.25)).length() < 1e-5);
    assert!((only.high - barro_sdf::Vec3::new(1.25, 1.25, 0.25)).length() < 1e-5);
    // Both are told of, the piece with its box and the size of the whole.
    assert_eq!(model.meshes[0].region, None);
    assert_eq!(model.meshes[1].size, model.meshes[0].size);
    assert!(model.meshes[1]
        .region_note()
        .contains("(0.750, 0.750, -0.250)"));
    assert!(model.meshes[0].region_note().is_empty());
    // Where the piece was read, it stands for the whole mesh: in what is
    // shown and measured the whole gives way inside the shape of `only`.
    let gives_way = |model: &Model| {
        let Some(barro_sdf::Node::Blend { a, b, .. }) = &model.reference else {
            panic!("two references");
        };
        [a, b]
            .iter()
            .any(|side| matches!(&***side, barro_sdf::Node::Carve { k, .. } if *k == 0.0))
    };
    assert!(gives_way(&model));
    // Another mesh, or the same one put another way, is left whole.
    let (other, _) = build(
        "
body = mesh(\"ball.stl\", height: 2)
zone = sphere(at: body.local(1, 0, 0), r: 0.25)
hand = mesh(\"ball.stl\", height: 2, turn: 90, only: zone)
",
    );
    assert!(!gives_way(&other.unwrap()));

    // Put somewhere, the reader is told where.
    let (_, asked) = build(
        "
zone = sphere(at: (3, 0, 0), r: 0.25)
hand = mesh(\"ball.stl\", height: 2, at: (2, 0, 0), only: zone)
",
    );
    assert_eq!(
        asked[0].only.unwrap().at,
        Some(barro_sdf::Vec3::new(2.0, 0.0, 0.0))
    );

    // What is not a shape, and what the reader refuses, say where.
    let (wrong, asked) = build("hand = mesh(\"ball.stl\", only: 3)");
    let errors = wrong.unwrap_err();
    assert!(asked.is_empty());
    assert!(
        errors[0].message.contains("expected a shape"),
        "{}",
        errors[0].message
    );
    assert_eq!(errors[0].part.as_deref(), Some("hand"));
}

#[test]
fn a_relief_takes_a_pattern_and_its_direction() {
    let ball = "ball = sphere(at: (0, 0, 0), r: 1)\n";
    let plain = program(ball);
    for pattern in ["cells", "bumps", "stripes", "scales"] {
        let m = model(&format!(
            "{ball}skin = noise(ball, pattern: {pattern}, scale: 0.2, amp: 0.03)"
        ));
        assert!(m.warnings.is_empty(), "{:?}", m.warnings);
        let skin = Program::compile(&m.root.unwrap());
        // The relief is there, and never higher than `amp`.
        let mut most = 0.0f32;
        for i in 0..400 {
            let a = i as f32 * 0.37;
            let p = Vec3A::new(
                a.cos() * (a * 0.31).sin(),
                (a * 0.31).cos(),
                a.sin() * (a * 0.31).sin(),
            );
            let moved = (skin.eval(p) - plain.eval(p)).abs();
            assert!(moved <= 0.03 + 1e-5, "{pattern}: {moved}");
            most = most.max(moved);
        }
        assert!(most > 0.02, "{pattern}: {most}");
    }
    // Inside out, and along a direction.
    assert!(errors(&format!(
        "{ball}skin = noise(ball, pattern: bumps, scale: 0.2, amp: -0.03)"
    ))
    .is_empty());
    assert!(errors(&format!(
        "{ball}skin = noise(ball, pattern: scales, scale: 0.2, amp: 0.03, along: down)"
    ))
    .is_empty());
    let message = |line: &str| {
        let e = errors(&format!("{ball}skin = {line}"));
        assert!(!e.is_empty(), "{line} should fail");
        format!(
            "{} | {}",
            e[0].message,
            e[0].help.clone().unwrap_or_default()
        )
    };
    assert!(message("noise(ball, pattern: dots)").contains("cells, bumps, stripes, scales"));
    assert!(
        message("noise(ball, pattern: cells, scale: 0.2, amp: 0.08)")
            .contains("a third of `scale`: at most 0.060")
    );
    assert!(message("noise(ball, pattern: cells, along: up)")
        .contains("`along` is the direction of `stripes` and of `scales`"));
    assert!(message("noise(ball, scale: 0.2, amp: -0.01)").contains("the relief needs a height"));
}

#[test]
fn smooth_softens_one_place_and_says_how_to_fix() {
    let scene = "head = sphere(at: (0, 0, 0), r: 1)
snout = sphere(at: (0, 0, 1), r: 0.4)
face = blend(head, snout, k: 0)\n";
    let hard = program(scene);
    let soft = program(&format!(
        "{scene}soft = smooth(face, at: (0.38, 0, 0.93), r: 0.3)"
    ));
    // In the corner where the two balls meet, the smoothed surface is filled.
    let corner = Vec3A::new(0.41, 0.0, 0.94);
    assert!(hard.eval(corner) > 0.0 && soft.eval(corner) < hard.eval(corner) - 0.005);
    // The other side of the snout is as it was, unless it is asked for too.
    let other = Vec3A::new(-0.41, 0.0, 0.94);
    assert_eq!(soft.eval(other), hard.eval(other));
    let both = program(&format!(
        "{scene}soft = smooth(face, at: (0.38, 0, 0.93), r: 0.3, both_sides)"
    ));
    assert!((both.eval(other) - both.eval(corner)).abs() < 1e-5);
    assert!(both.eval(other) < hard.eval(other) - 0.005);
    assert!(errors(&format!(
        "{scene}soft = smooth(face, from: (0.38, 0, 0.93), to: (0, 0.38, 0.93), r: 0.2, by: 0.05)"
    ))
    .is_empty());

    let message = |line: &str| {
        let e = errors(&format!("{scene}soft = {line}"));
        assert!(!e.is_empty(), "{line} should fail");
        format!(
            "{} | {}",
            e[0].message,
            e[0].help.clone().unwrap_or_default()
        )
    };
    assert!(message("smooth(face, r: 0.3)").contains("`smooth` needs `at`"));
    assert!(message("smooth(face, at: (0.38, 0, 0.93))").contains("`smooth` needs `r`"));
    assert!(
        message("smooth(face, at: (0.38, 0, 0.93), r: 0.2, by: 0.15)")
            .contains("at most half of `r`: 0.100")
    );
    assert!(message("smooth(face, at: (0, 0, 1.4), r: 0.2, both_sides)")
        .contains("leave `both_sides` out"));
    assert!(message("smoth(face, at: (0, 0, 1.4), r: 0.2)").contains("did you mean `smooth`?"));
    // Five of them one over another are one too many.
    let mut many = scene.to_string();
    let mut last = "face".to_string();
    for i in 0..5 {
        many += &format!("s{i} = smooth({last}, at: (0.38, 0, 0.93), r: 0.3)\n");
        last = format!("s{i}");
    }
    let e = errors(&many);
    assert!(
        e[0].message.contains("more than 4 `smooth`"),
        "{}",
        e[0].message
    );
}
