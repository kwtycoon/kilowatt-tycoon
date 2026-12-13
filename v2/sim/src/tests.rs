use super::*;

#[test]
fn opening_and_reboot_match_quick_charge_express() {
    let mut sim = Simulation::new();
    let s = sim.view();
    assert_eq!(s["day"], 18);
    assert_eq!(s["minute"], 17 * 60 + 42);
    assert_eq!(s["cash"], 184250.0);
    assert_eq!(s["load"], 386.0);
    assert_eq!(s["bays"][3]["status"], "fault");
    assert_eq!(s["bays"][3]["fault"], "communication");
    sim.apply("reboot", 4., 0.).unwrap();
    sim.tick(2.);
    assert_eq!(sim.bays[3].status(), Status::Rebooting);
    assert_eq!(sim.power()[3], 0);
    assert!(sim.apply("reboot", 4., 0.).is_err());
    sim.tick(1.);
    assert_eq!(sim.bays[3].status(), Status::Charging);
    assert_eq!(sim.view()["bays"][3]["vehicle"], 4);
    assert!(sim.power()[3] > 0);
}

#[test]
fn charging_is_fair_and_capped_even_with_mixed_chargers() {
    let mut sim = Simulation::new();
    sim.bays[4].model = 1;
    sim.apply("limit", 0., 100.).unwrap();
    assert_eq!(sim.power(), [0, 0, 0, 0, 115, 295, 295, 295]);
    sim.tick(1.);
    assert_eq!(sim.today.energy, 1250 * KWH + 20 * 1000);
    assert_eq!(
        sim.bays[4].driver.as_ref().unwrap().delivered,
        8 * KWH + 20 * 115
    );
}

#[test]
fn arriving_drivers_reserve_bays_without_drawing_or_billing_energy() {
    let mut sim = Simulation::new();
    let opening = sim.station();
    sim.set_parked([None; BAYS]);
    assert_eq!(sim.station().load, 0.);
    assert!(sim.apply("upgrade", 5., 4.).is_err());
    assert_eq!(sim.station().bays[3].status, Status::Fault);
    sim.apply("reboot", 4., 0.).unwrap();
    // Longer than the shortest opening session and a full utility interval.
    sim.tick(10.);
    let waiting = sim.station();
    assert_eq!(waiting.load, 0.);
    assert_eq!(waiting.cash, opening.cash);
    assert_eq!(waiting.sessions, opening.sessions);
    assert_eq!(waiting.energy, opening.energy);
    assert_eq!(sim.today.interval_energy, 0);
    assert_eq!(waiting.bays[3].status, Status::Arriving);
    for i in 4..BAYS {
        let b = waiting.bays[i];
        assert_eq!(b.status, Status::Arriving);
        assert_eq!(b.vehicle, opening.bays[i].vehicle);
        assert_eq!(b.progress, opening.bays[i].progress);
        assert_eq!(b.remaining, 0);
    }
}

#[test]
fn only_the_matching_driver_can_charge_even_when_the_bay_is_reassigned() {
    let mut sim = Simulation::new();
    // Bay 7 will finish this step and immediately accept the queued driver.
    let nearly_done = sim.bays[6].driver.as_mut().unwrap();
    nearly_done.delivered = nearly_done.requested - 2;
    sim.queue.push_back(Driver::new(9, 1, 50));
    sim.next_id += 1;
    let mut parked = [None; BAYS];
    parked[4] = Some(6);
    parked[5] = Some(5);
    parked[6] = Some(7);
    sim.set_parked(parked);
    assert_eq!(sim.power(), [0, 0, 0, 0, 0, 0, 2, 0]);
    sim.step();
    assert_eq!(sim.station().bays[6].vehicle, Some(9));
    assert_eq!(sim.station().bays[6].status, Status::Arriving);
    let revenue = sim.today.revenue;
    let costs = sim.today.costs;
    sim.tick(2.);
    assert_eq!(sim.today.revenue, revenue);
    assert_eq!(sim.today.costs, costs);
    assert_eq!(sim.station().load, 0.);
    parked[6] = Some(9);
    sim.set_parked(parked);
    assert_eq!(sim.station().bays[6].status, Status::Charging);
    assert_eq!(sim.station().load, 50.);
    sim.step();
    assert_eq!(sim.today.revenue - revenue, 500 * i64::from(sim.price));
    assert_eq!(sim.today.costs - costs, 500 * i64::from(ENERGY_CENTS));
}

