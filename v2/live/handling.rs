//! The optional 3D handoff between parking, power dispatch and departure.
//! One shared sample drives the occupant, the vehicle's moving panels and
//! the station's lead. ChargeOps still decides whether a session can start,
//! how much power it gets, and when it should stop.
use super::{Scene, ViewMode, charger, equipment, people, traffic};
use bevy::{camera::visibility::VisibilitySystems, prelude::*};
use kilowatt_tycoon::{
    components::{
        BelongsToSite, Charger, ConnectorOperation, Driver, DriverState, PlugPhase, VehicleType,
    },
    resources::{BuildState, GameClock, MultiSiteManager, SiteGrid},
    states::AppState,
    systems::{PhysicalConnections, release_connector},
};
use std::collections::HashMap;

mod greeting;
mod latch;
mod lens;
mod path;
mod plan;
mod rescue;
pub(super) use rescue::{Helper, Rescue, reset_contact};
pub(super) mod sound;
pub(super) use plan::Plan;

#[derive(SystemSet, Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub(super) struct Stage;

pub(super) fn install(app: &mut App) {
    sound::install(app);
    app.insert_resource(PhysicalConnections)
        .init_resource::<Handling>()
        .init_resource::<kilowatt_tycoon::resources::ServiceContact>()
        .add_systems(
            PostUpdate,
            reset_contact
                .after(super::sync_camera)
                .before(TransformSystems::Propagate),
        )
        .add_systems(
            PostUpdate,
            advance
                .in_set(Stage)
                .after(traffic::Track)
                .before(VisibilitySystems::CheckVisibility),
        )
        .add_systems(Last, pace);
}

/// One day at normal speed lasts a minute. In the overview a whole handling
/// sequence takes about one second. Following a customer restores human pace.
pub(super) const ACTION_RATE: f32 = 12.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VisitStep {
    Exit,
    Approach,
    Lift,
    Carry,
    OpenCover,
    Insert,
    Reseat,
    Check,
    StepAway,
    Waiting,
    Retrieve,
    Extract,
    Stuck,
    CloseCover,
    ReturnLead,
    Dock,
    BackToDoor,
    Board,
}

