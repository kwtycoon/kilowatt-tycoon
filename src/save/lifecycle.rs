//! All routes into or out of a company pass through Loading. A return from
//! pause, continuing to tomorrow or switching views never resets the world.
use super::{BuildWatch, CompanySaves, Files, Launch, SaveStatus};
use crate::{
    components::{BelongsToSite, SiteRoot, Ticket, Transformer},
    resources::*,
    returns::ReturnVisits,
    states::{CharacterSetupUI, SetupStep},
    systems, ui, weekly,
};
use bevy::prelude::*;

/// Keep the profile and account badges even if a player abandons a weekly
/// attempt before finishing its third day.
#[derive(Resource)]
struct AccountBeforeWeek(PlayerProfile, AchievementState);

// The game can enter a sample after reading a real save. Suspend both
// storage and online identity until the next trip through Loading.
#[derive(Resource)]
pub(super) struct BeforeExplore {
    files: Files,
    api: Option<crate::api::SupabaseConfig>,
    profile: PlayerProfile,
    badges: AchievementState,
    units: UnitSystem,
}

fn remove_entities<F: bevy::ecs::query::QueryFilter>(world: &mut World) {
    let entities: Vec<_> = world.query_filtered::<Entity, F>().iter(world).collect();
    for id in entities {
        if let Ok(entity) = world.get_entity_mut(id) {
            entity.despawn();
        }
    }
}

pub(super) fn reset(world: &mut World, mut started: Local<bool>) {
    if !std::mem::replace(&mut *started, true) {
        return;
    }
    remove_entities::<
        Or<(
            With<SiteRoot>,
            With<BelongsToSite>,
            With<Transformer>,
            With<Ticket>,
            With<systems::tiled_maps::SiteTiledMap>,
            With<CharacterSetupUI>,
            With<ui::HudRoot>,
            With<ui::TopNavRoot>,
            With<ui::RadialMenu>,
            With<ui::RadialMenuDismissLayer>,
            With<ui::TutorialOverlayRoot>,
            With<ui::TutorialPointerRoot>,
        )>,
    >(world);
    remove_entities::<
        Or<(
            With<ui::ToastContainer>,
            With<ui::PowerPanelRoot>,
            With<ui::OverlayRoot>,
            With<ui::LedgerModalUI>,
            With<ui::AchievementModalUI>,
            With<ui::LeaderboardModalUI>,
            With<crate::components::Driver>,
            With<crate::components::Robber>,
            With<crate::components::Hacker>,
            With<crate::components::Technician>,
            With<systems::AmbientVehicle>,
        )>,
    >(world);
    world.remove_resource::<SetupStep>();
    world.remove_resource::<super::snapshot::Equipment>();
    if world.contains_resource::<super::MorningWork>() {
        world.insert_resource(super::MorningWork::default());
    }
    if let Some(before) = world.remove_resource::<AccountBeforeWeek>() {
        let mut profile = before.0;
        if profile.player_id.is_none() {
            profile
                .player_id
                .clone_from(&world.resource::<PlayerProfile>().player_id);
        }
        world.insert_resource(profile);
        world.insert_resource(before.1);
    }
    weekly::leave(world);
    if let Some(before) = world.remove_resource::<BeforeExplore>() {
        world.insert_resource(before.files);
        world.insert_resource(before.profile);
        world.insert_resource(before.badges);
        world.insert_resource(before.units);
        if let Some(api) = before.api {
            world.insert_resource(api);
        }
    }
    if matches!(*world.resource::<Launch>(), Launch::Explore) {
        let before = BeforeExplore {
            files: std::mem::replace(
                &mut *world.resource_mut::<Files>(),
                Files::new(super::Device::Off),
            ),
            api: world.remove_resource(),
            profile: std::mem::take(&mut *world.resource_mut::<PlayerProfile>()),
            badges: std::mem::take(&mut *world.resource_mut::<AchievementState>()),
            units: world.resource::<UnitSystem>().clone(),
        };
        world.insert_resource(before);
    }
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
        TechnicianApproach,
        RepairRequestRegistry,
        EnvironmentState,
        TutorialState,
        FleetContractManager,
        ReturnVisits,
        HeroAssignment,
        CarbonCreditMarket,
        TiledMapRegistry,
        BuildWatch,
        systems::AmbientTrafficTimer,
        systems::DailyHackerTracker,
        systems::demand_warnings::DemandWarnings,
        systems::DailyRobberyTracker,
        systems::ChargerSyncRevision,
        systems::TransformerSyncRevision,
        systems::gameplay_tips::GameplayTipsState,
        ui::PowerPanelState,
        ui::TutorialFaultInjected,
        ui::NavigationState,
        ui::ActivePanel,
        ui::RentCarouselState,
        ui::LedgerModalState,
        ui::AchievementModalState,
        ui::LeaderboardModalState,
    );
}

