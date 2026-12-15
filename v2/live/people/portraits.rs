//! Native visual acceptance shots with the regular station renderer, body
//! palettes, handhelds and animation paths. Never runs during a player visit.
use super::*;
use crate::live::{Orbit, photo, record::Recording, verify};
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use std::path::PathBuf;

pub(in crate::live) fn install(app: &mut App) {
    app.add_systems(
        Update,
        stage.before(photo::toggle).run_if(verify::capturing),
    );
}

#[derive(Default)]
struct Study {
    frame: usize,
    group: Vec<Subject>,
    row: Option<usize>,
    attempts: usize,
}

use Role::{Customer as Driver, Technician as Tech};
const GROUPS: [(&str, [Role; 4]); 6] = [
    ("drivers", [Driver(0), Driver(1), Driver(2), Driver(3)]),
    ("visitors", [Driver(9), Driver(8), Driver(10), Driver(11)]),
    (
        "street",
        [
            Driver(12),
            Driver(cast::GUITAR),
            Driver(cast::SKATER),
            Driver(13),
        ],
    ),
    (
        "crew",
        [
            Role::Robber(RobberVariant::Black),
            Tech(TechnicianGender::Female),
            Tech(TechnicianGender::Male),
            Role::Hacker(HackerVariant::Green),
        ],
    ),
    (
        "shifts",
        [Driver(18), Driver(19), Driver(20), Driver(cast::FIRE)],
    ),
    (
        "kits",
        [
            Role::Robber(RobberVariant::Pink),
            Driver(14),
            Role::Hacker(HackerVariant::Purple),
            Driver(15),
        ],
    ),
];
const HOLD: usize = 16;
const ROW: usize = 3 * HOLD;

// Keep the same skinned entities throughout a take. The portraits use the
// actual animation clocks, footwear support points and hand contacts.
struct Subject {
    role: Role,
    skin: rig::Skin,
    shadow: [Entity; 2],
    prop: Option<Entity>,
}

impl Subject {
    fn clear(self, commands: &mut Commands) {
        for id in self
            .skin
            .joints
            .into_iter()
            .chain(self.shadow)
            .chain(self.prop)
            .chain([self.skin.body])
        {
            commands.entity(id).despawn();
        }
    }

    fn sample(&self, commands: &mut Commands, k: usize, take: Take) -> [Vec3; 3] {
        let role = self.role;
        let skin = &self.skin;
        let angles = [0.52, -0.23, 0.19, -0.43];
        let turn = Quat::from_rotation_y(BEARING);
        let walking = matches!(role, Driver(cast::GUITAR | cast::SKATER));
        let mut offset = vec3((k as f32 - 1.5) * 0.91, 0., [-0.09, 0.07, -0.05, 0.035][k]);
        let mut angle = angles[k];
        let mut travel = 0.26 * k as f32;
        let mut time = [4.32, 6.84, 3.64, 5.12][k];
        if let Some(t) = take.elapsed {
            if walking {
                angle = 0.;
                let distance = t * if k == 2 { 1.17 } else { 1.26 };
                travel += distance;
                offset.z += distance - 2.77;
            } else if take.row == 2 {
                // Leave the tracking camera a clear lane beside the walkers.
                offset.x *= 1.64;
                offset.z -= 1.27;
            }
            time += t;
            if let Driver(look @ (9 | 19)) = role {
                time = 0.12 + 0.11 * look as f32 + t;
            }
        }
        let position = CENTER + turn * offset;
        let root = rig::placed(position, turn * Quat::from_rotation_y(angle));
        let mut motion = Motion::new(position, 0.);
        motion.time = time;
        motion.working = if matches!(role, Tech(_) | Role::Hacker(_)) {
            1.
        } else {
            0.
        };
        let mut pose = motion.solve(role, &skin.bind);
        if let Driver(look) = role
            && walking
        {
            pose.joints = rig::pedestrian(look, skin, travel);
        } else if matches!(role, Tech(_)) {
            // Off the job, check the diagnostic display in the other hand.
            motion.touch = pose.prop.transform_point(vec3(0.022, 0.006, -0.039));
            pose = motion.solve(role, &skin.bind);
        }
        let held = self
            .prop
            .and_then(|_| hands::Held::new(role, &motion, pose.prop, None));
        hands::articulate(&mut pose.joints, &skin.bind, root, None, held);
        for (&id, t) in skin.joints.iter().zip(pose.joints) {
            assert!(t.is_finite());
            commands.entity(id).insert(root.mul_transform(t));
        }
        let feet = rig::shade(role, &pose.joints, root, |_| 0., 0.004);
        for (id, t) in self.shadow.into_iter().zip(feet) {
            commands.entity(id).insert(t);
        }
        if let Some(id) = self.prop {
            commands.entity(id).insert(root.mul_transform(pose.prop));
        }
        [
            root.transform_point(pose.prop.translation),
            root.transform_point(pose.joints[3].translation + vec3(0., 0.006, 0.052)),
            root.translation,
        ]
    }
}

const CENTER: Vec3 = vec3(-1.6, 0., -1.6);
const BEARING: f32 = -1.55;

#[derive(Clone, Copy)]
enum View {
    Group,
    Hands(usize),
    Shoes(usize),
    Stride,
    Walk,
    Drink,
}
#[derive(Clone, Copy)]
struct Take {
    row: usize,
    view: View,
    elapsed: Option<f32>,
    pan: f32,
    expose: bool,
}

