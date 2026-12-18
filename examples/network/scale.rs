//! Real network (including accounts, dispatch and per-site observations).
//! Keep output and timing history bounded even for an open-ended run.
use crate::bench::{interval, wait_until};
use kilowatt_tycoon::systems::headless::*;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

pub fn sites(count: u32) -> Result<Vec<Config>, &'static str> {
    if !(1..=u32::from(u16::MAX)).contains(&count) {
        return Err("site count must fit the four-digit hexadecimal test token prefix");
    }
    Ok((1..=count)
        .map(|id| {
            let mut config = Config::new(id, Layout::EightBay);
            config.arrivals_until = u64::MAX;
            config
        })
        .collect())
}

/// Read only counters and outlet registers. No world or driver serialization.
pub fn totals(network: &Network) -> Value {
    let mut chargers = 0;
    let mut charging = 0;
    let mut powered = 0;
    let mut arrivals = 0;
    let mut exits = 0;
    let mut sales = 0;
    let mut wh = 0.;
    let mut kw = 0.;
    for site in network.sites.values() {
        let obs = site.observations();
        arrivals += obs.arrivals;
        exits += obs.exits;
        chargers += obs.outlets.len();
        for o in &obs.outlets {
            charging += usize::from(o.charging);
            powered += usize::from(o.kw > 0.);
            sales += o.receipts;
            wh += o.wh;
            kw += f64::from(o.kw);
        }
    }
    json!({"sites":network.sites.len(),"chargers":chargers,"charging":charging,"powered":powered,
        "arrivals":arrivals,"exits":exits,"receipts":sales,"kw":kw,"kwh":wh/1000.})
}

pub fn run(mut args: impl Iterator<Item = String>) -> Result<(), &'static str> {
    let count = args
        .next()
        .as_deref()
        .unwrap_or("250")
        .parse()
        .map_err(|_| "expected a positive site count")?;
    let seconds: u64 = args
        .next()
        .as_deref()
        .unwrap_or("0")
        .parse()
        .map_err(|_| "expected seconds as a nonnegative integer")?;
    let paced = match args.next().as_deref() {
        None => true,
        Some("--unpaced") if args.next().is_none() => false,
        _ => return Err("usage: network scale [sites [seconds [--unpaced]]]"),
    };

    if !paced && seconds == 0 {
        return Err("an unpaced run requires a duration");
    }
    let start = Instant::now();
    let mut network = Network::new(sites(count)?)?;
    // Bevy initializes schedules, entities and route grids on the first step.
    // Include this tick in simulation time and charge it to startup separately.
    network.step();
    println!(
        "{}",
        json!({"startup_ms":start.elapsed().as_secs_f64()*1000., "hz":HZ, "paced":paced,
        "tick":network.tick, "totals":totals(&network)})
    );
    let epoch = Instant::now();
    let mut burst = 0;
    let mut missed = 0_u64;
    let mut max_lag = Duration::ZERO;
    let mut work = Duration::ZERO;
    let mut max_step = Duration::ZERO;
    loop {
        if paced {
            wait_until(epoch + interval(network.tick), &mut burst);
        }
        let before = Instant::now();
        network.step();
        let done = Instant::now();
        let elapsed = done - before;
        work += elapsed;
        max_step = max_step.max(elapsed);
        if paced {
            let lag = done.saturating_duration_since(epoch + interval(network.tick));
            max_lag = max_lag.max(lag);
            missed += u64::from(!lag.is_zero());
        }
        if network.tick.is_multiple_of(HZ) {
            let seconds_done = network.tick / HZ;
            let lag = done.saturating_duration_since(epoch + interval(network.tick));
            println!(
                "{}",
                json!({"tick":network.tick,"seconds":seconds_done, "elapsed_s":epoch.elapsed().as_secs_f64(),
                "work_ms":work.as_secs_f64()*1000., "max_step_ms":max_step.as_secs_f64()*1000.,
                "missed":missed,"lag_ms":lag.as_secs_f64()*1000., "max_lag_ms":max_lag.as_secs_f64()*1000.,
                "totals":totals(&network)})
            );
            if seconds_done == seconds {
                if paced {
                    std::thread::sleep(
                        (epoch + interval(network.tick)).saturating_duration_since(Instant::now()),
                    );
                }
                return Ok(());
            }
            work = Duration::ZERO;
            max_step = Duration::ZERO;
        }
    }
}
