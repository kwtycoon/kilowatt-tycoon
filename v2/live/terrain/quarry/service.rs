//! Fleet shop on the north siding. These mechanics maintain company plant.
//! They are separate from the billable technician dispatched to a charger.
use super::*;
use crate::live::{
    people::{Contact, FITTER, FOREMAN, Headgear, Worker},
    traffic::{
        access::Inlets,
        quarry::{self, Library},
    },
};
use kilowatt_tycoon::components::VehicleType::HaulTruck;

mod diagnostics;
mod shed;
mod tools;

// Floor slab top, relative to the drive-through apron.
const DECK: f32 = 0.083;
const TRUCK: Vec3 = vec3(24.59, DECK, -31.14);
const BENCH: Vec3 = vec3(35.41, DECK, -29.276);
const AMBER: u32 = 0xef7c21;
const RED: u32 = 0xb23420;
const TEAL: u32 = 0x386663;
const CREAM: u32 = 0xe6ded1;
const RUBBER: u32 = 0x242323;

#[derive(Component)]
pub(super) struct Shop;

#[derive(Component)]
pub(super) struct Parked;

#[derive(Component, Clone, Copy)]
pub(super) enum Job {
    Wheels,
    Power,
    Wrench,
    Probe,
    Balancer,
    Flex(u8),
    Readout,
    Channel,
}

pub(super) fn build(yard: &mut Yard, b: &mut Block, lamps: &mut Vec<Vec3>) {
    let mut roof = Block::default();
    shed::build(b, &mut roof, lamps);
    tools::bench(b);
    diagnostics::meter(b);
    tools::trolley(b, vec3(26.36, DECK, -28.74));
    tools::trolley(b, vec3(37.52, DECK, -30.166));
    // A low camera can move in through the roof of the shop. Fade the
    // envelope independently of the crew and the truck.
    let obstacle = Obstacle::new(vec3(28., 7.16, -34.), 23.184, 2.108, 13.589);
    yard.parent
        .spawn((Shop, Transform::IDENTITY, Visibility::Inherited))
        .with_children(|root| {
            root.spawn((Transform::IDENTITY, Visibility::Inherited, obstacle))
                .with_children(|p| bake(roof, p, yard.meshes, yard.materials, yard.server));
            diagnostics::build(root, yard.meshes, yard.materials);
            for job in [Job::Wheels, Job::Power] {
                let (pose, worker) = job.worker(0.);
                root.spawn((job, pose, worker, Visibility::Inherited))
                    .with_children(|p| {
                        let gear = tools::defenders(matches!(job, Job::Power));
                        p.spawn((Headgear, Transform::IDENTITY, Visibility::Inherited))
                            .with_children(|g| {
                                bake(gear, g, yard.meshes, yard.materials, yard.server)
                            });
                    });
            }
            for (job, kit) in [
                (Job::Wrench, tools::impact()),
                (Job::Probe, tools::tester()),
                (Job::Balancer, tools::cord()),
            ] {
                root.spawn((job, job.prop(0.), Visibility::Inherited))
                    .with_children(|p| bake(kit, p, yard.meshes, yard.materials, yard.server));
            }
        });
    shed::apron(b);
}

pub(super) fn park(
    mut commands: Commands,
    stock: Res<Library>,
    parts: Res<Inlets>,
    shop: Query<Entity, (With<Shop>, Without<Parked>)>,
) {
    if !stock.ready() {
        return;
    }
    for id in &shop {
        let mut action = quarry::Action::new(HaulTruck);
        action.lift = 0.215;
        action.loaded = 0.;
        commands.entity(id).insert(Parked).with_children(|p| {
            p.spawn((
                Transform::from_translation(TRUCK).with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
                Visibility::Inherited,
                action,
            ))
            .with_children(|p| stock.spawn(p, &parts, HaulTruck, false));
        });
    }
}

