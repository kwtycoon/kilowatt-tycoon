//! Advance two stations with a single clock, command one charger, switch
//! subscriptions and replace the host without losing a delivery.
use kwt_server::{Command, Config, HZ, Layout, Network, NetworkId, Operation};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let network_id = NetworkId::new("example-network")?;
    let mut network = Network::with_id(
        network_id.clone(),
        vec![
            Config::accelerated(1, Layout::Express),
            Config::accelerated(2, Layout::Edison),
        ],
    )?;
    // The directory is available at tick zero. Physical controls become
    // available after the first scheduled step installs each station.
    network.step();
    let charger = network
        .equipment()
        .find(|c| c.id.location.0 == 1)
        .ok_or("Express has no chargers")?
        .id;
    network.apply(&Command::Operate {
        network_id,
        operation: Operation::Limit {
            charger,
            kw: Some(60.),
            until: None,
        },
    })?;

    // Observe a live delivery without depending on its exact opening tick.
    for _ in 0..120 * HZ {
        network.step();
        if network
            .outlet(charger)
            .is_some_and(|o| o.charging && o.wh > 0.)
        {
            break;
        }
    }
    let outlet = network.outlet(charger).ok_or("missing charger")?;
    assert!(outlet.charging && outlet.kw > 0. && outlet.kw <= 60.);
    let before = outlet.wh;
    let tick = network.tick;
    let cursor = network.event_cursor();
    let first = network.snapshot_for(|site| site == 1);
    let second = network.snapshot_for(|site| site == 2);
    assert_eq!(first["sites"][0]["id"], 1);
    assert_eq!(second["sites"][0]["id"], 2);
    assert_eq!(network.tick, tick);

    let checkpoint = network.checkpoint()?;
    drop(network);
    let mut resumed = Network::restore(&checkpoint)?;
    assert_eq!(resumed.event_cursor(), cursor);
    assert_eq!(resumed.outlet(charger).unwrap().wh, before);
    for _ in 0..HZ {
        resumed.step();
    }
    let after = resumed.outlet(charger).unwrap().wh;
    assert_eq!(resumed.tick, tick + HZ);
    assert!(after > before);
    let events = resumed.events_since(cursor)?;
    println!(
        "Two sites at tick {}, {:.1} Wh before restore, {:.1} Wh after one second, {} new events",
        resumed.tick,
        before,
        after,
        events.events.len()
    );
    Ok(())
}
