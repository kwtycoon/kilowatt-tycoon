//! The game's portable company host. Network owns each physical world and
//! clock. Game rules own purchases, the company ledger and the operators.
//! A host calls these methods without starting a view, a timer or I/O.
use crate::{
    resources::*,
    systems::{
        build_input::transaction,
        garage::{Kit, Wiring},
    },
};
use kwt_engine::{charger::Charger, headless::StationSite, power::Transformer, site::SiteId};
use kwt_server::{
    ChargerId, Command, CommandOutcome, CommandStatus, Config, HZ, Input, Network, NetworkId,
    Operation, Outlet, Station,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

mod accounts;
mod activity;
pub use activity::{Activity, Fact, HISTORY};
mod hero;
mod service;
#[cfg(test)]
mod tests;
pub use self::hero::{Hero, Order};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameCommand {
    pub network_id: NetworkId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charger_id: Option<ChargerId>,
    pub site: u32,
    pub installation: u64,
    pub action: Action,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Build {
        tool: BuildTool,
        tile: (i32, i32),
        kit: Kit,
    },
    Upgrade {
        id: UpgradeId,
    },
    Strategy {
        control: StrategyControl,
        decrease: bool,
    },
    PowerOffer {
        sequence: u64,
    },
    Traffic,
    Hero {
        order: Order,
    },
    Operate {
        input: Input,
    },
    Dispatch {
        outlet: usize,
        incident: u64,
    },
    Reboot {
        outlet: usize,
        incident: Option<u64>,
    },
    CableProtection {
        outlet: usize,
        enabled: bool,
    },
}

impl GameCommand {
    /// The HUD may use a local array index for selection. The intent that
    /// leaves the tab always names the installation displayed at that index.
    pub fn bind(
        network_id: NetworkId,
        site: u32,
        installation: u64,
        outlets: &[Outlet],
        action: Action,
    ) -> Result<Self, &'static str> {
        let charger_id = action.charger_id(outlets)?;
        if charger_id.is_some_and(|id| id.location != SiteId(site)) {
            return Err("wrong station");
        }
        Ok(Self {
            network_id,
            site,
            installation,
            charger_id,
            action,
        })
    }
}

impl Action {
    fn charger_id(&self, outlets: &[Outlet]) -> Result<Option<ChargerId>, &'static str> {
        let i = match *self {
            Action::Dispatch { outlet, .. }
            | Action::Reboot { outlet, .. }
            | Action::CableProtection { outlet, .. }
            | Action::Hero {
                order:
                    Order::Guard { outlet } | Order::Cart { outlet } | Order::Repair { outlet, .. },
            }
            | Action::Operate {
                input:
                    Input::Admission { outlet, .. }
                    | Input::Availability { outlet, .. }
                    | Input::Stop { outlet, .. }
                    | Input::Limit { outlet, .. },
            } => outlet,
            _ => return Ok(None),
        };
        Ok(Some(outlets.get(i).ok_or("unknown outlet")?.charger_id))
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CompanyFrame {
    #[serde(default)]
    pub activity: Vec<Activity>,
    pub game: GameState,
    pub achievements: AchievementState,
    pub day: u32,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(bound(deserialize = "O: kwt_engine::charger::ServiceOperator"))]
pub struct Property<O = CharacterKind> {
    pub cabinets: Vec<Charger<O>>,
    pub upgrades: SiteUpgrades,
    pub strategy: ServiceStrategy,
    pub traffic: TrafficLevel,
    #[serde(default)]
    pub connector_demand: ConnectorDemand,
    #[serde(default)]
    pub radio: RfEnvironment,
    pub hero: Hero,
    pub cart: PartsCart,
    pub transformers: Vec<Transformer>,
    pub solar: SolarState,
    pub battery: BessState,
    pub meter: UtilityMeter,
    #[serde(default)]
    pub power_history: PowerHistory,
    #[serde(default)]
    pub grid_events: GridEventState,
    #[serde(default)]
    pub tariff: SiteEnergyConfig,
    #[serde(default)]
    pub utilization: f32,
    pub revenue: f32,
    pub sessions_today: i32,
    pub costs: [f32; 3],
}

#[derive(Serialize, Deserialize)]
struct Campaign {
    #[serde(default)]
    activity: activity::ActivityLog,
    version: u32,
    game: GameState,
    achievements: AchievementState,
    sites: MultiSiteManager,
    heroes: BTreeMap<u32, Hero>,
    day: u32,
    #[serde(default)]
    reporting: BTreeMap<u32, accounts::ReportingMeter>,
    journal: u64,
}

pub struct Company {
    network: Network,
    campaign: Campaign,
}

impl Company {
    pub const CHECKPOINT_VERSION: u32 = 2;
    /// The browser and host must use compatible snapshots and game commands.
    pub const INTERFACE_VERSION: u32 = 2;

