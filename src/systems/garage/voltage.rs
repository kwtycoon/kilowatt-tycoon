//! A portable meter on the game's protected charger test points. The clock
//! runs in service seconds. Its compressed discharge interval is fictional.
//! Model the controls check and the electrical observations separately. A
//! stopped charger, an open breaker and a dark display are not measurements.
use super::{
    Action, Work,
    electrical::{Breaker, Poles},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminal {
    A,
    B,
    C,
    Earth,
    Positive,
    Negative,
    RefBlack,
    RefRed,
}

impl Terminal {
    pub fn label(self, poles: Poles) -> &'static str {
        use Terminal::*;
        match self {
            A if poles == Poles::PhaseNeutral => "L",
            B if poles == Poles::PhaseNeutral => "N",
            A => "L1",
            B => "L2",
            C => "L3",
            Earth => "PE",
            Positive => "DC+",
            Negative => "DC−",
            RefBlack => "COM",
            RefRed => "V",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Ac,
    Dc,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ac => "AC",
            Self::Dc => "DC",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    TryStart,
    Discharge,
    OpenHatch,
    Prove(Mode),
    Measure(Mode, Terminal, Terminal),
    Reprove(Mode),
    Withdraw,
    CloseHatch,
}

use Mode::*;
use Stage::*;
use Terminal::*;

impl Stage {
    /// Left and right sockets. Keep DC polarity correct with red on +.
    pub fn sockets(self) -> Option<[Terminal; 2]> {
        match self {
            Prove(_) | Reprove(_) => Some([RefBlack, RefRed]),
            Measure(_, left, right) => Some([left, right]),
            _ => None,
        }
    }

    fn seconds(self) -> f32 {
        match self {
            TryStart => 0.64,
            Discharge => 0.84,
            OpenHatch => 1.20,
            CloseHatch => 0.95,
            Prove(_) | Reprove(_) => 0.80,
            Measure(..) => 0.48,
            Withdraw => 0.26,
        }
    }
}

// One line-to-line (or line-to-neutral) pair and both conductors to PE.
const PEDESTAL: &[Stage] = &[
    TryStart,
    OpenHatch,
    Prove(Ac),
    Measure(Ac, A, B),
    Measure(Ac, A, Earth),
    Measure(Ac, B, Earth),
    Reprove(Ac),
    Withdraw,
    CloseHatch,
];
// The converter cabinet also contains a stored-energy DC link. Verify
// the meter on the reference in each mode, on both sides of its readings.
const CONVERTER: &[Stage] = &[
    TryStart,
    Discharge,
    OpenHatch,
    Prove(Ac),
    Measure(Ac, A, B),
    Measure(Ac, A, C),
    Measure(Ac, B, C),
    Measure(Ac, A, Earth),
    Measure(Ac, B, Earth),
    Measure(Ac, C, Earth),
    Reprove(Ac),
    Prove(Dc),
    Measure(Dc, Negative, Positive),
    Measure(Dc, Negative, Earth),
    Measure(Dc, Positive, Earth),
    Reprove(Dc),
    Withdraw,
    CloseHatch,
];
// A known live reading ends the test at the first pair. Never continue
// through a simulated discharge or present a chain of false zeros.
const ENERGIZED: &[Stage] = &[
    TryStart,
    OpenHatch,
    Prove(Ac),
    Measure(Ac, A, B),
    Withdraw,
    CloseHatch,
];

#[derive(Debug, Clone, Copy)]
pub struct VoltageTest {
    sequence: &'static [Stage],
    index: usize,
    elapsed: f32,
    pub live: bool,
    // An overnight job may already have the distribution compartment
    // open. Leave it exactly as found, including the inner branch guard.
    already_open: bool,
    failed: bool,
}

impl VoltageTest {
    pub(super) fn new(converter: bool, live: bool, already_open: bool) -> Self {
        Self {
            sequence: if live {
                ENERGIZED
            } else if converter {
                CONVERTER
            } else {
                PEDESTAL
            },
            index: 0,
            elapsed: 0.,
            live,
            already_open,
            failed: false,
        }
    }

    fn interval(self, stage: Stage) -> f32 {
        if self.already_open && matches!(stage, OpenHatch | CloseHatch) {
            0.
        } else if self.live && matches!(stage, Measure(..)) {
            1.18
        } else {
            stage.seconds()
        }
    }

    pub(super) fn duration(self) -> f32 {
        self.sequence.iter().map(|&s| self.interval(s)).sum()
    }

    pub fn stage(self) -> Stage {
        self.sequence.get(self.index).copied().unwrap_or(CloseHatch)
    }

    pub fn previous(self) -> Option<Stage> {
        self.index.checked_sub(1).map(|i| self.sequence[i])
    }

    pub fn fraction(self) -> f32 {
        if self.index == self.sequence.len() {
            return 1.;
        }
        (self.elapsed / self.interval(self.stage())).clamp(0., 1.)
    }

    /// Temporary access to the rear compartment is part of the meter
    /// sequence. It never releases the front door or a service interlock.
    pub fn hatch(self) -> f32 {
        if self.already_open {
            return 1.;
        }
        match self.stage() {
            TryStart | Discharge => 0.,
            OpenHatch => self.fraction(),
            CloseHatch => 1. - self.fraction(),
            _ => 1.,
        }
    }

    pub fn kit_out(self) -> bool {
        matches!(self.stage(), Prove(_) | Measure(..) | Reprove(_) | Withdraw)
    }

    /// The first part of every step is probe travel. Never display a zero
    /// while the operator is moving a lead from one terminal to the next.
    pub fn contact(self) -> bool {
        self.stage().sockets().is_some() && self.fraction() >= 0.40
    }

    /// A live reading remains a stop condition while leads are withdrawn.
    pub fn detected(self) -> bool {
        self.live
            && match self.stage() {
                Measure(..) => self.contact(),
                Withdraw | CloseHatch => true,
                _ => false,
            }
    }

    /// The proving source is independent of the charger's supply. A live
    /// cabinet stops at the first pair, whose voltage is the bay nameplate.
    pub fn reading(self, device: Breaker) -> Option<(u16, Mode)> {
        if !self.contact() {
            return None;
        }
        match self.stage() {
            Prove(mode) | Reprove(mode) => Some((240, mode)),
            Measure(mode, ..) => Some((if self.live { device.volts } else { 0 }, mode)),
            _ => None,
        }
    }

    /// Integrate every crossed observation, including on a very long frame.
    /// The renderer, hints and camera never decide the outcome of the test.
    fn advance(&mut self, dt: f32, finish: bool, energized: bool, reference_ok: bool) {
        self.elapsed += dt;
        while let Some(&stage) = self.sequence.get(self.index) {
            let interval = self.interval(stage);
            if !finish && self.elapsed < interval {
                break;
            }
            self.failed |= match stage {
                Prove(_) | Reprove(_) => !reference_ok,
                Measure(..) => energized,
                _ => false,
            };
            self.index += 1;
            self.elapsed = (self.elapsed - interval).max(0.);
        }
    }

    fn passed(self) -> bool {
        !self.failed && !self.live && self.index == self.sequence.len()
    }
}

impl Work {
    pub fn measuring(&self) -> Option<VoltageTest> {
        self.voltage
            .filter(|_| self.last == Some(Action::Check) && self.remaining > 0.)
    }

    pub(super) fn advance_voltage_test(&mut self, dt: f32) {
        let live = self.powered();
        let secured = self.off
            && self.lock
            && self.tag
            && self.feeds_ticket()
            && !self.local_trip
            && !self.recovery;
        let Some(meter) = &mut self.voltage else {
            return;
        };
        meter.failed |= !secured;
        // There is no random instrument failure on the game kit. Both
        // reference observations are still required for a completed test.
        meter.advance(dt, self.remaining <= 0., live, true);
        if self.remaining <= 0. {
            self.verified = meter.passed();
            self.voltage = None;
            self.facts = if self.verified {
                self.recheck = false;
                if self.power.spec.count > 0 {
                    "AC input and DC bus at 0 V. Meter rechecked."
                } else {
                    "AC input at 0 V. Meter rechecked."
                }
            } else if live {
                "Voltage detected. The locked breaker feeds a different bay."
            } else {
                "Isolation unconfirmed. Check the feed and personal lock."
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rechecking_an_open_compartment_never_cycles_the_hatch() {
        for live in [false, true] {
            let mut test = VoltageTest::new(true, live, true);
            let mut readings = Vec::new();
            while test.index < test.sequence.len() {
                assert!(!matches!(test.stage(), OpenHatch | CloseHatch));
                assert_eq!(test.hatch(), 1.);
                if test.contact() && readings.last() != Some(&test.stage()) {
                    readings.push(test.stage());
                }
                test.advance(1. / 60., false, live, true);
            }
            assert_eq!(readings.len(), if live { 2 } else { 13 });
            assert_eq!(test.hatch(), 1.);
            assert_eq!(test.passed(), !live);
            assert!(!test.kit_out());
        }
    }

    #[test]
    fn a_failed_reference_invalidates_every_zero_in_that_mode() {
        for converter in [false, true] {
            let plan = VoltageTest::new(converter, false, false);
            for &bad in plan
                .sequence
                .iter()
                .filter(|s| matches!(s, Prove(_) | Reprove(_)))
            {
                let mut test = plan;
                for &stage in plan.sequence {
                    assert_eq!(test.stage(), stage);
                    assert!(!test.passed());
                    test.advance(stage.seconds(), false, false, stage != bad);
                }
                assert!(!test.passed());
            }
        }
    }
}
