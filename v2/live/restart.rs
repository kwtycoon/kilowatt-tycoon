//! A new run enters Loading before Playing. Reset before Loading restores the
//! catalogue, never on Resume or when continuing from the end of a day.
use super::{ViewMode, management::EnergyView};
use bevy::prelude::*;
use kilowatt_tycoon::{
    components::{BelongsToSite, SiteRoot},
    resources::*,
    states::{AppState, SetupStep},
    systems::{self, site_roots::ActivePathfindingGrid},
    ui,
};

pub(super) fn install(app: &mut App) {
    app.add_systems(OnEnter(AppState::Loading), fresh_run);
}

fn fresh_run(world: &mut World, mut started: Local<bool>) {
    if !std::mem::replace(&mut *started, true) {
        return;
    }
    // SiteRoot owns the navigation grid. BelongsToSite also includes
    // independently spawned vehicles, tickets and transient service work.
    let old: Vec<_> = world
        .query_filtered::<Entity, Or<(
            With<SiteRoot>,
            With<BelongsToSite>,
            With<ui::HudRoot>,
            With<ui::RadialMenu>,
            With<ui::RadialMenuDismissLayer>,
            With<ui::TutorialOverlayRoot>,
            With<ui::TutorialPointerRoot>,
            With<ui::ToastContainer>,
            With<ui::PowerPanelRoot>,
            With<ui::OverlayRoot>,
            With<ui::LedgerModalUI>,
            With<ui::AchievementModalUI>,
            With<ui::LeaderboardModalUI>,
        )>>()
        .iter(world)
        .collect();
    for entity in old {
        if let Ok(entity) = world.get_entity_mut(entity) {
            entity.despawn();
        }
    }
    world.remove_resource::<SetupStep>();
    // Keep account identity, achievements and audio / units across runs.
    world.resource_mut::<PlayerProfile>().character = None;
    macro_rules! reset {
        ($($kind:ty),* $(,)?) => {$(world.insert_resource(<$kind>::default());)*};
    }
    reset!(
        GameState,
        GameClock,
        MultiSiteManager,
        BuildState,
        DriverSchedule,
        TicketCounter,
        SelectedChargerEntity,
        TechnicianState,
        RepairRequestRegistry,
        EnvironmentState,
        TutorialState,
        FleetContractManager,
        CarbonCreditMarket,
        systems::AmbientTrafficTimer,
        systems::DailyHackerTracker,
        systems::DailyRobberyTracker,
        systems::ChargerSyncRevision,
        systems::TransformerSyncRevision,
        systems::GridVisualRevision,
        ActivePathfindingGrid,
        systems::gameplay_tips::GameplayTipsState,
        ui::PowerPanelState,
        ui::TutorialFaultInjected,
        ui::NavigationState,
        ui::ActivePanel,
        ui::LedgerModalState,
        ui::AchievementModalState,
        ui::LeaderboardModalState,
        EnergyView,
        ViewMode,
    );
}
