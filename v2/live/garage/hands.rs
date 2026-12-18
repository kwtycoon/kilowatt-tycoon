//! First-person service gloves. Both wrists use the same moving contact
//! frames as the hardware. The arm bends below the work, never at the lens.
use super::*;
use crate::live::operators;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
};

#[derive(Component)]
pub(super) struct Hand {
    side: f32,
    fingers: Entity,
    thumb: Entity,
    sleeve: Entity,
    probe: Entity,
}

/// A cut-and-sewn work jacket from a ribbed cuff to the elbow. Local Z is
/// forearm length. Seams, gathered fabric and the two woven bands use a
/// single draw. Vertex colours stay in linear space.
fn sleeve() -> Mesh {
    let mut xyz = vec![];
    let mut normals = vec![];
    let mut colors = vec![];
    let mut indices = vec![];
    let knit = [0.014, 0.021, 0.028, 1.];
    let cloth = [0.029, 0.048, 0.073, 1.];
    let tape = [0.58, 0.65, 0.64, 1.];
    let hem = [0.85, 0.34, 0.041, 1.];
    let rows = [
        (-0.012, 0.034, knit),
        (0.002, 0.038, knit),
        (0.009, 0.040, knit),
        (0.022, 0.041, knit),
        (0.026, 0.049, cloth),
        (0.031, 0.050, cloth),
        (0.034, 0.051, hem),
        (0.038, 0.052, hem),
        (0.039, 0.052, cloth),
        (0.052, 0.049, cloth),
        (0.058, 0.053, cloth),
        (0.071, 0.058, cloth),
        (0.079, 0.056, cloth),
        (0.091, 0.052, cloth),
        (0.102, 0.058, cloth),
        (0.108, 0.059, cloth),
        (0.111, 0.060, knit),
        (0.114, 0.061, knit),
        (0.115, 0.061, tape),
        (0.134, 0.062, tape),
        (0.135, 0.062, knit),
        (0.138, 0.061, knit),
        (0.140, 0.061, cloth),
        (0.153, 0.067, cloth),
        (0.165, 0.063, cloth),
        (0.174, 0.061, cloth),
        (0.194, 0.069, cloth),
        (0.209, 0.067, cloth),
        (0.235, 0.069, cloth),
        (0.257, 0.072, cloth),
        (0.268, 0.071, cloth),
        (0.286, 0.066, cloth),
        (0.295, 0.070, cloth),
        (0.307, 0.073, cloth),
        (0.332, 0.072, cloth),
        (0.352, 0.070, cloth),
        (0.366, 0.072, cloth),
        (0.379, 0.078, cloth),
        (0.398, 0.076, cloth),
        (0.406, 0.074, cloth),
        (0.421, 0.079, cloth),
        (0.46, 0.081, cloth),
        (0.57, 0.087, cloth),
        (0.72, 0.091, cloth),
        (0.88, 0.09, cloth),
        (1.12, 0.095, cloth),
        (1.43, 0.098, cloth),
    ];
    const N: u32 = 48;
    for (i, &(z, r, tint)) in rows.iter().enumerate() {
        let before = rows[i.saturating_sub(1)];
        let after = rows[(i + 1).min(rows.len() - 1)];
        let gradient = (after.1 - before.1) / (after.0 - before.0);
        for j in 0..N {
            let a = j as f32 * std::f32::consts::TAU / N as f32;
            let (y, x) = a.sin_cos();
            let seam = j % 24 == 0;
            let ridge = (z * 92. + a * 3.).sin() * 0.001 + (z * 43. - a * 6.).cos() * 0.0017;
            let rad = r + ridge + if seam { 0.0016 } else { 0. };
            let bend = (z - 0.263_f32).max(0.);
            xyz.push([
                x * rad,
                y * rad - 0.44 * bend,
                z + 0.004 * (a * 2. + z * 23.).sin(),
            ]);
            normals.push(
                vec3(x, y, -gradient + if bend > 0. { 0.44 * y } else { 0. })
                    .normalize()
                    .to_array(),
            );
            let shade = if seam {
                0.63
            } else {
                0.98 + 0.045 * (a * 11. + z * 64.).sin()
            };
            colors.push([tint[0] * shade, tint[1] * shade, tint[2] * shade, 1.]);
            if i > 0 {
                let p = (i as u32 - 1) * N;
                let (a, b) = (p + j, p + (j + 1) % N);
                indices.extend([a, b, b + N, a, b + N, a + N]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, xyz)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

pub(super) fn spawn(
    commands: &mut Commands,
    root: Entity,
    models: &operators::Models,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
) {
    let cuff = meshes.add(sleeve());
    let cloth = mats.add(StandardMaterial {
        perceptual_roughness: 0.87,
        ..default()
    });
    for side in [1., -1.] {
        let mut joint = |node, name: &str| {
            models.glove_part(commands, node, name, (side < 0.).then_some(&mut *meshes))
        };
        let palm = joint(root, "Base");
        let fingers = joint(palm, "Fingers");
        let thumb = joint(palm, "Thumb");
        let probe = models.service_part(commands, palm, "Probe");
        let sleeve = commands
            .spawn((
                ChildOf(root),
                Visibility::Hidden,
                Mesh3d(cuff.clone()),
                MeshMaterial3d(cloth.clone()),
                Pickable::IGNORE,
            ))
            .id();
        commands.entity(palm).insert((
            Hand {
                side,
                fingers,
                thumb,
                probe,
                sleeve,
            },
            Visibility::Hidden,
        ));
    }
}

fn ease(t: f32) -> f32 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

impl Session {
    fn grip(&self) -> Option<Point> {
        let w = self.moving();
        let action = w.last?;
        if w.remaining <= 0. || self.wide || self.incident() || self.travelling() || self.briefing {
            return None;
        }
        match action {
            Action::Remove => Some(Point::Equipment(
                if self.starting_pose().slots[w.head].assembly == Assembly::Original {
                    cabinet::Part::Old(w.head)
                } else {
                    cabinet::Part::Spare(w.head)
                },
            )),
            Action::Startup | Action::LoadTest => Some(Point::Equipment(cabinet::Part::Reader)),
            Action::Barriers => None,
            other => self.spot(ButtonAction::Do(other)),
        }
    }
    pub(super) fn reach(&self, pose: &cabinet::Pose, dir: &panel::Pose) -> Option<Vec3> {
        let point = self.grip()?;
        Some(match point {
            Point::Directory(part) => self.distribution.transform_point(panel::grip(dir, part)),
            _ => self.world(point, pose, dir),
        })
    }
}

pub(super) fn perform(
    garage: Res<Garage>,
    hands: Query<(Entity, &Hand)>,
    mut parts: Query<(&mut Transform, &mut Visibility), Without<Orbit>>,
) {
    let Some(s) = garage.active.as_ref() else {
        return;
    };
    let w = s.moving();
    let action = w.last;
    let tester = matches!(action, Some(Action::Startup | Action::LoadTest));
    let voltage = w.measuring();
    let hatch = voltage.filter(|m| {
        matches!(
            m.stage(),
            voltage::Stage::OpenHatch | voltage::Stage::CloseHatch
        )
    });
    let (pose, d) = s.poses();
    let grip = s.reach(&pose, &d);
    let progress = w.progress();
    let swap = matches!(
        action,
        Some(Action::ReplaceModule(_) | Action::ReplaceFilter)
    );
    let tapping = matches!(action, Some(Action::KnockFilter(_)));
    let weight = if let Some(hatch) = hatch {
        let t = hatch.fraction();
        ease(t / 0.16) * ease((1. - t) / 0.18)
    } else if tapping {
        ease(progress / 0.25) * ease((0.81 - progress) / 0.54)
    } else if swap {
        ease(progress / 0.11) * ease((1. - progress) / 0.11)
    } else {
        ease(progress / 0.23) * ease((1. - progress) / 0.22)
    };
    let both = swap
        || matches!(
            action,
            Some(
                Action::Fit
                    | Action::FitProud
                    | Action::Seat
                    | Action::Refit
                    | Action::Remove
                    | Action::Shield
            )
        );
    let base = if action == Some(Action::Check) || s.behind() {
        s.bay
            .mul_transform(Transform::from_rotation(Quat::from_rotation_y(
                std::f32::consts::PI,
            )))
    } else if w.location == Location::Bay {
        s.bay
    } else {
        s.distribution
    };
    for (id, h) in &hands {
        let side = h.side;
        let left = hatch.is_some()
            || matches!(action, Some(Action::KnockFilter(0)))
            || w.head == 0 && matches!(action, Some(Action::Retainer | Action::Slip));
        let lead = voltage.and_then(|test| panel::kit::lead(s.model, test, side > 0.));
        let Some(grip) = grip.filter(|_| {
            if voltage.is_some() && hatch.is_none() {
                lead.is_some()
            } else {
                both || (side < 0.) == left
            }
        }) else {
            for id in [id, h.sleeve] {
                if let Ok((_, mut v)) = parts.get_mut(id) {
                    *v = Visibility::Hidden;
                }
            }
            continue;
        };
        let pitch = if tester {
            0.
        } else if both {
            0.37
        } else {
            0.47
        };
        let turn = if tester {
            0.
        } else {
            side * if both { 0.37 } else { 0.46 }
        };
        let twist = match action {
            Some(Action::Retainer | Action::Slip) => {
                -1.12 * pose.retainers[w.head] * if w.head == 0 { 1. } else { -1. }
            }
            Some(Action::Door | Action::ContinueLive) => -0.86 * (pose.door / 0.15).clamp(0., 1.),
            Some(Action::Switch | Action::ModuleSwitch(_)) => -0.31,
            Some(Action::Drawer(_)) => 0.18,
            _ if both => -side * 0.18,
            _ => 0.,
        };
        let q = base.rotation
            * Quat::from_euler(EulerRot::YXZ, turn, pitch + 0.36 * (1. - weight), twist);
        let width = if action == Some(Action::ReplaceFilter) {
            if s.model == 2 { 0.143 } else { 0.207 }
        } else if swap {
            0.04
        } else if action == Some(Action::Shield) {
            if s.model == 1 { 0.081 } else { 0.144 }
        } else {
            if s.model == 1 { 0.031 } else { 0.057 }
        };
        let offset = if tapping {
            vec3(0., 0.029, 0.028)
        } else if both {
            vec3(side * width, -0.009, 0.032)
        } else if tester {
            vec3(0., -0.088, 0.077)
        } else {
            vec3(0., 0., 0.034)
        };
        // Lower the hands below the work as fingers relax. They travel
        // with the part after contact and release before leaving the frame.
        let approach = if tapping {
            vec3(side * 0.12, 0.085, 0.37)
        } else {
            vec3(side * 0.165, -0.57, 0.315)
        } * (1. - weight);
        let pos = grip + base.rotation * (offset + approach);
        let (wrist, weight) = if let Some(lead) = lead {
            // The glove grips the insulated barrel behind the finger stop.
            let pos = grip + base.rotation * lead.transform_point(Vec3::Z * 0.138);
            let q =
                base.rotation * lead.rotation * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
            (Transform::from_translation(pos).with_rotation(q), 1.)
        } else {
            (Transform::from_translation(pos).with_rotation(q), weight)
        };
        let mut part = |id, transform, show| {
            if let Ok((mut xf, mut v)) = parts.get_mut(id) {
                *xf = transform;
                *v = if show {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
        };
        part(id, wrist, true);
        part(
            h.fingers,
            Transform::from_xyz(side * 0.033, 0., -0.005)
                .with_rotation(Quat::from_rotation_y(-side * 0.93 * (1. - weight))),
            true,
        );
        let thumb = if lead.is_some() {
            Quat::from_rotation_z(side * 0.25) * Quat::from_rotation_x(-0.62)
        } else {
            Quat::from_rotation_z(-side * 0.58 * (1. - weight))
        };
        part(
            h.thumb,
            Transform::from_xyz(side * 0.036, 0.030, 0.043).with_rotation(thumb),
            true,
        );
        part(h.probe, Transform::IDENTITY, tester);
        let a = wrist.transform_point(vec3(side * 0.045, -0.004, 0.111));
        let forearm = base.rotation
            * Quat::from_euler(
                EulerRot::YXZ,
                side * 0.59,
                if tester { 0.70 } else { 0.81 },
                0.,
            );
        part(
            h.sleeve,
            Transform::from_translation(a).with_rotation(forearm),
            true,
        );
    }
}
