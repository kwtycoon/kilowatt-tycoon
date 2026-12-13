//! One row per fault kind. Every game fact about a fault lives here;
//! protocol codes live in each protocol adapter.
use crate::charger::{ChargerState, FaultType, RemoteAction};
use serde::Serialize;

/// What a fault is and how it is fixed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaultSpec {
    pub kind: FaultType,
    /// Player wording. Also sent as OCPP info and techInfo.
    pub name: &'static str,
    /// Reliability lost each time it happens.
    pub reliability_penalty: f32,
    /// Odds it clears itself once before alerting. For a communication
    /// error this is the chance per handshake retry.
    pub self_recovery: f32,
    /// The self-test waits until no connector is engaged.
    pub self_test_unplugged: bool,
    /// False: a car already charging can finish.
    pub stops_charging: bool,
    /// New cars may still start with an authorized app or RFID token.
    pub accepts_tokens: bool,
    pub fix: Fix,
}

/// How a fault is cleared.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fix {
    /// Any restart clears it, soft or hard.
    Restart,
    /// Only a hard restart reloads the firmware.
    HardRestart,
    /// On site and free: release the latch. A priority rescue that never
    /// fails and does not renew the cabinet.
    Release { secs: f32 },
    /// On site with parts. Renews the cabinet, may fail and need a return visit.
    Repair {
        secs: f32,
        part: Part,
        base_parts: f32,
    },
}

/// What a repair replaces.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "FaultPart"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// A ground-fault kit, priced at the row's base parts cost.
    Kit,
    /// A damaged lead, priced by its connector standard.
    Lead,
    /// A stolen lead, priced by the charger and booked as theft.
    StolenLead,
}

/// Which warranty clause pays for the parts.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "FaultCover"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cover {
    /// No parts to cover.
    None,
    /// Standard and higher tiers cover damaged parts.
    Damage,
    /// Comprehensive and Premium also cover a stolen lead.
    Theft,
}

const fn row(
    kind: FaultType,
    name: &'static str,
    reliability_penalty: f32,
    self_recovery: f32,
    fix: Fix,
) -> FaultSpec {
    FaultSpec {
        kind,
        name,
        reliability_penalty,
        self_recovery,
        self_test_unplugged: false,
        stops_charging: true,
        accepts_tokens: false,
        fix,
    }
}

/// In declaration order of [`FaultType`].
const FAULTS: &[FaultSpec; 7] = &[
    row(
        FaultType::CommunicationError,
        "Communication Error",
        0.10,
        0.8,
        Fix::Restart,
    ),
    row(
        FaultType::StuckConnector,
        "Connector stuck",
        0.10,
        0.,
        Fix::Release { secs: 360. },
    ),
    row(
        FaultType::CableDamage,
        "Cable Damage",
        0.25,
        0.,
        Fix::Repair {
            secs: 1200.,
            part: Part::Lead,
            base_parts: 350.,
        },
    ),
    // The card terminal is not in the power path. A car that has started
    // can finish, and tokens can still be authorized over the network.
    FaultSpec {
        stops_charging: false,
        accepts_tokens: true,
        ..row(
            FaultType::PaymentError,
            "Payment Error",
            0.12,
            0.5,
            Fix::Restart,
        )
    },
    // The self-test runs only once the lead is out.
    FaultSpec {
        self_test_unplugged: true,
        ..row(
            FaultType::GroundFault,
            "Ground Fault",
            0.20,
            0.3,
            Fix::Repair {
                secs: 900.,
                part: Part::Kit,
                base_parts: 200.,
            },
        )
    },
    row(
        FaultType::FirmwareFault,
        "Firmware Fault",
        0.15,
        0.5,
        Fix::HardRestart,
    ),
    // The base parts cost is 0. The lead price depends on the charger.
    row(
        FaultType::CableTheft,
        "Cable Theft",
        0.25,
        0.,
        Fix::Repair {
            secs: 1200.,
            part: Part::StolenLead,
            base_parts: 0.,
        },
    ),
];

// Row i describes variant i.
const _: () = {
    let mut i = 0;
    while i < FAULTS.len() {
        assert!(FAULTS[i].kind as usize == i);
        assert!(FaultType::ALL[i] as usize == i);
        i += 1;
    }
};

impl FaultType {
    /// Every kind, in declaration order.
    pub const ALL: [FaultType; 7] = [
        FaultType::CommunicationError,
        FaultType::StuckConnector,
        FaultType::CableDamage,
        FaultType::PaymentError,
        FaultType::GroundFault,
        FaultType::FirmwareFault,
        FaultType::CableTheft,
    ];

