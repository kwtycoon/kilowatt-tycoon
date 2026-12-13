//! Continuous local service at one site per world. Close the utility period
//! before the first tick of the next day, without closing customer visits.
use crate::{
    charger::Charger,
    clock::{DAY_LENGTH_SECONDS, GameClock},
    control::ImportLimit,
    driver::{Driver, DriverState},
    lifecycle::DriverSchedule,
    metering::UtilityMeter,
};
use bevy::prelude::*;
use std::{collections::BTreeMap, time::Duration};

pub const HZ: u64 = 30;
pub const DAY: u64 = DAY_LENGTH_SECONDS as u64 * HZ;

/// Civil time at a tick boundary. The offset can change independently of
/// elapsed time, including when a local hour repeats.
pub fn local_ticks(tick: u64, start: u32) -> u64 {
    (tick % DAY + u64::from(start) * HZ) % DAY
}

/// Bevy stores nanoseconds. Subtract absolute boundaries to distribute the
/// fractional nanoseconds over ticks instead of accumulating clock skew.
pub fn elapsed(tick: u64) -> Duration {
    Duration::new(tick / HZ, (tick % HZ * 1_000_000_000 / HZ) as u32)
}

/// The host owns the site and decides how to report its daily counters.
/// One elapsed time source drives all systems, including movement.
pub trait LocalSite: Resource<Mutability = bevy::ecs::component::Mutable> {
    type Operator: Send + Sync + 'static;
    type Lake: Send + Sync + 'static;
    fn meter(&mut self) -> &mut UtilityMeter;
    fn arrivals(&mut self) -> &mut DriverSchedule;
    fn reset_daily(&mut self) {}
}

/// Split a visit across any reporting boundaries without counting its
/// final receipt twice. Local utility days and UTC reports use separate
/// instances because their boundaries can fall hours apart.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
#[serde(transparent)]
pub struct EnergyCarry(BTreeMap<String, Vec<(usize, f64)>>);

impl EnergyCarry {
    pub fn valid_for(&self, periods: usize) -> bool {
        self.0
            .values()
            .flatten()
            .all(|&(i, amount)| i < periods && amount.is_finite() && amount >= 0.)
    }

    pub fn close(&mut self, world: &mut World, period: usize) -> f64 {
        let mut open = 0.;
        for d in world.query::<&Driver>().iter(world) {
            if d.unbilled_kwh() > 0.
                && !matches!(
                    d.state,
                    DriverState::Complete | DriverState::Leaving | DriverState::LeftAngry
                )
            {
                let carry = self.0.entry(d.evcc_id.clone()).or_default();
                let old: f64 = carry.iter().map(|(_, k)| k).sum();
                let amount = (f64::from(d.unbilled_kwh()) - old).max(0.);
                open += amount;
                carry.push((period, amount));
            }
        }
        open
    }

