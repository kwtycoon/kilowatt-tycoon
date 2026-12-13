//! The full save includes in-flight jobs and partial meter windows. Validate before stepping.
use super::*;

impl Simulation {
    pub fn from_save(data: &str) -> Option<Self> {
        if data.len() > 65536 {
            return None;
        }
        let sim: Self = serde_json::from_str(data).ok()?;
        let valid_driver = |d: &Driver| {
            (1..sim.next_id).contains(&d.id)
                && d.delivered < d.requested
                && d.requested <= 100 * KWH
                && (1..=3500).contains(&d.max_power)
                && (1..=190 * MINUTE).contains(&d.patience)
                && (20..=90).contains(&d.price)
        };
        let valid = sim.version == VERSION
            && sim.time < DAY
            && (0.0..1.0).contains(&sim.substep)
            && sim.cash.abs_diff(0) <= (1_000_000_000 * DOLLAR) as u64
            && (100..=500).contains(&sim.rating)
            && (20..=90).contains(&sim.price)
            && (100..=CAPACITY).contains(&sim.limit)
            && sim.limit.is_multiple_of(10)
            && sim.traffic < HOUR
            && (9..=1_000_000_000).contains(&sim.next_id)
            && sim.queue.len() <= 10
            && sim
                .queue
                .iter()
                .all(|d| valid_driver(d) && d.patience < 20 * MINUTE)
            && sim
                .queue
                .iter()
                .zip(sim.queue.iter().skip(1))
                .all(|(a, b)| a.patience < b.patience)
            && sim.events.len() <= 12
            && sim
                .events
                .iter()
                .all(|e| e.minute < 24 * 60 && e.bay.is_none_or(|id| (1..=BAYS).contains(&id)))
            && sim.history.len() <= 6
            && sim.bays.iter().all(|b| {
                b.model < MODELS.len()
                    && (b.model != 0 || (b.driver.is_none() && b.fault.is_none()))
                    && b.driver.as_ref().is_none_or(valid_driver)
                    && b.service <= b.fault.map_or(0, Fault::duration)
                    && b.sessions <= 1000
            })
            && sim
                .bays
                .iter()
                .filter(|b| b.status() == Status::Repairing)
                .count()
                <= 1
            && std::iter::once(&sim.today).chain(&sim.history).all(|l| {
                (1..=1_000_000).contains(&l.day)
                    && l.sessions <= 10000
                    && l.lost <= 10000
                    && l.energy <= 24 * CAPACITY * KWH
                    && l.peak <= CAPACITY * 10
                    && l.interval_energy <= INTERVAL * CAPACITY * 10
                    && [l.revenue, l.costs, l.bonus, l.investment]
                        .into_iter()
                        .all(|v| (0..=10_000_000 * DOLLAR).contains(&v))
            });
        valid.then_some(sim)
    }
}
