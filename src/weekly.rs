//! A three-shift competition played on an isolated station. Only the best
//! completed run for that UTC week is retained on the device. A practice
//! run uses the original week's manifest and cannot post a score.

mod calendar;
#[cfg(test)]
mod tests;

use std::{collections::BTreeMap, time::Duration};

use bevy::prelude::*;
use bevy_ecs_tiled::prelude::TiledMapAsset;
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    components::{BelongsToSite, Charger, Driver, VehicleType},
    events::ChargingCompleteEvent,
    resources::*,
    states::{AppState, day_end::report::DayEndReport, on_enter_playing},
    systems::{GameSystemSet, RandomIncidents},
};
pub use calendar::{Challenge, WeeklyChoice};
use calendar::{Departure, WAVES};

pub struct WeeklyPlugin;

impl Plugin for WeeklyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Weekly>()
            .init_resource::<WeeklyRecords>()
            .configure_sets(Update, RandomIncidents.run_if(company_mode))
            .add_systems(
                OnEnter(AppState::Playing),
                next_shift
                    .in_set(crate::states::PlayingEntry::Shift)
                    .after(on_enter_playing)
                    .run_if(in_challenge),
            )
            .add_systems(PreUpdate, commission_chargers.run_if(in_challenge))
            .add_systems(
                Update,
                count_departures
                    .in_set(GameSystemSet::PatienceUpdate)
                    .run_if(in_challenge),
            );
    }
}

/// Also works in tests and tools that run a small subset of the game.
pub fn company_mode(weekly: Option<Res<Weekly>>) -> bool {
    !weekly.as_deref().is_some_and(Weekly::active)
}

fn in_challenge(weekly: Res<Weekly>) -> bool {
    weekly.active()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WeeklyScore {
    pub served: u32,
    pub profit: f32,
}

impl WeeklyScore {
    fn rank(self) -> (u32, i64) {
        (self.served, cents(self.profit))
    }

    fn close(&mut self, profit: f32) {
        // Ties use the same cents the player can see on each day's report.
        self.profit = (cents(self.profit) + cents(profit)) as f32 / 100.;
    }
}

fn cents(value: f32) -> i64 {
    (f64::from(value) * 100.).round() as i64
}

/// Indexed by Monday, including the year, never by a localized week label.
#[derive(Resource, Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeeklyRecords {
    best: BTreeMap<NaiveDate, WeeklyScore>,
}

impl WeeklyRecords {
    pub fn best(&self, challenge: &Challenge) -> Option<WeeklyScore> {
        self.best
            .get(&challenge.monday)
            .copied()
            .filter(|s| s.served <= challenge.target && s.profit.is_finite())
    }
}

/// Intentionally transient. Leaving a competition restores the separate
/// company checkpoint, even after a crash or while playing an old week.
#[derive(Resource, Default, Debug)]
pub struct Weekly(Option<Run>);

#[derive(Debug)]
struct Run {
    challenge: Challenge,
    site: SiteId,
    day: u32,
    closed: u32,
    wave: usize,
    departures: Vec<Departure>,
    score: WeeklyScore,
    new_best: bool,
    save_failed: bool,
    previous_max_delta: Option<Duration>,
}

const DAYS: u32 = 3;
// A 250 ms frame at fast speed advances twelve game minutes. That can
// consume an entire arrival interval before the first driver has cleared
// the gate. Limit the shared simulation step for the duration of the event,
// so movement, connector handling, metering and deadlines stay together.
const MAX_CHALLENGE_STEP: Duration = Duration::from_millis(50);

impl Weekly {
    pub const PRACTICE_WEEKS: u8 = 4;

    pub fn preview(choice: WeeklyChoice) -> Challenge {
        Challenge::for_date(Utc::now().date_naive(), choice)
    }

    pub fn active(&self) -> bool {
        self.0.is_some()
    }

    pub fn finished(&self) -> bool {
        self.0.as_ref().is_some_and(|run| run.closed == DAYS)
    }

    pub fn challenge(&self) -> Option<&Challenge> {
        Some(&self.0.as_ref()?.challenge)
    }

    pub fn score(&self) -> WeeklyScore {
        self.0.as_ref().map(|run| run.score).unwrap_or_default()
    }

    pub fn new_best(&self) -> bool {
        self.0.as_ref().is_some_and(|run| run.new_best)
    }

    pub fn record_error(&mut self, failed: bool) {
        if let Some(run) = &mut self.0 {
            run.save_failed = failed;
        }
    }

    /// Another tab can finish while we're playing. Keep its other weeks and
    /// compare just this attempt against the most recent score for this week.
    pub(crate) fn merge_result(&mut self, latest: &mut WeeklyRecords) -> bool {
        let Some(run) = self.0.as_mut().filter(|r| r.new_best) else {
            return false;
        };
        run.new_best = run.beats_best(latest);
        if run.new_best {
            latest.best.insert(run.challenge.monday, run.score);
        }
        run.new_best
    }

