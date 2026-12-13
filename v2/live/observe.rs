//! Inspect a real visitor, member of staff or incident from the world view.
//! A close view of connector handling plays at walking speed.
use super::{
    Orbit, Scene, ViewMode,
    management::{BlockingModal, EnergyView},
    people::Actors,
    traffic::{self, Poses},
};
use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    shape::{Aabb3d, RayCast3d},
    ui::FocusPolicy,
};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{
        BelongsToSite, Charger, Driver, DriverState, Hacker, HackerAttackType, HackerPhase,
        HackerTarget, LeadWear, Robber, RobberPhase, StolenCable, Technician, TechnicianPhase,
        VehicleType,
    },
    helpers::{GamePointer, WorldProjection},
    resources::{
        BuildState, BuildTool, FleetContractManager, FleetVehicle, GameClock, HeroAssignment,
        MultiSiteManager, PlayerProfile, SelectedChargerEntity,
    },
    states::{AppState, SetupStep},
    systems::{
        GameSystemSet,
        ambient_traffic::AmbientVehicle,
        click_to_select_charger,
        power::{EmergencyFiretruck, FiretruckPhase},
    },
    ui,
};

mod incident;

#[derive(Component)]
pub(super) struct Caption;

#[derive(Default)]
pub(super) struct Follow {
    pub enabled: bool,
    pub next: bool,
    pub target: Option<Entity>,
    pub(super) restore: Option<Orbit>,
    framed: Option<Framing>,
    pub person: bool,
    pub manual: bool,
    meter: Option<Meter>,
    incident: incident::Shot,
}

/// A single cut to the live display on a paid visit. Slow the same virtual
/// clock as the handoff, once, and leave longer sessions at normal speed.
struct Meter {
    id: Entity,
    elapsed: f32,
    rate: f32,
    afloat: bool,
}

impl Meter {
    fn active(&self) -> bool {
        if self.afloat {
            (1.25..5.36).contains(&self.elapsed)
        } else {
            (0.32..2.96).contains(&self.elapsed)
        }
    }
}

impl Follow {
    pub(super) fn dwell_rate(&self, id: Entity) -> f32 {
        if self.manual {
            return 1.;
        }
        self.meter
            .as_ref()
            .filter(|m| m.id == id)
            .map_or(1. / super::handling::ACTION_RATE, |m| {
                let end = if m.afloat { 6.52 } else { 3.15 };
                let u = ((m.elapsed - end) / 0.30).clamp(0., 1.);
                m.rate.lerp(1., u * u * (3. - 2. * u))
            })
    }

    fn metering(&mut self, id: Entity, subjects: &Subjects, dt: f32) {
        use super::handling::VisitStep;
        if self.manual
            || self.person
            || !subjects
                .handling
                .get(id)
                .is_some_and(|p| p.step == VisitStep::Waiting)
        {
            self.meter = None;
            return;
        }
        let powered = || {
            let (driver, _) = subjects.drivers.get(id).ok()?;
            let charger = subjects.chargers.get(driver.assigned_charger?).ok()?;
            let kw = charger.current_power_kw;
            let kwh = driver.charge_needed_kwh - driver.charge_received_kwh;
            (charger.is_charging && kw > 0. && kwh > 0.).then_some((kw, kwh))
        };
        if self.meter.as_ref().is_none_or(|m| m.id != id) {
            let afloat = subjects.kind(id) == Some(VehicleType::Speedboat);
            let rate = powered().map_or(1., |(kw, kwh)| {
                let seconds =
                    kwh * 3600. / (kw * kilowatt_tycoon::resources::GameSpeed::Normal.multiplier());
                (seconds / if afloat { 7. } else { 3.6 }).clamp(0.012, 1.)
            });
            self.meter = Some(Meter {
                id,
                elapsed: 0.,
                rate,
                afloat,
            });
        }
        if let Some(meter) = &mut self.meter {
            meter.elapsed += dt * subjects.clock.speed.drama_multiplier();
        }
    }
}

#[derive(PartialEq)]
struct Framing {
    id: Entity,
    person: bool,
    stationed: bool,
    handling: bool,
}

