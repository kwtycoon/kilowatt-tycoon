//! The solo game's OpenADR log. `kwt-openadr` decides what the utility and
//! each site say. This collects the readings and keeps the rows for F2.
use std::collections::HashMap;

use bevy::prelude::*;
use chrono::{DateTime, Duration, NaiveTime, Utc};
use kwt_openadr::{
    publish::{self, Battery, GridEvent, Live, Meter, Row, Sample, Site},
    wire::event::EventType,
};

use crate::components::{hacker::HackerAttackType, power::Transformer};
use crate::events::{HackerAttackEvent, HackerDetectedEvent};
use crate::resources::{
    EnergyInterval, GameClock, GridEventType, MultiSiteManager, SiteId, SiteState,
    site_energy::CarbonCreditMarket,
};
use crate::states::AppState;

const MAX_LOG: usize = 2_000;

#[derive(Debug, Clone, serde::Serialize)]
pub struct OpenAdrLogEntry {
    pub timestamp: String,
    /// "grid-site-1", "solar-site-1", "bess-site-1" or the utility itself.
    pub ven_id: String,
    pub message_type: &'static str,
    pub action: &'static str,
    pub msg: String,
}

#[derive(Resource)]
pub struct OpenAdrMessageQueue {
    /// The UTC time of game second zero.
    pub sim_start: DateTime<Utc>,
    pub event_log: Vec<OpenAdrLogEntry>,
    /// Rows already dropped from the front of the log.
    drained: usize,
    #[cfg(target_arch = "wasm32")]
    pushed: usize,
    started: bool,
    sites: HashMap<SiteId, Site>,
}

impl Default for OpenAdrMessageQueue {
    fn default() -> Self {
        Self {
            sim_start: Utc::now().date_naive().and_time(NaiveTime::MIN).and_utc(),
            event_log: Vec::new(),
            drained: 0,
            #[cfg(target_arch = "wasm32")]
            pushed: 0,
            started: false,
            sites: HashMap::new(),
        }
    }
}

impl OpenAdrMessageQueue {
    fn time(&self, clock: &GameClock) -> DateTime<Utc> {
        self.sim_start + Duration::seconds(clock.total_game_time as i64)
    }
    fn log(&mut self, time: DateTime<Utc>, rows: impl IntoIterator<Item = Row>) {
        let rows = rows.into_iter().map(|row| OpenAdrLogEntry {
            timestamp: time.to_rfc3339(),
            ven_id: row.party,
            message_type: row.message.kind(),
            action: row.action,
            msg: serde_json::to_string(&row.message).unwrap_or_default(),
        });
        self.event_log.extend(rows);
        let excess = self.event_log.len().saturating_sub(MAX_LOG);
        self.event_log.drain(..excess);
        self.drained += excess;
    }
}

pub struct OpenAdrPlugin;

impl Plugin for OpenAdrPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OpenAdrMessageQueue>()
            .add_systems(OnEnter(AppState::Loading), reset)
            // The clock, dispatch and utility meter are done by then, so all
            // reports of a site describe the same completed interval.
            .add_systems(
                Update,
                (openadr_system, openadr_attack_system)
                    .chain()
                    .after(crate::systems::GameSystemSet::UtilityBilling)
                    .run_if(in_state(AppState::Playing)),
            );
        #[cfg(target_arch = "wasm32")]
        app.add_systems(PostUpdate, feed);
    }
}

/// Start a fresh log on a new game, keeping history across days and pauses.
fn reset(mut queue: ResMut<OpenAdrMessageQueue>) {
    *queue = default();
}

#[cfg(target_arch = "wasm32")]
fn feed(mut queue: ResMut<OpenAdrMessageQueue>) {
    let queue = &mut *queue;
    crate::protocol_feed::publish(
        "__kwtycoon_openadr_feed",
        &queue.event_log,
        queue.drained,
        &mut queue.pushed,
    );
}

