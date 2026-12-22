//! Each site retains its operator, cart, walking route and active work order.
//! The only clock here is the fixed interval of the owning station.
use super::*;
use crate::{
    helpers::footpaths::{self, Footpaths},
    systems::technician::work,
};
use bevy::prelude::*;
use kwt_engine::{handling::ConnectorOperation, headless::StationRepairs};
use std::sync::Arc;

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "order", rename_all = "snake_case", deny_unknown_fields)]
pub enum Order {
    Move {
        #[cfg_attr(feature = "schema", schemars(with = "[f32; 2]"))]
        point: Vec2,
    },
    Stride {
        #[cfg_attr(feature = "schema", schemars(with = "[f32; 2]"))]
        direction: Vec2,
        run: bool,
    },
    Guard {
        outlet: usize,
    },
    Repair {
        outlet: usize,
        incident: u64,
        price: f32,
    },
    /// Power-cycle the cabinet for a software fault. Free, and works
    /// without a network connection.
    Restart {
        outlet: usize,
    },
    Cart {
        outlet: usize,
    },
    Restock,
    Recall,
    Stop,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
enum Goal {
    Point(Vec2),
    Guard,
    Repair {
        incident: u64,
        price: f32,
    },
    Restart,
    Cart,
    Locker,
    Collect,
    Stride {
        direction: Vec2,
        run: bool,
        remaining: u8,
    },
}

/// Positions are site-local metres, yaw is in radians. Entity ids are
/// local to a world's ECS. Only the physical address survives a restore.
#[derive(Clone, Serialize, Deserialize)]
pub struct Hero {
    pub kind: CharacterKind,
    pub position: Vec2,
    pub yaw: f32,
    pub metres: f32,
    pub assignment: HeroAssignment,
    pub pad: Option<(i32, i32)>,
    pub charger_id: Option<ChargerId>,
    /// Work belongs to a physical serial, even after a bay is refitted.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(super) serviced: std::collections::BTreeSet<u64>,
    pub destination: Option<Vec2>,
    pub running: bool,
    pub pushing: bool,
    goal: Option<Goal>,
    after_collection: Option<Goal>,
    corners: Vec<Vec2>,
    #[serde(skip)]
    surface: Option<(u64, Arc<Footpaths>)>,
}

pub(super) fn parts_paid(station: &Station, incident: u64) -> bool {
    station
        .world()
        .resource::<StationRepairs>()
        .dispatch_costs_recorded(RepairRequestId(incident))
}

fn repair_price(station: &Station, site: &SiteState, c: &Charger, incident: u64) -> Option<f32> {
    let price = HeroAssignment::quote(site, c)?;
    Some(if parts_paid(station, incident) {
        0.
    } else {
        price
    })
}

pub(crate) fn entrance(site: &SiteState) -> Vec2 {
    let at = SiteGrid::grid_to_world(0, site.grid.entry_pos.1);
    footpaths::projection(&site.grid).scene(at, 0.).xz() + vec2(-3.3, footpaths::MEETING_POINT - 2.)
}

fn locker(site: &SiteState) -> Vec2 {
    entrance(site) - Vec2::Y * 2.25
}

fn cart_at(site: &SiteState) -> Vec2 {
    match site.parts_cart.stop {
        CartStop::Entrance => entrance(site),
        CartStop::Locker => locker(site),
        CartStop::Bay(pad) => {
            footpaths::mounting(&footpaths::projection(&site.grid), &site.grid, pad)
                .transform_point(vec3(0.12, 0., 1.18))
                .xz()
        }
        CartStop::Parked { point, .. } => point,
    }
}

impl Hero {
    /// Whether this hero serviced the specified cabinet in this installation.
    pub fn has_serviced(&self, serial: u64) -> bool {
        self.serviced.contains(&serial)
    }

    pub fn route(&self) -> &[Vec2] {
        &self.corners
    }

    pub fn moving(&self) -> bool {
        self.goal.is_some()
    }

    /// A posted guard can release a trapped driver without parts. Reserve the
    /// same job while walking to the plug, including after a host restart.
    pub fn covering_jam(&self, outlet: &Outlet, incident: u64) -> bool {
        outlet.jammed
            && self.charger_id == Some(outlet.charger_id)
            && (self.assignment.activity != HeroActivity::Idle
                || matches!(self.goal, Some(Goal::Guard))
                || matches!(self.goal, Some(Goal::Repair { incident: id, .. }) if id == incident))
    }

