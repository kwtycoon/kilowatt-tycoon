//! Doc’s performance and costume for the work order short.
use super::*;

pub(super) fn block_doc(
    take: Option<Res<work_order::Take>>,
    mut hosts: Query<(&mut Transform, &mut Action, &mut Visibility), With<Host>>,
) {
    let Some(take) = take.filter(|c| c.tick > 0) else {
        return;
    };
    for (mut at, mut action, mut visible) in &mut hosts {
        *visible = if take.time() < 3.93 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        let (pose, walking) = take.doc();
        *at = pose;
        *action = if walking { Action::Walk } else { Action::Idle };
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn direct_doc(
    mut commands: Commands,
    take: Option<Res<work_order::Take>>,
    host: Query<&Rig, With<Host>>,
    mut joints: Joints,
    mut costume: Local<Option<Costume>>,
    parts: Query<&Children>,
    cloth: Query<&MeshMaterial3d<StandardMaterial>>,
    files: Res<Assets<bevy::gltf::Gltf>>,
    surfaces: Res<crate::live::models::Surfaces>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    use work_order::ramp;
    let Some(take) = take.filter(|c| c.tick > 0) else {
        return;
    };
    let Ok(rig) = host.single() else { return };
    let t = take.time();
    let head = &mut *joints.get_mut(rig.head).unwrap();
    let line = (ramp(t, 4.83, 5.07) - ramp(t, 7.67, 7.98))
        + (ramp(t, 12.13, 12.35) - ramp(t, 14.73, 14.98));
    let check = ramp(t, 11.85, 12.29) - ramp(t, 12.38, 12.77);
    let deadpan = ramp(t, 12.41, 12.84);
    head.rotation = Quat::from_euler(
        EulerRot::YXZ,
        -0.23 * (ramp(t, 4., 4.8) - ramp(t, 5.69, 6.21)) + 0.22 * check - 0.04 * deadpan,
        0.027 * line * (t * 17.).sin() + 0.201 * check + 0.12 * deadpan
            - 0.09 * (ramp(t, 7.11, 7.58) - ramp(t, 7.94, 8.53)),
        0.08 * (ramp(t, 5.5, 6.21) - ramp(t, 8.04, 8.43)) - 0.05 * deadpan,
    );
    let meter = ramp(t, 5.23, 5.83) - ramp(t, 7.89, 8.61);
    joints.get_mut(rig.arms[0]).unwrap().rotation = Quat::from_rotation_x(-0.32 * meter);
    let lift = ramp(t, 11.90, 12.48);
    let mut arm = joints.get_mut(rig.arms[1]).unwrap();
    arm.rotation = Quat::from_rotation_z(0.09 * lift) * Quat::from_rotation_x(-1.30 * lift);
    let costume = costume.get_or_insert_with(|| {
        let mut glove = vec![];
        for (_, file) in files.iter() {
            for (name, id) in &file.named_materials {
                let id = surfaces.get(id);
                if name.as_ref() == "Doc / Field coat"
                    && let Some(mut m) = mats.get_mut(id)
                {
                    m.base_color = Color::srgb(0.78, 0.60, 0.39);
                }
                if matches!(
                    name.as_ref(),
                    "Doc / Waxed umber"
                        | "Doc / Kipskin"
                        | "Doc / Graphite rubber"
                        | "Doc / Waxed thread"
                ) {
                    for child in parts.get(rig.arms[1]).unwrap().iter() {
                        if cloth.get(child).is_ok_and(|m| m.0 == *id) {
                            glove.push(child);
                        }
                    }
                }
            }
        }
        let belt = mats.add(StandardMaterial {
            base_color: Color::srgb(0.54, 0.36, 0.218),
            perceptual_roughness: 0.68,
            ..default()
        });
        let brass = mats.add(StandardMaterial {
            base_color: Color::srgb(0.40, 0.285, 0.145),
            metallic: 0.63,
            ..default()
        });
        commands.spawn((
            ChildOf(rig.chest),
            Mesh3d(meshes.add(Cylinder::new(1., 0.049))),
            MeshMaterial3d(belt),
            Transform::from_xyz(0., -0.003, 0.).with_scale(vec3(0.187, 1., 0.151)),
        ));
        commands.spawn((
            ChildOf(rig.chest),
            Mesh3d(meshes.add(Cuboid::new(0.071, 0.056, 0.012))),
            MeshMaterial3d(brass.clone()),
            Transform::from_xyz(-0.013, -0.003, 0.152),
        ));
        for side in [-1., 1.] {
            for y in [0.064, 0.147, 0.23] {
                commands.spawn((
                    ChildOf(rig.chest),
                    Mesh3d(meshes.add(Cylinder::new(0.011, 0.008))),
                    MeshMaterial3d(brass.clone()),
                    Transform::from_xyz(side * 0.070, y, 0.133)
                        .with_rotation(Quat::from_rotation_x(1.57)),
                ));
            }
        }
        let mouth = commands
            .spawn((
                ChildOf(rig.head),
                Mesh3d(meshes.add(Sphere::new(1.))),
                MeshMaterial3d(mats.add(StandardMaterial {
                    base_color: Color::srgb(0.08, 0.022, 0.018),
                    perceptual_roughness: 1.,
                    ..default()
                })),
                Transform::default(),
            ))
            .id();
        let e = work_order::phone(&mut commands, &mut meshes, &mut mats);
        commands.entity(e).insert(ChildOf(rig.arms[1]));
        Costume {
            phone: e,
            glove,
            mouth,
        }
    });
    let sleeve = arm.rotation;
    let pivot = vec3(-0.013, -0.346, 0.143);
    let wrist = body::pivot(pivot, Quat::from_rotation_x(-1.14 * lift));
    for id in &costume.glove {
        *joints.get_mut(*id).unwrap() = wrist;
    }
    // Rounded vowels open the jaw, with complete closures between phrases.
    let open = [
        (4.92, 0.12),
        (5.17, 0.09),
        (5.44, 0.15),
        (6.02, 0.08),
        (6.20, 0.08),
        (6.39, 0.09),
        (6.64, 0.11),
        (6.82, 0.07),
        (6.97, 0.10),
        (7.20, 0.10),
        (7.38, 0.075),
        (7.59, 0.12),
        (12.16, 0.13),
        (12.55, 0.09),
        (12.77, 0.105),
        (13.0, 0.08),
        (13.16, 0.11),
        (13.54, 0.09),
        (13.77, 0.09),
        (13.94, 0.08),
        (14.11, 0.07),
        (14.28, 0.09),
        (14.50, 0.07),
        (14.70, 0.12),
    ]
    .into_iter()
    .map(|(beat, width)| 1. - ramp((t - beat).abs(), 0., width))
    .fold(0.0f32, f32::max);
    commands.entity(costume.mouth).insert(
        Transform::from_xyz(0., 0.056 - 0.004 * open, 0.223).with_scale(vec3(
            0.024 + 0.004 * open,
            0.001 + 0.008 * open,
            0.010 + 0.003 * open,
        )),
    );
    // Pivot the handset in the gloved palm while it leaves the pocket.
    let rot = sleeve.inverse() * Quat::from_euler(EulerRot::YXZ, 0.27, -0.36 * lift, 0.08);
    let palm = wrist.transform_point(vec3(-0.043, -0.416, 0.157));
    let phone =
        Transform::from_translation(palm + rot * vec3(-0.012, 0.018, -0.021)).with_rotation(rot);
    commands.entity(costume.phone).insert((
        phone,
        if t >= 12. {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        },
    ));
}

pub(super) struct Costume {
    phone: Entity,
    glove: Vec<Entity>,
    mouth: Entity,
}
