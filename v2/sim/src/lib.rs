//! Quick Charge Express. Native tests and the web game run the same fixed-step simulation.
//! One step is six game seconds. Power is in tenths of a kW so delivery, metering and
//! billing are integers even when the transformer is splitting a charge between bays.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use wasm_bindgen::prelude::*;

mod storage;
mod view;
pub use view::{BayView, StationView};

const MINUTE: u32 = 10;
const HOUR: u32 = 60 * MINUTE;
const DAY: u32 = 24 * HOUR;
const KWH: u32 = 10 * HOUR;
const DOLLAR: i64 = 100 * KWH as i64;
pub const CAPACITY: u32 = 500;
pub const ALLOWANCE: u32 = 420;
pub const PEAK_RATE: i64 = 2;
const INTERVAL: u32 = 15 * MINUTE;
const ENERGY_CENTS: u32 = 18;
pub const REPAIR_COST: i64 = 350;
pub const TARGET: u32 = 40;
pub const REWARD: i64 = 2500;
const BAYS: usize = 8;
const VERSION: u8 = 1;

// Match BuildTool prices. This site has no ad network so excludes the ad-supported DC 100.
pub struct Model {
    pub name: &'static str,
    /// Nameplate power in tenths of a kW.
    pub power: u32,
    /// Installed price in whole dollars, before trade-in credit.
    pub cost: i64,
}

impl Model {
    const fn new(name: &'static str, power: u32, cost: i64) -> Self {
        Self { name, power, cost }
    }
}

pub const MODELS: [Model; 5] = [
    Model::new("Vacant", 0, 0),
    Model::new("Level 2", 115, 3000),
    Model::new("DC 50", 500, 40000),
    Model::new("DC 150", 1500, 80000),
    Model::new("DC 350", 3500, 150000),
];

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Fault {
    Communication,
    Cable,
}

