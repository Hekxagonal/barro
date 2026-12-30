use barro_core::{Engine, Event, Target};
use barro_sdf::Vec3A;

const SCENE: &str = "a = sphere(at: (-0.4, 0, 0), r: 0.6)
b = sphere(at: (0.45, 0.1, 0), r: 0.5)
both = blend(a, b, k: 0.3)";

#[test]
fn eval_builds_on_the_scene_and_redefining_edits() {
    let mut engine = Engine::new();
    let r1 = engine.eval(SCENE).unwrap();
    assert_eq!((r1.id, r1.roots.as_slice()), (1, &["both".to_string()][..]));
    let far = Vec3A::new(1.4, 0.1, 0.0);
    assert!(r1.program.as_ref().unwrap().eval(far) > 0.0);

    // Only the changed part is sent; `both` follows it.
    let r2 = engine
        .eval("b = sphere(at: (0.45, 0.1, 0), r: 1.2)")
        .unwrap();
    assert_eq!(r2.id, 2);
    assert_eq!(
        r2.parts,
        ["a", "b", "both"],
        "a redefined part keeps its place"
    );
    assert_eq!(r2.roots, ["both"]);
    assert!(r2.program.as_ref().unwrap().eval(far) < 0.0);
}

#[test]
fn failed_eval_rolls_back() {
    let mut engine = Engine::new();
    engine.eval(SCENE).unwrap();
    let errors = engine
        .eval("c = sphere(r: 1)\nd = blend(c, nope)")
        .unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(engine.revisions().len(), 1);
    let scene = &engine.current().unwrap().scene;
    assert!(
        !scene.contains("c ="),
        "nothing of the failed eval stays: {scene}"
    );
    // The next eval sees the scene as it was.
    let r2 = engine
        .eval("e = blend(both, sphere(at: (0, 1, 0), r: 0.3))")
        .unwrap();
    assert_eq!(r2.parts, ["a", "b", "both", "e"]);
}

#[test]
fn self_reference_is_refused_and_the_old_definition_stays() {
    let mut engine = Engine::new();
    engine.eval(SCENE).unwrap();
    let errors = engine.eval("both = blend(both, sphere(r: 2))").unwrap_err();
    assert_eq!(errors[0].message, "`both` is used in its own definition");
    assert!(engine
        .current()
        .unwrap()
        .scene
        .contains("both = blend(a, b, k: 0.3)"));
}

#[test]
fn scene_text_rebuilds_the_same_scene() {
    let mut engine = Engine::new();
    engine.eval(SCENE).unwrap();
    let r2 = engine
        .eval("a = ellipsoid(at: (-0.4, 0, 0), size[0.6, 0.3, 0.3])  # flat")
        .unwrap();
    let mut other = Engine::new();
    let again = other.eval(&r2.scene).unwrap();
    assert_eq!(again.parts, r2.parts);
    for p in [
        Vec3A::ZERO,
        Vec3A::new(-0.4, 0.5, 0.0),
        Vec3A::new(2.0, 1.0, -1.0),
    ] {
        assert_eq!(
            again.program.as_ref().unwrap().eval(p),
            r2.program.as_ref().unwrap().eval(p)
        );
    }
}

#[test]
fn load_replaces_the_scene() {
    let mut engine = Engine::new();
    engine.eval(SCENE).unwrap();
    let r = engine.load("only = sphere(r: 1)").unwrap();
    assert_eq!(r.parts, ["only"]);
    // A failed load keeps the previous scene too.
    assert!(engine.load("only = sphere(").is_err());
    assert_eq!(engine.current().unwrap().parts, ["only"]);
    let empty = engine.load("").unwrap();
    assert!(empty.program.is_none());
}

#[test]
fn duplicate_name_in_one_script_warns_and_the_last_wins() {
    let mut engine = Engine::new();
    let r = engine.eval("a = sphere(r: 1)\na = sphere(r: 2)").unwrap();
    assert_eq!(r.parts, ["a"]);
    assert_eq!(r.warnings.len(), 1);
    assert!(r.program.as_ref().unwrap().eval(Vec3A::new(1.5, 0.0, 0.0)) < 0.0);
}

#[test]
fn events_tell_what_happened() {
    let mut engine = Engine::new();
    let mut events = engine.subscribe();
    engine.eval("a = sphere(r: 1)").unwrap();
    engine.eval("a = sphere(r: )").unwrap_err();
    let mut seen = Vec::new();
    while let Ok(event) = events.try_recv() {
        seen.push(match event {
            Event::EvalStarted { .. } => "started".to_string(),
            Event::RevisionCreated {
                revision, changed, ..
            } => {
                format!("revision {} {changed:?}", revision.id)
            }
            Event::EvalFailed { errors, .. } => format!("failed {}", errors.len()),
        });
    }
    assert_eq!(
        seen,
        ["started", "revision 1 [\"a\"]", "started", "failed 1"]
    );
}

