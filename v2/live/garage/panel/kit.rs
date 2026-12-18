//! Portable voltmeter, separate battery proving unit and two shrouded leads.
//! Positions here are relative to the fixed rear terminal guard. Neither
//! instrument is powered by the cabinet. Both leave with the worker.
use super::super::{Garage, cabinet};
use super::*;
use Terminal::*;
use kilowatt_tycoon::systems::garage::voltage::{Mode, Stage, Terminal, VoltageTest};

const BLACK: u32 = 0x16212b;
const RED: u32 = 0xdc3429;
const YELLOW: u32 = 0xffb61b;
// Hang the meter on the free side of the terminal bank. The single-head
// pedestal has its cable cassette on the left when seen from the rear.
pub(in crate::live::garage) fn meter(model: usize) -> Vec3 {
    vec3(if model == 1 { -0.131 } else { 0.131 }, 0.070, 0.037)
}
const SOURCE: Vec3 = Vec3::new(0., 0.101, 0.032);
const DISPLAY: Vec3 = Vec3::new(0., 0.051, 0.026);
const AC_POINTS: &[Terminal] = &[A, B, Earth];
const DC_POINTS: &[Terminal] = &[A, B, C, Negative, Positive, Earth];

fn points(model: usize) -> &'static [Terminal] {
    if model == 1 { AC_POINTS } else { DC_POINTS }
}

fn point(model: usize, terminal: Terminal) -> Vec3 {
    match terminal {
        RefBlack => SOURCE + vec3(-0.026, -0.012, 0.020),
        RefRed => SOURCE + vec3(0.026, -0.012, 0.020),
        _ => {
            let i = points(model)
                .iter()
                .position(|&t| t == terminal)
                .expect("fitted terminal");
            cabinet::terminal(model, i)
        }
    }
}

fn legends(m: &mut Layers, model: usize, poles: Poles) {
    let k = cabinet::terminal_scale(model);
    for &terminal in points(model) {
        let index = match terminal {
            A if poles == Poles::PhaseNeutral => 4,
            B if poles == Poles::PhaseNeutral => 3,
            A => 0,
            B => 1,
            C => 2,
            Earth => 5,
            Negative => 6,
            Positive => 7,
            _ => unreachable!(),
        };
        m.ink.label(
            point(model, terminal) + vec3(0., 0.018, -0.0046) * k,
            vec2(0.026, 0.014) * k,
            false,
            [512 + index * 108, 2960, 108, 64],
        );
    }
}

fn equipment(at: Vec3) -> Layers {
    let mut m = Layers::default();
    let b = &mut m.enamel;
    let p = |x, y, z| at + vec3(x, y, z);
    // High-visibility protective boot, stepped bezel, LCD and range dial.
    b.plate(at, vec3(0.105, 0.187, 0.040), 0.009, YELLOW);
    b.plate(p(0., 0., 0.017), vec3(0.092, 0.171, 0.012), 0.005, BLACK);
    m.lit.plate(
        p(0., 0.051, 0.022),
        vec3(0.082, 0.039, 0.006),
        0.002,
        0xc2e8d9,
    );
    m.ink.label(
        p(0., 0.077, 0.0235),
        vec2(0.067, 0.008),
        false,
        [1272, 3024, 384, 48],
    );
    for i in 0..4 {
        b.plate(
            p(-0.0315 + i as f32 * 0.021, 0.021, 0.024),
            vec3(0.015, 0.008, 0.006),
            0.002,
            [0x687985, 0x426b84, 0x687985, YELLOW][i],
        );
    }
    b.disc(p(0., -0.015, 0.025), 0.024, 0.006, 0x515b61);
    b.disc(p(0., -0.015, 0.030), 0.022, 0.007, 0x27343c);
    b.plate(
        p(0., -0.015, 0.036),
        vec3(0.012, 0.043, 0.009),
        0.003,
        0x485159,
    );
    b.plate(
        p(0., 0.000, 0.041),
        vec3(0.003, 0.009, 0.001),
        0.0004,
        YELLOW,
    );
    for n in -5..=5 {
        let (x, y) = (n as f32 * 0.417).sin_cos();
        b.disc(
            p(0.029 * x, -0.015 + 0.029 * y, 0.0235),
            0.0016,
            0.001,
            0xf6efcd,
        );
    }
    m.ink.label(
        p(0.002, -0.048, 0.0235),
        vec2(0.063, 0.008),
        false,
        [1656, 3024, 392, 48],
    );
    // The two sprung jacks on the proving unit are distinct from the
    // labelled terminals on the cabinet and from the meter's input plugs.
    b.plate(SOURCE, vec3(0.112, 0.075, 0.032), 0.008, 0x177475);
    b.plate(
        SOURCE + Vec3::Z * 0.014,
        vec3(0.103, 0.066, 0.007),
        0.003,
        BLACK,
    );
    m.ink.label(
        SOURCE + vec3(0., 0.018, 0.018),
        vec2(0.091, 0.015),
        false,
        [1376, 2960, 384, 64],
    );
    for (t, side, paint) in [(RefBlack, -1., BLACK), (RefRed, 1., RED)] {
        let socket = point(1, t);
        b.disc(socket - Vec3::Z * 0.0017, 0.013, 0.003, 0xe3e0cf);
        b.disc(socket, 0.011, 0.001, paint);
        b.disc(socket + Vec3::Z * 0.0006, 0.006, 0.0004, 0x050909);
        let plug = p(side * 0.025, -0.066, 0.023);
        b.disc(plug, 0.011, 0.003, 0xd5e6dd);
        b.disc(plug + Vec3::Z * 0.006, 0.009, 0.011, paint);
        b.rod(
            plug + Vec3::Z * 0.009,
            plug + vec3(0., -0.026, 0.010),
            0.006,
            paint,
        );
        let lead = std::array::from_fn::<_, 22, _>(|i| {
            let t = i as f32 / 21.;
            plug + vec3(
                (0.028 * side - 0.029) * t * t,
                -0.023 - t * 0.45,
                0.010 + t * t * 0.105,
            )
        });
        b.tube(&lead, 0.0027, paint);
    }
    m
}