    /// This kind's row of the fault table.
    pub const fn spec(self) -> &'static FaultSpec {
        &FAULTS[self as usize]
    }

    /// How this kind is cleared.
    pub const fn fix(self) -> Fix {
        self.spec().fix
    }

    pub const fn display_name(&self) -> &'static str {
        self.spec().name
    }

    pub const fn reliability_penalty(&self) -> f32 {
        self.spec().reliability_penalty
    }

    /// Base parts cost. Lead prices depend on the charger: see `parts_price`.
    pub const fn repair_cost(&self) -> f32 {
        match self.fix() {
            Fix::Repair { base_parts, .. } => base_parts,
            _ => 0.,
        }
    }

    /// On-site work in game seconds. 0 for a remote restart.
    pub const fn repair_duration_secs(&self) -> f32 {
        match self.fix() {
            Fix::Release { secs } | Fix::Repair { secs, .. } => secs,
            Fix::Restart | Fix::HardRestart => 0.,
        }
    }

    pub const fn requires_technician(&self) -> bool {
        !matches!(self.fix(), Fix::Restart | Fix::HardRestart)
    }

    /// Odds the charger clears this fault by itself, once, before it raises
    /// an alert: a retry and replug with the car, a terminal or firmware
    /// restart, or an unplugged self-test after a ground fault.
    pub const fn self_recovery(&self) -> f32 {
        self.spec().self_recovery
    }

    /// Whether a working restart clears this fault. A soft restart reloads
    /// the application but not the firmware.
    pub const fn cleared_by(&self, action: RemoteAction) -> bool {
        match self.fix() {
            Fix::Restart => action.is_restart(),
            Fix::HardRestart => matches!(action, RemoteAction::HardReboot),
            Fix::Release { .. } | Fix::Repair { .. } => false,
        }
    }

    /// The restart that clears a software fault, or a soft one otherwise.
    pub const fn restart_action(self) -> RemoteAction {
        match self.fix() {
            Fix::HardRestart => RemoteAction::HardReboot,
            _ => RemoteAction::SoftReboot,
        }
    }

    pub const fn stops_charging(&self) -> bool {
        self.spec().stops_charging
    }

    pub const fn to_charger_state(&self) -> ChargerState {
        if self.requires_technician() {
            ChargerState::Offline
        } else {
            ChargerState::Warning
        }
    }

    /// A free on-site release of a held vehicle.
    pub const fn is_rescue(self) -> bool {
        matches!(self.fix(), Fix::Release { .. })
    }

    pub const fn part(self) -> Option<Part> {
        match self.fix() {
            Fix::Repair { part, .. } => Some(part),
            _ => None,
        }
    }

    /// The repair fits a new lead.
    pub const fn replaces_lead(self) -> bool {
        matches!(self.part(), Some(Part::Lead | Part::StolenLead))
    }

    /// The parts are booked as theft.
    pub const fn is_theft(self) -> bool {
        matches!(self.part(), Some(Part::StolenLead))
    }

    /// A completed repair renews the cabinet.
    pub const fn resets_age(self) -> bool {
        matches!(self.fix(), Fix::Repair { .. })
    }

    pub const fn warranty(self) -> Cover {
        match self.part() {
            Some(Part::Kit | Part::Lead) => Cover::Damage,
            Some(Part::StolenLead) => Cover::Theft,
            None => Cover::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fault_table_matches_rules() {
        use FaultType::*;
        for f in FaultType::ALL {
            let s = f.spec();
            assert_eq!(s.kind, f);
            let restart = matches!(s.fix, Fix::Restart | Fix::HardRestart);
            assert_eq!(f.requires_technician(), !restart);
            assert_eq!(f.repair_duration_secs() > 0., f.requires_technician());
            assert_eq!(f.cleared_by(RemoteAction::HardReboot), restart);
            assert!(f.cleared_by(f.restart_action()) == restart);
            let state = if restart {
                ChargerState::Warning
            } else {
                ChargerState::Offline
            };
            assert_eq!(f.to_charger_state(), state);
            assert_eq!(
                f.replaces_lead() || f.part() == Some(Part::Kit),
                f.resets_age()
            );
            assert!(!f.is_rescue() || f.part().is_none());
            assert_eq!(f.stops_charging(), !f.spec().accepts_tokens);
        }

        // The values before the table, kind by kind.
        let snapshot = [
            (
                CommunicationError,
                "Communication Error",
                0.10,
                0.,
                0.,
                0.8,
                false,
            ),
            (StuckConnector, "Connector stuck", 0.10, 0., 360., 0., true),
            (CableDamage, "Cable Damage", 0.25, 350., 1200., 0., true),
            (PaymentError, "Payment Error", 0.12, 0., 0., 0.5, false),
            (GroundFault, "Ground Fault", 0.20, 200., 900., 0.3, true),
            (FirmwareFault, "Firmware Fault", 0.15, 0., 0., 0.5, false),
            (CableTheft, "Cable Theft", 0.25, 0., 1200., 0., true),
        ];
        for (f, name, penalty, cost, secs, recovery, tech) in snapshot {
            assert_eq!(f.display_name(), name);
            assert_eq!(f.reliability_penalty(), penalty);
            assert_eq!(f.repair_cost(), cost);
            assert_eq!(f.repair_duration_secs(), secs);
            assert_eq!(f.self_recovery(), recovery);
            assert_eq!(f.requires_technician(), tech);
            assert_eq!(f.stops_charging(), f != PaymentError);
            assert_eq!(f.spec().accepts_tokens, f == PaymentError);
            assert_eq!(f.spec().self_test_unplugged, f == GroundFault);
            assert_eq!(f.is_rescue(), f == StuckConnector);
            assert_eq!(f.is_theft(), f == CableTheft);
            assert_eq!(f.replaces_lead(), matches!(f, CableDamage | CableTheft));
            let hard = f == FirmwareFault;
            assert_eq!(
                f.restart_action(),
                if hard {
                    RemoteAction::HardReboot
                } else {
                    RemoteAction::SoftReboot
                }
            );
            for a in [
                RemoteAction::SoftReboot,
                RemoteAction::HardReboot,
                RemoteAction::ReleaseConnector,
                RemoteAction::Disable,
                RemoteAction::Enable,
            ] {
                let clears = match a {
                    RemoteAction::SoftReboot => !tech && !hard,
                    RemoteAction::HardReboot => !tech,
                    _ => false,
                };
                assert_eq!(f.cleared_by(a), clears, "{f:?} {a:?}");
            }
            let cover = match f {
                GroundFault | CableDamage => Cover::Damage,
                CableTheft => Cover::Theft,
                _ => Cover::None,
            };
            assert_eq!(f.warranty(), cover);
        }
    }
}
