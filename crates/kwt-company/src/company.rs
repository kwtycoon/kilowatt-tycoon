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
mod construction;
pub use activity::{Activity, Fact, HISTORY};
mod hero;
mod service;
pub use service::{RackOffer, RackWork, RepairRefusal, ReturnVisit};
#[cfg(test)]
mod tests;
mod thermal;
pub use self::hero::{Hero, Order};

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameCommand {
    pub network_id: NetworkId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charger_id: Option<ChargerId>,
    pub site: u32,
    pub installation: u64,
    #[serde(deserialize_with = "decode_action")]
    pub action: Action,
}

// With serde_json's arbitrary_precision feature a fractional number can
// reach serde's internally tagged enum decoder as a map. Resolve the JSON
// number before matching Action and Input, including in nested player batches.
fn decode_action<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Action, D::Error> {
    serde_json::from_value(Value::deserialize(input)?).map_err(serde::de::Error::custom)
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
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
    /// Absolute, zero-based position on the setting's shared scale.
    SetStrategy {
        control: StrategyControl,
        step: u8,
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
    Retry {
        outlet: usize,
        visit: ReturnVisit,
    },
    ServiceRack {
        outlet: usize,
        offer: RackOffer,
    },
    Reboot {
        outlet: usize,
        fault_revision: u64,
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
            | Action::Retry { outlet, .. }
            | Action::ServiceRack { outlet, .. }
            | Action::Reboot { outlet, .. }
            | Action::CableProtection { outlet, .. }
            | Action::Hero {
                order:
                    Order::Guard { outlet }
                    | Order::Cart { outlet }
                    | Order::Repair { outlet, .. }
                    | Order::Restart { outlet },
            }
            | Action::Operate {
                input:
                    Input::Admission { outlet, .. }
                    | Input::Breaker { outlet, .. }
                    | Input::Availability { outlet, .. }
                    | Input::Stop { outlet, .. }
                    | Input::SetSuspended { outlet, .. }
                    | Input::Limit { outlet, .. },
            } => outlet,
            _ => return Ok(None),
        };
        Ok(Some(outlets.get(i).ok_or("unknown outlet")?.charger_id))
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CompanyFrame {
    /// Company total, independent of the viewer's site subscription.
    pub station_count: usize,
    pub activity: Vec<Activity>,
    pub game: GameState,
    pub achievements: AchievementState,
    pub day: u32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Property<O = CharacterKind> {
    pub cabinets: Vec<Charger<O>>,
    pub rack_offers: Vec<Option<RackOffer>>,
    pub return_visits: Vec<ReturnVisit>,
    /// Active incidents whose parts have already been paid for.
    pub prepaid_parts: Vec<u64>,
    pub upgrades: SiteUpgrades,
    pub strategy: ServiceStrategy,
    pub traffic: TrafficLevel,
    pub connector_demand: ConnectorDemand,
    pub radio: RfEnvironment,
    pub hero: Hero,
    pub cart: PartsCart,
    pub transformers: Vec<Transformer>,
    pub solar: SolarState,
    pub battery: BessState,
    pub meter: UtilityMeter,
    pub power_history: PowerHistory,
    pub grid_events: GridEventState,
    pub tariff: SiteEnergyConfig,
    pub utilization: f32,
    pub revenue: f32,
    pub sessions_today: i32,
    pub costs: [f32; 3],
}

#[derive(Serialize, Deserialize)]
struct Campaign {
    activity: activity::ActivityLog,
    fire_responses: Vec<thermal::Response>,
    version: u32,
    game: GameState,
    achievements: AchievementState,
    sites: MultiSiteManager,
    heroes: BTreeMap<u32, Hero>,
    day: u32,
    reporting: BTreeMap<u32, accounts::ReportingMeter>,
    journal: u64,
}

pub struct Company {
    network: Network,
    campaign: Campaign,
}

impl Company {
    pub const CHECKPOINT_VERSION: u32 = 4;
    /// The browser and host must use compatible snapshots and game commands.
    pub const INTERFACE_VERSION: u32 = 12;

    /// The shared command and snapshot contract. Layout revisions identify the
    /// bundled plans, independently of the campaign and protocol save formats.
    pub fn compatibility() -> Result<Value, String> {
        use kwt_engine::headless::{Layout, Maps};

        let mut layouts = BTreeMap::new();
        for layout in Layout::ALL {
            layouts.insert(
                format!("{layout:?}"),
                layout.installed(Maps::Bundled)?.revision,
            );
        }
        Ok(json!({
            "game": env!("CARGO_PKG_VERSION"),
            "interface": Self::INTERFACE_VERSION,
            "tick_hz": HZ,
            "layout_revisions": layouts,
        }))
    }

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
                fire_responses: Vec::new(),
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
        self.network.command_outcome(command, result)
    }

    pub fn apply(&mut self, command: &Command) -> Result<(), &'static str> {
        self.apply_checked(command).map(|_| ())
    }

    fn apply_checked(&mut self, command: &Command) -> Result<CommandStatus, &'static str> {
        if let Command::Dispatch {
            id,
            window: Some(_),
            ..
        } = command
            && let Some(job) = self.network.calendar.orders.get(id)
            && self.operator_helping(job.site, job.outlet, job.incident)
        {
            return Err("operator already helping");
        }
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
        let command = serde_json::from_str(json).map_err(|e| e.to_string())?;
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
                if !tool.available_in_connected_play() {
                    return Err("security systems are only available in solo play");
                }
                construction::build(
                    &mut self.network,
                    site,
                    hero,
                    &mut state.game,
                    *tool,
                    *tile,
                    *kit,
                )?;
            }
            Action::Upgrade { id } => {
                if !id.available_in_connected_play() {
                    return Err("security upgrades are only available in solo play");
                }
                site.site_upgrades
                    .try_purchase(*id, &mut state.game)
                    .map_err(|_| "upgrade unavailable")?;
            }
            Action::Strategy { control, .. } | Action::SetStrategy { control, .. } => {
                let previous = site.service_strategy.pricing.clone();
                match command.action {
                    Action::Strategy { decrease, .. } => control.adjust(site, decrease)?,
                    Action::SetStrategy { step, .. } => control.set_step(site, step)?,
                    _ => unreachable!(),
                }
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
            Action::Hero { order } => {
                if let Order::Repair {
                    outlet, incident, ..
                } = *order
                {
                    let unit = &station.observations().outlets[outlet];
                    if self.network.calendar.orders.values().any(|job| {
                        job.charger_id == unit.charger_id
                            && job.incident == incident
                            && matches!(
                                job.status,
                                kwt_server::operations::Status::Approved
                                    | kwt_server::operations::Status::Travelling
                                    | kwt_server::operations::Status::OnSite
                            )
                    }) {
                        return Err("technician already assigned");
                    }
                    if hero.covering_jam(unit, incident) {
                        return Err("operator already helping");
                    }
                }
                hero.order(station, site, &state.game, order)?;
            }
            Action::Operate { input } => {
                let operation =
                    Operation::bind(SiteId(id), &station.observations().outlets, input)?;
                return self.network.apply_checked(&Command::Operate {
                    network_id: command.network_id.clone(),
                    operation,
                });
            }
            // Keep accepting the wire shape so older clients get an explicit refusal.
            Action::CableProtection { .. } => {
                return Err("cable protection is only available in solo play");
            }
            Action::ServiceRack { outlet, offer } => {
                return self.service_rack(
                    command.charger_id.ok_or("missing charger")?,
                    *outlet,
                    *offer,
                );
            }
            Action::Reboot {
                outlet,
                fault_revision,
            } => {
                if station.observations().outlets[*outlet].fault_revision != *fault_revision {
                    return Err("fault changed");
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
            }
            Action::Retry { visit, .. } => {
                if self.return_visit(id, visit.incident) != Some(*visit) {
                    return Err("return visit changed");
                }
                return self.dispatch_checked(
                    command.charger_id.ok_or("missing charger")?,
                    visit.incident,
                    1,
                    None,
                );
            }
            Action::Dispatch { incident, .. } => {
                if self.return_visit(id, *incident).is_some() {
                    return Err("return visit needs approval");
                }
                return self.dispatch_checked(
                    command.charger_id.ok_or("missing charger")?,
                    *incident,
                    1,
                    None,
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

    /// Trusted host. Book the technician within the next day, as
    /// `schedule_repair` without a window.
    pub fn dispatch_repair(
        &mut self,
        charger: ChargerId,
        incident: u64,
        priority: u8,
    ) -> CommandOutcome {
        self.schedule_repair(charger, incident, priority, None)
    }

    /// Trusted host. Book the technician for an open incident, to start
    /// between `window.0` and `window.1` (network ticks), or within the
    /// next day. A refusal reason is a `RepairRefusal` name. A failed visit
    /// that waits for approval is refused, as for the player's dispatch.
    pub fn schedule_repair(
        &mut self,
        charger: ChargerId,
        incident: u64,
        priority: u8,
        window: Option<(u64, u64)>,
    ) -> CommandOutcome {
        let result = self.open_incident(charger, incident).and_then(|()| {
            if self.return_visit(charger.location.0, incident).is_some() {
                return Err(RepairRefusal::NeedsApproval);
            }
            self.dispatch_checked(charger, incident, priority, window)
                .map_err(RepairRefusal::of)
        });
        self.repair_outcome(result)
    }

    /// Trusted host. Approve the exact return visit the operator saw in
    /// `property.return_visits`. As with `Action::Retry`, a changed estimate
    /// or a later failure requires fresh approval.
    pub fn approve_return_visit(
        &mut self,
        charger: ChargerId,
        visit: ReturnVisit,
        window: Option<(u64, u64)>,
    ) -> CommandOutcome {
        let result = self.open_incident(charger, visit.incident).and_then(|()| {
            let current = self
                .return_visit(charger.location.0, visit.incident)
                .ok_or(RepairRefusal::NotAwaitingApproval)?;
            if current != visit {
                return Err(RepairRefusal::VisitChanged);
            }
            self.dispatch_checked(charger, visit.incident, 1, window)
                .map_err(RepairRefusal::of)
        });
        self.repair_outcome(result)
    }

    /// Every failed visit that waits for approval, with its charger. The
    /// same entries as each site's `property.return_visits`.
    pub fn return_visits(&self) -> impl Iterator<Item = (ChargerId, ReturnVisit)> + '_ {
        self.network
            .sites
            .iter()
            .flat_map(|(&id, station)| self.site_return_visits(id, station))
    }

    fn site_return_visits<'a>(
        &'a self,
        site: u32,
        station: &'a Station,
    ) -> impl Iterator<Item = (ChargerId, ReturnVisit)> + 'a {
        let outlets = station.observations().outlets.iter().enumerate();
        outlets.filter_map(move |(i, outlet)| {
            let visit = self.return_visit(site, station.incident(i)?)?;
            Some((outlet.charger_id, visit))
        })
    }

    fn open_incident(&self, charger: ChargerId, incident: u64) -> Result<(), RepairRefusal> {
        let station = self
            .network
            .sites
            .get(&charger.location.0)
            .ok_or(RepairRefusal::UnknownCharger)?;
        let outlet = station
            .outlet_index(charger)
            .map_err(|_| RepairRefusal::UnknownCharger)?;
        if station.incident(outlet) != Some(incident) {
            return Err(RepairRefusal::UnknownIncident);
        }
        Ok(())
    }

    fn repair_outcome(&mut self, result: Result<CommandStatus, RepairRefusal>) -> CommandOutcome {
        if result.is_ok() {
            self.capture_activity();
        }
        self.network.outcome(result.map_err(RepairRefusal::as_str))
    }

    fn dispatch_checked(
        &mut self,
        charger: ChargerId,
        incident: u64,
        priority: u8,
        window: Option<(u64, u64)>,
    ) -> Result<CommandStatus, &'static str> {
        let site = charger.location.0;
        if let Some(station) = self.network.sites.get(&site)
            && let Ok(index) = station.outlet_index(charger)
            && self.operator_helping(site, index, incident)
        {
            return Err("operator already helping");
        }
        let status = match window {
            Some(window) => self
                .network
                .schedule_repair(charger, incident, priority, window)?,
            None => self.network.dispatch_repair(charger, incident, priority)?,
        };
        self.quote_repair(charger.location.0, incident);
        self.campaign.game.record_dispatch();
        self.account();
        self.unlock();
        Ok(status)
    }

    /// The operator is on the way to this incident or working on it.
    fn operator_helping(&self, site: u32, outlet: usize, incident: u64) -> bool {
        let station = &self.network.sites[&site];
        station.incident(outlet) == Some(incident)
            && self.campaign.heroes[&site]
                .helping(&station.observations().outlets[outlet], incident)
    }

    pub fn step(&mut self) {
        self.prepare_power();
        self.network.step();
        self.advance_transformers();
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
            tick_demand_boost(&mut site.site_upgrades);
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
            "station_count": self.network.sites.len(),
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
            entry["property"] = json!(Property::<()> {
                cabinets: station.cabinet_readings(),
                rack_offers: (0..station.observations().outlets.len())
                    .map(|outlet| self.rack_offer(id, outlet).map(|(offer, _)| offer))
                    .collect(),
                return_visits: self
                    .site_return_visits(id, station)
                    .map(|(_, v)| v)
                    .collect(),
                prepaid_parts: (0..physical.pads.len())
                    .filter_map(|i| station.incident(i))
                    .filter(|&incident| hero::parts_paid(station, incident))
                    .collect(),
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
        let data = data.ok_or("missing game company")?;
        let version = data["version"]
            .as_u64()
            .ok_or("missing company checkpoint version")?;
        if version != u64::from(Self::CHECKPOINT_VERSION) {
            return Err(format!(
                "incompatible company checkpoint version {version} (expected {})",
                Self::CHECKPOINT_VERSION
            ));
        }
        let mut campaign: Campaign =
            serde_json::from_value(data).map_err(|e| format!("invalid company: {e}"))?;
        if campaign.sites.owned_sites.len() != network.sites.len()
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
                || !construction::settled(site)
                || !site.power_history.valid()
                || site.service_strategy.pricing != station.site().pricing
            {
                return Err("incompatible company lot".into());
            }
            site.grid = station.site().grid.clone();
            campaign.heroes.get_mut(&id).unwrap().restore(station)?;
        }
        let company = Self { network, campaign };
        company.validate_reporting()?;
        company.validate_fire_responses()?;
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

// Keep the same seconds field as solo saves and the HUD. Subtracting 1/30
// from an f32 each step would extend a four-hour promotion by nearly 34 s.
fn tick_demand_boost(upgrades: &mut SiteUpgrades) {
    let remaining = &mut upgrades.demand_boost_remaining_secs;
    if *remaining > 0. {
        let ticks = (*remaining * HZ as f32).round() as u64;
        *remaining = ticks.saturating_sub(1) as f32 / HZ as f32;
    }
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
