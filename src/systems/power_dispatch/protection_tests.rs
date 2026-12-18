use super::*;
use crate::{
    components::{LoadPulse, Phase, Transformer},
    events::TransformerWarningEvent,
    resources::{
        ChargerPadType::{self, *},
        GameSpeed,
        SiteArchetype::{self, *},
        SiteState,
    },
    systems::power_system,
};

const ID: SiteId = SiteId(1);

fn site(kind: SiteArchetype, service: f32, bank: &[f32]) -> SiteState {
    let mut site = SiteState::new(ID, kind, String::new(), service, 1., 1, (30, 16));
    for (i, kva) in bank.iter().enumerate() {
        site.grid
            .place_transformer(1 + 3 * i as i32, 1, *kva)
            .unwrap();
    }
    site.service_strategy.target_power_density = 2.;
    site
}

fn setup(site: SiteState, pads: &[ChargerPadType]) -> (App, Vec<Entity>) {
    let mut app = App::new();
    for t in &site.grid.transformers {
        app.world_mut().spawn(Transformer {
            site_id: ID,
            rating_kva: t.kva,
            grid_pos: t.pos,
            ..default()
        });
    }
    let mut sites = MultiSiteManager::default();
    sites.owned_sites.insert(ID, site);
    sites.viewed_site_id = Some(ID);
    let mut time = Time::<()>::default();
    time.advance_by(std::time::Duration::from_millis(100));
    let mut clock = GameClock::default();
    clock.set_speed(GameSpeed::Service);
    clock.game_time = 43200.;
    app.insert_resource(sites)
        .insert_resource(time)
        .insert_resource(clock)
        .init_resource::<SiteConfig>()
        .init_resource::<GameState>()
        .init_resource::<EnvironmentState>()
        .add_message::<TransformerWarningEvent>()
        .add_systems(
            Update,
            (sync_site_supply, power_dispatch_system, power_system).chain(),
        );
    // Reverse spawn order to catch accidental use of ECS order for phases.
    let mut units: Vec<_> = pads
        .iter()
        .enumerate()
        .rev()
        .map(|(i, p)| {
            let c = Charger {
                id: format!("chg_{}", i + 1),
                charger_type: p.to_charger_type(),
                leads: Some(p.lead_set()),
                tier: p.tier(),
                grid_position: Some((i as i32, 6)),
                rated_power_kw: p.power_kw(),
                max_power_kw: p.power_kw(),
                is_charging: true,
                requested_power_kw: p.power_kw(),
                session_start_game_time: Some(i as f32),
                ..default()
            };
            app.world_mut().spawn((c, BelongsToSite::new(ID))).id()
        })
        .collect();
    units.reverse();
    (app, units)
}

fn read(app: &App) -> &SiteState {
    app.world()
        .resource::<MultiSiteManager>()
        .active_site()
        .unwrap()
}
fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.002, "{a} != {b}");
}

#[test]
fn ac_is_pass_through_and_balanced_even_with_missing_dc_and_local_generation() {
    for (kind, kw) in [(ParkingLot, 11.5), (ScooterHub, 10.56)] {
        let mut s = site(kind, 800., &[]);
        s.grid.total_solar_kw = 1500.;
        s.grid.total_battery_kwh = 200.;
        s.grid.total_battery_kw = 100.;
        s.bess_state.soc_kwh = 100.;
        let (mut app, ids) = setup(s, &[L2, DCFC50, L2Nacs, MCS1000, L2]);
        app.update();
        let s = read(&app);
        assert_eq!(s.supply_limit, SupplyLimit::NoTransformer);
        assert!(s.supply.feeds(app.world().get::<Charger>(ids[0]).unwrap()));
        assert!(!s.supply.feeds(app.world().get::<Charger>(ids[1]).unwrap()));
        assert!(s.grid_import.solar_kw > 1000.);
        for (i, phase) in [(0, Phase::A), (2, Phase::B), (4, Phase::C)] {
            let c = app.world().get::<Charger>(ids[i]).unwrap();
            assert_eq!(c.phase, phase);
            close(c.flow.input_kva, kw);
            close(c.flow.input_kw, kw);
            close(c.flow.output_kw, kw);
            close(s.phase_loads.get_load(phase), kw);
        }
        for i in [1, 3] {
            assert_eq!(
                app.world().get::<Charger>(ids[i]).unwrap().flow.output_kw,
                0.
            );
        }
        close(s.grid_import.vehicle_kw, 3. * kw);
        close(s.grid_import.current_kva, 0.);
    }
}