impl VisitStep {
    pub fn label(self) -> &'static str {
        match self {
            Self::Exit => "Getting out",
            Self::Approach => "Walking to charger",
            Self::Lift => "Taking connector",
            Self::Carry => "Pulling cable",
            Self::OpenCover => "Opening charge port",
            Self::CloseCover => "Closing charge port",
            Self::Insert => "Plugging in",
            Self::Reseat => "Loose fit · Trying again",
            Self::Check => "Checking the latch",
            Self::StepAway | Self::Waiting => "Charging",
            Self::Retrieve => "Returning to vehicle",
            Self::Extract => "Unplugging",
            Self::Stuck => "Connector stuck",
            Self::ReturnLead => "Bringing cable back",
            Self::Dock => "Stowing connector",
            Self::BackToDoor => "Walking back",
            Self::Board => "Getting in",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct HandlingPose {
    pub body: Transform,
    pub bounds: (f32, f32, f32),
    pub side: f32,
    pub root: Transform,
    pub plug: Transform,
    pub board: Option<f32>,
    pub door: f32,
    pub lid: f32,
    pub latch: f32,
    /// The controller still reports a locked head, even during a pull.
    pub caught: bool,
    pub rescue: Option<Rescue>,
    pub action: people::ServiceAction,
    pub step: VisitStep,
}

impl HandlingPose {
    /// White at rest, amber while mating, green on confirmation and
    /// red while assistance is required. Both ends change on the same frame.
    pub fn indicator(&self) -> usize {
        if self.caught {
            3
        } else if self.step == VisitStep::Stuck {
            2 // The operator has released it and the driver is returning.
        } else if self.latch > 0.1 || matches!(self.step, VisitStep::Reseat | VisitStep::Check) {
            1
        } else if self.stationed() {
            2
        } else {
            0
        }
    }

    pub fn stationed(&self) -> bool {
        matches!(
            self.step,
            VisitStep::Waiting | VisitStep::StepAway | VisitStep::Retrieve | VisitStep::Stuck
        )
    }
}

struct Visit {
    charger: Entity,
    plan: Plan,
    cursor: f32,
    powered: bool,
    interrupted: bool,
    turn: Option<plan::Turn>,
    latch: latch::Handoff,
    seen: bool,
}

impl Visit {
    fn frame(&self, returning: bool) -> HandlingPose {
        if let Some(frame) = self.latch.pose(&self.plan, self.cursor) {
            return frame;
        }
        if let Some(turn) = &self.turn {
            return self.plan.turning(self.cursor, turn);
        }
        // An interrupted insertion must back off from the exact depth
        // reached. The release tug only belongs to a fully seated plug.
        if returning && self.interrupted && self.cursor >= self.plan.align {
            let mut pose = self.plan.sample(self.cursor, false);
            pose.action.effort = 0.;
            pose.step = VisitStep::Extract;
            return pose;
        }
        self.plan.sample(self.cursor, returning)
    }

    fn advance(&mut self, phase: &mut PlugPhase, dt: f32, release: bool) -> bool {
        if release && *phase != PlugPhase::Returning {
            // Even a very short charge needs time to release the handle.
            // If interrupted before insertion, simply retrace the path.
            if *phase == PlugPhase::Seated && self.cursor < self.plan.end {
                self.cursor = (self.cursor + dt).min(self.plan.end);
                return false;
            }
            self.interrupted = *phase == PlugPhase::Fitting;
            if self.interrupted {
                self.turn = self.plan.turn_back(self.cursor);
            }
            *phase = PlugPhase::Returning;
            // Show the start of the walk back before the close view adjusts
            // the next timestep. This also protects fast, single-tick sessions.
            return false;
        }
        if *phase == PlugPhase::Returning {
            let mut remaining = dt;
            if let Some(turn) = &mut self.turn {
                remaining = turn.advance(dt);
                if remaining <= 0. {
                    return false;
                }
                self.turn = None;
            }
            self.cursor = (self.cursor - remaining).max(0.);
            self.cursor <= 0.
        } else {
            self.cursor = (self.cursor + dt).min(self.plan.end);
            if self.cursor >= self.plan.seat {
                *phase = PlugPhase::Seated;
            }
            false
        }
    }
}

#[derive(Resource, Default)]
pub(super) struct Handling {
    exchange: Option<greeting::Exchange>,
    quiet: f32,
    visits: HashMap<Entity, Visit>,
    poses: HashMap<Entity, HandlingPose>,
    cables: HashMap<Entity, Entity>,
    pub delta: f32,
}

impl Handling {
    pub fn path_frame(&self, id: Entity, metres: f32) -> Option<(Transform, f32, f32)> {
        let visit = self.visits.get(&id)?;
        if visit.turn.is_some() {
            return None;
        }
        visit.plan.path_frame(self.get(id)?.step, metres)
    }

    pub fn get(&self, id: Entity) -> Option<&HandlingPose> {
        self.poses.get(&id)
    }
    pub fn lead(&self, id: Entity) -> Option<(Entity, usize)> {
        let pose = self.get(id)?;
        Some((self.visits.get(&id)?.charger, usize::from(pose.side < 0.)))
    }
    pub fn floor(&self, id: Entity, point: Vec3) -> f32 {
        let Some(v) = self.visits.get(&id) else {
            return 0.;
        };
        let base = v.plan.base;
        let local = base.rotation.inverse() * (point - base.translation);
        super::bay::floor(local.xz())
    }
    pub fn deployment(&self, charger: Entity) -> Option<(Entity, &HandlingPose)> {
        let driver = *self.cables.get(&charger)?;
        Some((driver, self.get(driver)?))
    }
}

// Slowing the whole simulation for a followed action keeps moving traffic,
// energy, other visitors and the player's deadlines in sync. The meter shot
// never changes requested energy, power or the chosen dashboard speed.
fn pace(
    mode: Res<ViewMode>,
    state: Res<State<AppState>>,
    clock: Res<GameClock>,
    work: Res<Handling>,
    vehicles: Res<traffic::Poses>,
    mut time: ResMut<Time<Virtual>>,
    mut restore: Local<Option<f32>>,
) {
    // A cable inspection belongs to the dispenser, not the last driver
    // followed. Restore the chosen speed during charging and between visits.
    let subject = if mode.follow.enabled {
        mode.follow.target
    } else {
        mode.detail.and_then(|detail| {
            let super::management::View::Cable { .. } = detail.view else {
                return None;
            };
            let (driver, pose) = work.deployment(detail.unit)?;
            (pose.step != VisitStep::Waiting).then_some(driver)
        })
    };
    let factor = subject
        .filter(|_| {
            !mode.flat
                && state.get().is_simulation_active()
                && !clock.day_ending
                && !clock.in_service()
        })
        .map_or(1., |id| {
            if let Some(pose) = work.get(id) {
                if pose.step == VisitStep::Stuck {
                    work.visits
                        .get(&id)
                        .and_then(|v| v.latch.approach_rate)
                        .unwrap_or(1.)
                } else if pose.step == VisitStep::Waiting {
                    mode.follow.dwell_rate(id)
                } else {
                    1. / ACTION_RATE
                }
            } else if let Some(approach) = vehicles.parking.get(&id) {
                // Slow smoothly before the driver reaches the turn. Restore
                // full speed on the way out, or when changing subjects.
                0.32 + 0.68 * plan::ease(approach.distance, 7.6, 14.)
            } else {
                1.
            }
        });
    if factor < 1. {
        let normal = *restore.get_or_insert_with(|| time.relative_speed());
        time.set_relative_speed(normal * factor);
    } else if let Some(normal) = restore.take() {
        time.set_relative_speed(normal);
    }
}

#[allow(clippy::too_many_arguments)]
fn advance(
    mut commands: Commands,
    mut work: ResMut<Handling>,
    vehicles: Res<traffic::Poses>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    mut chargers: Query<(&mut Charger, &BelongsToSite)>,
    mut drivers: Query<(
        Entity,
        &Driver,
        &BelongsToSite,
        &GlobalTransform,
        Option<&mut ConnectorOperation>,
    )>,
    clock: Res<GameClock>,
    state: Res<State<AppState>>,
    build: Res<BuildState>,
    time: Res<Time>,
    crew: rescue::Crew,
    mode: Res<ViewMode>,
) {
    let dt = if state.get().is_simulation_active() && (build.is_open || clock.day_ending) {
        time.delta_secs() * clock.speed.drama_multiplier() * ACTION_RATE
    } else {
        0.
    };
    work.delta = dt;
    work.poses.clear();
    work.cables.clear();
    for (id, d, owner, gt, operation) in &mut drivers {
        // Also seat the plug for a restored already-charging session.
        if operation.is_none() && d.state != DriverState::Charging {
            continue;
        }
        let Some(pad) = operation
            .as_ref()
            .map(|op| op.charger)
            .or(d.assigned_charger)
        else {
            continue;
        };
        let live = scene.active && Some(owner.site_id) == scene.site;
        let hardware = chargers
            .get_mut(pad)
            .ok()
            .filter(|(_, o)| o.site_id == owner.site_id)
            .and_then(|(c, _)| Some((c.grid_position?, sites.get_site(owner.site_id)?, c)));
        let Some((cell, site, mut unit)) = hardware else {
            // A sold or despawned station cannot hold a departure indefinitely.
            commands.entity(id).try_remove::<ConnectorOperation>();
            continue;
        };
        let model = equipment::model_for(&unit);
        let variant = traffic::passenger(d.vehicle_type, id);
        let mut reset = work
            .visits
            .get(&id)
            .is_none_or(|v| v.charger != pad || v.plan.model != model);
        let visible = vehicles.body.get(&id).copied();
        // Plan from the stationary pier, not the heaving hull. Rebuilding
        // the walk every time a wave passes would restart the stroke.
        let pier = d
            .assigned_bay
            .filter(|_| d.vehicle_type == VehicleType::Speedboat);
        if pier.is_none()
            && let (Some(v), Some(body)) = (work.visits.get(&id), visible)
        {
            reset |= v.plan.body.rotation.dot(body.rotation).abs() < 0.9999
                || v.plan.body.translation.distance_squared(body.translation) > 0.0001;
        }
        if reset {
            // Each property has a stable local coordinate system. Invisible
            // sites and F6 continue their visits, including cleanup at closing.
            let map = Scene {
                active: live,
                site: Some(site.id),
                center: site.world_offset()
                    + SiteGrid::footprint_center(0, 0, site.grid.width, site.grid.height),
            };
            let base = equipment::mounting(&map, site, cell);
            let berthed = pier.map(|(x, y)| {
                let center = map.map(site.world_offset() + SiteGrid::grid_to_world(x, y));
                Transform::from_translation(center).with_rotation(base.rotation)
            });
            let body = berthed.or(visible).unwrap_or_else(|| {
                let p = d.assigned_bay.map_or_else(
                    || map.map(gt.translation().truncate()),
                    |(x, y)| map.map(site.world_offset() + SiteGrid::grid_to_world(x, y)),
                );
                let yaw = gt.rotation().to_euler(EulerRot::ZYX).0;
                let into_lane = if d.vehicle_type.pulls_through() {
                    Vec3::Z
                } else {
                    base.rotation * Vec3::Z
                };
                let nose = traffic::parked_nose(
                    d.vehicle_type,
                    Quat::from_rotation_y(yaw) * Vec3::NEG_Z,
                    into_lane,
                );
                let pull_in =
                    traffic::fit(d.vehicle_type, variant).pull_in(nose.dot(into_lane) > 0.);
                Transform::from_translation(p - into_lane * pull_in)
                    .with_rotation(Quat::from_rotation_y((-nose.x).atan2(-nose.z)))
                    .with_scale(Vec3::splat(if variant.is_some() {
                        traffic::CAR_SCALE
                    } else {
                        1.
                    }))
            });
            let existing = work
                .visits
                .get(&id)
                .filter(|v| v.charger == pad && v.plan.model == model);
            let active_lead = unit
                .connectors
                .engaged
                .or_else(|| existing.map(|v| usize::from(v.plan.side < 0.)))
                .or_else(|| {
                    unit.lead_set()
                        .mixed()
                        .then(|| unit.head_for(d.port()))
                        .flatten()
                });
            let mut plan = Plan::new(body, d.vehicle_type, variant, model, base, active_lead);
            let cursor = if let Some(v) = existing {
                plan.resume(&v.plan, v.cursor)
            } else {
                let index = usize::from(plan.side < 0.);
                plan.set_condition(unit.connectors.heads[index].wear());
                if operation
                    .as_ref()
                    .is_none_or(|op| op.phase != PlugPhase::Fitting)
                {
                    plan.end
                } else {
                    0.
                }
            };
            let visit = Visit {
                charger: pad,
                plan,
                cursor,
                powered: existing.is_some_and(|v| v.powered),
                interrupted: existing.is_some_and(|v| v.interrupted),
                turn: existing.and_then(|v| v.turn),
                latch: existing.map_or_else(default, |v| v.latch),
                seen: true,
            };
            work.visits.insert(id, visit);
        }
        let visit = work.visits.get_mut(&id).unwrap();
        visit.seen = true;
        let mut returning = false;
        if let Some(mut op) = operation {
            visit.powered |= d.state == DriverState::Charging;
            let release = matches!(
                d.state,
                DriverState::Leaving | DriverState::Complete | DriverState::LeftAngry
            ) || d.assigned_charger != Some(pad)
                || (d.state != DriverState::Charging
                    && (visit.powered || !unit.can_accept_driver()));
            let elapsed = if reset { 0. } else { dt };
            let was = op.phase;
            let mut phase = was;
            visit.latch.approach_rate = None;
            if live && phase == PlugPhase::Stuck && unit.connectors.jammed {
                let stance = visit.plan.service_stance();
                let worker = match crew.present(&scene, pad, stance) {
                    Some(rescue::Arrival::Near(rate)) if !mode.group_photo => {
                        visit.latch.approach_rate = Some(rate);
                        None
                    }
                    Some(rescue::Arrival::AtHandle(w))
                        if w != Helper::Operator || !mode.group_photo =>
                    {
                        Some(w)
                    }
                    _ => None,
                };
                if matches!(worker, Some(Helper::Technician(_)))
                    && visit.latch.tech_seconds.is_none()
                {
                    visit.latch.tech_seconds = crew.tech.repair_remaining();
                }
                visit.latch.attend(stance, worker, elapsed / ACTION_RATE);
            }
            let finished = visit.handle(&mut phase, elapsed, release, unit.connectors.jammed);
            if was != phase {
                op.phase = phase;
                if phase == PlugPhase::Seated {
                    let side = usize::from(visit.plan.side < 0.);
                    unit.mate_connector(side, site.service_strategy.maintenance_investment);
                }
            }
            if phase == PlugPhase::Returning
                && visit.plan.pins_clear(visit.cursor)
                && unit.connectors.engaged.is_some()
            {
                release_connector(&mut unit, clock.total_game_time);
            }
            if pier.is_some()
                && phase == PlugPhase::Stuck
                && elapsed > 0.
                && let Some((x, y)) = pier
            {
                let slip = kilowatt_tycoon::resources::marina::berth(
                    x,
                    y,
                    site.grid.width,
                    site.grid.height,
                );
                unit.apply_wave_load(&clock.lake, slip, 1.);
            }
            if finished {
                commands.entity(id).try_remove::<ConnectorOperation>();
                visit.seen = false;
                continue;
            }
            returning = matches!(op.phase, PlugPhase::Stuck | PlugPhase::Returning);
        } else if unit.is_charging {
            // A charging session that predates the 3D controller needs a
            // disconnection too. An existing engagement is idempotent.
            let side = usize::from(visit.plan.side < 0.);
            unit.mate_connector(side, site.service_strategy.maintenance_investment);
            visit.powered = true;
            commands.entity(id).try_insert(ConnectorOperation {
                charger: pad,
                phase: PlugPhase::Seated,
            });
        }
        if live && let Some(body) = visible {
            let mut frame = visit.frame(returning);
            frame.caught = unit.connectors.jammed;
            if pier.is_some() {
                visit.plan.follow_hull(&mut frame, body, visit.cursor);
            }
            work.poses.insert(id, frame);
            work.cables.insert(pad, id);
        }
    }
    work.visits.retain(|_, v| {
        if std::mem::take(&mut v.seen) {
            return true;
        }
        // Removal of a customer on reset must not keep the unit engaged.
        if let Ok((mut unit, _)) = chargers.get_mut(v.charger)
            && unit.connectors.engaged.is_some()
        {
            unit.cancel_stuck_connector();
            release_connector(&mut unit, clock.total_game_time);
        }
        false
    });
    let nearby = crew
        .host
        .single()
        .ok()
        .filter(|_| !mode.group_photo && mode.portrait.is_none());
    let beat = if mode.follow.enabled
        && mode
            .follow
            .target
            .and_then(|id| work.get(id))
            .is_some_and(|p| !matches!(p.step, VisitStep::Stuck | VisitStep::Waiting))
    {
        dt
    } else {
        dt / ACTION_RATE
    };
    work.acknowledge(&crew.hero, nearby.map(|p| p.translation), beat);
}

#[cfg(test)]
pub(super) mod tests;
