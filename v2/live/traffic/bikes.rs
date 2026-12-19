//! Shared GLB primitives for the two-wheelers. Source models +Z forward,
//! traffic -Z forward. Keep the steering column separate from the rotating
//! hubs so the fork, handlebar, mirror and brake caliper turn as a unit.
use super::vehicle::{self, Lens, Wheel};
use bevy::{
    ecs::system::SystemParam,
    gltf::{Gltf, GltfMesh, GltfNode},
    light::NotShadowCaster,
    prelude::*,
};
use kilowatt_tycoon::components::VehicleType;
use std::{collections::HashMap, f32::consts::PI};

#[derive(Component)]
pub(in crate::live) struct Fork;

/// The authored stand is folded under the frame and points aft at rest.
/// Its inclined hinge brings the shoe out to the left as the foot comes
/// off the peg. Boarding runs the same sweep backwards before departure.
pub(super) fn stand_rotation(kind: VehicleType, board: f32) -> Quat {
    let (axis, swing) = match kind {
        VehicleType::Scooter => (vec3(0.899393, -0.437140, 0.), 1.25),
        VehicleType::Motorcycle => (vec3(0.701679, -0.712493, 0.), 0.72),
        _ => unreachable!(),
    };
    let t = ((board - 0.035) / (0.247 - 0.035)).clamp(0., 1.);
    Quat::from_axis_angle(axis.normalize(), swing * t * t * (3. - 2. * t))
}

#[derive(Resource)]
pub(super) struct Library {
    files: [Handle<Gltf>; 2],
    ready: [bool; 2],
    flashers: HashMap<AssetId<Mesh>, [Handle<Mesh>; 2]>,
    front: Handle<StandardMaterial>,
    rear: Handle<StandardMaterial>,
}

impl FromWorld for Library {
    fn from_world(world: &mut World) -> Self {
        let server = world.resource::<AssetServer>();
        let files = ["scooter", "street-motorcycle"]
            .map(|name| server.load(format!("kw://v2/art/vehicles/{name}.glb")));
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let mut lamp = |rgb| {
            materials.add(StandardMaterial {
                emissive: rgb,
                perceptual_roughness: 0.16,
                ..default()
            })
        };
        Self {
            files,
            ready: [false; 2],
            flashers: default(),
            front: lamp(LinearRgba::rgb(9., 10.5, 13.)),
            rear: lamp(LinearRgba::rgb(18., 0.13, 0.03)),
        }
    }
}

// Individual islands on the verified GLBs, indexed by triangle within each
// material. The end cans share steel/bolt primitives with the axle, frame
// and foot pegs. Preserve the latter, including the original chain drive.
pub(super) fn exhaust_faces(
    motorcycle: bool,
    group: &str,
    material: &str,
) -> Option<std::ops::Range<usize>> {
    match (motorcycle, group, material) {
        (true, "Body", "Alloy_Black") => Some(416..1088),
        (true, "Body", "Steel") => Some(880..1231),
        (true, "Body", "Bolt") => Some(1987..2563),
        (true, "Body", "Dark") => Some(298..382),
        (false, "Swingarm", "Steel") => Some(112..463),
        (false, "Swingarm", "Bolt") => Some(559..1135),
        (false, "Swingarm", "Dark") => Some(440..524),
        _ => None,
    }
}

