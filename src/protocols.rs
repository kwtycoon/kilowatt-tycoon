//! The solo game's OCPP and OCPI. `kwt-ocpp` and `kwt-ocpi` decide what the
//! chargers and the operator say. They read the same transitions here as in a
//! network game, so this module only turns the game's chargers into those.
//!
//! ```text
//! chargers ─ collect_outlets ─ Outlets ─┬─ ocpp ─ Log ─┬─ F2 viewer
//!                                       └─ ocpi ─ Log ─┤  disk (native)
//!                                                      └  OCPP_ENDPOINT
//! ```
#[cfg(all(feature = "ocpp", not(target_arch = "wasm32")))]
mod disk_writer;
#[cfg(feature = "ocpp")]
mod mirror;
#[cfg(feature = "ocpi")]
pub mod ocpi;
#[cfg(feature = "ocpp")]
pub mod ocpp;

use std::collections::{BTreeMap, HashMap, HashSet};

use bevy::prelude::*;
use chrono::{DateTime, NaiveTime, TimeDelta, Utc};
use kwt_engine::control::OutletControl;
use kwt_server::{
    ChargerId, EnergyRate, EventBatch, HZ, NetworkEvent, NetworkId, Outlet, Transition,
    adapter::Timeline,
};

use crate::components::{
    BelongsToSite, Charger, RemoteAction,
    driver::{ConnectorOperation, Driver, DriverState, PlugPhase},
};
use crate::events::RemoteActionResultEvent;
use crate::resources::{FleetVehicle, GameClock, MultiSiteManager, SiteId};
use crate::states::AppState;

/// Rows the game remembers of each protocol.
const MAX_LOG: usize = 2_000;

/// Rows in the order they were written. The viewer, the disk and the mirror
/// each keep their own cursor.
pub struct Log<T> {
    pub rows: Vec<T>,
    /// Rows already dropped from the front.
    pub drained: usize,
}

impl<T> Default for Log<T> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            drained: 0,
        }
    }
}

impl<T> Log<T> {
    /// Called before a frame adds its rows, so that everybody could read the
    /// last ones, even if a whole site reported an outage at once.
    fn trim(&mut self) {
        let excess = self.rows.len().saturating_sub(MAX_LOG);
        self.rows.drain(..excess);
        self.drained += excess;
    }
    /// Forget the rows, for a new game or after reading them.
    pub fn take(&mut self) -> Vec<T> {
        self.drained += self.rows.len();
        std::mem::take(&mut self.rows)
    }
    #[cfg(feature = "ocpp")]
    fn since(&self, cursor: &mut usize) -> &[T] {
        let from = cursor.saturating_sub(self.drained);
        *cursor = self.drained + self.rows.len();
        &self.rows[from..]
    }
}

/// A charger in the world behind the outlet with the same index.
struct Unit {
    entity: Entity,
    /// What the driver at this charger has received so far.
    kwh: f32,
}

#[derive(Default)]
struct Property {
    serial: u64,
    outlets: Vec<Outlet>,
    units: Vec<Unit>,
}

#[cfg(feature = "ocpp")]
impl Property {
    fn entity(&self, id: ChargerId) -> Option<Entity> {
        let i = self.outlets.iter().position(|o| o.charger_id == id)?;
        Some(self.units[i].entity)
    }
}

/// Every charger as its protocols see it, and what happened this frame.
#[derive(Resource)]
pub struct Outlets {
    /// The UTC time of game second zero.
    pub epoch: DateTime<Utc>,
    tick: Option<u64>,
    cursor: u64,
    sites: BTreeMap<SiteId, Property>,
    /// The chargers' public names, also of those already sold.
    names: BTreeMap<ChargerId, String>,
    /// This frame's chargers, as they were when they were installed.
    installed: Vec<Outlet>,
    /// This frame's events and the tick each batch completes.
    batches: Vec<(EventBatch, u64)>,
}

impl Default for Outlets {
    fn default() -> Self {
        Self {
            epoch: Utc::now().date_naive().and_time(NaiveTime::MIN).and_utc(),
            tick: None,
            cursor: 0,
            sites: BTreeMap::new(),
            names: BTreeMap::new(),
            installed: Vec::new(),
            batches: Vec::new(),
        }
    }
}

impl Outlets {
    fn record(&mut self, events: Vec<(u64, Transition)>, tick: u64) {
        let after = self.cursor;
        let events: Vec<_> = (after + 1..)
            .zip(events)
            .map(|(sequence, (tick, event))| NetworkEvent {
                sequence,
                tick,
                location: event.charger().expect("a charger's event").location,
                event,
            })
            .collect();
        self.cursor += events.len() as u64;
        let batch = EventBatch {
            network_id: NetworkId::default(),
            after,
            through: self.cursor,
            events,
        };
        self.batches.push((batch, tick));
    }
    /// Where an adapter starts that hasn't seen `batch` yet.
    fn timeline(&self, batch: &EventBatch) -> Timeline {
        Timeline {
            network_id: batch.network_id.clone(),
            cursor: batch.after,
            tick: batch.events.first().map_or(self.now(), |e| e.tick),
            epoch: self.epoch,
        }
    }
    fn now(&self) -> u64 {
        self.tick.unwrap_or(0)
    }
    fn time(&self) -> DateTime<Utc> {
        self.epoch + TimeDelta::milliseconds((self.now() * 1000 / HZ) as i64)
    }
}

