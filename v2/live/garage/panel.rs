//! Interactive distribution board. All distances are local metres and +Z faces the player.
//! A job owns the energy state; paint, meters and the hand targets just follow that pose.
use crate::live::{lot, scenery::Batch};
use bevy::prelude::*;
use kilowatt_tycoon::resources::CharacterKind;

mod barriers;
mod model;
mod paint;
pub(in crate::live) use barriers::barriers;
use paint::{Finish, Layers, Trim};

#[derive(Clone, Copy, Debug, Default, Component)]
pub(in crate::live) struct Pose {
    pub door: f32,
    /// 0 and 1 are the paired branches. 2 is the feed common to both.
    pub selected: usize,
    pub off: [f32; 3],
    pub lock: f32,
    pub tag: f32,
    pub verified: bool,
    pub seconds: f32,
    /// The technician uses the staff signature.
    pub owner: Option<CharacterKind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::live) enum Part {
    Door,
    Switch(usize),
    Lock,
    Tag,
    Verify,
}

const HINGE: Vec3 = Vec3::new(-0.436, 1.20, 0.297);
const HANDLE: Vec3 = Vec3::new(0.786, 0., 0.052);
const CHECK: Vec3 = Vec3::new(0.276, 1.46, 0.188);
const GAUGE: Vec3 = Vec3::new(-0.276, 1.46, 0.157);
const EYE: Vec3 = Vec3::new(-0.013, -0.013, 0.090);
const GRIP: Vec3 = Vec3::new(0.011, 0., 0.080);
const LOCK: Vec3 = Vec3::new(0., -0.063, 0.004);
const CARD: Vec3 = Vec3::new(0.108, -0.122, 0.030);
const EYELET: Vec3 = Vec3::new(0.108, -0.036, 0.033);

fn axle(i: usize) -> Vec3 {
    match i {
        0 => vec3(-0.196, 1.10, 0.161),
        1 => vec3(0.196, 1.10, 0.161),
        _ => vec3(0., 1.46, 0.161),
    }
}

fn door(pose: &Pose) -> Transform {
    Transform::from_translation(HINGE).with_rotation(Quat::from_rotation_y(-1.97 * pose.door))
}

fn switch(pose: &Pose, i: usize) -> Transform {
    let angle = 1.28 * (pose.off[i] - 0.5);
    Transform::from_translation(axle(i)).with_rotation(Quat::from_rotation_x(angle))
}

/// The shackle and signed card swing from the actual hasp. The card has
/// less mass, so its initial travel and settling time differ from the lock.
fn hanging(pose: &Pose, card: bool) -> Transform {
    let at = switch(pose, pose.selected).transform_point(EYE);
    let (t, side, phase) = if card {
        (pose.tag, 0.21, 1.7)
    } else {
        (pose.lock, -0.12, 0.)
    };
    let travel = (1. - t).clamp(0., 1.);
    let swing = travel * (5. * t + phase).sin() * 0.51
        + (pose.seconds * 2.4 + phase).sin() * if card { 0.036 } else { 0.008 };
    Transform::from_translation(at + vec3(side, -0.14, 0.31) * travel)
        .with_rotation(Quat::from_rotation_z(swing))
}

// At the shared feed the card hangs between the two bay numbers. Rotate the
// cord down the same arc, leaving the card upright at its new eyelet.
fn card(pose: &Pose, cord: bool) -> Transform {
    let mut hanging = hanging(pose, true);
    if pose.selected == 2 {
        let eyelet = vec3(-EYELET.y, -EYELET.x, EYELET.z);
        if cord {
            hanging.rotation *= Quat::from_rotation_arc(EYELET.normalize(), eyelet.normalize());
        } else {
            hanging.translation += hanging.rotation * (eyelet - EYELET);
        }
    }
    hanging
}

/// Before a prop appears the pointer should aim at its destination.
pub(in crate::live) fn target(pose: &Pose, part: Part) -> Vec3 {
    if part == Part::Door {
        // The outside handle swings behind the open door, sometimes
        // completely off a phone screen. Let the player push the inside
        // of the leaf. The hand itself still follows the physical handle.
        let inside = vec3(0.225, -0.39, -0.042);
        return door(pose).transform_point(HANDLE.lerp(inside, pose.door));
    }
    let mut mounted = *pose;
    if mounted.lock == 0. {
        mounted.lock = 1.;
    }
    if mounted.tag == 0. {
        mounted.tag = 1.;
    }
    grip(&mounted, part)
}

/// Hands follow the full mounting arc, including entry into and exit from view.
pub(in crate::live) fn grip(pose: &Pose, part: Part) -> Vec3 {
    match part {
        Part::Door => door(pose).transform_point(HANDLE),
        Part::Switch(i) => switch(pose, i).transform_point(GRIP),
        Part::Lock => hanging(pose, false).transform_point(LOCK),
        Part::Tag => card(pose, false).transform_point(EYELET),
        Part::Verify => CHECK,
    }
}

#[derive(Clone, Copy, Component)]
pub(in crate::live) enum Movement {
    Door,
    Lever(usize),
    Line(usize),
    Frame,
    Gauge,
    Light,
    Padlock,
    Card,
    Cord,
    Signature(Option<CharacterKind>),
}