fn probe(red: bool) -> Layers {
    let mut m = Layers::default();
    let b = &mut m.enamel;
    let paint = if red { RED } else { BLACK };
    // Tip, shroud, finger guard, ribbed grip and flexible strain relief.
    for (z0, z1, r, color) in [
        (-0.002, 0.008, 0.0018, 0xc0c4b3),
        (0.006, 0.030, 0.0034, paint),
        (0.029, 0.064, 0.005, paint),
        (0.062, 0.071, 0.008, paint),
        (0.070, 0.074, 0.023, paint),
        (0.074, 0.188, 0.0175, paint),
        (0.188, 0.213, 0.007, paint),
        (0.213, 0.30, 0.0027, paint),
    ] {
        b.rod(Vec3::Z * z0, Vec3::Z * z1, r, color);
    }
    for i in 0..6 {
        b.disc(Vec3::Z * (0.08 + i as f32 * 0.007), 0.0185, 0.002, 0x38424c);
    }
    m
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::live) enum Piece {
    Case,
    Value(Option<u16>),
    Units(Mode),
    Lead(bool),
}

pub(super) fn spawn(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    finish: &Finish,
    display: &Finish,
    model: usize,
    device: Breaker,
) {
    let mut labels = Layers::default();
    legends(&mut labels, model, device.poles);
    labels.draw(parent, meshes, finish, None);
    let mut place = |part, m: Layers| {
        let surface = if matches!(part, Piece::Value(_) | Piece::Units(_)) {
            display
        } else {
            finish
        };
        parent
            .spawn((
                part,
                Name::new("Voltage test kit"),
                Transform::default(),
                Visibility::Hidden,
                Pickable::IGNORE,
            ))
            .with_children(|p| m.draw(p, meshes, surface, None));
    };
    let at = meter(model);
    place(Piece::Case, equipment(at));
    for (i, reading) in [Some(0), Some(220), Some(240), Some(480), None]
        .into_iter()
        .enumerate()
    {
        if reading.is_some_and(|v| v != 0 && v != 240 && v != device.volts) {
            continue;
        }
        let mut m = Layers::default();
        m.ink.label(
            at + DISPLAY - Vec3::X * 0.011,
            vec2(0.055, 0.028),
            false,
            [512 + i * 152, 3024, 152, 48],
        );
        place(Piece::Value(reading), m);
    }
    for (i, mode) in [Mode::Ac, Mode::Dc].into_iter().enumerate() {
        let mut m = Layers::default();
        m.ink.label(
            at + DISPLAY + Vec3::X * 0.027,
            vec2(0.021, 0.011),
            false,
            [1760 + i * 144, 2960, 144, 64],
        );
        place(Piece::Units(mode), m);
    }
    for red in [false, true] {
        place(Piece::Lead(red), probe(red));
    }
}

/// Withdraw before sliding sideways. A lead that stays on a terminal
/// stays planted as the other moves. The gloves use this same transform.
pub(in crate::live::garage) fn lead(
    model: usize,
    test: VoltageTest,
    red: bool,
) -> Option<Transform> {
    let side = if red { 1. } else { -1. };
    let target = |stage: Stage| {
        stage
            .sockets()
            .map(|pair| point(model, pair[usize::from(red)]))
    };
    let from = test.previous().and_then(target);
    let to = target(test.stage());
    if from.is_none() && to.is_none() {
        return None;
    }
    let free = vec3(0.113 * side, -0.32, 0.175);
    let t = if to.is_none() {
        test.fraction()
    } else {
        (test.fraction() / 0.40).min(1.)
    };
    let s = t * t * (3. - 2. * t);
    let mut tip = from.unwrap_or(free).lerp(to.unwrap_or(free), s);
    if from != to {
        tip.z += (std::f32::consts::PI * t).sin() * 0.035;
    }
    Some(
        Transform::from_translation(tip).with_rotation(Quat::from_euler(
            EulerRot::ZXY,
            side * 0.63,
            1.12,
            0.,
        )),
    )
}

