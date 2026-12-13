//! Driver component and related types

mod battery;
mod catalog;
mod model;
mod plan;
pub use battery::{BatteryReading, VehicleBattery};
pub use catalog::{ChargeTarget, InletSpec, VehicleSpec, catalog};
pub use model::{Architecture, Model, Need, NeedRange, TARGET_SOC};
pub use plan::ChargePlan;
pub(crate) use plan::Verdict;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::connector::ChargerType;

/// Driver patience level (affects wait tolerance)
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PatienceLevel {
    VeryLow,
    Low,
    #[default]
    Medium,
    High,
}

impl PatienceLevel {
    /// Initial patience value (0-100)
    pub fn initial_patience(&self) -> f32 {
        match self {
            PatienceLevel::VeryLow => 25.0,
            PatienceLevel::Low => 50.0,
            PatienceLevel::Medium => 75.0,
            PatienceLevel::High => 100.0,
        }
    }

    /// Patience depletion rate per game minute while waiting
    pub fn depletion_rate(&self) -> f32 {
        match self {
            PatienceLevel::VeryLow => 20.0,
            PatienceLevel::Low => 15.0,
            PatienceLevel::Medium => 10.0,
            PatienceLevel::High => 5.0,
        }
    }
}

/// Vehicle type for visual variety
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VehicleType {
    Compact,
    #[default]
    Sedan,
    Suv,
    Crossover,
    Pickup,
    Bus,
    Semi,
    Tractor,
    Firetruck,
    Scooter,
    Motorcycle,
    Speedboat,
    CamperVan,
    HaulTruck,
    WheelLoader,
    Excavator,
    Bulldozer,
    Snowmobile,
}

impl VehicleType {
    pub const QUARRY_FLEET: [Self; 4] = [
        Self::HaulTruck,
        Self::WheelLoader,
        Self::Excavator,
        Self::Bulldozer,
    ];

    pub fn is_quarry(self) -> bool {
        Self::QUARRY_FLEET.contains(&self)
    }

    /// Side-mounted charger on the left, straight exit ahead.
    pub fn pulls_through(self) -> bool {
        matches!(self, Self::CamperVan | Self::Snowmobile) || self.is_quarry()
    }

    pub fn sprite_name(&self) -> &'static str {
        match self {
            VehicleType::Compact => "vehicle_compact",
            VehicleType::Sedan => "vehicle_sedan",
            VehicleType::Suv => "vehicle_suv",
            VehicleType::Crossover => "vehicle_crossover",
            VehicleType::Pickup => "vehicle_pickup",
            VehicleType::Bus => "vehicle_bus",
            VehicleType::Semi => "vehicle_semi",
            VehicleType::Tractor => "vehicle_tractor",
            VehicleType::Firetruck => "vehicle_firetruck",
            VehicleType::Scooter => "vehicle_scooter",
            VehicleType::Motorcycle => "vehicle_motorcycle",
            VehicleType::Speedboat => "vehicle_speedboat",
            VehicleType::CamperVan => "vehicle_camper_van",
            Self::HaulTruck => "vehicle_haul_truck",
            Self::WheelLoader => "vehicle_wheel_loader",
            Self::Excavator => "vehicle_excavator",
            Self::Bulldozer => "vehicle_bulldozer",
            Self::Snowmobile => "vehicle_snowmobile",
        }
    }

    /// Vehicle length in tiles for traffic occupancy.
    ///
    /// This is intentionally 1-tile wide for now; long vehicles occupy multiple tiles
    /// along their travel direction.
    pub fn footprint_length_tiles(&self) -> u8 {
        match self {
            VehicleType::Bus | VehicleType::Speedboat | VehicleType::CamperVan => 2,
            Self::HaulTruck | Self::Excavator | Self::WheelLoader | Self::Bulldozer => 3,
            VehicleType::Semi | VehicleType::Firetruck => 3,
            // Everything else behaves like a single-tile vehicle.
            _ => 1,
        }
    }

    /// Required leading-cell spacing on a moving lane. A scooter is two
    /// metres long, so a four-metre cell already includes a buffer. Its
    /// entire cell still remains reserved when parked.
    pub fn following_gap_tiles(&self) -> f32 {
        match self {
            VehicleType::Scooter | VehicleType::Motorcycle => 1.,
            // The exit turns 90° at Dirtworks. The hauler's rear overhang
            // still crosses the approach as its front advances down the
            // next lane. Four leading-cell lengths leave room for the swing.
            machine if machine.is_quarry() => 4.,
            _ => f32::from(self.footprint_length_tiles()) + 0.5,
        }
    }

    /// Returns which charger types this vehicle can use.
    ///
    /// - Scooters/Motorcycles: L2 only (small batteries, typically no CCS port)
    /// - Bus/Semi/Tractor: DCFC only (L2 would take 30-70+ hours)
    /// - All others: Both DCFC and L2, with DCFC preferred (listed first)
    pub fn compatible_charger_types(&self) -> &'static [ChargerType] {
        match self {
            VehicleType::Scooter | VehicleType::Motorcycle => &[ChargerType::AcLevel2],
            Self::HaulTruck
            | Self::WheelLoader
            | Self::Excavator
            | Self::Bulldozer
            | VehicleType::Bus
            | VehicleType::Semi
            | VehicleType::Tractor
            | VehicleType::Firetruck => &[ChargerType::DcFast],
            _ => &[ChargerType::DcFast, ChargerType::AcLevel2],
        }
    }

    /// Factory inlet options for this vehicle class. Each actual visit
    /// uses a single trim, selected before choosing a pad.
    pub fn inlets(self) -> &'static [crate::connector::ConnectorStandard] {
        use crate::connector::ConnectorStandard::*;
        match self {
            Self::Motorcycle | Self::Scooter => &[J1772],
            Self::Semi => &[Ccs1, Mcs],
            machine if machine.is_quarry() => &[Mcs, Ccs1],
            Self::Compact | Self::Sedan | Self::Suv | Self::Crossover | Self::Pickup => {
                &[Ccs1, Nacs]
            }
            _ => &[Ccs1],
        }
    }

    pub fn inlet_for(
        self,
        plug: crate::connector::ConnectorStandard,
    ) -> Option<crate::connector::ConnectorStandard> {
        self.inlets()
            .iter()
            .copied()
            .find(|&inlet| plug.fits(inlet))
    }

    /// Returns the preferred charger type (first in compatibility list).
    pub fn preferred_charger_type(&self) -> ChargerType {
        self.compatible_charger_types()[0]
    }

    /// Check if this vehicle is compatible with the given charger type.
    pub fn is_compatible_with(&self, charger_type: ChargerType) -> bool {
        self.compatible_charger_types().contains(&charger_type)
    }
}

