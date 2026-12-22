//! Exercises the same charger transitions in a plain engine world.
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use kwt_engine::{
    charger::{Charger, FaultType, RemoteAction},
    driver::{Driver, DriverState, FaultRetry},
    faults::{
        ChargerOperations, FaultConditions, FaultDepartures, FaultPace, Inspection, Monitoring,
        StationFaults, WearEvent,
    },
    grid::{ChargerPadType, SiteGrid},
    rf::LinkState,
    site::{BelongsToSite, SiteId},
};

// Exact draws also check that blocked equipment and successful communication
// faults consume no extra randomness.
struct Rolls(std::vec::IntoIter<u32>);
impl rand::RngCore for Rolls {
    fn next_u32(&mut self) -> u32 {
        self.0.next().expect("unexpected random draw")
    }
    fn next_u64(&mut self) -> u64 {
        u64::from(self.next_u32()) << 32
    }
    fn fill_bytes(&mut self, _: &mut [u8]) {
        panic!("expected a 32-bit draw")
    }
}

fn active() -> Charger {
    Charger {
        is_charging: true,
        current_power_kw: 35.,
        requested_power_kw: 50.,
        allocated_power_kw: 35.,
        session_start_game_time: Some(5.),
        ..default()
    }
}

#[test]
fn fault_cuts_power_before_discovery_and_only_ejects_the_assigned_driver_once() {
    let mut world = World::new();
    let mut c = active();
    c.inject_fault(FaultType::GroundFault, 60.);
    assert!(!c.fault_is_detected && !c.is_charging);
    assert_eq!(c.session_start_game_time, None);
    assert_eq!(
        (
            c.current_power_kw,
            c.requested_power_kw,
            c.allocated_power_kw
        ),
        (0., 0., 0.)
    );
    let reliability = c.reliability;
    assert!(reliability < 1.);
    let outlet = world.spawn((c, BelongsToSite { site_id: SiteId(1) })).id();
    let driver = |unit| Driver {
        state: DriverState::Charging,
        assigned_charger: Some(unit),
        ..default()
    };
    let affected = world.spawn(driver(outlet)).id();
    // A driver who already moved after one fault goes home after a second.
    let moved = world
        .spawn(Driver {
            state: DriverState::WaitingForCharger,
            fault_retry: FaultRetry::Moved,
            ..driver(outlet)
        })
        .id();
    let other = world.spawn(driver(Entity::PLACEHOLDER)).id();
    for expected in [1, 0] {
        let count = world
            .run_system_once(|mut q: FaultDepartures<()>| {
                let mut count = 0;
                q.eject(|_| count += 1);
                count
            })
            .unwrap();
        assert_eq!(count, expected);
    }
    // The interrupted charge is billed before this driver does anything.
    assert_eq!(
        world.get::<Driver>(affected).unwrap().state,
        DriverState::Charging
    );
    assert_eq!(
        world.get::<Driver>(moved).unwrap().state,
        DriverState::LeftAngry
    );
    assert_eq!(
        world.get::<Driver>(other).unwrap().state,
        DriverState::Charging
    );
    world
        .run_system_once(|mut q: StationFaults<()>| q.downtime(3600.))
        .unwrap();
    assert_eq!(
        world.get::<Charger>(outlet).unwrap().reliability,
        reliability - 0.005
    );
}

#[test]
fn watchdog_and_cooldown_do_not_require_a_grid_or_host() {
    let mut world = World::new();
    let mut c = active();
    c.is_disabled = true;
    c.start_cooldown(RemoteAction::SoftReboot);
    let id = world.spawn(c).id();
    world
        .run_system_once(|mut q: ChargerOperations<()>| {
            q.enforce(45.);
            q.cooldown(RemoteAction::SoftReboot.cooldown_seconds());
        })
        .unwrap();
    let c = world.get::<Charger>(id).unwrap();
    assert!(!c.is_charging && !c.is_on_cooldown(RemoteAction::SoftReboot));
    assert_eq!(
        (
            c.current_power_kw,
            c.requested_power_kw,
            c.allocated_power_kw
        ),
        (0., 0., 0.)
    );
}

