use barro_lang::{build, parse, Diagnostic, Expr, Model};
use barro_sdf::{Program, Vec3A};

fn model(source: &str) -> Model {
    let parsed = parse(source);
    assert!(parsed.errors.is_empty(), "{:#?}", parsed.errors);
    build(&parsed.definitions).unwrap_or_else(|e| panic!("{e:#?}"))
}

fn errors(source: &str) -> Vec<Diagnostic> {
    let parsed = parse(source);
    if !parsed.errors.is_empty() {
        return parsed.errors;
    }
    build(&parsed.definitions).err().unwrap_or_default()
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
        strip(&piped.definitions[0].value.node),
        strip(&nested.definitions[0].value.node)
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
    assert_eq!(parsed.definitions.len(), 2);
    assert_eq!(parsed.definitions[1].text(), "b = sphere(r: 2)");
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
        good.definitions.len(),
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