impl Fault {
    fn duration(self) -> u32 {
        match self {
            Self::Communication => 6 * MINUTE,
            Self::Cable => 30 * MINUTE,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Driver {
    id: u32,
    requested: u32,
    delivered: u32,
    max_power: u32,
    patience: u32,
    price: u32,
}

impl Driver {
    fn new(id: u32, kwh: u32, max_kw: u32) -> Self {
        Self {
            id,
            requested: kwh * KWH,
            delivered: 0,
            max_power: max_kw * 10,
            patience: 20 * MINUTE,
            price: 48,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Bay {
    model: usize,
    driver: Option<Driver>,
    fault: Option<Fault>,
    service: u32,
    sessions: u32,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Empty,
    Available,
    Arriving,
    Charging,
    Fault,
    Rebooting,
    Repairing,
}

impl Bay {
    fn status(&self) -> Status {
        match self.fault {
            Some(_) if self.service == 0 => Status::Fault,
            Some(Fault::Communication) => Status::Rebooting,
            Some(Fault::Cable) => Status::Repairing,
            None if self.model == 0 => Status::Empty,
            None if self.driver.is_some() => Status::Charging,
            None => Status::Available,
        }
    }

    fn request(&self) -> u32 {
        match (&self.driver, self.fault) {
            (Some(d), None) => d
                .max_power
                .min(MODELS[self.model].power)
                .min(d.requested - d.delivered),
            _ => 0,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Ledger {
    day: u32,
    sessions: u32,
    lost: u32,
    peak: u32,
    interval_energy: u32,
    energy: u32,
    revenue: i64,
    costs: i64,
    investment: i64,
    bonus: i64,
}

impl Ledger {
    fn demand_fee(&self) -> i64 {
        i64::from(self.peak.saturating_sub(ALLOWANCE * 10)) * PEAK_RATE * DOLLAR / 10
    }

    // Utility meters close on quarter hours. Only a new high increases the bill.
    fn meter(&mut self, load: u32, time: u32) -> i64 {
        self.interval_energy += load;
        if !(time + 1).is_multiple_of(INTERVAL) {
            return 0;
        }
        let previous = self.demand_fee();
        self.peak = self.peak.max(self.interval_energy / INTERVAL);
        self.interval_energy = 0;
        let fee = self.demand_fee() - previous;
        self.costs += fee;
        fee
    }
}

#[derive(Serialize, Deserialize)]
struct Event {
    day: u32,
    minute: u32,
    text: String,
    bay: Option<usize>,
}

#[wasm_bindgen]
#[derive(Serialize, Deserialize)]
pub struct Simulation {
    version: u8,
    time: u32,
    substep: f64,
    cash: i64,
    rating: u32,
    limit: u32,
    price: u32,
    bays: [Bay; BAYS],
    #[serde(skip)]
    parked: Option<[Option<u32>; BAYS]>,
    queue: VecDeque<Driver>,
    next_id: u32,
    traffic: u32,
    today: Ledger,
    history: VecDeque<Ledger>,
    events: VecDeque<Event>,
}

impl Default for Simulation {
    fn default() -> Self {
        let mut bays = [0, 2, 3, 3, 3, 3, 4, 3].map(|model| Bay {
            model,
            ..Bay::default()
        });
        bays[3].fault = Some(Fault::Communication);
        bays[3].driver = Some(Driver {
            // Leave time for the player to explore the opening incident.
            patience: 190 * MINUTE,
            ..Driver::new(4, 38, 126)
        });
        for (i, max_kw, delivered) in [(4, 90, 8), (5, 100, 29), (6, 106, 14), (7, 90, 19)] {
            bays[i].driver = Some(Driver {
                delivered: delivered * KWH,
                ..Driver::new(i as u32 + 1, 40, max_kw)
            });
            bays[i].sessions = 8;
        }
        let mut sim = Self {
            version: VERSION,
            time: 17 * HOUR + 42 * MINUTE,
            substep: 0.0,
            cash: 184250 * DOLLAR,
            rating: 480,
            limit: CAPACITY,
            price: 48,
            bays,
            parked: None,
            queue: VecDeque::new(),
            next_id: 9,
            traffic: 0,
            today: Ledger {
                day: 18,
                sessions: 32,
                energy: 1250 * KWH,
                peak: 4200,
                interval_energy: 3860 * 12 * MINUTE,
                revenue: 600 * DOLLAR,
                costs: 225 * DOLLAR,
                ..Ledger::default()
            },
            history: VecDeque::new(),
            events: VecDeque::new(),
        };
        sim.log(Some(3), "Communication error".into());
        sim
    }
}

#[wasm_bindgen]
impl Simulation {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    /// At 1x one real second advances two station minutes. Cap single calls to one day.
    pub fn tick(&mut self, seconds: f64) {
        if seconds.is_finite() && seconds > 0.0 {
            let elapsed = self.substep + (seconds * 20.0).min(DAY as f64);
            let steps = (elapsed + 1e-9) as u32;
            self.substep = (elapsed - steps as f64).max(0.0);
            for _ in 0..steps {
                self.step();
            }
        }
    }

    /// Return an empty string on success and a displayable reason on rejection.
    pub fn action(&mut self, kind: &str, id: f64, value: f64) -> String {
        self.apply(kind, id, value).err().unwrap_or_default().into()
    }

    pub fn save(&self) -> String {
        serde_json::to_string(self).expect("valid station")
    }

    pub fn restore(json: &str) -> Result<Simulation, JsError> {
        Self::from_save(json)
            .ok_or_else(|| JsError::new("This station save is invalid or incompatible."))
    }

    pub fn snapshot(&self) -> String {
        self.view().to_string()
    }
}

impl Simulation {
    /// Opt into physical arrivals. Each entry is the driver ID parked at that bay,
    /// in bay order. Until called (including after a load), assignments park instantly.
    pub fn set_parked(&mut self, parked: [Option<u32>; BAYS]) {
        self.parked = Some(parked);
    }

    fn arriving(&self, i: usize) -> bool {
        self.parked.as_ref().is_some_and(|parked| {
            self.bays[i]
                .driver
                .as_ref()
                .is_some_and(|d| parked[i] != Some(d.id))
        })
    }

    fn apply(&mut self, kind: &str, id: f64, value: f64) -> Result<(), &'static str> {
        match kind {
            "price" => {
                let cents = (value * 100.0).round();
                if !(20.0..=90.0).contains(&cents) || (cents - value * 100.0).abs() > 1e-8 {
                    return Err("Set a price between $0.20 and $0.90 per kWh.");
                }
                self.price = cents as u32;
                self.log(None, format!("Price set to ${value:.2}/kWh"));
                return Ok(());
            }
            "limit" => {
                if !(100.0..=CAPACITY as f64).contains(&value) || value % 10.0 != 0.0 {
                    return Err("Set a limit from 100 to 500 in steps of 10.");
                }
                self.limit = value as u32;
                self.log(None, format!("Power limited to {} kW", self.limit));
                return Ok(());
            }
            _ => {}
        }
        if !(1.0..=BAYS as f64).contains(&id) || id.fract() != 0.0 {
            return Err("Select a bay first.");
        }
        let index = id as usize - 1;
        let bay = &self.bays[index];
        let message = match kind {
            "build" | "upgrade" => {
                let valid = if kind == "build" {
                    Status::Empty
                } else {
                    Status::Available
                };
                if bay.status() != valid {
                    return Err("This bay is not ready for construction.");
                }
                let next = value as usize;
                if value != next as f64 || next >= MODELS.len() || next <= bay.model {
                    return Err("Select a higher capacity charger.");
                }
                let cost = (MODELS[next].cost - MODELS[bay.model].cost) * DOLLAR;
                if cost > self.cash {
                    return Err("Insufficient funds.");
                }
                self.cash -= cost;
                self.today.investment += cost;
                self.bays[index].model = next;
                format!("{} installed", MODELS[next].name)
            }
            "reboot" | "repair" => {
                let fault = if kind == "repair" {
                    Fault::Cable
                } else {
                    Fault::Communication
                };
                if bay.fault != Some(fault) || bay.service > 0 {
                    return Err("This charger cannot take that action.");
                }
                if fault == Fault::Cable {
                    if self.bays.iter().any(|b| b.status() == Status::Repairing) {
                        return Err("The technician is already on a call.");
                    }
                    if self.cash < REPAIR_COST * DOLLAR {
                        return Err("Insufficient funds.");
                    }
                    self.cash -= REPAIR_COST * DOLLAR;
                    self.today.costs += REPAIR_COST * DOLLAR;
                }
                // A confirmed service time keeps the waiting driver at the site.
                let bay = &mut self.bays[index];
                bay.service = fault.duration();
                if let Some(driver) = &mut bay.driver {
                    driver.patience = driver.patience.max(bay.service);
                }
                if fault == Fault::Cable {
                    "Technician dispatched"
                } else {
                    "Soft reboot started"
                }
                .into()
            }
            _ => return Err("Unknown action."),
        };
        self.log(Some(index), message);
        Ok(())
    }

    // Equal share with redistribution: small loads fill first, freeing the rest
    // for the larger chargers. Rounding never pushes us past the transformer limit.
    fn power(&self) -> [u32; BAYS] {
        let mut result = std::array::from_fn(|i| {
            if self.arriving(i) {
                0
            } else {
                self.bays[i].request()
            }
        });
        let mut order: [usize; BAYS] = std::array::from_fn(|i| i);
        order.sort_unstable_by_key(|i| (result[*i], *i));
        let mut remaining = self.limit * 10;
        for (n, i) in order.into_iter().enumerate() {
            result[i] = result[i].min(remaining / (BAYS - n) as u32);
            remaining -= result[i];
        }
        result
    }

    fn log(&mut self, index: Option<usize>, text: String) {
        self.events.push_front(Event {
            day: self.today.day,
            minute: self.time / MINUTE,
            text,
            bay: index.map(|i| i + 1),
        });
        self.events.truncate(12);
    }

    fn base_demand(&self) -> u32 {
        match self.time / HOUR {
            0..=5 => 4,
            7..=9 | 16..=19 => 15,
            _ => 10,
        }
    }

    fn demand(&self) -> u32 {
        ((self.base_demand() * (196 - 2 * self.price) + 50) / 100).max(1)
    }

    fn step(&mut self) {
        self.charge_and_service();
        self.route_traffic();
        self.advance_clock();
    }

    fn charge_and_service(&mut self) {
        let power = self.power();
        self.cash -= self.today.meter(power.iter().sum(), self.time);
        for (i, output) in power.into_iter().enumerate() {
            let bay = &mut self.bays[i];
            if bay.service > 0 {
                bay.service -= 1;
                if bay.service == 0 {
                    bay.fault = None;
                    self.log(Some(i), "Charger back online".into());
                    continue;
                }
            }
            let Some(driver) = &mut bay.driver else {
                continue;
            };
            if bay.fault.is_some() {
                driver.patience -= 1;
                if driver.patience == 0 {
                    bay.driver = None;
                    self.lose_driver(Some(i));
                }
                continue;
            }

            if output == 0 {
                continue;
            }
            let income = i64::from(output * driver.price);
            let cost = i64::from(output * ENERGY_CENTS);
            self.today.energy += output;
            self.today.revenue += income;
            self.today.costs += cost;
            self.cash += income - cost;
            driver.delivered += output;
            if driver.delivered == driver.requested {
                let energy = driver.requested / KWH;
                bay.driver = None;
                bay.sessions += 1;
                self.today.sessions += 1;
                self.rating = (self.rating + 1).min(500);
                self.log(Some(i), format!("Session complete · {energy} kWh"));
                if self.today.sessions == TARGET {
                    self.today.bonus = REWARD * DOLLAR;
                    self.cash += self.today.bonus;
                    self.log(None, "Quick turnover complete · +$2,500".into());
                }
            }
        }
    }

    fn route_traffic(&mut self) {
        self.traffic += self.demand();
        if self.traffic >= HOUR {
            self.traffic -= HOUR;
            let id = self.next_id;
            self.next_id += 1;
            let max_kw = if id.is_multiple_of(4) {
                250
            } else {
                84 + (id % 81 * 17) % 81
            };
            self.queue
                .push_back(Driver::new(id, 24 + (id % 23 * 7) % 23, max_kw));
        }
        // Route drivers to the fastest available bay; FIFO for everyone waiting.
        while !self.queue.is_empty() {
            let Some(bay) = self
                .bays
                .iter_mut()
                .filter(|b| b.status() == Status::Available)
                .max_by_key(|b| b.model)
            else {
                break;
            };
            let mut driver = self.queue.pop_front().unwrap();
            driver.price = self.price;
            driver.patience = 20 * MINUTE;
            bay.driver = Some(driver);
        }
        for waiting in &mut self.queue {
            waiting.patience -= 1;
        }
        if self.queue.front().is_some_and(|d| d.patience == 0) {
            self.queue.pop_front();
            self.lose_driver(None);
        }
    }

    fn advance_clock(&mut self) {
        self.time += 1;
        if self.time == DAY {
            self.time = 0;
            let tomorrow = Ledger {
                day: self.today.day + 1,
                ..Ledger::default()
            };
            self.history
                .push_front(std::mem::replace(&mut self.today, tomorrow));
            self.history.truncate(6);
            for bay in &mut self.bays {
                bay.sessions = 0;
            }
            self.log(None, "New day · reports updated".into());
        }
        // Stagger predictable incidents so the same save always replays identically.
        if self.time % (2 * HOUR) == HOUR {
            let hour = self.time / HOUR;
            let start = ((self.today.day % 8 + hour) % 8) as usize;
            if let Some(i) = (0..BAYS)
                .map(|offset| (start + offset) % BAYS)
                .find(|&i| self.bays[i].model != 0 && self.bays[i].fault.is_none())
            {
                let (cause, text) = if hour % 4 == 3 {
                    (Fault::Cable, "Cable damaged")
                } else {
                    (Fault::Communication, "Communication error")
                };
                self.bays[i].fault = Some(cause);
                self.log(Some(i), text.into());
            }
        }
    }

    fn lose_driver(&mut self, bay: Option<usize>) {
        self.today.lost += 1;
        self.rating = self.rating.saturating_sub(10).max(100);
        self.log(bay, "Driver left after waiting".into());
    }
}

#[cfg(test)]
mod tests;