    pub fn new(configs: Vec<Config>) -> Result<Self, String> {
        Self::with_id(NetworkId::default(), configs)
    }

    pub fn with_id(network_id: NetworkId, configs: Vec<Config>) -> Result<Self, String> {
        Self::from_network(Network::with_id(network_id, configs)?)
    }

    /// Anchor the shared network to the host's Unix millisecond clock.
    pub fn live(network_id: NetworkId, now_ms: i64, configs: Vec<Config>) -> Result<Self, String> {
        Self::from_network(Network::live(network_id, now_ms, configs)?)
    }

    pub fn with_epoch(
        network_id: NetworkId,
        epoch: chrono::DateTime<chrono::Utc>,
        configs: Vec<Config>,
    ) -> Result<Self, String> {
        Self::from_network(Network::with_epoch(network_id, epoch, configs)?)
    }

    fn from_network(mut network: Network) -> Result<Self, String> {
        let mut sites = MultiSiteManager::default();
        let mut heroes = BTreeMap::new();
        for (&id, station) in &mut network.sites {
            let source = station.site();
            let kind = if station.config.layout.parking_lot() {
                SiteArchetype::ParkingLot
            } else {
                SiteArchetype::GasStation
            };
            let mut site = SiteState::new(
                source.id,
                kind,
                source.name.clone(),
                source.capacity,
                source.popularity,
                source.challenge_level,
                (source.grid.width, source.grid.height),
            );
            site.grid = source.grid.clone();
            site.charger_count = source.pads.len();
            site.site_energy_config.clone_from(&source.tariff);
            site.grid_events.last_event_roll_time = station.config.start as f32;
            site.supply = SiteSupply::AcAndDc;
            site.service_strategy.pricing = source.pricing.clone();
            site.service_strategy.maintenance_investment = source.maintenance;
            site.service_strategy.sync_from_grid(&site.grid);
            let character = CharacterKind::all()[(id as usize - 1) % CharacterKind::all().len()];
            apply_strategy(station, &site, character);
            heroes.insert(id, Hero::new(character, &site));
            sites.owned_sites.insert(site.id, site);
        }
        let mut game = GameState::default();
        game.ledger.utc_dates = true;
        game.ledger.current_date = network.epoch().date_naive();
        for opening in &mut game.ledger.journal {
            opening.date = game.ledger.current_date;
        }
        game.daily_history.current_day.starting_reputation = game.reputation;
        network.accounts = kwt_server::operations::Accounts::new(accounts::balance(&game));
        let reporting = network
            .sites
            .keys()
            .map(|&id| (id, accounts::ReportingMeter::default()))
            .collect();
        Ok(Self {
            network,
            campaign: Campaign {
                activity: Default::default(),
                version: Self::CHECKPOINT_VERSION,
                sites,
                heroes,
                game,
                achievements: AchievementState::default(),
                day: 1,
                reporting,
                journal: 0,
            },
        })
    }

    pub fn tick(&self) -> u64 {
        self.network.tick
    }

    /// Read the company ledger and campaign totals without mutating the simulation.
    pub fn game(&self) -> &GameState {
        &self.campaign.game
    }

    pub fn network(&self) -> &Network {
        &self.network
    }

    pub fn clock(&self) -> kwt_server::NetworkClock {
        self.network.clock()
    }

    pub fn ticks_due(&self, now_ms: i64) -> u64 {
        self.network.ticks_due(now_ms)
    }

