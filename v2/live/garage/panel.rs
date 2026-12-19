//! Interactive distribution board. All distances are local metres and +Z faces the player.
//! A job owns the energy state; paint, meters and the hand targets just follow that pose.
use crate::live::{lot, scenery::Batch};
use bevy::prelude::*;
use kilowatt_tycoon::{
    resources::CharacterKind,
    systems::garage::{
        Board, Circuit,
        electrical::{Breaker, Electrical, Poles, Zone},
    },
};

mod barriers;
pub(super) mod kit;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::live) use kit::Piece as MeterPiece;
mod model;
mod paint;
pub(in crate::live) use barriers::{barrier_half_size, barriers};
use paint::{Finish, Layers, Trim};

mod layout;
pub(in crate::live) use layout::Layout;

/// Snapshot of the same installed chargers for the physical meter, button
/// indicators and impact preview. A stalled visit can draw zero and still
/// be interrupted. A visit already interrupted must not be counted twice.
#[derive(Default, Clone, Copy)]
pub(super) struct Readings {
    pub output_kw: f32,
    pub drawing: u64,
    pub at_risk: usize,
    pub interrupted_kw: f32,
}

impl Readings {
    pub(super) fn record(
        &mut self,
        index: usize,
        in_scope: bool,
        unit: &kilowatt_tycoon::components::Charger,
    ) {
        if !unit.is_charging || unit.connectors.interrupted {
            return;
        }
        let kw = unit.current_power_kw.max(0.);
        if kw > 0.01 {
            self.drawing |= 1u64.checked_shl(index as u32).unwrap_or(0);
            self.output_kw += kw;
        }
        if in_scope {
            self.at_risk += 1;
            self.interrupted_kw += kw;
        }
    }
    pub(super) fn active(self, board: Board, circuit: Circuit) -> bool {
        board.range(circuit).is_some_and(|mut range| {
            range.any(|i| self.drawing & 1u64.checked_shl(i as u32).unwrap_or(0) != 0)
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Component)]
pub(in crate::live) struct Pose {
    pub door: f32,
    pub layout: Layout,
    pub selected: usize,
    pub chosen: bool,
    pub off: f32,
    pub trip: f32,
    /// Fraction of the utility contract drawn by the station's three phases.
    pub load: f32,
    /// Delivered charger output, independent of grid import and storage.
    pub output_kw: f32,
    /// One bit per bay drawing vehicle power. Supply lamps are independent.
    pub drawing: u64,
    /// Unfed circuits, independent of the physical lever and lock positions.
    pub unpowered: u64,
    pub lock: f32,
    pub tag: f32,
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
}

const EYE: Vec3 = Vec3::new(-0.013, -0.013, 0.090);
const GRIP: Vec3 = Vec3::new(0.011, 0., 0.080);
const LOCK: Vec3 = Vec3::new(0., -0.063, 0.004);
// A short tether lets the tag hang in the gap above the next bay legend.
const CARD: Vec3 = Vec3::new(0.099, -0.066, 0.030);
const CARD_SIZE: Vec2 = Vec2::new(0.079, 0.124);
const EYELET: Vec3 = Vec3::new(0.099, -0.013, 0.033);

fn door(pose: &Pose, side: f32) -> Transform {
    Transform::from_translation(pose.layout.hinge(side))
        .with_rotation(Quat::from_rotation_y(side * 1.966 * pose.door))
}

fn opening(pose: &Pose, i: usize) -> f32 {
    let selected = if pose.selected == i { pose.off } else { 0. };
    if i == pose.layout.schedule.ticket {
        selected.max(pose.trip)
    } else {
        selected
    }
}

/// Load the spring, snap through the centre at the contactor sound and
/// settle against the stop. A live pointer preview ends at the detent.
pub(super) fn stroke(t: f32) -> f32 {
    let ease = |t: f32| {
        let t = t.clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    0.36 * ease((t - 0.23) / 0.27) + 0.672 * ease((t - 0.515) / 0.112)
        - 0.032 * ease((t - 0.627) / 0.079)
}

pub(super) fn other_end(pose: &Pose, i: usize) -> Vec3 {
    let angle = if opening(pose, i) < 0.5 { 0.64 } else { -0.64 };
    pose.layout
        .mount(i)
        .with_rotation(Quat::from_rotation_x(angle))
        .transform_point(GRIP)
}

fn switch(pose: &Pose, i: usize) -> Transform {
    let angle = 1.28 * (opening(pose, i) - 0.5);
    pose.layout
        .mount(i)
        .with_rotation(Quat::from_rotation_x(angle))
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
        .with_scale(pose.layout.mount(pose.selected).scale)
}

/// Hold the loop at the eye while the body is pressed onto the free leg.
fn lock_body(pose: &Pose) -> Transform {
    let mut xf = hanging(pose, false);
    let t = ((pose.lock - 0.68) / 0.32).clamp(0., 1.);
    let lift = 0.022 * (1. - t * t * (3. - 2. * t));
    xf.translation = xf.transform_point(Vec3::NEG_Y * lift);
    xf
}

/// Before a prop appears the pointer should aim at its destination.
pub(in crate::live) fn target(pose: &Pose, part: Part) -> Vec3 {
    if part == Part::Door {
        // The outside handle swings behind the open door, sometimes
        // completely off a phone screen. Let the player push the inside
        // of the leaf. The hand itself still follows the physical handle.
        // Put the close-door hint level with the plinth, below the labels.
        let inside = vec3(-0.112, 0.536 - pose.layout.center(), -0.042);
        return door(pose, 1.).transform_point(pose.layout.handle(1.).lerp(inside, pose.door));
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
        Part::Door => door(pose, 1.).transform_point(pose.layout.handle(1.)),
        Part::Switch(i) => switch(pose, i).transform_point(GRIP),
        Part::Lock => lock_body(pose).transform_point(LOCK),
        Part::Tag => hanging(pose, true).transform_point(EYELET),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Component)]
pub(in crate::live) enum Movement {
    Door(f32),
    Lever(usize),
    Line(usize),
    Draw(usize),
    Trace(usize),
    Frame,
    Gauge,
    Segment(usize, usize),
    Padlock,
    Shackle,
    Card,
    Signature(Option<CharacterKind>),
}

impl Movement {
    fn placement(self, pose: &Pose) -> (Transform, bool) {
        let board = pose.layout;
        let schedule = board.schedule;
        let live = |i: usize| {
            if pose.unpowered & (1u64 << i) != 0 {
                return false;
            }
            if opening(pose, i) >= 0.5 || opening(pose, schedule.count) >= 0.5 {
                return false;
            }
            if i < schedule.count && schedule.row_switches() > 0 {
                let row = schedule.index(Circuit::Row(i / schedule.columns()));
                return opening(pose, row) < 0.5;
            }
            true
        };
        match self {
            Self::Door(side) => (door(pose, side), true),
            Self::Lever(i) => (switch(pose, i), true),
            Self::Line(i) => (board.mount(i), live(i)),
            Self::Draw(i) => {
                let powered = live(i)
                    && schedule.range(schedule.switch(i)).is_some_and(|mut range| {
                        range.any(|k| {
                            live(k) && (pose.drawing & 1u64.checked_shl(k as u32).unwrap_or(0)) != 0
                        })
                    });
                (board.mount(i), powered)
            }
            Self::Trace(i) => {
                let scope = schedule.switch(pose.selected);
                let selected =
                    i == pose.selected || scope == Circuit::Main || schedule.feeds(scope, i);
                (board.mount(i), pose.chosen && pose.off < 0.5 && selected)
            }
            Self::Frame => (board.mount(pose.selected), pose.chosen),
            Self::Segment(place, bar) => (
                model::led(board, place, bar),
                pose.unpowered != u64::MAX && model::lit(pose.output_kw, place, bar),
            ),
            Self::Gauge => (
                Transform::from_translation(board.gauge()).with_rotation(Quat::from_rotation_z(
                    std::f32::consts::PI * (0.5 - pose.load.clamp(0., 1.)),
                )),
                true,
            ),
            Self::Shackle => (hanging(pose, false), pose.lock > 0.001),
            Self::Padlock => (lock_body(pose), pose.lock > 0.001),
            Self::Card => (hanging(pose, true), pose.tag > 0.001),
            Self::Signature(owner) => {
                (hanging(pose, true), pose.tag > 0.001 && pose.owner == owner)
            }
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
    app.add_systems(
        PostUpdate,
        (
            animate,
            kit::animate
                .after(super::ServiceCamera)
                .after(crate::live::lighting::update),
        )
            .before(TransformSystems::Propagate),
    );
}

pub(super) fn disconnect_label(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
    s: &super::Session,
) {
    let at = super::cabinet::disconnect_plate(s.model);
    let device = s.electrical.breaker(s.work().board, Circuit::Bay);
    let finish = Finish::new(materials, server);
    model::disconnect(at, s.model, s.number, device)
        .hardware(meshes, &finish)
        .door(parent, s.model);
    // The printed disconnect reference moves with the public door. The
    // protective barrier and all test positions stay on the rear chassis.
    parent
        .spawn((
            Name::new("Rear distribution · protected test points"),
            super::cabinet::test_block(s.model),
            Visibility::Inherited,
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            kit::spawn(
                p,
                meshes,
                &finish,
                &finish.backlit(materials),
                s.model,
                device,
            )
        });
}

pub(in crate::live) fn spawn(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
    numbers: &[usize],
    board: Layout,
    electrical: &Electrical,
) {
    let finish = Finish::new(materials, server);
    let mut base = Layers::default();
    model::enclosure(&mut base, board);
    model::meter(&mut base, board, electrical.main.bus_amps);
    let schedule = board.schedule;
    let bar = model::segment().hardware(meshes, &finish);
    for place in 0..5 {
        for segment in 0..7 {
            bar.draw(parent, Movement::Segment(place, segment));
        }
    }
    let mut levers = std::collections::HashMap::new();
    let lamp = model::lamp().hardware(meshes, &finish);
    let draw = model::drawing().hardware(meshes, &finish);
    let trace = model::trace().hardware(meshes, &finish);
    for i in 0..schedule.switch_count() {
        let mut unit = Layers::default();
        let circuit = schedule.switch(i);
        let device = electrical.breaker(schedule, circuit);
        let kind = model::branch(&mut unit, circuit, numbers.get(i).copied(), device);
        let hardware = levers
            .entry(kind)
            .or_insert_with(|| model::lever(kind).hardware(meshes, &finish));
        hardware.draw(parent, Movement::Lever(i));
        trace.draw(parent, Movement::Trace(i));
        draw.draw(parent, Movement::Draw(i));
        lamp.draw(parent, Movement::Line(i));
        base.append(unit, board.mount(i));
    }
    for i in schedule.count..schedule.slots {
        let mut unit = Layers::default();
        model::spare(&mut unit);
        base.append(unit, board.slot(i));
    }
    let mut moving =
        |motion: Movement, part: Layers| part.draw(parent, meshes, &finish, Some(motion));
    for side in [-1., 1.] {
        moving(Movement::Door(side), model::door(board, numbers, side));
    }
    moving(Movement::Frame, model::outline());
    moving(Movement::Gauge, model::needle());
    moving(Movement::Shackle, model::shackle());
    moving(Movement::Padlock, model::padlock());
    moving(Movement::Card, model::tag());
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

    fn layouts() -> impl Iterator<Item = Layout> {
        use kilowatt_tycoon::resources::SiteArchetype::*;
        [
            (ParkingLot, 8),
            (GasStation, 2),
            (FleetDepot, 24),
            (ScooterHub, 36),
            (Marina, 12),
            (Dirtworks, 6),
            (Frostpeak, 10),
            (Curbside, 4),
        ]
        .into_iter()
        .flat_map(|(site, n)| {
            [false, true].map(|lineup| Layout {
                site,
                lineup,
                schedule: Board::new(n, n, 0),
            })
        })
    }

    #[test]
    fn all_site_plates_and_all_charger_legends_fit_the_printed_atlas() {
        use bevy::mesh::VertexAttributeValues;
        let atlas = include_bytes!("../../art/charger/panel.png");
        let size = |i| u32::from_be_bytes(atlas[i..i + 4].try_into().unwrap());
        assert_eq!((size(16), size(20)), (2048, 3072));
        let ink = |m: Layers| {
            let mesh = m.ink.0.unwrap();
            let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("unprinted nameplate");
            };
            assert!(uv.iter().flatten().all(|v| (0.0..1.0).contains(v)));
            uv.clone()
        };
        for (i, b) in layouts().enumerate() {
            assert_eq!(b.plate(), i / 2);
            let mut m = Layers::default();
            model::meter(&mut m, b, 5000);
            ink(m);
            for side in [-1., 1.] {
                ink(model::door(
                    b,
                    &(1..=b.schedule.count).collect::<Vec<_>>(),
                    side,
                ));
            }
        }
        for (model, amps, volts, poles, zone, handle) in [
            (
                1,
                60,
                240,
                Poles::Two,
                Zone::Land,
                model::HandleType::Pedestal,
            ),
            (
                1,
                63,
                220,
                Poles::PhaseNeutral,
                Zone::Land,
                model::HandleType::Pedestal,
            ),
            (
                2,
                90,
                480,
                Poles::Three,
                Zone::Land,
                model::HandleType::Compact,
            ),
            (
                5,
                175,
                480,
                Poles::Three,
                Zone::Pier,
                model::HandleType::Standard,
            ),
            (
                3,
                300,
                480,
                Poles::Three,
                Zone::Shore,
                model::HandleType::Medium,
            ),
            (
                4,
                600,
                480,
                Poles::Three,
                Zone::Land,
                model::HandleType::Heavy,
            ),
            (
                crate::live::charger::MCS,
                2000,
                480,
                Poles::Three,
                Zone::Land,
                model::HandleType::Cell,
            ),
        ] {
            let device = Breaker {
                amps,
                volts,
                poles,
                zone,
            };
            let mut m = Layers::default();
            let number = 27;
            assert_eq!(
                model::branch(&mut m, Circuit::Bay, Some(number), device),
                handle
            );
            let face = ink(m);
            let socket = ink(model::disconnect(Vec3::ZERO, model, number, device));
            // ID, amp digits, voltage and poles must address the same exact
            // glyphs on the door and the breaker, regardless of model scale.
            let glyphs = 3 + amps.to_string().len() + 2;
            let n = 4 * glyphs;
            assert_eq!(face[face.len() - n..], socket[socket.len() - n..]);
        }
    }

    #[test]
    fn both_leaves_clear_the_numbered_levers_locks_and_tags() {
        let shackle = model::shackle();
        let padlock = model::padlock();
        let tag = model::tag();
        let levers = model::HandleType::ALL.map(model::lever);
        for layout in layouts() {
            let count = layout.schedule.count;
            let mut pose = Pose {
                layout,
                ..default()
            };
            let mut inside = f32::INFINITY;
            for side in [-1., 1.] {
                let numbers = (1..=count).collect::<Vec<_>>();
                let leaf = model::door(layout, &numbers, side);
                let closed = door(&pose, side);
                for batch in [&leaf.ink, &leaf.enamel, &leaf.steel] {
                    inside = surface(batch, closed).map(|p| p.z).fold(inside, f32::min);
                }
            }
            for i in 0..layout.schedule.switch_count() {
                pose.selected = i;

                for off in [0., 0.5, 1.] {
                    pose.off = off;
                    pose.tag = off;
                    pose.lock = off;
                    for batch in levers
                        .iter()
                        .flat_map(|lever| [&lever.steel, &lever.enamel])
                    {
                        assert!(
                            surface(batch, switch(&pose, i)).all(|p| p.z < inside),
                            "{count} {i} lever"
                        );
                    }
                    if off == 1. {
                        assert!(
                            surface(&shackle.steel, hanging(&pose, false)).all(|p| p.z < inside),
                            "{count} {i} shackle"
                        );
                        for batch in [&padlock.steel, &padlock.enamel, &padlock.ink] {
                            assert!(
                                surface(batch, lock_body(&pose)).all(|p| p.z < inside),
                                "{count} {i} padlock"
                            );
                        }
                        assert!(
                            surface(&tag.enamel, hanging(&pose, true)).all(|p| p.z < inside),
                            "{count} {i} card"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_board_never_renumbers_or_moves_when_the_ticket_changes() {
        for board in layouts() {
            let slots = board.schedule.slots;
            let mut targets = Vec::<Vec3>::new();
            for i in 0..board.schedule.switch_count() {
                let at = board.mount(i);
                assert!(targets.iter().all(|p| p.distance(at.translation) > 0.19));
                targets.push(at.translation);
                assert!(at.translation.x.abs() + at.scale.x * 0.17 < board.width() * 0.5 - 0.07);
                if i < slots {
                    for count in i + 1..=slots {
                        let changed = Layout {
                            schedule: Board::new(slots, count, count - 1),
                            ..board
                        };
                        assert_eq!(at, changed.mount(i));
                    }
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
            pose.off = 1.;
            let mount = target(&pose, Part::Tag);
            let mut previous = grip(&pose, Part::Tag);
            for step in 0..=60 {
                pose.tag = step as f32 / 60.;
                let eye = grip(&pose, Part::Tag);
                assert!(eye.distance(previous) < 0.017);
                assert!(eye.distance(hanging(&pose, true).transform_point(EYELET)) < 1e-5);
                previous = eye;
            }
            assert!(previous.distance(mount) < 1e-5);
        }
    }

    #[test]
    fn outage_preview_counts_waiting_sessions_but_only_meters_delivered_power() {
        use kilowatt_tycoon::components::Charger;
        let board = Board::new(36, 34, 1);
        let mut r = Readings::default();
        for (i, kw, active, interrupted) in [
            (0, 18., true, false),
            (2, 99., false, false),
            (9, 11., true, false),
            (10, 40., true, true),
            (11, 0., true, false),
            (33, 7.5, true, false),
        ] {
            let mut unit = Charger {
                current_power_kw: kw,
                is_charging: active,
                ..default()
            };
            unit.connectors.interrupted = interrupted;
            r.record(i, board.feeds(Circuit::Row(1), i), &unit);
        }
        assert_eq!((r.output_kw, r.at_risk, r.interrupted_kw), (36.5, 2, 11.));
        assert!(r.active(board, Circuit::Main));
        for i in 0..board.count {
            assert_eq!(r.active(board, board.branch(i)), matches!(i, 0 | 9 | 33));
        }
        for i in 0..board.row_switches() {
            assert_eq!(r.active(board, Circuit::Row(i)), i != 2);
        }
    }

    #[test]
    fn scope_follows_the_last_installed_bay_and_clears_on_the_throw() {
        let schedule = Board::new(36, 31, 29);
        let mut pose = Pose {
            layout: Layout {
                schedule,
                ..default()
            },
            selected: schedule.index(Circuit::Row(3)),
            ..default()
        };
        assert!(!Movement::Trace(29).placement(&pose).1);
        pose.chosen = true;
        for i in 0..schedule.switch_count() {
            assert_eq!(
                Movement::Trace(i).placement(&pose).1,
                (27..31).contains(&i) || i == pose.selected
            );
        }
        pose.off = stroke(0.5);
        assert!(Movement::Trace(30).placement(&pose).1);
        assert!(Movement::Line(30).placement(&pose).1);
        pose.off = stroke(0.65);
        assert!(!Movement::Trace(30).placement(&pose).1);
        assert!(!Movement::Line(30).placement(&pose).1);
        assert!(Movement::Line(26).placement(&pose).1);
        assert!((stroke(1.) - 1.).abs() < 1e-6);
    }

    #[test]
    fn load_and_supply_are_independent() {
        let mut pose = Pose {
            load: 0.5,
            drawing: 0b10,
            ..default()
        };
        assert!(Movement::Line(0).placement(&pose).1);
        assert!(!Movement::Draw(0).placement(&pose).1);
        assert!(Movement::Draw(1).placement(&pose).1);
        assert_eq!(Movement::Gauge.placement(&pose).0.rotation, Quat::IDENTITY);
        pose.selected = 2;
        pose.off = 1.;
        assert!(!Movement::Draw(1).placement(&pose).1);
        // Other loads at the site can still keep the meter up.
        assert_eq!(Movement::Gauge.placement(&pose).0.rotation, Quat::IDENTITY);
        pose.load = 0.;
        assert!((Movement::Gauge.placement(&pose).0.rotation * Vec3::Y).x < -0.99);
    }

    #[test]
    fn isolating_a_row_drops_only_its_lamps_and_keeps_the_bay_levers_in_place() {
        let schedule = Board::new(36, 32, 7);
        let mut pose = Pose {
            layout: Layout {
                schedule,
                ..default()
            },
            off: 1.,
            drawing: u64::MAX,
            ..default()
        };
        for row in 0..schedule.row_switches() {
            pose.selected = schedule.index(Circuit::Row(row));
            for i in 0..schedule.count {
                assert_eq!(Movement::Line(i).placement(&pose).1, i / 9 != row);
                assert_eq!(Movement::Draw(i).placement(&pose).1, i / 9 != row);
                assert_eq!(opening(&pose, i), 0.);
            }
            assert!(
                Movement::Line(schedule.index(Circuit::Main))
                    .placement(&pose)
                    .1
            );
        }
        pose.selected = schedule.index(Circuit::Main);
        for i in 0..schedule.switch_count() {
            assert!(!Movement::Line(i).placement(&pose).1);
        }
    }

    #[test]
    fn supply_trip_extinguishes_the_board_without_moving_its_breakers() {
        let mut pose = Pose {
            drawing: 1,
            output_kw: 35.,
            ..default()
        };
        assert!(Movement::Draw(0).placement(&pose).1);
        pose.unpowered = u64::MAX;
        for i in 0..pose.layout.schedule.switch_count() {
            assert!(!Movement::Line(i).placement(&pose).1);
            assert!(!Movement::Draw(i).placement(&pose).1);
            assert_eq!(opening(&pose, i), 0.);
        }
    }

    #[test]
    fn main_controls_every_indicator_and_only_the_owner_signs() {
        let mut pose = Pose {
            door: 1.,
            selected: 1,
            off: 1.,
            lock: 1.,
            tag: 1.,
            owner: Some(CharacterKind::Ant),
            ..default()
        };
        assert!(Movement::Line(0).placement(&pose).1);
        assert!(!Movement::Line(1).placement(&pose).1);
        assert!(Movement::Signature(pose.owner).placement(&pose).1);
        assert!(!Movement::Signature(None).placement(&pose).1);
        let right_lock = target(&pose, Part::Lock);
        pose.selected = 2;
        pose.off = 1.;
        assert!(!(0..=2).any(|i| Movement::Line(i).placement(&pose).1));
        let main_lock = target(&pose, Part::Lock);
        assert!(main_lock.y > right_lock.y && main_lock.x < right_lock.x);
    }
}
