//! Charger component and related types

use crate::rf::LinkState;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
mod connector;
mod idle;
pub use idle::IdleCharge;
mod power_rack;
mod standard;
pub use connector::{
    CONTACT_NAMES, CONTACTS, CableMotion, Connectors, LeadWear, ReleaseRetry, ServiceHold,
    ServiceTask,
};
pub use power_rack::{
    AirFilter, Conversion, LoadPulse, MODULES, PowerFlow, PowerModule, PowerRack, RackSpec,
    RackWork,
};
pub use standard::{ConnectorStandard, LeadSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RepairRequestId(pub u64);

pub use crate::connector::ChargerType;

/// Charger operational state
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Reflect)]
pub enum ChargerState {
    #[default]
    Available,
    Charging,
    Warning,
    Offline,
    Disabled,
}

impl ChargerState {
    pub fn display_name(&self) -> &'static str {
        match self {
            ChargerState::Available => "Available",
            ChargerState::Charging => "Charging",
            ChargerState::Warning => "Warning",
            // A hardware fault. "Offline" means only a lost network link.
            ChargerState::Offline => "Out of service",
            ChargerState::Disabled => "Disabled",
        }
    }

    pub fn sprite_suffix(&self) -> &'static str {
        match self {
            ChargerState::Available => "available",
            ChargerState::Charging => "charging",
            ChargerState::Warning => "warning",
            ChargerState::Offline => "offline",
            ChargerState::Disabled => "offline",
        }
    }
}

pub use crate::dispatch::Phase;

/// Fault types that can occur on chargers
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultType {
    CommunicationError,
    /// The meter has closed but the latch is still holding a customer's
    /// vehicle. On-site assistance can free it without replacing the lead.
    StuckConnector,
    CableDamage,
    PaymentError,
    GroundFault,
    FirmwareFault,
    CableTheft,
}

impl FaultType {
    pub fn display_name(&self) -> &'static str {
        match self {
            FaultType::CommunicationError => "Communication Error",
            FaultType::StuckConnector => "Connector stuck",
            FaultType::CableDamage => "Cable Damage",
            FaultType::PaymentError => "Payment Error",
            FaultType::GroundFault => "Ground Fault",
            FaultType::FirmwareFault => "Firmware Fault",
            FaultType::CableTheft => "Cable Theft",
        }
    }

    /// Reliability penalty when this fault occurs (minimum 10%, up to 25% for severe faults)
    pub fn reliability_penalty(&self) -> f32 {
        match self {
            FaultType::CommunicationError => 0.10, // Minor - 10%
            FaultType::StuckConnector => 0.10,
            FaultType::PaymentError => 0.12,  // Minor/medium - 12%
            FaultType::FirmwareFault => 0.15, // Medium - 15%
            FaultType::GroundFault => 0.20,   // Serious - 20%
            FaultType::CableDamage => 0.25,   // Severe - 25%
            FaultType::CableTheft => 0.25,    // Severe - 25%
        }
    }

    /// Get the repair cost for this fault type (parts + dispatch)
    pub fn repair_cost(&self) -> f32 {
        match self {
            FaultType::CommunicationError | FaultType::StuckConnector => 0.0,
            FaultType::PaymentError => 0.0,
            FaultType::FirmwareFault => 0.0,
            FaultType::GroundFault => 200.0,
            FaultType::CableDamage => 350.0,
            // Cable theft base cost is 0 here; the actual replacement cost varies
            // by charger power tier and is computed via Charger::cable_replacement_cost().
            FaultType::CableTheft => 0.0,
        }
    }

    /// Warranty and labour are applied after pricing the actual damaged
    /// assembly. A failed cooled lead includes its lines and couplings.
    pub fn parts_price<O>(self, c: &Charger<O>) -> f32 {
        match self {
            Self::CableTheft => c.cable_replacement_cost(),
            Self::CableDamage => match c.lead_set().standard(c.service_head()) {
                ConnectorStandard::Mcs => 1_200.,
                ConnectorStandard::Nacs => 400.,
                _ => self.repair_cost(),
            },
            _ => self.repair_cost(),
        }
    }

    /// Get the repair duration in game seconds (0 = instant remote fix)
    pub fn repair_duration_secs(&self) -> f32 {
        match self {
            FaultType::CommunicationError => 0.0, // Instant (remote reboot)
            FaultType::PaymentError => 0.0,       // Instant (remote reboot)
            FaultType::FirmwareFault => 0.0,      // Instant (remote reboot)
            FaultType::GroundFault => 900.0,      // 15 minutes
            FaultType::StuckConnector => 360.0,
            FaultType::CableDamage => 1200.0, // 20 minutes
            FaultType::CableTheft => 1200.0,  // 20 minutes (cable replacement)
        }
    }

    /// Check if this fault requires a technician (vs remote fix)
    pub fn requires_technician(&self) -> bool {
        matches!(
            self,
            FaultType::GroundFault
                | FaultType::CableDamage
                | FaultType::CableTheft
                | FaultType::StuckConnector
        )
    }

    /// Odds the charger clears this fault by itself, once, before it raises
    /// an alert: a retry and replug with the car, a terminal or firmware
    /// restart, or an unplugged self-test after a ground fault.
    pub fn self_recovery(&self) -> f32 {
        match self {
            FaultType::CommunicationError => 0.8,
            FaultType::PaymentError | FaultType::FirmwareFault => 0.5,
            FaultType::GroundFault => 0.3,
            FaultType::StuckConnector | FaultType::CableDamage | FaultType::CableTheft => 0.,
        }
    }

    /// Whether a working restart clears this fault. A soft restart reloads
    /// the application but not the firmware.
    pub fn cleared_by(&self, action: RemoteAction) -> bool {
        !self.requires_technician()
            && !(*self == FaultType::FirmwareFault && action == RemoteAction::SoftReboot)
    }

    /// The card terminal is not in the power path. A car that has started
    /// can finish, and tokens can still be authorized over the network.
    pub fn stops_charging(&self) -> bool {
        *self != FaultType::PaymentError
    }

    /// Get the charger state corresponding to this fault type
    pub fn to_charger_state(&self) -> ChargerState {
        match self {
            FaultType::CommunicationError | FaultType::FirmwareFault | FaultType::PaymentError => {
                ChargerState::Warning
            }
            FaultType::GroundFault
            | FaultType::CableDamage
            | FaultType::CableTheft
            | FaultType::StuckConnector => ChargerState::Offline,
        }
    }
}