#[test]
fn driver_report_preserves_repair_delay_and_hardware_still_needs_service() {
    let mut c = active();
    let policy = Monitoring {
        delay_secs: Some(10.),
        staff: true,
        remote_recovery: Some(1.5),
    };
    let id = Entity::PLACEHOLDER;
    c.inject_fault(FaultType::CommunicationError, 86395.);
    c.report_fault(86396.);
    assert!(
        c.inspect_fault(id, 86404., policy, Inspection::Tick)
            .is_none()
    );
    assert!(c.current_fault.is_some());
    assert!(
        c.inspect_fault(id, 86405., policy, Inspection::Tick)
            .is_none()
    );
    assert_eq!(c.automatic_restart(), Some(RemoteAction::SoftReboot));
    c.inject_fault(FaultType::GroundFault, 86406.);
    let event = c
        .inspect_fault(id, 86407., policy, Inspection::Upgrade)
        .unwrap();
    assert!(!event.auto_remediated);
    assert_eq!(c.current_fault, Some(FaultType::GroundFault));
    assert!(
        c.inspect_fault(id, 86430., policy, Inspection::Tick)
            .is_none()
    );
}

#[test]
fn staff_detects_once_and_legacy_reconciliation_stays_silent() {
    let mut c = active();
    let staff = Monitoring {
        staff: true,
        ..default()
    };
    let id = Entity::PLACEHOLDER;
    c.inject_fault(FaultType::PaymentError, 40.);
    assert!(c.inspect_fault(id, 99., staff, Inspection::Tick).is_none());
    let event = c.inspect_fault(id, 100., staff, Inspection::Tick).unwrap();
    assert!(!event.auto_remediated);
    assert_eq!(c.fault_detected_at, Some(100.));
    assert!(c.inspect_fault(id, 101., staff, Inspection::Tick).is_none());
    c.inject_fault(FaultType::FirmwareFault, 102.);
    c.fault_occurred_at = None;
    let om = Monitoring {
        delay_secs: Some(10.),
        remote_recovery: Some(2.),
        ..default()
    };
    assert!(c.inspect_fault(id, 102., om, Inspection::Tick).is_none());
    assert_eq!(c.automatic_restart(), Some(RemoteAction::HardReboot));
}

#[test]
fn offline_chargers_wait_for_staff_or_for_the_link_to_return() {
    let contract = Monitoring {
        delay_secs: Some(10.),
        remote_recovery: Some(1.5),
        ..default()
    };
    let staffed = Monitoring {
        staff: true,
        ..contract
    };
    let id = Entity::PLACEHOLDER;
    let mut c = active();
    c.inject_fault(FaultType::FirmwareFault, 0.);
    c.link = LinkState::Offline;
    for check in [Inspection::Tick, Inspection::Upgrade] {
        assert!(c.inspect_fault(id, 3600., contract, check).is_none());
        assert!(c.current_fault.is_some() && !c.fault_is_detected);
    }
    // Staff see the dead screen. They cannot repair the software.
    let event = c.inspect_fault(id, 3601., staffed, Inspection::Tick);
    assert!(!event.unwrap().auto_remediated);
    assert!(c.current_fault.is_some());
    // The repair goes through as soon as the charger is back.
    for link in [LinkState::Weak, LinkState::Online] {
        c.inject_fault(FaultType::FirmwareFault, 4000.);
        c.link = link;
        let event = c.inspect_fault(id, 4010., contract, Inspection::Tick);
        assert!(!event.unwrap().auto_remediated);
        assert_eq!(c.automatic_restart(), Some(RemoteAction::HardReboot));
    }
}

