//! Exercise the real incident, dispatch and operator systems without a window.
use super::{
    hacker_attack_system, hero_repair_system, incident, reconcile_repair_requests_system,
    robber_stealing_system, technician_repair_system,
};
use crate::{components::*, events::*, resources::*};
use bevy::prelude::*;
use std::time::Duration;

const SITE: SiteId = SiteId(1);
const OTHER: SiteId = SiteId(2);

fn site(id: SiteId) -> SiteState {
    let mut s = SiteState::new(
        id,
        SiteArchetype::GasStation,
        "Express".into(),
        500.,
        50.,
        2,
        (8, 8),
    );
    s.grid = SiteGrid::new(8, 8);
    for x in [2, 4] {
        s.grid.set_tile_content(x, 2, TileContent::ParkingBaySouth);
        s.grid.set_tile_content(x, 3, TileContent::ChargerPad);
        s.grid.place_charger(x, 2, ChargerPadType::DCFC150).unwrap();
    }
    s
}

fn charger(app: &mut App, site: SiteId, x: i32) -> Entity {
    app.world_mut()
        .spawn((
            Charger {
                id: format!("chg_{x}"),
                rated_power_kw: 150.,
                grid_position: Some((x, 3)),
                ..default()
            },
            BelongsToSite::new(site),
            Transform::default(),
        ))
        .id()
}

fn station() -> (App, Entity) {
    let mut app = App::new();
    let mut sites = MultiSiteManager::default();
    for id in [SITE, OTHER] {
        sites.owned_sites.insert(id, site(id));
    }
    sites.switch_to_site(SITE).unwrap();
    app.add_plugins(EventsPlugin)
        .insert_resource(sites)
        .init_resource::<HeroAssignment>()
        .init_resource::<GameState>()
        .init_resource::<Time>()
        .init_resource::<GameClock>()
        .init_resource::<ImageAssets>()
        .init_resource::<Assets<Image>>()
        .init_resource::<TechnicianState>()
        .init_resource::<PlayerProfile>()
        .init_resource::<RepairRequestRegistry>()
        .add_systems(
            Update,
            (
                hacker_attack_system,
                robber_stealing_system,
                reconcile_repair_requests_system,
                technician_repair_system,
                hero_repair_system,
            )
                .chain(),
        );
    let id = charger(&mut app, SITE, 2);
    (app, id)
}

fn step(app: &mut App, dt: f32) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(dt));
    app.update();
}

fn hacker(app: &mut App, target: Entity, phase: HackerPhase) -> Entity {
    app.world_mut()
        .spawn((
            HackerTarget(target),
            BelongsToSite::new(SITE),
            Hacker {
                target_site: SITE,
                target_pos: Vec2::ZERO,
                phase,
                attack_type: HackerAttackType::CableCut,
                hack_timer: 1.,
                move_target: Vec2::ZERO,
                name: "Test",
                variant: HackerVariant::Green,
                anim_timer: 0.,
                base_y: 0.,
            },
        ))
        .id()
}

fn thief(app: &mut App, target: Entity, phase: RobberPhase) -> Entity {
    app.world_mut()
        .spawn((
            BelongsToSite::new(SITE),
            Robber {
                target_charger: target,
                phase,
                steal_timer: 1.,
                move_target: Vec2::ZERO,
                name: "Test",
                variant: RobberVariant::Pink,
                anim_timer: 0.,
                base_y: 0.,
            },
        ))
        .id()
}

fn guarded(app: &mut App, id: Entity) {
    app.world_mut()
        .resource_mut::<HeroAssignment>()
        .assign(SITE, id);
}
fn repair(app: &mut App, id: Entity) {
    let pad = cabinet(app, id).grid_position.unwrap();
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .parts_cart
        .stop = CartStop::Bay(pad);
    app.world_mut()
        .resource_mut::<HeroAssignment>()
        .assign_repair(SITE, id);
}
fn cabinet(app: &App, id: Entity) -> &Charger {
    app.world().get::<Charger>(id).unwrap()
}
fn hero(app: &App) -> &HeroAssignment {
    app.world().resource::<HeroAssignment>()
}
fn cash(app: &App) -> f32 {
    app.world().resource::<GameState>().cash
}