/// Charger reliability tier - affects failure rates and efficiency
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChargerTier {
    /// Budget tier: higher failure rate, lower efficiency
    Value,
    /// Standard tier: average reliability
    #[default]
    Standard,
    /// Premium tier: low failure rate, high efficiency
    Premium,
}

impl ChargerTier {
    pub fn display_name(&self) -> &'static str {
        match self {
            ChargerTier::Value => "Value",
            ChargerTier::Standard => "Standard",
            ChargerTier::Premium => "Premium",
        }
    }

    /// Build quality, on top of the model's own fault rate.
    pub fn fault_multiplier(&self) -> f32 {
        match self {
            ChargerTier::Value => 1.2,
            ChargerTier::Standard => 1.0,
            ChargerTier::Premium => 0.7,
        }
    }

    /// Efficiency multiplier (affects power conversion losses)
    pub fn efficiency(&self) -> f32 {
        match self {
            ChargerTier::Value => 0.88,
            ChargerTier::Standard => 0.92,
            ChargerTier::Premium => 0.96,
        }
    }

    /// Connector jam chance multiplier
    pub fn jam_multiplier(&self) -> f32 {
        match self {
            ChargerTier::Value => 1.5,
            ChargerTier::Standard => 1.0,
            ChargerTier::Premium => 0.3,
        }
    }

    /// Remote action success rate modifier (added to base rate)
    pub fn action_success_bonus(&self) -> f32 {
        match self {
            ChargerTier::Value => -0.10, // 10% less likely to succeed
            ChargerTier::Standard => 0.0,
            ChargerTier::Premium => 0.15, // 15% more likely to succeed
        }
    }
}

/// Remote action types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RemoteAction {
    SoftReboot,
    HardReboot,
    ReleaseConnector,
    Disable,
    Enable,
}

impl RemoteAction {
    /// Cooldown duration in game seconds
    pub fn cooldown_seconds(&self) -> f32 {
        match self {
            RemoteAction::SoftReboot => 30.0,
            RemoteAction::HardReboot => 120.0,
            RemoteAction::ReleaseConnector => 10.0,
            RemoteAction::Disable => 0.0,
            RemoteAction::Enable => 0.0,
        }
    }