    /// On the way to this incident or working on it. The technician stays
    /// away until the hero finishes, runs out of funds or is recalled.
    /// Standing guard is not a repair.
    pub fn helping(&self, outlet: &Outlet, incident: u64) -> bool {
        self.covering_jam(outlet, incident)
            || self.charger_id == Some(outlet.charger_id)
                && (self.assignment.requested
                    || matches!(self.goal, Some(Goal::Repair { incident: id, .. }) if id == incident))
    }

    pub fn restocking(&self) -> bool {
        matches!(self.goal, Some(Goal::Locker))
            || matches!(self.after_collection, Some(Goal::Locker))
    }

    pub(super) fn new(kind: CharacterKind, site: &SiteState) -> Self {
        Self {
            kind,
            position: entrance(site),
            yaw: -0.81,
            metres: 0.,
            assignment: default(),
            pad: None,
            charger_id: None,
            serviced: default(),
            destination: None,
            running: false,
            pushing: false,
            goal: None,
            after_collection: None,
            corners: vec![],
            surface: None,
        }
    }

    fn map(&mut self, station: &Station, site: &SiteState) -> Footpaths {
        let projection = footpaths::projection(&site.grid);
        let rev = station.site().installation;
        if self
            .surface
            .as_ref()
            .is_some_and(|(generation, _)| *generation != rev)
        {
            self.corners.clear();
        }
        if self
            .surface
            .as_ref()
            .is_none_or(|(generation, _)| *generation != rev)
        {
            let at = locker(site) - Vec2::X * 0.89;
            self.surface = Some((rev, Arc::new(Footpaths::new(site, projection, at))));
        }
        let mut floor = self.surface.as_ref().unwrap().1.as_ref().clone();
        for v in station.observations().active.values() {
            if let Some(bounds) = footpaths::passenger_bounds(v.vehicle) {
                let pose = Transform::from_translation(projection.scene(v.position.into(), 0.))
                    .with_rotation(Quat::from_rotation_y(v.heading));
                floor.vehicle(&pose, bounds);
            }
        }
        floor
    }

    fn target(&self, site: &SiteState, goal: Goal) -> Option<Vec2> {
        let point = match goal {
            Goal::Point(p) => p,
            Goal::Locker => locker(site),
            Goal::Collect => cart_at(site),
            Goal::Stride { .. } => return None,
            Goal::Guard | Goal::Cart | Goal::Repair { .. } | Goal::Restart => {
                let base =
                    footpaths::mounting(&footpaths::projection(&site.grid), &site.grid, self.pad?);
                let offset = match goal {
                    Goal::Guard => footpaths::guard_post(1.),
                    Goal::Cart => vec3(0.12, 0., 1.18),
                    _ => vec3(-0.28, 0., 1.03),
                };
                base.transform_point(offset).xz()
            }
        };
        Some(point)
    }