#[test]
fn guard_deters_approach_and_final_tick_at_the_selected_cabinet_only() {
    for approaching in [true, false] {
        let (mut app, id) = station();
        let next = charger(&mut app, SITE, 4);
        guarded(&mut app, id);
        let h = hacker(
            &mut app,
            id,
            if approaching {
                HackerPhase::Infiltrating
            } else {
                HackerPhase::Hacking
            },
        );
        let t = thief(
            &mut app,
            id,
            if approaching {
                RobberPhase::WalkingToCharger
            } else {
                RobberPhase::Stealing
            },
        );
        let price = hacker(&mut app, id, HackerPhase::Hacking);
        app.world_mut()
            .get_mut::<Hacker>(price)
            .unwrap()
            .attack_type = HackerAttackType::PriceSlash;
        let successful = thief(&mut app, next, RobberPhase::Stealing);
        step(&mut app, 0.1);
        assert!(app.world().get::<StolenCable>(successful).is_some());
        assert!(app.world().get::<StolenCable>(t).is_none());
        for actor in [h, price] {
            assert_eq!(
                app.world().get::<Hacker>(actor).unwrap().phase,
                HackerPhase::Fleeing
            );
        }
        assert_eq!(
            app.world().get::<Robber>(t).unwrap().phase,
            RobberPhase::Fleeing
        );
        assert!(cabinet(&app, id).can_accept_driver());
        assert_eq!(
            cabinet(&app, next).current_fault,
            Some(FaultType::CableTheft)
        );
        assert!(
            app.world()
                .resource::<Messages<HackerAttackEvent>>()
                .is_empty()
        );
    }
}

#[test]
fn contact_reservation_and_recycled_or_foreign_targets_abort_a_cut() {
    for case in 0..7 {
        let (mut app, id) = station();
        let target = if case == 0 {
            charger(&mut app, OTHER, 2)
        } else {
            id
        };
        let h = hacker(&mut app, target, HackerPhase::Hacking);
        step(&mut app, 0.005);
        let mut live = target;
        match case {
            0 => {}
            1 => {
                app.world_mut().despawn(id);
                live = charger(&mut app, SITE, 2);
            }
            2 => {
                app.world_mut().spawn((
                    Driver {
                        assigned_bay: Some((2, 2)),
                        state: DriverState::Arriving,
                        ..default()
                    },
                    BelongsToSite::new(SITE),
                ));
            }
            3 => {
                app.world_mut().spawn(ConnectorOperation {
                    charger: id,
                    phase: PlugPhase::Fitting,
                });
            }
            4 => app
                .world_mut()
                .get_mut::<Charger>(id)
                .unwrap()
                .mate_connector(0, 10.),
            5 => app.world_mut().get_mut::<Charger>(id).unwrap().is_charging = true,
            _ => {
                app.world_mut().entity_mut(h).remove::<HackerTarget>();
            }
        }
        step(&mut app, 0.1);
        assert_eq!(
            app.world().get::<Hacker>(h).unwrap().phase,
            HackerPhase::Fleeing
        );
        assert_eq!(cabinet(&app, live).current_fault, None, "case {case}");
        assert!(app.world().get::<SeveredCable>(live).is_none());
        assert!(
            app.world()
                .resource::<Messages<ChargerFaultEvent>>()
                .is_empty()
        );
    }
}

#[test]
fn physical_protection_combines_cable_and_cameras() {
    let mut s = site(SITE);
    let mut c = Charger::default();
    assert_eq!(incident::vulnerability(&c, &s), 1.);
    c.anti_theft_cable = true;
    assert_eq!(incident::vulnerability(&c, &s), 0.4);
    s.grid.place_security_system(5, 4).unwrap();
    assert!((incident::vulnerability(&c, &s) - 0.24).abs() < 0.001);
}

