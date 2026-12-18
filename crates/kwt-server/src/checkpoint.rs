//! Checkpoint the company and every site at the same committed tick.
//! Protocol adapters and their transactional outbox remain in SQLite.
use super::*;
use crate::{
    contracts::Agreements,
    operations::{Accounts, Booking, Calendar},
    service::Contracts,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use kwt_engine::{control::Register, headless::StationCheckpoint};
use std::collections::BTreeMap;

const VERSION: u32 = 1;
const MAX_BYTES: usize = 128 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Company {
    version: u32,
    tick: u64,
    reporting_start: u64,
    draining: bool,
    accounts: Accounts,
    calendar: Calendar,
    fleet: BTreeMap<String, Booking>,
    agreements: Agreements,
    sites: Vec<Property>,
}

#[derive(Serialize, Deserialize)]
struct Property {
    config: Config,
    station: StationCheckpoint,
    arrivals: usize,
    exits: usize,
    peak_queue: usize,
    active: BTreeMap<String, Visit>,
    events: Vec<(u64, String, Visit)>,
    outlets: Vec<(Outlet, Register, Option<u64>)>,
    pending: Contracts,
}

impl Network {
    /// A single opaque zlib frame with an integrity check. The adapter
    /// never parses or rewrites the simulation's floating-point values.
    pub fn checkpoint(&mut self) -> Result<String, String> {
        let mut sites = Vec::with_capacity(self.sites.len());
        for s in self.sites.values_mut() {
            if s.tick() != self.tick || s.observations().tick != self.tick {
                return Err("incomplete network boundary".into());
            }
            let station = s.engine.checkpoint()?;
            let obs = s.observations();
            sites.push(Property {
                config: s.config.clone(),
                station,
                arrivals: obs.arrivals,
                exits: obs.exits,
                peak_queue: obs.peak_queue,
                active: obs.active.clone(),
                events: obs
                    .trace
                    .iter()
                    .map(|e| (e.tick, e.visit.clone(), e.state.clone()))
                    .collect(),
                outlets: obs
                    .outlets
                    .iter()
                    .map(|o| (o.clone(), o.register.clone(), o.metered_attempt))
                    .collect(),
                pending: s.engine.world().resource::<Contracts>().clone(),
            });
        }
        let data = Company {
            version: VERSION,
            tick: self.tick,
            reporting_start: self.reporting_start,
            draining: self.draining,
            accounts: self.accounts.clone(),
            calendar: self.calendar.clone(),
            fleet: self.fleet.clone(),
            agreements: self.agreements.clone(),
            sites,
        };
        data.encode()
    }

    pub fn restore(encoded: &str) -> Result<Self, String> {
        let data = Company::decode(encoded)?;
        if data.version != VERSION || data.sites.is_empty() || data.reporting_start >= DAY {
            return Err("incompatible network checkpoint".into());
        }
        let mut sites = BTreeMap::new();
        for property in data.sites {
            let Property {
                config,
                station,
                arrivals,
                exits,
                peak_queue,
                active,
                events,
                outlets,
                pending,
            } = property;
            let id = config.site;
            if id == 0
                || sites.contains_key(&id)
                || station.id() != SiteId(id)
                || station.layout() != config.layout
                || station.start() != config.start
                || u64::from(config.utc_start) * HZ != data.reporting_start
                || station.tick() != data.tick
            {
                return Err("inconsistent site checkpoint".into());
            }
            let mut engine = EngineStation::restore(maps(), station)?;
            if !outlets
                .iter()
                .map(|(o, _, _)| o.pad)
                .eq(engine.site().pads.iter().copied())
            {
                return Err("inconsistent outlet order".into());
            }
            let observations = Observations {
                tick: data.tick,
                arrivals,
                exits,
                peak_queue,
                active,
                trace: events
                    .into_iter()
                    .map(|(tick, visit, state)| crate::observe::Event { tick, visit, state })
                    .collect(),
                outlets: outlets
                    .into_iter()
                    .map(|(mut o, register, attempt)| {
                        o.register = register;
                        o.metered_attempt = attempt;
                        o
                    })
                    .collect(),
            };
            engine.world_mut().insert_resource(pending);
            let mut s = Station::attach(engine, config);
            s.engine.world_mut().insert_resource(observations);
            sites.insert(id, s);
        }
        Ok(Self {
            sites,
            tick: data.tick,
            reporting_start: data.reporting_start,
            draining: data.draining,
            accounts: data.accounts,
            calendar: data.calendar,
            fleet: data.fleet,
            agreements: data.agreements,
        })
    }
}

impl Company {
    fn encode(&self) -> Result<String, String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_BYTES {
            return Err("network checkpoint too large".into());
        }
        Ok(STANDARD.encode(miniz_oxide::deflate::compress_to_vec_zlib(&bytes, 1)))
    }

    fn decode(encoded: &str) -> Result<Self, String> {
        let compressed = STANDARD
            .decode(encoded)
            .map_err(|_| "invalid checkpoint encoding")?;
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&compressed, MAX_BYTES)
            .map_err(|_| "damaged or oversized checkpoint")?;
        serde_json::from_slice(&raw).map_err(|e| format!("invalid checkpoint: {e}"))
    }
}

#[test]
fn damaged_or_incompatible_checkpoint_leaves_running_world_intact() {
    let mut live = Network::new(vec![Config::new(1, Layout::Express)]).unwrap();
    assert!(live.checkpoint().is_err());
    live.step();
    let state = live.snapshot();
    let blob = live.checkpoint().unwrap();
    assert!(Network::restore(&blob[..blob.len() - 4]).is_err());
    let mut company = Company::decode(&blob).unwrap();
    company.version += 1;
    assert!(Network::restore(&company.encode().unwrap()).is_err());
    company.version = VERSION;
    company.tick += 1;
    assert!(Network::restore(&company.encode().unwrap()).is_err());
    assert_eq!(live.snapshot(), state);
    assert_eq!(Network::restore(&blob).unwrap().snapshot(), state);
}
