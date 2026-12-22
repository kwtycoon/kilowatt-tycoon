//! Shared words for charger faults, restarts and lost connections. Solo
//! cards, connected notices and the charger inspectors all use them, so a
//! faulted charger is never called offline.
use crate::components::{Charger, FaultType};
use crate::resources::PlayerProfile;
use kwt_engine::faults::Restart;
use kwt_engine::rf::LinkState;

/// No network link. Only this is ever called offline.
pub const NO_CONNECTION: &str = "No connection";

/// The operator's short name, or a plain word before one is chosen.
pub fn hero_name(profile: &PlayerProfile) -> &'static str {
    profile.character.map_or("your hero", |c| c.call_sign())
}

/// "Charger 3 · Ground Fault"
pub fn fault_title(charger: &str, fault: FaultType) -> String {
    format!("{charger} · {}", fault.display_name())
}

/// What the player can do next.
pub fn next_step(fault: FaultType, offline: bool, hero: &str) -> String {
    if fault.requires_technician() {
        format!("Send {hero} or a technician")
    } else if offline {
        format!("No connection. Send {hero} to restart it")
    } else {
        "Restart it".into()
    }
}

/// What the fault did to the car on the charger. None if it was idle.
pub fn car_outcome(c: &Charger) -> Option<String> {
    let fault = c.current_fault?;
    if c.is_charging && !fault.stops_charging() {
        return Some("Car finishing".into());
    }
    if c.connectors.interrupted {
        return Some("Charge ended and billed".into());
    }
    // The last receipt was cut by this fault if it opened before it.
    let at = c.fault_occurred_at?;
    c.receipt
        .as_ref()
        .filter(|r| r.interrupted && r.opened_at <= at)
        .map(|r| format!("Charge ended, ${:.2} billed", r.revenue))
}

/// The detail line of a fault notice: the car, then the next step.
pub fn fault_detail(c: &Charger, fault: FaultType, hero: &str) -> String {
    let step = if c.restart.is_some_and(|r| r.automatic) {
        "O&M restarting".into()
    } else if matches!(c.recovery, kwt_engine::faults::Recovery::Pending(_))
        && c.link != LinkState::Offline
    {
        "O&M restart queued".into()
    } else {
        next_step(fault, c.link == LinkState::Offline, hero)
    };
    match car_outcome(c) {
        Some(car) => format!("{car}  ·  {step}"),
        None => step,
    }
}

pub fn reduced_power(c: &Charger) -> String {
    let state = if c.rack_offline() {
        "No power"
    } else {
        "Reduced power"
    };
    format!(
        "{state} · {:.1} of {:.1} kW",
        c.conversion().capacity_kw,
        c.rack_spec().nominal_kw()
    )
}

#[cfg(feature = "v2")]
pub fn rack_action(work: crate::network::RackWork) -> &'static str {
    use crate::network::RackWork::*;
    match work {
        Reset => "Reset modules",
        ServiceModules => "Service modules",
        CleanFilter => "Clean filter",
        ReplaceFilter => "Replace filter",
    }
}

#[cfg(feature = "v2")]
pub fn rack_label(offer: crate::network::RackOffer) -> String {
    let work = rack_action(offer.work);
    if offer.work == crate::network::RackWork::Reset {
        format!("{work} · Free")
    } else {
        format!("{work} · ${} max", offer.max_cents.div_ceil(100))
    }
}

/// "Restarting... 2 s"
pub fn restart_progress(r: &Restart) -> String {
    format!("Restarting... {:.0} s", r.remaining_secs.max(0.).ceil())
}

pub fn restart_failed(hero: &str) -> String {
    format!("Restart failed. Try again or send {hero}")
}

/// A short headline for conditions that are not faults: a running
/// restart or a lost network link.
pub fn condition(c: &Charger) -> Option<String> {
    if let Some(r) = &c.restart {
        Some(restart_progress(r))
    } else if c.link == LinkState::Offline {
        Some(NO_CONNECTION.into())
    } else {
        None
    }
}

/// "Technician could not finish. Send again for $X?"
pub fn retry_prompt(labour: f32) -> String {
    format!("Send again for ${labour:.2}? Nothing is charged until you approve.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::CharacterKind;
    use kwt_engine::charger::RemoteAction;

    #[test]
    fn a_fault_names_itself_and_the_next_step_never_offline() {
        let hero = "Mallard";
        assert_eq!(
            fault_title("Charger 3", FaultType::GroundFault),
            "Charger 3 · Ground Fault"
        );
        assert_eq!(
            next_step(FaultType::GroundFault, false, hero),
            "Send Mallard or a technician"
        );
        assert_eq!(
            next_step(FaultType::PaymentError, false, hero),
            "Restart it"
        );
        assert_eq!(
            next_step(FaultType::FirmwareFault, true, hero),
            "No connection. Send Mallard to restart it"
        );
        for fault in [
            FaultType::GroundFault,
            FaultType::PaymentError,
            FaultType::CableDamage,
        ] {
            let mut c = Charger {
                current_fault: Some(fault),
                ..Default::default()
            };
            assert!(!fault_detail(&c, fault, hero).contains("offline"));
            c.link = LinkState::Offline;
            assert!(!fault_detail(&c, fault, hero).contains("offline"));
        }
        let profile = PlayerProfile {
            character: Some(CharacterKind::Ant),
            ..PlayerProfile::new()
        };
        assert_eq!(hero_name(&profile), "Ant");
        assert_eq!(hero_name(&PlayerProfile::new()), "your hero");
    }

    #[test]
    fn the_notice_says_what_happened_to_the_car() {
        let mut c = Charger {
            current_fault: Some(FaultType::PaymentError),
            is_charging: true,
            ..Default::default()
        };
        assert_eq!(car_outcome(&c).as_deref(), Some("Car finishing"));
        c.current_fault = Some(FaultType::GroundFault);
        c.is_charging = false;
        assert_eq!(car_outcome(&c), None);
        c.connectors.interrupted = true;
        assert_eq!(car_outcome(&c).as_deref(), Some("Charge ended and billed"));
        c.connectors.interrupted = false;
        c.fault_occurred_at = Some(100.);
        c.receipt = Some(kwt_engine::session::OutletReceipt {
            serial: 1,
            opened_at: 40.,
            opening_kwh: 0.,
            energy_kwh: 6.,
            soc_percent: None,
            revenue: 3.5,
            head: 0,
            evcc_id: String::new(),
            roaming: false,
            contract: None,
            interrupted: true,
        });
        assert_eq!(
            fault_detail(&c, FaultType::GroundFault, "Ant"),
            "Charge ended, $3.50 billed  ·  Send Ant or a technician"
        );
        // A charge that started after the fault was not cut by it.
        c.receipt.as_mut().unwrap().opened_at = 120.;
        assert_eq!(car_outcome(&c), None);
    }

    #[test]
    fn restarts_and_lost_links_have_their_own_words() {
        let mut c = Charger::default();
        assert_eq!(condition(&c), None);
        c.link = LinkState::Offline;
        assert_eq!(condition(&c).as_deref(), Some("No connection"));
        c.restart = Some(Restart {
            action: RemoteAction::SoftReboot,
            remaining_secs: 1.2,
            total_secs: 2.,
            clears: true,
            automatic: false,
        });
        assert_eq!(condition(&c).as_deref(), Some("Restarting... 2 s"));
        assert_eq!(
            restart_failed("Doc"),
            "Restart failed. Try again or send Doc"
        );
        assert!(retry_prompt(180.).starts_with("Send again for $180.00?"));
    }
}
