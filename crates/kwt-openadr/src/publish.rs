//! What a utility and a site's energy assets would tell each other. The
//! caller supplies readings, so any clock or simulation can publish them.
use chrono::{DateTime, Utc};
use openleadr_wire::{
    OperatingState, Unit,
    event::{
        EventInterval, EventPayloadDescriptor, EventRequest, EventType, EventValuesMap, Priority,
    },
    interval::{Interval, IntervalPeriod},
    program::{PayloadDescriptor, ProgramDescription, ProgramId, ProgramRequest},
    report::{ReportPayloadDescriptor, ReportRequest, ReportResource, ReportType, ResourceName},
    resource::{ResourceRequest, VenResourceRequest},
    target::Target,
    values_map::{Value, ValueType, ValuesMap},
    ven::{VenRequest, VenVenRequest},
};
use serde::Serialize;

pub const PROGRAM: &str = "kw-tycoon-dr";
/// Time between two reports of the same site.
pub const TELEMETRY_SECONDS: f32 = 60.;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Message {
    Program(ProgramRequest),
    Ven(VenRequest),
    Resource(ResourceRequest),
    Event(EventRequest),
    Report(ReportRequest),
}

impl Message {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Program(_) => "Program",
            Self::Ven(_) => "Ven",
            Self::Resource(_) => "Resource",
            Self::Event(_) => "Event",
            Self::Report(_) => "Report",
        }
    }
}

/// A message, the party it concerns and a short label for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub party: String,
    pub action: &'static str,
    pub message: Message,
}

/// One site at one instant. `seconds` is the simulation's running time.
#[derive(Clone, Debug)]
pub struct Sample<'a> {
    pub time: DateTime<Utc>,
    pub seconds: f32,
    /// Zero without an array.
    pub solar_peak_kw: f32,
    pub solar_generated_kwh: f32,
    pub battery: Option<Battery<'a>>,
    /// Of the grid, in g/kWh.
    pub carbon_intensity: f32,
    /// Only for a site that is being simulated.
    pub live: Option<Live<'a>>,
}

#[derive(Clone, Debug)]
pub struct Battery<'a> {
    pub capacity_kwh: f32,
    pub max_charge_kw: f32,
    pub max_discharge_kw: f32,
    pub soc_percent: f32,
    pub mode: &'a str,
}

#[derive(Clone, Debug)]
pub struct Live<'a> {
    pub retail_price: f32,
    pub pricing: &'a str,
    pub grid_event: Option<GridEvent<'a>>,
    pub transformer_fire: bool,
    /// On fire, destroyed or waiting for a replacement.
    pub transformer_outage: bool,
    /// What the service allows once the transformers work again.
    pub service_kva: f32,
    /// Absent when the meter has no new interval.
    pub meter: Option<Meter<'a>>,
}

#[derive(Clone, Debug)]
pub struct GridEvent<'a> {
    pub name: &'a str,
    pub alert: EventType,
    pub export_price: f32,
    /// Whether the utility warns this site about it.
    pub announced: bool,
}

/// The last completed interval of the utility meter.
#[derive(Clone, Debug, Default)]
pub struct Meter<'a> {
    pub seconds: f32,
    pub import_kw: f32,
    pub import_kva: f32,
    pub limit_kva: f32,
    pub export_kw: f32,
    pub gross_load_kw: f32,
    pub vehicle_kw: f32,
    pub service_kw: f32,
    pub cabinet_loss_kw: f32,
    pub solar_kw: f32,
    pub solar_export_kw: f32,
    pub curtailed_kw: f32,
    /// Positive while the battery discharges.
    pub battery_kw: f32,
    pub battery_export_kw: f32,
    pub storage_loss_kw: f32,
    pub imported_kwh: f32,
    pub exported_kwh: f32,
    pub peak_demand_kw: f32,
    /// Billed for this interval.
    pub import_rate: f32,
    pub export_rate: f32,
    /// In force from the end of this interval.
    pub tariff_period: &'a str,
    pub buy_price: f32,
    pub sell_price: f32,
}

