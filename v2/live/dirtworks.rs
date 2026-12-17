//! Optional, disposable Dirtworks opening. The regular rental is an empty
//! site in a player's company. The direct preview uses the very same map,
//! purchase transaction, operators, simulation and chargers.
use bevy::prelude::*;
use bevy_ecs_tiled::prelude::TiledMapAsset;
use kilowatt_tycoon::{
    resources::*,
    states::{self, AppState},
    systems::build_input::buy_opening,
};

pub(super) mod film;

pub(super) fn option(name: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::args().any(|a| a.strip_prefix("--") == Some(name))
    }
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.location().search().ok())
            .is_some_and(|q| {
                q.trim_start_matches('?')
                    .split('&')
                    .any(|pair| pair == name)
            })
    }
}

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

pub(super) fn install(app: &mut App) {
    if !preview() && !option("verify-dirtworks") && !film::enabled() {
        return;
    }
    if film::enabled() {
        film::install(app);
    }
    kilowatt_tycoon::save::temporary_company(app);
    app.world_mut()
        .remove_resource::<kilowatt_tycoon::api::SupabaseConfig>();
    app.add_systems(
        OnEnter(AppState::Loading),
        operator.after(states::start_asset_loading),
    )
    .add_systems(OnExit(AppState::Loading), equip);
}

fn operator(
    mut profile: ResMut<PlayerProfile>,
    mut tutorial: ResMut<TutorialState>,
    mut tips: ResMut<kilowatt_tycoon::systems::gameplay_tips::GameplayTipsState>,
) {
    // The temporary company starts eight hours into its first day. The
    // empty overnight ledger doesn't mean the depot needs an ad campaign.
    tips.shown
        .insert(kilowatt_tycoon::systems::gameplay_tips::TipKind::DemandBoost);
    profile.name = "Dirtworks preview".to_owned();
    profile.character = Some(CharacterKind::Ant);
    tutorial.skip();
}

#[allow(clippy::too_many_arguments)]
fn equip(
    mut sites: ResMut<MultiSiteManager>,
    cache: Res<SiteTemplateCache>,
    maps: Res<Assets<TiledMapAsset>>,
    data: Res<GameDataAssets>,
    mut game: ResMut<GameState>,
    mut build: ResMut<BuildState>,
    mut clock: ResMut<GameClock>,
    mut weather: ResMut<EnvironmentState>,
) {
    if !sites.owned_sites.is_empty() {
        return;
    }
    let Some(lot) = sites
        .available_sites_list()
        .iter()
        .find(|s| s.archetype == SiteArchetype::Dirtworks)
        .cloned()
    else {
        warn!("Dirtworks preview requires the Dirtworks map.");
        return;
    };
    let mut company = sites.clone();
    let Ok(id) = company.rent_site(&lot, &cache, &maps, &data) else {
        return;
    };
    let Some(site) = company.active_site_mut() else {
        return;
    };
    let mut opening = GameState::default();
    opening.reset_with_cash(LotTemplate::Large.starting_budget() as f32);
    opening.spend_rent(lot.rent_cost);
    opening.daily_history.current_day = CurrentDayTracker {
        site_id: Some(id),
        starting_reputation: opening.reputation,
        ..default()
    };
    use BuildTool::*;
    // Stage the real MCS dispenser next to the last wall for the closing
    // shot. Keep the normal opening and the total purchase unchanged.
    let (west, east) = if film::enabled() {
        (ChargerDCFC150, ChargerMCS1000)
    } else {
        (ChargerMCS1000, ChargerDCFC150)
    };
    let orders = [
        (Transformer2500kVA, (1, 9)),
        (ChargerDCFC50, (4, 10)),
        (ChargerDCFC150, (8, 10)),
        (ChargerDCFC350, (12, 10)),
        (west, (16, 10)),
        (east, (20, 10)),
        (ChargerDCFC50, (24, 10)),
    ];
    if let Err(reason) = buy_opening(site, &mut opening, orders) {
        warn!("Dirtworks preview could not open: {reason}");
        return;
    }
    *sites = company;
    *game = opening;
    build.cancel_placement();
    weather.current_weather = WeatherType::Sunny;
    clock.game_time = 8. * 3600.;
    clock.total_game_time = clock.game_time;
    let site = sites.active_site_mut().expect("newly rented depot");
    // A shift change guarantees a visit from every machine in the direct
    // preview. Once the fourth has entered, demand resumes normally.
    site.driver_schedule = first_shift(clock.game_time);
    if option("verify-dirtworks") {
        site.demand_state.enabled = false;
    }
}

fn first_shift(start: f32) -> DriverSchedule {
    use kilowatt_tycoon::components::{PatienceLevel, VehicleType};
    let drivers = VehicleType::QUARRY_FLEET
        .into_iter()
        .zip(["Haul 86", "Loader 42", "Excavator 38", "Dozer 60"])
        .enumerate()
        .map(|(i, (vehicle, name))| DriverData {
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