pub(super) fn prepare(
    mut library: ResMut<Library>,
    server: Res<AssetServer>,
    surfaces: Res<crate::live::models::Surfaces>,
    files: Res<Assets<Gltf>>,
    primitives: Res<Assets<GltfMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for index in 0..2 {
        let file = &library.files[index];
        if library.ready[index] || !server.is_loaded_with_dependencies(file.id()) {
            continue;
        }
        let file = files.get(file).expect("loaded bike");
        vehicle::finish_body(
            4 + index,
            file,
            &server,
            &surfaces,
            &primitives,
            &mut meshes,
            &mut materials,
        );
        // Front indicators on the fork have a different parent from the
        // tail signals. Use the existing lamp lenses on each side of both.
        let amber = &file.named_materials["Lamp_Amber"];
        for group in &file.meshes {
            let group = primitives.get(group).unwrap();
            for primitive in &group.primitives {
                if primitive.material.as_ref() != Some(amber) {
                    let Some((material, _)) = file
                        .named_materials
                        .iter()
                        .find(|(_, h)| Some(*h) == primitive.material.as_ref())
                    else {
                        continue;
                    };
                    if let Some(range) = exhaust_faces(index == 1, &group.name, material.as_ref()) {
                        let mut mesh = meshes.get_mut(&primitive.mesh).unwrap();
                        let mut retained: Vec<_> =
                            mesh.indices().unwrap().iter().map(|v| v as u32).collect();
                        retained.drain(3 * range.start..3 * range.end);
                        mesh.insert_indices(bevy::mesh::Indices::U32(retained));
                    }
                    continue;
                }
                let source = meshes.get(&primitive.mesh).unwrap();
                let pos = source
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                let indices: Vec<_> = source.indices().unwrap().iter().collect();
                let halves = [-1., 1.].map(|side| {
                    let mut half = source.clone();
                    // The authored +X side is -X in traffic coordinates.
                    let selected = indices
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .filter(|face| pos[face[0]][0] * side < 0.)
                        .flat_map(|face| face.iter().map(|&i| i as u32))
                        .collect();
                    half.insert_indices(bevy::mesh::Indices::U32(selected));
                    half
                });
                library
                    .flashers
                    .insert(primitive.mesh.id(), halves.map(|half| meshes.add(half)));
            }
        }
        library.ready[index] = true;
    }
}

#[derive(SystemParam)]
pub(super) struct Models<'w> {
    surfaces: Res<'w, crate::live::models::Surfaces>,
    library: Res<'w, Library>,
    files: Res<'w, Assets<Gltf>>,
    nodes: Res<'w, Assets<GltfNode>>,
    meshes: Res<'w, Assets<GltfMesh>>,
}

impl Models<'_> {
    pub(super) fn ready(&self, kind: VehicleType) -> bool {
        let i = match kind {
            VehicleType::Scooter => 0,
            VehicleType::Motorcycle => 1,
            _ => return true,
        };
        self.library.ready[i]
    }

    pub(super) fn spawn(
        &self,
        parent: &mut ChildSpawnerCommands,
        kind: VehicleType,
        paint: Option<&Handle<StandardMaterial>>,
    ) {
        let i = usize::from(kind == VehicleType::Motorcycle);
        let file = self.files.get(&self.library.files[i]).expect("loaded bike");
        let node = |name: &str| {
            self.nodes
                .get(&file.named_nodes[name])
                .expect("loaded bike node")
        };
        let basis = Transform::from_rotation(Quat::from_rotation_y(PI));
        let body = basis.mul_transform(node("Body").transform);
        let swing = body.mul_transform(node("Swingarm").transform);
        let fork = body.mul_transform(node("Fork").transform);
        let wheel_back = swing.mul_transform(node("Wheel_Rear").transform);
        let wheel_front = fork.mul_transform(node("Wheel_Front").transform);
        let draw = |parts: &mut ChildSpawnerCommands, name: &str, pose: Transform| {
            let mesh = self.meshes.get(node(name).mesh.as_ref().unwrap()).unwrap();
            for primitive in &mesh.primitives {
                let Some(source) = primitive.material.as_ref() else {
                    continue;
                };
                let label = file
                    .named_materials
                    .iter()
                    .find(|(_, h)| *h == source)
                    .map_or("", |(label, _)| label.as_ref());
                if matches!(label, "Exhaust" | "Steel_Brushed")
                    || (kind == VehicleType::Scooter
                        && name == "Swingarm"
                        && label == "Alloy_Black")
                {
                    continue;
                }
                let source = self.surfaces.get(source);
                let material = match label {
                    "Paint_Mint" | "Paint_Orange" => paint.unwrap_or(source),
                    "Lamp_LED" | "Bulb" => &self.library.front,
                    "Lamp_Red" => &self.library.rear,
                    _ => source,
                };
                if let Some(pair) = self.library.flashers.get(&primitive.mesh.id()) {
                    for (side, mesh) in [-1, 1].into_iter().zip(pair) {
                        parts.spawn((
                            Lens::Indicator(side),
                            Mesh3d(mesh.clone()),
                            MeshMaterial3d(material.clone()),
                            pose,
                            Pickable::IGNORE,
                        ));
                    }
                    continue;
                }
                let mut part = parts.spawn((
                    Mesh3d(primitive.mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    pose,
                    Pickable::IGNORE,
                ));
                if label == "Lens" {
                    part.insert(NotShadowCaster);
                } else if label == "Lamp_Red" {
                    part.insert(Lens::Brake);
                }
            }
        };
        draw(parent, "Body", body);
        draw(parent, "Swingarm", swing);
        let stand = body.mul_transform(node("Side_Stand").transform);
        parent
            .spawn((
                super::access::Motion::Stand(stand, kind),
                stand,
                Visibility::Inherited,
            ))
            .with_children(|parts| draw(parts, "Side_Stand", Transform::IDENTITY));
        let hub = |parts: &mut ChildSpawnerCommands, name: &str, pose: Transform, radius| {
            parts
                .spawn((
                    Transform::from_translation(pose.translation),
                    Visibility::Inherited,
                    Wheel {
                        front: name == "Wheel_Front",
                        radius,
                    },
                ))
                .with_children(|w| {
                    draw(
                        w,
                        name,
                        Transform {
                            translation: Vec3::ZERO,
                            ..pose
                        },
                    )
                });
        };
        hub(parent, "Wheel_Rear", wheel_back, wheel_back.translation.y);
        // Steer about the original fork pivot, preserving the rake baked
        // into both mating nodes. Only the wheel spins around its axle.
        parent
            .spawn((
                Fork,
                Transform::from_translation(fork.translation),
                Visibility::Inherited,
            ))
            .with_children(|p| {
                draw(
                    p,
                    "Fork",
                    Transform {
                        translation: Vec3::ZERO,
                        ..fork
                    },
                );
                hub(
                    p,
                    "Wheel_Front",
                    Transform {
                        translation: wheel_front.translation - fork.translation,
                        ..wheel_front
                    },
                    wheel_front.translation.y,
                );
            });
    }
}

