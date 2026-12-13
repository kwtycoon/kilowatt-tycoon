//! How long a driver stays. They plug in with a target charge and a time they are willing to
//! spend. They leave at whichever comes first, and sooner when the outlet
//! clearly will not deliver what its rating promised.
use super::Driver;
use crate::session::{ChargeStep, MIN_USEFUL_KW, ZERO_POWER_TOLERANCE_GAME_SECONDS};
use serde::{Deserialize, Serialize};

/// Carried by the driver between chargers. Absent for authored visits and
/// hosts that set their own pace, which charge until they have their energy.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChargePlan {
    /// Time the driver will spend charging, from the first session.
    pub budget_seconds: f64,
    #[serde(default)]
    pub elapsed_seconds: f64,
    /// Time spent on charging too slow to be worth the wait.
    #[serde(default)]
    pub slow_seconds: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    OutOfTime,
    TooSlow,
}

/// An outlet is slow below this share of the pace its rating allows.
const SLOW: f32 = 0.5;

/// Slow charging is still worth the wait when the visit should end with this
/// share of the energy expected. A driver gives it two minutes to recover.
const WORTHWHILE: f32 = 0.75;

impl ChargePlan {
    pub fn new(minutes: f32) -> Self {
        Self {
            budget_seconds: f64::from(minutes) * 60.,
            elapsed_seconds: 0.,
            slow_seconds: 0.,
        }
    }
}

impl Driver {
    /// Compare this outlet with its own rating, never with a faster one
    /// nearby. The normal taper of a filling pack applies to both sides.
    pub(crate) fn review_plan(&mut self, step: &ChargeStep, power_kw: f32) -> Option<Verdict> {
        let mut plan = self.plan?;
        plan.elapsed_seconds += f64::from(step.seconds);
        let left = (plan.budget_seconds - plan.elapsed_seconds) as f32;
        let verdict = if left <= 0. {
            Some(Verdict::OutOfTime)
        } else if power_kw < MIN_USEFUL_KW {
            // The zero-power timer handles this even on visits without a plan.
            None
        } else {
            let battery = self.battery();
            let pace = |kw| battery.average_kw(step.mode, kw, left);
            let total = |pace: f32| {
                (self.charge_received_kwh + pace * left / 3600.).min(self.charge_needed_kwh)
            };
            let (actual, rated) = (pace(power_kw), pace(step.rated_kw));
            if actual < SLOW * rated && total(actual) < WORTHWHILE * total(rated) {
                plan.slow_seconds += f64::from(step.seconds);
            } else {
                plan.slow_seconds = 0.;
            }
            (plan.slow_seconds >= f64::from(ZERO_POWER_TOLERANCE_GAME_SECONDS))
                .then_some(Verdict::TooSlow)
        };
        self.plan = Some(plan);
        verdict
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        connector::ChargerType::DcFast,
        driver::{DriverState, VehicleType},
        session::{Delivery, Progress},
    };
    fn driver(kwh: f32, minutes: f32) -> Driver {
        Driver {
            id: "visit".into(),
            // Large enough to hold 150 kW for the whole visit.
            vehicle_type: VehicleType::Pickup,
            vehicle_name: "GMC Hummer EV".into(),
            arrival_soc: Some(0.1),
            state: DriverState::Charging,
            charge_needed_kwh: kwh,
            plan: Some(ChargePlan::new(minutes)),
            ..Default::default()
        }
    }

    /// One second on a cabinet, after the car's own limits.
    fn charge(d: &mut Driver, rated_kw: f32, offer_kw: f32) -> Delivery {
        let remaining = (d.charge_needed_kwh - d.charge_received_kwh) * 3600.;
        let step = ChargeStep {
            mode: DcFast,
            allocated_kw: d
                .battery()
                .average_kw(DcFast, offer_kw.min(rated_kw), 1.)
                .min(remaining),
            rated_kw,
            seconds: 1.,
            interrupted: false,
            faulted: false,
            closed: false,
            servicing: false,
            operational: true,
        };
        match d.advance_charge(step, || Some(0.5)) {
            Progress::Delivered(delivery) => delivery,
            other => panic!("{other:?}"),
        }
    }