/// Driver behavioral state
#[derive(
    serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Reflect,
)]
pub enum DriverState {
    #[default]
    Arriving,
    WaitingForCharger,
    Queued, // Waiting in queue for a charger to become available
    Charging,
    Frustrated, // Arrived at broken charger
    Complete,
    Leaving,
    LeftAngry,
}

pub use crate::handling::{ConnectorOperation, PlugPhase};

/// A driver whose charge a fault ended tries one other charger.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FaultRetry {
    #[default]
    None,
    /// Billed for the first charger and looking for another free one.
    Seeking,
    /// Already moved once. Another fault sends them home.
    Moved,
}

/// Driver mood for sprite selection
#[derive(
    serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default,
)]
pub enum DriverMood {
    #[default]
    Neutral,
    Impatient,
    Angry,
    Happy,
}

impl DriverMood {
    pub fn sprite_suffix(&self) -> &'static str {
        match self {
            DriverMood::Neutral => "neutral",
            DriverMood::Impatient => "impatient",
            DriverMood::Angry => "angry",
            DriverMood::Happy => "happy",
        }
    }
}

/// Cumulative arrivals by inlet. Count an incompatible arrival once, even
/// when it never spawns a driver entity. Queued customers are compatible.
#[derive(Default, Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ConnectorDemand {
    pub arrivals: [u32; 4],
    pub missed: [u32; 4],
}

impl ConnectorDemand {
    pub const ORDER: [crate::connector::ConnectorStandard; 4] = {
        use crate::connector::ConnectorStandard::*;
        [J1772, Ccs1, Nacs, Mcs]
    };

    pub fn empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn record(&mut self, port: VehiclePort, matched: bool) {
        let i = Self::ORDER.iter().position(|&s| s == port.inlet).unwrap();
        self.arrivals[i] = self.arrivals[i].saturating_add(1);
        if !matched {
            self.missed[i] = self.missed[i].saturating_add(1);
        }
    }
}

/// One physical car has one inlet across waiting, reroutes and departure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehiclePort {
    pub kind: VehicleType,
    pub inlet: crate::connector::ConnectorStandard,
    pub model: &'static Model,
}