impl Movement {
    fn placement(self, pose: &Pose) -> (Transform, bool) {
        let live = |i: usize| pose.off[2] < 0.5 && pose.off[i] < 0.5;
        match self {
            Self::Door => (door(pose), true),
            Self::Lever(i) => (switch(pose, i), true),
            Self::Line(i) => (Transform::from_translation(axle(i)), live(i)),
            Self::Frame => (Transform::from_translation(axle(pose.selected)), true),
            Self::Gauge => (
                Transform::from_translation(GAUGE)
                    .with_rotation(Quat::from_rotation_z(-0.47 + 1.90 * pose.off[2])),
                true,
            ),
            Self::Light => (Transform::from_translation(CHECK), pose.verified),
            Self::Padlock => (hanging(pose, false), pose.lock > 0.001),
            Self::Card => (card(pose, false), pose.tag > 0.001),
            Self::Cord => (card(pose, true), pose.tag > 0.001),
            Self::Signature(owner) => (card(pose, false), pose.tag > 0.001 && pose.owner == owner),
        }
    }
}

pub(in crate::live) fn animate(
    roots: Query<&Pose>,
    mut parts: Query<(&Movement, &ChildOf, &mut Transform, &mut Visibility)>,
) {
    for (movement, parent, mut transform, mut visible) in &mut parts {
        if let Ok(pose) = roots.get(parent.parent()) {
            let (placement, show) = movement.placement(pose);
            if show {
                transform.set_if_neq(placement);
            }
            visible.set_if_neq(if show {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}

pub(in crate::live) fn install(app: &mut App) {
    app.add_systems(PostUpdate, animate.before(TransformSystems::Propagate));
}

pub(in crate::live) fn spawn(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
    numbers: [Option<usize>; 2],
) {
    let finish = Finish::new(materials, server);
    let mut base = Layers::default();
    model::enclosure(&mut base);
    let mut moving =
        |motion: Movement, part: Layers| part.draw(parent, meshes, &finish, Some(motion));
    // A single-bay order only exposes one branch. The other two positions
    // retain the steel blanks, with no fictitious, unpickable handles.
    for (i, number) in numbers.into_iter().chain([None]).enumerate() {
        let present = if i == 2 {
            numbers[1].is_some()
        } else {
            number.is_some()
        };
        model::branch(&mut base, i, present, number);
        if present {
            moving(Movement::Lever(i), model::lever());
            moving(Movement::Line(i), model::lamp());
        }
    }
    moving(Movement::Door, model::door(numbers));
    moving(Movement::Frame, model::outline());
    moving(Movement::Gauge, model::needle());
    moving(Movement::Light, model::check_light());
    moving(Movement::Padlock, model::padlock());
    moving(Movement::Card, model::tag());
    moving(Movement::Cord, model::cord());
    use CharacterKind::{Ant, Mallard, Raccoon};
    for (index, owner) in [Some(Ant), Some(Mallard), Some(Raccoon), None]
        .into_iter()
        .enumerate()
    {
        moving(Movement::Signature(owner), model::signature(index));
    }
    base.draw(parent, meshes, &finish, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surface(batch: &Batch, placement: Transform) -> impl Iterator<Item = Vec3> + '_ {
        batch
            .0
            .as_ref()
            .unwrap()
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap()
            .iter()
            .map(move |p| placement.transform_point(Vec3::from(*p)))
    }

    #[test]
    fn directory_clears_the_handles_in_both_rest_positions() {
        let leaf = model::door([Some(4), Some(5)]);
        let closed = door(&Pose::default());
        let inside = surface(&leaf.ink, closed)
            .map(|v| v.z)
            .fold(f32::INFINITY, f32::min);
        let lever = model::lever();
        for off in [0., 1.] {
            let pose = Pose {
                off: [off; 3],
                ..default()
            };
            for i in 0..=2 {
                let mount = switch(&pose, i);
                for batch in [&lever.steel, &lever.enamel] {
                    assert!(surface(batch, mount).all(|p| p.z < inside));
                }
            }
        }
    }

    #[test]
    fn the_tag_follows_the_hand_without_separating_from_its_loop() {
        for selected in 0..=2 {
            let mut pose = Pose {
                selected,
                ..default()
            };
            pose.off[selected] = 1.;
            let mount = target(&pose, Part::Tag);
            let mut previous = grip(&pose, Part::Tag);
            for step in 0..=60 {
                pose.tag = step as f32 / 60.;
                let eye = grip(&pose, Part::Tag);
                assert!(eye.distance(previous) < 0.017);
                assert!(eye.distance(card(&pose, true).transform_point(EYELET)) < 1e-5);
                previous = eye;
            }
            assert!(previous.distance(mount) < 1e-5);
        }
    }

    #[test]
    fn shared_feed_controls_both_indicators_and_only_the_owner_signs() {
        let mut pose = Pose {
            door: 1.,
            selected: 1,
            off: [0., 1., 0.],
            lock: 1.,
            tag: 1.,
            owner: Some(CharacterKind::Ant),
            ..default()
        };
        assert!(Movement::Line(0).placement(&pose).1);
        assert!(!Movement::Line(1).placement(&pose).1);
        assert!(Movement::Signature(pose.owner).placement(&pose).1);
        assert!(!Movement::Signature(None).placement(&pose).1);
        assert!(!Movement::Light.placement(&pose).1);
        let right_lock = target(&pose, Part::Lock);
        pose.selected = 2;
        pose.off = [0., 0., 1.];
        assert!(!(0..=2).any(|i| Movement::Line(i).placement(&pose).1));
        let main_lock = target(&pose, Part::Lock);
        assert!(main_lock.y > right_lock.y && main_lock.x < right_lock.x);
    }
}
