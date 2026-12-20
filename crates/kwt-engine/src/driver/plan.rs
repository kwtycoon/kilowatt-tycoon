//! What a driver wants from a stop, and how fast their car can charge.
//! A driver plugs in with a target charge and a time they are willing to
//! spend. They leave at whichever comes first, and sooner when the outlet
//! clearly will not deliver what its rating promised.
use super::{Driver, VehicleType};
use crate::{
    connector::ConnectorStandard,
    session::{ChargeStep, MIN_USEFUL_KW, ZERO_POWER_TOLERANCE_GAME_SECONDS},
};
use rand::Rng;
use serde::{Deserialize, Serialize};

/// Nominal pack voltage. A real pack moves around this as it fills. Fast
/// chargers here are assumed to reach 1000 V, so either car can use them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Architecture {
    V400,
    V800,
}

impl Architecture {
    /// Illustrative share of 800 V cars in classes sold with both packs.
    const HIGH_VOLTAGE_SHARE: f32 = 0.3;

    pub fn volts(self) -> f32 {
        match self {
            Self::V400 => 400.,
            Self::V800 => 800.,
        }
    }

    pub fn options(kind: VehicleType) -> &'static [Self] {
        use VehicleType::*;
        match kind {
            Sedan | Crossover | Suv | Pickup => &[Self::V400, Self::V800],
            Bus | Tractor | Firetruck | Semi | HaulTruck | Excavator | WheelLoader | Bulldozer => {
                &[Self::V800]
            }
            _ => &[Self::V400],
        }
    }

    pub fn sample(kind: VehicleType, rng: &mut impl Rng) -> Self {
        match *Self::options(kind) {
            [only] => only,
            _ if rng.random::<f32>() < Self::HIGH_VOLTAGE_SHARE => Self::V800,
            _ => Self::V400,
        }
    }

    /// Peak DC power, from the pack and the current its inlet can carry.
    pub(super) fn peak_kw(self, kind: VehicleType, inlet: ConnectorStandard, class: f32) -> f32 {
        use VehicleType::*;
        let pack = match (self, kind) {
            (Self::V800, Crossover) => 250.,
            (Self::V800, Sedan) => 270.,
            (Self::V800, Suv) => 300.,
            (Self::V800, Pickup) => 350.,
            _ => class,
        };
        pack.min(self.volts() * inlet.dc_amps() / 1000.)
    }
}

/// Carried by the driver between chargers. Absent for authored visits and
/// hosts that set their own pace, which charge until they have their energy.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChargePlan {
    pub architecture: Architecture,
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
    pub fn new(architecture: Architecture, minutes: f32) -> Self {
        Self {
            architecture,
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
            // The zero-power timer owns this, and does not bill the driver.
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
        connector::ChargerType::{AcLevel2, DcFast},
        driver::{DriverState, VehiclePort},
        session::{Delivery, Progress},
    };
    use Architecture::*;
    use ConnectorStandard::*;

    fn peak(kind: VehicleType, inlet: ConnectorStandard, architecture: Architecture) -> f32 {
        VehiclePort {
            architecture: Some(architecture),
            ..VehiclePort::new(kind, Some(inlet))
        }
        .max_kw(DcFast)
    }

    #[test]
    fn voltage_and_cable_current_set_the_peak() {
        use VehicleType::*;
        for (kind, ccs, nacs, high) in [
            (Sedan, 200., 200., 270.),
            (Crossover, 200., 225., 250.),
            (Suv, 200., 250., 300.),
            (Pickup, 200., 250., 350.),
        ] {
            assert_eq!(peak(kind, Ccs1, V400), ccs, "{kind:?}");
            assert_eq!(peak(kind, Nacs, V400), nacs, "{kind:?}");
            assert_eq!(peak(kind, Ccs1, V800), high, "{kind:?}");
            assert_eq!(peak(kind, Nacs, V800), high, "{kind:?}");
        }
        assert_eq!(peak(Compact, Ccs1, V400), 120.);
        assert_eq!(peak(Semi, Mcs, V800), 1000.);
        assert_eq!(peak(Semi, Ccs1, V800), 350.);
    }

    /// The onboard charger limits AC, whatever the pack voltage.
    #[test]
    fn every_car_stays_within_its_cable_and_keeps_its_ac_rate() {
        use VehicleType::*;
        for kind in [
            Compact,
            Sedan,
            Suv,
            Crossover,
            Pickup,
            Bus,
            Semi,
            Tractor,
            Firetruck,
            Motorcycle,
            Scooter,
            Speedboat,
            CamperVan,
            Snowmobile,
            HaulTruck,
            Excavator,
            WheelLoader,
            Bulldozer,
        ] {
            let plain = VehiclePort::new(kind, None);
            for &inlet in kind.inlets() {
                for &a in Architecture::options(kind) {
                    let port = VehiclePort {
                        architecture: Some(a),
                        ..VehiclePort::new(kind, Some(inlet))
                    };
                    assert_eq!(port.max_kw(AcLevel2), plain.max_kw(AcLevel2));
                    let amps = port.max_kw(DcFast) * 1000. / a.volts();
                    assert!(amps <= inlet.dc_amps(), "{port:?}: {amps} A");
                }
            }
        }
    }

    #[cfg(feature = "northstar")]
    #[test]
    fn the_mix_offers_only_real_options() {
        use rand::SeedableRng;
        let mut rng = rand_chacha::ChaCha12Rng::seed_from_u64(1);
        let mut high = |kind| {
            (0..10_000)
                .filter(|_| Architecture::sample(kind, &mut rng) == V800)
                .count()
        };
        assert!((2_800..3_200).contains(&high(VehicleType::Sedan)));
        assert_eq!(high(VehicleType::Compact), 0);
        assert_eq!(high(VehicleType::Semi), 10_000);
    }

    fn driver(kwh: f32, minutes: f32) -> Driver {
        Driver {
            id: "visit".into(),
            state: DriverState::Charging,
            charge_needed_kwh: kwh,
            plan: Some(ChargePlan::new(V400, minutes)),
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