    /// Base success rate (0.0 - 1.0). About one restart in twenty fails.
    pub fn success_rate(&self) -> f32 {
        match self {
            RemoteAction::SoftReboot => 0.95,
            RemoteAction::HardReboot => 0.95,
            RemoteAction::ReleaseConnector => 0.80,
            RemoteAction::Disable => 1.0,
            RemoteAction::Enable => 1.0,
        }
    }

    /// How long a remote restart keeps the charger down, in game seconds
    /// of connected play. Solo play uses [`crate::faults::VISIBLE_RESTART_SECS`].
    pub fn restart_seconds(&self) -> f32 {
        match self {
            RemoteAction::HardReboot => 180.,
            _ => 60.,
        }
    }
}

pub use crate::session::OutletReceipt;

/// Main charger component
#[derive(Component, Debug, Clone, Serialize, Deserialize)]
pub struct Charger<O = ()> {
    pub id: String,
    pub name: String,
    pub charger_type: ChargerType,
    pub max_power_kw: f32,
    pub rated_power_kw: f32,
    pub phase: Phase,
    pub health: f32,
    /// Whether a charging session is currently active
    pub is_charging: bool,
    pub current_power_kw: f32,
    pub is_disabled: bool,
    /// Open upstream isolator. Saved work reconstructs this interlock from
    /// the held circuit, independently of remote availability settings.
    #[serde(skip)]
    pub isolated: bool,
    /// Set by the site's radio scan. Saves leave it out and derive it again.
    #[serde(skip)]
    pub link: LinkState,
    pub current_fault: Option<FaultType>,
    /// Whether the current fault has been discovered (by a driver or O&M system)
    pub fault_discovered: bool,
    /// Cooldowns: action -> remaining game seconds
    pub cooldowns: HashMap<RemoteAction, f32>,
    /// Scripted fault trigger time (game seconds), if any
    pub scripted_fault_time: Option<f32>,
    pub scripted_fault_type: Option<FaultType>,
    /// Connector jam chance (0.0 - 1.0)
    pub connector_jam_chance: f32,
    pub connectors: Connectors,
    #[serde(default)]
    pub rack: PowerRack,
    #[serde(skip)]
    pub flow: PowerFlow,
    /// Live transaction edges survive settlement until each feed has read them.
    #[serde(skip)]
    pub receipt: Option<OutletReceipt>,
    /// An additional line on the same visit, settled once on release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle: Option<IdleCharge>,
    #[serde(skip)]
    pub opened_at: Option<f32>,
    /// Standalone outlet ceiling enforced by the electrical path this tick.
    #[serde(skip)]
    pub profile_kw: Option<f32>,
    #[serde(skip)]
    pub pulse: LoadPulse,
    /// An explicitly installed kit overrides the factory configuration.
    #[serde(rename = "connector_type")]
    pub leads: Option<LeadSet>,
    /// Grid position if placed from build mode
    pub grid_position: Option<(i32, i32)>,
    /// Power requested by the charging session (kW)
    pub requested_power_kw: f32,
    /// Power allocated by site dispatch after constraints (kW)
    pub allocated_power_kw: f32,
    /// Game time when session started (for FCFS ordering)
    pub session_start_game_time: Option<f32>,
    /// Charger tier (affects reliability and efficiency)
    pub tier: ChargerTier,
    /// Cumulative operating hours (for MTBF calculation)
    pub operating_hours: f64,
    /// Hours since last random fault (reset when fault occurs)
    pub hours_since_last_fault: f64,

    // === Reliability & Fault Tracking ===
    /// Reliability score (0.0 - 1.0). Affects driver preference for this charger.
    /// Degrades on faults/downtime, recovers on successful sessions.
    pub reliability: f32,
    /// Game time when current fault actually occurred (charger broke)
    pub fault_occurred_at: Option<f32>,
    /// Game time when fault was detected (player notified)
    pub fault_detected_at: Option<f32>,
    /// Whether the current fault has been detected/notified to the player
    pub fault_is_detected: bool,
    /// Monitoring's next step for this incident, including across a save.
    pub recovery: crate::faults::Recovery,
    /// The hardware transition and activity feed read this on the clearing tick.
    #[serde(skip)]
    pub automatic_fix: bool,

