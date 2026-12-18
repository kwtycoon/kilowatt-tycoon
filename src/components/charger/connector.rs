use super::*;
use crate::{
    resources::GameState,
    systems::{connector_quote, release_connector, replace_connector},
};

#[test]
fn displayed_wear_agrees_with_service_thresholds() {
    for (threshold, percent) in [
        (0.25, 25),
        (LeadWear::WORN, 55),
        (LeadWear::URGENT, 80),
        (1., 100),
    ] {
        assert_eq!(LeadWear::display_percent(threshold - 0.0001), percent - 1);
        assert_eq!(LeadWear::display_percent(threshold), percent);
    }
}

#[test]
fn physical_cycles_and_energy_only_age_the_mated_contacts() {
    let mut c = Charger::default();
    c.apply_contact_load(45., 50.);
    assert_eq!(c.connectors.heads, [LeadWear::default(); 2]);
    c.mate_connector(1, 10.);
    let once = c.connectors;
    c.mate_connector(1, 10.);
    c.mate_connector(0, 10.);
    assert_eq!(c.connectors, once);
    c.apply_contact_load(44., 46.);
    let lead = c.connectors.heads[1];
    assert_eq!(c.connectors.heads[0], LeadWear::default());
    assert_eq!(lead.cycles, 1);
    assert_eq!(lead.delivered_kwh, 44.);
    assert_eq!(lead.contacts[..2], [0., 0.]);
    assert_eq!(lead.contacts[2..5], once.heads[1].contacts[2..5]);
    assert!(lead.contacts[5] > once.heads[1].contacts[5]);
    assert!(lead.contacts[6] > lead.contacts[5]);
    release_connector(&mut c, 10.);
    c.mate_connector(0, 10.);
    assert_eq!(c.connectors.heads[1], lead);

    let mut ac = Charger {
        charger_type: ChargerType::AcLevel2,
        rated_power_kw: 11.,
        ..Default::default()
    };
    ac.mate_connector(0, 10.);
    let pins = ac.connectors.heads[0].contacts;
    ac.apply_contact_load(16., 11.);
    let lead = ac.connectors.heads[0];
    assert_eq!(lead.contacts[5..], [0., 0.]);
    assert!(lead.contacts[0] > pins[0] && lead.contacts[1] > pins[1]);
    assert_eq!(lead.contacts[2..], pins[2..]);
}

#[test]
fn a_mixed_replacement_only_resets_the_billed_head() {
    let mut c = Charger {
        leads: Some(crate::resources::ChargerPadType::DCFC150Mixed.lead_set()),
        rated_power_kw: 150.,
        ..Default::default()
    };
    c.mate_connector(0, 10.);
    release_connector(&mut c, 0.);
    let a = c.connectors.heads[0];
    c.mate_connector(1, 10.);
    let cold = c.connectors.heads[1].contacts;
    c.apply_contact_load(40., 150.);
    let warm = c.connectors.heads[1].contacts;
    assert!(warm[0] > cold[0] && warm[1] > cold[1]);
    assert_eq!(warm[2..], cold[2..]);
    assert_eq!(warm[5..], [0., 0.]);
    release_connector(&mut c, 0.);
    assert_eq!([0, 1].map(|i| c.connector_price_for(i)), [145, 195]);
    c.connectors.damaged_head = Some(0);
    assert_eq!(FaultType::CableDamage.parts_price(&c), 350.);
    c.connectors.damaged_head = Some(1);
    assert_eq!(FaultType::CableDamage.parts_price(&c), 400.);
    c.fit_new_lead(1);
    assert_eq!(c.connectors.heads, [a, LeadWear::default()]);
}

#[test]
fn mcs_short_visits_wear_data_pins_and_sustained_load_wears_cooling() {
    let pad = crate::resources::ChargerPadType::MCS1000;
    for (kwh, issue) in [(1., "Ethernet pair"), (360., "Cooling circuit")] {
        let mut c = Charger {
            leads: Some(pad.lead_set()),
            rated_power_kw: pad.power_kw(),
            ..Default::default()
        };
        for _ in 0..160 {
            c.mate_connector(0, 10.);
            c.apply_contact_load(kwh, 1000.);
            release_connector(&mut c, 0.);
            if c.current_fault.is_some() {
                break;
            }
        }
        assert_eq!(c.current_fault, Some(FaultType::CableDamage));
        assert_eq!(FaultType::CableDamage.parts_price(&c), 1_200.);
        assert_eq!(
            c.connectors.heads[0].issue(ConnectorStandard::Mcs),
            Some(issue)
        );
        c.repair_connector(FaultType::CableDamage);
        assert_eq!(c.connectors.heads[0], LeadWear::default());
    }
}

