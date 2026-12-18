//! Morning customers and recovery work earned from the last operating day.
//! Only the offer and relationship live here. Drivers, service, charging,
//! payments and repairs belong to the ordinary simulation.
mod cards;
mod dispatch;
mod planning;

use crate::{
    components::{BelongsToSite, Charger, FaultType, Transformer, VehicleType},
    events::SiteSoldEvent,
    resources::{
        BuildState, BuildTool, FleetContractManager, GameClock, MultiSiteManager,
        SelectedChargerEntity, SiteId,
    },
    states::AppState,
    systems::{GameSystemSet, driver_spawn_system, fleet_spawn_system},
    weekly::Weekly,
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use cards::VisitCard;

/// These are short retail reservations. They pay the posted station tariff,
/// never a fleet retainer, and don't change commercial contract statistics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Customer {
    Cabs,
    Couriers,
    Crew,
    Campers,
    Launches,
    Quarry,
    Patrol,
}

impl Customer {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cabs => "Night Owl Cabs",
            Self::Couriers => "Lotus Couriers",
            Self::Crew => "Sunrise Utilities",
            Self::Campers => "North Shore Campers",
            Self::Launches => "Harbour Water Taxi",
            Self::Quarry => "Pit Six Aggregates",
            Self::Patrol => "Frostpeak Ski Patrol",
        }
    }

    fn vehicle(self) -> VehicleType {
        match self {
            Self::Cabs => VehicleType::Sedan,
            Self::Couriers => VehicleType::Scooter,
            Self::Crew => VehicleType::Pickup,
            Self::Campers => VehicleType::CamperVan,
            Self::Launches => VehicleType::Speedboat,
            Self::Quarry => VehicleType::WheelLoader,
            Self::Patrol => VehicleType::Snowmobile,
        }
    }

    /// Requested top-up, in kWh per customer.
    fn target(self) -> u32 {
        match self {
            Self::Cabs => 28,
            Self::Couriers => 4,
            Self::Crew => 36,
            Self::Campers => 32,
            Self::Launches => 40,
            Self::Quarry => 86,
            Self::Patrol => 12,
        }
    }
}

