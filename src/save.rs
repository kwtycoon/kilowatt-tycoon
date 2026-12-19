//! The main game saves **one company**, at a playable morning boundary.
//! Opening and closing never depend on network access or wall-clock time.
pub(crate) mod classic;
mod lifecycle;
mod snapshot;
mod storage;

use crate::{
    components::Charger,
    resources::*,
    returns::ReturnVisits,
    states::{AppState, SetupStep, day_end::interactions::MorningRate},
    systems::garage::{MorningWork, ServiceFatality},
    weekly::{Weekly, WeeklyChoice, WeeklyRecords},
};
use bevy::prelude::*;
use snapshot::Company;
pub(crate) use snapshot::restore_equipment;
use storage::{Device, Slot};

#[derive(Clone, Debug)]
pub struct SaveSummary {
    pub company: String,
    pub operator: CharacterKind,
    pub site: String,
    pub archetype: SiteArchetype,
    pub day: u32,
    pub month: u32,
    pub year: u32,
    pub cash: f32,
    pub sites: usize,
    pub offer: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SaveStatus {
    #[default]
    Idle,
    Saved,
    Failed(String),
    Recovered,
    Disabled,
}

#[derive(Resource, Default, Debug)]
pub struct CompanySaves {
    pub summary: Option<SaveSummary>,
    pub show_continue: bool,
    pub status: SaveStatus,
    unreadable: bool,
    garage_only: bool,
}

impl CompanySaves {
    pub fn needs_confirmation_save(&self) -> bool {
        self.unreadable
    }

    pub fn can_retry_service(&self) -> bool {
        self.summary.is_some() && matches!(self.status, SaveStatus::Saved | SaveStatus::Recovered)
    }

    pub fn note(&self) -> Option<String> {
        match &self.status {
            SaveStatus::Saved => self
                .summary
                .as_ref()
                .map(|s| format!("Saved on this device  ·  Day {} ready", s.day)),
            SaveStatus::Failed(reason) => Some(reason.clone()),
            SaveStatus::Recovered => Some("Recovered the last good save.".to_owned()),
            SaveStatus::Disabled | SaveStatus::Idle => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Message)]
pub enum SaveAction {
    Continue,
    RetryService,
    New,
    Save,
    RetryScore,
    Menu,
    Discard,
    Explore,
    Weekly(WeeklyChoice),
}

#[derive(Resource, Clone, Copy, Debug, Default)]
enum Launch {
    #[default]
    Home,
    Continue,
    New,
    Explore,
    Weekly(WeeklyChoice),
}

#[derive(Resource)]
struct AudioBackend(bool);

#[derive(Resource)]
struct Files {
    device: Device,
    company: Slot,
    weekly: Slot,
    week_cache: WeeklyRecords,
    last_audio: Option<bool>,
    last_player_id: Option<String>,
}

impl Files {
    fn new(device: Device) -> Self {
        Self {
            device,
            company: Slot::company(),
            weekly: Slot::weekly(),
            week_cache: WeeklyRecords::default(),
            last_audio: None,
            last_player_id: None,
        }
    }
    fn read(&mut self) -> Result<Option<Company>, String> {
        self.company.read(&self.device, Company::prepare)
    }

