//! Exercise the complete interval in a plain Bevy world without the game,
//! Northstar, transforms, or presentation resources.
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use kwt_engine::{
    charger::{Charger, LoadPulse},
    charging::{DeliverySite, DeliveryTick, StationCharging},
    dispatch::{
        DispatchSettings, DispatchSite, Service, SolarExportPolicy, StationDispatch, SupplyLimit,
    },
    driver::{Driver, DriverState},
    grid::SiteGrid,
    lifecycle::Parking,
    metering::{BessMode, BessState, SiteEnergyConfig, SolarState, StationBilling, UtilityMeter},
    power::{OverloadSeverity, PhaseLoads, ThermalStep, Transformer, VoltageState},
    pricing::DynamicPricingConfig,
    session::Progress,
    site::{BelongsToSite, SiteId},
};

const SITE: SiteId = SiteId(1);
const NOON: f32 = 43200.;
const SECONDS: f32 = 360.;

#[derive(Component)]
struct Contract;

#[derive(Resource, Default)]
struct Station {
    grid: SiteGrid,
    solar: SolarState,
    pack: BessState,
    meter: UtilityMeter,
    tariff: SiteEnergyConfig,
    pricing: DynamicPricingConfig,
}
impl DeliverySite for Station {
    fn parking(&self) -> Parking<'_> {
        Parking {
            id: SITE,
            grid: &self.grid,
        }
    }
    fn retail_rate(&self, _: f32, _: f32) -> f32 {
        self.meter.pending().unwrap().retail_price
    }
}

fn service(grid: &SiteGrid) -> Service<'_> {
    Service {
        grid,
        kind: default(),
        grid_capacity_kva: 500.,
    }
}

fn dispatch(mut power: StationDispatch<()>, mut station: ResMut<Station>) -> (f32, SupplyLimit) {
    let s = &mut *station;
    let result = power
        .run(
            DispatchSite {
                id: SITE,
                service: service(&s.grid),
                solar: &mut s.solar,
                battery: &mut s.pack,
                meter: &mut s.meter,
                tariff: &s.tariff,
                pricing: &s.pricing,
            },
            DispatchSettings {
                seconds: SECONDS,
                end: NOON,
                timestamp: NOON,
                limit_kva: 500.,
                throttle: 1.,
                bypass_throttle: false,
                sunlight: 1.,
                demand_multiplier: 1.,
                solar_policy: SolarExportPolicy::ExcessOnly,
                import_multiplier: 1.,
                export_multiplier: 1.,
            },
            |_| false,
        )
        .unwrap();
    (result.utilization, result.limit)
}

fn bill(billing: StationBilling<()>, mut station: ResMut<Station>) -> bool {
    let s = &mut *station;
    billing
        .bill(SITE, &mut s.meter, &s.tariff, 1., |_, _| {})
        .is_some()
}

fn thermal(
    station: Res<Station>,
    units: Query<(&Charger, &BelongsToSite)>,
    mut banks: Query<&mut Transformer>,
) -> f32 {
    let step = ThermalStep {
        site: SITE,
        service: service(&station.grid),
        closed: false,
        seconds: 0.,
        ambient_c: 25.,
        shed_load: true,
    };
    step.apply(
        &mut PhaseLoads::default(),
        &mut VoltageState::default(),
        &units,
        &mut banks,
    )
    .unwrap()
    .throttle
}

fn station() -> (World, Entity) {
    let mut world = World::new();
    let mut site = Station::default();
    site.grid.place_transformer(2, 2, 500.).unwrap();
    world.insert_resource(site);
    let bank = world
        .spawn(Transformer {
            site_id: SITE,
            rating_kva: 500.,
            ..default()
        })
        .id();
    (world, bank)
}

