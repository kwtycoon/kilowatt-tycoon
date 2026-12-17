//! Ordinary, metered retail drivers with an appointment. The fleet scheduler
//! gets first pick of bays. A booked retail customer can wait offsite until a
//! usable pad and the appropriate road or water entrance are both clear.
use super::{BookedVehicle, Booking, Job, Phase, ReturnVisits, Shortfall, Visit, planning};
use crate::{
    components::{
        BelongsToSite, Charger, ConnectorOperation, Driver, DriverState, PatienceLevel, Transformer,
    },
    events::{ChargingCompleteEvent, DriverArrivedEvent},
    hooks::ChargerIndex,
    resources::{BuildState, FleetTimeWindow, GameClock, MultiSiteManager, SiteId},
    systems::{driver, fleet},
};
use bevy::prelude::*;
use bevy_northstar::prelude::{AgentPos, BlockingMap};

impl Booking {
    fn due(self, seconds: f32) -> u32 {
        let window = FleetTimeWindow {
            start_hour: 0,
            end_hour: 1,
            vehicle_count: u32::from(self.count),
        };
        // Calls that were held on the approach remain due after the
        // dispatch window, until the deadline for the promised top-up.
        window.vehicles_due(seconds.min(3599.))
    }

    fn driver(self, site: SiteId, seat: u8) -> Driver {
        let customer = self.customer;
        let n = seat + 1;
        Driver {
            id: format!("booking_{}_{n}", site.0),
            vehicle_type: customer.vehicle(),
            vehicle_name: format!("{} {n:02}", customer.name()),
            // Stable 12-digit simulated identity for the same returning car.
            evcc_id: format!("02{:08x}{seat:02x}", site.0),
            patience_level: PatienceLevel::High,
            patience: PatienceLevel::High.initial_patience(),
            charge_needed_kwh: customer.target() as f32,
            ..default()
        }
    }
}