    /// Only the host owns timezone rules. The game cannot change the clock.
    pub fn set_utc_offset(&mut self, site: u32, offset_seconds: i32) -> Result<(), String> {
        self.network.set_utc_offset(site, offset_seconds)
    }

    /// Trusted operational commands use the same network as player actions.
    pub fn execute(&mut self, command: &Command) -> CommandOutcome {
        let result = self.apply_checked(command);
        self.network.outcome(result)
    }

    pub fn apply(&mut self, command: &Command) -> Result<(), &'static str> {
        self.apply_checked(command).map(|_| ())
    }

    fn apply_checked(&mut self, command: &Command) -> Result<CommandStatus, &'static str> {
        let result = self.network.apply_checked(command)?;
        if let Command::Dispatch {
            id,
            window: Some(_),
            ..
        } = command
            && let Some(job) = self.network.calendar.orders.get(id)
        {
            self.quote_repair(job.site, job.incident);
        }
        self.capture_activity();
        let location = match command {
            Command::Site {
                site,
                input: Input::Price { .. },
            } => SiteId(*site),
            Command::Operate {
                operation: Operation::SetTariff { location, .. },
                ..
            } => *location,
            _ => return Ok(result),
        };
        if let Some(lot) = self.campaign.sites.get_site_mut(location) {
            lot.service_strategy
                .pricing
                .clone_from(&self.network.sites[&location.0].site().pricing);
        }
        Ok(result)
    }

    /// Decode only a player's game actions. The host checks the connection
    /// grant first. The game must still verify targets and eligibility.
    pub fn execute_json(&mut self, json: &str) -> Result<CommandOutcome, String> {
        let command = serde_json::from_str(json)
            .and_then(serde_json::from_value)
            .map_err(|e| e.to_string())?;
        Ok(self.execute_game(&command))
    }

    pub fn apply_json(&mut self, json: &str) -> Result<(), String> {
        self.execute_json(json)?.reason.map_or(Ok(()), Err)
    }

    pub fn execute_game(&mut self, command: &GameCommand) -> CommandOutcome {
        let result = self.play_checked(command);
        if result.is_ok() {
            self.capture_activity();
        }
        self.network.outcome(result)
    }

    pub fn play(&mut self, command: &GameCommand) -> Result<(), &'static str> {
        self.play_checked(command)?;
        self.capture_activity();
        Ok(())
    }

    fn play_checked(&mut self, command: &GameCommand) -> Result<CommandStatus, &'static str> {
        if self.network.id() != &command.network_id {
            return Err("wrong network");
        }
        let id = command.site;
        let station = self.network.sites.get(&id).ok_or("unknown site")?;
        if station.site().installation != command.installation
            || command.action.charger_id(&station.observations().outlets)? != command.charger_id
        {
            return Err("station equipment changed");
        }
        let state = &mut self.campaign;
        let site = state.sites.get_site_mut(SiteId(id)).ok_or("unknown site")?;
        let hero = state.heroes.get_mut(&id).ok_or("missing operator")?;
        match &command.action {
            Action::Build { tool, tile, kit } => {
                if kit.finish > 2
                    || (tool.charger_model().is_some()
                        && !Wiring::choices(*tool).contains(&kit.wiring))
                    || !site.grid.is_valid(tile.0, tile.1)
                {
                    return Err("invalid build selection");
                }
                // Stage both sides of the transaction. A customer can still
                // be approaching a cabinet that looked idle on the client.
                let mut lot = site.clone();
                lot.grid = station.site().grid.clone();
                let mut ledger = state.game.clone();
                let damage = |e| {
                    station
                        .world()
                        .get::<Transformer>(e)
                        .map_or((false, false), |t| (t.on_fire || t.destroyed, t.destroyed))
                };
                if !transaction::transact(*tool, &mut ledger, &mut lot, *kit, *tile, damage) {
                    return Err("unavailable placement or insufficient funds");
                }
                self.network.refit(id, lot.grid.clone())?;
                let station = &self.network.sites[&id];
                lot.grid = station.site().grid.clone();
                hero.check_target(station);
                lot.charger_count = station.site().pads.len();
                for purchase in lot.pending_charger_kits.drain(..) {
                    let station = self.network.sites.get_mut(&id).unwrap();
                    let i = station
                        .site()
                        .pads
                        .iter()
                        .position(|p| *p == purchase.pad)
                        .ok_or("missing purchased pad")?;
                    let entity = station.entity(i)?;
                    let advertising = lot.pending_video_ad_chargers.remove(&purchase.pad) && {
                        use rand::{Rng, SeedableRng};
                        // Each installation gets one reproducible fill decision.
                        let seed = station.config.seed
                            ^ (u64::from(id) << 32)
                            ^ station.site().installation;
                        rand::rngs::StdRng::seed_from_u64(seed).random::<f32>()
                            < lot.service_strategy.advertiser_interest_probability()
                    };
                    let charger = station.observations().outlets[i].charger_id;
                    {
                        let mut unit = station
                            .world_mut()
                            .get_mut::<Charger>(entity)
                            .ok_or("missing purchased charger")?;
                        unit.video_ad_enabled = advertising;
                        purchase.kit.install(&mut unit);
                    }
                    // A join or checkpoint may follow this command immediately.
                    self.network.refresh_charger(charger)?;
                }
                lot.pending_video_ad_chargers.clear();
                lot.service_strategy.sync_from_grid(&lot.grid);
                *site = lot;
                state.game = ledger;
            }
            Action::Upgrade { id } => {
                site.site_upgrades
                    .try_purchase(*id, &mut state.game)
                    .map_err(|_| "upgrade unavailable")?;
            }
            Action::Strategy { control, decrease } => {
                let previous = site.service_strategy.pricing.clone();
                control.adjust(site, *decrease)?;
                if previous != site.service_strategy.pricing {
                    let change = Command::Operate {
                        network_id: command.network_id.clone(),
                        operation: Operation::SetTariff {
                            location: SiteId(id),
                            tariff: site.service_strategy.pricing.clone(),
                        },
                    };
                    if let Err(reason) = self.network.apply(&change) {
                        site.service_strategy.pricing = previous;
                        return Err(reason);
                    }
                }
            }
            Action::PowerOffer { sequence } => {
                let offer = state.activity.offer(*sequence, station)?;
                offer.apply(site)?;
                state.activity.record(
                    &self.network,
                    Some(id),
                    state.day,
                    Fact::PowerApplied {
                        sequence: *sequence,
                        offer,
                    },
                );
            }
            Action::Traffic => {
                let level = station.config.traffic_level.next();
                self.network
                    .sites
                    .get_mut(&id)
                    .unwrap()
                    .config
                    .traffic_level = level;
            }
            Action::Hero { order } => hero.order(station, site, order)?,
            Action::Operate { input } => {
                let operation =
                    Operation::bind(SiteId(id), &station.observations().outlets, input)?;
                return self.network.apply_checked(&Command::Operate {
                    network_id: command.network_id.clone(),
                    operation,
                });
            }
            Action::CableProtection { outlet, enabled } => {
                let unit = station.entity(*outlet)?;
                let mut c = self
                    .network
                    .sites
                    .get_mut(&id)
                    .unwrap()
                    .world_mut()
                    .get_mut::<Charger>(unit)
                    .ok_or("station equipment changed")?;
                if c.anti_theft_cable != *enabled
                    && !crate::systems::charger::toggle_cable_protection(&mut c, &mut state.game)
                {
                    return Err("insufficient funds");
                }
            }
            Action::Reboot { outlet, incident } => {
                if station.incident(*outlet) != *incident {
                    return Err("incident changed");
                }
                let unit = station.entity(*outlet)?;
                if !station
                    .world()
                    .get::<Charger>(unit)
                    .and_then(|c| c.current_fault)
                    .is_some_and(|f| !f.requires_technician())
                {
                    return Err("not a remote fault");
                }
                self.network.apply(&Command::Operate {
                    network_id: command.network_id.clone(),
                    operation: Operation::Reset {
                        charger: command.charger_id.ok_or("missing charger")?,
                    },
                })?;
                state.game.record_reputation(ReputationSource::Repair);
            }
            Action::Dispatch { incident, .. } => {
                return self.dispatch_checked(
                    command.charger_id.ok_or("missing charger")?,
                    *incident,
                    1,
                );
            }
        }
        let station = self.network.sites.get_mut(&id).unwrap();
        apply_strategy(station, site, hero.kind);
        if matches!(
            command.action,
            Action::Upgrade {
                id: UpgradeId::OemDetect | UpgradeId::OemOptimize
            }
        ) {
            self.inspect_upgrade(id);
        }
        self.record_setting(command);
        self.account();
        self.unlock();
        Ok(CommandStatus::Applied)
    }

    pub fn configure_scenario(&mut self, plan: kwt_server::Scenario) -> Result<(), String> {
        self.network.configure_scenario(plan)
    }

    pub fn dispatch_repair(
        &mut self,
        charger: ChargerId,
        incident: u64,
        priority: u8,
    ) -> CommandOutcome {
        let result = self.dispatch_checked(charger, incident, priority);
        if result.is_ok() {
            self.capture_activity();
        }
        self.network.outcome(result)
    }

    fn dispatch_checked(
        &mut self,
        charger: ChargerId,
        incident: u64,
        priority: u8,
    ) -> Result<CommandStatus, &'static str> {
        let status = self.network.dispatch_repair(charger, incident, priority)?;
        self.quote_repair(charger.location.0, incident);
        self.campaign.game.record_dispatch();
        self.account();
        self.unlock();
        Ok(status)
    }

    pub fn step(&mut self) {
        self.prepare_power();
        self.network.step();
        let state = &mut self.campaign;
        for (&id, hero) in &mut state.heroes {
            let Some(site) = state.sites.get_site_mut(SiteId(id)) else {
                continue;
            };
            let Some(station) = self.network.sites.get_mut(&id) else {
                continue;
            };
            if let Some(charger) = hero.advance(station, site, &mut state.game) {
                self.network
                    .refresh_charger(charger)
                    .expect("just repaired installed charger");
            }
            site.site_upgrades.tick_demand_boost(1. / HZ as f32);
        }
        self.automatic_service();
        self.settle();
        self.record_demand();
        self.capture_activity();
    }

    pub fn snapshot_for(&mut self, include: impl Fn(u32) -> bool) -> Value {
        let snapshot = self.network.snapshot_for(include);
        self.with_company(snapshot)
    }

    pub fn snapshot_since(
        &mut self,
        after: u64,
        include: impl Fn(u32) -> bool,
    ) -> Result<Value, kwt_server::CursorError> {
        let snapshot = self.network.snapshot_since(after, include)?;
        Ok(self.with_company(snapshot))
    }

    fn with_company(&self, mut snapshot: Value) -> Value {
        let state = &self.campaign;
        snapshot["interface_version"] = json!(Self::INTERFACE_VERSION);
        // A site-filtered view must not disclose another site's work orders.
        let visible = |id: u32| {
            snapshot["sites"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["id"].as_u64() == Some(id.into()))
        };
        if snapshot["sites"].as_array().unwrap().len() != self.network.sites.len() {
            let mut calendar = self.network.calendar.clone();
            calendar.orders.retain(|_, job| visible(job.site));
            calendar.active = calendar
                .active
                .filter(|id| calendar.orders.contains_key(id));
            calendar.location = calendar.location.filter(|&id| visible(id));
            snapshot["calendar"] = json!(calendar);
        }
        snapshot["company"] = json!({
            "game": state.game,
            "achievements": state.achievements,
            "activity": state.activity.visible(snapshot["sites"].as_array().unwrap()).collect::<Vec<_>>(),
            "day": state.day,
        });
        for entry in snapshot["sites"].as_array_mut().unwrap() {
            let id = entry["id"].as_u64().unwrap() as u32;
            let station = &self.network.sites[&id];
            let site = &state.sites.owned_sites[&SiteId(id)];
            let physical = station.site();
            let transformers = physical
                .grid
                .transformers
                .iter()
                .filter_map(|p| station.world().get::<Transformer>(p.entity?).cloned())
                .collect();
            let cabinets = (0..physical.pads.len())
                .filter_map(|i| {
                    station
                        .world()
                        .get::<Charger>(station.entity(i).ok()?)
                        .cloned()
                })
                .collect();
            entry["property"] = json!(Property::<()> {
                cabinets,
                upgrades: site.site_upgrades.clone(),
                strategy: site.service_strategy.clone(),
                traffic: station.config.traffic_level,
                connector_demand: physical.connector_demand.clone(),
                radio: physical.radio.clone(),
                hero: state.heroes[&id].clone(),
                cart: site.parts_cart,
                transformers,
                solar: physical.solar.clone(),
                battery: physical.battery.clone(),
                meter: physical.meter.readings(),
                power_history: site.power_history.clone(),
                grid_events: site.grid_events.clone(),
                tariff: physical.tariff.clone(),
                utilization: physical.utilization,
                revenue: site.total_revenue,
                sessions_today: site.sessions_today,
                costs: [
                    site.pending_maintenance,
                    site.pending_amenity,
                    site.pending_warranty
                ],
            });
        }
        snapshot
    }

    pub fn checkpoint(&mut self) -> Result<String, String> {
        let campaign = serde_json::to_value(&self.campaign).map_err(|e| e.to_string())?;
        self.network.checkpoint_with(Some(campaign))
    }

    pub fn restore(checkpoint: &str) -> Result<Self, String> {
        let (network, data) = Network::restore_with(checkpoint)?;
        let mut campaign: Campaign = serde_json::from_value(data.ok_or("missing game company")?)
            .map_err(|e| format!("invalid company: {e}"))?;
        let legacy = campaign.version == 1;
        if (campaign.version != Self::CHECKPOINT_VERSION && !legacy)
            || campaign.sites.owned_sites.len() != network.sites.len()
            || !campaign.heroes.keys().eq(network.sites.keys())
            || accounts::balance(&campaign.game) != network.accounts.cash_cents
            || !campaign.activity.valid(&network)
            || !campaign.game.ledger.is_balanced()
        {
            return Err("incompatible game company".into());
        }
        for (&id, station) in &network.sites {
            let site = campaign
                .sites
                .get_site_mut(SiteId(id))
                .ok_or("missing station")?;
            if site.id.0 != id
                || site.grid.revision != station.site().grid.revision
                || !site.power_history.valid()
                || site.service_strategy.pricing != station.site().pricing
            {
                return Err("incompatible company lot".into());
            }
            site.grid = station.site().grid.clone();
            campaign.heroes.get_mut(&id).unwrap().restore(station)?;
        }
        let mut company = Self { network, campaign };
        if legacy {
            company.migrate_reporting();
            company.campaign.activity.baseline(&company.network);
        }
        company.validate_reporting()?;
        Ok(company)
    }
}

fn repair_policy(lot: &SiteState, operator: CharacterKind) -> kwt_engine::technician::RepairPolicy {
    crate::systems::technician::policy(
        Some(lot),
        &PlayerProfile {
            character: Some(operator),
            ..Default::default()
        },
    )
}

fn apply_strategy(station: &mut Station, lot: &SiteState, operator: CharacterKind) {
    let mut site = station.world_mut().resource_mut::<StationSite>();
    let strategy = &lot.service_strategy;
    site.policy.repair = repair_policy(lot, operator);
    site.policy.demand_charge_multiplier = operator.demand_charge_multiplier();
    site.policy.power_density = strategy.target_power_density;
    site.maintenance = strategy.maintenance_investment;
    site.battery.mode = lot.bess_state.mode;
    site.battery.peak_shave_threshold = lot.bess_state.peak_shave_threshold;
    site.solar_policy = strategy.solar_export_policy;
    site.shed_load = lot.site_upgrades.has_smart_load_shedding();
    let tier = lot.site_upgrades.oem_tier;
    site.monitoring.delay_secs = tier.detection_delay_secs();
    site.monitoring.remote_recovery = tier
        .has_auto_remediation()
        .then(|| tier.reliability_recovery_multiplier());
}