impl From<VehicleType> for VehiclePort {
    fn from(kind: VehicleType) -> Self {
        Self::new(kind, None)
    }
}

impl VehiclePort {
    pub fn new(kind: VehicleType, requested: Option<crate::connector::ConnectorStandard>) -> Self {
        Self::of(Model::typical(kind), requested)
    }

    /// An owner can fit another inlet of the class. Without a request, keep
    /// the one that visits had before connector variants.
    pub fn of(
        model: &'static Model,
        requested: Option<crate::connector::ConnectorStandard>,
    ) -> Self {
        use crate::connector::ConnectorStandard::*;
        let kind = model.kind;
        let legacy = if kind.inlets().contains(&Ccs1) {
            Ccs1
        } else {
            J1772
        };
        let inlet = requested
            .filter(|s| kind.inlets().contains(s))
            .unwrap_or(legacy);
        Self { kind, inlet, model }
    }

    /// Choose the car before looking at installed cables. A lot with no NACS
    /// outlets must still see the NACS demand it turned away.
    pub fn variant(kind: VehicleType, serial: u32) -> Self {
        use crate::connector::ConnectorStandard::*;
        let model = Model::nth(kind, serial);
        // Real machines ship with CCS. The quarry also runs an MCS fleet, at
        // the same power. Its first shift introduces both, then they mix.
        let inlet = if kind.is_quarry()
            && (serial == 1 || (serial > 4 && serial.wrapping_mul(7) % 10 < 5))
        {
            Mcs
        } else {
            model.inlet
        };
        Self::of(model, Some(inlet))
    }

    pub fn max_kw(self, mode: ChargerType) -> f32 {
        self.model.max_kw(mode, self.inlet)
    }

    /// The kind of charger a lead of this standard would charge the car on,
    /// fast charging first. Drivers carry the adapters the leads allow.
    /// `None` when it cannot plug in.
    pub fn charges_from(self, lead: crate::connector::ConnectorStandard) -> Option<ChargerType> {
        let leads = crate::connector::LeadSet::single(lead);
        self.kind
            .compatible_charger_types()
            .iter()
            .copied()
            .find(|&mode| leads.matching(self, mode).is_some())
    }
}

/// Track the rate at delivery. Seeded visits may already have energy at
/// their first reading, which receives that reading's rate.
#[derive(serde::Serialize, serde::Deserialize, Default, Clone, Debug)]
pub struct RetailMeter {
    kwh: f32,
    cost: f64,
}
impl RetailMeter {
    /// Start a new tally after a receipt settled everything up to `kwh`.
    pub(crate) fn restart_at(&mut self, kwh: f32) {
        *self = Self { kwh, cost: 0. };
    }
    pub(crate) fn record(&mut self, kwh: f32, price: f32) {
        self.cost += f64::from(kwh - self.kwh) * f64::from(price);
        self.kwh = kwh;
    }
    pub fn total(&self, kwh: f32, price: f32) -> f32 {
        (self.cost + f64::from(kwh - self.kwh) * f64::from(price)) as f32
    }
}

/// Main driver component
#[derive(serde::Serialize, serde::Deserialize, Component, Debug, Clone)]
pub struct Driver {
    /// None preserves authored visits from before connector variants.
    pub inlet: Option<crate::connector::ConnectorStandard>,
    pub id: String,
    /// Vehicle EVCC identifier (12-char hex MAC), used as OCPP idTag via `VID:<evcc_id>`.
    pub evcc_id: String,
    pub vehicle_name: String,
    pub vehicle_type: VehicleType,
    pub patience_level: PatienceLevel,
    pub patience: f32,
    /// Present only when this visit started before the simulation.
    pub opening_reading: Option<BatteryReading>,
    /// Battery level on arrival, from 0 to 1. None for a visit that only
    /// states its energy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival_soc: Option<f32>,
    pub charge_needed_kwh: f32,
    /// The EV's requested ceiling, independent of operator and grid limits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_charge_kw: Option<f32>,
    /// The time this driver will spend charging.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<ChargePlan>,
    /// Fraction smaller than one f32 step during real-time service.
    pub charge_carry_kwh: f64,
    pub retail: RetailMeter,
    pub charge_received_kwh: f32,
    pub state: DriverState,
    pub target_charger_id: Option<String>,
    #[serde(skip)] // Bound by cabinet ID in a station checkpoint.
    pub assigned_charger: Option<Entity>,
    pub assigned_bay: Option<(i32, i32)>,
    /// Grid tile where the driver is waiting for a bay to open (no bay assigned yet).
    pub waiting_tile: Option<(i32, i32)>,
    pub mood: DriverMood,
    /// Whether this driver arrived via an eMSP roaming app (OCPI START_SESSION).
    pub is_roaming: bool,
    /// Accumulated game-seconds spent below
    /// [`MIN_USEFUL_KW`](crate::session::MIN_USEFUL_KW) while in `Charging` state.
    /// Resets to 0 whenever power delivery resumes. When this exceeds
    /// [`ZERO_POWER_TOLERANCE_GAME_SECONDS`](crate::session::ZERO_POWER_TOLERANCE_GAME_SECONDS)
    /// the driver will try an alternative charger or leave the site.
    pub zero_power_seconds: f32,
    /// Set to true when the driver just switched to an alternative charger.
    /// The emotion system reads this to show a `SwitchedCharger` speech bubble,
    /// then the flag is cleared after one evaluation cycle.
    pub just_switched_charger: bool,
    /// Energy already settled on an earlier receipt during this visit.
    #[serde(default)]
    pub billed_kwh: f32,
    #[serde(default)]
    pub fault_retry: FaultRetry,
    pub handshake: crate::faults::Handshake,
}

