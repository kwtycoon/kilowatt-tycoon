//! Authorize one visit, cap a live charge and verify the result at the meter.
use kwt_server::{Command, Config, HZ, Layout, Network, Operation, Transition};

const CAP_KW: f32 = 20.0;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut network = Network::new(vec![Config {
        supervised: true,
        arrivals_until: 1, // Only generate the arrival at tick zero.
        ..Config::accelerated(1, Layout::Express)
    }])?;
    let mut cursor = 0;
    let mut session = None;
    let mut before_cap_wh = None;
    let mut verified = false;

    for _ in 0..120 * HZ {
        network.step();
        let batch = network.events_since(cursor)?;
        for event in batch.events {
            let operation = match event.event {
                Transition::AuthorizationRequested { attempt, visit } => {
                    let outlet = network.outlet(attempt.charger()).ok_or("missing charger")?;
                    assert!(outlet.awaiting_admission);
                    assert_eq!(outlet.kw, 0.0);
                    assert_eq!(outlet.wh, 0.0); // First visit on a fresh meter.
                    println!("{visit} plugged in at 0 kW. Authorizing this attempt.");
                    Operation::Authorize {
                        attempt,
                        visit,
                        allow: true,
                    }
                }
                Transition::ChargingStarted { session: id, .. } => {
                    session = Some(id);
                    continue;
                }
                Transition::MeterUpdated(m) if Some(m.session) == session && !verified => {
                    // Only a later reading can confirm the effect of our command.
                    if let Some(before) = before_cap_wh {
                        assert!(m.power_kw > 0.0 && m.power_kw <= CAP_KW);
                        assert!(m.meter_wh > before);
                        println!(
                            "Now delivering {:.1} kW. Meter advanced from {before:.2} to {:.2} Wh.",
                            m.power_kw, m.meter_wh
                        );
                        verified = true;
                        continue;
                    }
                    if m.power_kw <= CAP_KW {
                        continue;
                    }
                    before_cap_wh = Some(m.meter_wh);
                    println!(
                        "Delivering {:.1} kW. Requesting a {CAP_KW} kW cap.",
                        m.power_kw
                    );
                    Operation::Constraint {
                        charger: m.session.charger,
                        source: "controller".into(),
                        kw: Some(CAP_KW),
                        until: None,
                    }
                }
                Transition::ChargingStopped {
                    reading,
                    interrupted,
                    ..
                } if Some(reading.session) == session => {
                    assert!(verified, "charge ended before the cap was verified");
                    assert!(!interrupted, "charge was interrupted");
                    let elapsed = event.tick as f64 / HZ as f64;
                    println!(
                        "At {elapsed:.1} s the session ended with {:.2} Wh delivered.",
                        reading.energy_wh
                    );
                    return Ok(());
                }
                _ => continue,
            };
            network.apply(&Command::Operate {
                network_id: batch.network_id.clone(),
                operation,
            })?;
        }
        // Commands can emit more events at this tick. Read them in the next batch.
        cursor = batch.through;
    }
    Err("no completed charge within 120 simulated seconds".into())
}
