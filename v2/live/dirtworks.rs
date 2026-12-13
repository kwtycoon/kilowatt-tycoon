//! Optional, disposable Dirtworks opening. The regular rental is an empty
//! site in a player's company. The direct preview uses the very same map,
//! purchase transaction, operators, simulation and chargers.
pub(super) use super::preview::option;
use bevy::prelude::*;
use kilowatt_tycoon::{resources::*, states::AppState};
pub(super) mod film;

// Set dressing and facial performance use the same language for a whole
// shoot. A localized take never changes the player's game preferences.
fn french() -> bool {
    static FRENCH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FRENCH.get_or_init(|| {
        #[cfg(not(target_arch = "wasm32"))]
        let french = std::env::var("KW_FILM_LOCALE").as_deref() == Ok("fr-CA");
        #[cfg(target_arch = "wasm32")]
        let french = false;
        film::enabled() && (french || option("lang=fr-CA"))
    })
}

pub(super) fn lettering(english: &'static str, quebec: &'static str) -> &'static str {
    if french() { quebec } else { english }
}

pub(super) fn preview() -> bool {
    option("dirtworks") || option("dirtworks=1") || option("dirtworks=film")
}

/// Start close enough to read the gantry numbers and see the working
/// quarry. Home still fits the complete property for construction.
pub(super) fn opening(fit: f32) -> super::Orbit {
    super::Orbit {
        focus: vec3(0., 1.72, -7.),
        yaw: -0.461,
        pitch: 0.375,
        distance: 53.82,
        fit,
    }
}

pub(super) fn equipment() -> Vec<(BuildTool, (i32, i32))> {
    use BuildTool::*;
    // Stage the real MCS dispenser next to the last wall for the closing
    // shot. Keep the normal opening and the total purchase unchanged.
    let (west, east) = if film::enabled() {
        (ChargerDCFC150, ChargerMCS1000)
    } else {
        (ChargerMCS1000, ChargerDCFC150)
    };
    vec![
        (Transformer2500kVA, (1, 9)),
        (ChargerDCFC50, (4, 10)),
        (ChargerDCFC150, (8, 10)),
        (ChargerDCFC350, (12, 10)),
        (west, (16, 10)),
        (east, (20, 10)),
        (ChargerDCFC50, (24, 10)),
    ]
}

pub(super) fn first_shift(start: f32) -> DriverSchedule {
    use kilowatt_tycoon::components::{PatienceLevel, VehicleType};
    let drivers = VehicleType::QUARRY_FLEET
        .into_iter()
        .zip([
            "Volvo A40 Electric",
            "Volvo L120 Electric",
            "Volvo EC230 Electric",
            "Lumina ML6",
        ])
        .enumerate()
        .map(|(i, (vehicle, name))| DriverData {
            max_charge_kw: None,
            arrival_soc: None,
            inlet: (i == 0).then_some(kilowatt_tycoon::components::ConnectorStandard::Mcs),
            vehicle,
            id: format!("PitSix-{i}"),
            evcc_id: Some(format!("BE{:010}", i + 1)),
            vehicle_name: name.into(),
            arrival_time: start + 3200. * i as f32,
            // Request different advertised units. The ordinary OCPI fallback
            // still applies if the player moves, sells or blocks a charger.
            target_charger: Some(format!("chg_{:02}", [4, 3, 5, 2][i])),
            patience: PatienceLevel::High,
            charge_needed_kwh: [97., 63., 51., 48.][i],
            notes: String::new(),
        })
        .collect();
    DriverSchedule {
        drivers,
        ..default()
    }
}
