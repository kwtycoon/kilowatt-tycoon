//! Build a conservative invitation from the property the player just ran.
//! Forecasts don't reserve electricity or change the dispatch policy.
use super::{Booking, Customer, Job, Pad};
use crate::{
    components::{Charger, ChargerType},
    resources::{FleetContractManager, SiteArchetype, SiteState},
    systems::fleet::approach_seconds,
};

pub(super) fn available_kw(site: &SiteState, charger: &Charger) -> f32 {
    let dc = charger.charger_type == ChargerType::DcFast;
    if !charger.can_deliver_power()
        || charger.connectors.service
        || charger.connectors.callout.is_some()
        || (dc && !site.grid.has_transformer())
    {
        return 0.;
    }
    // Existing repeat customers are booked on the original CCS1 trim.
    let head = if charger.lead_set().mixed() {
        0
    } else {
        charger.inspection_head()
    };
    let lead = charger.connectors.heads[head].power_factor(charger.lead_set().standard(head));
    // Don't depend on a temporary boost, a full battery or sunrise.
    let density = site.service_strategy.target_power_density.clamp(0., 1.);
    charger.conversion().capacity_kw * lead * density
}

fn invitation(
    site: &SiteState,
    units: &[&Charger],
    customer: Customer,
    deadline: u8,
    limit: u8,
) -> Option<Booking> {
    let vehicle = customer.vehicle();
    let lanes: Vec<_> = units
        .iter()
        .copied()
        .filter_map(|c| {
            let (x, y) = c.grid_position?;
            let (i, j) = site.grid.get_tile(x, y)?.linked_parking_bay?;
            (site.grid.get_content(i, j).accepts_vehicle(vehicle)
                && c.head_for(vehicle.into()).is_some())
            .then_some((
                c,
                (i, j),
                available_kw(site, c)
                    .min(crate::components::VehiclePort::from(vehicle).max_kw(c.charger_type)),
            ))
        })
        .collect();
    let headroom = headroom_kva(site);
    for count in (1..=limit).rev() {
        let booking = Booking {
            customer,
            count,
            deadline,
        };
        let entrance = site.grid.vehicle_entry(vehicle);
        let viable = lanes
            .iter()
            .filter(|&&(charger, bay, kw)| booking.fits(entrance, bay, charger, kw, headroom));
        if viable.count() >= usize::from(count) {
            return Some(booking);
        }
    }
    None
}

pub(super) fn headroom_kva(site: &SiteState) -> f32 {
    let kva = site.dispatch_limit_kva().min(site.effective_capacity_kva());
    kva * site.thermal_throttle_factor.clamp(0., 1.) * 0.8
}

impl Booking {
    /// Use the last scheduled departure for every bay. This still works if
    /// another driver takes a preferred lane and we fill in reverse order.
    pub(super) fn fits(
        self,
        (x, y): Pad,
        (i, j): Pad,
        charger: &Charger,
        power: f32,
        headroom: f32,
    ) -> bool {
        let n = f32::from(self.count);
        let last_departure = 1. - 1. / n;
        let approach = approach_seconds(x.abs_diff(i) + y.abs_diff(j)) / 3600.;
        // Include room for parking, the physical plug, and metering even
        // on a bay at the gate. Keep 20% in hand for weather and other load.
        let hours = f32::from(self.deadline) - last_departure - approach.max(1.5);
        if hours <= 0. {
            return false;
        }
        let required = self.customer.target() as f32 / hours;
        power * 0.8 >= required && charger.input_kva(required) * n <= headroom
    }
}

pub(super) fn next_job(
    site: &SiteState,
    units: &[&Charger],
    fleet: &FleetContractManager,
    member: Option<Customer>,
) -> Job {
    let broken = units
        .iter()
        .copied()
        .filter(|unit| !unit.can_deliver_power());
    // Retain the actual pad, since ECS handles change on the next launch.
    let repair = broken
        .clone()
        .filter_map(|unit| Some((unit.grid_position?, unit)))
        .min_by_key(|&(pad, c)| (c.current_fault.is_none(), pad))
        .map(|(pad, unit)| Job::Restore {
            pad,
            unit: unit.name.clone(),
            fault: unit.current_fault,
            removed: false,
        });
    if (broken.count() * 2 >= units.len() || site.sessions_today == 0)
        && let Some(repair) = repair.as_ref()
    {
        return repair.clone();
    }

    // Leave the forecourt clear for the first contracted convoy. Do not
    // manufacture a competing contract or consume one of its bookings.
    let deadline = fleet
        .active
        .iter()
        .filter(|c| !c.terminated)
        .map(|c| &c.def)
        // An offer can be accepted in the same build phase as our trial.
        .chain(&fleet.available)
        .filter(|def| def.site_archetype == site.archetype)
        .flat_map(|def| &def.time_windows)
        .map(|w| {
            if w.end_hour < w.start_hour {
                0
            } else {
                w.start_hour.saturating_sub(1)
            }
        })
        .min()
        .unwrap_or(10)
        .min(10) as u8;
    let limit = if member.is_some() {
        2
    } else {
        (1 + site.sessions_today.max(0) / 3).min(6) as u8
    };
    let limit = limit.min(site.max_vehicles.min(6) as u8);
    let customers: &[Customer] = match site.archetype {
        SiteArchetype::ParkingLot | SiteArchetype::GasStation | SiteArchetype::Curbside => {
            &[Customer::Cabs]
        }
        SiteArchetype::FleetDepot => &[Customer::Crew],
        SiteArchetype::Frostpeak => &[Customer::Patrol, Customer::Cabs],
        SiteArchetype::Dirtworks => &[Customer::Quarry],
        SiteArchetype::ScooterHub => &[Customer::Couriers, Customer::Cabs],
        SiteArchetype::Marina => &[Customer::Launches, Customer::Campers],
    };
    // Once a regular has earned a stand, preserve its identity even when
    // the player takes its last compatible charger out of service.
    let candidates = member.as_ref().map_or(customers, std::slice::from_ref);
    if let Some(booking) = candidates
        .iter()
        .find_map(|&customer| invitation(site, units, customer, deadline, limit))
    {
        return Job::Booking(booking);
    }
    repair.unwrap_or_else(|| {
        if headroom_kva(site) > 0. && units.iter().any(|unit| available_kw(site, unit) > 0.) {
            Job::Welcome
        } else {
            Job::Reopen
        }
    })
}
