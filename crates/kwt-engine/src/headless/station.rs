//! A single continuously operating passenger station. The caller supplies
//! demand and elapsed ticks. Network and campaign policy are optional hosts.
mod checkpoint;
mod installation;
pub use checkpoint::StationCheckpoint;
mod service;
use super::{Binding, Layout, Maps, Passengers, TrafficProfile, app};
use crate::{
    charger::Charger,
    charging::{DeliverySite, DeliveryTick, StationCharging},
    clock::{GameClock, GameSpeed},
    dispatch::{DispatchSettings, DispatchSite, Service, SolarExportPolicy, StationDispatch},
    driver::{Driver, DriverState},
    equipment::SiteInstallation,
    faults::{ChargerOperations, FaultConditions, FaultDepartures, Monitoring, StationFaults},
    grid::SiteGrid,
    lifecycle::*,
    metering::{BessState, SiteEnergyConfig, SolarState, StationBilling, UtilityMeter},
    navigation::{LanePreferences, RoadLayout, create_northstar_grid},
    period::{LocalSite, Periods},
    power::{PhaseLoads, ThermalStep, Transformer, VoltageState},
    pricing::DynamicPricingConfig,
    rf::{RadioConditions, RadioSources, RfEnvironment},
    schedule::{self, GameSystemSet},
    session::Progress,
    site::{BelongsToSite, SiteId},
    technician::TechnicianState,
    traffic::{Arrivals, Departures, FailedPaths, FailedReroutes, MovingVehicles},
    weather::{Weather, WeatherClock},
};
use bevy::prelude::*;
use rand::SeedableRng;
pub use service::{LabourPercent, RepairBill, StationRepairs};

/// Extension points for host systems observing arrivals and departures.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum StationPhase {
    Spawn,
    Depart,
}

/// A server installs this marker to drive both the power circuit and the
/// restart timer itself. A standalone station still runs monitored restarts.
#[derive(Resource)]
pub struct ExternalRestarts;

/// Scripted stations advance wear without drawing random incidents by default.
#[derive(Resource, Default)]
pub struct FaultRolls(pub Option<rand_chacha::ChaCha12Rng>);
impl FaultRolls {
    pub fn seeded(seed: u64) -> Self {
        Self(Some(rand_chacha::ChaCha12Rng::seed_from_u64(seed)))
    }

    /// A roll in `0..1` for a remote restart. Scripted faults always give 0,
    /// so every restart works.
    pub fn restart_roll(&mut self) -> f32 {
        self.0.as_mut().map_or(0., rand::Rng::random)
    }
}

pub struct Station {
    app: App,
    layout_revision: [u8; 32],
    pub tick: u64,
    pub periods: Periods,
    start: u32,
}

/// The host can change station policy between ticks. Standalone stations
/// start with standard service, rated power and unmodified utility rates.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug)]
pub struct OperatingPolicy {
    pub repair: crate::technician::RepairPolicy,
    pub power_density: f32,
    pub capacity_reduction: f32,
    pub import_multiplier: f32,
    pub export_multiplier: f32,
    pub traffic_multiplier: f32,
    /// Local conditions scale waiting time. Each driver owns the patience
    /// balance and the base depletion rate used by Driver::patience_expired.
    pub waiting_cost_factor: f32,
    pub demand_charge_multiplier: f32,
}