#[cfg(test)]
mod tests {
    use super::super::{access::Motion, vehicle::tests::inspect_mesh};
    use super::*;

    #[test]
    fn silencer_cuts_stay_inside_the_right_hand_exhaust_canister() {
        for (bike, node, min, max, total) in [
            (
                "scooter",
                "Swingarm",
                vec3(0.084, 0.14, 0.44),
                vec3(0.181, 0.329, 0.85),
                1011,
            ),
            (
                "street-motorcycle",
                "Body",
                vec3(0.107, 0.199, 0.28),
                vec3(0.244, 0.383, 0.572),
                1683,
            ),
        ] {
            let mut removed = vec![];
            let pivot = inspect_mesh(bike, node, |material, points, indices| {
                if let Some(range) = exhaust_faces(bike == "street-motorcycle", node, material) {
                    removed.extend(
                        indices[3 * range.start..3 * range.end]
                            .iter()
                            .map(|&i| points[i]),
                    );
                }
            });
            assert_eq!(removed.len(), total * 3);
            for vertex in removed {
                let p = pivot + vertex;
                assert!(p.cmpge(min).all() && p.cmple(max).all(), "{bike} at {p:?}");
            }
        }
    }

    #[test]
    fn authored_stands_reach_pavement_before_the_rider_steps_away() {
        for (kind, model) in [
            (VehicleType::Scooter, "scooter"),
            (VehicleType::Motorcycle, "street-motorcycle"),
        ] {
            let mut frame = vec![];
            let pivot = inspect_mesh(model, "Side_Stand", |_, points, _| {
                frame.extend_from_slice(points);
            });
            let rest = Transform::from_translation(pivot);
            let joint = Motion::Stand(rest, kind);
            assert_eq!(joint.pose(0.), rest);
            assert_eq!(joint.pose(0.25), joint.pose(1.));
            for step in 0..=48 {
                let pose = joint.pose(step as f32 / 160.);
                assert_eq!(pose.translation, pivot);
                let mut low = f32::INFINITY;
                for &vertex in &frame {
                    let p = pose.transform_point(vertex);
                    // The rider's planted left boot spans x = -.391 ± .060.
                    assert!(p.x > -0.331 && p.y >= 0., "{kind:?} contact at {p:?}");
                    low = low.min(p.y);
                }
                if step == 0 {
                    assert!(low > 0.1);
                } else if step >= 40 {
                    assert!(low < 0.003, "{kind:?} stand floats by {low} m");
                }
            }
        }
    }
}