#[test]
fn customer_and_service_pulse_share_the_transformer_but_only_customer_energy_is_sold() {
    let (mut world, bank) = station();
    let mut customer = Charger::<()> {
        is_charging: true,
        requested_power_kw: 50.,
        ..default()
    };
    customer.mate_connector(0, 0.);
    let unit = world.spawn((customer, BelongsToSite::new(SITE))).id();
    world.spawn((
        Driver {
            state: DriverState::Charging,
            assigned_charger: Some(unit),
            charge_needed_kwh: 1.,
            ..default()
        },
        BelongsToSite::new(SITE),
    ));
    let mut service_load = Charger::<()> {
        pulse: LoadPulse {
            target_kw: 20.,
            seconds_left: 90.,
            ..default()
        },
        ..default()
    };
    service_load.connectors.service = true;
    let test = world.spawn((service_load, BelongsToSite::new(SITE))).id();
    let (utilization, limit) = world.run_system_once(dispatch).unwrap();
    assert_eq!(utilization, 0.5);
    assert_eq!(limit, SupplyLimit::None);
    let grid = world.resource::<Station>().meter.pending().unwrap().grid;
    assert_eq!(grid.vehicle_kw, 10.);
    assert_eq!(grid.service_kw, 5.);
    assert!(grid.gross_load_kw > 15.);
    assert_eq!(world.get::<Charger>(test).unwrap().pulse.delivered_kwh, 0.5);

    world
        .run_system_once(
            |mut charging: StationCharging<(), Contract>, mut station: ResMut<Station>| {
                charging.run(
                    &mut *station,
                    DeliveryTick {
                        seconds: SECONDS,
                        closed: false,
                        end: NOON,
                        waves: None,
                    },
                    |_| false,
                    |s, update| {
                        let Progress::Delivered(delivery) = update.progress else {
                            panic!("expected delivery")
                        };
                        assert!(delivery.complete);
                        let receipt = update.charger.close_meter(update.driver, NOON, 0.99, None);
                        assert_eq!(receipt.energy_kwh, 1.);
                        assert_eq!(receipt.revenue, 0.45);
                        s.meter.energy.settled += f64::from(receipt.energy_kwh);
                        update.driver.state = DriverState::Leaving;
                    },
                );
            },
        )
        .unwrap();
    let c = world.get::<Charger>(unit).unwrap();
    assert_eq!(c.current_power_kw, 0.);
    assert_eq!(c.engaged_head().unwrap().delivered_kwh, 1.);
    world.run_system_once(thermal).unwrap();
    assert_eq!(
        world.get::<Transformer>(bank).unwrap().current_load_kva,
        grid.gross_load_kva
    );
    assert!(world.run_system_once(bill).unwrap());
    assert!(!world.run_system_once(bill).unwrap());
    let balance = world.resource::<Station>().meter.energy;
    assert_eq!(balance.seconds, 360.);
    assert_eq!(balance.vehicle, 1.);
    assert_eq!(balance.service, 0.5);
    assert!(balance.residual_kwh().abs() < 0.00001);
}

#[test]
fn partial_sale_advances_the_meter_without_counting_a_completed_session() {
    let mut unit = Charger::<()>::default();
    let driver = Driver {
        charge_received_kwh: 2.,
        ..default()
    };
    unit.connectors.interrupted = true;
    let first = unit.close_meter(&driver, NOON, 0.50, Some(("booking", 0.25)));
    assert!(first.interrupted);
    assert_eq!((first.opening_kwh, first.revenue), (0., 0.5));
    assert_eq!(unit.session_count, 0);

    let next = unit.close_meter(&driver, NOON + 60., 0.50, None);
    assert!(!next.interrupted);
    assert_eq!((next.opening_kwh, next.serial), (2., 2));
    assert_eq!(unit.session_count, 1);
    assert_eq!(unit.total_energy_delivered_kwh, 4.);
    assert_eq!(unit.energy_delivered_kwh_today, 4.);
    assert_eq!(unit.total_revenue, 1.50);
}

#[test]
fn solar_charges_storage_before_export_and_bills_the_remainder() {
    let (mut world, _) = station();
    {
        let mut site = world.resource_mut::<Station>();
        site.grid.total_solar_kw = 50.;
        site.grid.total_battery_kwh = 100.;
        site.grid.total_battery_kw = 20.;
        site.pack.mode = BessMode::PeakShaving;
    }
    world.run_system_once(dispatch).unwrap();
    assert!(world.run_system_once(bill).unwrap());
    let site = world.resource::<Station>();
    assert_eq!(site.solar.total_generated_kwh, 5.);
    assert_eq!(site.meter.energy.solar_export, 3.);
    assert_eq!(site.meter.energy.imported, 0.);
    assert!((site.pack.stored_kwh() - 1.8).abs() < 0.00001);
    assert!((site.meter.total_export_revenue - 0.24).abs() < 0.00001);
    assert!(site.meter.energy.residual_kwh().abs() < 0.00001);
}

#[test]
fn only_the_selected_site_heats_and_ignition_overrides_throttling() {
    let (mut world, bank) = station();
    let other = world
        .spawn(Transformer {
            site_id: SiteId(2),
            current_load_kva: 77.,
            current_temp_c: 95.,
            ..default()
        })
        .id();
    world.get_mut::<Transformer>(bank).unwrap().current_temp_c = 82.5;
    assert_eq!(world.run_system_once(thermal).unwrap(), 0.75);
    assert_eq!(
        world.get::<Transformer>(other).unwrap().current_load_kva,
        77.
    );
    {
        let mut t = world.get_mut::<Transformer>(bank).unwrap();
        t.current_temp_c = 92.;
        assert_eq!(
            t.advance_overload(11.).warning,
            Some(OverloadSeverity::Warning)
        );
        assert_eq!(t.advance_overload(1.).warning, None);
        assert_eq!(
            t.advance_overload(10.).warning,
            Some(OverloadSeverity::Critical)
        );
        assert!(t.advance_overload(9.).ignited);
        assert!(!t.advance_overload(1.).ignited);
    }
    assert_eq!(world.run_system_once(thermal).unwrap(), 0.);
}