impl Default for OperatingPolicy {
    fn default() -> Self {
        Self {
            repair: default(),
            power_density: 1.,
            capacity_reduction: 0.,
            import_multiplier: 1.,
            export_multiplier: 1.,
            traffic_multiplier: 1.,
            waiting_cost_factor: 1.,
            demand_charge_multiplier: 1.,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Resource)]
pub struct StationSite {
    pub policy: OperatingPolicy,
    pub repair_bill: RepairBill,
    pub utilization: f32,
    #[serde(skip)]
    pub event_surcharge: f32,
    #[serde(skip)]
    pub event_export: f32,
    pub id: SiteId,
    pub name: String,
    pub popularity: f32,
    pub challenge_level: u8,
    pub pads: Vec<(i32, i32)>,
    /// Weather is independent of demand, faults and the operator's settings.
    pub weather: Weather,
    weather_clock: WeatherClock,
    /// Ambient temperature for transformer protection.
    pub ambient_c: f32,
    pub shed_load: bool,
    pub monitoring: Monitoring,
    pub radio: RfEnvironment,
    pub connector_demand: crate::driver::ConnectorDemand,
    pub grid_import: crate::energy::GridImport,
    pub grid: SiteGrid,
    pub capacity: f32,
    pub arrivals: DriverSchedule,
    #[serde(skip)]
    pub queue: ChargerQueue,
    pub meter: UtilityMeter,
    pub pricing: DynamicPricingConfig,
    pub tariff: SiteEnergyConfig,
    pub solar: SolarState,
    pub battery: BessState,
    pub maintenance: f32,
    /// A scripted field service visit uses a fixed amount of hands-on work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_repair_ticks: Option<u32>,
    /// Travel already advanced by the coordinator for this field visit.
    pub repair_travel_ticks: u64,
    pub sessions: u64,
    pub revenue: f64,
    layout: Layout,
    #[serde(skip)]
    root: Option<Entity>,
    throttle: f32,
    pub phases: PhaseLoads,
    pub voltage: VoltageState,
    /// Increases only when the host commits a change to installed equipment.
    pub installation: u64,
    pub solar_policy: SolarExportPolicy,
}

impl LocalSite for StationSite {
    type Operator = ();
    type Lake = ();
    fn meter(&mut self) -> &mut UtilityMeter {
        &mut self.meter
    }
    fn arrivals(&mut self) -> &mut DriverSchedule {
        &mut self.arrivals
    }
}

impl DeliverySite for StationSite {
    fn parking(&self) -> Parking<'_> {
        Parking {
            id: self.id,
            grid: &self.grid,
        }
    }
    fn retail_rate(&self, _: f32, _: f32) -> f32 {
        self.meter
            .pending()
            .expect("dispatch before delivery")
            .retail_price
    }
}

impl VisitSites for StationSite {
    fn visit_site(&mut self, id: SiteId) -> Option<VisitSite<'_>> {
        (id == self.id).then_some(VisitSite {
            parking: Parking {
                id,
                grid: &self.grid,
            },
            queue: &mut self.queue,
            maintenance: self.maintenance,
        })
    }
}

impl Station {
    /// Use [Maps::Bundled] or supply a directory containing the TMX maps.
    /// No arrivals are generated until supplied by the caller.
    pub fn new(
        maps: impl Into<Maps>,
        id: SiteId,
        layout: Layout,
        start: u32,
        seed: u64,
    ) -> Result<Self, String> {
        if start >= 86_400 {
            return Err("invalid local clock start".into());
        }
        let plan = layout
            .installed(maps)
            .map_err(|e| format!("{layout:?}: {e}"))?;
        let mut app = app::<(), ()>(GameSpeed::Service);
        let periods = Periods::default();
        periods.sync_clock(&mut app.world_mut().resource_mut::<GameClock>(), 0, start);
        let (weather_clock, weather) = WeatherClock::new(seed, id, start);
        app.insert_resource(StationSite {
            id,
            layout,
            name: plan.template.name,
            popularity: plan.template.popularity,
            challenge_level: plan.template.challenge_level,
            pads: plan.units.iter().map(|(pad, _)| *pad).collect(),
            policy: default(),
            repair_bill: default(),
            utilization: 0.,
            event_surcharge: 0.,
            event_export: 0.,
            weather,
            weather_clock,
            ambient_c: layout.location().ambient_temp_c(),
            shed_load: true,
            monitoring: default(),
            radio: default(),
            connector_demand: default(),
            grid_import: default(),
            grid: plan.grid,
            capacity: plan.capacity,
            root: None,
            arrivals: default(),
            queue: default(),
            meter: default(),
            pricing: default(),
            tariff: default(),
            solar: default(),
            battery: default(),
            maintenance: 10.,
            fixed_repair_ticks: None,
            repair_travel_ticks: 0,
            sessions: 0,
            revenue: 0.,
            throttle: 1.,
            installation: 0,
            solar_policy: SolarExportPolicy::Never,
            phases: default(),
            voltage: default(),
        })
        .insert_resource(ScriptRandom(rand_chacha::ChaCha12Rng::seed_from_u64(seed)))
        .insert_resource(PhysicalConnections)
        .add_systems(Startup, install)
        .init_resource::<FaultRolls>()
        .init_resource::<crate::traffic::Junction>()
        .add_systems(Update, scan.in_set(GameSystemSet::GridSync))
        .add_systems(
            Update,
            (enforce, wear, eject)
                .chain()
                .in_set(GameSystemSet::ChargerUpdate),
        )
        .add_systems(
            Update,
            (patience, recover)
                .chain()
                .in_set(GameSystemSet::PatienceUpdate),
        )
        .add_systems(Update, thermal.in_set(GameSystemSet::PowerUpdate))
        .add_systems(PostUpdate, handle);
        schedule::configure(&mut app, || true, || true, || true);
        schedule::vehicles(
            &mut app,
            (spawn.in_set(StationPhase::Spawn), lanes),
            (drive, park, depart.in_set(StationPhase::Depart)),
            (
                |paths: FailedPaths| paths.retry(),
                |routes: FailedReroutes| routes.retry(),
            ),
            arrive,
        );
        service::install(&mut app);
        schedule::energy(&mut app, dispatch, charge, promote, bill);
        Ok(Self {
            app,
            layout_revision: plan.revision,
            start,
            tick: 0,
            periods,
        })
    }

