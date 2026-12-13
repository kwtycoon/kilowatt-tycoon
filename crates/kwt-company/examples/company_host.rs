//! A local host changes a price, dispatches a worker and resumes the same
//! company across UTC midnight. All times are fixed for repeatable playback.
use kwt_company::resources::StrategyControl;
use kwt_company::server::{
    Arrival, CommandStatus, Config, FaultType, HZ, Layout, LocationId, NetworkId, PatienceLevel,
    Scenario, ScheduledFault, TechnicianPlan, VehicleType,
};
use kwt_company::{Action, Company, GameCommand};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut host = Company::with_epoch(
        NetworkId::new("example-company")?,
        "2027-12-31T23:59:32Z".parse()?,
        vec![
            Config {
                utc_offset_seconds: Some(-18000),
                ..Config::new(1, Layout::Express)
            },
            Config {
                utc_offset_seconds: Some(19800),
                ..Config::new(2, Layout::FirstStreet)
            },
        ],
    )?;
    let charger = host
        .network()
        .equipment()
        .find(|c| c.id.location.0 == 2)
        .ok_or("missing cabinet")?
        .id;
    host.configure_scenario(Scenario {
        arrivals: [Arrival {
            tick: 2,
            location: LocationId(1),
            visit: "night-shift".into(),
            energy_kwh: Some(0.35),
            patience: Some(PatienceLevel::High),
            vehicle: Some(VehicleType::Sedan),
            model: None,
            inlet: None,
            connector: None,
        }]
        .into(),
        faults: [ScheduledFault {
            tick: 1,
            charger,
            fault: FaultType::GroundFault,
        }]
        .into(),
        technician: Some(TechnicianPlan {
            available_from: 1,
            available_until: 300 * HZ,
            travel_ticks: 3 * HZ,
            repair_ticks: 3 * HZ as u32,
        }),
    })?;
    host.step();
    let incident = host.network().sites[&2]
        .incident(0)
        .ok_or("missing incident")?;
    for (site, action, expected) in [
        (
            1,
            Action::Strategy {
                control: StrategyControl::EnergyPrice,
                decrease: false,
            },
            CommandStatus::Applied,
        ),
        (
            2,
            Action::Dispatch {
                outlet: 0,
                incident,
            },
            CommandStatus::Pending,
        ),
    ] {
        let station = &host.network().sites[&site];
        let command = GameCommand::bind(
            host.network().id().clone(),
            site,
            station.site().installation,
            &station.observations().outlets,
            action,
        )?;
        let result = host.execute_game(&command);
        assert_eq!(result.status, expected, "{result:?}");
        let view = host.snapshot_for(|id| id == site);
        assert_eq!(view["sites"].as_array().unwrap().len(), 1);
        assert_eq!(view["sites"][0]["id"], site);
        assert_eq!(host.tick(), 1);
    }

    let mut resumed = Company::restore(&host.checkpoint()?)?;
    for tick in 2..=90 * HZ {
        host.step();
        resumed.step();
        assert_eq!(host.tick(), resumed.tick());
        assert_eq!(
            host.network().event_cursor(),
            resumed.network().event_cursor()
        );
        if tick == 28 * HZ - 1 {
            resumed = Company::restore(&resumed.checkpoint()?)?;
        }
        if tick % (10 * HZ) == 0 || tick == 28 * HZ {
            let before = host.snapshot_for(|_| true);
            let after = resumed.snapshot_for(|_| true);
            for field in ["clock", "cash_cents", "delivered_wh", "calendar"] {
                assert_eq!(before[field], after[field], "{field} at tick {tick}");
            }
            assert_eq!(host.business_report(), resumed.business_report());
            println!(
                "tick {tick}, event {}, {} Wh, {} cents",
                before["event_cursor"], before["delivered_wh"], before["cash_cents"]
            );
        }
    }
    let result = resumed.business_report();
    assert_eq!(resumed.clock().utc_day, 2);
    assert_eq!(result.locations[0].served, 1);
    assert_eq!(result.locations[1].served, 0);
    assert!(result.repair_cost_cents > 0);
    println!(
        "One paid visit and one repair for {} cents after two restores",
        result.repair_cost_cents
    );
    Ok(())
}
