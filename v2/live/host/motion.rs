//! Motion for the selected operator on the forecourt. The host steers the
//! root. This pass layers feet, grip and gestures on the shared GLB pose,
//! leaving studio shots and other operators on the original rigid meshes.
use super::*;
use CharacterKind::{Ant, Mallard, Raccoon};
use kilowatt_tycoon::resources::GameClock;

mod body;
mod depot;
mod frostpeak;
mod release;
mod scanner;
mod skin;
#[cfg(not(target_arch = "wasm32"))]
mod spot;

#[derive(Component, Default, Copy, Clone, Debug, Eq, PartialEq)]
pub(in crate::live) enum Action {
    #[default]
    Idle,
    Walk,
    Run,
    Push,
    Repair,
    Observe,
    Guard,
}

impl Action {
    fn moving(self) -> bool {
        matches!(self, Self::Walk | Self::Run | Self::Push)
    }
}

#[derive(Component)]
struct Rig {
    service: release::Glove,
    base: Entity,
    chest: Entity,
    head: Entity,
    arms: [Entity; 2],
    wrists: [Option<(Entity, Vec3)>; 2],
    forearm: Option<Entity>,
    tail: Option<Entity>,
    bones: [[Entity; 3]; 2],
    shadows: Vec<(Entity, Transform)>,
    scanner: Option<(Entity, Vec<Entity>)>,
    frozen: Vec<(Entity, Transform)>,
    cycle: body::Cycle,
}

pub(super) fn install(app: &mut App) {
    depot::install(app);
    frostpeak::install(app);
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::args().any(|arg| arg == "--verify-3d")
        && std::env::args().any(|arg| arg == "--film-work-order")
    {
        app.add_systems(
            PostUpdate,
            spot::block_doc
                .after(super::orders::advance)
                .before(perform),
        );
        app.add_systems(
            PostUpdate,
            spot::direct_doc
                .after(perform)
                .before(TransformSystems::Propagate),
        );
    }
    app.add_systems(
        PostUpdate,
        (skin::bind, perform)
            .chain()
            .after(super::orders::advance)
            .after(crate::live::handling::reset_contact)
            .after(crate::live::operators::RestPose)
            .before(TransformSystems::Propagate),
    );
}

type Joints<'w, 's> = Query<'w, 's, &'static mut Transform, Without<Host>>;