#[test]
fn same_script_gives_the_same_field() {
    let build = || {
        let mut engine = Engine::new();
        engine.eval(SCENE).unwrap().program.clone().unwrap()
    };
    let (a, b) = (build(), build());
    for i in 0..200 {
        let t = i as f32 * 0.37;
        let p = Vec3A::new(t.sin() * 1.5, (t * 1.3).cos(), (t * 0.7).sin());
        assert_eq!(a.eval(p).to_bits(), b.eval(p).to_bits());
    }
}

#[test]
fn remove_deletes_unused_parts_and_refuses_used_ones() {
    let mut engine = Engine::new();
    engine.eval(SCENE).unwrap();
    let r = engine
        .eval("extra = sphere(at: (0, 3, 0), r: 0.2)")
        .unwrap();
    assert_eq!(r.roots, ["both", "extra"]);
    assert_eq!(r.warnings.len(), 1);

    let r = engine.eval("remove(extra)").unwrap();
    assert_eq!(r.parts, ["a", "b", "both"]);
    assert!(r.warnings.is_empty());

    let errors = engine.eval("remove(a)").unwrap_err();
    assert_eq!(errors[0].message, "cannot remove `a`: `both` uses it");
    let errors = engine.eval("remove(nope)").unwrap_err();
    assert_eq!(
        errors[0].message,
        "cannot remove `nope`: there is no such part"
    );
    assert_eq!(engine.current().unwrap().parts, ["a", "b", "both"]);

    // A part and what uses it can go together, and a name can be reused after.
    let r = engine
        .eval("remove(both, a)\na = sphere(r: 0.3)\nc = blend(a, b)")
        .unwrap();
    assert_eq!(r.parts, ["b", "a", "c"]);
}

#[test]
fn program_of_gives_the_model_or_one_part() {
    let mut engine = Engine::new();
    let empty = engine.eval("h = 2").unwrap();
    assert!(empty
        .program_of(None)
        .unwrap_err()
        .message
        .contains("no shape yet"));
    assert!(empty
        .program_of(Some("h"))
        .unwrap_err()
        .message
        .contains("not a shape"));

    let r = engine.eval(SCENE).unwrap();
    let far = Vec3A::new(0.9, 0.1, 0.0);
    assert!(
        r.program_of(None).unwrap().eval(far) < 0.0,
        "inside `b`, so inside the model"
    );
    assert!(
        r.program_of(Some("a")).unwrap().eval(far) > 0.0,
        "but outside `a` alone"
    );
    assert!(r
        .program_of(Some("zz"))
        .unwrap_err()
        .help
        .unwrap()
        .contains("a, b, both"));
}

#[test]
fn revert_goes_back_without_rewriting_history() {
    let mut engine = Engine::new();
    engine.eval(SCENE).unwrap();
    engine
        .eval("c = sphere(at: (0, 2, 0), r: 0.3)\nboth = blend(a, b, c)")
        .unwrap();
    let r = engine.eval("a = sphere(r: 0.2)").unwrap();
    assert_eq!((r.id, r.changed.as_slice()), (3, &["a".to_string()][..]));

    let back = engine.revert(1).unwrap();
    assert_eq!(back.id, 4, "going back is a new revision");
    assert_eq!(back.parts, ["a", "b", "both"]);
    assert_eq!(back.scene, engine.revision(1).unwrap().scene);
    assert_eq!(engine.revisions().len(), 4);
    // And going back can be undone.
    assert_eq!(engine.revert(3).unwrap().parts, ["a", "b", "both", "c"]);

    let errors = engine.revert(9).unwrap_err();
    assert_eq!(errors[0].message, "revision 9 does not exist");
    assert_eq!(errors[0].help.as_deref(), Some("revisions go from 1 to 5"));
    assert_eq!(engine.revisions().len(), 5);
}

#[test]
fn changes_between_revisions_are_by_part() {
    use barro_core::Changes;
    let mut engine = Engine::new();
    let first = engine.eval(SCENE).unwrap();
    engine
        .eval("c = sphere(at: (0, 2, 0), r: 0.3)\nboth = blend(a, b, c)")
        .unwrap();
    let last = engine.eval("remove(both, a)\nd = blend(b, c)").unwrap();

    let changes = Changes::between(&first, &last);
    assert_eq!(changes.added, ["c", "d"]);
    assert_eq!(changes.removed, ["a", "both"]);
    assert!(changes.redefined.is_empty());

    let second = engine.revision(2).unwrap().clone();
    assert_eq!(Changes::between(&first, &second).redefined, ["both"]);
    assert!(Changes::between(&first, &first).is_empty());
    // Rewriting a part with other spacing is not a change.
    let same = engine
        .eval("b   =   sphere( at: (0.45, 0.1, 0), r: 0.5 )")
        .unwrap();
    assert!(
        Changes::between(&last, &same).is_empty(),
        "{:?}",
        Changes::between(&last, &same)
    );
}

