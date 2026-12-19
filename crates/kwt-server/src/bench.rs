use kwt_server::*;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// Absolute deadlines keep wall time independent of step and output cost.
pub fn wait_until(due: Instant, burst: &mut u32) -> bool {
    let now = Instant::now();
    if now < due {
        std::thread::sleep(due - now);
        *burst = 0;
        return false;
    }
    *burst += 1;
    if *burst == 4 {
        std::thread::yield_now();
        *burst = 0;
    }
    true
}

pub fn interval(ticks: u64) -> Duration {
    kwt_engine::period::elapsed(ticks)
}

/// Pace whole intervals on absolute deadlines. Never discard the backlog or
/// let a single long frame turn into a large movement or metering step.
pub fn run(count: u32, warm: u64, seconds: u64, paced: bool) -> Result<Value, String> {
    assert!((1..=u32::from(u16::MAX)).contains(&count) && seconds > 0);
    let start = Instant::now();
    let steps = seconds * HZ;
    let mut sites: Vec<_> = (1..=count)
        .map(|id| {
            let mut config = Config::accelerated(id, Layout::Express);
            config.arrivals_until = HZ * (warm + seconds);
            Station::new(config)
        })
        .collect::<Result<_, _>>()?;
    let startup = start.elapsed();
    let mut samples = Vec::with_capacity(steps as usize);
    let mut late = 0;
    let mut catch_up = 0;
    let mut max_lag = Duration::ZERO;
    let mut mark = 0;
    let mut burst = 0;
    let epoch = Instant::now();
    let end = epoch + interval(warm * HZ + steps);
    let mut opening = Value::Null;
    // Preserve the campaign benchmark's f32 receipt sum. The engine keeps
    // a higher-precision running total for continuous operation.
    let mut revenue = 0_f32;
    for i in 0..warm * HZ + steps {
        let due = epoch + interval(i);
        let measuring = i >= warm * HZ;
        if i == warm * HZ {
            opening = summary(&sites[0], revenue);
        }
        if paced && i > 0 && wait_until(due, &mut burst) && measuring {
            catch_up += 1;
        }
        let t = Instant::now();
        step(&mut sites, &mut revenue);
        let done = Instant::now();
        if measuring {
            samples.push((done - t).as_secs_f64() * 1000.);
            if done <= end {
                mark += 1;
            }
            let lag = done.saturating_duration_since(epoch + interval(i + 1));
            if !lag.is_zero() {
                late += 1;
            }
            max_lag = max_lag.max(lag);
        }
    }
    let final_lag = Instant::now().saturating_duration_since(end);
    if paced {
        std::thread::sleep(end.saturating_duration_since(Instant::now()));
    }
    let wall = epoch.elapsed();
    let measured = summary(&sites[0], revenue);
    let drain = Instant::now();
    let mut drain_steps = 0;
    while sites.iter().any(|s| {
        !s.observations().active.is_empty()
            || s.site().arrivals.next_driver_index < s.site().arrivals.drivers.len()
    }) {
        assert!(drain_steps < 180 * HZ, "station failed to clear");
        step(&mut sites, &mut revenue);
        drain_steps += 1;
    }
    let drain_ms = drain.elapsed().as_secs_f64() * 1000.;
    let obs = sites[0].observations();
    for s in &sites {
        assert_eq!(s.tick(), steps + warm * HZ + drain_steps);
        assert_eq!(s.tick(), s.observations().tick);
        compare_replay(obs, s.observations(), LocationId(s.config.site))?;
        assert_eq!(s.site().sessions, sites[0].site().sessions);
        assert_eq!(s.site().meter.energy, sites[0].site().meter.energy);
        assert_eq!(s.site().meter.net_bill(), sites[0].site().meter.net_bill());
    }
    assert_eq!(obs.arrivals, obs.exits);
    assert_eq!(obs.arrivals, sites[0].site().sessions as usize);
    assert!(obs.peak_queue > 0);
    if let Some(path) = std::env::var_os("KW_TRACE") {
        std::fs::write(path, serde_json::to_vec_pretty(obs).unwrap()).unwrap();
    }
    samples.sort_by(f64::total_cmp);
    let quantile = |pct: usize| samples[(samples.len() * pct).div_ceil(100) - 1];
    Ok(
        json!({"worlds":count,"paced":paced,"warmup_s":warm,"seconds":seconds,"scheduled":steps,"steps_at_mark":mark,
        "startup_ms":startup.as_secs_f64()*1000., "elapsed_s":wall.as_secs_f64(),"drain_steps":drain_steps,"unpaced_drain_ms":drain_ms,
        "p50_ms":quantile(50),"p95_ms":quantile(95),"p99_ms":quantile(99),"max_ms":quantile(100),
        "missed":late,"catch_up":catch_up,"max_lag_ms":max_lag.as_secs_f64()*1000.,"final_lag_ms":final_lag.as_secs_f64()*1000.,
        "per_site_start":opening,"per_site_end":measured,"per_site_drained":summary(&sites[0], revenue),"workers":bevy::tasks::ComputeTaskPool::try_get().map_or(0, |pool|pool.thread_num())}),
    )
}

