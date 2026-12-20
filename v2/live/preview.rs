//! Direct openings use a throwaway company. Once the lot is ready the
//! normal game owns it, including the HUD, economy, traffic and service.
use super::{dirtworks, frostpeak};
use bevy::prelude::*;
use bevy_ecs_tiled::prelude::TiledMapAsset;
use kilowatt_tycoon::{
    resources::*,
    states::{self, AppState},
    systems::build_input::buy_opening,
};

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

pub(super) mod site;

#[derive(Resource)]
struct Opening {
    kind: SiteArchetype,
    hero: CharacterKind,
    plan: Plan,
}

type EquipmentPlan = Vec<(BuildTool, (i32, i32))>;

enum Plan {
    Rehearsal {
        equipment: fn() -> EquipmentPlan,
        arrivals: fn(f32) -> DriverSchedule,
        verification: bool,
    },
    Import(site::Seed),
    #[cfg(not(target_arch = "wasm32"))]
    Inspection,
}

pub(super) fn install(app: &mut App) {
    site::register(app);
    app.add_systems(
        OnEnter(AppState::Loading),
        operator
            .after(states::start_asset_loading)
            .run_if(resource_exists::<Opening>),
    )
    .add_systems(
        OnExit(AppState::Loading),
        equip.run_if(resource_exists::<Opening>),
    );
    #[cfg(target_arch = "wasm32")]
    if let Some(seed) = site::from_browser() {
        site::install(app, seed);
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if option("quick-charge") {
        site::install(app, site::quick_charge());
        return;
    }
    let opening = if frostpeak::preview() {
        if frostpeak::takeoff::enabled() {
            frostpeak::takeoff::install(app);
        }
        Opening {
            kind: SiteArchetype::Frostpeak,
            hero: CharacterKind::Mallard,
            plan: Plan::Rehearsal {
                equipment: frostpeak::equipment,
                arrivals: frostpeak::first_lift,
                verification: option("verify-frostpeak"),
            },
        }
    } else if dirtworks::preview() || option("verify-dirtworks") || dirtworks::film::enabled() {
        if dirtworks::film::enabled() {
            dirtworks::film::install(app);
        }
        Opening {
            kind: SiteArchetype::Dirtworks,
            hero: CharacterKind::Ant,
            plan: Plan::Rehearsal {
                equipment: dirtworks::equipment,
                arrivals: dirtworks::first_shift,
                verification: option("verify-dirtworks"),
            },
        }
    } else {
        return;
    };
    start(app, opening);
}

/// The fleet rendering checks use the real lot and road surfaces, with
/// vehicles staged by the verifier instead of procedural demand.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn inspection_lot(app: &mut App, kind: SiteArchetype) {
    start(
        app,
        Opening {
            kind,
            hero: CharacterKind::Ant,
            plan: Plan::Inspection,
        },
    );
}

fn start(app: &mut App, opening: Opening) {
    app.insert_resource(opening);
    kilowatt_tycoon::save::temporary_company(app);
    app.world_mut()
        .remove_resource::<kilowatt_tycoon::api::LeaderboardService>();
}

fn operator(
    plan: Res<Opening>,
    mut profile: ResMut<PlayerProfile>,
    mut tutorial: ResMut<TutorialState>,
    mut tips: ResMut<kilowatt_tycoon::systems::gameplay_tips::GameplayTipsState>,
) {
    // The temporary company starts eight hours into its first day. The
    // empty overnight ledger doesn't mean the site needs an ad campaign.
    tips.shown
        .insert(kilowatt_tycoon::systems::gameplay_tips::TipKind::DemandBoost);
    profile.name = match plan.plan {
        Plan::Rehearsal { .. } => format!("{:?} preview", plan.kind),
        Plan::Import(_) => "Site operator".into(),
        #[cfg(not(target_arch = "wasm32"))]
        Plan::Inspection => "Fleet inspection".into(),
    };
    profile.character = Some(plan.hero);
    tutorial.skip();
}

#[allow(clippy::too_many_arguments)]
fn equip(
    mut commands: Commands,
    plan: Res<Opening>,
    mut sites: ResMut<MultiSiteManager>,
    cache: Res<SiteTemplateCache>,
    maps: Res<Assets<TiledMapAsset>>,
    data: Res<GameDataAssets>,
    mut game: ResMut<GameState>,
    mut build: ResMut<BuildState>,
    mut clock: ResMut<GameClock>,
    mut environment: ResMut<EnvironmentState>,
) {
    if !sites.owned_sites.is_empty() {
        return;
    }
    let Some(lot) = sites
        .available_sites_list()
        .iter()
        .find(|s| s.archetype == plan.kind)
        .cloned()
    else {
        warn!("Missing preview map for {:?}", plan.kind);
        return;
    };
    let mut company = sites.clone();
    let Ok(id) = company.rent_site(&lot, &cache, &*maps, &*data) else {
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
    let start = 8. * 3600.;
    match &plan.plan {
        Plan::Rehearsal {
            equipment,
            arrivals,
            verification,
        } => {
            if let Err(reason) = buy_opening(site, &mut opening, equipment()) {
                warn!("{:?} preview could not open: {reason}", plan.kind);
                return;
            }
            site.driver_schedule = arrivals(start);
            if *verification {
                site.demand_state.enabled = false;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Plan::Inspection => site.demand_state.enabled = false,
        Plan::Import(seed) => {
            seed.populate(site, &mut commands);
            states::begin_shift(site, &mut build, &mut opening);
            clock.set_speed(GameSpeed::RealTime);
        }
    }
    *sites = company;
    *game = opening;
    build.cancel_placement();
    environment.weather.current_weather = WeatherType::Sunny;
    clock.game_time = start;
    clock.total_game_time = clock.game_time;
}