type Payload = (EventType, Option<Unit>, Value);

fn kw(kind: EventType, value: f32) -> Payload {
    (kind, Some(Unit::KW), number(value))
}
fn kva(kind: EventType, value: f32) -> Payload {
    (kind, Some(Unit::KVA), number(value))
}
fn price(kind: EventType, value: f32) -> Payload {
    (kind, Some(Unit::Private("$/kWh".into())), number(value))
}
fn text(value: &str) -> Value {
    Value::String(value.into())
}
fn number(value: f32) -> Value {
    Value::Number(value.into())
}
fn reading(kind: &str, value: Value) -> ValuesMap {
    ValuesMap {
        value_type: ValueType(kind.into()),
        values: vec![value],
    }
}
fn describe(payload_type: EventType, units: Option<Unit>) -> EventPayloadDescriptor {
    EventPayloadDescriptor {
        units,
        ..EventPayloadDescriptor::new(payload_type)
    }
}
fn measure(payload_type: ReportType, units: Unit) -> ReportPayloadDescriptor {
    ReportPayloadDescriptor {
        units: Some(units),
        ..ReportPayloadDescriptor::new(payload_type)
    }
}

/// The one program all sites belong to.
pub fn program(start: DateTime<Utc>) -> Row {
    let unit = |s: &str| Some(Unit::Private(s.into()));
    let message = ProgramRequest {
        interval_period: Some(IntervalPeriod::new(start)),
        program_descriptions: Some(vec![ProgramDescription {
            url: "https://kilowatt-tycoon.com/dr-program".into(),
        }]),
        attributes: Some(vec![
            reading(
                "PROGRAM_LONG_NAME",
                text("Kilowatt Tycoon DER Management Program"),
            ),
            reading("RETAILER_NAME", text("KW Tycoon Grid Operator")),
            reading("PROGRAM_TYPE", text("PRICING_TARIFF")),
        ]),
        payload_descriptors: Some(vec![
            PayloadDescriptor::EventPayloadDescriptor(describe(EventType::Price, unit("$/kWh"))),
            PayloadDescriptor::EventPayloadDescriptor(describe(EventType::GHG, unit("gCO2/kWh"))),
            PayloadDescriptor::ReportPayloadDescriptor(measure(ReportType::Usage, Unit::KW)),
        ]),
        ..ProgramRequest::new(PROGRAM)
    };
    Row {
        party: "vtn".into(),
        action: "Program Register",
        message: Message::Program(message),
    }
}

/// A named alert for a whole site.
pub fn alert(
    time: DateTime<Utc>,
    site: u32,
    name: &str,
    priority: u32,
    kind: EventType,
    value: &str,
) -> Message {
    let group = format!("site-{site}");
    event(
        time,
        name,
        priority,
        &[&group],
        vec![(kind, None, text(value))],
    )
}

fn event(
    time: DateTime<Utc>,
    name: &str,
    priority: u32,
    targets: &[&str],
    payloads: Vec<Payload>,
) -> Message {
    let program: ProgramId = PROGRAM.parse().expect("valid program ID");
    let target = |s: &&str| s.parse::<Target>().expect("valid target");
    let (descriptors, values) = payloads
        .into_iter()
        .map(|(kind, unit, value)| {
            let values = vec![value];
            (
                describe(kind.clone(), unit),
                EventValuesMap {
                    value_type: kind,
                    values,
                },
            )
        })
        .unzip();
    Message::Event(
        EventRequest::new(program)
            .with_event_name(name)
            .with_priority(Priority::new(priority))
            .with_targets(targets.iter().map(target).collect())
            .with_payload_descriptors(descriptors)
            .with_interval_period(IntervalPeriod::new(time))
            .with_intervals(vec![EventInterval::new(0, values)]),
    )
}

