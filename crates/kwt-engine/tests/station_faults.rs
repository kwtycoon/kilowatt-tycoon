//! Exercises the same charger transitions in a plain engine world.
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use kwt_engine::{
    charger::{Charger, FaultType, RemoteAction},
    driver::{Driver, DriverState},
    faults::{
        ChargerOperations, FaultConditions, FaultDepartures, Inspection, Monitoring, StationFaults,
        stochastic_fault_probabilities,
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
        panic!("expected a 32-bit draw")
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
    assert_eq!(
        world.get::<Driver>(affected).unwrap().state,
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
    assert!(c.current_fault.is_none());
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
    assert!(c.current_fault.is_none());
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
        assert!(event.unwrap().auto_remediated);
        assert!(c.current_fault.is_none());
    }
}

#[test]
fn maintenance_continues_during_service_and_wear_uses_separate_link_and_hardware_rolls() {
    let mut c = active();
    c.operating_hours = 10.;
    c.reliability = 0.5;
    c.connectors.service = true;
    let grid = SiteGrid::default();
    let conditions = FaultConditions {
        maintenance_investment: 30.,
        grid: &grid,
    };
    let mut rng = Rolls(vec![0].into_iter());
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
        Some(FaultType::CommunicationError)
    );
    assert_eq!(c.hours_since_last_fault, 0.);
    let mut rng = Rolls(vec![u32::MAX, 0, 0].into_iter());
    assert_eq!(
        active().advance_wear(1., 3600., None, Some(&mut rng)),
        Some(FaultType::PaymentError)
    );
}

#[test]
fn a_worn_out_dc_lead_drops_the_car_at_odds_a_new_one_survives() {
    let fault = |wear| {
        let mut c = Charger::<()>::from_pad((1, 1), ChargerPadType::DCFC150, 1);
        c.connectors.heads[0].latch = wear;
        // Half the full odds. A new lead has a third of them.
        let (full, _) = stochastic_fault_probabilities(c.fault_probability(1.), 1., 1., 1., 1.);
        let roll = (full / 2. * 2_f32.powi(32)) as u32;
        let mut rng = Rolls(vec![roll, u32::MAX].into_iter());
        c.advance_wear(1., 3600., None, Some(&mut rng))
    };
    assert_eq!(fault(0.), None);
    assert_eq!(fault(1.), Some(FaultType::CommunicationError));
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
    assert!(instant.check_connector_jam(20., &mut rng));
    assert_eq!(instant.current_fault, Some(FaultType::CableDamage));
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
fn remote_actions_respect_locks_cooldowns_and_physical_faults() {
    use RemoteAction::*;
    use kwt_engine::faults::RemoteResult::*;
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
        c.remote_action(SoftReboot, 1.),
        NeedsTechnician(FaultType::GroundFault)
    );
    assert_eq!(c.remote_action(SoftReboot, 0.), CoolingDown);
    c.inject_fault(FaultType::PaymentError, 15.);
    let before = c.reliability;
    // A command that never arrives starts no cooldown.
    c.link = LinkState::Offline;
    assert_eq!(c.remote_action(HardReboot, 1.), Offline);
    assert!(!c.is_on_cooldown(HardReboot));
    // Nobody needs the network to switch a repaired cabinet back on.
    c.is_disabled = true;
    assert_eq!(c.remote_action(Enable, 0.), Enabled);
    assert!(!c.is_disabled);
    c.link = LinkState::Weak;
    assert_eq!(c.remote_action(HardReboot, 1.), Cleared);
    c.finish_reboot(20., 1.5);
    assert!(c.reliability > before);
    assert!(c.current_fault.is_none() && c.fault_occurred_at.is_none());
}