fn caption(mut commands: Commands, server: Res<AssetServer>) {
    commands
        .spawn((
            Caption,
            BackgroundColor(Color::srgba(0.035, 0.075, 0.116, 0.96)),
            Node {
                border_radius: BorderRadius::all(px(8)),
                position_type: PositionType::Absolute,
                bottom: px(84),
                right: px(16),
                display: Display::None,
                padding: UiRect::axes(px(16), px(10)),
                max_width: percent(62),
                align_items: AlignItems::Center,
                column_gap: px(14),
                ..default()
            },
            FocusPolicy::Pass,
            Pickable::IGNORE,
        ))
        .with_child((
            Caption,
            Text::default(),
            TextFont {
                font: server.load("kw://v2/art/Lato-Bold.ttf").into(),
                font_size: FontSize::Px(16.),
                ..default()
            },
            TextColor(Color::srgb(0.94, 0.97, 1.)),
            FocusPolicy::Pass,
            Pickable::IGNORE,
        ));
}

/// Reuse the previous rendered frame's actor and vehicle transforms. Sources
/// are indexed by gameplay entity, so a rider can park, dismount and leave
/// without transferring the camera to a new game entity.
#[derive(SystemParam)]
pub(super) struct Subjects<'w, 's> {
    actors: Res<'w, Actors>,
    handling: Res<'w, super::handling::Handling>,
    contracts: Res<'w, FleetContractManager>,
    bookings: Query<'w, 's, &'static FleetVehicle>,
    clock: Res<'w, GameClock>,
    poses: Res<'w, Poses>,
    drivers: Query<'w, 's, (&'static Driver, &'static BelongsToSite)>,
    technicians: Query<'w, 's, &'static Technician>,
    thieves: Query<'w, 's, (&'static Robber, Has<StolenCable>)>,
    hosts: Query<'w, 's, &'static Transform, With<super::host::Host>>,
    hackers: Query<'w, 's, (&'static Hacker, Option<&'static HackerTarget>)>,
    patrol: Res<'w, super::host::Patrol>,
    hero: Res<'w, HeroAssignment>,
    leads: Res<'w, super::equipment::lead::Leads>,
    traffic: Query<'w, 's, &'static AmbientVehicle>,
    response: Query<'w, 's, &'static EmergencyFiretruck>,
    chargers: Query<'w, 's, &'static Charger>,
}

pub(super) fn body(kind: VehicleType) -> (Vec3, Vec3) {
    use VehicleType::*;
    let (nose, tail, width) = traffic::bounds(kind);
    // Mirrors extend beyond the body. Do not let their swept volume
    // swallow taps on someone standing next to the cab.
    let (width, height) = match kind {
        Compact => (width, 1.25),
        Sedan => (width, 1.15),
        Suv => (width, 1.41),
        Crossover => (width, 1.14),
        Pickup => (width, 1.69),
        Scooter | Motorcycle => (width, 1.21),
        Semi => (2.25, 3.45),
        Bus => (2.25, 3.02),
        Firetruck => (2.25, 2.76),
        Tractor => (width, 2.50),
        Snowmobile => (width, 1.22),
        Speedboat => (width, 1.46),
        CamperVan => (2.09, 2.77),
        HaulTruck => (width, 4.88),
        WheelLoader => (3.08, 3.67),
        Excavator => (width, 4.12),
        Bulldozer => (3.13, 3.72),
    };
    (
        vec3(0., height * 0.5, (nose + tail) * 0.5),
        vec3(width, height, tail - nose) * 0.5,
    )
}

// The measurements already include the model's scale. A long vehicle is
// rooted on its leading cell, not the center of the trailer.
fn depth(ray: Ray3d, pose: &Transform, (center, half): (Vec3, Vec3)) -> Option<f32> {
    let rotation = pose.rotation.inverse();
    let local = Ray3d::new(
        rotation * (ray.origin - pose.translation),
        rotation * ray.direction,
    );
    RayCast3d::from_ray(local, f32::INFINITY).aabb_intersection_at(&Aabb3d::new(center, half))
}

impl Subjects<'_, '_> {
    fn kind(&self, id: Entity) -> Option<VehicleType> {
        self.drivers
            .get(id)
            .map(|(d, _)| d.vehicle_type)
            .ok()
            .or_else(|| self.traffic.get(id).ok().map(|v| v.vehicle_type))
            .or_else(|| self.response.contains(id).then_some(VehicleType::Firetruck))
    }