/// What has been published about a site so far.
#[derive(Clone, Debug)]
pub struct Site {
    id: u32,
    solar: bool,
    battery: bool,
    tariff: Option<(String, f32, f32)>,
    limit_kva: Option<f32>,
    retail_price: Option<f32>,
    carbon: Option<f32>,
    reported: f32,
    dispatched: f32,
    interval: i32,
    near_limit: bool,
    discharging: bool,
    solar_export: bool,
    battery_export: bool,
    grid_event: bool,
    grid_alert: bool,
    fire: bool,
}

impl Site {
    pub fn new(id: u32) -> Self {
        Self {
            id,
            solar: false,
            battery: false,
            tariff: None,
            limit_kva: None,
            retail_price: None,
            carbon: None,
            reported: 0.,
            dispatched: 0.,
            interval: 0,
            near_limit: false,
            discharging: false,
            solar_export: false,
            battery_export: false,
            grid_event: false,
            grid_alert: false,
            fire: false,
        }
    }

    /// Everything that changed or is due since the previous sample.
    pub fn publish(&mut self, sample: &Sample) -> Vec<Row> {
        let mut rows = Vec::new();
        self.register(sample, &mut rows);
        let live = sample.live.as_ref();
        let meter = live.and_then(|l| Some((l, l.meter.as_ref()?)));
        if let Some((live, meter)) = meter {
            self.telemetry(sample, live, meter, &mut rows);
            self.tariff(sample, live, meter, &mut rows);
            self.demand(sample, meter, &mut rows);
            self.battery(sample, meter, &mut rows);
            self.solar_export(sample, meter, &mut rows);
        }
        if let Some(live) = live {
            self.retail_price(sample, live, &mut rows);
        }
        self.carbon(sample, &mut rows);
        if let Some(live) = live {
            self.grid_alert(sample, live, &mut rows);
        }
        if let Some((_, meter)) = meter {
            self.battery_export(sample, meter, &mut rows);
        }
        if let Some(live) = live {
            self.transformer(sample, live, &mut rows);
        }
        rows
    }

    fn party(&self, asset: &str) -> String {
        format!("{asset}-site-{}", self.id)
    }

