//! The nineteen seconds before the flock. Use real charging equipment and
//! contact poses without starting the shift. All positions are absolute so
//! stepping backwards over an edit restores the same grip, wheels and skis.
use super::*;
use crate::live::{
    equipment,
    handling::{Demonstration, Plan},
    people::{Contact, PlantDriver, Worker},
    terrain, traffic, vehicle,
};
use bevy::ecs::system::SystemParam;
use kilowatt_tycoon::components::{
    BelongsToSite, Charger,
    VehicleType::{Crossover, Snowmobile, Suv},
};
use std::f32::consts::PI;

const LODGE: Vec3 = vec3(-25.49, 0., -30.53);
const SUV: u32 = 2;
const ARRIVE: f32 = 310. / 30.;
const UNLOAD: f32 = 355. / 30.;
const PLUG: f32 = 13.;
const SEAT: [f32; 2] = [13.406, 15.34];

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (visit, extras, wheels)
            .after(Cue)
            .run_if(resource_exists::<Take>)
            .run_if(in_state(AppState::Playing)),
    );
}

#[derive(SystemParam)]
pub(super) struct Setup<'w, 's> {
    sites: Res<'w, MultiSiteManager>,
    chargers: Query<'w, 's, (Entity, &'static Charger, &'static BelongsToSite)>,
    cars: vehicle::Models<'w>,
}

pub(super) struct Tour {
    pub(super) stops: [(Entity, Plan); 2],
    // Leave real vehicles on the far side of both aisles during the
    // wide views. Their connectors use the same cable path as a visit.
    pub(super) parked: [(Entity, Plan); 3],
}

impl Setup<'_, '_> {
    pub(super) fn prepare(&self, scene: &Scene) -> Option<Tour> {
        if !self.cars.ready() {
            return None;
        }
        let lot = self.sites.active_site()?;
        let plan = |pad, bay, kind, variant: Option<u32>| {
            let (id, unit, _) = self
                .chargers
                .iter()
                .find(|(_, c, s)| s.site_id == lot.id && c.grid_position == Some(pad))?;
            let base = equipment::mounting(scene, lot, pad);
            let (x, y) = bay;
            let mark = scene.map(lot.world_offset() + SiteGrid::grid_to_world(x, y));
            let body = if variant.is_some() {
                let pull = traffic::fit(kind, variant).pull_in(false);
                Transform::from_translation(mark - Vec3::Z * pull)
                    .with_scale(Vec3::splat(traffic::CAR_SCALE))
            } else {
                Transform::from_translation(mark)
            };
            Some((
                id,
                Plan::new(
                    body,
                    kind,
                    variant,
                    equipment::model_for(unit),
                    base,
                    Some(0),
                ),
            ))
        };
        Some(Tour {
            stops: [
                plan((9, 7), (9, 6), Suv, Some(SUV))?,
                plan((9, 12), (10, 12), Snowmobile, None)?,
            ],
            parked: [
                plan((7, 7), (7, 6), Suv, Some(5))?,
                plan((13, 7), (13, 6), Crossover, Some(3))?,
                plan((13, 12), (14, 12), Snowmobile, None)?,
            ],
        })
    }
}

#[derive(Component)]
enum Exhibit {
    Vehicle(usize),
    Driver(usize),
}
#[derive(Component, Copy, Clone)]
enum Extra {
    Skier(usize),
    Bundle(usize),
    Passenger,
    Pair(usize),
    AtWheel,
}