#[test]
fn maintenance_continues_during_service_and_idle_cabinets_never_roll_a_vehicle_fault() {
    let mut c = active();
    c.operating_hours = 10.;
    c.reliability = 0.5;
    c.connectors.service = true;
    let grid = SiteGrid::default();
    let conditions = FaultConditions {
        maintenance_investment: 30.,
        pace: FaultPace::Solo,
        grid: &grid,
    };
    let mut rng = Rolls(vec![0, 0].into_iter());
    assert_eq!(
        c.advance_wear(1., 3600., Some(conditions), Some(&mut rng)),
        None
    );
    assert_eq!(c.operating_hours, 9.);
    assert!(c.reliability > 0.5);
    c.connectors.service = false;
    assert_eq!(c.advance_wear(1., 7200., None, None), None);
    assert_eq!(c.hours_since_last_fault, 1.);
    assert_eq!(
        c.advance_wear(1., 10800., None, Some(&mut rng)),
        Some(WearEvent::Fault(FaultType::PaymentError))
    );
    assert_eq!(c.hours_since_last_fault, 0.);
}

#[test]
fn a_self_test_waits_for_unplug_and_gets_only_one_attempt_before_inspection() {
    use kwt_engine::faults::SELF_TEST_SECS;
    let mut c = active();
    c.connectors.engaged = Some(0);
    let mut rng = Rolls(vec![0, (0.67 * u32::MAX as f64) as u32, 0].into_iter());
    let ground = FaultType::GroundFault;
    assert_eq!(
        c.advance_wear(1., 0., None, Some(&mut rng)),
        Some(WearEvent::Fault(ground))
    );
    assert!(c.connectors.interrupted);
    let policy = Monitoring {
        delay_secs: Some(0.),
        ..default()
    };
    assert_eq!(c.advance_wear(1., 3600., None, Some(&mut rng)), None);
    assert_eq!(c.self_test, Some(SELF_TEST_SECS));
    assert!(
        c.inspect_fault(Entity::PLACEHOLDER, 3600., policy, Inspection::Tick)
            .is_none()
    );
    c.release_connector(3600.);
    assert_eq!(
        c.advance_wear(4. / 3600., 3604., None, Some(&mut rng)),
        None
    );
    assert_eq!(
        c.advance_wear(2. / 3600., 3606., None, Some(&mut rng)),
        Some(WearEvent::Recovered(ground))
    );
    assert!(c.can_book() && c.automatic_fix);
    let mut rng = Rolls(vec![0, 0, u32::MAX].into_iter());
    c.advance_wear(1., 4000., None, Some(&mut rng));
    for t in [4010., 4020., 4030.] {
        assert_eq!(c.advance_wear(10. / 3600., t, None, Some(&mut rng)), None);
    }
    assert!(c.self_test.is_none() && !c.automatic_fix);
    assert!(
        c.inspect_fault(Entity::PLACEHOLDER, 4030., policy, Inspection::Tick)
            .is_some()
    );
    assert_eq!(c.current_fault, Some(FaultType::PaymentError));
}

#[test]
fn monitoring_waits_for_payment_then_escalates_once_and_stops() {
    use RemoteAction::*;
    use kwt_engine::faults::{RemoteResult, RestartOutcome};
    let mut c = active();
    let policy = Monitoring {
        delay_secs: Some(10.),
        remote_recovery: Some(1.5),
        ..default()
    };
    c.inject_fault(FaultType::PaymentError, 0.);
    c.inspect_fault(Entity::PLACEHOLDER, 10., policy, Inspection::Tick)
        .unwrap();
    assert!(c.is_operational() && c.automatic_restart().is_none());
    c.stop_session();
    c.link = LinkState::Offline;
    assert!(c.automatic_restart().is_none());
    c.link = LinkState::Online;
    for action in [SoftReboot, HardReboot] {
        assert_eq!(c.automatic_restart(), Some(action));
        assert_eq!(c.begin_restart(action, 2., 0.99), RemoteResult::Restarting);
        c.mark_automatic_restart();
        assert!(c.automatic_restart().is_none());
        assert_eq!(
            c.advance_restart(2.),
            Some(RestartOutcome::Failed(FaultType::PaymentError))
        );
        c.update_cooldowns(200.);
        c.inspect_fault(Entity::PLACEHOLDER, 210., policy, Inspection::Tick);
    }
    assert_eq!(c.automatic_restart(), None);
    assert_eq!(c.restart_on_site(220., 1.), Some(FaultType::PaymentError));
    c.inject_fault(FaultType::FirmwareFault, 230.);
    c.inspect_fault(Entity::PLACEHOLDER, 250., policy, Inspection::Tick);
    assert_eq!(c.automatic_restart(), Some(HardReboot));
    assert_eq!(
        c.begin_restart(SoftReboot, 2., 0.),
        RemoteResult::Restarting
    );
    assert_eq!(
        c.advance_restart(2.),
        Some(RestartOutcome::Failed(FaultType::FirmwareFault))
    );
}