#[test]
fn cut_repair_resolves_one_request_and_bills_parts_once() {
    let (mut app, id) = station();
    let initial = cash(&app);
    hacker(&mut app, id, HackerPhase::Hacking);
    step(&mut app, 0.1);
    let c = cabinet(&app, id);
    assert_eq!(c.current_fault, Some(FaultType::CableDamage));
    assert!(c.fault_is_detected && app.world().get::<SeveredCable>(id).is_some());
    assert_eq!(HeroAssignment::repair_cost(c), Some(350.));
    // Even a successful remote command cannot restore a severed lead.
    let mut cut = app.world_mut().get_mut::<Charger>(id).unwrap();
    for action in [RemoteAction::HardReboot, RemoteAction::ReleaseConnector] {
        super::try_execute_action(&mut cut, action, 0.).unwrap();
        assert_eq!(cut.current_fault, Some(FaultType::CableDamage));
        assert!(!cut.is_restarting());
    }
    let request = app
        .world()
        .resource::<RepairRequestRegistry>()
        .active_request_id_for_charger(id)
        .unwrap();
    assert_eq!(
        app.world().resource::<Messages<ChargerFaultEvent>>().len(),
        1
    );
    assert_eq!(
        app.world().resource::<Messages<HackerAttackEvent>>().len(),
        1
    );
    guarded(&mut app, id);
    step(&mut app, 7.);
    assert_eq!(cash(&app), initial);
    assert_eq!(hero(&app).activity, HeroActivity::Guarding);
    repair(&mut app, id);
    step(&mut app, 1.);
    assert_eq!(hero(&app).activity, HeroActivity::Repairing);
    let progress = hero(&app).progress();
    assert!(progress > 0. && progress < 1.);
    app.world_mut().resource_mut::<GameClock>().pause();
    step(&mut app, 9.);
    assert_eq!(hero(&app).progress(), progress);
    app.world_mut()
        .resource_mut::<GameClock>()
        .set_speed(GameSpeed::Normal);
    step(&mut app, 5.);
    assert!(cabinet(&app, id).can_accept_driver());
    assert!(app.world().get::<SeveredCable>(id).is_none());
    assert_eq!(
        app.world()
            .resource::<RepairRequestRegistry>()
            .get(request)
            .unwrap()
            .status,
        RepairRequestStatus::Resolved
    );
    assert_eq!(
        app.world()
            .resource::<Messages<ChargerFaultResolvedEvent>>()
            .len(),
        1
    );
    assert_eq!(
        app.world()
            .resource::<Messages<RepairCompleteEvent>>()
            .len(),
        1
    );
    assert_eq!(
        app.world()
            .resource::<GameState>()
            .daily_history
            .current_day
            .dispatches,
        0
    );
    app.world_mut()
        .get_mut::<Charger>(id)
        .unwrap()
        .current_fault = Some(FaultType::CableTheft);
    step(&mut app, 7.);
    assert_eq!(cash(&app), initial - 350.);
    assert_eq!(cabinet(&app, id).current_fault, Some(FaultType::CableTheft));
    assert!(app.world().resource::<GameState>().ledger.is_balanced());
}

#[test]
fn theft_uses_rated_replacement_and_warranty_with_no_charge_on_interruption() {
    for (warranty, price) in [
        (WarrantyTier::None, 1750.),
        (WarrantyTier::Comprehensive, 0.),
    ] {
        let (mut app, id) = station();
        let initial = cash(&app);
        app.world_mut()
            .resource_mut::<MultiSiteManager>()
            .active_site_mut()
            .unwrap()
            .service_strategy
            .warranty_tier = warranty;
        thief(&mut app, id, RobberPhase::Stealing);
        step(&mut app, 0.1);
        assert_eq!(HeroAssignment::repair_cost(cabinet(&app, id)), Some(1750.));
        repair(&mut app, id);
        let op = app
            .world_mut()
            .spawn(ConnectorOperation {
                charger: id,
                phase: PlugPhase::Returning,
            })
            .id();
        step(&mut app, 10.);
        assert_eq!(hero(&app).activity, HeroActivity::Waiting);
        assert_eq!(hero(&app).cost, price);
        app.world_mut().despawn(op);
        step(&mut app, 1.);
        app.world_mut().resource_mut::<HeroAssignment>().clear();
        step(&mut app, 9.);
        assert_eq!(cash(&app), initial);
        repair(&mut app, id);
        step(&mut app, 7.);
        assert!(cabinet(&app, id).can_accept_driver());
        assert_eq!(cash(&app), initial - price);
        assert_eq!(cabinet(&app, id).total_repair_opex, price);
        assert!(app.world().resource::<GameState>().ledger.is_balanced());
    }
}

#[test]
fn field_work_needs_a_parked_cart_and_draws_one_kit_only_at_completion() {
    let (mut app, id) = station();
    let initial = cash(&app);
    let cart = |app: &App| {
        app.world()
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
            .parts_cart
    };
    app.world_mut()
        .get_mut::<Charger>(id)
        .unwrap()
        .current_fault = Some(FaultType::GroundFault);
    app.world_mut()
        .resource_mut::<HeroAssignment>()
        .assign_repair(SITE, id);
    step(&mut app, 8.);
    assert_eq!(cash(&app), initial);
    assert!(cart(&app).full());
    assert_eq!(hero(&app).activity, HeroActivity::Guarding);
    repair(&mut app, id);
    step(&mut app, 0.1);
    assert!(cart(&app).full());
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .parts_cart
        .stop = CartStop::Locker;
    step(&mut app, 8.);
    assert!(cart(&app).full());
    assert_eq!(cash(&app), initial);
    repair(&mut app, id);
    step(&mut app, 8.);
    assert!(!cart(&app).has(Spare::Kit));
    assert!(cart(&app).has(Spare::Cable));
    assert_eq!(cash(&app), initial - 200.);
    assert_eq!(cabinet(&app, id).current_fault, None);
    app.world_mut()
        .get_mut::<Charger>(id)
        .unwrap()
        .current_fault = Some(FaultType::GroundFault);
    repair(&mut app, id);
    step(&mut app, 8.);
    assert_eq!(cash(&app), initial - 200.);
    assert_eq!(
        cabinet(&app, id).current_fault,
        Some(FaultType::GroundFault)
    );
}

