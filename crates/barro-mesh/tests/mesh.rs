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