    /// Apply the part of a new receipt delivered in earlier periods.
    pub fn settle(&mut self, id: &str, mut apply: impl FnMut(usize, f64)) -> f64 {
        let mut settled = 0.;
        if let Some(rows) = self.0.remove(id) {
            for (index, kwh) in rows {
                apply(index, kwh);
                settled += kwh;
            }
        }
        settled
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
pub struct Periods {
    pub(crate) closed: Vec<UtilityMeter>,
    skipped_midnight: bool,
    // Some zones turn 01:00 back to 00:00. The meter for this local
    // date is already open, including when restored during the fold.
    #[serde(default)]
    repeated_midnight: bool,
    // Energy already attributed to earlier periods, per open customer.
    carry: EnergyCarry,
    // A returning customer can still have an old receipt on another outlet.
    #[serde(skip)]
    pub(crate) previous: BTreeMap<Entity, u64>,
}

impl std::ops::Deref for Periods {
    type Target = [UtilityMeter];
    fn deref(&self) -> &Self::Target {
        &self.closed
    }
}

impl Periods {
    fn closes_at(&self, tick: u64, local: u64) -> bool {
        self.skipped_midnight || (tick != 0 && local == 0 && !self.repeated_midnight)
    }

    #[cfg(feature = "northstar")]
    pub(crate) fn valid_carry(&self) -> bool {
        self.carry.valid_for(self.closed.len())
    }

    /// Do any open visits include delivery from a previous local day?
    pub fn has_carried_energy(&self) -> bool {
        !self.carry.0.is_empty()
    }

    /// Energy from an open visit that is already on earlier local bills.
    pub fn prior_delivery_kwh(&self, evcc_id: &str) -> f64 {
        self.carry
            .0
            .get(evcc_id)
            .into_iter()
            .flatten()
            .map(|(_, kwh)| kwh)
            .sum()
    }

    /// Project a committed boundary identically at creation, midnight,
    /// a timezone transition and restore. The last energy sample still
    /// belongs to the closing local day until the next interval opens.
    pub(crate) fn sync_clock<L>(&self, clock: &mut GameClock<L>, tick: u64, start: u32) {
        let local = local_ticks(tick, start);
        let closing = self.closes_at(tick, local);
        clock.day = self.closed.len() as u32 + 1 + u32::from(closing);
        clock.game_time = local as f32 / HZ as f32;
        clock.real_time = clock.game_time;
        clock.total_game_time = (tick as f64 / HZ as f64) as f32;
        clock.total_real_time = clock.total_game_time;
    }

    /// The caller supplies local seconds at tick zero. Derive time from the
    /// integer tick so float rounding cannot skip a midnight or repeat one.
    pub fn advance<S: LocalSite>(&mut self, app: &mut App, tick: &mut u64, start: u32) {
        let local = local_ticks(*tick, start);
        let world = app.world_mut();
        if self.closes_at(*tick, local) {
            self.midnight::<S>(world);
        }
        self.skipped_midnight = false;
        if local == 0 {
            self.repeated_midnight = false;
        }
        if let Some(mut limit) = world.get_resource_mut::<ImportLimit>() {
            for source in limit.expiring(*tick) {
                *limit.constraint_mut(source) = None;
            }
        }
        *tick += 1;
        world
            .resource_mut::<Time>()
            .advance_by(elapsed(*tick) - elapsed(*tick - 1));
        let mut clock = world.resource_mut::<GameClock<S::Lake>>();
        clock.game_time = (local + 1) as f32 / HZ as f32;
        clock.real_time = clock.game_time;
        clock.total_game_time = (*tick as f64 / HZ as f64) as f32;
        clock.total_real_time = clock.total_game_time;
        clock.day = self.closed.len() as u32 + 1;

        app.update();
        // The interval ending at midnight belongs to the closing tariff.
        // Readers at the committed boundary see 00:00 on the new day.
        if local + 1 == DAY {
            if self.repeated_midnight {
                // The clock wrapped, but there will be no meter closure
                // to rebase the original session starts on the next tick.
                rebase_starts::<S::Operator>(app.world_mut(), -DAY_LENGTH_SECONDS);
            }
            let mut clock = app.world_mut().resource_mut::<GameClock<S::Lake>>();
            self.sync_clock(&mut clock, *tick, start);
        }
        self.reconcile::<S>(app.world_mut());
        if tick.is_multiple_of(HZ) {
            let mut site = app.world_mut().resource_mut::<S>();
            let schedule = site.arrivals();
            if schedule.next_driver_index >= 64 {
                schedule.drivers.drain(..schedule.next_driver_index);
                schedule.next_driver_index = 0;
            }
        }
    }

    fn midnight<S: LocalSite>(&mut self, world: &mut World) {
        let period = self.closed.len();
        let mut site = world.resource_mut::<S>();
        self.closed.push(std::mem::take(site.meter()));
        site.reset_daily();
        self.carry.close(world, period);
        self.previous.clear();
        for (id, mut c) in world
            .query::<(Entity, &mut Charger<S::Operator>)>()
            .iter_mut(world)
        {
            c.energy_delivered_kwh_today = 0.;
            if self.has_carried_energy()
                && let Some(r) = &c.receipt
            {
                self.previous.insert(id, r.serial);
            }
        }
        rebase_starts::<S::Operator>(world, -DAY_LENGTH_SECONDS);
    }

    fn reconcile<S: LocalSite>(&mut self, world: &mut World) {
        if !self.has_carried_energy() {
            return;
        }
        let mut settled = 0.;
        for (id, mut c) in world
            .query::<(Entity, &mut Charger<S::Operator>)>()
            .iter_mut(world)
        {
            let Some(r) = &c.receipt else { continue };
            if self.previous.get(&id) == Some(&r.serial) {
                continue;
            }
            let prior = self.carry.settle(&r.evcc_id, |index, kwh| {
                let e = &mut self.closed[index].energy;
                e.open = (e.open - kwh).max(0.);
                e.settled += kwh;
            });
            // close_meter posts the entire receipt once. Only the portion
            // delivered after midnight belongs to this cabinet's new day.
            if prior > 0. {
                c.energy_delivered_kwh_today =
                    (f64::from(c.energy_delivered_kwh_today) - prior).max(0.) as f32;
                settled += prior;
            }
        }
        let mut site = world.resource_mut::<S>();
        let e = &mut site.meter().energy;
        e.settled -= settled;
        e.open = e.unsettled_kwh().min(e.open);
    }

    /// Keep session ordering through a civil clock change. Work deadlines and
    /// total elapsed time stay on the monotonic clock.
    pub fn change_offset<O: Send + Sync + 'static>(
        &mut self,
        world: &mut World,
        tick: u64,
        start: &mut u32,
        seconds: i32,
    ) -> Result<(), &'static str> {
        if !tick.is_multiple_of(HZ) || !matches!(seconds, 3600 | -3600) {
            return Err("invalid UTC offset change");
        }
        // Keep period closure in advance() so the network sees (and posts)
        // exactly one utility bill even if an offset change skips 00:00.
        let local = local_ticks(tick, *start);
        let hour = 3600 * HZ;
        let mut change = seconds as f32;
        if seconds < 0 && self.skipped_midnight {
            // Reversing an offset at the same boundary cancels the jump.
            self.skipped_midnight = false;
        } else if tick > 0 && seconds < 0 && (1..=hour).contains(&local) {
            self.repeated_midnight = true;
            if local < hour {
                change += DAY_LENGTH_SECONDS;
            }
        } else if seconds > 0 && self.repeated_midnight {
            if local > 0 {
                change -= DAY_LENGTH_SECONDS;
            }
            self.repeated_midnight = local + hour == DAY;
        } else if tick > 0 && seconds > 0 && (local == 0 || local + hour >= DAY) {
            self.skipped_midnight = true;
        }
        *start = (*start as i64 + i64::from(seconds)).rem_euclid(DAY_LENGTH_SECONDS as i64) as u32;
        rebase_starts::<O>(world, change);
        Ok(())
    }
}