/// Each copy of the fixture has its own location. Project the expected
/// identities into that location, leaving the observed IDs untouched.
/// This also checks the reference station against its own configured ID.
fn compare_replay(
    reference: &Observations,
    actual: &Observations,
    location: LocationId,
) -> Result<(), String> {
    let site = location.0;
    if reference.tick != actual.tick
        || reference.arrivals != actual.arrivals
        || reference.exits != actual.exits
        || reference.peak_queue != actual.peak_queue
        || !actual.active.is_empty()
        || reference.outlets.len() != actual.outlets.len()
        || reference.trace.len() != actual.trace.len()
    {
        return Err(format!(
            "different replay totals or unfinished visits at site {site}"
        ));
    }
    for (i, (expected, observed)) in reference.outlets.iter().zip(&actual.outlets).enumerate() {
        let mut expected = expected.clone();
        expected.charger_id.location = location;
        if observed.contact.is_some() || *observed != expected {
            return Err(format!("different drained outlet {i} at site {site}"));
        }
    }
    for (i, (expected, observed)) in reference.trace.iter().zip(&actual.trace).enumerate() {
        let mut expected = expected.clone();
        if let Some(id) = &mut expected.state.charger_id {
            id.location = location;
        }
        let assigned = match observed.state.outlet {
            Some(index) => Some(
                actual
                    .outlets
                    .get(index)
                    .ok_or_else(|| format!("unknown outlet in event {i} at site {site}"))?
                    .charger_id,
            ),
            None => None,
        };
        if observed.state.charger_id != assigned || *observed != expected {
            return Err(format!(
                "different event {i} at site {site}, tick {}",
                observed.tick
            ));
        }
    }
    Ok(())
}

#[test]
fn replay_checks_site_identity_and_detects_real_divergence() {
    let fixture = |location| {
        let charger_id = ChargerId {
            location: LocationId(location),
            serial: 1,
        };
        let mut outlets = vec![Outlet::default()];
        outlets[0].charger_id = charger_id;
        Observations {
            outlets,
            trace: vec![VisitEvent {
                tick: 1,
                visit: "driver".into(),
                state: Visit {
                    outlet: Some(0),
                    charger_id: Some(charger_id),
                    ..Default::default()
                },
            }],
            ..Default::default()
        }
    };
    let reference = fixture(1);
    let compare = |site: &Observations| compare_replay(&reference, site, LocationId(2));
    compare(&fixture(2)).unwrap();
    assert!(compare(&reference).is_err());
    let mut wrong = fixture(2);
    wrong.trace[0].state.charger_id = Some(reference.outlets[0].charger_id);
    assert!(compare(&wrong).is_err());
    let mut wrong = fixture(2);
    wrong.trace[0].state.outlet = Some(1);
    assert!(compare_replay(&wrong, &wrong, LocationId(2)).is_err());
    let mut changed = fixture(2);
    changed.trace[0].tick += 1;
    assert!(compare(&changed).is_err());
    let mut changed = fixture(2);
    changed.trace[0].state.kwh = 0.1;
    assert!(compare(&changed).is_err());
    let mut changed = fixture(2);
    changed.outlets[0].wh = 1.;
    assert!(compare(&changed).is_err());
    let mut changed = fixture(2);
    changed.outlets[0].revenue = 1.;
    assert!(compare(&changed).is_err());
}

fn step(sites: &mut [Station], revenue: &mut f32) {
    for s in sites.iter_mut() {
        s.step();
    }
    for sale in sites[0]
        .observations()
        .outlets
        .iter()
        .filter_map(|o| o.sale)
    {
        *revenue += sale;
    }
}

fn summary(station: &Station, revenue: f32) -> Value {
    let o = station.observations();
    let site = station.site();
    json!({"ticks":station.tick(),"arrivals":o.arrivals,"exits":o.exits,"active":o.active.len(),"completed":site.sessions,
        "abandoned":o.exits.saturating_sub(site.sessions as usize),"peak_queue":o.peak_queue,"outlets":o.outlets,"bill":site.meter.net_bill(),
        "energy":site.meter.energy,"revenue":revenue,"trace_crc32":crc32fast::hash(&serde_json::to_vec(&o.trace).unwrap())})
}