pub(super) fn launch(world: &mut World) {
    let garage = world.contains_resource::<super::MorningWork>();
    let route = std::mem::take(&mut *world.resource_mut::<Launch>());
    let files = &mut *world.resource_mut::<Files>();
    let reviewed = files.company.revision();
    let result = files.read();
    // The confirmation only applies to the company the player saw. Reading
    // a fresh generation here would otherwise authorize overwriting it.
    let changed = reviewed != files.company.revision();
    let records = files
        .weekly
        .read::<weekly::WeeklyRecords>(&files.device, |_, _| true)
        .map_err(|e| warn!("Could not load weekly scores: {e}"))
        .unwrap_or_default()
        .unwrap_or_default();
    files.week_cache = records.clone();
    let mut saves = CompanySaves::default();
    let company = match result {
        Ok(Some(c)) => {
            saves.garage_only = c.equipment.held.is_some() && !garage;
            files.last_audio = c.audio;
            files.last_player_id.clone_from(&c.profile.player_id);
            saves.summary = c.summary();
            saves.show_continue = saves.summary.is_some();
            saves.status = if files.company.recovered {
                SaveStatus::Recovered
            } else {
                SaveStatus::Saved
            };
            Some(c)
        }
        Ok(None) => {
            if !files.device.enabled() {
                saves.status = SaveStatus::Disabled;
            }
            None
        }
        Err(reason) => {
            saves.unreadable = files.company.recovered;
            saves.status = SaveStatus::Failed(reason);
            None
        }
    };
    world.insert_resource(records);
    if let Some(snapshot) = &company {
        // New games keep already earned badges and account identity.
        for kind in snapshot.achievements.snapshot() {
            world.resource_mut::<AchievementState>().unlock(kind);
        }
        if world.resource::<PlayerProfile>().player_id.is_none() {
            world
                .resource_mut::<PlayerProfile>()
                .player_id
                .clone_from(&snapshot.profile.player_id);
        }
        world.insert_resource(snapshot.units.clone());
    }
    match route {
        Launch::Home | Launch::Explore => {}
        Launch::Continue if saves.garage_only => {}
        Launch::Continue => {
            if let Some(company) = company {
                saves.show_continue = false;
                company.install(world);
                world.resource_mut::<BuildWatch>().restoring = true;
            }
        }
        Launch::New if changed && saves.show_continue => {
            saves.status = SaveStatus::Failed(
                "Another game saved here. Review the company before replacing it.".into(),
            );
        }
        Launch::New => {
            saves.show_continue = false;
            saves.garage_only = false;
            if matches!(saves.status, SaveStatus::Saved | SaveStatus::Recovered) {
                saves.status = SaveStatus::Idle;
            }
        }
        Launch::Weekly(choice) => {
            let account = AccountBeforeWeek(
                world.resource::<PlayerProfile>().clone(),
                world.resource::<AchievementState>().clone(),
            );
            match weekly::start(world, choice) {
                Ok(()) => {
                    saves.show_continue = false;
                    world.insert_resource(account);
                    world.insert_resource(AchievementState::default());
                }
                Err(reason) => saves.status = SaveStatus::Failed(reason),
            }
        }
    }
    world.insert_resource(saves);
}