#[test]
fn a_target_line_says_what_the_scene_is_for_and_stays_with_it() {
    let mut engine = Engine::new();
    let r1 = engine.eval(SCENE).unwrap();
    assert_eq!(r1.target, Target::Print);
    assert!(!r1.scene.contains("target"), "the default is not written");

    // The line alone changes the scene, and later evals keep it.
    let r2 = engine.eval("target display").unwrap();
    assert_eq!((r2.target, r2.parts.len()), (Target::Display, 3));
    assert!(r2.scene.starts_with("target display\na = "), "{}", r2.scene);
    let r3 = engine
        .eval("b = sphere(at: (0.45, 0.1, 0), r: 0.7)")
        .unwrap();
    assert_eq!(r3.target, Target::Display);

    // The scene text carries it to another engine, and back through history.
    let mut other = Engine::new();
    assert_eq!(other.load(&r3.scene).unwrap().target, Target::Display);
    assert_eq!(engine.revert(1).unwrap().target, Target::Print);
    assert_eq!(
        engine.eval("target display\ntarget print").unwrap().target,
        Target::Print
    );

    // A file opened without the line is a piece to print again.
    engine.eval("target display").unwrap();
    assert_eq!(
        engine.load("only = sphere(r: 1)").unwrap().target,
        Target::Print
    );

    // An unknown word changes nothing and says which ones exist.
    let errors = engine.eval("target game\nonly = sphere(r: 2)").unwrap_err();
    assert!(errors[0].message.contains("unknown target `game`"));
    assert!(errors[0]
        .help
        .as_deref()
        .unwrap()
        .contains("target display"));
    assert_eq!(engine.current().unwrap().target, Target::Print);

    // `target` can still name a part.
    let named = engine.eval("target = sphere(r: 1)").unwrap();
    assert!(named.parts.contains(&"target".to_string()));
}

/// Reads any file as a ball as tall as asked.
struct Balls;

impl barro_core::Meshes for Balls {
    fn load(
        &self,
        file: &str,
        placing: &barro_core::Placing,
    ) -> Result<barro_core::LoadedMesh, String> {
        use barro_sdf::{sample_grid, Field, Node, Program, Vec3};
        let radius = 0.5 * placing.height.unwrap_or(2.0);
        let ball = Program::compile(&Node::sphere(Vec3::ZERO, radius, 0));
        let cell = 2.0 * radius / 48.0;
        let side = 61usize;
        let origin = Vec3A::splat(-0.5 * (side - 1) as f32 * cell);
        let values = sample_grid(&ball, origin, cell, [side; 3], f32::INFINITY);
        let field = Field::new(origin.into(), cell, [side as u32; 3], values);
        Ok(barro_core::LoadedMesh::new(
            std::sync::Arc::new(field),
            file.to_string(),
            84,
            "01234567".to_string(),
            12,
            1000.0,
            Vec3::Z,
            [2.0 * radius; 3],
            Vec::new(),
        ))
    }
}

#[test]
fn a_mesh_is_shown_with_the_model_and_is_not_the_model() {
    let mut engine = Engine::with_meshes(std::sync::Arc::new(Balls));
    let only = engine.eval("body = mesh(\"body.stl\", height: 2)").unwrap();
    assert!(only.program.is_none() && only.roots.is_empty());
    assert_eq!(only.references, ["body"]);
    assert_eq!(only.meshes[0].part, "body");
    // There is something to look at, and nothing to export.
    let shown = only.shown_of(None).unwrap();
    assert!(shown.eval(Vec3A::Y) < -0.8, "it stands on the ground");
    let nothing = only.program_of(None).unwrap_err();
    assert!(
        nothing.message.contains("a reference and no model"),
        "{}",
        nothing.message
    );

    let hat = engine.eval("hat = sphere(at: body.top, r: 0.3)").unwrap();
    assert_eq!(
        (hat.roots.as_slice(), hat.references.as_slice()),
        (&["hat".to_string()][..], &["body".to_string()][..])
    );
    let (model, shown) = (hat.program.clone().unwrap(), hat.shown_of(None).unwrap());
    let (inside_body, inside_hat) = (Vec3A::Y, Vec3A::new(0.0, 2.1, 0.0));
    assert!(model.eval(inside_body) > 0.0 && model.eval(inside_hat) < 0.0);
    assert!(shown.eval(inside_body) < 0.0 && shown.eval(inside_hat) < 0.0);
    assert!(shown.has_field() && !model.has_field());
    // The mesh alone can still be asked for by name.
    assert!(hat.program_of(Some("body")).unwrap().eval(inside_body) < 0.0);

    // An engine that reads no file says so.
    let errors = Engine::new().eval("body = mesh(\"body.stl\")").unwrap_err();
    assert!(errors[0].message.contains("no file can be read here"));
}