impl Default for Driver {
    fn default() -> Self {
        Self {
            id: String::new(),
            evcc_id: String::new(),
            vehicle_name: String::new(),
            vehicle_type: VehicleType::Sedan,
            patience_level: PatienceLevel::Medium,
            patience: 75.0,
            opening_reading: None,
            arrival_soc: None,
            charge_needed_kwh: 30.0,
            max_charge_kw: None,
            plan: None,
            charge_received_kwh: 0.0,
            charge_carry_kwh: 0.0,
            retail: Default::default(),
            state: DriverState::Arriving,
            target_charger_id: None,
            assigned_charger: None,
            assigned_bay: None,
            waiting_tile: None,
            mood: DriverMood::Neutral,
            is_roaming: false,
            zero_power_seconds: 0.0,
            just_switched_charger: false,
            billed_kwh: 0.,
            fault_retry: FaultRetry::None,
            handshake: default(),
            inlet: None,
        }
    }
}

/// Power available at a compatible lead, after cabinet and contact losses.
pub trait Outlet {
    fn available_for(&self, port: VehiclePort) -> Option<(ChargerType, f32)>;
}

impl Driver {
    pub fn model(&self) -> &'static Model {
        Model::named(self.vehicle_type, &self.vehicle_name)
    }

    pub fn port(&self) -> VehiclePort {
        VehiclePort::of(self.model(), self.inlet)
    }

    pub fn requested_kw(&self, unit: &impl Outlet) -> f32 {
        let port = self.port();
        let available = unit
            .available_for(port)
            .map_or(0., |(mode, kw)| port.max_kw(mode).min(kw));
        let available = self.max_charge_kw.map_or(available, |kw| kw.min(available));
        self.opening_reading
            .and_then(|r| r.limit_kw)
            .map_or(available, |kw| kw.min(available))
    }

    /// A small allocation can be below one representable step of a partly
    /// filled battery. Track the remainder until it registers on the meter.
    pub(crate) fn receive_energy(&mut self, kwh: f32) {
        crate::metering::accumulate_tick(
            &mut self.charge_received_kwh,
            &mut self.charge_carry_kwh,
            kwh,
        );
        // Avoid a second frame of revenue due to rounding on the last tick.
        if self.charge_received_kwh >= self.charge_needed_kwh - 0.00001 {
            self.charge_received_kwh = self.charge_needed_kwh;
            self.charge_carry_kwh = 0.;
        }
    }

    pub fn reserves_bay(&self, handling: bool) -> bool {
        // A boat needs the entire single-width approach to back into the
        // fairway. Movement releases the assignment once its stern clears.
        handling
            || (self.vehicle_type == VehicleType::Speedboat && self.assigned_bay.is_some())
            || !matches!(
                self.state,
                DriverState::Leaving | DriverState::LeftAngry | DriverState::Complete
            )
    }

    pub fn update_mood(&mut self) {
        let patience_pct = (self.patience / self.patience_level.initial_patience()) * 100.0;
        self.mood = match patience_pct {
            p if p >= 75.0 => DriverMood::Neutral,
            p if p >= 50.0 => DriverMood::Impatient,
            p if p >= 25.0 => DriverMood::Angry,
            _ => DriverMood::Angry,
        };
    }

    /// Energy received since the last receipt.
    pub fn unbilled_kwh(&self) -> f32 {
        self.charge_received_kwh - self.billed_kwh
    }

    pub fn is_charging_complete(&self) -> bool {
        self.charge_received_kwh >= self.charge_needed_kwh
    }

    pub fn charge_progress(&self) -> f32 {
        (self.charge_received_kwh / self.charge_needed_kwh).clamp(0.0, 1.0)
    }
}

