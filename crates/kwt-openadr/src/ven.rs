//! One site is one OpenADR resource. Only an event that names it, in a unit
//! we understand, can limit its import.
use crate::{path, query};
use chrono::{DateTime, Utc};
use kwt_server::{
    CommandOutcome, HZ, LocationId, Network, NetworkId, Operation, PowerConstraint,
    adapter::{CommandRequest, CommandSource, Commands, Timeline},
};
use openleadr_wire::{
    Unit,
    event::{EventId, EventPayloadDescriptor, EventType, EventValuesMap},
    interval::{Interval, IntervalPeriod},
    program::ProgramId,
    report::{ReportPayloadDescriptor, ReportRequest, ReportResource, ReportType, ResourceName},
    resource::{ResourceRequest, VenResourceRequest},
    values_map::{Value as Number, ValueType, ValuesMap},
    ven::{VenId, VenRequest, VenVenRequest},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const CHECKPOINT_VERSION: u32 = 1;
/// Events to ask for in one poll.
pub const PAGE: usize = 50;
const MAX_REPORTS: usize = 64;
const DAY: f64 = 86_400.;

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OpenAdrConfig"))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub program_id: ProgramId,
    pub ven_name: String,
    /// The resource name of each site that takes part.
    pub resources: BTreeMap<u32, String>,
    #[serde(default = "report_seconds")]
    pub report_seconds: u64,
}

fn report_seconds() -> u64 {
    30
}

impl Config {
    fn validate(&self, network: &Network) -> Result<(), String> {
        let name = |s: &str| (1..=128).contains(&s.len());
        let names: BTreeSet<_> = self.resources.values().collect();
        if !name(&self.ven_name)
            || self.resources.is_empty()
            || names.len() != self.resources.len()
            || !names.iter().all(|s| name(s))
            || !(1..=3600).contains(&self.report_seconds)
        {
            return Err("invalid OpenADR VEN, resources or report interval".into());
        }
        if !self
            .resources
            .keys()
            .all(|site| network.sites.contains_key(site))
        {
            return Err("unknown OpenADR site".into());
        }
        Ok(())
    }
}

/// A request body for the VTN. `path` is relative to its base URL.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OpenAdrOutbound"))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outbound {
    pub id: u64,
    pub path: String,
    pub body: Value,
}