impl Visit {
    fn due(
        &mut self,
        now: f32,
        drivers: impl Iterator<Item = (u8, DriverState)>,
    ) -> Option<(Booking, u8)> {
        match self.phase {
            Phase::Standing => self.phase = Phase::Accepted,
            Phase::Offered => {
                self.phase = Phase::Skipped;
                return None;
            }
            Phase::Accepted => {}
            _ => return None,
        }
        let Job::Booking(b) = self.job else {
            return None;
        };
        if now > f32::from(b.deadline) * 3600. {
            self.phase = Phase::Missed(if self.dispatched < b.count {
                Shortfall::NoBay
            } else {
                let first = self.paid.trailing_ones() as u8;
                match drivers
                    .filter(|&(seat, _)| seat == first)
                    .map(|(_, state)| state)
                    .next()
                {
                    Some(DriverState::Arriving) => Shortfall::Approaching,
                    Some(DriverState::Charging) => Shortfall::Charging,
                    Some(DriverState::Frustrated) => Shortfall::Interrupted,
                    Some(DriverState::Queued | DriverState::WaitingForCharger) => Shortfall::NoBay,
                    _ => Shortfall::Left,
                }
            });
            return None;
        }
        (u32::from(self.dispatched) < b.due(now)).then_some((b, self.dispatched))
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn arrivals(
    mut commands: Commands,
    build: Res<BuildState>,
    sites: Res<MultiSiteManager>,
    clock: Res<GameClock>,
    mut visits: ResMut<ReturnVisits>,
    drivers: Query<
        (
            &Driver,
            &BelongsToSite,
            Has<ConnectorOperation>,
            Option<&BookedVehicle>,
        ),
        With<AgentPos>,
    >,
    chargers: Query<&Charger>,
    mut arrived: MessageWriter<DriverArrivedEvent>,
    blocking: Res<BlockingMap>,
    traffic: driver::RoadTraffic,
    index: Res<ChargerIndex>,
    transformers: Query<&Transformer>,
) {
    if !build.is_open || clock.is_paused() || clock.day_ending {
        return;
    }
    let Some(site) = sites.active_site() else {
        return;
    };
    let Some(root) = site.root_entity else { return };
    let Some(visit) = visits.jobs.get_mut(&site.id) else {
        return;
    };
    let active = drivers
        .iter()
        .filter(|(_, owner, _, _)| owner.site_id == site.id);
    let booked = active
        .clone()
        .filter_map(|(d, _, _, ticket)| Some((ticket?.seat, d.state)));
    let Some((booking, seat)) = visit.due(clock.game_time, booked) else {
        return;
    };
    let kind = booking.customer.vehicle();
    let entry = site.grid.vehicle_entry(kind);
    if driver::access_blocked(site, &blocking, &traffic, entry)
        || transformers
            .iter()
            .any(|t| t.site_id == site.id && (t.on_fire || t.destroyed))
    {
        return;
    }
    if active.clone().count() >= site.max_vehicles {
        return;
    }
    // A booked customer can wait off site. Count committed approaches as
    // well as seated customers, since both can claim the same transformer
    // before this next arrival parks. A partially powered bay is still usable.
    let mut committed_kva = 0.;
    let mut dc_kva = 0.;
    for (d, _, _, _) in active.clone() {
        if !matches!(d.state, DriverState::Arriving | DriverState::Charging) {
            continue;
        }
        let Some(unit) = d
            .assigned_charger
            .or_else(|| driver::charger_at_bay(&index, site, d.assigned_bay?))
        else {
            continue;
        };
        let Ok(c) = chargers.get(unit) else {
            continue;
        };
        if !c.can_deliver_power() || c.head_for(d.port()).is_none() {
            continue;
        }
        let kva = c.input_kva(c.rated_power_kw.min(d.port().max_kw(c.charger_type)));
        committed_kva += kva;
        if c.charger_type == crate::components::ChargerType::DcFast {
            dc_kva += kva;
        }
    }
    if committed_kva >= site.dispatch_limit_kva() {
        return;
    }
    let dc_full = dc_kva >= site.grid.total_transformer_capacity() * site.thermal_throttle_factor;
    let occupied: Vec<_> = active
        .filter(|(d, _, handling, _)| d.reserves_bay(*handling))
        .filter_map(|(d, _, _, _)| d.assigned_bay)
        .collect();
    let headroom = planning::headroom_kva(site);
    let slots = site
        .grid
        .get_charger_bays()
        .into_iter()
        .filter_map(|(x, y, pad)| {
            if (pad.is_dcfc() && dc_full)
                || occupied.contains(&(x, y))
                || !site.grid.get_content(x, y).accepts_vehicle(kind)
                || !pad.accepts_port(kind.into())
            {
                return None;
            }
            let entity = driver::charger_at_bay(&index, site, (x, y))?;
            let c = chargers.get(entity).ok()?;
            let kw = planning::available_kw(site, c)
                .min(crate::components::VehiclePort::from(kind).max_kw(c.charger_type));
            if !c.can_book() || kw <= 0. {
                return None;
            }
            // A new or replacement unit can serve too. Prefer a bay
            // capable of the promised charge before falling back to it.
            let priority = if booking.fits(entry, (x, y), c, kw, headroom) {
                kw
            } else {
                0.
            };
            Some((x, y, priority))
        });
    let Some(bay) = fleet::convoy_bay(entry, u32::from(booking.count - seat), slots) else {
        return;
    };
    fleet::spawn_at_bay(
        &mut commands,
        &mut arrived,
        root,
        site.id,
        booking.driver(site.id, seat),
        bay,
        entry,
        BookedVehicle {
            customer: booking.customer,
            seat,
        },
    );
    visit.dispatched += 1;
}

/// A completed charging event comes from the real meter and payment path.
/// Partial charges at closing and interrupted sessions can't win the job.
pub(super) fn receipts(
    mut visits: ResMut<ReturnVisits>,
    mut sessions: MessageReader<ChargingCompleteEvent>,
    drivers: Query<(&Driver, &BelongsToSite, Option<&BookedVehicle>)>,
    clock: Res<GameClock>,
) {
    for event in sessions.read() {
        let Ok((driver, owner, booked)) = drivers.get(event.driver_entity) else {
            continue;
        };
        if !event.energy_delivered.is_finite()
            || event.energy_delivered <= 0.
            || event.energy_delivered < driver.charge_needed_kwh
        {
            continue;
        }
        let Some(v) = visits.jobs.get_mut(&owner.site_id) else {
            continue;
        };
        if v.phase != Phase::Accepted {
            continue;
        }
        if v.job == Job::Welcome {
            v.phase = Phase::Met;
            continue;
        }
        let (Job::Booking(b), Some(ticket)) = (&v.job, booked) else {
            continue;
        };
        if ticket.customer != b.customer
            || ticket.seat >= v.dispatched
            || ticket.seat >= b.count
            || ticket.seat >= 16
            || clock.game_time > f32::from(b.deadline) * 3600.
            || event.energy_delivered < b.customer.target() as f32
        {
            continue;
        }
        v.paid |= 1 << ticket.seat;
        if v.served() == u32::from(b.count) {
            v.phase = Phase::Met;
            visits.regulars.insert(owner.site_id, ticket.customer);
        }
    }
}
