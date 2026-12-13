//! Station view shared by the native renderer and the browser HUD.
use super::*;
use serde_json::{Value, json};

/// Money in USD, power in kW, energy in kWh. Totals refer to the current day.
#[derive(Clone, Debug, PartialEq)]
pub struct StationView {
    pub day: u32,
    pub minute: u32,
    pub cash: f64,
    pub rating: f64,
    pub load: f64,
    pub price: f64,
    pub limit: u32,
    pub queue: usize,
    pub sessions: u32,
    pub lost: u32,
    pub profit: f64,
    pub energy: f64,
    pub peak: f64,
    pub bays: Vec<BayView>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BayView {
    /// One-based bay identifier accepted by Simulation::action.
    pub id: usize,
    pub model: usize,
    pub status: Status,
    pub vehicle: Option<u32>,
    pub power: f64,
    /// Fraction completed for the active charge or service.
    pub progress: f64,
    /// Simulated minutes left at the current power or service rate.
    pub remaining: u32,
    /// True for cable damage, including during technician service.
    pub cable: bool,
}

fn money(n: i64) -> f64 {
    n as f64 / DOLLAR as f64
}
fn energy(n: u32) -> f64 {
    n as f64 / KWH as f64
}

impl Ledger {
    fn profit(&self) -> f64 {
        money(self.revenue + self.bonus - self.costs)
    }
}

impl Bay {
    fn view(&self, id: usize, power: u32, arriving: bool) -> BayView {
        let driver = self.driver.as_ref();
        let (progress, remaining) = match (self.fault, driver) {
            (Some(f), _) if self.service > 0 => (
                1.0 - self.service as f64 / f.duration() as f64,
                self.service.div_ceil(MINUTE),
            ),
            (None, Some(d)) => (
                d.delivered as f64 / d.requested as f64,
                if power == 0 {
                    0
                } else {
                    (d.requested - d.delivered).div_ceil(power * MINUTE)
                },
            ),
            _ => (0.0, 0),
        };
        BayView {
            id,
            model: self.model,
            status: match self.status() {
                Status::Charging if arriving => Status::Arriving,
                status => status,
            },
            vehicle: driver.map(|d| d.id),
            power: power as f64 / 10.0,
            progress,
            remaining,
            cable: self.fault == Some(Fault::Cable),
        }
    }
}

impl Simulation {
    pub fn station(&self) -> StationView {
        let power = self.power();
        StationView {
            day: self.today.day,
            minute: self.time / MINUTE,
            cash: money(self.cash),
            rating: self.rating as f64 / 100.0,
            load: power.iter().sum::<u32>() as f64 / 10.0,
            price: self.price as f64 / 100.0,
            limit: self.limit,
            queue: self.queue.len(),
            sessions: self.today.sessions,
            lost: self.today.lost,
            profit: self.today.profit(),
            energy: energy(self.today.energy),
            peak: self.today.peak as f64 / 10.0,
            bays: self
                .bays
                .iter()
                .enumerate()
                .map(|(i, b)| b.view(i + 1, power[i], self.arriving(i)))
                .collect(),
        }
    }

    pub(super) fn view(&self) -> Value {
        let site = self.station();
        let bays = site.bays.iter().zip(&self.bays).map(|(v, b)| {
            let d = b.driver.as_ref();
            json!({
                "id": v.id, "model": v.model, "status": v.status, "fault": b.fault,
                "vehicle": v.vehicle, "power": v.power,
                "progress": v.progress, "remaining": v.remaining,
                "patience": d.filter(|_| b.fault.is_some()).map(|d| d.patience.div_ceil(MINUTE)),
                "energy": energy(d.map_or(0, |d| d.delivered)), "sessions": b.sessions
            })
        }).collect::<Vec<_>>();
        let reports = std::iter::once(&self.today).chain(&self.history).map(|l| json!({
            "day": l.day, "sessions": l.sessions, "lost": l.lost, "energy": energy(l.energy),
            "revenue": money(l.revenue), "costs": money(l.costs), "investment": money(l.investment),
            "demandFee": money(l.demand_fee()),
            "bonus": money(l.bonus), "profit": l.profit(),
            "peak": l.peak as f64 / 10.0,
        })).collect::<Vec<_>>();
        json!({
            "day": site.day, "minute": site.minute, "cash": site.cash,
            "rating": site.rating, "limit": site.limit, "capacity": CAPACITY,
            "peakRate": PEAK_RATE, "allowance": ALLOWANCE,
            "price": site.price, "baseDemand": self.base_demand(),
            "demand": self.demand(), "queue": site.queue,
            "load": site.load, "bays": bays,
            "models": MODELS.each_ref().map(|m| json!({"name":m.name,"power":m.power as f64 / 10.0, "cost":m.cost})),
            "repairCost": REPAIR_COST, "reports": reports, "events": self.events,
            "goal": {"title": "Quick turnover", "current": site.sessions.min(TARGET),
                "target": TARGET, "reward": REWARD, "complete": site.sessions >= TARGET},
        })
    }
}