#[derive(Debug, Serialize, Deserialize)]
struct Delivery {
    message: Outbound,
    /// Not saved. No request survives a restart, so it goes out again.
    #[serde(skip)]
    issued: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Window {
    event: EventId,
    start: i64,
    end: i64,
    kw: f32,
}

/// The limit in force and the meter reading at which its report starts.
#[derive(Debug, Serialize, Deserialize)]
struct Active {
    window: Window,
    since: u64,
    kwh: f64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Site {
    windows: Vec<Window>,
    active: Option<Active>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Ven {
    format: u32,
    config: Config,
    clock: Timeline,
    ven_id: Option<VenId>,
    sites: BTreeMap<u32, Site>,
    commands: Commands<u32>,
    outbox: BTreeMap<u64, Delivery>,
    next: u64,
    missed_reports: u64,
}

impl Ven {
    pub fn new(network: &Network, config: Config, epoch: DateTime<Utc>) -> Result<Self, String> {
        config.validate(network)?;
        let mut ven = Self {
            format: CHECKPOINT_VERSION,
            clock: Timeline::new(network, epoch)?,
            ven_id: None,
            sites: config
                .resources
                .keys()
                .map(|&id| (id, Site::default()))
                .collect(),
            commands: Commands::default(),
            outbox: BTreeMap::new(),
            next: 0,
            missed_reports: 0,
            config,
        };
        let request = VenRequest::VenVenRequest(VenVenRequest {
            ven_name: ven.config.ven_name.clone(),
            attributes: None,
        });
        ven.queue(path::VENS, json!(request));
        Ok(ven)
    }

    pub fn network_id(&self) -> &NetworkId {
        &self.clock.network_id
    }
    pub fn config(&self) -> &Config {
        &self.config
    }
    /// The ID the VTN gave us. Nothing but the registration goes out before it.
    pub fn ven_id(&self) -> Option<&VenId> {
        self.ven_id.as_ref()
    }
    /// Requests without a result yet.
    pub fn pending_commands(&self) -> impl Iterator<Item = u64> + '_ {
        self.commands.in_flight()
    }
    /// Reports dropped because the VTN left too many unanswered.
    pub fn missed_reports(&self) -> u64 {
        self.missed_reports
    }

    /// Query of `GET /events`. Fetch pages of [`PAGE`] until one is short, and
    /// pass them all to [`Self::receive_events`] at once.
    pub fn events_query(&self, skip: usize) -> Vec<(&'static str, String)> {
        let targets = self.config.resources.values();
        targets
            .map(|name| (query::TARGETS, name.clone()))
            .chain([
                (query::PROGRAM_ID, self.config.program_id.to_string()),
                (query::SKIP, skip.to_string()),
                (query::LIMIT, PAGE.to_string()),
            ])
            .collect()
    }

    /// Replace the known events. An event missing from the list is cancelled.
    /// If one of ours is invalid, the previous events stay in force.
    pub fn receive_events(&mut self, events: &[Value]) -> Result<(), String> {
        let mut windows: BTreeMap<u32, Vec<Window>> = BTreeMap::new();
        for event in events {
            let head: Head = parse(event)?;
            if head.program_id != self.config.program_id.as_str() {
                continue;
            }
            let targets: BTreeSet<_> = head.targets.iter().flat_map(Targets::names).collect();
            let sites: Vec<_> = self
                .config
                .resources
                .iter()
                .filter(|(_, name)| targets.contains(name.as_str()))
                .map(|(&site, _)| site)
                .collect();
            if sites.is_empty() {
                continue;
            }
            let limits = parse::<Event>(event)?.limits(&self.clock)?;
            for site in sites {
                windows
                    .entry(site)
                    .or_default()
                    .extend(limits.iter().cloned());
            }
        }
        for (id, site) in &mut self.sites {
            site.windows = windows.remove(id).unwrap_or_default();
        }
        Ok(())
    }

    /// Call on every step, before [`CommandSource::dispatch`]. The lowest
    /// active limit applies from the first step inside its interval.
    pub fn sync(&mut self, network: &Network) -> Result<(), String> {
        let batch = self.clock.read(network)?;
        self.clock.accept(&batch, network.tick)?;
        let now = self.clock.tick;
        let mut reports = Vec::new();
        for (&id, site) in &mut self.sites {
            let current = site
                .windows
                .iter()
                .filter(|w| (w.start..w.end).contains(&(now as i64)))
                .min_by(|a, b| a.kw.total_cmp(&b.kw));
            let kwh = imported(network, id);
            let same = site.active.as_ref().map(|a| &a.window) == current;
            if let Some(active) = &mut site.active
                && now > active.since
                && (!same || now - active.since >= self.config.report_seconds * HZ)
            {
                reports.push(report(
                    &self.config,
                    &self.clock,
                    &self.config.resources[&id],
                    active,
                    kwh,
                )?);
                (active.since, active.kwh) = (now, kwh);
            }
            if !same {
                // A withdrawn or replaced event invalidates a proposal still
                // under host review. Already issued requests keep their IDs.
                self.commands.cancel_queued(|&site| site == id);
                site.active = current.map(|window| Active {
                    window: window.clone(),
                    since: now,
                    kwh,
                });
            }
            let wanted = site.active.as_ref().map(|a| PowerConstraint {
                kw: a.window.kw,
                until: Some(a.window.end as u64),
            });
            let applied = network.sites[&id].import_limits().utility;
            if applied != wanted && !self.commands.contexts().any(|&busy| busy == id) {
                let operation = Operation::Import {
                    location: LocationId(id),
                    kw: wanted.map(|c| c.kw),
                    until: wanted.and_then(|c| c.until),
                };
                self.commands.submit(operation, id);
            }
        }
        for body in reports {
            if self.reports().count() < MAX_REPORTS {
                self.queue(path::REPORTS, json!(body));
            } else {
                self.missed_reports += 1;
            }
        }
        Ok(())
    }

    fn reports(&self) -> impl Iterator<Item = &Delivery> {
        self.outbox
            .values()
            .filter(|d| d.message.path == path::REPORTS)
    }
    fn queue(&mut self, path: &str, body: Value) {
        self.next += 1;
        let message = Outbound {
            id: self.next,
            path: path.into(),
            body,
        };
        self.outbox.insert(
            self.next,
            Delivery {
                message,
                issued: false,
            },
        );
    }

    /// Bodies to `POST`. Reports wait until the VEN and its resources exist.
    pub fn take_outbound(&mut self) -> Vec<Outbound> {
        let registered = self.reports().count() == self.outbox.len();
        self.outbox
            .values_mut()
            .filter(|d| !d.issued && (registered || d.message.path != path::REPORTS))
            .map(|d| {
                d.issued = true;
                d.message.clone()
            })
            .collect()
    }
    /// The object the VTN created. If it already had this VEN or resource,
    /// pass the existing object instead.
    pub fn receive_response(&mut self, id: u64, object: &Value) -> Result<(), String> {
        let delivery = self.issued(id)?;
        if delivery.message.path == path::VENS {
            let ven_id = parse::<Created>(object)?.id;
            for name in self.config.resources.clone().into_values() {
                let body = VenResource {
                    request: ResourceRequest::VenResourceRequest(VenResourceRequest {
                        resource_name: name,
                        attributes: None,
                    }),
                    ven_id: &ven_id,
                };
                self.queue(path::RESOURCES, json!(body));
            }
            self.ven_id = Some(ven_id);
        }
        self.outbox.remove(&id);
        Ok(())
    }
    /// Offer an unanswered body again, under the same ID.
    pub fn retry(&mut self, id: u64) -> Result<(), String> {
        self.issued(id)?.issued = false;
        Ok(())
    }
    fn issued(&mut self, id: u64) -> Result<&mut Delivery, String> {
        self.outbox
            .get_mut(&id)
            .filter(|d| d.issued)
            .ok_or_else(|| "unknown delivery".into())
    }

    fn check(&self, network: &Network) -> Result<(), String> {
        if self.format != CHECKPOINT_VERSION {
            return Err(format!(
                "incompatible OpenADR checkpoint version {} (expected {CHECKPOINT_VERSION})",
                self.format
            ));
        }
        self.clock.check(network)?;
        self.config.validate(network)?;
        let valid = |w: &Window| w.start < w.end && w.kw.is_finite() && w.kw >= 0.;
        if !self.sites.keys().eq(self.config.resources.keys())
            || self.outbox.keys().any(|&id| id > self.next)
            || self.reports().count() > MAX_REPORTS
            || self.sites.iter().any(|(&id, site)| {
                !site.windows.iter().all(valid)
                    || site.active.as_ref().is_some_and(|a| {
                        !valid(&a.window)
                            || a.since > self.clock.tick
                            || !(0. ..=imported(network, id)).contains(&a.kwh)
                    })
            })
        {
            return Err("invalid OpenADR checkpoint".into());
        }
        Ok(())
    }
    pub fn checkpoint(&self, network: &Network) -> Result<String, String> {
        self.check(network)?;
        serde_json::to_string(self).map_err(|e| e.to_string())
    }
    pub fn restore(network: &Network, saved: &str) -> Result<Self, String> {
        // Decimals in OpenADR's untyped values only survive via Value.
        let saved: Value = serde_json::from_str(saved).map_err(|e| e.to_string())?;
        let ven: Self = parse(&saved)?;
        ven.check(network)?;
        Ok(ven)
    }
}

impl kwt_server::adapter::CommandReview for Ven {
    fn queued_commands(&self) -> impl Iterator<Item = (u64, &Operation)> {
        self.commands.queued()
    }
    fn take_command(&mut self, id: u64) -> Option<CommandRequest> {
        self.commands.take_one(&self.clock.network_id, id)
    }
}

impl CommandSource for Ven {
    fn take_commands(&mut self) -> Vec<CommandRequest> {
        self.commands.take(&self.clock.network_id)
    }
    /// After a refusal, the next sync compares the site again and retries.
    fn command_result(&mut self, id: u64, _: CommandOutcome) -> Result<(), String> {
        self.commands.complete(id).map(|_| ())
    }
}

fn parse<'a, T: Deserialize<'a>>(value: &'a Value) -> Result<T, String> {
    T::deserialize(value).map_err(|e| format!("OpenADR: {e}"))
}

/// The meter starts again each day. The closed days are kept.
fn imported(network: &Network, site: u32) -> f64 {
    let site = &network.sites[&site];
    let meters = site.closed_periods().iter().chain([&site.site().meter]);
    meters.map(|m| m.energy.imported).sum()
}

/// Demand is the average of the measured import, never the limit.
fn report(
    config: &Config,
    clock: &Timeline,
    resource: &str,
    active: &Active,
    kwh: f64,
) -> Result<ReportRequest, String> {
    let seconds = (clock.tick - active.since) as f64 / HZ as f64;
    let usage = kwh - active.kwh;
    let mut period = IntervalPeriod::new(clock.at(active.since));
    period.duration = Some(
        format!("PT{seconds:.6}S")
            .parse()
            .map_err(|_| "invalid report interval")?,
    );
    let readings = [
        (ReportType::Demand, Unit::KW, usage * 3600. / seconds),
        (ReportType::Usage, Unit::KWH, usage),
    ];
    let payloads = readings.iter().map(|(kind, _, value)| ValuesMap {
        value_type: ValueType(json!(kind).as_str().unwrap_or_default().into()),
        values: vec![Number::Number(*value)],
    });
    Ok(ReportRequest {
        event_id: active.window.event.clone(),
        client_name: config.ven_name.clone(),
        report_name: Some("Site import".into()),
        resources: vec![ReportResource {
            resource_name: ResourceName::Private(resource.into()),
            interval_period: None,
            intervals: vec![Interval {
                id: 0,
                interval_period: Some(period),
                payloads: payloads.collect(),
            }],
        }],
        payload_descriptors: Some(
            readings
                .into_iter()
                .map(|(kind, unit, _)| ReportPayloadDescriptor {
                    units: Some(unit),
                    ..ReportPayloadDescriptor::new(kind)
                })
                .collect(),
        ),
    })
}

#[derive(Deserialize)]
struct Created {
    id: VenId,
}

/// The wire type leaves out the VEN, which the 3.1 request carries.
#[derive(Serialize)]
struct VenResource<'a> {
    #[serde(flatten)]
    request: ResourceRequest,
    #[serde(rename = "venID")]
    ven_id: &'a VenId,
}

/// Enough of an event to tell whether it is ours. Other events can contain
/// anything.
#[derive(Deserialize)]
struct Head {
    #[serde(rename = "programID")]
    program_id: String,
    targets: Option<Targets>,
}

/// OpenADR 3.1 has plain names. OpenADR 3.0 has typed lists.
#[derive(Deserialize)]
#[serde(untagged)]
enum Targets {
    Names(Vec<String>),
    Typed(Vec<TypedTarget>),
}
#[derive(Deserialize)]
struct TypedTarget {
    #[serde(rename = "type")]
    kind: String,
    values: Vec<String>,
}

impl Targets {
    fn names(&self) -> Vec<&str> {
        match self {
            Self::Names(names) => names.iter().map(String::as_str).collect(),
            Self::Typed(list) => list
                .iter()
                .filter(|t| t.kind == "RESOURCE_NAME")
                .flat_map(|t| t.values.iter().map(String::as_str))
                .collect(),
        }
    }
}

/// The wire type of an event insists on a start in every interval, but an
/// interval without one follows the previous interval.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    id: EventId,
    payload_descriptors: Option<Vec<EventPayloadDescriptor>>,
    interval_period: Option<Period>,
    intervals: Option<Vec<EventInterval>>,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Period {
    start: Option<DateTime<Utc>>,
    duration: Option<String>,
    randomize_start: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventInterval {
    interval_period: Option<Period>,
    payloads: Vec<EventValuesMap>,
}

impl Period {
    fn fixed(&self) -> bool {
        self.randomize_start
            .as_deref()
            .is_none_or(|s| seconds(s) == Some(0.))
    }
}

/// Months and years have no fixed length.
fn seconds(duration: &str) -> Option<f64> {
    let d: iso8601_duration::Duration = duration.parse().ok()?;
    let [day, hour, minute, second] = [d.day, d.hour, d.minute, d.second].map(f64::from);
    (d.year == 0. && d.month == 0.).then_some(((day * 24. + hour) * 60. + minute) * 60. + second)
}

impl Event {
    fn limits(self, clock: &Timeline) -> Result<Vec<Window>, String> {
        const LIMIT: EventType = EventType::ImportCapacityLimit;
        let units: Vec<_> = self
            .payload_descriptors
            .iter()
            .flatten()
            .filter(|d| d.payload_type == LIMIT)
            .map(|d| &d.units)
            .collect();
        let per_kw = match units[..] {
            [Some(Unit::KW)] => 1.,
            [Some(Unit::Private(unit))] if unit == "W" => 1000.,
            _ => return Ok(Vec::new()),
        };
        let base = self.interval_period.unwrap_or_default();
        let mut follows = base.start;
        let mut windows = Vec::new();
        for interval in self.intervals.into_iter().flatten() {
            let period = interval.interval_period.unwrap_or_default();
            if !base.fixed() || !period.fixed() {
                return Err("randomized OpenADR intervals are unsupported".into());
            }
            let start = period
                .start
                .or(follows)
                .ok_or("OpenADR interval without a start")?;
            let length = period
                .duration
                .as_deref()
                .or(base.duration.as_deref())
                .and_then(seconds)
                .filter(|s| *s > 0. && *s <= DAY)
                .ok_or("an OpenADR interval must last at most one day")?;
            let end = start
                .checked_add_signed(chrono::Duration::milliseconds((length * 1000.) as i64))
                .ok_or("invalid OpenADR interval")?;
            follows = Some(end);
            for payload in interval
                .payloads
                .into_iter()
                .filter(|p| p.value_type == LIMIT)
            {
                let kw = match payload.values[..] {
                    [Number::Number(value)] if value >= 0. => (value / per_kw) as f32,
                    _ => f32::NAN,
                };
                if !kw.is_finite() {
                    return Err("invalid OpenADR import limit".into());
                }
                let window = Window {
                    event: self.id.clone(),
                    start: clock.signed_tick_at(start),
                    end: clock.signed_tick_at(end),
                    kw,
                };
                if window.start < window.end {
                    windows.push(window);
                }
            }
        }
        Ok(windows)
    }
}