#[test]
fn mcs_heats_only_the_two_power_contacts_and_replaces_one_lead() {
    let pad = crate::resources::ChargerPadType::MCS1000;
    let mut c = Charger {
        charger_type: pad.to_charger_type(),
        rated_power_kw: pad.power_kw(),
        leads: Some(pad.lead_set()),
        ..Default::default()
    };
    let available = c.get_derated_power();
    c.mate_connector(0, 10.);
    let pins = c.connectors.heads[0].contacts;
    assert!(pins.iter().all(|&wear| wear > 0.));
    c.apply_contact_load(240., 900.);
    let used = c.connectors.heads[0].contacts;
    assert_eq!(used[..5], pins[..5]);
    assert!(used[5] > pins[5] && used[6] > pins[6]);
    c.apply_contact_load(30_000., 1000.);
    assert!(c.get_derated_power() < available);
    release_connector(&mut c, 30.);
    assert_eq!(c.current_fault, Some(FaultType::CableDamage));
    c.repair_connector(FaultType::CableDamage);
    assert_eq!(c.connectors.heads, [LeadWear::default(); 2]);
    assert_eq!(c.connectors.revision, [1, 0]);
    assert_eq!(c.connector_name(), "MCS");
}

#[test]
fn wave_fatigue_tracks_only_connected_motion_and_respects_care() {
    use crate::resources::{WeatherType, marina};
    let slip = marina::berth(10, 14, 24, 22);
    let run = |fps: usize, weather: WeatherType, care: f32| {
        let mut c = Charger::default();
        let mut lake = marina::Lake::default();
        let dt = 1. / fps as f32;
        c.mate_connector(1, care);
        let mated = c.connectors.heads[1];
        for _ in 0..fps * 4 {
            lake.advance(dt, dt, weather);
            c.apply_wave_load(&lake, slip, 1.);
        }
        let worn = c.connectors.heads[1];
        assert!(worn.flex > 0. && worn.wear() > mated.wear());
        assert_eq!(worn.contacts, mated.contacts);
        assert_eq!(worn.cycles, 1);
        assert_eq!(c.connectors.heads[0], LeadWear::default());
        // Still water, pause, a zero-length session, and an unmated
        // connector must not generate additional fatigue.
        lake.advance(dt, dt, weather);
        c.apply_wave_load(&lake, slip, 0.);
        lake.advance(0., dt, weather);
        c.apply_wave_load(&lake, slip, 1.);
        lake.advance(dt, dt, weather);
        lake.previous.strength = 0.;
        lake.now.strength = 0.;
        c.apply_wave_load(&lake, slip, 1.);
        release_connector(&mut c, 1.);
        lake.advance(dt, dt, weather);
        c.apply_wave_load(&lake, slip, 1.);
        assert_eq!(c.connectors.heads[1], worn);
        worn.flex
    };
    let typical = run(60, WeatherType::Sunny, 10.);
    for fps in [12, 24, 30, 120] {
        let other = run(fps, WeatherType::Sunny, 10.);
        assert!(
            (typical - other).abs() < 0.00015,
            "{fps} fps {other} versus {typical}"
        );
    }
    assert!(run(60, WeatherType::Heatwave, 10.) < typical);
    assert!(run(60, WeatherType::Rainy, 10.) > typical);
    assert!(run(60, WeatherType::Sunny, 30.) < typical);
}

#[test]
fn wave_damage_is_serviceable_after_the_boat_releases_the_lead() {
    use crate::resources::{WeatherType, marina};
    let mut c = Charger::default();
    let slip = marina::berth(19, 14, 24, 22);
    let mut lake = marina::Lake::default();
    c.mate_connector(1, 0.);
    for _ in 0..150 {
        lake.advance(0.5, 0.5, WeatherType::Rainy);
        c.apply_wave_load(&lake, slip, 1.);
    }
    assert_eq!(c.connectors.heads[1].wear(), 1.);
    assert_eq!(c.current_fault, None);
    release_connector(&mut c, 300.);
    assert_eq!(c.current_fault, Some(FaultType::CableDamage));
    c.repair_connector(FaultType::CableDamage);
    assert_eq!(c.connectors.heads, [LeadWear::default(); 2]);
}

