//! The Off-Season. The direct opening is fully paid for in a separate company.
use super::{Orbit, preview::option};
use bevy::prelude::*;
use kilowatt_tycoon::{
    components::{PatienceLevel, VehicleType},
    resources::*,
};

pub(in crate::live) mod takeoff;

pub(super) fn preview() -> bool {
    option("frostpeak") || option("frostpeak=1") || option("verify-frostpeak") || takeoff::enabled()
}

pub(super) fn opening(fit: f32) -> Orbit {
    Orbit {
        focus: vec3(0., 1.8, -4.),
        yaw: -0.255,
        pitch: 0.46,
        // Frame the village above the ten bays on entry. Narrow viewports
        // need the full lot width. Home still returns to the overhead plan.
        distance: (fit * 0.642).max(87.),
        fit,
    }
}

pub(super) fn equipment() -> Vec<(BuildTool, (i32, i32))> {
    use BuildTool::*;
    vec![
        (Transformer1000kVA, (1, 7)),
        (ChargerL2, (5, 7)),
        (ChargerDCFC150, (7, 7)),
        (ChargerDCFC100, (9, 7)),
        (ChargerDCFC150, (13, 7)),
        (ChargerDCFC50, (15, 7)),
        (ChargerL2, (17, 7)),
        (ChargerL2, (5, 12)),
        (ChargerDCFC50, (9, 12)),
        (ChargerDCFC50, (13, 12)),
        (ChargerL2, (17, 12)),
    ]
}

pub(super) fn first_lift(start: f32) -> DriverSchedule {
    use VehicleType::*;
    let drivers = [
        (Suv, "Kia EV9", 3, 44., 0.),
        (Snowmobile, "Taiga Nomad", 8, 14., 0.),
        (Snowmobile, "Taiga Nomad Pro", 9, 12., 2250.),
        (Crossover, "Hyundai Ioniq 5", 4, 42., 3100.),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (vehicle, name, pad, kwh, delay))| DriverData {
        max_charge_kw: None,
        arrival_soc: None,
        vehicle,
        vehicle_name: name.into(),
        inlet: Some(kilowatt_tycoon::components::ConnectorStandard::Ccs1),
        id: format!("Frostpeak-{i}"),
        evcc_id: Some(format!("FA{:010}", i + 1)),
        patience: PatienceLevel::High,
        arrival_time: start + delay,
        target_charger: Some(format!("chg_{pad:02}")),
        charge_needed_kwh: kwh,
        notes: String::new(),
    })
    .collect();
    DriverSchedule {
        drivers,
        ..default()
    }
}