    fn save_score(&mut self, attempt: &mut Weekly) -> Result<WeeklyRecords, String> {
        if !self.device.enabled() {
            return Err("Saving is disabled.".into());
        }
        let mut latest = self
            .weekly
            .read(&self.device, |_, _| true)?
            .unwrap_or_default();
        if attempt.merge_result(&mut latest) {
            self.weekly.write(&self.device, &latest, false)?;
        }
        self.week_cache = latest.clone();
        Ok(latest)
    }
}

/// Observe business decisions, not every Bevy change tick. Rendering and
/// power meters touch MultiSiteManager even on a completely idle lot.
#[derive(Resource, Default)]
struct BuildWatch {
    stamp: Option<u32>,
    viewed: Option<SiteId>,
    open: bool,
    restoring: bool,
    after_service: bool,
    next_check: f64,
}

/// Select a disposable company for an explicitly requested training
/// session. Do this during plugin setup, before any player data is read.
pub fn temporary_company(app: &mut App) {
    app.insert_resource(Files::new(Device::Off));
}

pub struct SavePlugin;

impl Plugin for SavePlugin {
    fn build(&self, app: &mut App) {
        let backend = app.is_plugin_added::<bevy::audio::AudioPlugin>();
        let device = Device::local();
        if backend {
            storage::install_audio(app, &device);
        }
        app.insert_resource(AudioBackend(backend))
            .insert_resource(Files::new(device))
            .init_resource::<CompanySaves>()
            .init_resource::<Launch>()
            .init_resource::<BuildWatch>()
            .add_message::<SaveAction>()
            .add_systems(Update, notify_failure)
            .add_systems(
                OnEnter(AppState::Loading),
                lifecycle::reset.before(crate::states::start_asset_loading),
            )
            .add_systems(OnExit(AppState::Loading), lifecycle::launch)
            .add_systems(Last, (remember_player_id, actions, watch_build).chain());
        classic::install(app);
    }
}

/// Runs after the final ledger entries, fleet payments and earned opportunities.
/// A player can close on the report without pressing Continue first.
pub fn checkpoint_day_end(world: &mut World) {
    if service_active(world) {
        return;
    }
    if world.resource::<Weekly>().active() {
        if world.resource::<Files>().week_cache != *world.resource::<WeeklyRecords>() {
            world.resource_scope(|world, mut attempt: Mut<Weekly>| {
                let result = world.resource_mut::<Files>().save_score(&mut attempt);
                attempt.record_error(result.is_err());
                match result {
                    Ok(records) => world.insert_resource(records),
                    Err(reason) => warn!("Could not store weekly result: {reason}"),
                }
            });
        }
        return;
    }
    let mut tomorrow = world.resource::<CarbonCreditMarket>().clone();
    tomorrow.fluctuate(&mut rand::rng());
    world.insert_resource(MorningRate(tomorrow));
    checkpoint(world, true, false);
    // The first build frame is identical to the projected checkpoint.
    world.insert_resource(BuildWatch {
        restoring: true,
        ..default()
    });
}

/// The service flag also guards the frame between reserving a dispenser
/// and entering the slower clock. Neither the hold nor a fatality is a
/// playable morning, even with a closed lot and a zero game clock.
fn service_active(world: &mut World) -> bool {
    if world.resource::<GameClock>().in_service() {
        return true;
    }
    // Only the checked, stationary hold can carry a reservation into a
    // morning. Company::valid validates it against the complete equipment.
    if held_for_morning(world) {
        return false;
    }
    world.resource::<TechnicianState>().manual.is_some()
        || world
            .query::<&Charger>()
            .iter(world)
            .any(|c| c.connectors.service)
}

fn held_for_morning(world: &World) -> bool {
    world
        .get_resource::<MorningWork>()
        .is_some_and(|m| m.record.is_some())
}

fn checkpoint(world: &mut World, closing: bool, manual: bool) -> bool {
    if service_active(world)
        || world.resource::<Weekly>().active()
        || world.contains_resource::<SetupStep>()
    {
        return false;
    }
    if !world.resource::<Files>().device.enabled() {
        return false;
    }
    let mut snapshot = Company::capture(world, closing);
    if snapshot.audio.is_none() {
        snapshot.audio = world.resource::<Files>().last_audio;
    }
    let result = if snapshot.valid() {
        let mut files = world.resource_mut::<Files>();
        let Files {
            device, company, ..
        } = &mut *files;
        company.write(device, &snapshot, manual)
    } else {
        Err("Station not ready to save. Please retry.".into())
    };
    if result.is_ok() {
        let mut files = world.resource_mut::<Files>();
        files.last_player_id.clone_from(&snapshot.profile.player_id);
        files.last_audio = snapshot.audio;
    }
    let mut saves = world.resource_mut::<CompanySaves>();
    match result {
        Ok(()) => {
            saves.summary = snapshot.summary();
            saves.status = SaveStatus::Saved;
            saves.unreadable = false;
            true
        }
        Err(reason) => {
            warn!("Checkpoint failed: {reason}");
            saves.status = SaveStatus::Failed(reason);
            false
        }
    }
}

/// A first leaderboard reply can arrive while a player is reading the report,
/// after the company has already been saved. Carry the returned identity into
/// the same morning without replaying settlement or submitting a second score.
fn remember_player_id(world: &mut World) {
    if *world.resource::<State<AppState>>().get() != AppState::DayEnd
        || world.resource::<Weekly>().active()
        || world.resource::<CompanySaves>().status != SaveStatus::Saved
    {
        return;
    }
    let id = &world.resource::<PlayerProfile>().player_id;
    if id.is_some() && id != &world.resource::<Files>().last_player_id {
        checkpoint(world, true, false);
    }
}

fn actions(world: &mut World) {
    let request = world.resource_mut::<Messages<SaveAction>>().drain().last();
    // A player explicitly leaving a closed lot must be able to get back
    // to the same job immediately if storage rejects the checkpoint.
    if let Some(mut memory) = world.get_resource_mut::<MorningWork>()
        && std::mem::take(&mut memory.leave)
    {
        if checkpoint(world, false, false) {
            world.insert_resource(Launch::Home);
            world
                .resource_mut::<NextState<AppState>>()
                .set(AppState::Loading);
        }
        return;
    }
    let Some(request) = request else {
        return;
    };
    let state = *world.resource::<State<AppState>>().get();
    let setup = world.contains_resource::<SetupStep>();
    let closing = state == AppState::DayEnd;
    let challenge = world.resource::<Weekly>().active();
    let open = world.resource::<BuildState>().is_open;
    if !closing && held_for_morning(world) {
        return;
    }
    let servicing = service_active(world);
    if servicing
        && (!matches!(request, SaveAction::RetryService | SaveAction::Discard)
            || state != AppState::Playing
            || setup
            || !world.resource::<GameClock>().in_service()
            || !world.resource::<GameClock>().is_paused()
            || !world
                .query_filtered::<&Charger, With<ServiceFatality>>()
                .iter(world)
                .any(|c| c.connectors.service))
    {
        return;
    }
    let launch = match request {
        SaveAction::RetryScore => {
            if closing && world.resource::<Weekly>().result_error().is_some() {
                checkpoint_day_end(world);
            }
            return;
        }
        SaveAction::Save => {
            if !challenge && !setup && (closing || !open) {
                checkpoint(world, closing, true);
            }
            return;
        }
        SaveAction::Continue
            if setup
                && !world.resource::<CompanySaves>().garage_only
                && world.resource::<CompanySaves>().summary.is_some() =>
        {
            Launch::Continue
        }
        SaveAction::RetryService
            if servicing && !challenge && world.resource::<CompanySaves>().can_retry_service() =>
        {
            Launch::Continue
        }
        SaveAction::Continue | SaveAction::RetryService => return,
        SaveAction::Explore if setup => Launch::Explore,
        SaveAction::Explore => return,
        SaveAction::New => Launch::New,
        SaveAction::Weekly(choice) => Launch::Weekly(choice),
        SaveAction::Discard => Launch::Home,
        SaveAction::Menu => {
            if !challenge
                && !setup
                && !closing
                && !open
                && !world.contains_resource::<lifecycle::BeforeExplore>()
                && !checkpoint(world, false, false)
            {
                return;
            }
            if closing
                && !challenge
                && matches!(
                    world.resource::<CompanySaves>().status,
                    SaveStatus::Failed(_)
                )
            {
                return;
            }
            Launch::Home
        }
    };
    world.insert_resource(launch);
    world
        .resource_mut::<NextState<AppState>>()
        .set(AppState::Loading);
}

/// All inputs that can change a closed station. In particular, a pricing
/// change or a declined booking must survive even when cash didn't change.
fn build_stamp(world: &mut World) -> u32 {
    let mut crc = crc32fast::Hasher::new();
    macro_rules! include {
        ($value:expr) => {
            if let Ok(bytes) = serde_json::to_vec(&$value) {
                crc.update(&bytes);
            }
        };
    }
    {
        let game = world.resource::<GameState>();
        include!((
            game.cash,
            game.reputation,
            game.ledger.transaction_count(),
            world.resource::<PlayerProfile>(),
            world.resource::<UnitSystem>(),
            world.resource::<TutorialState>(),
            world.resource::<FleetContractManager>(),
            world.resource::<ReturnVisits>()
        ));
        let sites = world.resource::<MultiSiteManager>();
        include!(sites.viewed_site_id);
        for (id, station) in sites.owned_sites_list() {
            include!((
                id,
                station.grid.revision,
                station.parts_cart,
                &station.service_strategy,
                &station.site_upgrades,
                station.bess_state.mode,
                station.bess_state.peak_shave_threshold
            ));
        }
    }
    for (b, c) in world
        .query::<(
            &crate::components::BelongsToSite,
            &crate::components::Charger,
        )>()
        .iter(world)
    {
        include!((
            b.site_id,
            &c.id,
            c.tier,
            c.is_disabled,
            c.current_fault,
            c.video_ad_enabled,
            c.anti_theft_cable,
            c.health,
            c.total_repair_opex,
            c.rack,
            c.connectors
        ));
    }
    include!(world.resource::<TechnicianState>());
    let hero = world.resource::<HeroAssignment>();
    include!((
        hero.target()
            .and_then(|(_, e)| world.get::<crate::components::Charger>(e).map(|c| &c.id)),
        hero
    ));
    crc.finalize()
}

/// Start Day is a UI action after the simulation sets. Capture before the
/// next frame can move the clock or start a charging session.
fn watch_build(world: &mut World) {
    if *world.resource::<State<AppState>>().get() != AppState::Playing
        || world.contains_resource::<SetupStep>()
        || world.resource::<Weekly>().active()
        || !world.resource::<Files>().device.enabled()
        // A menu press later in the opening frame keeps this company.
        // Waiting until resume would miss the zero-time checkpoint.
        || !matches!(
            world.resource::<NextState<AppState>>(),
            NextState::Unchanged | NextState::Pending(AppState::Paused)
        )
    {
        return;
    }
    if world.resource::<GameClock>().in_service() || held_for_morning(world) {
        world.resource_mut::<BuildWatch>().after_service = true;
        return;
    }
    let after_service = std::mem::take(&mut world.resource_mut::<BuildWatch>().after_service);
    let open = world.resource::<BuildState>().is_open;
    let clock = world.resource::<GameClock>();
    if open && (world.resource::<BuildWatch>().open || clock.game_time > 0.) {
        return;
    }
    let now = world.resource::<Time>().elapsed_secs_f64();
    let clicked = world
        .get_resource::<ButtonInput<MouseButton>>()
        .is_some_and(|b| b.just_released(MouseButton::Left) || b.just_pressed(MouseButton::Left))
        || world
            .get_resource::<ButtonInput<KeyCode>>()
            .is_some_and(|b| b.get_just_released().next().is_some());
    // Renting posts a switch event. It may be delivered a frame after the
    // purchase, when the player has already released the button.
    let viewed = world.resource::<MultiSiteManager>().viewed_site_id;
    let watch = world.resource::<BuildWatch>();
    if !open && !after_service && !clicked && viewed == watch.viewed && now < watch.next_check {
        return;
    }
    let stamp = build_stamp(world);
    let mut watch = world.resource_mut::<BuildWatch>();
    watch.viewed = viewed;
    watch.next_check = now + 0.55;
    let first_open = open && !watch.open;
    watch.open = open;
    let changed = watch.stamp.replace(stamp) != Some(stamp);
    if std::mem::take(&mut watch.restoring) && !first_open && !after_service {
        return;
    }
    if (changed || first_open) && !world.resource::<CompanySaves>().needs_confirmation_save() {
        checkpoint(world, false, false);
    }
}

#[derive(Component)]
struct SaveNotice;

// A blocked device can reject many build checkpoints in succession.
// One warning stays sufficient until the reason changes or saving recovers.
fn new_failure(last: &mut Option<String>, status: &SaveStatus) -> bool {
    let failure = match status {
        SaveStatus::Failed(reason) => Some(reason.as_str()),
        _ => None,
    };
    if last.as_deref() == failure {
        return false;
    }
    *last = failure.map(str::to_owned);
    failure.is_some()
}

#[allow(clippy::too_many_arguments)]
fn notify_failure(
    mut commands: Commands,
    saves: Res<CompanySaves>,
    mut last: Local<Option<String>>,
    state: Res<State<AppState>>,
    setup: Option<Res<SetupStep>>,
    weekly: Res<Weekly>,
    containers: Query<Entity, With<crate::ui::ToastContainer>>,
    notices: Query<Entity, With<SaveNotice>>,
) {
    let visible = *state.get() == AppState::Playing && setup.is_none() && !weekly.active();
    // A read error can predate the first live station. Keep it pending until
    // a toast can actually appear, then wait for recovery before repeating it.
    let changed = if visible && containers.single().is_ok() {
        new_failure(&mut last, &saves.status)
    } else {
        if *state.get() == AppState::Loading || !matches!(saves.status, SaveStatus::Failed(_)) {
            *last = None;
        }
        false
    };
    if !visible || changed || last.is_none() {
        for old in &notices {
            commands.entity(old).try_despawn();
        }
    }
    if changed
        && visible
        && let (Some(reason), Ok(container)) = (last.as_ref(), containers.single())
    {
        let notice = crate::ui::ToastNotification::new(
            crate::ui::NoticeKind::Save,
            "Company not saved",
            reason,
        )
        .post(&mut commands, container);
        commands.entity(notice).insert(SaveNotice);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