type Pad = (i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Booking {
    customer: Customer,
    count: u8,
    deadline: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Job {
    Booking(Booking),
    Restore {
        pad: Pad,
        unit: String,
        fault: Option<FaultType>,
        #[serde(default)]
        removed: bool,
    },
    Reopen,
    Welcome,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    Offered,
    /// A regular is booked by default. The player can waive a morning.
    Standing,
    Accepted,
    Skipped,
    Met,
    Missed(Shortfall),
}

/// What the first unserved customer was actually doing at the cutoff.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Shortfall {
    NoBay,
    Approaching,
    Charging,
    Interrupted,
    Left,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Visit {
    job: Job,
    phase: Phase,
    regular: bool,
    dispatched: u8,
    /// A seat can receive credit once, even across multiple payment events.
    paid: u16,
}

impl Visit {
    fn new(job: Job, member: Option<Customer>) -> Self {
        let standing = matches!(job, Job::Booking(b) if Some(b.customer) == member);
        Self {
            job,
            phase: if standing {
                Phase::Standing
            } else {
                Phase::Offered
            },
            regular: standing,
            dispatched: 0,
            paid: 0,
        }
    }

    fn served(&self) -> u32 {
        self.paid.count_ones()
    }

    fn can_skip(&self) -> bool {
        matches!(
            self.phase,
            Phase::Offered | Phase::Standing | Phase::Accepted
        ) && self.dispatched == 0
    }
}

/// The default value represents a brand new company. No stored Bevy handles,
/// wall-clock timers or local entity addresses are needed to reopen a site.
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ReturnVisits {
    jobs: BTreeMap<SiteId, Visit>,
    regulars: BTreeMap<SiteId, Customer>,
    last_closing: Option<[u32; 3]>,
    report: Option<String>,
    #[serde(skip)]
    focus: Option<(SiteId, Pad)>,
}

/// Marker for both the metered session and the customer livery.
#[derive(Component, Clone, Copy, Debug)]
pub struct BookedVehicle {
    pub customer: Customer,
    seat: u8,
}

/// The same selection opens the classic repair menu and the 3D inspector.
#[derive(Message, Clone, Copy, Debug)]
pub struct RecoveryFocus(pub Entity);

impl ReturnVisits {
    pub fn regular(&self, site: SiteId) -> Option<Customer> {
        self.regulars.get(&site).copied()
    }

    pub fn report(&self) -> Option<String> {
        self.report.clone()
    }

    /// Accepting a recovery task is a request to see the actual charger.
    /// It never dispatches a technician, charges money or resolves a fault.
    pub fn accept(&mut self, site: SiteId) -> bool {
        let Some(visit) = self.jobs.get_mut(&site) else {
            return false;
        };
        if visit.phase != Phase::Offered
            && !(visit.phase == Phase::Accepted && matches!(visit.job, Job::Restore { .. }))
        {
            return false;
        }
        visit.phase = Phase::Accepted;
        if let Job::Restore {
            pad,
            removed: false,
            ..
        } = visit.job
        {
            self.focus = Some((site, pad));
        }
        true
    }

    pub fn skip(&mut self, site: SiteId) -> bool {
        let Some(visit) = self.jobs.get_mut(&site) else {
            return false;
        };
        if !visit.can_skip() {
            return false;
        }
        visit.phase = Phase::Skipped;
        if self.focus.is_some_and(|(id, _)| id == site) {
            self.focus = None;
        }
        true
    }
}

/// Run after settlement and before checkpointing. An inactive property's
/// outstanding invitation waits until the player actually opens that site.
pub fn prepare_visits(
    weekly: Option<Res<Weekly>>,
    mut visits: ResMut<ReturnVisits>,
    clock: Res<GameClock>,
    sites: Res<MultiSiteManager>,
    fleet: Res<FleetContractManager>,
    chargers: Query<(&Charger, &BelongsToSite)>,
    transformers: Query<&Transformer>,
) {
    let date = [clock.year, clock.month, clock.day];
    if weekly.as_deref().is_some_and(Weekly::active) || visits.last_closing == Some(date) {
        return;
    }
    let Some(site) = sites.active_site() else {
        return;
    };
    let id = site.id;
    let old = visits.jobs.remove(&id);
    let member = visits.regular(id);
    let offline = transformers
        .iter()
        .any(|t| t.site_id == id && (t.on_fire || t.destroyed));
    let units: Vec<_> = chargers
        .iter()
        .filter_map(|(unit, owner)| (owner.site_id == id).then_some(unit))
        .collect();
    let job = if offline {
        Job::Reopen
    } else {
        planning::next_job(site, &units, &fleet, member)
    };
    let visit = Visit::new(job, member);
    visits.report = Some(cards::closing(old.as_ref(), &visit));
    visits.jobs.insert(id, visit);
    visits.last_closing = Some(date);
    visits.focus = None;
}

/// A replacement on the same pad is a valid recovery. Selling a unit,
/// servicing a different site or merely paying for parts isn't.
fn recovery(
    mut visits: ResMut<ReturnVisits>,
    sites: Res<MultiSiteManager>,
    chargers: Query<(Entity, &Charger, &BelongsToSite)>,
    transformers: Query<&Transformer>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut build: ResMut<BuildState>,
    mut focus: MessageWriter<RecoveryFocus>,
) {
    let Some(site) = sites.active_site() else {
        return;
    };
    let id = site.id;
    let ReturnVisits {
        jobs,
        focus: requested,
        ..
    } = &mut *visits;
    let Some(visit) = jobs.get_mut(&id) else {
        return;
    };
    if !matches!(visit.phase, Phase::Accepted | Phase::Offered) {
        return;
    }
    let power = || {
        !transformers
            .iter()
            .any(|t| t.site_id == id && (t.on_fire || t.destroyed))
            && planning::headroom_kva(site) > 0.
    };
    let fixed = match &mut visit.job {
        Job::Booking(_) | Job::Welcome => return,
        Job::Restore {
            pad,
            unit: name,
            fault,
            removed,
        } => {
            let pad = *pad;
            let Some((entity, unit, _)) = chargers
                .iter()
                .find(|(_, c, owner)| owner.site_id == id && c.grid_position == Some(pad))
            else {
                // There can be a frame between grid restoration and the
                // appearance of live cabinets. Only demolition counts.
                if !*removed
                    && site
                        .grid
                        .get_tile(pad.0, pad.1)
                        .is_none_or(|tile| tile.charger_type.is_none())
                {
                    *requested = None;
                    *removed = true;
                }
                return;
            };
            *removed = false;
            *fault = unit.current_fault;
            if *name != unit.name {
                name.clone_from(&unit.name);
            }
            if *requested == Some((id, pad)) {
                *requested = None;
                build.selected_tool = BuildTool::Select;
                selected.0 = Some(entity);
                focus.write(RecoveryFocus(entity));
            }
            if unit.can_deliver_power() && (!power() || planning::available_kw(site, unit) <= 0.) {
                visit.job = Job::Reopen;
                return;
            }
            unit.can_deliver_power()
        }
        Job::Reopen => {
            power()
                && chargers.iter().any(|(_, c, owner)| {
                    owner.site_id == id && planning::available_kw(site, c) > 0.
                })
        }
    };
    if fixed {
        visit.phase = Phase::Met;
    }
}

fn retire_sold(mut visits: ResMut<ReturnVisits>, mut sold: MessageReader<SiteSoldEvent>) {
    for sale in sold.read() {
        visits.jobs.remove(&sale.site_id);
        visits.regulars.remove(&sale.site_id);
        if visits.focus.is_some_and(|(id, _)| id == sale.site_id) {
            visits.focus = None;
        }
    }
}

pub struct ReturnsPlugin;
impl Plugin for ReturnsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ReturnVisits>()
            .add_message::<RecoveryFocus>()
            .add_systems(
                Update,
                (
                    dispatch::arrivals
                        .in_set(GameSystemSet::DriverSpawn)
                        .after(fleet_spawn_system)
                        .before(driver_spawn_system),
                    dispatch::receipts.in_set(GameSystemSet::PatienceUpdate),
                    (retire_sold, recovery)
                        .chain()
                        .after(GameSystemSet::BuildInput)
                        .after(GameSystemSet::ActionExecution)
                        .before(GameSystemSet::UiUpdate),
                )
                    .run_if(in_state(AppState::Playing))
                    .run_if(crate::weekly::company_mode),
            );
    }
}

#[cfg(test)]
mod tests;