/// Component linking a driver entity to their charging session
#[derive(Component, Debug, Clone)]
pub struct ChargingSession {
    pub driver_entity: Entity,
    pub charger_entity: Entity,
    pub energy_delivered_kwh: f32,
    pub revenue_earned: f32,
    pub start_time: f32,
}

/// Marker for drivers in queue
#[derive(Component, Debug, Clone, Copy)]
pub struct InQueue {
    pub position: usize,
    pub target_charger: Option<Entity>,
}

// ============ Vehicle Movement ============

/// Movement phase for vehicle animation
#[derive(
    serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash, Default,
)]
pub enum MovementPhase {
    #[default]
    Arriving, // Driving from entry toward parking spot
    Parked,         // Stationary at charger
    DepartingHappy, // Reversing out and driving away (normal)
    DepartingAngry, // Quick departure (frustrated)
    Exited,         // Off-screen, ready for cleanup
}

/// Vehicle movement component for smooth animations.
///
/// # Dual Usage
///
/// This component is used in two different ways:
///
/// ## Customer Vehicles (Drivers)
/// Pathfinding is handled by bevy_northstar (`AgentPos`, `Pathfind`, `NextPos`).
/// Each arrival at a cell records a completed step. Steering and speed
/// control use that history when a new route starts in reverse.
///
/// ## Ambient Traffic
/// Uses manual waypoint interpolation. All fields are actively used:
/// `waypoints`, `current_waypoint`, and `progress` track movement along the path.
#[derive(serde::Serialize, serde::Deserialize, Component, Debug, Clone)]
pub struct VehicleMovement {
    /// Current movement phase
    pub phase: MovementPhase,
    /// Waypoints to follow (world positions) - used by ambient traffic only
    pub waypoints: Vec<Vec2>,
    /// Current waypoint index - used by ambient traffic only
    pub current_waypoint: usize,
    /// Waypoint progress. Northstar records 1 after the first complete step.
    pub progress: f32,
    /// Movement speed (pixels per second)
    pub speed: f32,
    /// Current speed before clock scaling. Used to accelerate out of bends.
    pub rolling_speed: f32,
    /// Stay at manoeuvring speed through the first forward cell after backing up.
    pub backing_out: bool,
    /// Target rotation (radians)
    pub target_rotation: f32,
}

impl Default for VehicleMovement {
    fn default() -> Self {
        Self {
            phase: MovementPhase::Arriving,
            waypoints: Vec::new(),
            current_waypoint: 0,
            progress: 0.0,
            speed: 150.0, // Default driving speed
            rolling_speed: 0.0,
            backing_out: false,
            target_rotation: 0.0,
        }
    }
}

impl VehicleMovement {
    /// Check if movement is complete (for ambient traffic)
    pub fn is_complete(&self) -> bool {
        self.current_waypoint >= self.waypoints.len().saturating_sub(1) && self.progress >= 1.0
    }

    /// Get current position interpolated between waypoints (for ambient traffic)
    pub fn current_position(&self) -> Option<Vec2> {
        if self.waypoints.is_empty() {
            return None;
        }

        let from_idx = self.current_waypoint.min(self.waypoints.len() - 1);
        let to_idx = (self.current_waypoint + 1).min(self.waypoints.len() - 1);

        let from = self.waypoints[from_idx];
        let to = self.waypoints[to_idx];

        Some(from.lerp(to, self.progress))
    }

    /// Calculate rotation to face movement direction (for ambient traffic)
    pub fn calculate_rotation(&self) -> f32 {
        if self.waypoints.len() < 2 {
            return 0.0;
        }

        let from_idx = self.current_waypoint.min(self.waypoints.len() - 1);
        let to_idx = (self.current_waypoint + 1).min(self.waypoints.len() - 1);

        if from_idx == to_idx {
            return self.target_rotation;
        }

        let from = self.waypoints[from_idx];
        let to = self.waypoints[to_idx];
        let direction = to - from;

        if direction.length_squared() < 0.01 {
            return self.target_rotation;
        }

        // Calculate angle (0 = facing up, which is default for top-down cars)
        direction.x.atan2(direction.y)
    }
}
