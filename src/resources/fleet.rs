//! Fleet contract system -- commercial vehicle operators that send guaranteed
//! daily volume in exchange for a retainer and discounted per-kWh rate.
//!
//! See `spec/FLEET.md` for the full design.

use bevy::prelude::*;
use serde::Deserialize;
use std::collections::HashSet;

use crate::components::driver::VehicleType;
use crate::resources::multi_site::SiteArchetype;

/// A time window during which fleet vehicles arrive.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct FleetTimeWindow {
    pub start_hour: u32,
    pub end_hour: u32,
    pub vehicle_count: u32,
}

impl FleetTimeWindow {
    /// Divide [start,end) into equal slots, with a vehicle due at the start
    /// of each. The previous floor(count * progress) only reached count
    /// *after* the window had closed. Count today's slots, even if a window
    /// wraps past midnight and the daily counters were reset in the middle.
    pub fn vehicles_due(&self, seconds: f32) -> u32 {
        let start = self.start_hour as f32 * 3600.;
        let end = self.end_hour as f32 * 3600.;
        let day = crate::resources::game_clock::DAY_LENGTH_SECONDS;
        let inside = if start <= end {
            (start..end).contains(&seconds)
        } else {
            (start..day).contains(&seconds) || (0.0..end).contains(&seconds)
        };
        if !inside || self.vehicle_count == 0 {
            return 0;
        }
        let duration = if end > start {
            end - start
        } else {
            day - start + end
        };
        let spacing = duration / self.vehicle_count as f32;
        (0..self.vehicle_count)
            .filter(|&n| (start + n as f32 * spacing).rem_euclid(day) <= seconds)
            .count() as u32
    }
}

/// Serialisable color for JSON data files.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct SrgbColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl SrgbColor {
    pub fn to_bevy_color(&self) -> Color {
        Color::srgb(self.r, self.g, self.b)
    }
}

/// A fleet contract definition loaded from JSON.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct FleetContractDef {
    pub id: String,
    pub company_name: String,
    pub company_color: SrgbColor,
    pub vehicle_types: Vec<VehicleType>,
    pub vehicles_per_day: u32,
    pub time_windows: Vec<FleetTimeWindow>,
    pub contracted_price_per_kwh: f32,
    pub daily_payment: f32,
    pub penalty_per_miss: f32,
    pub reputation_penalty_per_miss: i32,
    pub max_breaches_before_termination: u32,
    pub termination_fine: f32,
    pub site_archetype: SiteArchetype,
}

/// Runtime state for an accepted fleet contract.
#[derive(Debug, Clone, serde::Serialize, Deserialize)]
pub struct ActiveFleetContract {
    pub def: FleetContractDef,

    pub vehicles_spawned_today: u32,
    pub vehicles_charged_today: u32,
    pub vehicles_missed_today: u32,

    /// Per-window spawn tracking for the current day.
    pub window_spawned: Vec<u32>,

    /// Cumulative breaches across ALL days.
    pub breaches_total: u32,
    pub terminated: bool,
    pub day_accepted: u32,
}

impl ActiveFleetContract {
    pub fn new(def: FleetContractDef, day: u32) -> Self {
        let window_count = def.time_windows.len();
        Self {
            def,
            vehicles_spawned_today: 0,
            vehicles_charged_today: 0,
            vehicles_missed_today: 0,
            window_spawned: vec![0; window_count],
            breaches_total: 0,
            terminated: false,
            day_accepted: day,
        }
    }

    pub fn reset_daily(&mut self) {
        self.vehicles_spawned_today = 0;
        self.vehicles_charged_today = 0;
        self.vehicles_missed_today = 0;
        self.window_spawned.fill(0);
    }

    /// Returns `true` if this breach caused contract termination.
    pub fn record_breach(&mut self) -> bool {
        self.vehicles_missed_today += 1;
        self.breaches_total += 1;
        if self.breaches_total >= self.def.max_breaches_before_termination {
            self.terminated = true;
        }
        self.terminated
    }

    pub fn record_charged(&mut self) {
        self.vehicles_charged_today += 1;
    }

    pub fn breaches_remaining(&self) -> u32 {
        self.def
            .max_breaches_before_termination
            .saturating_sub(self.breaches_total)
    }

    pub fn retainer_earned(&self) -> f32 {
        if self.terminated {
            0.0
        } else {
            self.def.daily_payment
        }
    }

    pub fn penalties_today(&self) -> f32 {
        let fine = if self.terminated && self.vehicles_missed_today > 0 {
            self.def.termination_fine
        } else {
            0.0
        };
        self.vehicles_missed_today as f32 * self.def.penalty_per_miss + fine
    }

    pub fn company_color(&self) -> Color {
        self.def.company_color.to_bevy_color()
    }
}