impl Tour {
    pub(super) fn build(
        &self,
        p: &mut ChildSpawnerCommands,
        setup: &Setup,
        meshes: &mut Assets<Mesh>,
        stock: &mut sled::Library,
        parts: &Inlets,
    ) {
        let guest = |look| {
            let mut actor = Worker::new(look, 0.);
            actor.floor = Some(0.);
            actor
        };
        for (i, (unit, plan)) in self.stops.iter().enumerate() {
            let mut actor = if i == 0 {
                guest(4)
            } else {
                Worker::rider(2, 0.)
            };
            actor.floor = Some(0.);
            let driver = p
                .spawn((
                    Exhibit::Driver(i),
                    actor,
                    Transform::IDENTITY,
                    Visibility::Hidden,
                    Demonstration {
                        charger: *unit,
                        frame: None,
                    },
                ))
                .id();
            p.spawn((
                Exhibit::Vehicle(i),
                traffic::VehicleSource(driver),
                plan.body,
                Visibility::Hidden,
            ))
            .with_children(|vehicle| {
                if i == 0 {
                    traffic::coachwork(vehicle, &setup.cars, parts, SUV);
                    stock.crossbars(meshes, parts, vehicle);
                    vehicle.spawn((
                        Extra::AtWheel,
                        PlantDriver(Suv),
                        Transform::IDENTITY,
                        Visibility::Hidden,
                    ));
                    traffic::present_inlet(parts, vehicle, Suv, Some(SUV));
                } else {
                    stock.spawn(meshes, parts, vehicle, 0);
                    traffic::present_inlet(parts, vehicle, Snowmobile, None);
                }
            });
        }
        for ((unit, plan), (kind, model)) in
            self.parked
                .iter()
                .zip([(Suv, Some(5)), (Crossover, Some(3)), (Snowmobile, None)])
        {
            let driver = p
                .spawn(Demonstration {
                    charger: *unit,
                    frame: Some(plan.sample(plan.end, false)),
                })
                .id();
            p.spawn((
                traffic::VehicleSource(driver),
                plan.body,
                Visibility::Inherited,
            ))
            .with_children(|vehicle| {
                if let Some(model) = model {
                    traffic::coachwork(vehicle, &setup.cars, parts, model);
                    if kind == Suv {
                        stock.rack(meshes, parts, vehicle);
                    }
                } else {
                    stock.spawn(meshes, parts, vehicle, 1);
                }
                traffic::present_inlet(parts, vehicle, kind, model);
            });
        }
        for i in 0..2 {
            for what in [Extra::Pair(i), Extra::Bundle(i)] {
                p.spawn((what, Transform::IDENTITY, Visibility::Hidden))
                    .with_children(|prop| stock.pair(meshes, parts, prop, i));
            }
            p.spawn((
                Extra::Skier(i),
                guest([24, 27][i]),
                Transform::IDENTITY,
                Visibility::Hidden,
            ));
        }
        p.spawn((
            Extra::Passenger,
            guest(25),
            Transform::IDENTITY,
            Visibility::Hidden,
        ));
    }
}

fn approach(t: f32) -> f32 {
    4.28 * (11.71 - t).clamp(0., 1.54).powi(2)
}

fn vehicle_at(plan: &Plan, i: usize, t: f32) -> Transform {
    let mut pos = plan.body;
    if i == 0 {
        pos.translation.z += approach(t);
    }
    pos
}

type ExhibitPose = (
    &'static Exhibit,
    &'static mut Transform,
    &'static mut Visibility,
    Option<(&'static mut Worker, &'static mut Demonstration)>,
);

fn visit(take: Res<Take>, mut cast: Query<ExhibitPose>) {
    let Some(stage) = &take.tour else {
        return;
    };
    let t = take.time;
    for (role, mut at, mut show, actor) in &mut cast {
        *show = Visibility::Hidden;
        match *role {
            Exhibit::Vehicle(i) => {
                if !(ARRIVE..19.).contains(&t) {
                    continue;
                }
                *show = Visibility::Inherited;
                *at = vehicle_at(&stage.stops[i].1, i, t);
            }
            Exhibit::Driver(i) => {
                let (mut worker, mut demo) = actor.unwrap();
                demo.frame = None;
                if !([PLUG, 14.0][i]..19.).contains(&t) {
                    continue;
                }
                let plan = &stage.stops[i].1;
                let elapsed = t - SEAT[i];
                let cursor = if elapsed < 0. {
                    plan.seat + elapsed * (plan.seat - plan.align + 0.399) / [0.58, 1.34][i]
                } else {
                    (plan.seat + elapsed).min(plan.seat + 0.884)
                };
                let frame = plan.sample(cursor, false);
                demo.frame = Some(frame);
                *at = frame.root;
                *show = Visibility::Inherited;
                worker.time = t;
            }
        }
    }
}

fn wheels(
    take: Res<Take>,
    cast: Query<&Exhibit>,
    mut wheels: Query<(&ChildOf, &vehicle::Wheel, &mut Transform)>,
) {
    for (parent, wheel, mut local) in &mut wheels {
        if matches!(cast.get(parent.parent()), Ok(Exhibit::Vehicle(0))) {
            local.rotation =
                Quat::from_rotation_x(approach(take.time) / (wheel.radius * traffic::CAR_SCALE));
        }
    }
}