pub(super) fn animate(
    garage: Res<Garage>,
    mut lens: Query<(
        &crate::live::Orbit,
        &mut bevy::post_process::dof::DepthOfField,
    )>,
    mut parts: Query<(&Piece, &mut Transform, &mut Visibility)>,
) {
    let Some(s) = garage.active.as_ref() else {
        return;
    };
    let test = s
        .work()
        .measuring()
        .filter(|t| t.kit_out() && !s.wide && !s.travelling());
    if test.is_some()
        && let Ok((orbit, mut lens)) = lens.single_mut()
    {
        // The meter hangs in front of the recessed terminals. Keep both
        // planes readable through the close-up focus change.
        lens.focal_distance = orbit.distance;
        lens.aperture_f_stops = 16.;
    }
    let reading = test.and_then(|t| t.reading(s.electrical.breaker(s.work().board, Circuit::Bay)));
    for (&piece, mut xf, mut vis) in &mut parts {
        let local = test.and_then(|test| match piece {
            Piece::Case => Some(Transform::IDENTITY),
            Piece::Value(v) => (reading.map(|r| r.0) == v).then_some(Transform::IDENTITY),
            Piece::Units(mode) => {
                (reading.map(|r| r.1) == Some(mode)).then_some(Transform::IDENTITY)
            }
            Piece::Lead(red) => lead(s.model, test, red),
        });
        if let Some(local) = local {
            xf.set_if_neq(local);
            vis.set_if_neq(Visibility::Inherited);
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::{
        components::{Charger, ChargerType},
        resources::{SiteArchetype, SiteId, SiteState},
        systems::garage::{Action, Board, Location, Quote, Work},
    };

    #[test]
    fn both_tips_meet_the_marked_contacts_on_closed_and_reopened_jobs() {
        let site = SiteState::new(
            SiteId(1),
            SiteArchetype::ParkingLot,
            "First Street".into(),
            500.,
            1.,
            1,
            (8, 8),
        );
        for model in 1..=crate::live::charger::MCS {
            let c = Charger {
                charger_type: if model == 1 {
                    ChargerType::AcLevel2
                } else {
                    ChargerType::DcFast
                },
                ..default()
            };
            for (door, rear) in [(false, false), (true, false), (true, true)] {
                if rear && model == 1 {
                    continue; // Only the DC rack has a serviceable branch guard.
                }
                let mut w = Work::new(&c, Quote::new(&c, &site, 0, false), false, Board::default());
                w.arrive(Location::Bay);
                w.suspended = true;
                w.barriers = true;
                w.off = true;
                w.lock = true;
                w.tag = true;
                w.door = door;
                w.power.rear_open = rear;
                w.power.guard_up = rear;
                w.recheck = door;
                w.act(Action::Check, 0., || panic!("unexpected exposure"))
                    .unwrap();
                let pose = cabinet::Pose {
                    door: if door { 1. } else { 0. },
                    ..default()
                };
                let origin = cabinet::target(model, &pose, cabinet::Part::Isolation);
                let face = cabinet::test_block(model).rotation;
                assert_eq!(origin, cabinet::test_block(model).translation);
                assert!(origin.z < 0. && (face * Vec3::Z).z < -0.99);
                let mut touched = vec![];
                while let Some(test) = w.measuring() {
                    if rear {
                        assert_eq!(test.hatch(), 1.);
                    }
                    if test.contact() {
                        assert_eq!(test.hatch(), 1.);
                        let pair = test.stage().sockets().unwrap();
                        assert_ne!(pair[0], pair[1]);
                        let mut grips = [Vec3::ZERO; 2];
                        for (i, t) in pair.into_iter().enumerate() {
                            let tip = lead(model, test, i == 1).unwrap();
                            let contact = origin + face * point(model, t);
                            let actual = origin + face * tip.translation;
                            assert!(actual.distance(contact) < 0.0001);
                            grips[i] = tip.transform_point(Vec3::Z * 0.138);
                            if !touched.contains(&t) {
                                touched.push(t)
                            }
                        }
                        assert!(grips[0].distance(grips[1]) > 0.13);
                    }
                    w.tick(1. / 60.);
                }
                assert!(w.verified && !w.recheck);
                assert_eq!(
                    (w.door, w.power.rear_open, w.power.guard_up),
                    (door, rear, rear)
                );
                assert!(points(model).iter().all(|t| touched.contains(t)));
                assert!(touched.contains(&RefBlack) && touched.contains(&RefRed));
            }
        }
    }
}