    /// Make chargers addressable before the first simulation tick. Call
    /// after setting fault policy. Otherwise startup installs them on step.
    pub fn install_equipment(&mut self) -> Result<(), String> {
        use bevy::ecs::system::RunSystemOnce;
        self.world_mut()
            .run_system_once(install)
            .map_err(|e| e.to_string())
    }

    /// Identity of the installed map, dependencies and equipment.
    pub fn layout_revision(&self) -> [u8; 32] {
        self.layout_revision
    }

    /// Install host resources and observers before the first tick.
    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    pub fn change_offset(&mut self, seconds: i32) -> Result<u32, &'static str> {
        self.periods.change_offset::<()>(
            self.app.world_mut(),
            self.tick,
            &mut self.start,
            seconds,
        )?;
        self.periods.sync_clock(
            &mut self.app.world_mut().resource_mut::<GameClock>(),
            self.tick,
            self.start,
        );
        Ok(self.start)
    }
    pub fn world(&self) -> &World {
        self.app.world()
    }
    pub fn world_mut(&mut self) -> &mut World {
        self.app.world_mut()
    }
    pub fn site(&self) -> &StationSite {
        self.world().resource::<StationSite>()
    }
    pub fn site_mut(&mut self) -> Mut<'_, StationSite> {
        self.world_mut().resource_mut::<StationSite>()
    }

    /// Supply this interval's demand before advancing the station. The
    /// profile never advances the clock or changes an existing visit.
    pub fn generate_traffic(&mut self, profile: &TrafficProfile, seed: u64, level: TrafficLevel) {
        let (tick, start) = (self.tick, self.start);
        let mut site = self.site_mut();
        let layout = site.layout;
        profile.generate(&mut site, layout, seed, start, tick, level);
    }

    /// Explicit accelerated waves for game parity and load fixtures.
    pub fn script(&mut self) {
        self.generate_traffic(&TrafficProfile::Accelerated, 0, TrafficLevel::High);
    }
    pub fn step(&mut self) {
        let tick = self.tick + 1;
        {
            let site = &mut *self.site_mut();
            site.weather_clock.advance(&mut site.weather, tick);
        }
        self.periods
            .advance::<StationSite>(&mut self.app, &mut self.tick, self.start);
    }
}