/// Central resource managing all fleet contracts for the session.
///
/// Persists across `DayEnd` -> `Playing` transitions.
#[derive(Resource, Debug, Clone, Default, serde::Serialize, Deserialize)]
pub struct FleetContractManager {
    pub available: Vec<FleetContractDef>,
    pub active: Vec<ActiveFleetContract>,
    /// Declining one operator should not silence a different site's offer.
    pub declined_today: HashSet<String>,
}

impl FleetContractManager {
    pub fn load_for_archetype(&mut self, defs: Vec<FleetContractDef>, archetype: SiteArchetype) {
        for def in defs.into_iter().filter(|d| d.site_archetype == archetype) {
            let already = self.active.iter().any(|a| a.def.id == def.id)
                || self.available.iter().any(|a| a.id == def.id);
            if !already {
                self.available.push(def);
            }
        }
    }

    pub fn offer_for(&self, archetype: SiteArchetype) -> Option<&FleetContractDef> {
        self.available
            .iter()
            .find(|def| def.site_archetype == archetype && !self.declined_today.contains(&def.id))
    }

    pub fn accept_contract(&mut self, contract_id: &str, day: u32) -> bool {
        if let Some(idx) = self.available.iter().position(|d| d.id == contract_id) {
            let def = self.available.remove(idx);
            self.active.push(ActiveFleetContract::new(def, day));
            true
        } else {
            false
        }
    }

    pub fn reset_daily(&mut self) {
        self.declined_today.clear();
        for contract in &mut self.active {
            contract.reset_daily();
        }
    }

    pub fn has_offers(&self) -> bool {
        self.available
            .iter()
            .any(|def| !self.declined_today.contains(&def.id))
    }

    pub fn has_active_contracts(&self) -> bool {
        self.active.iter().any(|c| !c.terminated)
    }

    pub fn total_retainer_today(&self) -> f32 {
        self.active.iter().map(|c| c.retainer_earned()).sum()
    }

    pub fn total_penalties_today(&self) -> f32 {
        self.active.iter().map(|c| c.penalties_today()).sum()
    }
}

/// Marker component for fleet vehicles.
#[derive(Component, Debug, Clone)]
pub struct FleetVehicle {
    pub contract_id: String,
    pub company_color: Color,
    /// The price agreed on dispatch, including for partial sessions at midnight.
    pub contracted_price_per_kwh: f32,
    /// A night-shift vehicle can stage at the depot before its booked
    /// window, but may never claim energy or a session before it opens.
    pub service_from: f32,
    pub outcome_recorded: bool,
}

/// Marker for the fleet glow overlay children attached to a vehicle.
#[derive(Component, Debug, Default)]
pub struct FleetOverlay;

/// Animation metadata for a single fleet/debug halo sprite layer.
#[derive(Component, Debug, Clone, Copy)]
pub struct FleetHaloLayer {
    pub base_scale: Vec3,
    pub base_alpha: f32,
    pub pulse_scale: f32,
    pub pulse_alpha: f32,
    pub rotation_speed: f32,
    pub phase_offset: f32,
}

/// Cached runtime-generated halo texture used by fleet and F5 overlays.
#[derive(Resource, Default)]
pub struct FleetHaloTexture {
    pub image: Option<Handle<Image>>,
}

/// Toggles the F5 debug overlays for non-fleet vehicles.
#[derive(Resource, Debug, Default)]
pub struct FleetDebugMode {
    pub active: bool,
}

/// Marker for the F5 debug glow overlay children attached to non-fleet vehicles.
#[derive(Component, Debug, Default)]
pub struct FleetDebugOverlay;

/// Event fired when a fleet contract is terminated.
#[derive(Event, Message, Debug, Clone)]
pub struct FleetContractTerminatedEvent {
    pub contract_id: String,
    pub company_name: String,
    pub breaches_total: u32,
    pub termination_fine: f32,
}

/// Marker for the fleet contract offer banner UI.
#[derive(Component, Debug)]
pub struct FleetOfferBanner {
    pub contract_id: String,
}

/// Marker for the accept button on the fleet offer banner.
#[derive(Component, Debug)]
pub struct FleetOfferAcceptButton {
    pub contract_id: String,
}

/// Marker for the decline button on the fleet offer banner.
#[derive(Component, Debug)]
pub struct FleetOfferDeclineButton;