fn passenger(body: Transform, t: f32) -> Transform {
    let lift = ramp(t, 11.96, 12.845);
    Transform::from_translation(body.translation + vec3(-0.926 - lift * 0.362, 0., 0.08))
        .with_rotation(Quat::from_rotation_y(FRAC_PI_2 - 0.15 * lift))
}

fn luggage(body: Transform, i: usize, t: f32) -> Transform {
    let lift = if i == 0 { ramp(t, 11.957, 12.425) } else { 0. };
    let draw = if i == 0 { ramp(t, 12.146, 12.986) } else { 0. };
    let p = body.transform_point(vec3((i as f32 - 0.5) * 0.476, 1.716, 0.113));
    Transform::from_translation(
        p + vec3(
            -0.639 * draw - 0.348 * lift,
            0.203 * lift + 0.013 * draw,
            0.,
        ),
    )
    .with_scale(body.scale)
    .with_rotation(Quat::from_euler(
        EulerRot::XYZ,
        -0.084 * lift,
        -0.127 * draw,
        0.364 * draw,
    ))
}

fn skier(i: usize, t: f32) -> (Transform, f32) {
    let d = (1.506 - 0.107 * i as f32) * t;
    let at = skier_start(i) + vec3(1., 0., -0.073).normalize() * d;
    (
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y(1.64)),
        d,
    )
}

fn skier_start(i: usize) -> Vec3 {
    LODGE + vec3(-2.22 - i as f32 * 1.742, 0., -1.416 - i as f32 * 0.513)
}

fn carry(i: usize, t: f32) -> Transform {
    let (skier, d) = skier(i, t);
    shoulder(skier, d)
}

pub(in crate::live) fn shoulder(skier: Transform, d: f32) -> Transform {
    skier.mul_transform(
        Transform::from_xyz(0.286, 1.466 + 0.026 * (d * 8.46).sin(), 0.14)
            .with_scale(Vec3::splat(0.83))
            .with_rotation(Quat::from_euler(EulerRot::ZXY, 1.251, -0.225, 0.02)),
    )
}

pub(in crate::live) fn hold_skis(body: Transform, pair: Transform, arm: usize) -> Contact {
    let s = if arm == 0 { 1. } else { -1. };
    let spot = pair.transform_point(vec3(-0.106, 0.012, -0.377 * s));
    let local = body.rotation.inverse() * (spot - body.translation);
    Contact {
        along: Vec3::Z,
        inside: Vec3::NEG_Y,
        at: local,
        grip: 0.93,
    }
}