#[test]
fn annual_rates_and_the_model_mix_hold_on_both_clocks() {
    use ChargerPadType::*;
    for (model, target) in [
        (L2, [45, 30, 0, 20, 5]),
        (DCFC50, [40, 25, 15, 15, 5]),
        (DCFC100, [40, 25, 15, 15, 5]),
        (DCFC150, [40, 25, 15, 15, 5]),
        (DCFC350, [35, 20, 22, 18, 5]),
        (MCS1000, [30, 10, 25, 30, 5]),
    ] {
        let c = Charger::<()>::from_pad((1, 1), model, 1);
        let rates = c.fault_rates();
        let mut counts = [0; 5];
        for i in 0..100 {
            let j = match rates.pick(FaultPace::Solo, (i as f64 + 0.5) / 100.) {
                Some(FaultType::FirmwareFault) => 0,
                Some(FaultType::PaymentError) => 1,
                None => 2,
                Some(FaultType::CableDamage) => 3,
                Some(FaultType::GroundFault) => 4,
                other => panic!("unexpected incident {other:?}"),
            };
            counts[j] += 1;
        }
        assert_eq!(counts, target, "{model:?}");
        let annual =
            c.fault_probability_at(FaultPace::Connected, 1. / 108000.) * 108000. * 24. * 365.;
        let short = (0..10000)
            .filter(|i| {
                rates
                    .pick(FaultPace::Connected, (*i as f64 + 0.5) / 10000.)
                    .is_some_and(|f| !f.requires_technician())
            })
            .count() as f64
            / 10000.;
        assert!((4.0..20.).contains(&(annual * short)));
        assert!((0.5..1.5).contains(&(annual * (1. - short))));
        assert!(annual < c.fault_probability_at(FaultPace::Solo, 24.) * 365.);
        assert_eq!(c.fault_probability_at(FaultPace::Quiet, 24.), 0.);
    }
}

#[test]
fn physical_jam_holds_the_lead_and_worn_head_fails_on_release() {
    let mut c = active();
    c.connector_jam_chance = 1.;
    c.connectors.engaged = Some(0);
    let mut rng = Rolls(vec![0, 0].into_iter());
    assert!(c.check_connector_jam(10., &mut rng));
    c.release_connector(11.);
    assert_eq!(c.connectors.engaged, Some(0));
    assert_eq!(c.current_fault, Some(FaultType::StuckConnector));
    assert_eq!(c.fault_detected_at, Some(10.));
    let mut instant = active();
    instant.connector_jam_chance = 1.;
    instant.connectors.instant = true;
    assert!(!instant.check_connector_jam(20., &mut rng));
    assert_eq!(instant.current_fault, None);
    assert!(!instant.connectors.jammed);
    let mut worn = active();
    worn.connectors.engaged = Some(0);
    worn.connectors.heads[0].latch = 1.;
    worn.stop_session();
    worn.release_connector(30.);
    assert_eq!(worn.connectors.damaged_head, Some(0));
    assert_eq!(worn.current_fault, Some(FaultType::CableDamage));
}

#[test]
fn non_restart_commands_cannot_interrupt_a_charge_through_the_restart_api() {
    use RemoteAction::*;
    use kwt_engine::faults::RemoteResult;

    for action in [ReleaseConnector, Disable, Enable] {
        let mut c = active();
        assert_eq!(action.restart_seconds(), 0.);
        assert_eq!(
            c.begin_restart_with(action, 60., || panic!("invalid request used a roll")),
            RemoteResult::InvalidRestart
        );
        assert!(c.is_charging && !c.connectors.interrupted && !c.is_restarting());
        assert!(c.cooldowns.is_empty());
        assert!(
            FaultType::ALL
                .into_iter()
                .all(|fault| !fault.cleared_by(action))
        );
    }
}