    // === KPI Tracking ===
    /// Total energy delivered by this charger (kWh)
    pub total_energy_delivered_kwh: f32,
    /// Energy delivered by this charger today (kWh), reset each day
    pub energy_delivered_kwh_today: f32,
    /// Number of completed charging sessions
    pub session_count: u32,
    /// Total revenue earned by this charger ($)
    pub total_revenue: f32,
    /// Total repair OpEx costs for this charger ($)
    pub total_repair_opex: f32,
    /// Service history stays with this installation, not the pad or site.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_hero_service: Option<O>,

    // === Video Advertisement ===
    /// Whether video advertisements are enabled on this charger
    pub video_ad_enabled: bool,
    /// Total ad revenue earned by this charger ($)
    pub total_ad_revenue: f32,
    /// Ad revenue accumulated during the current session, flushed to ledger at session end
    pub pending_ad_revenue: f32,

    // === Anti-theft ===
    /// Whether this charger has an anti-theft cable upgrade
    pub anti_theft_cable: bool,
    /// A restart in progress. The charger takes no car until it ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart: Option<crate::faults::Restart>,
    /// Switched off once the current car has finished and unplugged.
    #[serde(default)]
    pub disabling: bool,
    /// The charger has yet to retry or self-test its current fault.
    #[serde(default)]
    pub self_test: Option<f32>,
    /// Prepared once by the host's seeded incident stream. None on
    /// scripted stations and during the first-day tutorial.
    pub next_connection_roll: Option<f32>,
    /// A single incompatible vehicle is insufficient to condemn the unit.
    pub failed_vehicle: Option<String>,
}

impl<O> Default for Charger<O> {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            charger_type: ChargerType::DcFast,
            max_power_kw: 50.0,
            rated_power_kw: 50.0,
            phase: Phase::A,
            health: 1.0,
            is_charging: false,
            current_power_kw: 0.0,
            is_disabled: false,
            isolated: false,
            link: default(),
            current_fault: None,
            fault_discovered: false,
            cooldowns: HashMap::new(),
            scripted_fault_time: None,
            scripted_fault_type: None,
            connector_jam_chance: 0.0,
            connectors: Connectors::default(),
            rack: Default::default(),
            flow: Default::default(),
            receipt: None,
            idle: None,
            opened_at: None,
            profile_kw: None,
            pulse: Default::default(),
            leads: None,
            grid_position: None,
            requested_power_kw: 0.0,
            allocated_power_kw: 0.0,
            session_start_game_time: None,
            tier: ChargerTier::Standard,
            operating_hours: 0.0,
            hours_since_last_fault: 0.0,
            reliability: 1.0,
            fault_occurred_at: None,
            fault_detected_at: None,
            fault_is_detected: true, // No fault = nothing to detect
            recovery: default(),
            automatic_fix: false,
            total_energy_delivered_kwh: 0.0,
            energy_delivered_kwh_today: 0.0,
            session_count: 0,
            total_revenue: 0.0,
            total_repair_opex: 0.0,
            last_hero_service: None,
            video_ad_enabled: false,
            total_ad_revenue: 0.0,
            pending_ad_revenue: 0.0,
            anti_theft_cable: false,
            restart: None,
            disabling: false,
            self_test: None,
            next_connection_roll: None,
            failed_vehicle: None,
        }
    }
}

impl<O> Charger<O> {
    /// Stop the present interval immediately, including any service load.
    /// The ordinary billing system settles the interrupted customer once.
    pub fn isolate(&mut self) -> bool {
        self.isolated = true;
        self.is_disabled = true;
        self.current_power_kw = 0.;
        self.allocated_power_kw = 0.;
        self.requested_power_kw = 0.;
        self.flow = default();
        self.pulse = default();
        let first = self.is_charging && !self.connectors.interrupted;
        self.connectors.interrupted |= self.is_charging;
        first
    }

    /// End power delivery without releasing a physically attached lead.
    pub fn stop_session(&mut self) {
        self.is_charging = false;
        self.current_power_kw = 0.;
        self.requested_power_kw = 0.;
        self.allocated_power_kw = 0.;
        self.session_start_game_time = None;
    }

    /// Compute current state from underlying fields (single source of truth).
    /// State is derived from is_disabled, current_fault, and is_charging.
    pub fn state(&self) -> ChargerState {
        if self.is_disabled || self.isolated {
            ChargerState::Disabled
        } else if let Some(fault) = self.current_fault {
            fault.to_charger_state()
        } else if self.rack_offline() {
            ChargerState::Offline
        } else if self.is_charging {
            ChargerState::Charging
        } else {
            ChargerState::Available
        }
    }