    pub fn result_error(&self) -> Option<&str> {
        self.0
            .as_ref()
            .filter(|run| run.save_failed)
            .map(|_| "Could not save this score on this device.")
    }

    pub fn progress(&self) -> String {
        let Some(run) = &self.0 else {
            return String::new();
        };
        let label = run.challenge.mode();
        format!(
            "{label} {}/3 · {}/{} · {}",
            run.day,
            run.score.served,
            run.challenge.target,
            run.next_deadline()
        )
    }

    pub fn outcome(&self) -> String {
        let Some(run) = &self.0 else {
            return String::new();
        };
        let label = if run.new_best && !run.save_failed {
            "New best"
        } else {
            run.challenge.mode()
        };
        let profit = run.score.profit;
        format!(
            "{label}  ·  {}/{} on time  ·  {}${:.2} operating profit",
            run.score.served,
            run.challenge.target,
            if profit < 0. { "−" } else { "" },
            profit.abs()
        )
    }
}

impl Run {
    fn next_deadline(&self) -> String {
        for wave in &WAVES[self.wave..] {
            let pending = self.departures.iter().filter(|d| d.due(wave));
            let count = pending.clone().count();
            if count == 0 {
                continue;
            }
            // Show the mix before opening so the player can equip both lanes.
            let split = match self.challenge.archetype {
                SiteArchetype::Marina => Some((VehicleType::Speedboat, "boat", "RV")),
                SiteArchetype::Frostpeak => Some((VehicleType::Snowmobile, "sled", "car")),
                _ => None,
            };
            let group = if let Some((kind, special, road)) = split {
                let n = pending.filter(|d| d.vehicle == kind).count();
                [(n, special), (count - n, road)]
                    .into_iter()
                    .filter(|(n, _)| *n > 0)
                    .map(|(n, label)| format!("{n} {label}{}", if n == 1 { "" } else { "s" }))
                    .collect::<Vec<_>>()
                    .join(" + ")
            } else {
                format!("{count} due")
            };
            return format!("{group} by {}", wave.label);
        }
        match self.departures.iter().filter(|d| d.pending()).count() {
            0 => "All on time today".into(),
            n => format!("{n} missed today"),
        }
    }

    fn new(challenge: Challenge, site: SiteId) -> Self {
        Self {
            challenge,
            site,
            day: 0,
            closed: 0,
            wave: 0,
            departures: Vec::new(),
            score: default(),
            new_best: false,
            save_failed: false,
            previous_max_delta: None,
        }
    }

    fn open(
        &mut self,
        day: u32,
        site: &mut SiteState,
        environment: &mut EnvironmentState,
        carbon: &mut CarbonCreditMarket,
    ) {
        // OnEnter(Playing) also runs on returning from pause. Never rewind the
        // manifest, scoring or weather in the middle of a shift.
        if self.day == day || day != self.closed + 1 || day > DAYS {
            return;
        }
        self.day = day;
        self.wave = 0;
        let (schedule, departures) = self.challenge.schedule(day);
        self.departures = departures;
        site.driver_schedule = schedule;
        site.demand_state.enabled = false;
        site.grid_events.last_event_roll_time = DAY_LENGTH_SECONDS;
        *environment = self.challenge.forecast(day);
        carbon.rate_per_500kwh = [75., 65., 85.][day as usize - 1];
    }

    fn close(&mut self, day: u32, profit: f32, records: &WeeklyRecords) -> bool {
        if day != self.day || day != self.closed + 1 || day > DAYS || !profit.is_finite() {
            return false;
        }
        self.score.close(profit);
        self.closed = day;
        self.new_best = day == DAYS
            && self.challenge.choice == WeeklyChoice::Current
            && self.beats_best(records);
        self.new_best
    }

    fn beats_best(&self, records: &WeeklyRecords) -> bool {
        records
            .best(&self.challenge)
            .is_none_or(|best| self.score.rank() > best.rank())
    }