/// The game numbers chargers locally at each property. Keep the original IDs
/// at the starting site for existing OCPP connections.
fn public_name(site: SiteId, id: &str) -> String {
    match site.0 {
        0 | 1 => id.into(),
        n => format!("s{n}-{id}"),
    }
}

/// Someone is at the charger. Begin with the cable, then the sale. One car can
/// charge again on the same cable after its sale was closed by a fault.
fn plug(
    outlet: &mut Outlet,
    car: &str,
    head: usize,
    charging: bool,
    soc_percent: Option<u8>,
    tick: u64,
    events: &mut Vec<Transition>,
) {
    if let Some(contact) = &outlet.contact {
        let again = charging && !outlet.charging && contact.session.is_some();
        if again || contact.visit != car {
            outlet.disconnect(events);
        }
    }
    if outlet.contact.is_none() {
        outlet.begin_attempt(outlet.attempt + 1);
        let vehicle = (!car.is_empty()).then_some(car);
        outlet.connect(car, vehicle, head, false, tick, events);
    }
    outlet.soc_percent = soc_percent;
    if charging {
        outlet.start(events);
    }
}

/// Compare each charger with the last frame. Its cars arrive as the frame
/// opens, and the meter is read as it closes.
#[allow(clippy::too_many_arguments)]
pub fn collect_outlets(
    mut outlets: ResMut<Outlets>,
    clock: Res<GameClock>,
    sites: Res<MultiSiteManager>,
    chargers: Query<(Entity, &Charger, &BelongsToSite, Option<&OutletControl>)>,
    drivers: Query<(&Driver, Option<&ConnectorOperation>, Option<&FleetVehicle>)>,
    mut actions: MessageReader<RemoteActionResultEvent>,
) {
    let all = &mut *outlets;
    all.installed.clear();
    all.batches.clear();
    let now = (f64::from(clock.total_game_time) * HZ as f64) as u64;
    let now = now.max(all.now());
    let since = all.tick.replace(now).unwrap_or(now);
    let (mut opening, mut closing) = (Vec::new(), Vec::new());

    // A sold charger finds power and a link once more, to send what it stored.
    let mut farewell = Vec::new();
    for property in all.sites.values_mut() {
        for i in (0..property.units.len()).rev() {
            if chargers.contains(property.units[i].entity) {
                continue;
            }
            property.units.remove(i);
            let mut outlet = property.outlets.remove(i);
            let charger = outlet.charger_id;
            let gone = Charger {
                current_fault: outlet.active_fault,
                is_disabled: outlet.disabled,
                ..default()
            };
            if outlet.isolated {
                farewell.push(Transition::ChargerPowerChanged {
                    charger,
                    powered: true,
                    reset: None,
                });
            }
            outlet.read_meter(&gone, None, Some(since), &mut farewell);
            outlet.hardware(&gone, None, &default(), &mut farewell);
            opening.push(Transition::ChargerRemoved { charger });
        }
    }
    if !farewell.is_empty() {
        all.record(farewell.into_iter().map(|e| (since, e)).collect(), since);
    }

    let known: HashSet<_> = all
        .sites
        .values()
        .flat_map(|p| p.units.iter().map(|u| u.entity))
        .collect();
    let mut new: Vec<_> = chargers
        .iter()
        .filter(|(e, _, owner, _)| {
            !known.contains(e) && sites.owned_sites.contains_key(&owner.site_id)
        })
        .collect();
    new.sort_by(|a, b| (a.2.site_id, &a.1.id).cmp(&(b.2.site_id, &b.1.id)));
    for (entity, c, owner, _) in new {
        let property = all.sites.entry(owner.site_id).or_default();
        property.serial += 1;
        let id = ChargerId {
            location: owner.site_id,
            serial: property.serial,
        };
        let mut outlet = Outlet::new(
            id,
            c.grid_position.unwrap_or_default(),
            c.rated_power_kw,
            c.lead_set(),
            0,
            1000. * f64::from(c.total_energy_delivered_kwh),
        );
        // Anything the charger sold before isn't news.
        outlet.receipts = c.receipt.as_ref().map_or(0, |r| r.serial);
        all.names.insert(id, public_name(owner.site_id, &c.id));
        all.installed.push(outlet.clone());
        opening.push(Transition::ChargerInstalled(outlet.equipment()));
        property.outlets.push(outlet);
        property.units.push(Unit { entity, kwh: 0. });
    }

    let mut occupants = HashMap::new();
    for (driver, operation, fleet) in &drivers {
        let seated = operation
            .filter(|op| op.phase == PlugPhase::Seated)
            .map(|op| op.charger);
        let charging = driver.state == DriverState::Charging;
        if let Some(e) = seated.or(driver.assigned_charger.filter(|_| charging)) {
            occupants.insert(e, (driver, fleet));
        }
    }
    let reboots: HashSet<_> = actions
        .read()
        .filter(|a| {
            a.success
                && matches!(
                    a.action,
                    RemoteAction::SoftReboot | RemoteAction::HardReboot
                )
        })
        .map(|a| a.charger_entity)
        .collect();
    for (&id, property) in &mut all.sites {
        let site = sites.get_site(id);
        let retail = site.and_then(|s| {
            Some(EnergyRate {
                mode: Some(s.service_strategy.pricing.mode),
                price_per_kwh: s.utility_meter.interval?.retail_price,
            })
        });
        // Nothing moves at the other sites, whatever their last load was.
        let viewed = sites.viewed_site_id == Some(id);
        for (outlet, unit) in property.outlets.iter_mut().zip(&mut property.units) {
            let Ok((entity, c, _, control)) = chargers.get(unit.entity) else {
                continue;
            };
            let charger = outlet.charger_id;
            if c.isolated != outlet.isolated {
                closing.push(Transition::ChargerPowerChanged {
                    charger,
                    powered: !c.isolated,
                    reset: None,
                });
            }
            if reboots.contains(&entity) {
                closing.push(Transition::ChargerReset { charger });
            }
            if viewed {
                read_outlet(
                    outlet,
                    unit,
                    c,
                    occupants.get(&entity).copied(),
                    retail,
                    (since, now),
                    (&mut opening, &mut closing),
                );
            } else if outlet.charging && outlet.kw > 0. {
                outlet.kw = 0.;
                let session = outlet.contact.as_ref().and_then(|c| c.session);
                closing.extend(session.map(|session| Transition::ChargingSuspended { session }));
            }
            let control = control.cloned().unwrap_or_default();
            outlet.hardware(c, None, &control, &mut closing);
        }
    }
    let opening = opening.into_iter().map(|e| (since, e));
    let closing = closing.into_iter().map(|e| (now, e));
    all.record(opening.chain(closing).collect(), now);
}