fn install(
    rolls: Res<FaultRolls>,
    mut commands: Commands,
    mut site: ResMut<StationSite>,
    ids: Option<Res<installation::UnitIds>>,
) {
    if site.root.is_some() {
        return;
    }
    let installation = SiteInstallation::spawn(&mut commands, site.id, Vec2::ZERO);
    site.root = Some(installation.root);
    commands
        .entity(installation.root)
        .insert(create_northstar_grid(&site.grid));
    for (model, mut c) in
        installation.reconcile_chargers::<(), _, _>(&mut commands, &site.grid, [], |_| false)
    {
        if rolls.0.is_none() {
            c.connector_jam_chance = 0.;
        }
        if let Some(saved) = ids.as_ref().and_then(|ids| ids.0.get(&c.grid_position?)) {
            c.id.clone_from(saved);
        }
        let id = installation.spawn_charger(&mut commands, model, c);
        commands.entity(id).insert(Binding::default());
    }
    installation.reconcile_transformers(&mut commands, &mut site.grid, []);
    if ids.is_some() {
        commands.remove_resource::<installation::UnitIds>();
    }
}

fn spawn(
    mut entrance: Entrance<()>,
    mut s: ResMut<StationSite>,
    clock: Res<GameClock>,
    mut rng: ResMut<ScriptRandom>,
) {
    let s = &mut *s;
    let parking = Parking {
        id: s.id,
        grid: &s.grid,
    };
    if let Some(lot) = entrance.lot(parking, s.root, 20, true, true) {
        entrance.scheduled(
            &lot,
            &mut s.arrivals,
            clock.game_time,
            Some(&mut rng),
            |port, matched| s.connector_demand.record(port, matched),
            || (),
        );
    }
}

fn lanes(s: Res<StationSite>, lanes: LanePreferences) {
    let layout = if s.layout.parking_lot() {
        RoadLayout::ParkingLot
    } else {
        RoadLayout::GasStation
    };
    lanes.apply(|id| (id == s.id).then_some((&s.grid, layout)));
}
fn drive(vehicles: MovingVehicles) {
    vehicles.advance(1., false);
}
fn park(vehicles: Arrivals, site: Res<StationSite>) {
    vehicles.detect(|_, kind| site.grid.vehicle_exit(kind));
}
fn depart(vehicles: Departures, site: Res<StationSite>) {
    vehicles.route(|_, kind| site.grid.vehicle_exit(kind));
}

fn arrive(
    mut visits: Visits<()>,
    mut s: ResMut<StationSite>,
    index: Res<ChargerIndex>,
    clock: Res<GameClock>,
    mut faults: MessageWriter<ChargerFaultEvent>,
) {
    visits.arrive(
        &mut *s,
        &index,
        clock.game_time,
        clock.total_game_time,
        |_| true,
        &mut faults,
    );
}
fn promote(mut visits: Visits<()>, mut s: ResMut<StationSite>, clock: Res<GameClock>) {
    let id = s.id;
    visits.promote(
        s.visit_site(id).unwrap(),
        (clock.game_time, clock.total_game_time),
    );
}
fn enforce(
    mut units: ChargerOperations<()>,
    clock: Res<GameClock>,
    time: Res<Time>,
    s: Res<StationSite>,
    external: Option<Res<ExternalRestarts>>,
) {
    if external.is_none() {
        units.restarts(time.delta_secs(), |_, unit, outcome| {
            if let crate::faults::RestartOutcome::Cleared(_) = outcome {
                unit.finish_reboot(
                    clock.total_game_time,
                    s.monitoring.remote_recovery.unwrap_or(1.),
                );
            }
        });
    }
    units.enforce(clock.total_game_time);
    units.cooldown(time.delta_secs());
}
fn scan(
    mut sources: RadioSources<()>,
    mut site: ResMut<StationSite>,
    clock: Res<GameClock>,
    rolls: Res<FaultRolls>,
) {
    let s = &mut *site;
    let location = s.layout.location();
    let conditions = RadioConditions {
        location,
        temperature_f: s.weather.temperature_for(location),
        hour: clock.hour(),
        now: clock.total_game_time,
        seed: rolls.0.as_ref().map(|r| r.get_seed()),
    };
    sources.scan(s.id, &s.grid, &mut s.radio, conditions);
}