    fn replay_tip(&self) -> String {
        let missed = self.challenge.target.saturating_sub(self.score.served);
        if missed == 0 {
            return "Every departure was on time. To beat this score, keep the same service and cut the peak power bill.".into();
        }
        let tip = match self.challenge.archetype {
            SiteArchetype::Frostpeak => {
                "Use two car chargers and two trail chargers by day three. A 50 kW charger can serve any sled."
            }
            SiteArchetype::Marina => {
                "Try two powered slips and two RV bays by day three. Check lead wear between shifts."
            }
            SiteArchetype::Curbside => {
                "Give both curbs two Level 2 posts by day three. All four can share the 50 kVA supply."
            }
            SiteArchetype::ParkingLot => {
                "Try four Level 2 plugs by day three. Share the 48 kVA connection across them."
            }
            SiteArchetype::GasStation => {
                "Add a second fast charger before the pickups arrive on day two."
            }
            SiteArchetype::Dirtworks => {
                "Build a third DC lane before day two and a fourth before day three. Keep a path back to the pit."
            }
            SiteArchetype::FleetDepot => {
                "Aim for four fast chargers by day three. Share the 450 kVA connection across them."
            }
            SiteArchetype::ScooterHub => {
                "Give each rider a Level 2 plug. The last shift needs six at a time."
            }
        };
        let noun = if missed == 1 {
            "departure"
        } else {
            "departures"
        };
        format!("We missed {missed} {noun} over three days. {tip}")
    }
}

/// Called once after the normal loading phase has prepared the TMX catalogue.
/// Build the station in isolation so a missing map leaves the company intact.
pub fn start(world: &mut World, choice: WeeklyChoice) -> Result<(), String> {
    if matches!(choice, WeeklyChoice::Practice(n) if !(1..=Weekly::PRACTICE_WEEKS).contains(&n)) {
        return Err("That week is not available for practice.".into());
    }
    let challenge = Weekly::preview(choice);
    let mut listing = world
        .get_resource::<MultiSiteManager>()
        .and_then(|sites| {
            sites
                .available_sites
                .iter()
                .find(|l| l.archetype == challenge.archetype)
        })
        .cloned()
        .ok_or("The weekly station is unavailable.")?;
    let data = world
        .get_resource::<GameDataAssets>()
        .ok_or("Station data is unavailable.")?;
    let cache = world
        .get_resource::<SiteTemplateCache>()
        .ok_or("Station layouts are unavailable.")?;
    let maps = world
        .get_resource::<Assets<TiledMapAsset>>()
        .ok_or("Station maps are unavailable.")?;
    if !data
        .tiled_maps
        .get(&challenge.archetype)
        .is_some_and(|id| maps.contains(id))
    {
        return Err("The weekly station map is still loading.".into());
    }

    let mut sites = MultiSiteManager::default();
    sites.rent_site(&listing, cache, maps, data)?;
    // Keep only this station in both rental menus. A second site could earn
    // off-manifest revenue or let the player skip a departure window.
    let site = sites
        .active_site_mut()
        .ok_or("No active challenge station.")?;
    challenge.equip(site)?;
    listing.grid_capacity_kva = site.grid_capacity_kva;
    listing.description = challenge.description.to_owned();
    sites.available_sites.push(listing);
    install(world, challenge, sites)
}

fn install(
    world: &mut World,
    challenge: Challenge,
    mut sites: MultiSiteManager,
) -> Result<(), String> {
    let site = sites
        .active_site_mut()
        .ok_or("No active challenge station.")?;
    let id = site.id;
    let operator = challenge.operator;
    let mut game = GameState::default();
    game.reset_with_cash(challenge.starting_cash as f32);
    game.first_technician_fault_injected = true;
    game.daily_history.current_day.site_id = Some(id);
    game.daily_history.current_day.starting_reputation = game.reputation;
    let mut run = Run::new(challenge, id);
    let mut environment = EnvironmentState::default();
    let mut carbon = CarbonCreditMarket::default();
    run.open(1, site, &mut environment, &mut carbon);

    let mut profile = world
        .get_resource::<PlayerProfile>()
        .cloned()
        .unwrap_or_else(PlayerProfile::new);
    profile.character = Some(operator);
    if profile.name.trim().is_empty() {
        profile.name = "Player".to_owned();
    }
    let mut tutorial = TutorialState::default();
    tutorial.complete();
    world.remove_resource::<crate::states::SetupStep>();
    world.insert_resource(crate::ui::RentCarouselState::default());
    world.insert_resource(BuildState {
        selected_tool: BuildTool::Select,
        ..default()
    });
    world.insert_resource(FleetContractManager::default());
    world.insert_resource(GameClock::default());
    world.insert_resource(game);
    world.insert_resource(sites);
    world.insert_resource(profile);
    world.insert_resource(tutorial);
    world.insert_resource(environment);
    world.insert_resource(carbon);
    if let Some(mut time) = world.get_resource_mut::<Time<Virtual>>() {
        let previous = time.max_delta();
        run.previous_max_delta = Some(previous);
        time.set_max_delta(previous.min(MAX_CHALLENGE_STEP));
    }
    world.insert_resource(Weekly(Some(run)));
    Ok(())
}