pub fn openadr_system(
    sites: Res<MultiSiteManager>,
    transformers: Query<&Transformer>,
    market: Res<CarbonCreditMarket>,
    clock: Res<GameClock>,
    mut queue: ResMut<OpenAdrMessageQueue>,
) {
    if !queue.started {
        queue.started = true;
        let start = queue.sim_start;
        queue.log(start, [publish::program(start)]);
    }
    let time = queue.time(&clock);
    for (&id, site) in &sites.owned_sites {
        let battery = &site.bess_state;
        let sample = Sample {
            time,
            seconds: clock.total_game_time,
            solar_peak_kw: site.solar_state.installed_kw_peak,
            solar_generated_kwh: site.solar_state.total_generated_kwh,
            battery: (battery.capacity_kwh > 0.).then(|| Battery {
                capacity_kwh: battery.capacity_kwh,
                max_charge_kw: battery.max_charge_kw,
                max_discharge_kw: battery.max_discharge_kw,
                soc_percent: battery.soc_percent(),
                mode: battery.mode.display_name(),
            }),
            // The dearer the credits, the dirtier the grid: 200 to 800 g/kWh.
            carbon_intensity: market.rate_per_kwh() * 4000.,
            live: (sites.viewed_site_id == Some(id)).then(|| {
                let banks = transformers.iter().filter(|t| t.site_id == id);
                live(site, &clock, banks)
            }),
        };
        let rows = queue
            .sites
            .entry(id)
            .or_insert_with(|| Site::new(id.0))
            .publish(&sample);
        queue.log(time, rows);
    }
}

fn live<'a>(
    site: &'a SiteState,
    clock: &GameClock,
    banks: impl Iterator<Item = &'a Transformer> + Clone,
) -> Live<'a> {
    let reading = site.utility_meter.latest(clock.total_game_time);
    Live {
        retail_price: site.customer_price(clock.game_time),
        pricing: site.service_strategy.pricing.mode.display_name(),
        grid_event: site.grid_events.active_event.map(|event| GridEvent {
            name: event.name(),
            alert: alert_type(event),
            export_price: site.site_energy_config.current_export_rate(clock.game_time)
                * event.export_multiplier(),
            announced: site.challenge_level >= 2,
        }),
        transformer_fire: banks.clone().any(|t| t.on_fire),
        transformer_outage: site.grid.transformer_outage()
            || banks.clone().any(|t| t.on_fire || t.destroyed),
        service_kva: site.dispatch_limit_kva(),
        meter: reading
            .filter(|_| !clock.energy_closed())
            .map(|reading| meter(site, &reading)),
    }
}

fn meter<'a>(site: &SiteState, reading: &EnergyInterval) -> Meter<'a> {
    let grid = &reading.grid;
    let total = &site.utility_meter;
    let tariff = &site.site_energy_config;
    Meter {
        seconds: reading.seconds,
        import_kw: grid.current_kw,
        import_kva: grid.current_kva,
        limit_kva: reading.limit_kva,
        export_kw: grid.export_kw,
        gross_load_kw: grid.gross_load_kw,
        vehicle_kw: grid.vehicle_kw,
        service_kw: grid.service_kw,
        cabinet_loss_kw: grid.cabinet_loss_kw(),
        solar_kw: grid.solar_kw,
        solar_export_kw: grid.solar_export_kw(),
        curtailed_kw: grid.curtailed_kw(),
        battery_kw: grid.bess_kw,
        battery_export_kw: grid.battery_export_kw(),
        storage_loss_kw: reading.storage_loss_kw,
        imported_kwh: total.total_imported_kwh(),
        exported_kwh: total.total_exported_kwh,
        peak_demand_kw: total.peak_demand_kw,
        import_rate: reading.import_rate,
        export_rate: reading.export_rate,
        tariff_period: tariff.current_tou_period(reading.end).display_name(),
        buy_price: tariff.current_rate(reading.end) * reading.import_multiplier,
        sell_price: tariff.current_export_rate(reading.end) * reading.export_multiplier,
    }
}

fn alert_type(event: GridEventType) -> EventType {
    use GridEventType::*;
    match event {
        RecordDemand | GeneratorTrip | UnexpectedPlantOutage | Brownout => {
            EventType::AlertGridEmergency
        }
        TransmissionConstraint | GridCongestion => EventType::AlertPossibleOutage,
        HeatEmergency => EventType::AlertOther,
        RenewableShortfall => EventType::AlertFlexAlert,
    }
}