fn wear(
    mut units: StationFaults<()>,
    s: Res<StationSite>,
    clock: Res<GameClock>,
    time: Res<Time>,
    mut rolls: ResMut<FaultRolls>,
    external: Option<Res<ExternalRestarts>>,
    mut faults: MessageWriter<ChargerFaultEvent>,
) {
    units.wear(
        time.delta_secs(),
        clock.total_game_time,
        rolls.0.as_mut().map(|r| r as &mut dyn rand::RngCore),
        |_| {
            Some(FaultConditions {
                maintenance_investment: s.maintenance,
                pace: crate::faults::FaultPace::Connected,
                grid: &s.grid,
            })
        },
        |_, _, _| {},
    );
    units.detect(
        clock.total_game_time,
        |_| Monitoring {
            staff: s.monitoring.staff || s.grid.restaurants() > 0,
            ..s.monitoring
        },
        |unit| {
            if external.is_none()
                && let Some(action) = unit.automatic_restart()
                && unit
                    .begin_restart_with(action, action.restart_seconds(), || rolls.restart_roll())
                    == crate::faults::RemoteResult::Restarting
            {
                unit.mark_automatic_restart();
            }
        },
        |_, e| {
            faults.write(e);
        },
    );
    units.downtime(time.delta_secs());
}
fn eject(mut departures: FaultDepartures<()>, mut left: MessageWriter<DriverLeftEvent>) {
    departures.eject(|e| {
        left.write(e);
    });
}
fn patience(
    patience: Patience<(), AgreedRate>,
    mut site: ResMut<StationSite>,
    time: Res<Time>,
    clock: Res<GameClock>,
) {
    patience.advance(
        &mut *site,
        time.delta_secs(),
        time.delta_secs(),
        |s, id| {
            (id == s.id).then(|| {
                s.policy.waiting_cost_factor * s.weather.current_weather.patience_multiplier()
            })
        },
        |s, _, sale| {
            sale.map_or(0., |u| {
                s.settle_meter(u.charger, u.driver, u.contract, clock.game_time)
                    .1
            })
        },
    );
}
fn recover(
    mut visits: Visits<()>,
    mut s: ResMut<StationSite>,
    index: Res<ChargerIndex>,
    clock: Res<GameClock>,
    time: Res<Time>,
    mut left: MessageWriter<DriverLeftEvent>,
) {
    visits.recover(
        &mut *s,
        &index,
        (clock.game_time, clock.total_game_time),
        time.delta_secs(),
        &mut left,
        || {},
    );
}

fn handle(
    passengers: Passengers<()>,
    site: Res<StationSite>,
    clock: Res<GameClock>,
    time: Res<Time>,
) {
    passengers.advance(clock.total_game_time, time.delta_secs(), site.maintenance);
}

fn dispatch(
    tech: Res<TechnicianState>,
    mut power: StationDispatch<()>,
    mut s: ResMut<StationSite>,
    clock: Res<GameClock>,
    time: Res<Time>,
) {
    let s = &mut *s;
    let service = Service {
        grid: &s.grid,
        kind: default(),
        grid_capacity_kva: s.capacity,
    };
    if let Some(result) = power.run(
        DispatchSite {
            id: s.id,
            service,
            solar: &mut s.solar,
            battery: &mut s.battery,
            meter: &mut s.meter,
            tariff: &s.tariff,
            pricing: &s.pricing,
        },
        DispatchSettings {
            seconds: time.delta_secs(),
            end: clock.game_time,
            timestamp: clock.total_game_time,
            limit_kva: service.dispatch_limit_kva(s.policy.capacity_reduction, 0.),
            throttle: s.throttle,
            bypass_throttle: false,
            sunlight: s.weather.current_weather.solar_multiplier(),
            demand_multiplier: s.policy.power_density
                * s.weather
                    .current_weather
                    .charging_multiplier(s.weather.temperature_for(s.layout.location())),
            solar_policy: s.solar_policy,
            import_multiplier: s.policy.import_multiplier,
            export_multiplier: s.policy.export_multiplier,
        },
        |e| tech.blocks_charger(e),
    ) {
        s.grid_import = result.grid;
        s.utilization = result.utilization;
    }
}