    /// An event of the utility for the whole site.
    fn signal(
        &self,
        sample: &Sample,
        action: &'static str,
        name: &str,
        priority: u32,
        payload: Payload,
    ) -> Row {
        let group = format!("site-{}", self.id);
        Row {
            party: self.party("grid"),
            action,
            message: event(sample.time, name, priority, &[&group], vec![payload]),
        }
    }
    /// An event for one asset.
    fn instruct(
        &self,
        sample: &Sample,
        (asset, resource): (&str, &str),
        action: &'static str,
        name: &str,
        priority: u32,
        payloads: Vec<Payload>,
    ) -> Row {
        let party = self.party(asset);
        let message = event(sample.time, name, priority, &[&party, resource], payloads);
        Row {
            party,
            action,
            message,
        }
    }
    fn report(
        &mut self,
        sample: &Sample,
        (asset, resource): (&str, &str),
        (action, name, about): (&'static str, &str, &str),
        descriptors: Vec<ReportPayloadDescriptor>,
        payloads: Vec<ValuesMap>,
    ) -> Row {
        self.interval += 1;
        let party = self.party(asset);
        let message = Message::Report(ReportRequest {
            event_id: about.parse().expect("valid event ID"),
            client_name: party.clone(),
            report_name: Some(name.into()),
            payload_descriptors: Some(descriptors),
            resources: vec![ReportResource {
                resource_name: ResourceName::Private(resource.into()),
                interval_period: Some(IntervalPeriod::new(sample.time)),
                intervals: vec![Interval::new(self.interval, payloads)],
            }],
        });
        Row {
            party,
            action,
            message,
        }
    }

    fn register(&mut self, sample: &Sample, rows: &mut Vec<Row>) {
        let mut add = |party: String, action, resource: &str, attributes: Vec<ValuesMap>| {
            let ven = VenRequest::VenVenRequest(VenVenRequest {
                ven_name: party.clone(),
                attributes: Some(attributes.clone()),
            });
            let resource = ResourceRequest::VenResourceRequest(VenResourceRequest {
                resource_name: resource.into(),
                attributes: Some(attributes),
            });
            rows.push(Row {
                party: party.clone(),
                action,
                message: Message::Ven(ven),
            });
            rows.push(Row {
                party,
                action: "Resource Register",
                message: Message::Resource(resource),
            });
        };
        if !self.solar && sample.solar_peak_kw > 0. {
            self.solar = true;
            let peak = reading("CAPACITY_KW_PEAK", number(sample.solar_peak_kw));
            add(
                self.party("solar"),
                "Solar VEN Register",
                "solar-array",
                vec![peak],
            );
        }
        if let Some(battery) = &sample.battery
            && !self.battery
        {
            self.battery = true;
            let attributes = [
                ("CAPACITY_KWH", battery.capacity_kwh),
                ("MAX_CHARGE_KW", battery.max_charge_kw),
                ("MAX_DISCHARGE_KW", battery.max_discharge_kw),
            ];
            let attributes = attributes.map(|(kind, value)| reading(kind, number(value)));
            add(
                self.party("bess"),
                "BESS VEN Register",
                "bess-unit",
                attributes.into(),
            );
        }
    }

    fn telemetry(&mut self, sample: &Sample, live: &Live, meter: &Meter, rows: &mut Vec<Row>) {
        if sample.seconds - self.reported < TELEMETRY_SECONDS {
            return;
        }
        self.reported = sample.seconds;
        let near_limit =
            meter.import_kva > meter.limit_kva * if self.near_limit { 0.75 } else { 0.85 };
        let readings = |list: &[(&str, f32)]| -> Vec<_> {
            list.iter()
                .map(|&(kind, value)| reading(kind, number(value)))
                .collect()
        };
        if sample.solar_peak_kw > 0. {
            let payloads = readings(&[
                ("GENERATION_KW", meter.solar_kw),
                ("TOTAL_GENERATED_KWH", sample.solar_generated_kwh),
                ("EXPORT_KW", meter.solar_export_kw),
                ("CURTAILED_KW", meter.curtailed_kw),
                ("EXPORT_RATE", meter.export_rate),
            ]);
            rows.push(self.report(
                sample,
                ("solar", "solar-array"),
                ("Solar Telemetry", "Solar Generation", "solar-telemetry"),
                vec![measure(ReportType::Usage, Unit::KW)],
                payloads,
            ));
        }
        if let Some(battery) = &sample.battery {
            let state = if meter.battery_kw > 0. && near_limit {
                OperatingState::RunningCurtailed
            } else if meter.battery_kw.abs() > f32::EPSILON {
                OperatingState::RunningNormal
            } else if battery.soc_percent < 10. {
                OperatingState::IdleCurtailed
            } else {
                OperatingState::IdleNormal
            };
            let mut payloads = readings(&[
                ("SOC_PERCENT", battery.soc_percent),
                ("POWER_KW", meter.battery_kw),
                ("EXPORT_KW", meter.battery_export_kw),
                ("STORAGE_LOSS_KW", meter.storage_loss_kw),
            ]);
            payloads.push(reading("MODE", text(battery.mode)));
            payloads.push(reading("OPERATING_STATE", text(&format!("{state:?}"))));
            rows.push(self.report(
                sample,
                ("bess", "bess-unit"),
                ("BESS Telemetry", "BESS Status", "bess-telemetry"),
                vec![
                    measure(ReportType::StorageChargeLevel, Unit::Percent),
                    measure(ReportType::Demand, Unit::KW),
                ],
                payloads,
            ));
        }
        let state = if live.transformer_outage {
            OperatingState::Private("EMERGENCY_SHUTDOWN".into())
        } else if near_limit {
            OperatingState::RunningHeightened
        } else {
            OperatingState::Normal
        };
        let mut payloads = readings(&[
            ("NET_IMPORT_KW", meter.import_kw),
            ("IMPORT_LIMIT_KVA", meter.limit_kva),
            ("GROSS_LOAD_KW", meter.gross_load_kw),
            ("VEHICLE_KW", meter.vehicle_kw),
            ("SERVICE_KW", meter.service_kw),
            ("CABINET_LOSS_KW", meter.cabinet_loss_kw),
            ("IMPORTED_KWH", meter.imported_kwh),
            ("EXPORTED_KWH", meter.exported_kwh),
            ("IMPORT_RATE", meter.import_rate),
            ("INTERVAL_SECONDS", meter.seconds),
            ("NET_IMPORT_KVA", meter.import_kva),
            ("EXPORT_KW", meter.export_kw),
            ("PEAK_DEMAND_KW", meter.peak_demand_kw),
            ("EXPORT_RATE", meter.export_rate),
        ]);
        payloads.push(reading("OPERATING_STATE", text(&format!("{state:?}"))));
        rows.push(self.report(
            sample,
            ("grid", "grid-meter"),
            ("Grid Telemetry", "Grid Import", "grid-telemetry"),
            vec![measure(ReportType::Demand, Unit::KW)],
            payloads,
        ));
    }

    fn tariff(&mut self, sample: &Sample, live: &Live, meter: &Meter, rows: &mut Vec<Row>) {
        let Meter {
            tariff_period,
            buy_price,
            sell_price,
            ..
        } = *meter;
        let next = (tariff_period.to_owned(), buy_price, sell_price);
        if self.tariff.as_ref() != Some(&next) {
            self.tariff = Some(next);
            let buy = price(EventType::Price, buy_price);
            let sell = price(EventType::ExportPrice, sell_price);
            let prefix = if live.grid_event.is_some() {
                "GridEvent"
            } else {
                "TOU"
            };
            let import = format!("TOU-{tariff_period}");
            let export = format!("{prefix}-Export-{tariff_period}");
            rows.push(self.signal(sample, "Price Signal", &import, 5, buy));
            rows.push(self.signal(sample, "Export Price", &export, 5, sell));
        }
        match &live.grid_event {
            Some(event) if event.announced && !self.grid_event => {
                self.grid_event = true;
                let name = format!("Grid-Event: {}", event.name);
                let payload = price(EventType::ExportPrice, event.export_price);
                rows.push(self.signal(sample, "Grid Event Start", &name, 1, payload));
            }
            Some(_) => {}
            None => self.grid_event = false,
        }
    }

    /// Warn at 85% of the service and stop warning at 75%.
    fn demand(&mut self, sample: &Sample, meter: &Meter, rows: &mut Vec<Row>) {
        let limit = meter.limit_kva;
        let load = if limit > 0. {
            meter.import_kva / limit
        } else {
            0.
        };
        let high = load > if self.near_limit { 0.75 } else { 0.85 };
        let changed = self
            .limit_kva
            .replace(limit)
            .is_some_and(|old| old != limit);
        if changed || (high && !self.near_limit) {
            self.dispatched = sample.seconds;
            let name = if high {
                "Demand Limit Warning"
            } else {
                "Import Limit Updated"
            };
            let payload = kva(EventType::ImportCapacityLimit, limit);
            rows.push(self.signal(sample, "Demand Limit", name, 2, payload));
        }
        self.near_limit = high;
    }

    fn battery(&mut self, sample: &Sample, meter: &Meter, rows: &mut Vec<Row>) {
        const UNIT: (&str, &str) = ("bess", "bess-unit");
        let Some(battery) = &sample.battery else {
            return;
        };
        let power = meter.battery_kw;
        let started = power > 0. && !self.discharging;
        self.discharging = power > 0.;
        let dispatch = || {
            vec![
                kw(EventType::DispatchSetpoint, power),
                (
                    EventType::ChargeStateSetpoint,
                    Some(Unit::Percent),
                    number(battery.soc_percent),
                ),
            ]
        };
        if started {
            let action = "BESS Discharge Start";
            rows.push(self.instruct(sample, UNIT, action, action, 3, dispatch()));
        }
        if !self.discharging || sample.seconds - self.dispatched < TELEMETRY_SECONDS {
            return;
        }
        self.dispatched = sample.seconds;
        let action = if self.near_limit {
            "Dispatch Setpoint"
        } else {
            "BESS Dispatch"
        };
        rows.push(self.instruct(sample, UNIT, action, action, 2, dispatch()));
        let response = "BESS DR Response";
        rows.push(self.report(
            sample,
            UNIT,
            (response, response, "demand-response"),
            vec![measure(ReportType::Setpoint, Unit::KW)],
            vec![reading("DISCHARGE_KW", number(power))],
        ));
    }

    /// Only surplus sun counts here. Stored energy is reported separately.
    fn solar_export(&mut self, sample: &Sample, meter: &Meter, rows: &mut Vec<Row>) {
        let exporting = meter.solar_export_kw > 0.1;
        if exporting && !self.solar_export {
            let payload = kw(EventType::ExportCapacityAvailable, meter.solar_export_kw);
            rows.push(self.instruct(
                sample,
                ("solar", "solar-array"),
                "Solar Export",
                "Solar Export Active",
                5,
                vec![payload],
            ));
        }
        self.solar_export = exporting;
    }

    fn battery_export(&mut self, sample: &Sample, meter: &Meter, rows: &mut Vec<Row>) {
        if sample.battery.is_none() {
            return;
        }
        let exporting = meter.battery_export_kw > 0.1;
        if exporting && !self.battery_export {
            rows.push(self.instruct(
                sample,
                ("bess", "bess-unit"),
                "BESS Grid Export",
                "BESS Grid Export Active",
                3,
                vec![
                    kw(EventType::ExportCapacityAvailable, meter.battery_export_kw),
                    price(EventType::ExportPrice, meter.sell_price),
                ],
            ));
        }
        self.battery_export = exporting;
    }

    fn retail_price(&mut self, sample: &Sample, live: &Live, rows: &mut Vec<Row>) {
        let cents = (live.retail_price * 100.).round() / 100.;
        if self.retail_price.replace(cents) != Some(cents) {
            let name = format!("CustomerPrice-{}-{}", live.pricing, self.id);
            let payload = price(EventType::Price, cents);
            rows.push(self.signal(sample, "Customer Price Signal", &name, 5, payload));
        }
    }

    fn carbon(&mut self, sample: &Sample, rows: &mut Vec<Row>) {
        let value = (sample.carbon_intensity * 10.).round() / 10.;
        if self.carbon.replace(value) != Some(value) {
            let unit = Unit::Private("gCO2/kWh".into());
            let payload = (EventType::GHG, Some(unit), number(value));
            rows.push(self.signal(sample, "GHG Signal", "GHG-Signal", 4, payload));
        }
    }

    fn grid_alert(&mut self, sample: &Sample, live: &Live, rows: &mut Vec<Row>) {
        match &live.grid_event {
            Some(event) if event.announced && !self.grid_alert => {
                self.grid_alert = true;
                let name = format!("Grid-Alert: {}", event.name);
                let payload = (event.alert.clone(), None, text(event.name));
                rows.push(self.signal(sample, "Grid Alert", &name, 1, payload));
            }
            Some(_) => {}
            None => self.grid_alert = false,
        }
    }

    fn transformer(&mut self, sample: &Sample, live: &Live, rows: &mut Vec<Row>) {
        let limit = |value| kva(EventType::ImportCapacityLimit, value);
        if live.transformer_fire && !self.fire {
            self.fire = true;
            let name = "Transformer Fire";
            let payload = (EventType::AlertGridEmergency, None, text(name));
            rows.push(self.signal(sample, name, name, 0, payload));
            let (action, name) = (
                "Transformer Fire Capacity Loss",
                "Transformer Fire — Capacity Loss",
            );
            rows.push(self.signal(sample, action, name, 0, limit(0.)));
        } else if self.fire && !live.transformer_outage {
            self.fire = false;
            let name = "Transformer Capacity Restored";
            rows.push(self.signal(sample, name, name, 3, limit(live.service_kva)));
        }
    }
}