    /// Match the physical reset to the fault, for both local operators and
    /// connected hosts. An idle reset without a fault is a soft reboot.
    pub fn reboot_action(&self) -> RemoteAction {
        if self.current_fault == Some(FaultType::FirmwareFault) {
            RemoteAction::HardReboot
        } else {
            RemoteAction::SoftReboot
        }
    }

    pub fn is_on_cooldown(&self, action: RemoteAction) -> bool {
        self.cooldowns.get(&action).copied().unwrap_or(0.0) > 0.0
    }

    pub fn start_cooldown(&mut self, action: RemoteAction) {
        self.cooldowns.insert(action, action.cooldown_seconds());
    }

    pub fn update_cooldowns(&mut self, delta: f32) {
        for cooldown in self.cooldowns.values_mut() {
            *cooldown = (*cooldown - delta).max(0.0);
        }
    }

    /// A new car needs a working charger that can reach its network to
    /// authorize the driver.
    pub fn can_accept_driver(&self) -> bool {
        self.state() == ChargerState::Available
            && self.link != LinkState::Offline
            && self.restart.is_none()
            && !self.disabling
    }

    /// An approved app or RFID token bypasses the card reader only.
    pub fn accepts_token(&self) -> bool {
        self.can_accept_driver()
            || (self.current_fault == Some(FaultType::PaymentError)
                && !self.is_disabled
                && !self.disabling
                && !self.isolated
                && !self.is_charging
                && !self.is_restarting()
                && !self.rack_offline()
                && self.link != LinkState::Offline)
    }

    pub fn can_book_token(&self) -> bool {
        !self.reserved_for_service() && self.accepts_token()
    }

    /// A Garage reservation holds the next booking. The driver already
    /// on the pad can still finish charging and put the plug back.
    pub fn can_book(&self) -> bool {
        !self.reserved_for_service() && self.can_accept_driver()
    }

    pub fn reserved_for_service(&self) -> bool {
        self.connectors.service
            || self.connectors.callout.is_some()
            || self.connectors.after_visit.is_some()
    }

    /// Check if the charger hardware is capable of delivering power.
    /// This is the single source of truth for operational status.
    /// An empty conversion path cannot supply a customer.
    pub fn can_deliver_power(&self) -> bool {
        !self.is_disabled
            && !self.isolated
            && !self.rack_offline()
            && self.restart.is_none()
            && self
                .current_fault
                .is_none_or(|fault| self.is_charging && !fault.stops_charging())
    }

    /// Check if the charger is currently operational and actively charging.
    /// Combines hardware capability with session state.
    pub fn is_operational(&self) -> bool {
        self.can_deliver_power() && self.is_charging
    }

    pub fn get_derated_power(&self) -> f32 {
        self.capacity_at_head(self.connectors.engaged)
    }

    pub(super) fn capacity_at_head(&self, head: Option<usize>) -> f32 {
        let lead = head.map_or(1., |i| {
            self.connectors.heads[i].power_factor(self.lead_set().standard(i))
        });
        self.conversion().capacity_kw * lead
    }

    /// Get the effective connector jam chance (base * tier multiplier)
    pub fn effective_jam_chance(&self) -> f32 {
        let wear = self.engaged_head().map_or(1., LeadWear::jam_multiplier);
        (self.connector_jam_chance * self.tier.jam_multiplier() * wear).clamp(0.0, 1.0)
    }

    /// Get effective action success rate (base + tier bonus). Switching a
    /// charger on or off always works.
    pub fn effective_action_success(&self, action: RemoteAction) -> f32 {
        if action != RemoteAction::ReleaseConnector {
            return action.success_rate();
        }
        (action.success_rate() + self.tier.action_success_bonus()).clamp(0.0, 1.0)
    }

    /// Odds of a random fault in this interval. An ageing unit fails up to
    /// half again as often as a new one.
    pub fn fault_probability(&self, delta_hours: f32) -> f32 {
        self.fault_probability_at(crate::faults::FaultPace::Solo, delta_hours)
            .min(0.25) as f32
    }

    /// Calculate the real power (kW) drawn from the grid for a given output power.
    /// Formula: P_input_kW = P_output_kW / efficiency
    /// This accounts for conversion losses in the charger.
    pub fn input_kw(&self, output_kw: f32) -> f32 {
        self.conversion().input_kw(output_kw)
    }