    /// The camera and tap picker use the same physical bodies. In particular,
    /// a turning semi leaves real space between the tractor and trailer.
    pub(super) fn vehicle_boxes(&self, mut visit: impl FnMut(Entity, &Transform, (Vec3, Vec3))) {
        for (&id, pose) in &self.poses.body {
            let Some(kind) = self.kind(id) else { continue };
            if let Some(trailer) = self.poses.trailers.get(&id) {
                let (nose, tail, _) = traffic::bounds(kind);
                let box_for = |front: f32, rear: f32, bottom: f32, top: f32| {
                    (
                        vec3(0., (top + bottom) * 0.5, (front + rear) * 0.5),
                        vec3(1.12, (top - bottom) * 0.5, (rear - front) * 0.5),
                    )
                };
                visit(id, pose, box_for(nose, 0.59, 0., 3.26));
                visit(id, pose, box_for(0.59, traffic::TRACTOR_END, 0., 0.97));
                visit(
                    id,
                    trailer,
                    box_for(traffic::TRAILER_FRONT, tail, 0.22, 3.45),
                );
            } else {
                visit(id, pose, body(kind));
            }
        }
    }

    fn pick(&self, ray: Ray3d) -> Option<(Entity, bool)> {
        let mut nearest = self
            .actors
            .exterior
            .iter()
            .filter_map(|(&id, pose)| {
                depth(ray, pose, (Vec3::Y * 0.94, vec3(0.36, 0.94, 0.36))).map(|d| (d, id, true))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        self.vehicle_boxes(|id, pose, bounds| {
            if let Some(d) = depth(ray, pose, bounds)
                && nearest.is_none_or(|hit| d < hit.0)
            {
                nearest = Some((d, id, false));
            }
        });
        nearest.map(|(_, id, person)| (id, person))
    }

    fn status(&self, id: Entity, person: bool) -> String {
        if let Ok((driver, _)) = self.drivers.get(id) {
            let status = match driver.state {
                DriverState::Arriving => "Arriving",
                DriverState::Leaving => "Departing",
                DriverState::Complete => "Charged",
                DriverState::LeftAngry => "Left unserved",
                DriverState::WaitingForCharger | DriverState::Queued => "Waiting",
                DriverState::Frustrated => "Charger unavailable",
                DriverState::Charging => "Charging",
            };
            let name = if person {
                "Driver"
            } else {
                vehicle_name(driver.vehicle_type)
            };
            let frame = self.handling.get(id);
            let status = frame.map_or(status, |f| f.step.label());
            let mut line = format!("{name}    /    {status}");
            if let Some((unit, index)) = self.handling.lead(id)
                && let Ok(c) = self.chargers.get(unit)
            {
                let plug = c.connector_name();
                let side = if c.lead_count() == 2 {
                    [" A", " B"][index]
                } else {
                    ""
                };
                let wear = c.connectors.heads[index].wear();
                if c.connectors.jammed {
                    line = format!("{name}    /    Power off · Plug locked");
                } else if frame.is_some_and(|f| f.step == super::handling::VisitStep::Stuck) {
                    line = format!("{name}    /    Power off · Safe to unplug");
                } else if self.handling.thanking(id) {
                    line = format!("{name}    /    Thanking the operator");
                } else if self.handling.greeting(id) {
                    line = format!("{name}    /    Greeting the operator");
                }
                line.push_str(&format!("    ·    {plug}{side}  [I]"));
                if wear >= LeadWear::WORN {
                    line.push_str(&format!("    {}% wear", LeadWear::display_percent(wear)));
                } else if driver.vehicle_type == VehicleType::Speedboat
                    && frame.is_some_and(|f| f.step == super::handling::VisitStep::Waiting)
                {
                    line.push_str(&format!(
                        "    ·    Wave flex {:.1}%",
                        c.connectors.heads[index].flex * 100.
                    ));
                } else if frame.is_some_and(|f| f.step != super::handling::VisitStep::Waiting) {
                    line.push_str("   /   Slow motion");
                }
            }
            if let Ok(booking) = self.bookings.get(id) {
                if self.clock.game_time < booking.service_from
                    && driver.state == DriverState::Arriving
                {
                    let mut appointment = (*self.clock).clone();
                    appointment.game_time = booking.service_from;
                    line = format!(
                        "{name}    /    Booked for {}",
                        appointment.time_of_day_12h()
                    );
                }
                if let Some(agreement) = self
                    .contracts
                    .active
                    .iter()
                    .find(|agreement| agreement.def.id == booking.contract_id)
                {
                    line = format!("{}    ·    {line}", agreement.def.company_name);
                }
            }
            if driver.state == DriverState::Charging
                && let Some(c) = driver
                    .assigned_charger
                    .and_then(|e| self.chargers.get(e).ok())
            {
                line.push_str(&format!("    {:.1} kW", c.current_power_kw));
            }
            if driver.charge_received_kwh > 0. {
                line.push_str(&format!(
                    "    {:.1} / {:.1} kWh",
                    driver.charge_received_kwh, driver.charge_needed_kwh
                ));
            }
            line
        } else if let Ok(worker) = self.technicians.get(id) {
            let phase = match worker.phase {
                TechnicianPhase::WalkingToCharger => "On the way to the charger",
                TechnicianPhase::Working => "Repair in progress",
                TechnicianPhase::WalkingToExit | TechnicianPhase::Exited => "Job complete",
            };
            format!("Technician    /    {phase}")
        } else if let Ok((thief, stolen)) = self.thieves.get(id) {
            let phase = match thief.phase {
                RobberPhase::WalkingToCharger => "Approaching the charger",
                RobberPhase::Stealing => "Cable theft in progress",
                RobberPhase::Fleeing | RobberPhase::Gone if stolen => "Taking the cable for copper",
                RobberPhase::Fleeing | RobberPhase::Gone => "Theft prevented · Cable intact",
            };
            format!("{}    /    {phase}", thief.name)
        } else if let Ok((hacker, _)) = self.hackers.get(id) {
            let phase = match hacker.phase {
                HackerPhase::Infiltrating if hacker.attack_type == HackerAttackType::CableCut => {
                    "Approaching the charger"
                }
                HackerPhase::Infiltrating => "Entering the site",
                HackerPhase::Hacking if hacker.attack_type == HackerAttackType::CableCut => {
                    "Cutting the cable"
                }
                HackerPhase::Hacking => "Hack in progress",
                HackerPhase::Fleeing | HackerPhase::Gone => "Leaving the site",
            };
            format!("{}    /    {phase}", hacker.name)
        } else if let Ok(engine) = self.response.get(id) {
            let phase = match engine.phase {
                FiretruckPhase::Responding => "Responding to a fire",
                FiretruckPhase::Spraying => "Extinguishing the fire",
                FiretruckPhase::Returning => "Returning to base",
            };
            format!("Fire engine    /    {phase}")
        } else if let Ok(vehicle) = self.traffic.get(id) {
            format!(
                "{}    /    Passing traffic",
                vehicle_name(vehicle.vehicle_type)
            )
        } else {
            String::new()
        }
    }
}
fn vehicle_name(kind: VehicleType) -> &'static str {
    use VehicleType::*;
    match kind {
        Compact => "Compact",
        Sedan => "Sedan",
        Suv => "SUV",
        Crossover => "Crossover",
        Pickup => "Pickup",
        Bus => "Bus",
        Firetruck => "Fire engine",
        Semi => "Semi truck",
        Tractor => "Tractor",
        Snowmobile => "Electric snowmobile",
        Speedboat => "Speedboat",
        CamperVan => "Electric camper",
        HaulTruck => "Electric haul truck",
        WheelLoader => "Electric wheel loader",
        Excavator => "Electric excavator",
        Bulldozer => "Electric bulldozer",
        Scooter => "Scooter",
        Motorcycle => "Motorcycle",
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, caption).add_systems(
        PostUpdate,
        track
            .run_if(not(any_match_filter::<super::management::BlockingModal>))
            .before(super::sync_camera),
    );
    app.add_systems(
        Update,
        select
            .in_set(GameSystemSet::Input)
            .after(click_to_select_charger)
            .run_if(in_state(AppState::Playing)),
    );
}

#[allow(clippy::too_many_arguments)]
fn select(
    mut mode: ResMut<ViewMode>,
    subjects: Subjects,
    mut selection: ResMut<SelectedChargerEntity>,
    spaces: super::equipment::BayPicker,
    projection: WorldProjection,
    input: Res<GamePointer>,
    build: Res<BuildState>,
    energy: Res<EnergyView>,
    setup: Option<Res<SetupStep>>,
    tutorial: Res<kilowatt_tycoon::resources::TutorialState>,
    modals: Query<(), BlockingModal>,
    controls: Query<&Interaction, Without<ui::RadialMenuDismissLayer>>,
) {
    if !input.just_pressed
        || mode.flat
        || mode.photo.is_some()
        || mode.locations
        || energy.open
        || setup.is_some()
        || tutorial.current_step.is_some_and(|s| s.shows_modal())
        || !modals.is_empty()
        || build.selected_tool != BuildTool::Select
        || controls.iter().any(|v| *v != Interaction::None)
    {
        return;
    }
    let Some(ray) = input
        .screen_position
        .and_then(|p| projection.active()?.ray(p))
    else {
        return;
    };
    // A vehicle underneath a visible panel cannot be seen from above.
    // Keep explicit cabinet and fault-marker picks ahead of the roof.
    if selection.0.is_none()
        && let Some(id) = spaces.covered(ray)
    {
        selection.0 = spaces.toggle(id);
        mode.follow.enabled = false;
    } else if selection.0.is_none()
        && let Some((id, person)) = subjects.pick(ray)
    {
        mode.follow.enabled = true;
        mode.follow.target = Some(id);
        mode.follow.manual = false;
        mode.follow.person = person;
        mode.focus = None;
    } else {
        mode.follow.enabled = false;
        if selection.0.is_none()
            && let Some(id) = spaces.pick(ray)
        {
            selection.0 = Some(id);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn track(
    mut mode: ResMut<ViewMode>,
    mut orbit: Single<&mut Orbit>,
    mut caption: Single<&mut Text, With<Caption>>,
    mut panel: Single<(Entity, &mut Node), (With<Caption>, Without<Text>)>,
    mut cue: incident::Cue,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    subjects: Subjects,
    selected: Res<SelectedChargerEntity>,
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<AppState>>,
    setup: Option<Res<SetupStep>>,
    tutorial: Res<kilowatt_tycoon::resources::TutorialState>,
    time: Res<Time<Real>>,
) {
    let visible = !mode.flat
        && scene.active
        && setup.is_none()
        && *state.get() == AppState::Playing
        && !tutorial.current_step.is_some_and(|s| s.shows_modal());
    let reset =
        mode.reset || keys.just_pressed(KeyCode::Home) || sites.viewed_site_id != scene.site;
    let pan = mode.nav.frame.panning()
        || keys.any_pressed([
            KeyCode::KeyW,
            KeyCode::KeyS,
            KeyCode::KeyA,
            KeyCode::KeyD,
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
        ]);
    let ViewMode {
        connected,
        follow,
        focus,
        ..
    } = &mut *mode;
    if visible && keys.just_pressed(KeyCode::KeyF) {
        follow.enabled = !follow.enabled;
    }
    if reset || !visible || pan {
        follow.enabled = false;
    }
    let mut line = String::new();
    let mut offer = false;
    if follow.enabled {
        let next = std::mem::take(&mut follow.next) || keys.just_pressed(KeyCode::KeyN);
        if follow.target.is_none() || next {
            let mut candidates: Vec<_> = subjects
                .poses
                .body
                .keys()
                .copied()
                .filter_map(|id| {
                    let (d, owner) = subjects.drivers.get(id).ok()?;
                    if Some(owner.site_id) != scene.site {
                        return None;
                    }
                    Some((
                        (
                            selected.0.is_none() || selected.0 != d.assigned_charger,
                            if d.state == DriverState::Arriving {
                                2
                            } else {
                                3
                            },
                            id.index_u32(),
                        ),
                        id,
                    ))
                })
                .collect();
            // A selected dispenser comes first. Elsewhere active threats
            // are time-sensitive, so surface them ahead of routine visits.
            candidates.extend(subjects.actors.exterior.keys().filter_map(|&id| {
                let t = subjects.threat(id)?;
                if !t.cutting || t.escaping || subjects.chargers.get(t.charger).is_err() {
                    return None;
                }
                Some((
                    (
                        selected.0 != Some(t.charger),
                        if t.working { 0 } else { 1 },
                        id.index_u32(),
                    ),
                    id,
                ))
            }));
            candidates.sort_unstable_by_key(|(key, _)| *key);
            let index = candidates
                .iter()
                .position(|(_, id)| Some(*id) == follow.target)
                .map_or(0, |i| (i + 1) % candidates.len());
            follow.manual = false;
            follow.target = candidates.get(index).map(|(_, id)| *id);
            follow.person = follow
                .target
                .is_some_and(|id| subjects.threat(id).is_some());
        }
        if let Some(id) = follow.target {
            // Stay with the same customer when they get back into their car.
            let person = follow.person && subjects.actors.exterior.contains_key(&id);
            let pose = if person {
                subjects.actors.exterior.get(&id)
            } else {
                subjects.poses.body.get(&id)
            };
            if let Some(pose) = pose {
                let prior = follow.meter.as_ref().is_some_and(Meter::active);
                follow.metering(id, &subjects, time.delta_secs());
                let meter = follow.meter.as_ref().filter(|m| m.active());
                let stationed = subjects.actors.stationed.contains(&id);
                // During the manoeuvre keep the wheel stop and cabinet in
                // frame. A car-relative heading would rotate the camera
                // twice while a driver makes a single reverse turn.
                let display = meter.and_then(|m| subjects.handling.meter(id, m.elapsed, orbit.fit));
                let reverse = follow.incident.reverse;
                let incident = follow.incident.frame(
                    id,
                    &subjects,
                    &scene,
                    &sites,
                    time.delta_secs(),
                    orbit.fit,
                );
                let detail = display
                    .or(incident)
                    .or_else(|| subjects.handling.close(id, orbit.fit))
                    .or_else(|| {
                        let bay = subjects.poses.parking.get(&id)?;
                        let (_, half) = body(subjects.kind(id)?);
                        let weight = ((12. - bay.distance) / 8.).clamp(0., 1.);
                        let targets = bay.center - bay.lane * 1.38;
                        let focus = pose.translation.lerp(targets, weight * 0.61);
                        let eye = bay.lane * 0.74 + Vec3::X * (bay.lane.z * 0.95);
                        let long = half.z > 3.;
                        let mut row = Orbit {
                            focus: focus
                                + Vec3::Y * half.y
                                + if long { bay.lane * 2. } else { Vec3::ZERO },
                            distance: if long { 17.8 } else { 12.4 - weight * 2.05 },
                            pitch: 0.40 - 0.18 * weight,
                            yaw: eye.x.atan2(eye.z),
                            fit: orbit.fit,
                        };
                        // Ride the last few metres down to the driver's side.
                        // Keep the tyre and kerb visible as the suspension settles.
                        if !long {
                            let u = (1. - bay.distance / 3.18).clamp(0., 1.);
                            let t = u * u * (3. - 2. * u);
                            let side = *pose.left();
                            let back = *pose.back();
                            let eye = side + 0.29 * back;
                            let angle = (eye.x.atan2(eye.z) - row.yaw + std::f32::consts::PI)
                                .rem_euclid(std::f32::consts::TAU)
                                - std::f32::consts::PI;
                            row.yaw += angle * t;
                            row.pitch = row.pitch.lerp(0.155, t);
                            row.distance = row.distance.lerp(4.74, t);
                            row.focus = row.focus.lerp(
                                pose.translation + side * 0.42 - bay.lane * 0.70 + Vec3::Y * 0.60,
                                t,
                            );
                        }
                        Some(row)
                    });
                let framing = Framing {
                    id,
                    person,
                    stationed,
                    handling: detail.is_some(),
                };
                let (center, distance, pitch, direction) = if person {
                    let side = subjects
                        .poses
                        .body
                        .get(&id)
                        .and_then(|t| (pose.translation - t.translation).try_normalize());
                    let face = pose.rotation * Vec3::Z;
                    let look = side.map_or_else(
                        || Quat::from_rotation_y(if stationed { 1.36 } else { 1.05 }) * face,
                        |out| out + 0.64 * face,
                    );
                    // At the panel include both hands and the service face.
                    if stationed && side.is_none() {
                        (Vec3::Y * 1.05 + Vec3::Z * 0.30, 5.6, 0.19, look)
                    } else {
                        (Vec3::Y * 0.98, 6.25, 0.24, look)
                    }
                } else {
                    let kind = subjects.kind(id).unwrap_or_default();
                    let (center, half) = body(kind);
                    // Aim across the driver's shoulder rather than putting
                    // the entire trailer between the camera and its owner.
                    let mut side = if half.z > 3. { 1.06 } else { 0.86 };
                    if stationed && let Some(guest) = subjects.actors.exterior.get(&id) {
                        let local =
                            pose.rotation.inverse() * (guest.translation - pose.translation);
                        side *= -local.x.signum();
                    }
                    let direction = pose.rotation * Quat::from_rotation_y(side) * Vec3::NEG_Z;
                    (center, 5.7 + 2.55 * half.z, 0.385, direction)
                };
                let mut p = pose.translation + pose.rotation * center;
                if !person && let Some(trailer) = subjects.poses.trailers.get(&id) {
                    let tail = Vec3::Z * traffic::bounds(VehicleType::Semi).1;
                    p += 0.5 * (trailer.transform_point(tail) - pose.transform_point(tail));
                }
                if let Some(detail) = detail {
                    p = detail.focus;
                }
                if let Some(detail) = detail.filter(|_| !follow.manual) {
                    follow.restore.get_or_insert(**orbit);
                    // A continuous orbit to the reverse angle would cross
                    // the cabinet and operator. Cut between the two aisles.
                    if prior != display.is_some() || reverse != follow.incident.reverse {
                        **orbit = detail;
                    }
                    follow.framed = Some(framing);
                    *focus = Some(detail);
                } else if follow.framed.as_ref() != Some(&framing)
                    && (!follow.manual || detail.is_none())
                {
                    follow.restore.get_or_insert(**orbit);
                    follow.framed = Some(framing);
                    *focus = Some(Orbit {
                        focus: p,
                        distance,
                        pitch,
                        yaw: direction.x.atan2(direction.z),
                        fit: orbit.fit,
                    });
                }
                if let Some(destination) = focus {
                    destination.focus = p;
                } else {
                    let blend = 1. - (-time.delta_secs() * 18.).exp();
                    orbit.focus = if orbit.focus.distance_squared(p) > 12. * 12. {
                        p
                    } else {
                        orbit.focus.lerp(p, blend)
                    };
                }
                line = subjects.status(id, person);
                if person && !line.is_empty() {
                    offer = subjects.intervention(id, &mut line);
                }
                // Transforms represent the last presented frame. Release
                // immediately if gameplay just removed the source entity.
                if line.is_empty() {
                    follow.enabled = false;
                }
            } else if *connected
                && subjects
                    .drivers
                    .get(id)
                    .is_ok_and(|(_, owner)| Some(owner.site_id) == scene.site)
            {
                // A late join can already have a live visit and a Watch
                // button while the vehicle models are still loading.
                line = subjects.status(id, false);
            } else {
                follow.enabled = false;
            }
        } else {
            line = "Waiting for the next customer".into();
        }
    }
    if !follow.enabled {
        if let Some(home) = follow.restore {
            if !pan && !reset {
                // A new charger focus or a map change takes precedence over restoring.
                if selected.0.is_none() && visible {
                    *focus = Some(home);
                } else if !visible {
                    **orbit = home;
                    *focus = None;
                }
            } else {
                *focus = None;
            }
        }
        *follow = Follow::default();
    }
    // On narrow displays the incident label may wrap alongside the button.
    panel.1.max_width = percent(if offer { 92 } else { 62 });
    panel.1.display = if line.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    cue.sync(panel.0, offer, &mode);
    if caption.0 != line {
        caption.0 = line;
    }
}