    pub(super) fn order(
        &mut self,
        station: &Station,
        site: &SiteState,
        game: &GameState,
        order: &Order,
    ) -> Result<(), &'static str> {
        let mut pad = None;
        let mut collect = None;
        let mut goal = match *order {
            Order::Stop => {
                if !self.moving() {
                    return Err("operator is no longer walking");
                }
                self.stop();
                return Ok(());
            }
            Order::Move { point } => {
                if !point.is_finite() || point.abs().max_element() > 2048. {
                    return Err("invalid destination");
                }
                Goal::Point(point)
            }
            Order::Recall => Goal::Point(entrance(site)),
            Order::Stride { direction, run } => {
                if !direction.is_finite() {
                    return Err("invalid direction");
                }
                // Expire a held key automatically if the tab disconnects.
                Goal::Stride {
                    direction: direction.normalize_or_zero(),
                    run,
                    remaining: 4,
                }
            }
            Order::Restock => {
                if site.parts_cart.full() {
                    return Err("cart already stocked");
                }
                Goal::Locker
            }
            Order::Guard { outlet }
            | Order::Cart { outlet }
            | Order::Repair { outlet, .. }
            | Order::Restart { outlet } => {
                pad = Some(*station.site().pads.get(outlet).ok_or("unknown outlet")?);
                match *order {
                    Order::Restart { .. } => {
                        let unit = station.entity(outlet)?;
                        let c = station
                            .world()
                            .get::<Charger>(unit)
                            .ok_or("missing cabinet")?;
                        if !HeroAssignment::can_restart(c) {
                            return Err("no software fault");
                        }
                        Goal::Restart
                    }
                    Order::Repair {
                        incident, price, ..
                    } => {
                        let unit = station.entity(outlet)?;
                        let c = station
                            .world()
                            .get::<Charger>(unit)
                            .ok_or("missing cabinet")?;
                        let quote =
                            repair_price(station, site, c, incident).ok_or("no hardware repair")?;
                        if station.incident(outlet) != Some(incident)
                            || !price.is_finite()
                            || price < quote
                        {
                            return Err("repair quote changed");
                        }
                        if game.ledger.shortfall(quote).is_some() {
                            return Err("not enough cash for parts");
                        }
                        if let Some(part) = c.current_fault.and_then(Spare::for_fault)
                            && (!site.parts_cart.at(pad) || !site.parts_cart.has(part))
                        {
                            return Err("bring a stocked cart first");
                        }
                        Goal::Repair {
                            incident,
                            price: quote,
                        }
                    }
                    Order::Cart { .. } => Goal::Cart,
                    Order::Guard { .. } if station.observations().outlets[outlet].jammed => {
                        return Err("use the current repair ticket for a stuck plug");
                    }
                    _ => Goal::Guard,
                }
            }
        };
        if matches!(goal, Goal::Cart | Goal::Locker) {
            collect = Some(goal);
            goal = Goal::Collect;
        }
        let mut next = self.clone();
        next.stop();
        next.pad = pad;
        next.charger_id = pad.and_then(|p| {
            station
                .observations()
                .outlets
                .iter()
                .find(|o| o.pad == p)
                .map(|o| o.charger_id)
        });
        next.goal = Some(goal);
        next.after_collection = collect;
        next.destination = next.target(site, goal);
        if let Some(point) = next.destination {
            let floor = next.map(station, site);
            next.corners = floor.path(next.position, point).ok_or("no walking route")?;
        }
        *self = next;
        Ok(())
    }

    fn stop(&mut self) {
        self.goal = None;
        self.after_collection = None;
        self.destination = None;
        self.pad = None;
        self.charger_id = None;
        self.pushing = false;
        self.running = false;
        self.corners.clear();
        self.assignment.clear();
    }

    pub(super) fn check_target(&mut self, station: &Station) {
        self.serviced.retain(|serial| {
            station
                .observations()
                .outlets
                .iter()
                .any(|o| o.charger_id.serial == *serial)
        });
        if self
            .charger_id
            .is_some_and(|id| station.outlet_index(id).is_err())
        {
            self.stop();
        }
    }