#[test]
fn low_cash_needs_new_approval_and_the_hero_restarts_software_faults_for_free() {
    let (mut app, id) = station();
    app.world_mut()
        .resource_mut::<GameState>()
        .reset_with_cash(100.);
    app.world_mut()
        .get_mut::<Charger>(id)
        .unwrap()
        .current_fault = Some(FaultType::GroundFault);
    repair(&mut app, id);
    step(&mut app, 8.);
    assert_eq!(hero(&app).activity, HeroActivity::NeedsFunds);
    app.world_mut()
        .resource_mut::<GameState>()
        .add_charging_revenue(500.);
    step(&mut app, 8.);
    assert_eq!(cash(&app), 600.);
    repair(&mut app, id);
    step(&mut app, 8.);
    assert_eq!(cash(&app), 400.);
    app.world_mut()
        .get_mut::<Charger>(id)
        .unwrap()
        .current_fault = Some(FaultType::PaymentError);
    assert_eq!(HeroAssignment::repair_cost(cabinet(&app, id)), None);
    assert!(HeroAssignment::can_restart(cabinet(&app, id)));
    // No network is needed at the cabinet.
    app.world_mut().get_mut::<Charger>(id).unwrap().link = kwt_engine::rf::LinkState::Offline;
    repair(&mut app, id);
    step(&mut app, 1.);
    assert!(hero(&app).restarting());
    assert_eq!(
        cabinet(&app, id).current_fault,
        Some(FaultType::PaymentError)
    );
    step(&mut app, 1.5);
    assert_eq!(cabinet(&app, id).current_fault, None);
    assert_eq!(cash(&app), 400.);
    assert_eq!(hero(&app).activity, HeroActivity::Guarding);
}

#[test]
fn a_probe_on_the_wrong_panel_cannot_advance_or_pay_for_a_repair() {
    let (mut app, id) = station();
    let next = charger(&mut app, SITE, 4);
    app.world_mut()
        .get_mut::<Charger>(id)
        .unwrap()
        .current_fault = Some(FaultType::GroundFault);
    app.insert_resource(ServiceContact {
        viewed: Some(SITE),
        panel: Some(next),
        operator: Some((id, next)),
        ..default()
    });
    let initial = cash(&app);
    repair(&mut app, id);
    step(&mut app, 60.);
    assert_eq!(hero(&app).activity, HeroActivity::Preparing);
    assert_eq!(hero(&app).progress(), 0.);
    assert_eq!(cash(&app), initial);
    app.world_mut().resource_mut::<ServiceContact>().panel = Some(id);
    step(&mut app, 0.5);
    assert_eq!(hero(&app).activity, HeroActivity::Repairing);
    let worked = hero(&app).elapsed;
    assert!(worked > 0.);
    app.world_mut().resource_mut::<ServiceContact>().panel = None;
    step(&mut app, 60.);
    assert_eq!(hero(&app).elapsed, worked);
    assert_eq!(cash(&app), initial);
    app.world_mut().resource_mut::<ServiceContact>().panel = Some(id);
    step(&mut app, 6.);
    assert!(cabinet(&app, id).can_accept_driver());
    assert!(cash(&app) < initial);
}