/// The game labels its attacks in the same log, so they can be matched with
/// their effect. A cut cable shows up as a charger fault instead.
fn openadr_attack_system(
    mut queue: ResMut<OpenAdrMessageQueue>,
    clock: Res<GameClock>,
    mut attacks: MessageReader<HackerAttackEvent>,
    mut detections: MessageReader<HackerDetectedEvent>,
) {
    use HackerAttackType::*;
    let time = queue.time(&clock);
    let mut add = |site: SiteId, action, name, priority, kind, reason| {
        let message = publish::alert(time, site.0, name, priority, kind, reason);
        let party = "kilowatt-vtn".into();
        queue.log(
            time,
            [Row {
                party,
                action,
                message,
            }],
        );
    };
    for event in attacks.read() {
        let (action, kind, reason) = match event.attack_type {
            CableCut => continue,
            TransformerOverload => (
                "CyberAttack: TransformerOverload",
                EventType::AlertGridEmergency,
                "TransformerOverload",
            ),
            PriceSlash => (
                "CyberAttack: PriceManipulation",
                EventType::AlertOther,
                "PriceManipulation",
            ),
        };
        add(event.site_id, action, action, 1, kind, reason);
    }
    for event in detections.read().filter(|e| e.auto_blocked) {
        let reason = match event.attack_type {
            CableCut => continue,
            TransformerOverload => "TransformerOverload",
            PriceSlash => "PriceManipulation",
        };
        add(
            event.site_id,
            "CyberAttackMitigated",
            "CyberAttack: Mitigated by Agentic SOC",
            2,
            EventType::AlertOther,
            reason,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::SiteArchetype;
    use crate::systems::GameSystemSet;

    #[test]
    fn solar_battery_and_grid_report_the_same_completed_tick() {
        let id = SiteId(1);
        let mut sites = MultiSiteManager::default();
        let site = SiteState::new(
            id,
            SiteArchetype::ParkingLot,
            "Test".into(),
            500.,
            1.,
            1,
            (16, 13),
        );
        sites.owned_sites.insert(id, site);
        sites.viewed_site_id = Some(id);

        let mut app = App::new();
        app.insert_resource(State::new(AppState::Playing))
            .insert_resource(sites)
            .init_resource::<CarbonCreditMarket>()
            .init_resource::<GameClock>()
            .add_message::<HackerAttackEvent>()
            .add_message::<HackerDetectedEvent>()
            .add_plugins(OpenAdrPlugin)
            .configure_sets(
                Update,
                (GameSystemSet::TimeUpdate, GameSystemSet::UtilityBilling).chain(),
            )
            .add_systems(
                Update,
                (
                    (|mut clock: ResMut<GameClock>| {
                        clock.total_game_time += publish::TELEMETRY_SECONDS;
                    })
                    .in_set(GameSystemSet::TimeUpdate),
                    (|mut sites: ResMut<MultiSiteManager>, clock: Res<GameClock>| {
                        let site = sites.active_site_mut().unwrap();
                        site.utility_meter.interval = Some(EnergyInterval {
                            timestamp: clock.total_game_time,
                            limit_kva: 500.,
                            import_multiplier: 1.,
                            export_multiplier: 1.,
                            ..default()
                        });
                        site.solar_state.installed_kw_peak = 40.;
                        site.bess_state.capacity_kwh = 200.;
                    })
                    .in_set(GameSystemSet::UtilityBilling),
                ),
            );
        for tick in 1..=2 {
            app.update();
            let log = app.world().resource::<OpenAdrMessageQueue>();
            let readings: Vec<_> = log
                .event_log
                .iter()
                .filter(|entry| entry.action.ends_with(" Telemetry"))
                .collect();
            assert_eq!(readings.len(), tick * 3);
            let batch = &readings[readings.len() - 3..];
            assert_eq!(batch[0].action, "Solar Telemetry");
            assert_eq!(batch[1].action, "BESS Telemetry");
            assert_eq!(batch[2].action, "Grid Telemetry");
            assert!(batch.iter().all(|e| e.timestamp == batch[0].timestamp));
        }
    }

    #[test]
    fn an_attack_is_logged_under_its_own_site() {
        let mut app = App::new();
        app.init_resource::<GameClock>()
            .init_resource::<OpenAdrMessageQueue>()
            .add_message::<HackerAttackEvent>()
            .add_message::<HackerDetectedEvent>()
            .add_systems(Update, openadr_attack_system);
        app.world_mut().write_message(HackerDetectedEvent {
            site_id: SiteId(2),
            attack_type: HackerAttackType::PriceSlash,
            auto_blocked: true,
        });
        app.update();
        let log = &app.world().resource::<OpenAdrMessageQueue>().event_log;
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].action, "CyberAttackMitigated");
        let msg: serde_json::Value = serde_json::from_str(&log[0].msg).unwrap();
        assert_eq!(msg["targets"], serde_json::json!(["site-2"]));
    }
}