#[test]
fn parking_state_is_transient_and_opt_in() {
    let mut sim = Simulation::new();
    let opening = sim.station();
    let save = sim.save();
    sim.set_parked([None; BAYS]);
    assert_eq!(sim.save(), save);
    assert_eq!(
        Simulation::from_save(&sim.save()).unwrap().station(),
        opening
    );
}

#[test]
fn actions_reject_invalid_inputs_without_changing_the_station() {
    let mut sim = Simulation::new();
    let before = sim.save();
    for (action, id, value) in [
        ("price", 0., 0.911),
        ("price", 0., 0.555),
        ("limit", 0., 123.),
        ("build", 1., f64::INFINITY),
        ("build", 1., 1.1),
        ("upgrade", 1., 2.),
        ("upgrade", 2., 2.),
        ("reboot", 0., 0.),
        ("repair", 4., 0.),
        ("upgrade", 5., 4.),
        ("build", 9., 3.),
        ("build", f64::NAN, 3.),
        ("build", 1., 0.),
        ("nothing", 1., 4.),
    ] {
        assert!(!sim.action(action, id, value).is_empty());
    }
    sim.tick(f64::NAN);
    sim.tick(-1.);
    assert_eq!(before, sim.save());
}

#[test]
fn upgrades_use_trade_in_credit_and_block_insufficient_funds() {
    let mut sim = Simulation::new();
    let balance = sim.cash;
    sim.apply("build", 1., 1.).unwrap();
    assert_eq!(sim.cash, balance - 3000 * DOLLAR);
    sim.apply("upgrade", 1., 4.).unwrap();
    assert_eq!(sim.cash, balance - 150_000 * DOLLAR);
    assert_eq!(sim.today.investment, 150_000 * DOLLAR);
    assert!(sim.apply("upgrade", 2., 3.).is_err());
    assert_eq!(sim.bays[1].model, 2);
}

#[test]
fn new_prices_only_apply_to_new_sessions_and_affect_traffic() {
    let mut sim = Simulation::new();
    assert_eq!(sim.demand(), 15);
    sim.apply("price", 0., 0.20).unwrap();
    assert!(sim.demand() > 15);
    sim.tick(1.5);
    assert_eq!(sim.bays[2].driver.as_ref().unwrap().price, 20);
    assert_eq!(sim.bays[4].driver.as_ref().unwrap().price, 48);
    sim.apply("price", 0., 0.90).unwrap();
    assert!(sim.demand() < 15);
}

#[test]
fn technician_recovers_faults_and_can_only_take_one_job() {
    let mut sim = Simulation::new();
    sim.tick(39.);
    assert_eq!(sim.view()["bays"][5]["fault"], "cable");
    assert!(sim.apply("reboot", 6., 0.).is_err());
    let balance = sim.cash;
    let waiting = sim.bays[5].driver.as_ref().unwrap().id;
    sim.apply("repair", 6., 0.).unwrap();
    assert_eq!(sim.cash, balance - 350 * DOLLAR);
    sim.bays[4].fault = Some(Fault::Cable);
    assert!(sim.apply("repair", 5., 0.).is_err());
    sim.tick(15.);
    assert!(sim.bays[5].fault.is_none());
    assert_eq!(sim.bays[5].driver.as_ref().unwrap().id, waiting);
    assert!(sim.apply("repair", 5., 0.).is_ok());
}

#[test]
fn impatient_drivers_leave_while_the_fault_remains() {
    let mut sim = Simulation::new();
    sim.tick(94.);
    assert!(sim.bays[3].driver.is_some());
    let lost = sim.today.lost;
    sim.tick(1.);
    assert!(sim.bays[3].driver.is_none());
    assert_eq!(sim.bays[3].status(), Status::Fault);
    assert!(sim.today.lost > lost);
}

#[test]
fn challenge_paid_once_and_reports_close_at_midnight() {
    let mut sim = Simulation::new();
    sim.apply("reboot", 4., 0.).unwrap();
    sim.tick(170.);
    assert!(sim.today.sessions > TARGET);
    assert_eq!(sim.today.bonus, REWARD * DOLLAR);
    sim.tick(19.);
    let s = sim.view();
    assert_eq!(s["day"], 19);
    assert_eq!(s["minute"], 0);
    assert_eq!(s["reports"][0]["sessions"], 0);
    assert_eq!(s["reports"][1]["day"], 18);
    assert_eq!(s["reports"][1]["bonus"], 2500.0);
    assert_eq!(s["goal"]["current"], 0);
    assert!(sim.bays.iter().all(|b| b.sessions == 0));
}