#[test]
fn paid_dispatch_works_alone_even_with_a_guard_at_the_panel() {
    let (mut app, id) = station();
    let next = charger(&mut app, SITE, 4);
    app.world_mut()
        .get_mut::<Charger>(id)
        .unwrap()
        .current_fault = Some(FaultType::GroundFault);
    let request = app
        .world_mut()
        .resource_mut::<RepairRequestRegistry>()
        .create_or_update_for_fault(
            id,
            "chg_2".into(),
            SITE,
            FaultType::GroundFault,
            0.,
            RepairRequestSource::ManualDispatch,
        );
    app.world_mut()
        .resource_mut::<RepairRequestRegistry>()
        .mark_dispatch_costs_recorded(request);
    app.world_mut().resource_mut::<TechnicianState>().mode = TechnicianMode::Repairing {
        request_id: request,
        charger_entity: id,
        site_id: SITE,
        repair_remaining: 900.,
    };
    app.world_mut().spawn((
        Technician {
            target_charger: id,
            phase: TechnicianPhase::Working,
            work_timer: 0.,
            target_bay: None,
        },
        TechnicianMovement {
            phase: TechnicianPhase::Working,
            ..default()
        },
        TechnicianEmotion::default(),
        BelongsToSite::new(SITE),
    ));
    let initial = cash(&app);
    guarded(&mut app, next);
    step(&mut app, 0.1);
    let tech = app.world().resource::<TechnicianState>();
    assert_eq!(tech.repair_remaining(), Some(756.));
    guarded(&mut app, id);
    app.insert_resource(crate::resources::TechnicianApproach(Some(id)));
    step(&mut app, 0.1);
    let tech = app.world().resource::<TechnicianState>();
    assert_eq!(tech.job_time_elapsed, 144.);
    assert_eq!(tech.repair_remaining(), Some(756.));
    assert_eq!(hero(&app).activity, HeroActivity::Guarding);
    app.insert_resource(crate::resources::TechnicianApproach(None));
    step(&mut app, 0.1);
    let tech = app.world().resource::<TechnicianState>();
    assert_eq!(tech.repair_remaining(), Some(612.));
    assert_eq!(tech.job_time_elapsed, 288.);
    assert_eq!(hero(&app).activity, HeroActivity::Guarding);
    app.insert_resource(ServiceContact {
        viewed: Some(SITE),
        panel: Some(id),
        ..default()
    });
    step(&mut app, 0.1);
    let tech = app.world().resource::<TechnicianState>();
    assert_eq!(tech.repair_remaining(), Some(468.));
    assert_eq!(tech.job_time_elapsed, 432.);
    assert_eq!(hero(&app).activity, HeroActivity::Guarding);
    assert_eq!(cash(&app), initial);
    // A failed or interrupted technician attempt already bought the parts.
    app.world_mut().resource_mut::<TechnicianState>().set_idle();
    repair(&mut app, id);
    step(&mut app, 8.);
    assert!(cabinet(&app, id).can_accept_driver());
    assert_eq!(cash(&app), initial);
}

#[test]
fn warranty_change_or_fault_replacement_cancels_the_existing_order() {
    for replace in [false, true] {
        let (mut app, id) = station();
        let initial = cash(&app);
        app.world_mut()
            .resource_mut::<MultiSiteManager>()
            .active_site_mut()
            .unwrap()
            .service_strategy
            .warranty_tier = WarrantyTier::Premium;
        app.world_mut()
            .get_mut::<Charger>(id)
            .unwrap()
            .current_fault = Some(FaultType::GroundFault);
        repair(&mut app, id);
        step(&mut app, 1.);
        assert_eq!(hero(&app).cost, 0.);
        if replace {
            app.world_mut()
                .get_mut::<Charger>(id)
                .unwrap()
                .current_fault = Some(FaultType::CableTheft);
        } else {
            app.world_mut()
                .resource_mut::<MultiSiteManager>()
                .active_site_mut()
                .unwrap()
                .service_strategy
                .warranty_tier = WarrantyTier::None;
        }
        step(&mut app, 9.);
        assert!(cabinet(&app, id).current_fault.is_some());
        assert_eq!(hero(&app).activity, HeroActivity::Guarding);
        assert_eq!(cash(&app), initial);
        app.world_mut().despawn(id);
        step(&mut app, 0.1);
        assert_eq!(hero(&app).target(), None);
    }
}