#[test]
fn supply_tracks_idle_service_protection_and_individual_circuits() {
    let (mut app, ids) = setup(site(FleetDepot, 3000., &[500.]), &[L2, DCFC150]);
    let live = |app: &App| {
        let site = read(app);
        [0, 1].map(|i| {
            site.supply
                .feeds(app.world().get::<Charger>(ids[i]).unwrap())
        })
    };
    for id in &ids {
        app.world_mut().get_mut::<Charger>(*id).unwrap().is_charging = false;
    }
    app.update();
    assert_eq!(live(&app), [true, true]);
    close(read(&app).grid_import.gross_load_kva, 0.);
    app.world_mut().get_mut::<Charger>(ids[0]).unwrap().isolated = true;
    app.update();
    assert_eq!(live(&app), [false, true]);
    app.world_mut().get_mut::<Charger>(ids[0]).unwrap().isolated = false;
    let w = app.world_mut();
    let bank = w
        .query_filtered::<Entity, With<Transformer>>()
        .single(w)
        .unwrap();
    w.get_mut::<Transformer>(bank).unwrap().on_fire = true;
    app.update();
    assert_eq!(live(&app), [false, false]);
    assert_eq!(read(&app).supply_limit, SupplyLimit::Shutdown);
    let mut t = app.world_mut().get_mut::<Transformer>(bank).unwrap();
    t.on_fire = false;
    t.destroyed = true;
    for id in &ids {
        let mut charger = app.world_mut().get_mut::<Charger>(*id).unwrap();
        charger.is_charging = true;
        charger.requested_power_kw = charger.rated_power_kw;
    }
    app.update();
    assert_eq!(live(&app), [false, false]);
    close(read(&app).grid_import.gross_load_kva, 0.);
    // The dead unit is gone, but even the direct AC path must stay off.
    app.world_mut().despawn(bank);
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .grid
        .sell(1, 1)
        .unwrap();
    app.update();
    assert_eq!(live(&app), [false, false]);
    close(read(&app).grid_import.gross_load_kva, 0.);
    close(read(&app).voltage_state.current_voltage_pct, 0.);
    assert_eq!(read(&app).supply_limit, SupplyLimit::Shutdown);
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .grid
        .place_transformer(4, 1, 500.)
        .unwrap();
    app.world_mut().spawn(Transformer {
        site_id: ID,
        grid_pos: (4, 1),
        rating_kva: 500.,
        ..default()
    });
    app.update();
    assert_eq!(live(&app), [true, true]);
    assert!(read(&app).grid_import.vehicle_kw > 150.);
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .grid_capacity_kva = 0.;
    app.update();
    assert_eq!(live(&app), [false, false]);
    close(read(&app).grid_import.gross_load_kva, 0.);
}

#[test]
fn managed_dc_bank_shares_input_and_does_not_heat_from_ac() {
    for bank in [
        vec![100.],
        vec![500.],
        vec![1000.],
        vec![2500.],
        vec![500., 1000., 100.],
    ] {
        let total: f32 = bank.iter().sum();
        let (mut app, ids) = setup(
            site(FleetDepot, 3000., &bank),
            &[MCS1000, L2, MCS1000, MCS1000],
        );
        app.update();
        let s = read(&app);
        assert_eq!(s.supply_limit, SupplyLimit::Transformer);
        close(s.grid_import.gross_load_kva, total + 11.5);
        close(s.phase_loads.phase_a_kva, total / 3. + 11.5);
        close(s.phase_loads.phase_b_kva, total / 3.);
        close(s.phase_loads.phase_c_kva, total / 3.);
        close(
            app.world().get::<Charger>(ids[0]).unwrap().flow.output_kw,
            (total * 0.96 * 0.95).min(1000.),
        );
        let world = app.world_mut();
        for t in world.query::<&Transformer>().iter(world) {
            close(t.current_load_kva, t.rating_kva);
        }
    }
}