    /// Session attraction multiplier based on reliability.
    /// Drivers prefer reliable chargers. A perfect charger (1.0) gets full demand.
    /// Range: 0.5x (very unreliable) to 1.0x (perfect).
    pub fn session_attraction(&self) -> f32 {
        0.5 + (self.reliability * 0.5)
    }

    /// Degrade reliability due to a fault occurring.
    /// More severe faults cause a bigger immediate reliability hit (minimum 10%).
    pub fn degrade_reliability_fault(&mut self, fault_type: &FaultType) {
        let penalty = fault_type.reliability_penalty();
        self.reliability = (self.reliability - penalty).max(0.0);
    }

    /// Degrade reliability due to ongoing downtime (per game-hour while faulted)
    pub fn degrade_reliability_downtime(&mut self, delta_hours: f32) {
        self.reliability = (self.reliability - 0.005 * delta_hours).max(0.0);
    }

    /// Recover reliability from a successful session
    pub fn recover_reliability_session(&mut self, oem_recovery_mult: f32) {
        self.reliability = (self.reliability + 0.01 * oem_recovery_mult).min(1.0);
    }

    /// Recover reliability bonus for fast fault resolution
    pub fn recover_reliability_fast_fix(&mut self, downtime_secs: f32, oem_recovery_mult: f32) {
        // Faster fixes = bigger reliability recovery (up to +0.03)
        let recovery = if downtime_secs < 120.0 {
            0.03 // Very fast fix
        } else if downtime_secs < 600.0 {
            0.02 // Reasonable fix
        } else {
            0.01 // Slow but eventually fixed
        };
        self.reliability = (self.reliability + recovery * oem_recovery_mult).min(1.0);
    }

    /// Passive reliability recovery from maintenance investment.
    /// `maintenance_rate` is 0.0 (no investment) to 1.0 (max $50/hr).
    /// At max, recovers ~0.05 reliability per game-hour (~full recovery in 20 hours).
    pub fn recover_reliability_maintenance(&mut self, maintenance_rate: f32, delta_hours: f32) {
        let recovery = 0.05 * maintenance_rate * delta_hours;
        self.reliability = (self.reliability + recovery).min(1.0);
    }

    /// Calculate the apparent power (kVA) drawn from the grid for a given output power.
    /// Formula: S_kVA = P_input_kW / PF = P_output_kW / (efficiency * PF)
    /// This is what actually loads the transformer and grid infrastructure.
    pub fn input_kva(&self, output_kw: f32) -> f32 {
        self.input_kw(output_kw) / self.charger_type.power_factor()
    }

    /// Replacement-part cost when a cable is stolen, tiered by charger power.
    /// L2: $300; DCFC 50 kW: $1,000; 100 kW: $1,500; 150 kW: $1,750; 350 kW: $3,000.
    pub fn cable_replacement_cost(&self) -> f32 {
        match self.charger_type {
            ChargerType::AcLevel2 => 300.0,
            ChargerType::DcFast if self.lead_set().a == ConnectorStandard::Mcs => 8_000.0,
            ChargerType::DcFast => {
                if self.rated_power_kw <= 50.0 {
                    1_000.0
                } else if self.rated_power_kw <= 100.0 {
                    1_500.0
                } else if self.rated_power_kw <= 150.0 {
                    1_750.0
                } else {
                    3_000.0
                }
            }
        }
    }

    /// Price to upgrade this charger to an anti-theft cable (by type and power tier).
    /// L2: $800; DCFC 50 kW: $3,200; 150 kW: $6,000; 350 kW: $10,000.
    pub fn anti_theft_cable_price(&self) -> i32 {
        match self.charger_type {
            ChargerType::AcLevel2 => 800,
            ChargerType::DcFast if self.lead_set().a == ConnectorStandard::Mcs => 22_000,
            ChargerType::DcFast => {
                if self.rated_power_kw <= 75.0 {
                    3_200
                } else if self.rated_power_kw <= 200.0 {
                    6_000
                } else {
                    10_000
                }
            }
        }
    }
}

impl<O> crate::driver::Outlet for Charger<O> {
    fn available_for(&self, port: crate::driver::VehiclePort) -> Option<(ChargerType, f32)> {
        let head = self.head_for(port)?;
        Some((self.charger_type, self.capacity_at_head(Some(head))))
    }
}