/// A released lock is not a free refurbishment, including on the final
/// cycle of a worn-out lead. Only a second, paid job can replace the head.
#[test]
fn trapped_vehicle_needs_a_local_helper_and_keeps_its_actual_connector() {
    for worn_out in [false, true] {
        let (mut app, id) = station();
        let initial = cash(&app);
        let other = charger(&mut app, SITE, 4);
        let before = {
            let mut unit = app.world_mut().get_mut::<Charger>(id).unwrap();
            unit.connector_jam_chance = 1.;
            unit.mate_connector(1, 10.);
            unit.apply_contact_load(42., 138.);
            unit.operating_hours = 97.;
            if worn_out {
                unit.connectors.heads[1].latch = 1.;
            }
            unit.is_charging = true;
            unit.requested_power_kw = 150.;
            unit.current_power_kw = 138.;
            unit.allocated_power_kw = 138.;
            assert!(!super::check_connector_jam(&mut unit, 10., true));
            assert!(super::check_connector_jam(&mut unit, 10., false));
            assert_eq!(unit.current_fault, Some(FaultType::StuckConnector));
            assert_eq!(HeroAssignment::repair_cost(&unit), Some(0.));
            assert!(unit.fault_discovered && unit.fault_is_detected && unit.connectors.jammed);
            assert_eq!(unit.fault_detected_at, Some(10.));
            assert_eq!(
                (
                    unit.requested_power_kw,
                    unit.current_power_kw,
                    unit.allocated_power_kw
                ),
                (0., 0., 0.)
            );
            for action in [
                RemoteAction::ReleaseConnector,
                RemoteAction::SoftReboot,
                RemoteAction::HardReboot,
            ] {
                super::try_execute_action(&mut unit, action, 0.).unwrap();
                assert_eq!(unit.current_fault, Some(FaultType::StuckConnector));
                assert!(!unit.is_restarting());
            }
            super::release_connector(&mut unit, 11.);
            assert_eq!(unit.connectors.engaged, Some(1));
            unit.connectors.heads
        };
        let visitor = app
            .world_mut()
            .spawn(ConnectorOperation {
                charger: id,
                phase: PlugPhase::Returning,
            })
            .id();
        guarded(&mut app, id);
        step(&mut app, 8.);
        assert_eq!(hero(&app).activity, HeroActivity::Waiting);
        assert!(cabinet(&app, id).connectors.jammed);
        app.world_mut()
            .get_mut::<ConnectorOperation>(visitor)
            .unwrap()
            .phase = PlugPhase::Stuck;
        guarded(&mut app, other);
        step(&mut app, 600.);
        assert!(!cabinet(&app, id).can_accept_driver());
        assert!(cabinet(&app, id).connectors.jammed);
        guarded(&mut app, id);
        // A cabinet guard, a different visitor and the other worker all
        // have the wrong grip. No amount of waiting can unlatch this plug.
        app.insert_resource(ServiceContact {
            viewed: Some(SITE),
            panel: Some(id),
            operator: Some((id, other)),
            technician: Some((id, visitor)),
        });
        step(&mut app, 600.);
        assert_eq!(hero(&app).activity, HeroActivity::Waiting);
        assert_eq!(hero(&app).progress(), 0.);
        assert!(cabinet(&app, id).connectors.jammed);
        app.world_mut().resource_mut::<ServiceContact>().operator = Some((id, visitor));
        step(&mut app, 0.4);
        assert!(hero(&app).releasing_connector());
        let progress = hero(&app).progress();
        app.world_mut().resource_mut::<GameClock>().pause();
        step(&mut app, 100.);
        assert_eq!(hero(&app).progress(), progress);
        guarded(&mut app, other);
        app.world_mut().resource_mut::<GameClock>().resume();
        step(&mut app, 100.);
        assert!(cabinet(&app, id).connectors.jammed);
        guarded(&mut app, id);
        step(&mut app, 0.1);
        assert!(hero(&app).progress() < progress);
        step(&mut app, 2.);
        let c = cabinet(&app, id);
        assert!(!c.connectors.jammed && c.current_fault.is_none());
        assert_eq!(c.connectors.engaged, Some(1));
        assert_eq!(c.connectors.heads, before);
        assert_eq!(c.operating_hours, 97.);
        assert_eq!(cash(&app), initial);
        assert_eq!(hero(&app).activity, HeroActivity::Guarding);
        assert_eq!(
            app.world()
                .resource::<Messages<RepairCompleteEvent>>()
                .len(),
            1
        );
        assert!(
            app.world()
                .resource::<RepairRequestRegistry>()
                .active_for_charger(id)
                .is_none()
        );
        super::release_connector(&mut app.world_mut().get_mut::<Charger>(id).unwrap(), 20.);
        step(&mut app, 10.);
        let c = cabinet(&app, id);
        assert_eq!(c.current_fault, worn_out.then_some(FaultType::CableDamage));
        assert_eq!(c.connectors.engaged, None);
        assert_eq!(c.connectors.heads, before);
        assert_eq!(cash(&app), initial);
    }
}

