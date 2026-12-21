//! The cable can remain engaged after the electricity meter has closed.
//! Keep elapsed time separate from metered energy and its receipt count.
use super::Charger;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct IdleCharge {
    pub receipt: u64,
    pub per_minute: f32,
    pub start: f64,
    pub end: Option<f64>,
}

impl IdleCharge {
    /// Checkpoint data is tied to one physical meter close. An open timer is
    /// valid only while that same lead is still seated.
    #[cfg(feature = "northstar")]
    pub(crate) fn valid_for<O>(&self, unit: &Charger<O>, now: f64) -> bool {
        unit.receipt.as_ref().is_some_and(|r| {
            r.serial == self.receipt
                && !r.interrupted
                && r.energy_kwh > 0.
                && !unit.connectors.instant
                && !unit.is_charging
                && self.per_minute.is_finite()
                && self.per_minute > 0.
                && (0. ..=now).contains(&self.start)
                && match self.end {
                    Some(end) => {
                        (self.start..=now).contains(&end) && unit.connectors.engaged.is_none()
                    }
                    None => unit.connectors.engaged == Some(r.head),
                }
        })
    }

    /// Prorate elapsed simulation seconds. Round once, at disconnect.
    pub fn amount(&self, now: f64) -> f32 {
        let seconds = (self.end.unwrap_or(now) - self.start).max(0.);
        let cents = (f64::from(self.per_minute) * 100.).round();
        (seconds * cents / 60.).round() as f32 / 100.
    }
}

impl<O> Charger<O> {
    /// Call only at normal completion. An interrupted, instantaneous, or
    /// never-admitted visit has no billable post-charge occupation.
    pub fn begin_idle(&mut self, now: f64, per_minute: f32) {
        let Some(receipt) = self.receipt.as_ref() else {
            return;
        };
        if receipt.interrupted
            || receipt.energy_kwh <= 0.
            // Time spent waiting for our stuck latch is never billable.
            || self.connectors.jammed
            || self.connectors.instant
            || self.is_charging
            || self.connectors.engaged != Some(receipt.head)
            || self.idle.is_some_and(|i| i.receipt == receipt.serial)
            || !now.is_finite()
            || now < 0.
            || !per_minute.is_finite()
            || per_minute <= 0.
        {
            return;
        }
        self.idle = Some(IdleCharge {
            receipt: receipt.serial,
            per_minute,
            start: now,
            end: None,
        });
    }

    /// Both owners call this after the mechanical handoff. The saved end
    /// prevents another posting on subsequent frames or after restoration.
    pub fn collect_idle(&mut self, now: f64) -> Option<f32> {
        let idle = self.idle.as_mut()?;
        if idle.end.is_some()
            || self.connectors.engaged.is_some()
            || !now.is_finite()
            || now < idle.start
        {
            return None;
        }
        idle.end = Some(now);
        let fee = idle.amount(now);
        self.total_revenue += fee;
        Some(fee)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::Driver;

    #[test]
    fn no_idle_fee_without_a_normal_meter_close_and_physical_contact() {
        let mut unit = Charger::<()>::default();
        unit.begin_idle(1., 2.);
        assert!(unit.idle.is_none());
        unit.mate_connector(0, 10.);
        unit.begin_idle(2., 1.);
        assert!(unit.idle.is_none());
        unit.connectors.interrupted = true;
        unit.close_meter(
            &mut Driver {
                charge_received_kwh: 2.,
                ..Default::default()
            },
            3.,
            0.5,
            None,
        );
        unit.begin_idle(3., 2.);
        assert!(unit.idle.is_none());
        unit.close_meter(&mut Driver::default(), 4., 0.5, None);
        unit.begin_idle(4., 2.);
        assert!(unit.idle.is_none(), "No energy was delivered");
        unit.close_meter(
            &mut Driver {
                charge_received_kwh: 2.,
                ..Default::default()
            },
            4.,
            0.5,
            None,
        );
        for rate in [0., -1., f32::NAN] {
            unit.begin_idle(4., rate);
            assert!(unit.idle.is_none());
        }
        unit.connectors.instant = true;
        unit.begin_idle(4., 2.);
        assert!(unit.idle.is_none());
        unit.release_connector(5.);
        unit.begin_idle(5., 2.);
        assert!(unit.collect_idle(100.).is_none());
    }

    #[test]
    fn a_latch_already_stuck_at_meter_close_waives_the_idle_fee() {
        let mut unit = Charger::<()>::default();
        unit.mate_connector(0, 10.);
        unit.connectors.jammed = true;
        unit.close_meter(
            &mut Driver {
                charge_received_kwh: 2.,
                ..Default::default()
            },
            10.,
            0.5,
            None,
        );
        unit.begin_idle(10., 0.5);
        assert!(unit.idle.is_none());
        unit.connectors.jammed = false;
        unit.release_connector(610.);
        assert!(unit.collect_idle(610.).is_none());
        assert_eq!(unit.total_revenue, 1.);
    }

    #[test]
    fn jammed_latch_does_not_end_or_repeat_a_bill() {
        let mut unit = Charger::<()>::default();
        unit.mate_connector(0, 10.);
        unit.close_meter(
            &mut Driver {
                charge_received_kwh: 2.,
                ..Default::default()
            },
            0.,
            0.,
            None,
        );
        unit.begin_idle(0., 0.6);
        unit.connectors.jammed = true;
        unit.release_connector(30.);
        assert!(unit.collect_idle(30.).is_none());
        let saved = serde_json::to_string(&unit).unwrap();
        let mut unit: Charger<()> = serde_json::from_str(&saved).unwrap();
        unit.begin_idle(32., 2.);
        unit.connectors.jammed = false;
        unit.release_connector(61.5);
        assert_eq!(unit.collect_idle(61.5), Some(0.62));
        assert_eq!(unit.collect_idle(100.), None);
        unit.mate_connector(0, 10.);
        assert!(unit.idle.is_none());
        assert_eq!(unit.total_revenue, 0.62);
    }
}