fn rebase_starts<O: Send + Sync + 'static>(world: &mut World, change: f32) {
    for mut c in world.query::<&mut Charger<O>>().iter_mut(world) {
        if let Some(start) = &mut c.session_start_game_time {
            *start += change;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource, Default)]
    struct Lot {
        meter: UtilityMeter,
        schedule: DriverSchedule,
    }
    impl LocalSite for Lot {
        type Operator = ();
        type Lake = ();
        fn meter(&mut self) -> &mut UtilityMeter {
            &mut self.meter
        }
        fn arrivals(&mut self) -> &mut DriverSchedule {
            &mut self.schedule
        }
    }

    #[test]
    fn civil_jump_over_midnight_closes_once_without_consuming_an_hour() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<GameClock>()
            .init_resource::<Lot>();
        let mut periods = Periods::default();
        let mut tick = 0;
        let mut start = 84600;
        let unit = app
            .world_mut()
            .spawn(Charger::<()> {
                session_start_game_time: Some(84590.),
                ..default()
            })
            .id();
        for _ in 0..HZ {
            periods.advance::<Lot>(&mut app, &mut tick, start);
        }
        periods
            .change_offset::<()>(app.world_mut(), tick, &mut start, 3600)
            .unwrap();
        for _ in 0..HZ {
            periods.advance::<Lot>(&mut app, &mut tick, start);
        }
        let clock = app.world().resource::<GameClock>();
        assert_eq!(
            (clock.day, clock.game_time, clock.total_game_time),
            (2, 1802., 2.)
        );
        assert_eq!(periods.len(), 1);
        assert_eq!(
            app.world()
                .get::<Charger>(unit)
                .unwrap()
                .session_start_game_time,
            Some(1790.)
        );
    }

    #[test]
    fn multiple_midnights_ignore_old_receipts_for_the_same_vehicle() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<GameClock>()
            .init_resource::<Lot>();
        let mut periods = Periods::default();
        let mut tick = 0;
        let mut d = Driver {
            evcc_id: "visitor".into(),
            state: DriverState::Charging,
            charge_received_kwh: 2.,
            ..default()
        };
        let mut c = Charger::<()>::default();
        c.close_meter(&mut d.clone(), 2., 0.3, None);
        c.session_start_game_time = Some(86390.);
        let unit = app.world_mut().spawn(c).id();
        let driver = app.world_mut().spawn(d.clone()).id();
        for (day, kwh) in [(1, 2.), (2, 3.)] {
            tick += DAY - tick % DAY;
            let w = app.world_mut();
            let e = &mut w.resource_mut::<Lot>().meter.energy;
            e.vehicle = kwh;
            e.open = kwh;
            w.get_mut::<Driver>(driver).unwrap().charge_received_kwh = d.charge_received_kwh;
            periods.advance::<Lot>(&mut app, &mut tick, 0);
            assert_eq!(periods[day as usize - 1].energy.open, kwh);
            assert_eq!(periods[0].energy.settled, 0.);
            assert!(periods.has_carried_energy());
            assert_eq!(
                app.world()
                    .get::<Charger>(unit)
                    .unwrap()
                    .energy_delivered_kwh_today,
                0.
            );
            d.charge_received_kwh += 3.;
        }
        let w = app.world_mut();
        let e = &mut w.resource_mut::<Lot>().meter.energy;
        e.vehicle = 3.;
        e.settled = 8.;
        w.get_mut::<Driver>(driver).unwrap().state = DriverState::Leaving;
        w.get_mut::<Charger>(unit)
            .unwrap()
            .close_meter(&mut d, 1., 0.3, None);
        for _ in 0..3 {
            periods.advance::<Lot>(&mut app, &mut tick, 0);
        }
        assert_eq!(periods.len(), 2);
        assert_eq!(periods[0].energy.settled, 2.);
        assert_eq!(periods[1].energy.settled, 3.);
        assert_eq!(app.world().resource::<Lot>().meter.energy.settled, 3.);
        assert!(!periods.has_carried_energy());
        let c = app.world().get::<Charger>(unit).unwrap();
        assert_eq!(c.energy_delivered_kwh_today, 3.);
        assert_eq!(c.total_energy_delivered_kwh, 10.);
    }
}