impl Take {
    // Each cut settles briefly for the temporal antialiasing pass. During
    // that time neither the walk nor the recording clock advances.
    const CUTS: [(usize, View, usize); 8] = [
        (1, View::Group, 75),
        (1, View::Hands(1), 62),
        (2, View::Stride, 72),
        (2, View::Walk, 70),
        (3, View::Shoes(2), 49),
        (3, View::Hands(3), 62),
        (4, View::Drink, 76),
        (4, View::Group, 72),
    ];

    fn sample(mut frame: usize, film: bool) -> Option<Self> {
        if !film {
            let row = frame / ROW;
            if row >= GROUPS.len() {
                return None;
            }
            let view = match (frame % ROW) / HOLD {
                0 => View::Group,
                1 => View::Hands([2, 1, 0, 1, 3, 2][row]),
                _ => View::Shoes([1, 1, 2, 2, 0, 3][row]),
            };
            return Some(Self {
                row,
                view,
                elapsed: None,
                pan: 0.5,
                expose: frame % HOLD == HOLD - 5,
            });
        }
        const SETTLE: usize = 12;
        let mut age = [0; GROUPS.len()];
        for (row, view, length) in Self::CUTS {
            if frame < length + SETTLE {
                let tick = frame.saturating_sub(SETTLE);
                return Some(Self {
                    row,
                    view,
                    elapsed: Some((age[row] + tick) as f32 / 30.),
                    pan: tick as f32 / (length - 1) as f32,
                    expose: frame >= SETTLE,
                });
            }
            age[row] += length;
            frame -= length + SETTLE;
        }
        None
    }

    fn frame(self, orbit: &mut Orbit, at: [[Vec3; 3]; 4]) -> &'static str {
        let p = self.pan - 0.5;
        let side = Quat::from_rotation_y(BEARING) * Vec3::X;
        let (part, focus, distance, yaw, pitch) = match self.view {
            View::Group => (
                "group",
                CENTER + Vec3::Y * 0.90 + side * p * 0.13,
                3.90 - p * 0.19,
                -0.055 + 0.21 * p,
                0.087,
            ),
            View::Hands(k) => (
                "hands",
                at[k][0],
                0.559 - p * 0.056,
                -0.44 + p * 0.71,
                0.246 - p * 0.08,
            ),
            View::Shoes(k) => (
                "shoes",
                at[k][1],
                0.699 - p * 0.072,
                0.97 + p * 0.38,
                0.336 - p * 0.112,
            ),
            View::Stride => (
                "stride",
                at[2][2] + Vec3::Y * 0.173,
                1.389,
                1.13 - 0.59 * p,
                0.191,
            ),
            View::Walk => (
                "walk",
                (at[1][2] + at[2][2]) * 0.5 + Vec3::Y * 0.91,
                3.93 - p * 0.19,
                0.09 - 0.38 * p,
                0.068,
            ),
            View::Drink => (
                "drink",
                at[1][2] + Vec3::Y * 1.391,
                1.56 + p * 0.11,
                0.302 + 0.42 * p,
                0.079,
            ),
        };
        orbit.focus = focus;
        orbit.yaw = yaw + BEARING;
        orbit.pitch = pitch;
        orbit.distance = distance;
        part
    }
}

#[allow(clippy::too_many_arguments)]
fn stage(
    mut commands: Commands,
    mut study: Local<Study>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut clock: ResMut<GameClock>,
    library: rig::Library,
    shade: Res<rig::Shade>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut orbit: Single<&mut Orbit>,
    mut movie: ResMut<Recording>,
    mut quit: MessageWriter<AppExit>,
) {
    if !library.ready() {
        study.attempts += 1;
        assert!(study.attempts < 360, "a character failed to load");
        return;
    }
    let frame = study.frame;
    study.frame += 1;
    if frame == 0 {
        keys.press(KeyCode::F8);
        clock.game_time = 14.9 * 3600.;
    } else if frame == 1 {
        keys.release(KeyCode::F8);
    }
    let Some(take) = Take::sample(frame, movie.active()) else {
        if movie.complete() {
            if movie.active() {
                assert_eq!(
                    movie.frames(),
                    Take::CUTS.iter().map(|t| t.2).sum::<usize>()
                );
                println!(
                    "Verified the character reel with {} frames.",
                    movie.frames()
                );
            } else {
                println!(
                    "Verified all {} character skins in the live renderer, including hands, footwear and role props.",
                    cast::FILES.len()
                );
            }
            quit.write(AppExit::Success);
        }
        return;
    };
    let (label, cast) = GROUPS[take.row];
    if study.row != Some(take.row) {
        for who in study.group.drain(..) {
            who.clear(&mut commands);
        }
        study.row = Some(take.row);
        let material = materials.add(lot::finish(0xffffff, 0.435, 0.096));
        for role in cast {
            let skin = library
                .spawn(&mut commands, role)
                .expect("full character palette");
            let shadow = std::array::from_fn(|_| shade.spawn(&mut commands));
            let prop = (!matches!(role, Driver(cast::GUITAR | cast::SKATER) | Role::Robber(_)))
                .then(|| {
                    commands
                        .spawn((
                            Mesh3d(meshes.add(geometry(Bone::Prop, role))),
                            MeshMaterial3d(material.clone()),
                            Pickable::IGNORE,
                        ))
                        .id()
                });
            study.group.push(Subject {
                role,
                skin,
                shadow,
                prop,
            });
        }
    }
    let at = std::array::from_fn(|k| study.group[k].sample(&mut commands, k, take));
    let part = take.frame(&mut orbit, at);
    if take.expose {
        if movie.active() {
            movie.frame(&mut commands);
        } else {
            let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures/people");
            std::fs::create_dir_all(&dir).unwrap();
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(dir.join(format!("{label}-{part}.png"))));
        }
    }
}
