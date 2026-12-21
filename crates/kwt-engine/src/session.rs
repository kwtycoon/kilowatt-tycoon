//! One delivery step after dispatch, and the final reading used by billing
//! and protocol feeds. The host applies account, service and visual effects.
use crate::{
    connector::ChargerType,
    driver::{Driver, DriverState, Verdict},
};

/// How long (in game-seconds) a driver tolerates less than [`MIN_USEFUL_KW`] before seeking
/// an alternative charger or leaving the site. Two game-minutes.
pub const ZERO_POWER_TOLERANCE_GAME_SECONDS: f32 = 120.0;

/// Less than this is not charging. A trickle must not hold a driver forever.
pub const MIN_USEFUL_KW: f32 = 0.1;

/// Final outlet reading shared by protocol queues after the driver departs.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct OutletReceipt {
    pub serial: u64,
    pub opened_at: f32,
    pub opening_kwh: f32,
    pub energy_kwh: f32,
    /// The car's battery as it left. Older saves don't have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soc_percent: Option<u8>,
    pub revenue: f32,
    pub head: usize,
    pub evcc_id: String,
    pub roaming: bool,
    pub contract: Option<String>,
    pub interrupted: bool,
}

pub struct ChargeStep {
    pub mode: ChargerType,
    pub allocated_kw: f32,
    /// What a healthy cabinet of this model delivers, whatever its condition.
    pub rated_kw: f32,
    pub seconds: f32,
    pub interrupted: bool,
    /// A fault or restart, not the driver or the site, ended the charge.
    pub faulted: bool,
    pub closed: bool,
    pub servicing: bool,
    pub operational: bool,
}

#[derive(Debug, PartialEq)]
pub enum Progress {
    Interrupted,
    Paused,
    Delivered(Delivery),
}

#[derive(Debug, PartialEq)]
pub struct Delivery {
    pub power_kw: f32,
    pub energy_kwh: f32,
    pub connected_fraction: f32,
    /// The driver has the energy they wanted, or has no more time to spend.
    pub complete: bool,
    /// The driver gave up on this outlet with energy still to pay for.
    pub gave_up: bool,
}

/// The outlet owns the opening register and its own sequence of receipts.
pub struct ClosingReading {
    pub previous_serial: u64,
    pub opened_at: f32,
    pub opening_kwh: f32,
    pub head: usize,
    pub interrupted: bool,
}

impl Driver {
    /// Resolve a charging visit before applying wear or posting revenue.
    /// Evaluate the interval rate only when energy crosses the retail meter.
    pub fn advance_charge(
        &mut self,
        step: ChargeStep,
        retail_rate: impl FnOnce() -> Option<f32>,
    ) -> Progress {
        if step.interrupted {
            self.waiting_tile = None;
            if step.faulted {
                self.after_fault();
            } else {
                self.state = DriverState::LeftAngry;
            }
            return Progress::Interrupted;
        }
        // The closing sweep will settle the remaining sessions.
        if step.closed {
            return Progress::Paused;
        }
        if step.servicing {
            self.state = DriverState::Frustrated;
            self.patience -= 20.;
            return Progress::Paused;
        }
        if !step.operational {
            self.state = DriverState::WaitingForCharger;
            return Progress::Paused;
        }

        let power_kw = step.allocated_kw.min(self.port().max_kw(step.mode));
        let offered = power_kw * (step.seconds / 3600.);
        let before = self.charge_received_kwh;
        self.receive_energy(offered);
        let energy_kwh = self.charge_received_kwh - before;
        if energy_kwh > 0.
            && let Some(rate) = retail_rate()
        {
            self.retail.record(self.charge_received_kwh, rate);
        }
        // A long step averages the last of a charge down to a trickle.
        let mut complete = self.is_charging_complete();
        let mut gave_up = false;
        if complete || power_kw >= MIN_USEFUL_KW {
            self.zero_power_seconds = 0.;
        } else {
            self.zero_power_seconds += step.seconds;
            if self.zero_power_seconds >= ZERO_POWER_TOLERANCE_GAME_SECONDS {
                gave_up = self.unbilled_kwh() > 0.;
                self.state = DriverState::LeftAngry;
                self.waiting_tile = None;
            }
        }
        if !complete && self.state == DriverState::Charging {
            match self.review_plan(&step, power_kw) {
                Some(Verdict::OutOfTime) => complete = true,
                Some(Verdict::TooSlow) => {
                    gave_up = true;
                    self.state = DriverState::LeftAngry;
                    self.waiting_tile = None;
                }
                None => {}
            }
        }
        Progress::Delivered(Delivery {
            power_kw,
            energy_kwh,
            // A connected vehicle still exerts mechanical load at zero power.
            connected_fraction: if offered > 0. {
                energy_kwh / offered
            } else {
                1.
            },
            complete,
            gave_up,
        })
    }