impl Rig {
    fn act(&self, kind: CharacterKind, pose: &body::Body, joints: &mut Joints) {
        let base = pose.pelvis;
        *joints.get_mut(self.base).unwrap() = base;
        for (side, [hip, knee, ankle]) in self.bones.iter().copied().enumerate() {
            *joints.get_mut(hip).unwrap() = pose.bones[side][0];
            *joints.get_mut(knee).unwrap() = pose.bones[side][1];
            *joints.get_mut(ankle).unwrap() = pose.feet[side];
        }
        for &(e, rest) in &self.shadows {
            let side = usize::from(rest.translation.x > 0.);
            let foot = pose.feet[side];
            let above = foot.transform_point(rest.translation);
            let height = rest.translation.y + pose.support[side];
            let shrink = (1. - (above.y - height) * 6.).clamp(0.2, 1.);
            let forward = foot.rotation * rest.rotation * Vec3::Z;
            *joints.get_mut(e).unwrap() = Transform {
                translation: above.with_y(height),
                rotation: Quat::from_rotation_y(forward.x.atan2(forward.z)),
                scale: rest.scale * shrink,
            };
        }

        // operators::pose has just written the breathing/greeting rotations.
        // Layer this frame's motion once and keep its two-hand constraints.
        let layer = |q: &mut Joints, e: Entity, delta: Quat| {
            let mut joint = q.get_mut(e).unwrap();
            joint.rotation = delta * joint.rotation;
            joint.rotation
        };
        let chest = base.rotation * layer(joints, self.chest, pose.chest);
        layer(joints, self.head, pose.head);
        if let Some(tail) = self.tail {
            layer(joints, tail, pose.tail);
        }
        for i in 0..2 {
            let arm = chest * layer(joints, self.arms[i], pose.arm[i]);
            if let Some((id, rest)) = self.wrists[i] {
                let hand = if i == 0 {
                    let frame = body::pivot(body::elbow(kind), pose.elbow);
                    *joints.get_mut(self.forearm.unwrap()).unwrap() = frame;
                    frame
                } else {
                    Transform::IDENTITY
                };
                let mut wrist = joints.get_mut(id).unwrap();
                wrist.translation = hand.transform_point(rest);
                wrist.rotation = if kind == Mallard {
                    // Cancel pitch and roll at the case or cup. The reader,
                    // on the other hand, scans up the cabinet with his wrist.
                    let level = Quat::from_rotation_arc(Vec3::Y, arm.inverse() * Vec3::Y);
                    if i == 0 && pose.scanner {
                        level * Quat::from_rotation_x(pose.elbow.x * 0.43 - 0.14)
                    } else {
                        level
                    }
                } else {
                    hand.rotation * pose.meter * wrist.rotation
                };
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn perform(
    time: Res<Time>,
    clock: Res<GameClock>,
    build: Res<BuildState>,
    floor: Res<super::orders::MapCache>,
    patrol: Res<super::orders::Patrol>,
    garage: Res<crate::live::garage::Garage>,
    mode: Res<ViewMode>,
    state: Res<State<AppState>>,
    handling: Res<crate::live::handling::Handling>,
    mut contact: ResMut<kilowatt_tycoon::resources::ServiceContact>,
    rehearsal: Option<Res<crate::live::dirtworks::film::Take>>,
    mut hosts: Query<(&Host, &Action, &Transform, &mut Rig)>,
    mut joints: Joints,
    mut visible: Query<&mut Visibility>,
    #[cfg(not(target_arch = "wasm32"))] take: Option<Res<work_order::Take>>,
) {
    let photo = mode.portrait.is_some();
    let elapsed = time.delta_secs().min(0.15);
    let dt = if *state.get() != AppState::Playing {
        0.
    } else if build.is_open {
        elapsed * clock.speed.visual_multiplier()
    } else {
        elapsed * 3.
    };
    #[cfg(not(target_arch = "wasm32"))]
    let dt = if take.is_some() { elapsed } else { dt };
    for (host, &action, at, mut rig) in &mut hosts {
        // Preserve a frozen work pose behind the pause menu even though
        // other copies of this character still greet the player there.
        if !photo && dt == 0. && !rig.frozen.is_empty() {
            for &(e, pose) in &rig.frozen {
                *joints.get_mut(e).unwrap() = pose;
            }
            continue;
        }
        let shooting = rehearsal
            .as_deref()
            .filter(|take| take.running() && host.kind == Ant);
        if shooting.is_none() {
            let gait = if action == Action::Push {
                Action::Run
            } else {
                action
            };
            rig.cycle.update(host.kind, at.translation, gait, dt);
        }
        let mut pose = if let Some(take) = shooting {
            body::Cycle::rehearsal(Ant, take.time, take.walk())
        } else if photo && !action.moving() {
            body::Body::default()
        } else {
            rig.cycle.on(host.kind, |foot| {
                floor.cached().map_or(0., |surface| {
                    let p = at.transform_point(foot);
                    surface.height(p.xz()) - at.translation.y
                })
            })
        };
        let rescue = handling
            .rescuer(crate::live::handling::Helper::Operator)
            .filter(|(_, _, _, r)| {
                shooting.is_none()
                    && !photo
                    && at.translation.xz().distance(r.stance.translation.xz()) < 0.05
            });
        let panel = patrol
            .panel
            .filter(|_| shooting.is_none() && !photo && rescue.is_none());
        let stroke = rescue
            .map(|(_, _, frame, r)| release::Stroke::new(host.kind, *at, frame, r))
            .or_else(|| panel.map(|p| release::Stroke::tester(host.kind, *at, p.reader, p.reach)))
            .or_else(|| shooting.and_then(|take| depot::grip(take, *at)))
            .or_else(|| (action == Action::Push && !photo).then(release::Stroke::push_cart))
            .or_else(|| {
                let s = garage.active.as_ref().filter(|_| !photo)?;
                if let Some(t) = s.parking() {
                    return Some(release::Stroke::let_go(host.kind, t));
                }
                let (point, amount) = s.display_press()?;
                Some(release::Stroke::tap(host.kind, *at, point, amount))
            })
            .or_else(|| {
                patrol
                    .transfer
                    .filter(|_| !photo)
                    .map(|t| release::Stroke::lift_case(*at, t))
            });
        if let Some(grip) = &stroke {
            grip.bend(
                host.kind,
                &mut pose,
                rescue.map_or(0., |(_, _, _, r)| r.effort()),
            );
        }
        if !photo
            && stroke.is_none()
            && let Some(signal) = handling.acknowledgement()
        {
            pose.acknowledge(host.kind, *at, signal, action);
        }
        rig.act(host.kind, &pose, &mut joints);
        // Ant's spare lead and Doc's meter look like a second repair when
        // held beside the real cable. Show their empty gloves while they
        // watch. Mallard keeps his coffee.
        let geared = !photo
            && ((action == Action::Observe && host.kind != Mallard)
                || (patrol.service_gear
                    && (action.moving() || matches!(action, Action::Idle | Action::Guard))));
        rig.equip(&mut visible, stroke.is_some() || geared, panel.is_some());
        if geared && stroke.is_none() {
            rig.ready(host.kind, &mut joints);
        }
        if let Some(stroke) = stroke
            && rig.grip(host.kind, &stroke, &mut joints)
        {
            if let Some((unit, driver, _, r)) = rescue
                && r.engaged()
            {
                contact.operator = Some((unit, driver));
            } else if let Some(p) = panel
                && p.reach >= 1.
            {
                contact.panel = Some(p.unit);
            }
        }
        if let Some((tool, cup)) = &rig.scanner {
            let show = |on| {
                if on {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                }
            };
            visible
                .get_mut(*tool)
                .unwrap()
                .set_if_neq(show(pose.scanner));
            for &part in cup {
                visible
                    .get_mut(part)
                    .unwrap()
                    .set_if_neq(show(!pose.scanner));
            }
        }
        rig.frozen.clear();
        let upper = [
            Some(rig.chest),
            Some(rig.head),
            Some(rig.arms[0]),
            Some(rig.arms[1]),
            rig.tail,
            rig.wrists[0].map(|p| p.0),
            rig.wrists[1].map(|p| p.0),
        ];
        for e in upper.into_iter().flatten() {
            rig.frozen.push((e, *joints.get(e).unwrap()));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
use crate::live::people::work_order;
