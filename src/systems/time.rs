//! Time management system

use bevy::prelude::*;

use crate::components::driver::{Driver, DriverState, MovementPhase, VehicleMovement};
use crate::components::power::Transformer;
use crate::resources::{GameClock, GameState, MultiSiteManager};
use crate::states::AppState;
use crate::systems::power::EmergencyFiretruck;

/// Tick down demand boost timers for all sites.
pub fn tick_demand_boosts(
    time: Res<Time>,
    game_clock: Res<GameClock>,
    mut multi_site: ResMut<MultiSiteManager>,
) {
    if game_clock.day_ending {
        return;
    }
    let delta_game_secs = time.delta_secs() * game_clock.speed.multiplier();
    if delta_game_secs <= 0.0 {
        return;
    }
    for site_state in multi_site.owned_sites.values_mut() {
        site_state.site_upgrades.tick_demand_boost(delta_game_secs);
    }
}

/// Advance game time based on speed multiplier
pub fn time_system(
    time: Res<Time>,
    real: Option<Res<Time<Real>>>,
    environment: Option<Res<crate::resources::EnvironmentState>>,
    mut game_clock: ResMut<GameClock>,
    game_state: Res<GameState>,
) {
    // Don't advance time if game has ended
    if game_state.result.is_ended() {
        return;
    }

    let dt = time.delta_secs();
    let speed = game_clock.speed.drama_multiplier();
    let shown = real
        .as_ref()
        .map_or(dt, |t| t.delta_secs().min(0.25).max(dt));
    let weather = environment.map_or_else(default, |env| env.current_weather);
    game_clock.lake.advance(dt * speed, shown * speed, weather);
    game_clock.tick(dt);

    // When the day timer completes, begin the wind-down phase.
    // Charging sessions are ended immediately by `day_ending_system` and vehicles
    // drive off the map. The actual DayEnd transition happens once all drivers have exited.
    if game_clock.is_day_complete() && !game_clock.day_ending {
        info!(
            "Day {} timer complete at game_time {:.0} — winding down",
            game_clock.day, game_clock.game_time
        );
        game_clock.day_ending = true;
        game_clock.day_ending_since = game_clock.total_real_time;
        // Snap the clock to 23:59 so the HUD shows 11:59 PM during wind-down.
        // (tick() will no longer advance game_time while day_ending is true.)
        game_clock.game_time = 86340.0; // 23h 59m 0s
    }
}

/// At 1x a bus can still be leaving the far side of the depot after
/// five seconds. Give moving traffic time to clear without ever extending
/// the billing day. A blocked road keeps the original five-second timeout.
const STALLED_SECS: f32 = 5.;
const MAX_WIND_DOWN_SECS: f32 = 30.;

type MovingTraffic = (
    Changed<Transform>,
    Or<(With<Driver>, With<super::AmbientVehicle>)>,
);