// Face of a hex nut on the actual truck. The wheel and the socket share
// the same stud circle and the same tyre centre, including axle offset.
fn stud(i: usize) -> Vec3 {
    TRUCK + Quat::from_rotation_y(FRAC_PI_2) * quarry::stud(i)
}

fn wrench(t: f32) -> Transform {
    let turn = (t / 1.67).rem_euclid(14.);
    let phase = turn.fract();
    let i = turn as usize;
    let wait = ease(phase, 0.086, 0.19) - ease(phase, 0.51, 0.603);
    // Withdraw along the wheel normal, index to the next pair of flats
    // and seat the driver before the next short burst.
    let shift = ease(phase, 0.666, 0.939);
    let lift = ease(phase, 0.56, 0.676) - ease(phase, 0.923, 1.057)
        + (1. - ease(phase + 1., 0.923, 1.057));
    let position = stud(i).lerp(stud((i + 1) % 14), shift);
    let buzz = (t * 91.).sin() * wait;
    Transform::from_translation(position + vec3(0., 0., 0.133 * lift - 0.012 + 0.002 * buzz))
        .with_rotation(Quat::from_rotation_z(0.037 * buzz))
}

fn tester(t: f32) -> Transform {
    // The red inspection wand moves across the six cell indicators.
    let pass = (t / 1.839).rem_euclid(10.);
    let k = pass.floor();
    let seat = |v: f32| 5. - (5. - v).abs();
    let i = seat(k).lerp(seat(k + 1.), ease(pass.fract(), 0.341, 0.946));
    let rise = 0.099 * (ease(pass.fract(), 0.21, 0.414) - ease(pass.fract(), 0.843, 0.99));
    Transform::from_translation(BENCH + vec3(-0.215, 1.166 + rise, (i - 2.5) * 0.076))
        .with_rotation(Quat::from_rotation_z(0.693))
}

impl Job {
    fn prop(self, t: f32) -> Transform {
        match self {
            Self::Wrench => wrench(t),
            Self::Probe => tester(t),
            Self::Flex(i) => diagnostics::flex(i, tester(t)),
            Self::Channel => diagnostics::light(t),
            Self::Readout => diagnostics::cursor(t),
            Self::Balancer => {
                let foot = wrench(t).transform_point(vec3(0., 0.089, 0.321));
                let head = vec3(24.734, 5.655, -28.894);
                let v = head - foot;
                Transform::from_translation(foot)
                    .with_rotation(Quat::from_rotation_arc(Vec3::Y, v.normalize()))
                    .with_scale(vec3(1., v.length(), 1.))
            }
            _ => unreachable!(),
        }
    }

    fn worker(self, t: f32) -> (Transform, Worker) {
        match self {
            Self::Wheels => {
                let tool = wrench(t);
                let hub = TRUCK.x + quarry::hubs(HaulTruck)[0].z;
                let dx = tool.translation.x - hub;
                let dy = tool.translation.y - DECK;
                let mut person = Worker::new(FOREMAN, t);
                let base = Transform::from_xyz(hub + dx * 0.46, DECK, -28.543)
                    .with_rotation(Quat::from_rotation_y(PI - dx * 0.555));
                person.feet = Some(
                    Transform::from_translation(
                        base.rotation.inverse() * (vec3(hub, DECK, -28.509) - base.translation),
                    )
                    .with_rotation(base.rotation.inverse() * Quat::from_rotation_y(PI)),
                );
                person.lean = (1.964 - 1.21 * dy).clamp(0.22, 1.);
                person.gaze = vec2(-0.522 * dx, 0.69 - (dy - 0.82) * 0.74);
                let relative = base.rotation.inverse();
                let hand =
                    |x, y, z| relative * (tool.transform_point(vec3(x, y, z)) - base.translation);
                person.hands = [
                    Some(Contact::grasp(hand(-0.022, -0.091, 0.337), 1.)),
                    Some(Contact {
                        at: hand(0.097, 0.004, 0.195),
                        along: vec3(0.13, -0.16, 1.),
                        inside: Vec3::X,
                        grip: 1.05,
                    }),
                ];
                (base, person)
            }
            Self::Power => {
                let wand = tester(t);
                let base = Transform::from_translation(BENCH + vec3(-0.718, 0., 0.110))
                    .with_rotation(Quat::from_rotation_y(FRAC_PI_2));
                let hand = base.rotation.inverse()
                    * (wand.transform_point(vec3(0., 0.13, 0.)) - base.translation);
                let mut person = Worker::new(FITTER, t);
                let gaze =
                    ease(t.rem_euclid(7.32), 1.52, 2.2) - ease(t.rem_euclid(7.32), 3.42, 3.94);
                person.feet = Some(Transform::IDENTITY);
                person.lean = 0.51 + 0.067 * (t * 2.143).sin();
                person.gaze = vec2(0.59 * gaze + hand.x, 0.58 - 0.429 * gaze);
                person.hands = [
                    Some(Contact::grasp(hand, 1.)),
                    Some(Contact {
                        at: vec3(-0.218, 1.017, 0.423),
                        along: vec3(0., -0.091, 1.),
                        inside: Vec3::NEG_Y,
                        grip: 0.19,
                    }),
                ];
                (base, person)
            }
            _ => unreachable!(),
        }
    }
}