    pub(super) fn restore(&mut self, station: &Station) -> Result<(), &'static str> {
        if !self.position.is_finite() || self.corners.iter().any(|p| !p.is_finite()) {
            return Err("invalid operator route");
        }
        if self.charger_id.is_some() != self.pad.is_some() {
            return Err("missing hero post");
        }
        if let Some(charger) = self.charger_id {
            let outlet = station.outlet_index(charger)?;
            if Some(station.site().pads[outlet]) != self.pad {
                return Err("different hero post");
            }
            if self.assignment.activity != HeroActivity::Idle {
                self.assignment
                    .reattach(station.site().id, station.entity(outlet)?);
            }
        }
        Ok(())
    }

    pub(super) fn advance(
        &mut self,
        station: &mut Station,
        site: &mut SiteState,
        game: &mut GameState,
    ) -> Option<ChargerId> {
        let target = self
            .charger_id
            .and_then(|charger| station.outlet_index(charger).ok());
        if self.pad.is_some() && target.is_none() {
            self.stop();
            return None;
        }
        if let Some(goal) = self.goal {
            let floor = self.map(station, site);
            let from = self.position;
            if let Goal::Stride {
                direction,
                run,
                remaining,
            } = goal
            {
                // The last step still uses running speed, but the published
                // pose is idle once the input expires.
                self.running = run && remaining > 1;
                let speed = if run { 3.2 } else { footpaths::WALK_SPEED };
                self.position = floor.slide(from, direction * speed / HZ as f32);
                self.goal = (remaining > 1).then_some(Goal::Stride {
                    direction,
                    run,
                    remaining: remaining.saturating_sub(1),
                });
            } else if let Some(to) = self.destination {
                if self.corners.last().is_none_or(|p| !floor.clear(from, *p)) {
                    self.corners = floor.path(from, to)?;
                }
                let speed = if self.pushing {
                    1.45
                } else if matches!(goal, Goal::Point(_)) {
                    footpaths::WALK_SPEED
                } else {
                    footpaths::service_speed(footpaths::length(from, &self.corners))
                };
                self.running = speed > footpaths::WALK_SPEED;
                self.position = footpaths::step(from, &mut self.corners, speed / HZ as f32);
            }
            let delta = self.position - from;
            if delta.length_squared() > 1.0e-10 {
                self.metres += delta.length();
                self.yaw = delta.x.atan2(delta.y);
            }
            if self.pushing {
                site.parts_cart.stop = CartStop::Parked {
                    point: self.position,
                    yaw: self.yaw,
                };
            }
            if self.destination.is_some() && self.corners.is_empty() {
                self.goal = None;
                self.destination = None;
                self.running = false;
                self.pushing = false;
                match goal {
                    Goal::Collect => {
                        self.goal = self.after_collection.take();
                        self.destination = self.goal.and_then(|g| self.target(site, g));
                        self.pushing = true;
                    }
                    Goal::Cart => {
                        site.parts_cart.stop = CartStop::Bay(self.pad.unwrap());
                        self.pad = None;
                        self.charger_id = None;
                    }
                    Goal::Locker => {
                        site.parts_cart.stop = CartStop::Locker;
                        for spare in Spare::ALL {
                            site.parts_cart.restock(spare);
                        }
                    }
                    Goal::Guard | Goal::Repair { .. } | Goal::Restart => {
                        let Some(i) = target else {
                            self.stop();
                            return None;
                        };
                        let Ok(id) = station.entity(i) else {
                            self.stop();
                            return None;
                        };
                        let c = station.world().get::<Charger>(id).unwrap();
                        if let Goal::Repair { incident, price } = goal {
                            if station.incident(i) != Some(incident)
                                || repair_price(station, site, c, incident)
                                    .is_none_or(|cost| cost > price)
                            {
                                self.stop();
                                return None;
                            }
                            self.assignment.assign_repair(site.id, id);
                        } else if goal == Goal::Restart {
                            if !HeroAssignment::can_restart(c) {
                                self.stop();
                                return None;
                            }
                            self.assignment.assign_repair(site.id, id);
                        } else {
                            self.assignment.assign(site.id, id);
                        }
                        let at = footpaths::mounting(
                            &footpaths::projection(&site.grid),
                            &site.grid,
                            self.pad.unwrap(),
                        );
                        let d = at.translation.xz() - self.position;
                        self.yaw = d.x.atan2(d.y);
                    }
                    _ => {}
                }
            }
        }
        let (_, id) = self.assignment.target()?;
        let now = station.tick() as f32 / HZ as f32;
        let w = station.world_mut();
        let profile = PlayerProfile {
            character: Some(self.kind),
            ..default()
        };
        let op = w
            .query::<(Entity, &ConnectorOperation)>()
            .iter(w)
            .find(|(_, op)| op.charger == id)
            .map(|(e, op)| (e, op.phase));
        let mut repaired = None;
        w.resource_scope(|w, mut requests: Mut<StationRepairs>| {
            w.resource_scope(|w, tech: Mut<TechnicianState>| {
                let Some(mut c) = w.get_mut::<Charger>(id) else {
                    self.stop();
                    return;
                };
                if !c.connectors.service
                    && let Some((_, spare)) = work(
                        &mut self.assignment,
                        site,
                        game,
                        &profile,
                        &mut c,
                        &tech,
                        &mut requests,
                        op,
                        None,
                        now,
                        1. / HZ as f32,
                    )
                {
                    let recovery = site
                        .site_upgrades
                        .oem_tier
                        .reliability_recovery_multiplier();
                    if HeroAssignment::can_restart(&c) {
                        c.restart_on_site(now, recovery);
                    } else {
                        requests.complete_fault(id, &mut c, now, recovery);
                    }
                    if let Some(part) = spare {
                        site.parts_cart.consume(part);
                    }
                    repaired = self.charger_id;
                    self.assignment.guard_only();
                    game.record_reputation(ReputationSource::Repair);
                }
            });
        });
        if let Some(charger) = repaired {
            self.serviced.insert(charger.serial);
        }
        repaired
    }
}