#[test]
fn density_recovers_derating_without_defeating_phase_or_input_limits() {
    let mut s = site(GasStation, 500., &[2500.]);
    s.grid.total_solar_kw = 240.;
    s.grid.total_battery_kwh = 400.;
    s.grid.total_battery_kw = 200.;
    s.bess_state.soc_kwh = 200.;
    s.hacker_overload_remaining_secs = 300.;
    let (mut app, ids) = setup(s, &[L2, DCFC350Mixed, DCFC350Nacs]);
    app.update();
    let s = read(&app);
    assert_eq!(s.supply_limit, SupplyLimit::Phase);
    close(s.phase_loads.phase_a_kva, 500. / 3.);
    close(s.grid_import.gross_load_kva, 500. - 2. * 11.5);
    assert!(s.grid_import.solar_kw > 0. && s.grid_import.bess_kw > 0.);
    close(
        app.world().get::<Charger>(ids[1]).unwrap().flow.output_kw,
        350.,
    );
    let mut s = site(FleetDepot, 3000., &[2500.]);
    s.hacker_overload_remaining_secs = 300.;
    let (mut app, ids) = setup(s, &[DCFC100]);
    {
        let mut c = app.world_mut().get_mut::<Charger>(ids[0]).unwrap();
        for m in &mut c.rack.modules {
            m.wear = 0.8;
        }
    }
    app.update();
    let c = app.world().get::<Charger>(ids[0]).unwrap();
    assert!(c.flow.output_kw > c.get_derated_power() && c.flow.output_kw < 100.);
    close(c.flow.input_kva, 138. * 480. * 1.7320508 / 1000.);
    assert_eq!(read(&app).supply_limit, SupplyLimit::Cabinet);
}

#[test]
fn isolated_paths_and_failed_supply_block_the_service_rig() {
    let mut s = site(FleetDepot, 3000., &[100.]);
    s.hacker_overload_remaining_secs = 300.;
    let (mut app, ids) = setup(s, &[DCFC350, DCFC350]);
    let id = ids[0];
    {
        let mut c = app.world_mut().get_mut::<Charger>(id).unwrap();
        c.is_charging = false;
        c.connectors.service = true;
        c.pulse = LoadPulse {
            seconds_left: 0.05,
            target_kw: 350.,
            ..default()
        };
        c.isolated = true;
    }
    app.world_mut().get_mut::<Charger>(ids[1]).unwrap().isolated = true;
    app.update();
    close(read(&app).grid_import.gross_load_kva, 0.);
    app.world_mut().get_mut::<Charger>(id).unwrap().isolated = false;
    app.update();
    close(read(&app).grid_import.gross_load_kva, 50.);
    close(read(&app).grid_import.vehicle_kw, 0.);
    close(
        app.world().get::<Charger>(id).unwrap().pulse.peak_kw,
        100. * 0.95 * 0.96,
    );
    app.world_mut().get_mut::<Charger>(ids[1]).unwrap().isolated = false;
    let w = app.world_mut();
    w.query::<&mut Transformer>()
        .single_mut(w)
        .unwrap()
        .destroyed = true;
    app.update();
    close(read(&app).grid_import.gross_load_kva, 0.);
    assert_eq!(read(&app).supply_limit, SupplyLimit::Shutdown);
}

#[test]
fn full_fleet_pressure_still_heats_the_bank_while_a_starter_stays_cool() {
    for (count, critical) in [(2, false), (24, true)] {
        let mut s = site(FleetDepot, 3000., &[500.]);
        s.service_strategy.target_power_density = 1.;
        let (mut app, _) = setup(s, &vec![DCFC150; count]);
        let mut critical_time = 0.;
        for _ in 0..600 {
            app.update();
            let w = app.world_mut();
            let t = w.query::<&Transformer>().single(w).unwrap();
            assert!(t.current_load_kva <= 500.002);
            if t.is_critical() {
                critical_time += 0.1;
            }
        }
        assert_eq!(
            critical_time > Transformer::FIRE_IGNITION_OVERLOAD_SECONDS,
            critical
        );
    }
}