/// Manages the end-of-day wind-down phase.
///
/// When `day_ending` is true this system:
/// 1. Ends all active charging sessions immediately, crediting partial revenue.
/// 2. Kicks non-charging drivers (queued, waiting, frustrated, arrived) so they depart.
/// 3. Monitors remaining drivers — once all have exited (or none remain), transitions to `DayEnd`.
/// 4. Retains a hard time limit even if a broken route keeps moving.
pub fn day_ending_system(
    mut commands: Commands,
    game_clock: Res<GameClock>,
    mut next_state: ResMut<NextState<AppState>>,
    mut drivers: Query<(
        &mut Driver,
        &VehicleMovement,
        &crate::components::BelongsToSite,
        Option<&crate::resources::FleetVehicle>,
    )>,
    mut chargers: Query<&mut crate::components::charger::Charger>,
    mut multi_site: ResMut<MultiSiteManager>,
    mut game_state: ResMut<GameState>,
    mut transformers: Query<&mut Transformer>,
    firetrucks: Query<Entity, With<EmergencyFiretruck>>,
    moving: Query<(&crate::components::BelongsToSite, Has<Driver>), MovingTraffic>,
    mut last_movement: Local<f32>,
    mut travel: Local<f32>,
    mut previous_elapsed: Local<f32>,
    handling: Query<(), With<crate::components::ConnectorOperation>>,
) {
    if !game_clock.day_ending {
        *last_movement = 0.;
        *travel = 0.;
        *previous_elapsed = 0.;
        return;
    }
    if game_clock.in_service() && game_clock.is_paused() {
        return;
    }

    let wind_down_elapsed = game_clock.total_real_time - game_clock.day_ending_since;
    // A customer can be stationary for several seconds while a convoy
    // passes the merge. Traffic elsewhere must not extend a stalled exit.
    let clearing = moving.iter().any(|(road, customer)| {
        customer
            || drivers
                .iter()
                .any(|(_, _, at, _)| at.site_id == road.site_id)
    });
    // Releasing a plug and boarding also count as progress.
    if clearing || !handling.is_empty() {
        *last_movement = wind_down_elapsed;
    }
    // Budget the same distance at 1x or 2x, even if the player changes
    // speed while the last customers leave. Pausing consumes no budget.
    *travel +=
        (wind_down_elapsed - *previous_elapsed).max(0.) * game_clock.speed.drama_multiplier();
    *previous_elapsed = wind_down_elapsed;
    let force_end =
        *travel >= MAX_WIND_DOWN_SECS || wind_down_elapsed - *last_movement >= STALLED_SECS;

    let mut any_remaining = false;

    for (mut driver, movement, belongs, fleet) in &mut drivers {
        match driver.state {
            // End active charging sessions — credit partial revenue and depart
            DriverState::Charging => {
                if let Some(charger_entity) = driver.assigned_charger
                    && let Ok(mut charger) = chargers.get_mut(charger_entity)
                {
                    let revenue = super::driver::settle_meter(
                        &mut game_state,
                        &mut charger,
                        multi_site.get_site_mut(belongs.site_id),
                        &driver,
                        fleet,
                        game_clock.game_time,
                    );

                    info!(
                        "Day ending: {} partial session — {:.1} kWh, ${:.2}",
                        driver.id, driver.charge_received_kwh, revenue
                    );
                }
                driver.state = DriverState::Leaving;
                any_remaining = true;
            }

            // Queued / waiting / frustrated drivers leave immediately
            DriverState::Queued | DriverState::WaitingForCharger | DriverState::Frustrated => {
                driver.state = DriverState::Leaving;
                driver.waiting_tile = None;
                any_remaining = true;
            }

            // Arriving drivers that have parked leave immediately; in-transit ones
            // will be caught on the next frame once they park.
            DriverState::Arriving => {
                if movement.phase == MovementPhase::Parked {
                    driver.state = DriverState::Leaving;
                    driver.waiting_tile = None;
                }
                any_remaining = true;
            }

            // Completed drivers are transitioning to departure — let them continue
            DriverState::Complete => {
                any_remaining = true;
            }

            // Already departing — just wait for them to exit
            DriverState::Leaving | DriverState::LeftAngry => {
                if movement.phase != MovementPhase::Exited {
                    any_remaining = true;
                }
            }
        }
    }

    if let Some(site) = multi_site.active_site_mut() {
        site.charger_queue.clear();
        // Active visits just settled, and waiting customers cannot resume.
        site.utility_meter.energy.open = 0.;
    }

    // Block day transition while the fire sequence is still playing out
    let fire_active = transformers.iter().any(|t| t.on_fire);
    let firetrucks_active = !firetrucks.is_empty();
    if fire_active || firetrucks_active {
        any_remaining = true;
    }

    // Settle customers once and let traffic drain on schedule. A service
    // job owns its worker, equipment and costs through handback, including
    // when it outlasts the traffic timeout.
    if game_clock.in_service() {
        return;
    }
    if !any_remaining {
        info!(
            "Day {} wind-down complete — all drivers have left, transitioning to DayEnd",
            game_clock.day
        );
        next_state.set(AppState::DayEnd);
    } else if force_end {
        // Force-resolve any remaining blockers so the game cannot sit at 11:59 PM indefinitely.
        for mut transformer in &mut transformers {
            if transformer.on_fire {
                transformer.on_fire = false;
                transformer.destroyed = true;
                transformer.firetruck_dispatched = false;
                transformer.current_temp_c = transformer.ambient_temp_c + 10.0;
                transformer.overload_seconds = 0.0;
                warn!(
                    "Force-resolved fire on transformer at {:?} during day end",
                    transformer.grid_pos
                );
            }
        }
        for entity in &firetrucks {
            commands.entity(entity).try_despawn();
        }

        warn!(
            "Day {} wind-down force-ended after {:.0}s at 11:59 PM — transitioning to DayEnd",
            game_clock.day, wind_down_elapsed
        );
        next_state.set(AppState::DayEnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{BelongsToSite, Charger, ChargerTier};
    use crate::events::{ChargerFaultEvent, ChargingCompleteEvent, DriverLeftEvent};
    use crate::resources::{
        EnvironmentState, GameSpeed, ImageAssets, PlayerProfile, SiteArchetype, SiteConfig, SiteId,
        SiteState, TECHNICIAN_HOURLY_RATE, TechnicianState,
    };
    use crate::systems::{
        charger_state_system, charging_system, power_dispatch_system, utility_billing_system,
    };

    /// One unaffected, metered 80 kW customer at a site with an active job.
    fn service_session(fps: usize) -> (App, Entity) {
        let mut app = App::new();
        let id = SiteId(1);
        let mut site = SiteState::new(
            id,
            SiteArchetype::ParkingLot,
            "Test".into(),
            500.,
            1.,
            1,
            (16, 13),
        );
        site.grid.place_transformer(2, 2, 500.).unwrap();
        let mut sites = MultiSiteManager::default();
        sites.owned_sites.insert(id, site);
        sites.viewed_site_id = Some(id);
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f64(1. / fps as f64));
        app.insert_resource(time)
            .insert_resource(sites)
            .init_resource::<NextState<AppState>>()
            .init_resource::<SiteConfig>()
            .init_resource::<GameState>()
            .init_resource::<GameClock>()
            .init_resource::<EnvironmentState>()
            .init_resource::<PlayerProfile>()
            .init_resource::<TechnicianState>()
            .init_resource::<Assets<Image>>()
            .init_resource::<ImageAssets>()
            .add_message::<ChargerFaultEvent>()
            .add_message::<ChargingCompleteEvent>()
            .add_message::<DriverLeftEvent>()
            .add_systems(
                Update,
                (
                    time_system,
                    charger_state_system,
                    power_dispatch_system,
                    charging_system,
                    utility_billing_system,
                    day_ending_system,
                )
                    .chain(),
            );

        let world = app.world_mut();
        world
            .resource_mut::<GameClock>()
            .set_speed(GameSpeed::Service);
        let charger = world
            .spawn((
                Charger {
                    id: "chg_05".into(),
                    rated_power_kw: 100.,
                    max_power_kw: 100.,
                    health: 0.8 / ChargerTier::Standard.efficiency(),
                    is_charging: true,
                    requested_power_kw: 80.,
                    session_start_game_time: Some(0.),
                    ..default()
                },
                BelongsToSite::new(id),
                GlobalTransform::default(),
            ))
            .id();
        let customer = world
            .spawn((
                Driver {
                    assigned_charger: Some(charger),
                    state: DriverState::Charging,
                    ..default()
                },
                VehicleMovement {
                    phase: MovementPhase::Parked,
                    ..default()
                },
                BelongsToSite::new(id),
            ))
            .id();
        (app, customer)
    }

    fn imported(app: &App) -> f32 {
        app.world()
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
            .utility_meter
            .total_imported_kwh()
    }

    #[test]
    fn service_delivers_one_kwh_over_45_active_seconds() {
        for (fps, prior) in [(30, 0.), (120, 64.)] {
            let (mut app, customer) = service_session(fps);
            {
                let mut driver = app.world_mut().get_mut::<Driver>(customer).unwrap();
                driver.charge_needed_kwh = 90.;
                driver.charge_received_kwh = prior;
            }
            for i in 0..45 * fps {
                if i == fps {
                    app.world_mut().resource_mut::<GameClock>().pause();
                    for _ in 0..fps {
                        app.update();
                    }
                    app.world_mut().resource_mut::<GameClock>().resume();
                }
                app.update();
            }
            let clock = app.world().resource::<GameClock>();
            let driver = app.world().get::<Driver>(customer).unwrap();
            assert!((clock.total_game_time - 45.).abs() < 0.00001);
            assert!(
                (clock.total_game_time / 3600. * TECHNICIAN_HOURLY_RATE - 1.875).abs() < 0.00001
            );
            assert!((driver.charge_received_kwh - prior - 1.).abs() < 0.00001);
            assert!((imported(&app) - 1. / ChargerTier::Standard.efficiency()).abs() < 0.0001);
        }
    }

    #[test]
    fn real_time_obeys_separate_battery_request_and_cabinet_limit() {
        use kwt_engine::control::OutletControl;
        for fps in [30, 120] {
            let (mut app, customer) = service_session(fps);
            let world = app.world_mut();
            world
                .resource_mut::<GameClock>()
                .set_speed(GameSpeed::RealTime);
            let mut driver = world.get_mut::<Driver>(customer).unwrap();
            let id = driver.assigned_charger.unwrap();
            driver.resume_charge(10., Some(0.4), Some(0.9), Some(100.), Some(60.));
            world.get_mut::<Charger>(id).unwrap().requested_power_kw = 60.;
            world.entity_mut(id).insert(OutletControl {
                ceiling_kw: Some(40.),
                ..default()
            });
            // 40 kW for 45 s delivers 0.5 kWh. A paused second does not count.
            for frame in 0..45 * fps {
                if frame == fps {
                    app.world_mut().resource_mut::<GameClock>().pause();
                    for _ in 0..fps {
                        app.update();
                    }
                    app.world_mut().resource_mut::<GameClock>().resume();
                }
                app.update();
            }
            let world = app.world_mut();
            let unit = world.get::<Charger>(id).unwrap();
            assert_eq!(unit.rated_power_kw, 100.);
            assert_eq!(unit.requested_power_kw, 60.);
            assert!((unit.current_power_kw - 40.).abs() < 0.001);
            let driver = world.get::<Driver>(customer).unwrap();
            assert!((driver.charge_received_kwh - 10.5).abs() < 0.00001);
            assert!((driver.battery().soc - 0.405).abs() < 0.00001);
            assert!(!world.resource::<GameClock>().in_service());
            assert!((world.resource::<GameClock>().game_time - 45.).abs() < 0.00001);
            world.get_mut::<OutletControl>(id).unwrap().ceiling_kw = Some(0.);
            app.update();
            assert_eq!(app.world().get::<Charger>(id).unwrap().current_power_kw, 0.);
            app.world_mut()
                .get_mut::<OutletControl>(id)
                .unwrap()
                .ceiling_kw = None;
            app.update();
            assert!((app.world().get::<Charger>(id).unwrap().current_power_kw - 60.).abs() < 0.001);
        }
    }

    #[test]
    fn service_outage_pays_only_prior_delivery_without_a_completion_or_fault() {
        for (delivered, restored, closing) in [
            (12., false, false),
            (12., true, false),
            (12., false, true),
            (0., false, false),
        ] {
            let (mut app, customer) = service_session(8);
            let world = app.world_mut();
            let charger = {
                let mut driver = world.get_mut::<Driver>(customer).unwrap();
                driver.charge_received_kwh = delivered;
                driver.assigned_charger.unwrap()
            };
            let mut unit = world.get_mut::<Charger>(charger).unwrap();
            unit.is_disabled = !restored;
            unit.connectors.interrupted = true;
            let ads = if delivered > 0. { 1.25 } else { 0. };
            unit.pending_ad_revenue = ads;
            if closing {
                world.resource_mut::<GameClock>().game_time = 86_399.875;
            }
            app.update();
            let world = app.world();
            let driver = world.get::<Driver>(customer).unwrap();
            assert_eq!(driver.state, DriverState::LeftAngry);
            assert_eq!(driver.charge_received_kwh, delivered);
            let expected = delivered * 0.45;
            let left = world.resource::<Messages<DriverLeftEvent>>();
            let event = left.iter_current_update_messages().next().unwrap();
            assert!(event.angry);
            assert_eq!(event.revenue, expected);
            assert!(
                world
                    .resource::<Messages<ChargingCompleteEvent>>()
                    .is_empty()
            );
            assert!(world.resource::<Messages<ChargerFaultEvent>>().is_empty());
            app.update();
            let world = app.world();
            let unit = world.get::<Charger>(charger).unwrap();
            assert!(!unit.connectors.interrupted);
            assert!(!unit.is_charging);
            assert_eq!(unit.pending_ad_revenue, 0.);
            assert_eq!(unit.current_fault, None);
            assert_eq!(unit.total_energy_delivered_kwh, delivered);
            assert_eq!(unit.total_revenue, expected);
            assert_eq!(unit.session_count, 0);
            let site = world.resource::<MultiSiteManager>().active_site().unwrap();
            assert_eq!(site.total_revenue, expected);
            assert_eq!(site.energy_delivered_kwh_today, delivered);
            assert_eq!((site.sessions_today, site.total_sessions), (0, 0));
            let game = world.resource::<GameState>();
            assert_eq!(game.sessions_completed, 0);
            assert_eq!(game.sessions_failed, 1);
            assert_eq!(game.daily_history.current_day.sessions, 0);
            assert_eq!(game.daily_history.current_day.sessions_failed_today, 1);
            assert_eq!(game.daily_history.current_day.charging_revenue, expected);
            let invoice = game.ledger.daily_totals(game.ledger.current_date);
            assert!((invoice.charging_revenue - expected).abs() < 0.001);
            assert_eq!(invoice.ad_revenue, ads);
            assert_eq!(imported(&app), 0.);
        }
    }

    #[test]
    fn a_real_garage_load_yields_to_customers_and_buys_power_without_a_sale() {
        use crate::components::LoadPulse;
        for fps in [12, 30, 120] {
            let (mut app, customer) = service_session(fps);
            let world = app.world_mut();
            world
                .resource_mut::<MultiSiteManager>()
                .active_site_mut()
                .unwrap()
                .grid_capacity_kva = 110.;
            let mut test = Charger {
                id: "bench".into(),
                is_disabled: true,
                ..default()
            };
            test.connectors.service = true;
            test.pulse = LoadPulse {
                target_kw: 46.,
                seconds_left: 2.8,
                ..default()
            };
            let bench = world.spawn((test, BelongsToSite::new(SiteId(1)))).id();
            let expected_output = 110. * 0.95 * 0.92 - 80.;
            for frame in 0..(4 * fps) {
                app.update();
                if frame == fps {
                    let site = app
                        .world()
                        .resource::<MultiSiteManager>()
                        .active_site()
                        .unwrap();
                    let meter = &site.grid_import;
                    assert!((meter.vehicle_kw - 80.).abs() < 0.001);
                    assert!((meter.service_kw - expected_output).abs() < 0.001);
                    assert!((meter.gross_load_kva - 110.).abs() < 0.001);
                    assert!(
                        (meter.gross_load_kw * 0.92 - meter.vehicle_kw - meter.service_kw).abs()
                            < 0.001
                    );
                    let unit = app.world().get::<Charger>(bench).unwrap();
                    assert!((unit.pulse.output_kw - meter.service_kw).abs() < 0.001);
                    let flow = unit.flow;
                    assert!(flow.service && flow.slot_kw[2] == 0.);
                    assert!((flow.slot_kw[0] + flow.slot_kw[1] - meter.service_kw).abs() < 0.0001);
                    app.world_mut().resource_mut::<GameClock>().pause();
                    let held = app.world().get::<Charger>(bench).unwrap().pulse;
                    app.update();
                    assert_eq!(held, app.world().get::<Charger>(bench).unwrap().pulse);
                    app.world_mut().resource_mut::<GameClock>().resume();
                }
            }
            let c = app.world().get::<Charger>(bench).unwrap();
            let kwh = app
                .world()
                .get::<Driver>(customer)
                .unwrap()
                .charge_received_kwh;
            assert_eq!(c.pulse.seconds_left, 0.);
            assert!((c.pulse.peak_kw - expected_output).abs() < 0.001);
            assert!((c.pulse.delivered_kwh - expected_output * 2.8 / 3600.).abs() < 0.00001);
            assert!((c.pulse.input_kwh * 0.92 - c.pulse.delivered_kwh).abs() < 0.00001);
            assert!((kwh - 80. * 4. / 3600.).abs() < 0.00001);
            assert!((imported(&app) - c.pulse.input_kwh - kwh / 0.92).abs() < 0.00001);
            assert!(!c.is_charging && !c.flow.service && c.allocated_power_kw == 0.);
            assert!(c.rack.modules[0].wear > 0.);
            assert_eq!(
                (
                    c.session_count,
                    c.total_revenue,
                    c.total_energy_delivered_kwh
                ),
                (0, 0., 0.)
            );
            assert_eq!(app.world().resource::<GameState>().sessions_completed, 0);
        }
    }

    #[test]
    fn dispatch_loses_one_drawer_immediately_even_with_an_old_request() {
        let (mut app, customer) = service_session(30);
        let unit = app
            .world()
            .get::<Driver>(customer)
            .unwrap()
            .assigned_charger
            .unwrap();
        let mut c = app.world_mut().get_mut::<Charger>(unit).unwrap();
        c.rack.modules[1].tripped = true;
        assert_eq!(c.requested_power_kw, 80.);
        app.update();
        let c = app.world().get::<Charger>(unit).unwrap();
        assert!((c.current_power_kw - 80. * 2. / 3.).abs() < 0.001);
        assert_eq!(c.flow.slot_kw[1], 0.);
        assert_eq!(c.rack.modules[1].wear, 0.);
        assert_eq!(c.rated_power_kw, 100.);
        assert!(c.rack.modules[0].wear > 0.);
        assert!((c.input_kw(c.current_power_kw) - c.flow.input_kw).abs() < 0.001);
    }

    #[test]
    fn midnight_settles_once_and_waits_for_the_repair_even_past_the_traffic_timeout() {
        let (mut app, customer) = service_session(8);
        app.world_mut().resource_mut::<GameClock>().game_time = 86_399.75;
        app.update();
        let first = imported(&app);
        assert!(first > 0.);
        app.update();
        let sold = imported(&app);
        assert!((sold - 2. * first).abs() < 0.00001);
        assert!(app.world().resource::<GameClock>().day_ending);
        assert_eq!(
            app.world().get::<Driver>(customer).unwrap().state,
            DriverState::Leaving
        );
        app.world_mut()
            .get_mut::<VehicleMovement>(customer)
            .unwrap()
            .phase = MovementPhase::Exited;
        for _ in 0..(31 * 8) {
            app.update();
        }
        let clock = app.world().resource::<GameClock>();
        assert_eq!(clock.game_time, 86_340.);
        assert_eq!(clock.total_game_time, 31.25);
        assert_eq!(imported(&app), sold);
        assert_eq!(app.world().resource::<GameState>().sessions_completed, 1);
        assert!(matches!(
            *app.world().resource::<NextState<AppState>>(),
            NextState::Unchanged
        ));
        app.world_mut()
            .resource_mut::<GameClock>()
            .set_speed(GameSpeed::Fast);
        app.update();
        assert!(matches!(
            *app.world().resource::<NextState<AppState>>(),
            NextState::Pending(AppState::DayEnd)
        ));
        assert_eq!(imported(&app), sold);
    }
}