/// Optional host-provided price for this visit.
#[derive(serde::Serialize, serde::Deserialize, Clone, Component)]
pub struct AgreedRate {
    pub id: String,
    pub price: f32,
}

impl StationSite {
    fn settle_meter(
        &mut self,
        charger: &mut Charger,
        driver: &mut Driver,
        contract: Option<&AgreedRate>,
        time: f32,
    ) -> (f32, f32) {
        let receipt = charger.close_meter(
            driver,
            time,
            self.pricing.flat.price_kwh,
            contract.map(|f| (f.id.as_str(), f.price)),
        );
        self.meter.energy.settled += f64::from(receipt.energy_kwh);
        self.revenue += f64::from(receipt.revenue);
        (receipt.energy_kwh, receipt.revenue)
    }
}

#[allow(clippy::too_many_arguments)]
fn charge(
    tech: Res<TechnicianState>,
    mut rolls: ResMut<FaultRolls>,
    mut commands: Commands,
    mut charging: StationCharging<(), AgreedRate>,
    mut s: ResMut<StationSite>,
    time: Res<Time>,
    clock: Res<GameClock>,
    mut left: MessageWriter<DriverLeftEvent>,
    mut complete: MessageWriter<ChargingCompleteEvent>,
) {
    let tick = DeliveryTick {
        seconds: time.delta_secs(),
        end: clock.game_time,
        closed: false,
        waves: None,
    };
    charging.run(
        &mut *s,
        tick,
        |e| tech.blocks_charger(e),
        |s, u| {
            let c = u.charger;
            let d = u.driver;
            let completion = match u.progress {
                Progress::Interrupted => None,
                Progress::Delivered(_) if d.state == DriverState::LeftAngry => {
                    left.write(d.departure(u.driver_entity, 0.));
                    return;
                }
                Progress::Delivered(step) if step.complete => {
                    if let Some(rng) = rolls.0.as_mut() {
                        c.check_connector_jam(clock.total_game_time, rng);
                    }
                    Some(d.complete_visit(c))
                }
                _ => return,
            };
            let (kwh, revenue) = s.settle_meter(c, d, u.contract, clock.game_time);
            if let Some(outcome) = completion {
                c.recover_reliability_session(1.);
                s.sessions += 1;
                complete.write(ChargingCompleteEvent {
                    driver_entity: u.driver_entity,
                    charger_entity: u.charger_entity,
                    energy_delivered: kwh,
                    revenue,
                });
                outcome.release(&mut commands, u.driver_entity, d, revenue, &mut left);
            } else if !d.seeking_after_fault() {
                left.write(d.departure(u.driver_entity, revenue));
            }
        },
    );
}

fn thermal(
    mut site: ResMut<StationSite>,
    time: Res<Time>,
    units: Query<(&Charger, &BelongsToSite)>,
    mut banks: Query<&mut Transformer>,
) {
    let s = &mut *site;
    let step = ThermalStep {
        site: s.id,
        service: Service {
            grid: &s.grid,
            kind: default(),
            grid_capacity_kva: s.capacity,
        },
        closed: false,
        seconds: time.delta_secs(),
        ambient_c: s.ambient_c,
        shed_load: s.shed_load,
    };
    if let Some(result) = step.apply(&mut s.phases, &mut s.voltage, &units, &mut banks) {
        s.throttle = result.throttle;
    }
}
fn bill(billing: StationBilling<()>, mut site: ResMut<StationSite>) {
    let s = &mut *site;
    s.event_surcharge = 0.;
    s.event_export = 0.;
    billing.bill(
        s.id,
        &mut s.meter,
        &s.tariff,
        s.policy.demand_charge_multiplier,
        |surcharge, export| {
            s.event_surcharge = surcharge;
            s.event_export = export;
        },
    );
}