pub fn leave(world: &mut World) {
    if let Some(previous) = world
        .get_resource::<Weekly>()
        .and_then(|week| week.0.as_ref()?.previous_max_delta)
        && let Some(mut time) = world.get_resource_mut::<Time<Virtual>>()
    {
        time.set_max_delta(previous);
    }
    world.insert_resource(Weekly::default());
}

/// Save tests can launch a real challenge without a renderer or wall-clock
/// dependency. None is an abandoned first shift, Some is a third-day report.
#[cfg(test)]
pub(crate) fn fixture(world: &mut World, challenge: Challenge, score: Option<WeeklyScore>) {
    let mut sites = MultiSiteManager::default();
    let site = tests::station(&challenge);
    sites.viewed_site_id = Some(site.id);
    sites.owned_sites.insert(site.id, site);
    install(world, challenge, sites).unwrap();
    let Some(score) = score else { return };
    let mut weekly = world.remove_resource::<Weekly>().unwrap();
    let run = weekly.0.as_mut().unwrap();
    assert!(score.served <= run.challenge.target);
    let mut records = world.resource_mut::<WeeklyRecords>();
    for day in 1..=DAYS {
        run.day = day;
        run.score.served = score.served;
        let profit = if day == DAYS { score.profit } else { 0. };
        if run.close(day, profit, &records) {
            records.best.insert(run.challenge.monday, run.score);
        }
    }
    world.insert_resource(weekly);
}

fn next_shift(
    mut weekly: ResMut<Weekly>,
    clock: Res<GameClock>,
    mut sites: ResMut<MultiSiteManager>,
    mut environment: ResMut<EnvironmentState>,
    mut carbon: ResMut<CarbonCreditMarket>,
    mut fleet: ResMut<FleetContractManager>,
) {
    let Some(run) = &mut weekly.0 else { return };
    // on_enter_playing populates the ordinary commercial fleet catalogue.
    fleet.available.clear();
    if let Some(site) = sites.get_site_mut(run.site) {
        run.open(clock.day, site, &mut environment, &mut carbon);
    }
}

fn commission_chargers(
    weekly: Res<Weekly>,
    sites: Res<MultiSiteManager>,
    mut chargers: Query<(&mut Charger, &BelongsToSite), Added<Charger>>,
) {
    let Some(run) = &weekly.0 else { return };
    let Some(site) = sites.get_site(run.site) else {
        return;
    };
    for (mut charger, owner) in &mut chargers {
        if owner.site_id != run.site {
            continue;
        }
        // Random jams are off. Actual cable wear and repair costs still apply.
        charger.connector_jam_chance = 0.;
        charger.video_ad_enabled = charger.grid_position.is_some_and(|(x, y)| {
            site.grid
                .get_tile(x, y)
                .and_then(|tile| tile.charger_type)
                .is_some_and(|kind| kind.has_built_in_video_ads())
                && run.challenge.ad_bid(x, y)
                    < site.service_strategy.advertiser_interest_probability()
        });
    }
}

/// Payment is emitted by the shared charging system only after a successful
/// full charge. A forced departure, an angry driver, or partial power at
/// midnight cannot qualify, even if the meter shows some delivered energy.
fn count_departures(
    mut weekly: ResMut<Weekly>,
    clock: Res<GameClock>,
    mut payments: MessageReader<ChargingCompleteEvent>,
    drivers: Query<(&Driver, &BelongsToSite)>,
) {
    let wave = WAVES.partition_point(|w| clock.game_time > w.cutoff());
    if weekly.0.as_ref().is_none_or(|run| {
        clock.day != run.day || run.closed == run.day || (run.wave == wave && payments.is_empty())
    }) {
        return;
    }
    let Some(run) = &mut weekly.0 else { return };
    run.wave = wave;
    for payment in payments.read() {
        let Ok((driver, owner)) = drivers.get(payment.driver_entity) else {
            continue;
        };
        if owner.site_id != run.site {
            continue;
        }
        if let Some(visit) = run.departures.iter_mut().find(|v| v.id == driver.id)
            && visit.accept(clock.game_time, payment.energy_delivered)
        {
            run.score.served += 1;
        }
    }
}

/// Ordered after the common day report and before rendering either summary.
pub fn settle(
    weekly: Option<ResMut<Weekly>>,
    records: Option<ResMut<WeeklyRecords>>,
    report: Option<ResMut<DayEndReport>>,
) {
    let (Some(mut weekly), Some(mut records), Some(mut report)) = (weekly, records, report) else {
        return;
    };
    let Some(run) = &mut weekly.0 else { return };
    // Keep the persistent resource unchanged on practice days, incomplete
    // rounds and non-improving retries. Its change triggers the storage write.
    if run.close(report.day, report.operating_profit, &records) {
        records.best.insert(run.challenge.monday, run.score);
    }
    if run.closed == DAYS {
        report.pro_tip_text = run.replay_tip();
    }
}