#[test]
fn remote_actions_respect_locks_cooldowns_and_physical_faults() {
    use RemoteAction::*;
    use kwt_engine::faults::{RemoteResult::*, RestartOutcome};
    let mut c = active();
    c.isolated = true;
    assert_eq!(c.remote_action(Enable, 0.), ServiceHold);
    assert!(!c.is_on_cooldown(Enable));
    c.isolated = false;
    c.connectors.jammed = true;
    assert_eq!(c.remote_action(ReleaseConnector, 0.), Trapped);
    c.connectors.jammed = false;
    c.inject_fault(FaultType::GroundFault, 10.);
    assert_eq!(
        c.begin_restart(SoftReboot, 2., 1.),
        NeedsTechnician(FaultType::GroundFault)
    );
    assert_eq!(c.begin_restart(SoftReboot, 2., 0.), CoolingDown);
    c.inject_fault(FaultType::PaymentError, 15.);
    let before = c.reliability;
    // A command that never arrives starts no cooldown.
    c.link = LinkState::Offline;
    assert_eq!(c.begin_restart(HardReboot, 2., 1.), Offline);
    assert!(!c.is_on_cooldown(HardReboot));
    // Nobody needs the network to switch a repaired cabinet back on.
    c.is_disabled = true;
    assert_eq!(c.remote_action(Enable, 0.), Enabled);
    assert!(!c.is_disabled);
    c.link = LinkState::Weak;
    // Only a timed restart clears a software fault.
    for action in [SoftReboot, HardReboot] {
        assert_eq!(c.remote_action(action, 0.), InvalidRestart);
    }
    assert_eq!(c.current_fault, Some(FaultType::PaymentError));
    assert!(!c.is_on_cooldown(HardReboot));
    // A restart can fail now. This one rolls under the odds.
    assert_eq!(c.begin_restart(HardReboot, 2., 0.), Restarting);
    assert_eq!(
        c.advance_restart(2.),
        Some(RestartOutcome::Cleared(FaultType::PaymentError))
    );
    c.finish_reboot(20., 1.5);
    assert!(c.reliability > before);
    assert!(c.current_fault.is_none() && c.fault_occurred_at.is_none());
}

#[test]
fn fault_rates_follow_the_model_and_average_the_agreed_pace() {
    use ChargerPadType::*;
    let per_day = |model| Charger::<()>::from_pad((1, 1), model, 1).fault_probability(1.) * 24.;
    for (model, expected) in [
        (L2, 0.05),
        (DCFC50, 0.12),
        (DCFC100, 0.10),
        (DCFC150, 0.12),
        (DCFC350, 0.098),
        (MCS1000, 0.147),
    ] {
        assert!((per_day(model) - expected).abs() < 0.001, "{model:?}");
    }
    // Four of each on First Street, counted by rolling every quarter hour.
    let mut rng = <rand_chacha::ChaCha12Rng as rand::SeedableRng>::seed_from_u64(5);
    let mut faults = 0;
    let days = 2000;
    for model in [DCFC50, L2].into_iter().cycle().take(8) {
        let mut c = Charger::<()>::from_pad((1, 1), model, 1);
        for _ in 0..days * 96 {
            c.operating_hours = 0.;
            if c.advance_wear(0.25, 0., None, Some(&mut rng)).is_some() {
                faults += 1;
                c.current_fault = None;
                c.self_test = None;
                c.rack = default();
            }
        }
    }
    let pace = faults as f32 / days as f32;
    assert!((0.6..0.76).contains(&pace), "{pace} a day");
}

#[test]
fn a_dead_card_terminal_lets_the_car_finish_and_turns_the_next_one_away() {
    let mut c = active();
    c.inject_fault(FaultType::PaymentError, 60.);
    assert!(c.is_operational() && !c.connectors.interrupted);
    assert_eq!(c.current_power_kw, 35.);
    c.enforce_state(61.);
    assert!(c.is_charging);
    c.stop_session();
    assert!(!c.can_deliver_power() && !c.can_accept_driver());
    // Other faults cut the power and leave the meter for billing.
    let mut c = active();
    c.inject_fault(FaultType::FirmwareFault, 60.);
    assert!(!c.can_deliver_power() && c.connectors.interrupted);
}