/// Load built-in fleet contract definitions from embedded JSON.
pub fn builtin_fleet_contracts() -> Vec<FleetContractDef> {
    let metro: FleetContractDef = serde_json::from_str(include_str!(
        "../../assets/data/fleets/metro_transit.fleet.json"
    ))
    .expect("metro_transit.fleet.json should be valid");
    let grab: FleetContractDef = serde_json::from_str(include_str!(
        "../../assets/data/fleets/grabfood_saigon.fleet.json"
    ))
    .expect("grabfood_saigon.fleet.json should be valid");
    vec![metro, grab]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_def() -> FleetContractDef {
        FleetContractDef {
            id: "test_fleet".into(),
            company_name: "Test Fleet Co".into(),
            company_color: SrgbColor {
                r: 0.2,
                g: 0.4,
                b: 0.8,
            },
            vehicle_types: vec![VehicleType::Bus],
            vehicles_per_day: 4,
            time_windows: vec![FleetTimeWindow {
                start_hour: 5,
                end_hour: 7,
                vehicle_count: 4,
            }],
            contracted_price_per_kwh: 0.25,
            daily_payment: 8000.0,
            penalty_per_miss: 500.0,
            reputation_penalty_per_miss: 5,
            max_breaches_before_termination: 10,
            termination_fine: 1000.0,
            site_archetype: SiteArchetype::FleetDepot,
        }
    }

    #[test]
    fn test_accept_contract() {
        let mut mgr = FleetContractManager::default();
        mgr.available.push(sample_def());
        assert!(mgr.has_offers());
        assert!(!mgr.has_active_contracts());
        assert!(mgr.accept_contract("test_fleet", 1));
        assert!(!mgr.has_offers());
        assert!(mgr.has_active_contracts());
    }

    #[test]
    fn test_breach_tracking_across_days() {
        let mut contract = ActiveFleetContract::new(sample_def(), 1);
        assert_eq!(contract.breaches_remaining(), 10);

        for _ in 0..9 {
            assert!(!contract.record_breach());
        }
        assert_eq!(contract.breaches_remaining(), 1);

        contract.reset_daily();
        assert_eq!(contract.breaches_total, 9);
        assert_eq!(contract.vehicles_missed_today, 0);

        assert!(contract.record_breach());
        assert!(contract.terminated);
        assert_eq!(contract.penalties_today(), 1500.);
        contract.reset_daily();
        assert_eq!(contract.penalties_today(), 0.);
    }

    #[test]
    fn test_retainer_zero_when_terminated() {
        let mut contract = ActiveFleetContract::new(sample_def(), 1);
        assert_eq!(contract.retainer_earned(), 8000.0);
        contract.terminated = true;
        assert_eq!(contract.retainer_earned(), 0.0);
    }

    #[test]
    fn builtin_fleet_windows_dispatch_every_slot_before_closing() {
        for contract in builtin_fleet_contracts() {
            let mut total = 0;
            for window in contract.time_windows {
                let open = window.start_hour as f32 * 3600.;
                let close = window.end_hour as f32 * 3600.;
                assert_eq!(window.vehicles_due(open - 1.), 0);
                assert_eq!(window.vehicles_due(open), 1);
                assert_eq!(window.vehicles_due(close), 0);
                let mut dispatched = 0;
                for minute in 0..1440 {
                    if window.vehicles_due((minute * 60) as f32) > dispatched {
                        dispatched += 1;
                    }
                }
                assert_eq!(dispatched, window.vehicle_count);
                total += dispatched;
            }
            assert_eq!(total, contract.vehicles_per_day);
        }
    }

    #[test]
    fn overnight_fleet_schedule_respects_midnight_reset() {
        let window = FleetTimeWindow {
            start_hour: 22,
            end_hour: 2,
            vehicle_count: 4,
        };
        for (hour, due) in [(0, 1), (1, 2), (2, 0), (21, 0), (22, 3), (23, 4)] {
            assert_eq!(window.vehicles_due((hour * 3600) as f32), due);
        }
    }

    #[test]
    fn fleet_sessions_honor_each_contracted_rate() {
        use kwt_engine::session::ClosingReading;
        let driver = crate::components::Driver {
            charge_received_kwh: 10.,
            ..Default::default()
        };
        let revenue = |contract: Option<(&str, f32)>| {
            driver
                .receipt(
                    ClosingReading {
                        previous_serial: 0,
                        opened_at: 0.,
                        opening_kwh: 0.,
                        head: 0,
                        interrupted: false,
                    },
                    0.50,
                    contract,
                )
                .revenue
        };
        assert_eq!(revenue(None), 5.);
        for (def, expected) in builtin_fleet_contracts().into_iter().zip([2.50, 1.]) {
            let marker = FleetVehicle {
                contract_id: def.id,
                company_color: def.company_color.to_bevy_color(),
                contracted_price_per_kwh: def.contracted_price_per_kwh,
                service_from: 0.,
                outcome_recorded: false,
            };
            assert_eq!(
                revenue(Some((&marker.contract_id, marker.contracted_price_per_kwh))),
                expected
            );
        }
    }

    #[test]
    fn test_builtin_contracts_parse() {
        let defs = builtin_fleet_contracts();
        assert_eq!(defs.len(), 2);
        assert_eq!(defs[0].id, "metro_transit");
        assert_eq!(defs[1].id, "grabfood_saigon");
    }
}