#[test]
fn standard_dispatch_locks_the_hero_rate_and_only_marks_up_time() {
    use bevy::ecs::system::RunSystemOnce;
    for kind in CharacterKind::all() {
        for (worked, watching, stays, rate) in [
            (false, false, false, TechnicianRate::Standard),
            (false, true, false, TechnicianRate::Watching(kind)),
            (false, true, true, TechnicianRate::Watching(kind)),
            (true, false, false, TechnicianRate::PriorWork(kind)),
            (true, true, true, TechnicianRate::PriorWork(kind)),
        ] {
            let (mut app, id) = station();
            app.world_mut().resource_mut::<PlayerProfile>().character = Some(kind);
            app.world_mut()
                .resource_mut::<MultiSiteManager>()
                .active_site_mut()
                .unwrap()
                .service_strategy
                .warranty_tier = WarrantyTier::None;
            if watching {
                guarded(&mut app, id);
            }
            let w = app.world_mut();
            let mut c = w.get_mut::<Charger>(id).unwrap();
            c.current_fault = Some(FaultType::GroundFault);
            c.last_hero_service = worked.then_some(kind);
            c.fault_occurred_at = Some(0.);
            let request = w
                .resource_mut::<RepairRequestRegistry>()
                .create_or_update_for_fault(
                    id,
                    "chg_2".into(),
                    SITE,
                    FaultType::GroundFault,
                    0.,
                    RepairRequestSource::ManualDispatch,
                );
            w.write_message(TechnicianDispatchEvent {
                request_id: request,
                charger_entity: id,
                charger_id: "chg_2".into(),
            });
            let before = w.resource::<GameState>().cash;
            w.run_system_once(super::dispatch_technician_system)
                .unwrap();
            assert_eq!(
                w.resource::<RepairRequestRegistry>()
                    .get(request)
                    .unwrap()
                    .field_quote
                    .map(|quote| quote.rate),
                Some(rate)
            );
            assert_eq!(w.resource::<GameState>().cash, before - 200.);
            // Moving the hero cannot change the price. If they stay to watch,
            // the technician still works the full 15 minutes on this job.
            if !stays {
                w.resource_mut::<HeroAssignment>().clear();
            }
            let mut tech = w.resource_mut::<TechnicianState>();
            tech.mode = TechnicianMode::Repairing {
                request_id: request,
                charger_entity: id,
                site_id: SITE,
                repair_remaining: 900.,
            };
            w.resource_mut::<RepairRequestRegistry>()
                .set_status(request, RepairRequestStatus::Repairing);
            w.spawn((
                Technician {
                    target_charger: id,
                    phase: TechnicianPhase::Working,
                    work_timer: 0.,
                    target_bay: None,
                },
                TechnicianMovement {
                    phase: TechnicianPhase::Working,
                    ..default()
                },
                TechnicianEmotion::default(),
                BelongsToSite::new(SITE),
            ));
            step(&mut app, 0.1);
            assert_eq!(
                app.world().resource::<TechnicianState>().repair_remaining(),
                Some(756.)
            );
            if stays {
                assert_eq!(hero(&app).activity, HeroActivity::Guarding);
            }
            step(&mut app, 1.);
            let game = app.world().resource::<GameState>();
            assert_eq!(game.cash, before - 200. - rate.hourly() / 4.);
            game.ledger.verify_cash(game.cash).unwrap();
        }
    }
}

fn dispatch_station() -> (App, Entity) {
    let (mut app, target) = station();
    app.add_systems(
        Update,
        (
            super::recover_dispatchable_requests_system,
            super::dispatch_technician_system,
        )
            .chain()
            .after(reconcile_repair_requests_system)
            .before(technician_repair_system),
    );
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .service_strategy
        .warranty_tier = WarrantyTier::None;
    (app, target)
}

fn fault_order(app: &mut App, target: Entity, at: Option<f32>) -> TechnicianDispatchEvent {
    let mut charger = app.world_mut().get_mut::<Charger>(target).unwrap();
    charger.current_fault = Some(FaultType::GroundFault);
    charger.fault_occurred_at = at;
    charger.fault_is_detected = false;
    step(app, 0.);
    let request = app
        .world()
        .resource::<RepairRequestRegistry>()
        .active_for_charger(target)
        .unwrap();
    TechnicianDispatchEvent {
        request_id: request.id,
        charger_entity: target,
        charger_id: request.charger_id.clone(),
    }
}

#[test]
fn repeated_detection_keeps_the_approval_but_a_new_incident_does_not() {
    let (mut app, id) = dispatch_station();
    let original = fault_order(&mut app, id, Some(7.));
    app.world_mut()
        .resource_mut::<RepairRequestRegistry>()
        .mark_dispatch_costs_recorded(original.request_id);
    let same = fault_order(&mut app, id, Some(7.));
    assert_eq!(original.request_id, same.request_id);
    let next = fault_order(&mut app, id, Some(12.));
    assert_ne!(original.request_id, next.request_id);
    let mut registry = app.world_mut().resource_mut::<RepairRequestRegistry>();
    assert!(!registry.resolve(original.request_id, 15., RepairResolution::Resolved));
    assert_eq!(
        registry.get(original.request_id).unwrap().resolved_at,
        Some(12.)
    );
    assert!(!registry.set_status(next.request_id, RepairRequestStatus::Resolved));
    assert_eq!(
        registry.active_request_id_for_charger(id),
        Some(next.request_id)
    );
    assert_eq!(registry.active().count(), 1);
    assert_eq!(registry.iter().count(), 2);
    let before = cash(&app);
    app.world_mut().write_message(original.clone());
    step(&mut app, 1.);
    let registry = app.world().resource::<RepairRequestRegistry>();
    assert_eq!(
        registry.get(original.request_id).unwrap().status,
        RepairRequestStatus::Cancelled
    );
    assert!(!registry.dispatch_costs_recorded(next.request_id));
    assert!(registry.get(next.request_id).unwrap().field_quote.is_none());
    assert!(app.world().resource::<TechnicianState>().is_available());
    assert_eq!(cash(&app), before);
    app.world_mut().write_message(next);
    step(&mut app, 1.);
    assert_eq!(cash(&app), before - 200.);
}