fn extras(
    take: Res<Take>,
    mut cast: Query<(&Extra, &mut Transform, &mut Visibility, Option<&mut Worker>)>,
) {
    let Some(stage) = &take.tour else {
        return;
    };
    let t = take.time;
    let car = vehicle_at(&stage.stops[0].1, 0, t);
    for (&role, mut at, mut visible, actor) in &mut cast {
        let here = match role {
            Extra::AtWheel => t < UNLOAD,
            Extra::Skier(_) | Extra::Bundle(_) => t < 8.5,
            Extra::Passenger => (UNLOAD..14.).contains(&t),
            Extra::Pair(i) => (ARRIVE..19.).contains(&t) && (i == 1 || t < 14.),
        };
        *visible = if here {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if !here {
            continue;
        }
        match role {
            Extra::Skier(i) => {
                let (pose, d) = skier(i, t);
                *at = pose;
                let mut person = actor.unwrap();
                person.time = t;
                person.metres = Some(d);
                person.hands[0] = Some(hold_skis(pose, carry(i, t), 0));
            }
            Extra::Bundle(i) => *at = carry(i, t),
            Extra::AtWheel => {}
            Extra::Passenger => {
                *at = passenger(car, t);
                let mut person = actor.unwrap();
                person.time = t;
                person.lean = 0.32 * (1. - ramp(t, 12.029, 12.474));
                person.hands = std::array::from_fn(|i| Some(hold_skis(*at, luggage(car, 0, t), i)));
            }
            Extra::Pair(i) => *at = luggage(car, i, t),
        }
    }
}

/// The last few strides are along the face of the canopy. Ease to a
/// standstill on the mark under the cornice before the first call.
pub(in crate::live) fn walk(t: f32) -> (f32, f32) {
    let p = (t - 15.897).clamp(0., 3.056);
    let fade = (p - 2.514).max(0.);
    (
        1.353 * (p - fade * fade / 1.084),
        1. - ramp(p, 2.514, 3.056),
    )
}

pub(in crate::live) fn presenter(t: f32) -> Transform {
    if t < 8.5 {
        return Transform::from_translation(LODGE)
            .with_rotation(Quat::from_rotation_y(-0.065 + 0.042 * ramp(t, 3.9, 4.59)));
    }
    let (metres, move_weight) = walk(t);
    let x = if t < 16. { 0. } else { metres - walk(19.).0 };
    Transform::from_translation(MARK + Vec3::X * x)
        .with_rotation(Quat::from_rotation_y(-0.068 + move_weight * 1.28))
}

/// The racetrack and its camera follow exactly the same clock.
pub(in crate::live) fn mountain_time(t: f32) -> f32 {
    // The jump runs at 60% speed, the timelapse over the rest of the
    // mountain returns to real time on the following cut.
    if t < 8.5 {
        t + 3.693
    } else if t < ARRIVE {
        12.193 + (t - 8.5) * 0.613
    } else {
        t + 7.245
    }
}

impl Tour {
    pub(super) fn lens(&self, t: f32) -> (Vec3, Vec3, f32) {
        if t < 8.5 {
            let open = ramp(t, 3.774, 4.468);
            let flight = ramp(t, 4.911, 8.924);
            let camera = LODGE
                + vec3(
                    -0.145 - 0.062 * open,
                    1.491 - 0.128 * open,
                    3.17 + 0.669 * open,
                );
            let target = LODGE + vec3(0.006, 1.531 - 0.125 * open, 0.134);
            // Boom up while the camera is still on the lodge apron.
            // Clear the lower roofs before the first crossing.
            let boom = 5.51 * ramp(t, 4.874, 6.08) * (1. - ramp(t, 6.113, 7.429));
            let eye = camera.lerp(vec3(-24., 22.93, 105.), flight)
                + Vec3::Y * (boom + 5.04 * (PI * flight).sin());
            let aim = target.lerp(vec3(17.5, 23.51, -34.), flight);
            return (eye, aim, 0.514 + 0.107 * open + 0.084 * flight);
        }
        if t < ARRIVE {
            let t0 = mountain_time(t);
            let ahead = terrain::racer(0, t0);
            let p = ahead.translation;
            let pass = ramp(t, 8.45, 10.39);
            let eye = vec3(
                43.53 + 3.52 * pass,
                4.983 - 2.303 * pass + 3.214 * ramp(t, 9.657, 10.356),
                p.z + 4.465 - 4.91 * pass,
            );
            return (eye, p + vec3(0., 0.902, 0.507), 0.504 - 0.12 * pass);
        }
        let car = &self.stops[0].1;
        if t < UNLOAD {
            let body = vehicle_at(car, 0, t).translation;
            let arrive = ramp(t, 10.333, 11.85);
            return (
                body + vec3(-4.81, 2.946, 6.397 - 1.766 * arrive),
                body + vec3(0., 1.193, -0.21),
                0.656,
            );
        }
        if t < PLUG {
            let u = ramp(t, 11.8, 13.);
            let car = car.body.translation;
            return (
                car + vec3(-3.234, 1.844 + 0.376 * u, -1.749),
                car + vec3(-0.625 - 0.253 * u, 1.462, 0.078),
                0.529,
            );
        }
        if t < 14. {
            let socket = car.socket.translation;
            return (
                socket + vec3(1.388, 0.607, 2.203),
                socket + vec3(0.274, 0.164, 0.),
                0.476,
            );
        }
        if t < 16. {
            let socket = self.stops[1].1.socket.translation;
            let push = ramp(t, 14.019, 15.349);
            return (
                socket + vec3(-2.941, 1.223, -3.37).lerp(vec3(-1.161, 0.462, -1.218), push),
                socket + vec3(-0.177, 0.207 - 0.119 * push, 0.),
                0.524 - 0.116 * push,
            );
        }
        let hero = presenter(t).translation;
        let u = ramp(t, 16.6, 19.13);
        (
            hero + vec3(-2.183 + 1.737 * u, 1.405, 2.447 + 0.608 * u),
            hero + vec3(0.24 - 0.209 * u, 1.39 + 0.143 * u, 0.),
            0.589 - 0.115 * u,
        )
    }
}