    /// Seconds until the driver is done, and how the visit ended.
    fn run(d: &mut Driver, rated_kw: f32, offer_kw: f32) -> (u32, Delivery) {
        for second in 1..=7200 {
            let delivery = charge(d, rated_kw, offer_kw);
            if delivery.complete || d.state == DriverState::LeftAngry {
                return (second, delivery);
            }
        }
        panic!("the driver never left");
    }

    #[test]
    fn a_driver_leaves_at_the_target_or_when_time_runs_out() {
        let mut d = driver(20., 30.);
        let (seconds, end) = run(&mut d, 150., 150.);
        assert!(end.complete && !end.gave_up && d.is_charging_complete());
        assert!((480..485).contains(&seconds), "{seconds}");

        let mut d = driver(40., 10.);
        let (seconds, end) = run(&mut d, 150., 150.);
        assert!(end.complete && !end.gave_up);
        assert_eq!((seconds, d.state), (600, DriverState::Charging));
        assert!((d.charge_received_kwh - 25.).abs() < 0.01);
    }

    /// A 50 kW cabinet is slow, but it is what the driver plugged into. So
    /// is the taper of a pack that is nearly full.
    #[test]
    fn the_rating_and_the_taper_are_not_slow_charging() {
        let mut d = driver(60., 20.);
        let (seconds, end) = run(&mut d, 50., 50.);
        assert_eq!((seconds, end.gave_up), (1200, false));

        let mut d = driver(50., 60.);
        d.resume_charge(0., Some(0.75), Some(1.), Some(100.), None);
        let (_, end) = run(&mut d, 350., 350.);
        assert!(d.is_charging_complete() && !end.gave_up);
    }

    #[test]
    fn a_driver_gives_up_on_a_throttled_outlet_and_owes_for_the_energy() {
        let mut d = driver(40., 20.);
        let (seconds, end) = run(&mut d, 150., 30.);
        assert!(end.gave_up && !end.complete);
        assert_eq!((seconds, d.state), (120, DriverState::LeftAngry));
        assert!((d.charge_received_kwh - 1.).abs() < 0.001);
        assert!((d.retail.total(d.charge_received_kwh, 9.) - 0.5).abs() < 0.001);
    }

    #[test]
    fn a_short_dip_or_a_limit_with_time_to_spare_is_tolerated() {
        let mut d = driver(40., 30.);
        for _ in 0..5 {
            for _ in 0..100 {
                assert!(!charge(&mut d, 150., 20.).gave_up);
            }
            charge(&mut d, 150., 150.);
        }
        assert_eq!(d.state, DriverState::Charging);

        // A fifth of the rating still fills the car before the driver leaves.
        let mut d = driver(10., 45.);
        let (_, end) = run(&mut d, 150., 30.);
        assert!(!end.gave_up && d.is_charging_complete());
    }

    /// Constant power must not change a driver's mind late in the visit.
    #[test]
    fn a_steady_limit_is_judged_on_the_whole_visit() {
        for (kw, stays) in [(54., true), (50., true), (48., true), (30., false)] {
            let mut d = driver(40., 45.);
            let (seconds, end) = run(&mut d, 150., kw);
            assert_eq!(end.complete, stays, "{kw} kW");
            assert_eq!(seconds == 120, !stays, "{kw} kW: {seconds} s");
        }
        // Energy already received does not excuse an outlet that then crawls.
        let mut d = driver(40., 45.);
        for _ in 0..25 * 60 {
            charge(&mut d, 150., 60.);
        }
        let (seconds, end) = run(&mut d, 150., 2.);
        assert_eq!((seconds, end.gave_up), (120, true));
    }

    #[test]
    fn no_power_stays_unbilled_and_visits_without_a_plan_never_time_out() {
        let mut d = driver(40., 30.);
        let (seconds, end) = run(&mut d, 150., 0.);
        assert_eq!((seconds, d.state), (120, DriverState::LeftAngry));
        assert!(!end.gave_up && !end.complete);

        let mut d = Driver {
            plan: None,
            ..driver(5., 1.)
        };
        let (_, end) = run(&mut d, 150., 5.);
        assert!(!end.gave_up && d.is_charging_complete());
    }
}