#[test]
fn a_restart_takes_time_turns_cars_away_and_sometimes_fails() {
    use RemoteAction::*;
    use kwt_engine::faults::{RemoteResult, RestartOutcome};
    // About one remote restart in twenty fails on a standard unit.
    let c = Charger::<()>::default();
    assert_eq!(c.effective_action_success(SoftReboot), 0.95);
    assert_eq!(c.effective_action_success(HardReboot), 0.95);

    let mut c = Charger::<()>::default();
    c.inject_fault(FaultType::FirmwareFault, 1.);
    assert_eq!(
        c.begin_restart(HardReboot, 2., 0.),
        RemoteResult::Restarting
    );
    assert!(c.is_restarting() && !c.can_accept_driver() && !c.can_deliver_power());
    assert_eq!(
        c.begin_restart(SoftReboot, 2., 0.),
        RemoteResult::CoolingDown
    );
    assert_eq!(c.advance_restart(1.5), None);
    assert_eq!(c.restart.unwrap().progress(), 0.75);
    assert_eq!(
        c.advance_restart(0.5),
        Some(RestartOutcome::Cleared(FaultType::FirmwareFault))
    );
    assert!(c.current_fault.is_none() && c.can_accept_driver());
    assert_eq!(c.advance_restart(1.), None);
    assert!(c.is_on_cooldown(HardReboot));

    // A failed restart keeps the fault and still uses the cooldown.
    let mut c = Charger::<()>::default();
    c.inject_fault(FaultType::PaymentError, 1.);
    assert_eq!(
        c.begin_restart(SoftReboot, 60., 0.96),
        RemoteResult::Restarting
    );
    assert_eq!(
        c.advance_restart(60.),
        Some(RestartOutcome::Failed(FaultType::PaymentError))
    );
    assert_eq!(c.current_fault, Some(FaultType::PaymentError));
    assert_eq!(
        c.begin_restart_with(SoftReboot, 60., || panic!("cooldown used a roll")),
        RemoteResult::CoolingDown
    );

    // A restart cannot reach an offline charger or fix hardware.
    let mut c = Charger::<()>::default();
    c.inject_fault(FaultType::CommunicationError, 1.);
    c.link = LinkState::Offline;
    assert_eq!(
        c.begin_restart_with(SoftReboot, 2., || panic!("offline restart used a roll")),
        RemoteResult::Offline
    );
    let mut c = Charger::<()>::default();
    c.inject_fault(FaultType::GroundFault, 1.);
    assert_eq!(
        c.begin_restart(SoftReboot, 2., 0.),
        RemoteResult::NeedsTechnician(FaultType::GroundFault)
    );
    assert!(!c.is_restarting());

    // Restarting a busy charger ends the charge, which is then billed.
    let mut c = active();
    c.inject_fault(FaultType::PaymentError, 1.);
    assert!(c.is_charging);
    assert_eq!(
        c.begin_restart(SoftReboot, 2., 0.),
        RemoteResult::Restarting
    );
    assert!(!c.is_charging && c.connectors.interrupted);
}

#[test]
fn the_hero_restarts_a_software_fault_at_the_cabinet_even_offline() {
    let mut c = Charger::<()>::default();
    c.inject_fault(FaultType::CommunicationError, 1.);
    c.link = LinkState::Offline;
    c.operating_hours = 100.;
    assert_eq!(
        c.restart_on_site(5., 1.),
        Some(FaultType::CommunicationError)
    );
    assert!(c.current_fault.is_none());
    // The network stays down, so new cars still can't start.
    assert_eq!(c.link, LinkState::Offline);
    assert!(!c.can_accept_driver());
    // A power cycle is not a repair. The unit keeps its age.
    assert_eq!(c.operating_hours, 100.);
    let mut c = Charger::<()>::default();
    c.inject_fault(FaultType::CableDamage, 1.);
    assert_eq!(c.restart_on_site(5., 1.), None);
    assert_eq!(c.current_fault, Some(FaultType::CableDamage));
}