#[test]
fn load_is_independent_of_time_step_and_responds_to_maintenance() {
    let run = |ticks: usize, maintenance: f32| {
        let mut c = Charger::default();
        c.mate_connector(0, maintenance);
        for _ in 0..ticks {
            c.apply_contact_load(30. / ticks as f32, 40.);
        }
        c.connectors.heads[0]
    };
    let one = run(1, 10.);
    assert!((run(900, 10.).wear() - one.wear()).abs() < 0.000005);
    assert!(run(1, 30.).wear() < one.wear());
    assert!(run(1, 0.).wear() > one.wear());
}

#[test]
fn service_estimate_uses_this_leads_actual_history_and_survives_a_change_in_load() {
    let mut c = Charger::default();
    let visit = |c: &mut Charger, kwh| {
        c.mate_connector(1, 10.);
        c.apply_contact_load(kwh, 46.);
        release_connector(c, 100.);
    };
    for _ in 0..2 {
        visit(&mut c, 40.);
        assert_eq!(c.connectors.heads[1].cycles_left(), None);
    }
    visit(&mut c, 40.);
    let forecast = c.connectors.heads[1].cycles_left().unwrap();
    for _ in 0..10 {
        visit(&mut c, 40.);
    }
    assert_eq!(c.connectors.heads[1].cycles_left(), Some(forecast - 10));
    visit(&mut c, 160.);
    assert!(c.connectors.heads[1].cycles_left().unwrap() < forecast - 11);
    visit(&mut c, 4000.);
    assert_eq!(c.connectors.heads[1].cycles_left(), Some(0));
    assert_eq!(c.connectors.heads[0].cycles_left(), None);
    c.repair_connector(FaultType::CableDamage);
    assert_eq!(c.connectors.heads[1].cycles_left(), None);
}

#[test]
fn a_worn_lead_derates_only_its_own_session_and_enters_existing_fault_repair() {
    let mut c = Charger {
        connector_jam_chance: 0.03,
        ..Default::default()
    };
    let (kw, jam) = (c.get_derated_power(), c.effective_jam_chance());
    for _ in 0..24 {
        c.mate_connector(1, 10.);
        c.apply_contact_load(44., 46.);
        release_connector(&mut c, 100.);
    }
    c.mate_connector(0, 10.);
    assert_eq!(c.get_derated_power(), kw);
    assert_eq!(c.effective_jam_chance(), jam);
    release_connector(&mut c, 200.);
    c.mate_connector(1, 10.);
    assert!(c.get_derated_power() < kw);
    assert!(c.effective_jam_chance() > jam);
    c.apply_contact_load(2000., 46.);
    assert_eq!(c.current_fault, None);
    release_connector(&mut c, 301.);
    assert_eq!(c.current_fault, Some(FaultType::CableDamage));
    assert_eq!(c.fault_occurred_at, Some(301.));
    c.repair_connector(FaultType::GroundFault);
    assert_eq!(c.connectors.heads[1].wear(), 1.);
    c.repair_connector(FaultType::CableDamage);
    assert_eq!(c.connectors.heads[1], LeadWear::default());
    assert_eq!(c.connectors.heads[0].cycles, 1);
}

#[test]
fn preventive_replacement_cannot_double_charge_or_reset_the_other_head() {
    let mut game = GameState::default();
    game.reset_with_cash(400.);
    let mut c = Charger::default();
    c.mate_connector(1, 10.);
    assert!(connector_quote(&c, 1, false, &game).is_err());
    release_connector(&mut c, 10.);
    c.mate_connector(0, 10.);
    release_connector(&mut c, 20.);
    let spare = c.connectors.heads[0];
    assert!(replace_connector(&mut c, 1, true, &mut game).is_err());
    assert_eq!(game.cash, 400.);
    let paid = replace_connector(&mut c, 1, false, &mut game).unwrap();
    assert_eq!(c.total_repair_opex, paid as f32);
    assert_eq!(game.cash, 400. - paid as f32);
    assert!(replace_connector(&mut c, 1, false, &mut game).is_err());
    assert_eq!(c.connectors.heads[0], spare);
    assert_eq!(c.connectors.heads[1], LeadWear::default());
    assert!(game.ledger.is_balanced());
    assert!(game.ledger.verify_cash(game.cash).is_ok());
    game.reset_with_cash(1.);
    assert!(replace_connector(&mut c, 0, false, &mut game).is_err());
    assert_eq!(c.connectors.heads[0], spare);
}
