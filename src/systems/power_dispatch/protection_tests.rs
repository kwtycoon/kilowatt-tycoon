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
        .add_systems(Update, (power_dispatch_system, power_system).chain());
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