fn ease(t: f32, a: f32, b: f32) -> f32 {
    let k = ((t - a) / (b - a)).clamp(0., 1.);
    k * k * (3. - 2. * k)
}

pub(super) fn work(
    mut jobs: Query<(&Job, &mut Transform, Option<&mut Worker>)>,
    shift: Query<&operations::Shift>,
) {
    let Ok(clock) = shift.single() else {
        return;
    };
    for (&job, mut at, worker) in &mut jobs {
        if let Some(mut person) = worker {
            let (pose, action) = job.worker(clock.elapsed);
            at.set_if_neq(pose);
            person.set_if_neq(action);
        } else {
            at.set_if_neq(job.prop(clock.elapsed));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_cycles_over_every_nut_in_the_mesh() {
        use std::collections::BTreeSet;
        let mut visited = BTreeSet::new();
        for i in 0..14 {
            let phase = |p| wrench((i as f32 + p) * 1.67);
            let work = phase(0.33);
            assert!(work.translation.distance(stud(i)) < 0.016);
            let withdrawn = phase(0.81);
            assert!((withdrawn.translation.z - work.translation.z) > 0.106);
            for (j, p) in (0..14).map(|j| (j, stud(j))) {
                if work.translation.distance(p) < 0.032 {
                    visited.insert(j);
                }
            }
        }
        assert_eq!(visited.len(), 14);
        for frame in 0..1440 {
            let time = frame as f32 / 60.;
            assert!(
                wrench(time)
                    .translation
                    .distance(wrench(time + 1. / 60.).translation)
                    < 0.049
            );
        }
    }

    #[test]
    fn mechanics_keep_boots_planted_and_tools_in_hand() {
        for job in [Job::Wheels, Job::Power] {
            let (root, worker) = job.worker(0.);
            let contact = Worker::contact_test(worker.look);
            let mark = contact(&worker).0.map(|p| root.transform_point(p));
            let mut max = [0_f32; 2];
            for frame in 0..720 {
                let (root, worker) = job.worker(frame as f32 / 30.);
                let (feet, errors) = contact(&worker);
                for i in 0..2 {
                    assert!(root.transform_point(feet[i]).distance(mark[i]) < 0.0001);
                    max[i] = max[i].max(errors[i]);
                }
            }
            assert!(
                max.iter().all(|&v| v < 0.018),
                "operator {} grip errors {max:?}",
                worker.look
            );
        }
    }

    #[test]
    fn power_probe_comes_down_on_each_indicator() {
        for i in 0..6 {
            let at = tester((i as f32 + 0.14) * 1.839);
            let pin = BENCH + vec3(-0.215, 1.165, (i as f32 - 2.5) * 0.076);
            assert!(at.translation.distance(pin) < 0.003);
        }
    }
}