#[test]
fn dispatch_cannot_pair_a_request_with_the_same_bay_at_another_site() {
    let (mut app, id) = dispatch_station();
    let other = charger(&mut app, OTHER, 2);
    let first = fault_order(&mut app, id, Some(0.));
    let second = fault_order(&mut app, other, Some(0.));
    let before = cash(&app);
    app.world_mut().write_message(TechnicianDispatchEvent {
        charger_entity: other,
        ..first.clone()
    });
    step(&mut app, 1.);
    let registry = app.world().resource::<RepairRequestRegistry>();
    for request in [first, second] {
        let job = registry.get(request.request_id).unwrap();
        assert_eq!(job.status, RepairRequestStatus::OpenUndiscovered);
        assert!(job.field_quote.is_none());
    }
    assert_eq!(cash(&app), before);
}

#[test]
fn paused_booking_survives_a_lost_runtime_queue_and_bills_only_on_resume() {
    let (mut app, id) = dispatch_station();
    // Some earlier chargers have no timestamp. Their request must stay
    // stable as the clock advances or a second payment becomes possible.
    let order = fault_order(&mut app, id, None);
    let before = cash(&app);
    let world = app.world_mut();
    world.resource_mut::<GameClock>().pause();
    world.write_message(order.clone());
    world.write_message(order.clone());
    step(&mut app, 1.);
    assert_eq!(cash(&app), before);
    assert_eq!(app.world().resource::<TechnicianState>().queue_len(), 1);
    app.insert_resource(TechnicianState::default());
    step(&mut app, 1.);
    assert_eq!(app.world().resource::<TechnicianState>().queue_len(), 1);
    assert_eq!(cash(&app), before);

    let mut clock = app.world_mut().resource_mut::<GameClock>();
    clock.resume();
    clock.total_game_time += 60.;
    step(&mut app, 1.);
    assert_eq!(
        app.world()
            .resource::<TechnicianState>()
            .active_request_id(),
        Some(order.request_id)
    );
    app.world_mut().write_message(order);
    step(&mut app, 1.);
    assert_eq!(cash(&app), before - 200.);
    let game = app.world().resource::<GameState>();
    game.ledger.verify_cash(game.cash).unwrap();
}

#[test]
fn selling_the_active_charger_cannot_start_a_job_during_setup_or_pause() {
    for open in [false, true] {
        let (mut app, first) = dispatch_station();
        app.init_resource::<SelectedChargerEntity>()
            .init_resource::<BuildState>()
            .add_systems(
                Update,
                super::cleanup_sold_charger_references.before(reconcile_repair_requests_system),
            );
        app.world_mut().resource_mut::<BuildState>().is_open = true;
        let other = charger(&mut app, SITE, 4);
        let active = fault_order(&mut app, first, Some(1.));
        let queued = fault_order(&mut app, other, Some(2.));
        app.world_mut().write_message(active.clone());
        app.world_mut().write_message(queued.clone());
        step(&mut app, 0.);
        let before_sale = cash(&app);
        let w = app.world_mut();
        assert_eq!(
            w.resource::<TechnicianState>().active_charger(),
            Some(first)
        );
        assert_eq!(w.resource::<TechnicianState>().queue_len(), 1);
        w.resource_mut::<BuildState>().is_open = open;
        if open {
            w.resource_mut::<GameClock>().pause();
        }
        w.despawn(first);
        step(&mut app, 1.);
        assert_eq!(cash(&app), before_sale, "station open = {open}");
        let w = app.world_mut();
        let requests = w.resource::<RepairRequestRegistry>();
        assert_eq!(
            requests.get(active.request_id).unwrap().status,
            RepairRequestStatus::Cancelled
        );
        assert_eq!(
            requests.get(queued.request_id).unwrap().status,
            RepairRequestStatus::Queued
        );
        assert!(!requests.dispatch_costs_recorded(queued.request_id));
        assert_eq!(w.resource::<TechnicianState>().queue_len(), 1);
        assert!(w.resource::<TechnicianState>().is_available());
        w.resource_mut::<BuildState>().is_open = true;
        w.resource_mut::<GameClock>().resume();
        step(&mut app, 1.);
        step(&mut app, 1.);
        assert_eq!(cash(&app), before_sale - 200.);
        assert_eq!(
            app.world().resource::<TechnicianState>().active_charger(),
            Some(other)
        );
    }
}