/// One frame can hold a whole visit, and the start of the next one. The
/// receipt is then all that is left of the first.
fn read_outlet(
    outlet: &mut Outlet,
    unit: &mut Unit,
    c: &Charger,
    occupant: Option<(&Driver, Option<&FleetVehicle>)>,
    retail: Option<EnergyRate>,
    (since, now): (u64, u64),
    (opening, closing): (&mut Vec<Transition>, &mut Vec<Transition>),
) {
    let contracted = |price_per_kwh| EnergyRate {
        mode: None,
        price_per_kwh,
    };
    let (mut tick, mut begin) = (since, opening);
    let receipt = c.receipt.as_ref().filter(|r| r.serial != outlet.receipts);
    let mut rate = retail;
    if let Some(sale) = receipt {
        if !outlet.charging {
            plug(outlet, &sale.evcc_id, sale.head, true, None, tick, begin);
        }
        outlet.soc_percent = sale.soc_percent;
        outlet.deliver(std::mem::take(&mut unit.kwh), sale.energy_kwh);
        if sale.contract.is_some() && sale.energy_kwh > 0. {
            rate = Some(contracted(sale.revenue / sale.energy_kwh));
        }
        if c.is_charging {
            let mut sold = c.clone();
            sold.is_charging = false;
            sold.connectors.engaged = None;
            outlet.read_meter(&sold, rate, Some(since), closing);
            (tick, begin, rate) = (now, &mut *closing, retail);
        }
    }
    if let Some((driver, fleet)) = occupant
        && let Some(head) = c.connectors.engaged
    {
        // This frame has already delivered energy. A sale opens before it.
        let opening = driver.battery_after(unit.kwh).percent();
        plug(
            outlet,
            &driver.evcc_id,
            head,
            c.is_charging,
            Some(opening),
            tick,
            begin,
        );
        outlet.soc_percent = Some(driver.battery().percent());
        if c.is_charging {
            let received = driver.charge_received_kwh;
            outlet.deliver(std::mem::replace(&mut unit.kwh, received), received);
            rate = fleet
                .map(|f| contracted(f.contracted_price_per_kwh))
                .or(retail);
        }
    }
    outlet.read_meter(c, rate, Some(since), closing);
    if outlet.contact.is_none() {
        unit.kwh = 0.;
    }
}

pub struct ProtocolsPlugin;

impl Plugin for ProtocolsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Outlets>()
            .add_systems(OnEnter(AppState::Loading), reset)
            .add_systems(
                Update,
                collect_outlets
                    // Observe closing-time payments too.
                    .after(crate::systems::day_ending_system)
                    .after(crate::systems::GameSystemSet::MovementUpdate)
                    .run_if(in_state(AppState::Playing)),
            );
        #[cfg(feature = "ocpp")]
        ocpp::plugin(app);
        #[cfg(feature = "ocpi")]
        ocpi::plugin(app);
    }
}

/// A new game starts over. History stays across days and pauses.
fn reset(mut outlets: ResMut<Outlets>) {
    *outlets = default();
}

#[cfg(all(test, feature = "ocpp", feature = "ocpi"))]
mod tests;
