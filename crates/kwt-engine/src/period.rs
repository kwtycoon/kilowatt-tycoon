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

/// The host owns the site and decides how to report its daily counters.
/// One elapsed time source drives all systems, including movement.
pub trait LocalSite: Resource {
    type Operator: Send + Sync + 'static;
    type Lake: Send + Sync + 'static;
    fn meter(&mut self) -> &mut UtilityMeter;
    fn arrivals(&mut self) -> &mut DriverSchedule;
    fn reset_daily(&mut self) {}
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
pub struct Periods {
    pub(crate) closed: Vec<UtilityMeter>,
    skipped_midnight: bool,
    // Energy already attributed to earlier periods, per open customer.
    carry: BTreeMap<String, Vec<(usize, f64)>>,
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
    /// The caller supplies local seconds at tick zero. Derive time from the
    /// integer tick so float rounding cannot skip a midnight or repeat one.
    pub fn advance<S: LocalSite>(&mut self, app: &mut App, tick: &mut u64, start: u32) {
        let local = (*tick % DAY + u64::from(start) * HZ) % DAY;
        let world = app.world_mut();
        if std::mem::take(&mut self.skipped_midnight) || (local == 0 && *tick > 0) {
            self.midnight::<S>(world);
        }
        if let Some(mut limit) = world.get_resource_mut::<ImportLimit>()
            && limit.until.is_some_and(|end| *tick >= end)
        {
            *limit = default();
        }
        *tick += 1;
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1. / HZ as f64));
        let mut clock = world.resource_mut::<GameClock<S::Lake>>();
        clock.game_time = (local + 1) as f32 / HZ as f32;
        clock.real_time = clock.game_time;
        clock.total_game_time = (*tick as f64 / HZ as f64) as f32;
        clock.total_real_time = clock.total_game_time;
        clock.day = self.closed.len() as u32 + 1;

        app.update();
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
        for d in world.query::<&Driver>().iter(world) {
            if d.charge_received_kwh > 0.
                && !matches!(
                    d.state,
                    DriverState::Complete | DriverState::Leaving | DriverState::LeftAngry
                )
            {
                let carry = self.carry.entry(d.evcc_id.clone()).or_default();
                let old: f64 = carry.iter().map(|(_, k)| k).sum();
                carry.push((period, f64::from(d.charge_received_kwh) - old));
            }
        }
        self.previous.clear();
        if !self.carry.is_empty() {
            for (id, c) in world.query::<(Entity, &Charger<S::Operator>)>().iter(world) {
                if let Some(r) = &c.receipt {
                    self.previous.insert(id, r.serial);
                }
            }
        }
        rebase_starts::<S::Operator>(world, -DAY_LENGTH_SECONDS);
    }

    fn reconcile<S: LocalSite>(&mut self, world: &mut World) {
        if self.carry.is_empty() {
            return;
        }
        let mut settled = 0.;
        for (id, c) in world.query::<(Entity, &Charger<S::Operator>)>().iter(world) {
            let Some(r) = &c.receipt else { continue };
            if self.previous.get(&id) == Some(&r.serial) {
                continue;
            }
            if let Some(rows) = self.carry.remove(&r.evcc_id) {
                for (index, kwh) in rows {
                    let e = &mut self.closed[index].energy;
                    e.open = (e.open - kwh).max(0.);
                    e.settled += kwh;
                    settled += kwh;
                }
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
        let local = (tick % DAY + u64::from(*start) * HZ) % DAY;
        if tick > 0 && seconds > 0 && (local == 0 || local + seconds as u64 * HZ >= DAY) {
            self.skipped_midnight = true;
        }
        *start = (*start as i64 + i64::from(seconds)).rem_euclid(DAY_LENGTH_SECONDS as i64) as u32;
        rebase_starts::<O>(world, seconds as f32);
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
        c.close_meter(&d, 2., 0.3, None);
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
            d.charge_received_kwh += 3.;
        }
        let w = app.world_mut();
        let e = &mut w.resource_mut::<Lot>().meter.energy;
        e.vehicle = 3.;
        e.settled = 8.;
        w.get_mut::<Driver>(driver).unwrap().state = DriverState::Leaving;
        w.get_mut::<Charger>(unit)
            .unwrap()
            .close_meter(&d, 1., 0.3, None);
        for _ in 0..3 {
            periods.advance::<Lot>(&mut app, &mut tick, 0);
        }
        assert_eq!(periods.len(), 2);
        assert_eq!(periods[0].energy.settled, 2.);
        assert_eq!(periods[1].energy.settled, 3.);
        assert_eq!(app.world().resource::<Lot>().meter.energy.settled, 3.);
    }
}
