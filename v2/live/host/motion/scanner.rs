//! The inspector's service reader occupies his original cylindrical grip.
//! Each finish is a single draw, including the cooling fins and knurling.
use super::*;
use std::f32::consts::FRAC_PI_2;

fn group(parts: &mut Vec<Mesh>) -> Mesh {
    let mut mesh = parts.pop().expect("reader geometry");
    for p in parts.drain(..) {
        mesh.merge(&p).expect("matching reader sections");
    }
    mesh
}

pub(super) fn spawn(
    commands: &mut Commands,
    wrist: Entity,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Entity {
    let body = |p: Vec3, size: Vec3| {
        Mesh::from(Cuboid::from_size(size)).transformed_by(Transform::from_translation(p))
    };
    let round = |p: Vec3, r: f32, d: f32, horizontal: bool| {
        let rotation = if horizontal {
            Quat::from_rotation_x(FRAC_PI_2)
        } else {
            Quat::IDENTITY
        };
        Mesh::from(Cylinder::new(r, d))
            .transformed_by(Transform::from_translation(p).with_rotation(rotation))
    };
    let mut carbon = vec![
        round(Vec3::ZERO, 0.038, 0.156, false),
        round(vec3(0., -0.079, 0.), 0.041, 0.018, false),
        round(vec3(0., 0.086, 0.006), 0.043, 0.122, true),
        round(vec3(0., 0.086, 0.069), 0.036, 0.017, true),
        body(vec3(0., 0.081, -0.053), vec3(0.067, 0.059, 0.016)),
    ];
    for i in 0..4 {
        carbon.push(round(
            vec3(0., 0.086, 0.027 + 0.008 * i as f32),
            0.045,
            0.004,
            true,
        ));
    }
    let mut yellow = vec![
        round(vec3(0., 0.086, -0.011), 0.046, 0.074, true),
        round(vec3(0., -0.070, 0.), 0.040, 0.009, false),
        round(vec3(0., 0.086, 0.062), 0.045, 0.011, true),
    ];
    let mut lens = vec![
        body(vec3(0., 0.084, -0.062), vec3(0.051, 0.035, 0.003)),
        round(vec3(0., 0.086, 0.078), 0.022, 0.005, true),
    ];
    let mut root = commands.spawn((
        Name::new("Service reader"),
        ChildOf(wrist),
        Transform::from_xyz(0.034, 0.051, 0.102),
        Visibility::Hidden,
    ));
    root.with_children(|p| {
        for (parts, color, illuminated) in [
            (&mut carbon, 0x1b2632, false),
            (&mut yellow, 0xf6a429, false),
            (&mut lens, 0x7ce8cf, true),
        ] {
            let base = crate::live::lot::color(color);
            let mat = materials.add(StandardMaterial {
                base_color: base,
                perceptual_roughness: 0.32,
                metallic: 0.21,
                emissive: base.to_linear() * if illuminated { 2.6 } else { 0. },
                ..default()
            });
            p.spawn((
                Mesh3d(meshes.add(group(parts))),
                MeshMaterial3d(mat),
                Pickable::IGNORE,
            ));
        }
    });
    root.id()
}
