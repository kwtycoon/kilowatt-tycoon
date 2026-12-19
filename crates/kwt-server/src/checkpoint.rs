//! Checkpoint the company and every site at the same committed tick.
//! Hosts coordinate their own protocol state using the saved event cursor.
use super::*;
use crate::{
    contracts::Agreements,
    operations::{Accounts, Booking, Calendar},
    service::Contracts,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{DateTime, Timelike, Utc};
use kwt_engine::{control::Register, headless::StationCheckpoint};
use std::collections::BTreeMap;

// Version 1 lacked physical installation identities and the event cursor.
// Guessing them for an old, possibly refitted lot could target a successor.
// Version 2 used fixed test waves and saved a time of day without a date.
// Version 3 added a UTC epoch. Version 4 keeps a per-session pause
// separate from the permanent operator and protocol power ceilings.
const VERSION: u32 = 4;
const MAX_BYTES: usize = 128 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Company {
    version: u32,
    network_id: NetworkId,
    journal: events::Journal,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scenario: Option<Scenario>,
    tick: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    epoch: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reporting_start: Option<u64>,
    draining: bool,
    accounts: Accounts,
    calendar: Calendar,
    fleet: BTreeMap<String, Booking>,
    agreements: Agreements,
    sites: Vec<Property>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    extension: Option<serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
struct Property {
    config: Config,
    next_charger: u64,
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
    pub const CHECKPOINT_VERSION: u32 = VERSION;
    /// A single opaque zlib frame with an integrity check. The adapter
    /// never parses or rewrites the simulation's floating-point values.
    pub fn checkpoint(&mut self) -> Result<String, String> {
        self.checkpoint_with(None)
    }

    /// Save optional game state at exactly the same commit boundary. A
    /// caller unaware of the extension cannot silently discard it on load.
    pub fn checkpoint_with(
        &mut self,
        extension: Option<serde_json::Value>,
    ) -> Result<String, String> {
        let mut sites = Vec::with_capacity(self.sites.len());
        for s in self.sites.values_mut() {
            if s.tick() != self.tick || s.observations().tick != self.tick {
                return Err("incomplete network boundary".into());
            }
            let station = s.engine.checkpoint()?;
            let obs = s.observations();
            sites.push(Property {
                config: s.config.clone(),
                next_charger: s.next_charger,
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
            network_id: self.id.clone(),
            journal: self.journal.clone(),
            scenario: self.scenario.clone(),
            tick: self.tick,
            epoch: Some(self.epoch),
            reporting_start: None,
            draining: self.draining,
            accounts: self.accounts.clone(),
            calendar: self.calendar.clone(),
            fleet: self.fleet.clone(),
            agreements: self.agreements.clone(),
            extension,
            sites,
        };
        data.encode()
    }

    pub fn restore(encoded: &str) -> Result<Self, String> {
        let (network, extra) = Self::restore_with(encoded)?;
        if extra.is_some() {
            return Err("checkpoint requires its game host".into());
        }
        Ok(network)
    }

    pub fn restore_with(encoded: &str) -> Result<(Self, Option<serde_json::Value>), String> {
        let mut data = Company::decode(encoded)?;
        let epoch = match (data.version, data.epoch, data.reporting_start) {
            (VERSION | 3, Some(epoch), None) if epoch.nanosecond() == 0 => epoch,
            (2, None, Some(start)) if start < DAY && start.is_multiple_of(HZ) => {
                for site in &mut data.sites {
                    site.config.traffic_profile = TrafficProfile::Accelerated;
                }
                clock::default_epoch((start / HZ) as u32)
            }
            (version, ..) if !matches!(version, VERSION | 2 | 3) => {
                return Err(format!(
                    "incompatible network checkpoint version {version} (expected {VERSION} or legacy 2/3)"
                ));
            }
            _ => return Err("incompatible network checkpoint".into()),
        };
        if data.sites.is_empty() || data.tick > u64::MAX - DAY {
            return Err("invalid network checkpoint".into());
        }
        let mut sites = BTreeMap::new();
        for property in data.sites {
            let Property {
                config,
                next_charger,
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
            config.validate_clock()?;
            config.traffic_profile.validate(config.layout)?;
            if id == 0
                || sites.contains_key(&id)
                || station.id() != SiteId(id)
                || station.layout() != config.layout
                || station.start() != config.start
                || config.utc_start != epoch.num_seconds_from_midnight()
                || config.start >= 86_400
                || station.tick() != data.tick
            {
                return Err("inconsistent site checkpoint".into());
            }
            if data.version < VERSION && outlets.iter().any(|(o, _, _)| o.paused_session.is_some())
            {
                return Err("session pause in a legacy checkpoint".into());
            }
            let mut engine =
                EngineStation::restore(maps(), station).map_err(|e| format!("site {id}: {e}"))?;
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
                        if data.version < VERSION
                            && o.constraints.is_empty()
                            && let Some(kw) = o.limit
                        {
                            o.constraints.insert(
                                "operator".into(),
                                PowerConstraint {
                                    kw,
                                    until: o.limit_until,
                                },
                            );
                        }
                        o.register = register;
                        o.metered_attempt = attempt;
                        o
                    })
                    .collect(),
            };
            engine.world_mut().insert_resource(pending);
            let mut s = Station::attach(engine, config);
            s.next_charger = next_charger;
            s.engine.world_mut().insert_resource(observations);
            validate_identities(&mut s)?;
            sites.insert(id, s);
        }
        data.journal.validate(data.tick, &sites)?;
        data.journal.totals.validate(data.tick, &sites)?;
        // An older calendar only has the outlet index. Recover an installation
        // for live work from its request, never guess for a historical invoice.
        for order in data.calendar.orders.values_mut() {
            use crate::operations::Status;
            if matches!(order.status, Status::Resolved | Status::Cancelled) {
                continue;
            }
            let station = sites.get(&order.site).ok_or("unknown work site")?;
            let assigned = data.calendar.active.as_ref() == Some(&order.id);
            if assigned || station.incident(order.outlet) == Some(order.incident) {
                let outlet = station
                    .observations()
                    .outlets
                    .get(order.outlet)
                    .ok_or("missing work order outlet")?;
                if order.charger_id.is_none() && data.version < VERSION {
                    order.charger_id = Some(outlet.charger_id);
                }
                if order.charger_id != Some(outlet.charger_id) {
                    return Err("work order equipment changed".into());
                }
            }
        }
        if let Some(plan) = &data.scenario {
            plan.validate(&sites, data.tick)?;
        }
        let work = data
            .scenario
            .as_ref()
            .and_then(|s| s.technician.as_ref())
            .map(|p| p.repair_ticks);
        let travel = data
            .scenario
            .as_ref()
            .and_then(|s| s.technician.as_ref())
            .map_or(0, |t| t.travel_ticks);
        if sites.values().any(|s| {
            s.site().fixed_repair_ticks != work
                || ![0, travel].contains(&s.site().repair_travel_ticks)
        }) {
            return Err("inconsistent technician plan".into());
        }
        Ok((
            Self {
                id: data.network_id,
                journal: data.journal,
                scenario: data.scenario,
                sites,
                tick: data.tick,
                epoch,
                draining: data.draining,
                accounts: data.accounts,
                calendar: data.calendar,
                fleet: data.fleet,
                agreements: data.agreements,
            },
            data.extension,
        ))
    }
}

fn validate_identities(s: &mut Station) -> Result<(), String> {
    use std::collections::BTreeSet;
    let occupants = {
        let world = s.world_mut();
        world
            .query::<(&Driver, &ConnectorOperation)>()
            .iter(world)
            .map(|(driver, op)| (op.charger, driver.id.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    let obs = s.observations();
    let mut ids = BTreeSet::new();
    let mut reservations = BTreeSet::new();
    let mut visits = BTreeSet::new();
    let mut active = BTreeSet::new();
    if s.next_charger == 0 || s.next_charger >= u64::MAX - u64::from(u32::MAX) {
        return Err("invalid charger identity counter".into());
    }
    for (i, o) in obs.outlets.iter().enumerate() {
        let charger = o.charger_id;
        let id = s.entity(i)?;
        let c = s.world().get::<Charger>(id).ok_or("missing charger")?;
        let binding = s.world().get::<Binding>(id).ok_or("missing binding")?;
        let control = s
            .world()
            .get::<kwt_engine::control::OutletControl>(id)
            .ok_or("missing charger control")?;
        let lead = c.connectors.engaged;
        if o.active_fault != c.current_fault
            || o.fault != c.current_fault.map(|f| format!("{f:?}"))
            || o.fault_reported != (c.current_fault.is_some() && c.fault_is_detected)
            || o.status != o.hardware_status(c)
            || o.charging != c.is_charging
            || o.remote_stop && (!o.charging || !c.connectors.interrupted)
            || o.jammed != c.connectors.jammed
            || o.paused_session.is_some_and(|session| {
                !o.charging || o.contact.as_ref().and_then(|c| c.session) != Some(session)
            })
            || o.effective_limit() != (o.limit, o.limit_until)
            || o.constraints.len() > 32
            || o.constraints.iter().any(|(name, c)| {
                name.is_empty() || name.len() > 64 || c.kw < 0. || !c.kw.is_finite()
            })
            || o.limit != control.ceiling_kw
            || o.limit_until != binding.expires
            || o.withdrawing != control.withdraw
            || o.disabled != c.is_disabled
            || o.wh != o.register.wh
            || o.opening_wh > o.wh
            || o.awaiting_admission
                && (!control.supervised || control.permit.is_some() || o.charging || lead.is_none())
        {
            return Err("inconsistent charger state".into());
        }
        if charger.location != s.site().id
            || charger.serial == 0
            || charger.serial >= s.next_charger
            || !ids.insert(charger)
            || o.attempt != binding.attempt
            || o.session_serial > o.attempt
            || o.engaged != lead
            || o.leads.len() != c.lead_set().count()
            || o.leads
                .iter()
                .enumerate()
                .any(|(i, &standard)| c.lead_set().standard(i) != standard)
            || o.contact.is_some() != lead.is_some()
            || (o.charging && o.contact.is_none())
        {
            return Err("inconsistent charger identity".into());
        }
        if let Some(contact) = &o.contact
            && (contact.attempt.number != o.attempt
                || o.attempt == 0
                || lead.and_then(|h| o.connector_id(h)) != Some(contact.attempt.connector)
                || !active.insert(&contact.visit)
                || !obs.active.contains_key(&contact.visit)
                || occupants.get(&id) != Some(&contact.visit)
                || (o.charging && contact.session.is_none())
                || contact.session.is_some_and(|session| {
                    session.charger != charger
                        || session.serial == 0
                        || session.serial != o.session_serial
                }))
        {
            return Err("inconsistent charging identity".into());
        }
        if let Some(r) = &o.reservation
            && (r.until < s.tick()
                || r.id.is_empty()
                || r.visit.is_empty()
                || !reservations.insert(&r.id)
                || !visits.insert(&r.visit))
        {
            return Err("invalid reservation".into());
        }
    }
    for visit in obs.active.values() {
        if visit.outlet.is_some_and(|i| i >= obs.outlets.len())
            || visit.outlet.map(|i| obs.outlets[i].charger_id) != visit.charger_id
        {
            return Err("inconsistent vehicle assignment".into());
        }
    }
    Ok(())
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
        serde_json::from_slice(&raw).map_err(|error| {
            // Older versions lack fields required even to decode the payload.
            #[derive(Deserialize)]
            struct Header {
                version: u32,
            }
            if let Ok(header) = serde_json::from_slice::<Header>(&raw)
                && header.version != VERSION
            {
                return format!(
                    "incompatible network checkpoint version {} (expected {VERSION})",
                    header.version
                );
            }
            format!("invalid checkpoint: {error}")
        })
    }
}

#[test]
fn damaged_or_incompatible_checkpoint_leaves_running_world_intact() {
    let mut live = Network::new(vec![Config::accelerated(1, Layout::Express)]).unwrap();
    assert!(live.checkpoint().is_err());
    live.step();
    let state = live.snapshot();
    let blob = live.checkpoint().unwrap();
    assert!(Network::restore(&blob[..blob.len() - 4]).is_err());
    let mut company = Company::decode(&blob).unwrap();
    company.version += 1;
    let error = Network::restore(&company.encode().unwrap())
        .err()
        .expect("future format");
    assert!(error.contains(&format!("expected {VERSION}")));
    company.version = VERSION;
    company.tick += 1;
    assert!(Network::restore(&company.encode().unwrap()).is_err());
    assert_eq!(live.snapshot(), state);
    assert_eq!(Network::restore(&blob).unwrap().snapshot(), state);
}

#[test]
fn identities_cannot_be_reassigned_by_a_damaged_checkpoint() {
    let mut n = Network::new(vec![Config {
        arrivals_until: 1,
        ..Config::accelerated(1, Layout::Express)
    }])
    .unwrap();
    for _ in 0..720 {
        n.step();
    }
    let blob = n.checkpoint().unwrap();
    let reject = |tamper: fn(&mut Property)| {
        let mut data = Company::decode(&blob).unwrap();
        tamper(&mut data.sites[0]);
        assert!(Network::restore(&data.encode().unwrap()).is_err());
    };
    reject(|s| s.next_charger = 1);
    reject(|s| s.outlets[1].0.charger_id = s.outlets[0].0.charger_id);
    reject(|s| s.outlets[0].0.charger_id.location = LocationId(5));
    reject(|s| {
        s.outlets[0]
            .0
            .contact
            .as_mut()
            .unwrap()
            .attempt
            .connector
            .number = 0
    });
    reject(|s| {
        s.outlets[0]
            .0
            .contact
            .as_mut()
            .unwrap()
            .session
            .as_mut()
            .unwrap()
            .serial += 1
    });
    reject(|s| s.outlets[0].0.contact.as_mut().unwrap().visit = "missing".into());
    reject(|s| s.outlets[0].0.limit = Some(5.));
    reject(|s| s.outlets[0].0.wh = 0.);
    let old = STANDARD.encode(miniz_oxide::deflate::compress_to_vec_zlib(
        br#"{"version":1}"#,
        1,
    ));
    assert!(
        Network::restore(&old)
            .err()
            .unwrap()
            .contains("incompatible network checkpoint version 1")
    );
    assert_eq!(Network::restore(&blob).unwrap().snapshot(), n.snapshot());
}

#[test]
fn old_wave_checkpoints_keep_their_profile_and_invalid_clock_data_is_rejected() {
    let mut network = Network::new(vec![Config {
        start: 86398,
        utc_start: 86398,
        ..Config::accelerated(1, Layout::Express)
    }])
    .unwrap();
    network.step();
    let saved = network.checkpoint().unwrap();
    let mut data = Company::decode(&saved).unwrap();
    data.version = 3;
    let mut previous = Network::restore(&data.encode().unwrap()).unwrap();
    assert_eq!(previous.snapshot(), network.snapshot());
    let outlet = &mut data.sites[0].outlets[0].0;
    outlet.paused_session = Some(crate::SessionId {
        charger: outlet.charger_id,
        serial: 1,
    });
    let failure = Network::restore(&data.encode().unwrap()).err().unwrap();
    assert!(failure.contains("session pause in a legacy checkpoint"));
    data.sites[0].outlets[0].0.paused_session = None;
    data.version = 2;
    data.epoch = None;
    data.reporting_start = Some(86398 * HZ);
    data.sites[0].config.traffic_profile = TrafficProfile::default();
    let mut restored = Network::restore(&data.encode().unwrap()).unwrap();
    assert_eq!(
        restored.sites[&1].config.traffic_profile,
        TrafficProfile::Accelerated
    );
    for _ in 0..3 * HZ {
        network.step();
        restored.step();
    }
    assert_eq!(restored.snapshot(), network.snapshot());
    let mut bad = Company::decode(&saved).unwrap();
    bad.epoch = None;
    assert!(Network::restore(&bad.encode().unwrap()).is_err());
    let mut bad = Company::decode(&saved).unwrap();
    bad.sites[0].config.utc_offset_seconds = Some(3600);
    assert!(Network::restore(&bad.encode().unwrap()).is_err());
}
