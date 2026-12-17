//! Gravel follows a ballistic arc from the *moving* lip at release time,
//! independently of how far the viewer is from the crusher.
use super::*;
use bevy::light::NotShadowCaster;

pub(super) struct Stone {
    cluster: Mesh3d,
    surge: (Mesh3d, MeshMaterial3d<StandardMaterial>),
    finish: MeshMaterial3d<StandardMaterial>,
}
#[derive(Component)]
enum Stream {
    Belt(usize),
    Tip(VehicleType),
    Blade,
}

#[derive(Component)]
pub(super) struct Rock {
    lane: Stream,
    phase: f32,
    scatter: Vec3,
}

impl Stone {
    pub(super) fn new(
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        server: &AssetServer,
    ) -> Self {
        let mut rng = StdRng::seed_from_u64(68431);
        let pebble = |batch: &mut Batch, rng: &mut StdRng, p: Vec3, d: Vec3, rgb: u32| {
            let stone = Sphere::new(1.).mesh().ico(0).unwrap();
            let rotation = Quat::from_euler(
                EulerRot::YXZ,
                rng.random_range(0.0..TAU),
                rng.random_range(-0.4..0.4),
                rng.random_range(-0.55..0.55),
            );
            batch.add(stone, p, d, rotation, rgb);
        };
        let mut cluster = Batch::default();
        for i in -3..=3 {
            let p = vec3(
                rng.random_range(-0.24..0.24),
                i as f32 * 0.116,
                rng.random_range(-0.26..0.26),
            );
            let r = rng.random_range(0.043..0.173);
            let shade = [0x9a6441, 0xc99a6a, 0x814429, 0x786457][rng.random_range(0..4)];
            pebble(
                &mut cluster,
                &mut rng,
                p,
                vec3(r, r * 1.31, r * 0.854),
                shade,
            );
        }
        Self {
            cluster: Mesh3d(meshes.add(cluster.0.unwrap())),
            surge: windrow(meshes, materials, server),
            finish: MeshMaterial3d(materials.add(StandardMaterial {
                perceptual_roughness: 0.97,
                reflectance: 0.12,
                ..default()
            })),
        }
    }
}

pub(super) fn spawn(stone: &Stone, parent: &mut ChildSpawnerCommands) {
    let mut rng = StdRng::seed_from_u64(82);
    for j in 0..=6 {
        let n = if j < 4 { 5 } else { 12 };
        for i in 0..n {
            let lane = if j < 4 {
                Stream::Belt(j)
            } else {
                Stream::Tip([HaulTruck, Excavator, WheelLoader][j - 4])
            };
            let phase = i as f32 / n as f32;
            let scatter = vec3(
                rng.random_range(-1.0..1.),
                rng.random_range(0.49..1.23),
                rng.random_range(-1.0..1.),
            );
            parent.spawn((
                Rock {
                    lane,
                    phase,
                    scatter,
                },
                stone.cluster.clone(),
                stone.finish.clone(),
                Visibility::Hidden,
                NotShadowCaster,
            ));
        }
    }
    parent.spawn((
        Rock {
            lane: Stream::Blade,
            phase: 0.,
            scatter: Vec3::ZERO,
        },
        stone.surge.clone(),
        Visibility::Hidden,
    ));
}

impl Rock {
    fn sample(&self, t: f32) -> Option<Transform> {
        let seed = self.scatter;
        let (p, r, spin) = match self.lane {
            Stream::Belt(i) => {
                let f = (self.phase + t * 1.942).fract();
                let d = 0.971 + 1.773 * f * f;
                let p = plant::STACKS[i] - Vec3::Y * d + seed.with_y(0.) * 0.224;
                (p, 0.946, TAU * f)
            }
            Stream::Tip(kind) => {
                let (start, end, span, w) = match kind {
                    HaulTruck => (12.74, 15.398, 0.574, 1.143),
                    Excavator => (5.26, 5.954, 0.474, 0.432),
                    _ => (10.039, 11.081, 0.319, 0.716),
                };
                let age = (self.phase + (t - start) / span).rem_euclid(1.) * span;
                let origin = t - age;
                if !(start..end).contains(&origin) {
                    return None;
                }
                let lip = at(origin, kind).tool();
                let fall = vec3(
                    w * seed.x,
                    -4.905 * age * age - age,
                    seed.z * 0.275 - age * 0.55,
                );
                (lip + fall, seed.y, age * 7.836)
            }
            Stream::Blade => {
                let pushed = ease(t, 0., 4.2);
                let blade = at(t.min(11.82), Bulldozer).tool();
                let settle = ease(t, 11.82, 13.139);
                let height = (0.46 + 0.64 * pushed - 0.36 * settle) * (1. - ease(t, 20.81, 23.95));
                if height < 0.002 {
                    return None;
                }
                return Some(
                    Transform::from_translation(blade.with_y(0.)).with_scale(vec3(
                        0.511 + pushed * 0.77,
                        height,
                        1.,
                    )),
                );
            }
        };
        Some(
            Transform::from_translation(p)
                .with_rotation(Quat::from_euler(EulerRot::YXZ, seed.x, spin, seed.z))
                .with_scale(Vec3::splat(r)),
        )
    }
}

pub(super) fn move_rock(
    shift: Query<&Shift>,
    mut drops: Query<(&Rock, &mut Transform, &mut Visibility)>,
) {
    let Ok(shift) = shift.single() else {
        return;
    };
    for (rock, mut pos, mut show) in &mut drops {
        if let Some(t) = rock.sample(shift.time) {
            pos.set_if_neq(t);
            show.set_if_neq(Visibility::Inherited);
        } else {
            show.set_if_neq(Visibility::Hidden);
        }
    }
}