#[test]
fn sustained_dc_load_dispatches_one_crew_and_finishes_suppression_after_midnight() {
    use crate::{
        events::{TransformerFireEvent, TransformerOverloadWarningEvent},
        resources::ImageAssets,
        states::AppState,
        systems::{
            EmergencyFiretruck, FiretruckPhase, day_ending_system,
            dispatch_firetrucks_to_transformer_fires, time_system,
            update_emergency_firetruck_response, update_transformer_overload_fire_state,
        },
    };

    for speed in [GameSpeed::Normal, GameSpeed::Fast] {
        let mut s = site(FleetDepot, 3000., &[500.]);
        s.service_strategy.target_power_density = 1.;
        let (mut app, _) = setup(s, &[DCFC150; 24]);
        app.init_resource::<NextState<AppState>>()
            .init_resource::<ImageAssets>()
            .init_resource::<Assets<Image>>()
            .add_message::<TransformerFireEvent>()
            .add_message::<TransformerOverloadWarningEvent>()
            .add_systems(Update, time_system.before(power_dispatch_system))
            .add_systems(
                Update,
                (
                    update_transformer_overload_fire_state,
                    dispatch_firetrucks_to_transformer_fires,
                    update_emergency_firetruck_response,
                    sync_site_supply,
                    day_ending_system,
                )
                    .chain()
                    .after(power_system),
            );
        // Run the real dispatch and thermal model from a cold start. Leave
        // enough of the day to ignite, but not enough to finish spraying.
        let mut clock = app.world_mut().resource_mut::<GameClock>();
        clock.set_speed(speed);
        clock.game_time = 2. * 3600.;
        let game = app.world().resource::<GameState>();
        let (cash, reputation) = (game.cash, game.reputation);
        let mut engines = app.world_mut().query::<(Entity, &EmergencyFiretruck)>();
        let mut phases = Vec::new();
        let mut engine = None;
        let mut spraying_at_close = false;
        for _ in 0..900 {
            app.update();
            let w = app.world();
            let closing = w.resource::<GameClock>().day_ending;
            let mut trucks = engines.iter(w);
            if let Some((id, truck)) = trucks.next() {
                assert!(trucks.next().is_none());
                assert_eq!(*engine.get_or_insert(id), id);
                if phases.last() != Some(&truck.phase) {
                    phases.push(truck.phase);
                }
                spraying_at_close |= closing && truck.phase == FiretruckPhase::Spraying;
                assert!(matches!(
                    *w.resource::<NextState<AppState>>(),
                    NextState::Unchanged
                ));
            } else if matches!(
                *w.resource::<NextState<AppState>>(),
                NextState::Pending(AppState::DayEnd)
            ) {
                break;
            }
        }
        use FiretruckPhase::*;
        assert_eq!(phases, [Responding, Spraying, Returning]);
        assert!(spraying_at_close);
        let w = app.world_mut();
        assert!(matches!(
            *w.resource::<NextState<AppState>>(),
            NextState::Pending(AppState::DayEnd)
        ));
        let bank = w.query::<&Transformer>().single(w).unwrap();
        assert!(bank.destroyed && !bank.on_fire && !bank.firetruck_dispatched);
        let game = w.resource::<GameState>();
        assert_eq!(game.cash, cash - 5_000.);
        assert_eq!(game.reputation, reputation - 10);
        assert_eq!(
            game.ledger.journal.last().unwrap().narration.as_str(),
            "Transformer fire fine"
        );
    }
}

#[test]
fn a_frozen_temperature_cannot_ignite_a_closed_station() {
    use crate::{
        events::{TransformerFireEvent, TransformerOverloadWarningEvent},
        systems::update_transformer_overload_fire_state,
    };
    let (mut app, _) = setup(site(FleetDepot, 3000., &[500.]), &[]);
    app.add_message::<TransformerFireEvent>()
        .add_message::<TransformerOverloadWarningEvent>()
        .add_systems(
            Update,
            update_transformer_overload_fire_state.after(power_system),
        );
    let w = app.world_mut();
    w.resource_mut::<GameClock>().day_ending = true;
    let mut bank = w.query::<&mut Transformer>().single_mut(w).unwrap();
    bank.current_temp_c = 100.;
    bank.overload_seconds = Transformer::FIRE_IGNITION_OVERLOAD_SECONDS - 0.05;
    app.update();
    let w = app.world_mut();
    assert!(!w.query::<&Transformer>().single(w).unwrap().on_fire);
}