    /// Contract visits retain the dispatch price for the whole delivery.
    /// Energy settled on an earlier receipt is not billed again.
    pub fn receipt(
        &self,
        reading: ClosingReading,
        closing_price: f32,
        contract: Option<(&str, f32)>,
    ) -> OutletReceipt {
        let energy = self.charge_received_kwh - self.billed_kwh;
        let revenue = match contract {
            Some((_, rate)) => energy * rate,
            None => self.retail.total(self.charge_received_kwh, closing_price),
        };
        OutletReceipt {
            serial: reading.previous_serial + 1,
            opened_at: reading.opened_at,
            opening_kwh: reading.opening_kwh,
            energy_kwh: energy,
            soc_percent: Some(self.battery().percent()),
            revenue,
            head: reading.head,
            evcc_id: self.evcc_id.clone(),
            roaming: self.is_roaming,
            contract: contract.map(|(id, _)| id.to_owned()),
            interrupted: reading.interrupted,
        }
    }

    /// Mark everything received so far as billed. A later receipt on
    /// another charger starts from here.
    pub fn settle(&mut self) {
        self.billed_kwh = self.charge_received_kwh;
        self.retail.restart_at(self.charge_received_kwh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(allocated_kw: f32) -> ChargeStep {
        ChargeStep {
            mode: ChargerType::DcFast,
            allocated_kw,
            rated_kw: 150.,
            seconds: 60.,
            interrupted: false,
            faulted: false,
            closed: false,
            servicing: false,
            operational: true,
        }
    }

    #[test]
    fn interruption_at_closing_bills_delivered_intervals_without_an_extra_tick() {
        let mut driver = Driver {
            state: DriverState::Charging,
            ..Default::default()
        };
        driver.advance_charge(step(60.), || Some(0.25));
        driver.advance_charge(step(60.), || Some(0.50));
        let result = driver.advance_charge(
            ChargeStep {
                interrupted: true,
                closed: true,
                ..step(60.)
            },
            || panic!(),
        );
        assert_eq!(result, Progress::Interrupted);
        assert_eq!(driver.state, DriverState::LeftAngry);
        let receipt = driver.receipt(
            ClosingReading {
                previous_serial: 3,
                opened_at: 1.,
                opening_kwh: 23.,
                head: 1,
                interrupted: true,
            },
            2.,
            None,
        );
        assert_eq!(
            (receipt.serial, receipt.energy_kwh, receipt.revenue),
            (4, 2., 0.75)
        );
    }

    #[test]
    fn power_restores_patience_only_for_the_zero_power_timeout() {
        let mut d = Driver {
            state: DriverState::Charging,
            ..Default::default()
        };
        for kw in [0., 20., 0.] {
            d.advance_charge(step(kw), || None);
            assert_eq!(d.state, DriverState::Charging);
        }
        d.advance_charge(step(0.), || None);
        assert_eq!(d.state, DriverState::LeftAngry);
    }

    /// Rounding in dispatch can leave a car a few thousandths of a watt.
    #[test]
    fn a_trickle_does_not_hold_a_driver_but_slow_charging_does() {
        for (kw, stays) in [(0.000005, false), (0.001, false), (0.2, true), (1.4, true)] {
            let mut d = Driver {
                state: DriverState::Charging,
                ..Default::default()
            };
            for _ in 0..10 {
                d.advance_charge(step(kw), || None);
                if d.state != DriverState::Charging {
                    break;
                }
            }
            assert_eq!(d.state == DriverState::Charging, stays, "{kw} kW");
        }
    }

    #[test]
    fn a_long_last_step_completes_the_charge() {
        let mut d = Driver {
            state: DriverState::Charging,
            charge_needed_kwh: 0.002,
            ..Default::default()
        };
        let last = ChargeStep {
            seconds: 144.,
            ..step(0.051)
        };
        let Progress::Delivered(delivery) = d.advance_charge(last, || None) else {
            panic!("no delivery");
        };
        assert!(delivery.complete);
        assert_eq!(d.state, DriverState::Charging);
    }
}