#[test]
fn an_offline_charger_finishes_its_car_and_takes_no_new_one() {
    let mut c = active();
    c.link = LinkState::Offline;
    c.enforce_state(1.);
    assert!(c.is_charging && c.can_deliver_power());
    c.stop_session();
    assert!(!c.can_accept_driver() && !c.can_book());
    c.link = LinkState::Weak;
    assert!(c.can_accept_driver());
}

#[test]
fn a_charge_a_fault_ends_is_billed_once_and_the_driver_tries_once_more() {
    use kwt_engine::{
        charger::ChargerType,
        session::{ChargeStep, Progress},
    };
    let step = |interrupted, faulted| ChargeStep {
        mode: ChargerType::DcFast,
        allocated_kw: 60.,
        rated_kw: 150.,
        seconds: 60.,
        interrupted,
        faulted,
        closed: false,
        servicing: false,
        operational: true,
    };
    let mut d = Driver {
        state: DriverState::Charging,
        charge_needed_kwh: 30.,
        ..default()
    };
    d.advance_charge(step(false, false), || Some(0.5));
    let mut c = active();
    c.inject_fault(FaultType::FirmwareFault, 60.);
    assert_eq!(
        d.advance_charge(step(true, true), || panic!()),
        Progress::Interrupted
    );
    assert!(d.seeking_after_fault());
    let first = c.close_meter(&mut d, 60., 0.5, None).clone();
    assert!(first.interrupted);
    assert_eq!((first.energy_kwh, first.revenue), (1., 0.5));

    // The next charger bills only its own energy, at its own price.
    let mut next = Charger::<()>::default();
    d.state = DriverState::Charging;
    d.advance_charge(step(false, false), || Some(0.25));
    let second = next.close_meter(&mut d, 120., 0.25, None);
    assert_eq!((second.energy_kwh, second.revenue), (1., 0.25));
    assert_eq!(d.charge_received_kwh, 2.);

    // A second fault sends them home.
    d.state = DriverState::Charging;
    d.fault_retry = FaultRetry::Moved;
    d.advance_charge(step(true, true), || panic!());
    assert_eq!(d.state, DriverState::LeftAngry);
    // A breaker or the driver ending it is not a fault, and has no retry.
    let mut d = Driver {
        state: DriverState::Charging,
        ..default()
    };
    d.advance_charge(step(true, false), || panic!());
    assert_eq!(d.state, DriverState::LeftAngry);
}

#[test]
fn a_driver_gets_one_pull_before_the_latch_is_reported_and_no_idle_fees() {
    use kwt_engine::handling::RETRY;
    for clears in [true, false] {
        let mut c = Charger::<()>::from_pad((1, 1), ChargerPadType::DCFC150, 1);
        c.mate_connector(0, 10.);
        let odds = c.effective_jam_chance();
        assert!((odds - 0.002).abs() < 0.0001);
        let roll = if clears { 1.5 * odds } else { 0.5 * odds };
        let mut rng = Rolls(vec![(roll * u32::MAX as f32) as u32].into_iter());
        assert!(c.check_connector_jam(1., &mut rng));
        c.close_meter(
            &mut Driver {
                charge_received_kwh: 1.,
                ..default()
            },
            1.,
            0.6,
            None,
        );
        c.begin_idle(1., 2.);
        assert!(c.idle.is_none());
        c.report_stuck_connector(2.);
        assert!(!c.retry_release(RETRY / 2., 2.));
        assert!(c.current_fault.is_none() && c.connectors.jammed);
        let mut c: Charger = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(c.retry_release(RETRY / 2., 3.), !clears);
        assert_eq!(c.connectors.jammed, !clears);
        assert_eq!(
            c.current_fault,
            (!clears).then_some(FaultType::StuckConnector)
        );
        assert!(!c.retry_release(1., 4.));
        if !clears {
            c.repair_connector(FaultType::StuckConnector);
        }
        c.release_connector(300.);
        assert_eq!(c.collect_idle(300.), None);
    }
}