#[test]
fn save_round_trips_mid_reboot_and_replays_across_frame_rates() {
    let mut sim = Simulation::new();
    sim.apply("reboot", 4., 0.).unwrap();
    sim.tick(1.025);
    let mut other = Simulation::from_save(&sim.save()).unwrap();
    sim.tick(200.);
    for _ in 0..12000 {
        other.tick(1. / 60.);
    }
    assert_eq!(sim.snapshot(), other.snapshot());
    assert!(Simulation::from_save(&other.save()).is_some());
}

#[test]
fn malformed_saves_cannot_create_out_of_bounds_models_or_sessions() {
    let saved = Simulation::new().save();
    assert!(Simulation::from_save("not json").is_none());
    assert!(Simulation::from_save(&saved.replace("\"version\":1", "\"version\":2")).is_none());
    assert!(Simulation::from_save(&saved.replace("\"model\":2", "\"model\":99")).is_none());
    assert!(
        Simulation::from_save(&saved.replace("\"delivered\":0", "\"delivered\":999999")).is_none()
    );
    assert!(Simulation::from_save(&saved.replace("\"limit\":500", "\"limit\":0")).is_none());
}

#[test]
fn peak_billing_uses_quarter_hour_average_and_only_charges_for_increases() {
    let mut ledger = Ledger::default();
    for (kw, due) in [(420, 0), (460, 80), (460, 0), (300, 0), (490, 60)] {
        for t in 0..INTERVAL - 1 {
            assert_eq!(ledger.meter(kw * 10, t), 0);
        }
        assert_eq!(ledger.meter(kw * 10, INTERVAL - 1), due * DOLLAR);
    }
    assert_eq!(ledger.demand_fee(), 140 * DOLLAR);
    assert_eq!(ledger.costs, ledger.demand_fee());
    // A brief spike doesn't rewrite the day's high.
    for t in 0..INTERVAL {
        assert_eq!(ledger.meter(if t == 0 { 5000 } else { 100 }, t), 0);
    }
    assert_eq!(ledger.peak, 4900);
}

#[test]
fn demand_charges_reconcile_with_cash_and_can_be_avoided() {
    for limit in [420., 500.] {
        let mut sim = Simulation::new();
        let opening = sim.cash;
        let opening_profit = sim.today.revenue - sim.today.costs;
        sim.apply("limit", 0., limit).unwrap();
        sim.apply("reboot", 4., 0.).unwrap();
        sim.tick(10.);
        let report = sim.today;
        assert_eq!(report.demand_fee() > 0, limit > 420.);
        assert_eq!(
            sim.cash - opening,
            report.revenue - report.costs - opening_profit
        );
    }
}

#[test]
fn sustained_demand_and_repeated_faults_produce_reloadable_saves() {
    let mut sim = Simulation::new();
    sim.apply("price", 0., 0.2).unwrap();
    sim.apply("limit", 0., 100.).unwrap();
    for _ in 0..8 {
        sim.tick(720.);
        sim = Simulation::from_save(&sim.save()).unwrap();
        assert!(sim.history.len() <= 6);
        assert!(sim.queue.len() <= 8);
    }
    assert_eq!(sim.history.len(), 6);
    assert!(sim.today.lost > 0);
}

#[test]
fn native_view_and_browser_snapshot_agree_across_save_and_repair() {
    let mut sim = Simulation::new();
    sim.tick(39.);
    let station = sim.station();
    let fault = station.bays[5];
    assert_eq!(fault.id, 6);
    assert!(fault.cable);
    assert_eq!(fault.status, Status::Fault);
    sim.apply("repair", fault.id as f64, 0.).unwrap();
    sim.tick(7.5);
    let native = sim.station();
    assert_eq!(native.bays[5].progress, 0.5);
    assert_eq!(native.bays[5].remaining, 15);
    assert_eq!(native.bays[5].status, Status::Repairing);

    let restored = Simulation::from_save(&sim.save()).unwrap();
    assert_eq!(native, restored.station());
    let web = restored.view();
    assert_eq!(web["load"], native.load);
    assert_eq!(web["cash"], native.cash);
    assert_eq!(web["reports"][0]["profit"], native.profit);
    assert_eq!(web["reports"][0]["energy"], native.energy);
    assert_eq!(web["reports"][0]["peak"], native.peak);
    assert_eq!(web["reports"][0]["sessions"], native.sessions);
    assert_eq!(web["bays"][5]["remaining"], native.bays[5].remaining);
    assert_eq!(web["bays"][5]["progress"], native.bays[5].progress);
}