#[test]
fn a_repair_visit_frees_a_jam_behind_any_fault() {
    use kwt_engine::{
        charger::ReleaseRetry,
        handling::PlugPhase,
        technician::{RepairRequestRegistry, placeholder},
    };
    let phase = Some(PlugPhase::Stuck);
    for fault in FaultType::ALL {
        let mut c = active();
        c.mate_connector(0, 10.);
        c.connectors.jammed = true;
        c.inject_fault(fault, 1.);
        c.stop_session();
        // Nobody works on the lead before the driver has tried to unplug.
        assert!(c.customer_blocks_work(Some(PlugPhase::Seated)), "{fault:?}");
        c.connectors.retry = Some(ReleaseRetry {
            remaining: 1.,
            clears: false,
        });
        assert_eq!(c.needs_release(), fault.is_rescue());
        c.connectors.retry = None;
        assert!(!c.customer_blocks_work(phase), "{fault:?}");
        let mut requests = RepairRequestRegistry::<()>::default();
        requests.complete_fault(placeholder(), &mut c, 2., 1.);
        assert!(!c.connectors.jammed && c.current_fault.is_none());
        // The freed driver still stows the lead before other work starts.
        assert!(c.customer_blocks_work(phase));
        c.release_connector(3.);
        assert!(c.can_accept_driver(), "{fault:?}");
    }
    // Removing the car leaves no jam behind, whatever the fault.
    let mut c = active();
    c.connectors.jammed = true;
    c.inject_fault(FaultType::GroundFault, 1.);
    c.cancel_stuck_connector();
    assert!(!c.connectors.jammed);
    assert_eq!(c.current_fault, Some(FaultType::GroundFault));
}

#[test]
fn two_different_cars_have_to_fail_before_the_charger_is_taken_out_of_service() {
    use kwt_engine::faults::{ConnectionResult::*, Handshake};
    let mut c = Charger::<()>::from_pad((1, 1), ChargerPadType::DCFC150, 1);
    assert!((c.communication_chance() - 0.02).abs() < 0.00001);
    for (car, expected) in [("A", Rejected), ("A", Rejected), ("B", Faulted)] {
        let mut driver = Driver {
            evcc_id: car.into(),
            ..default()
        };
        c.next_connection_roll = Some(0.0199);
        assert_eq!(c.handshake(&mut driver, 1.), Waiting);
        assert!(c.current_fault.is_none() && !c.is_charging);
        driver.handshake = Handshake::Replug { fails: true };
        assert_eq!(c.handshake(&mut driver, 6.), expected);
        assert!(driver.seeking_after_fault());
        assert_eq!(c.can_book(), expected == Rejected);
        c = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
    }
    assert_eq!(c.current_fault, Some(FaultType::CommunicationError));
    assert!(c.fault_is_detected && c.failed_vehicle.is_none());
    c.connectors.heads[0].latch = 1.;
    assert!((c.communication_chance() - 0.06).abs() < 0.00001);
}

#[test]
fn disabling_waits_for_the_plug_and_enabling_does_not_depend_on_tier_or_link() {
    use kwt_engine::faults::RemoteResult;
    let mut c = active();
    c.mate_connector(0, 10.);
    c.tier = kwt_engine::charger::ChargerTier::Value;
    assert_eq!(
        c.remote_action(RemoteAction::Disable, 1.),
        RemoteResult::Disabled
    );
    c.enforce_state(1.);
    assert!(c.is_operational() && !c.can_accept_driver());
    c.stop_session();
    c.enforce_state(2.);
    assert!(!c.is_disabled && c.disabling);
    c.release_connector(3.);
    c.enforce_state(3.);
    assert!(c.is_disabled && !c.disabling);
    c.link = LinkState::Offline;
    assert_eq!(
        c.remote_action(RemoteAction::Enable, 1.),
        RemoteResult::Enabled
    );
    assert!(!c.is_disabled && !c.can_accept_driver());
}
