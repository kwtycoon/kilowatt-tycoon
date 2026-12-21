//! The solo game's central system for OCPP 1.6J. Every charger is a
//! `kwt-ocpp` station. This answers its calls, sends it the cabinet's power
//! limit, and keeps both sides for F2 and analytics.
use std::collections::BTreeMap;

use bevy::prelude::*;
use chrono::{DateTime, Utc};
use kwt_ocpp::{CommandSource, Frame, Registration, Station, Version};
use kwt_server::{
    ChargerId, ChargerType, CommandOutcome, CommandStatus, InstalledCharger, Transition,
};
use serde_json::{Value, json};

use super::{Log, Outlets};
use crate::components::{Charger, hacker::HackerAttackType};
use crate::events::{HackerAttackEvent, HackerDetectedEvent};
use crate::states::AppState;

/// Seconds of game time between heartbeats, and between meter readings.
const HEARTBEAT: u32 = 300;
const METER_VALUES: u32 = 60;

/// One row in the shape of the kwwhat analytics models.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OcppLogEntry {
    pub timestamp: String,
    #[serde(rename = "id")]
    pub charge_point_id: String,
    /// Empty for a result.
    pub action: String,
    pub msg: String,
}

/// A connector and the port it shares, in the shape kwwhat expects.
#[derive(Debug, Clone, serde::Serialize)]
pub struct PortEntry {
    pub charge_point_id: String,
    pub location_id: String,
    pub port_id: String,
    pub connector_id: String,
    pub connector_type: String,
    pub commissioned_ts: Option<String>,
    pub decommissioned_ts: Option<String>,
    /// Nameplate power of the shared port. Never add the connectors' ratings.
    pub max_power_kw: f32,
}

#[derive(Resource, Default)]
pub struct Ocpp {
    pub log: Log<OcppLogEntry>,
    pub ports: Vec<PortEntry>,
    points: BTreeMap<ChargerId, ChargePoint>,
    transactions: i32,
}

struct ChargePoint {
    name: String,
    /// Stations number their messages from one. This makes the numbers unique
    /// across chargers and games, because analytics joins replies by ID alone.
    run: String,
    station: Station,
    three_phase: bool,
    limit_kw: Option<f32>,
    requests: u32,
}

impl Ocpp {
    /// Whether an installed charger can hold a connection.
    pub(super) fn reachable(&self, name: &str) -> Option<bool> {
        let mut points = self.points.values();
        let point = points.find(|p| p.name == name)?;
        Some(point.station.reachable())
    }

    fn install(&mut self, name: &str, unit: &InstalledCharger, station: Station, at: &str) {
        self.ports
            .extend(unit.connectors.iter().map(|(id, standard)| PortEntry {
                charge_point_id: name.into(),
                location_id: format!("site-{}", unit.id.location.0),
                port_id: "1".into(),
                connector_id: id.number.to_string(),
                connector_type: standard.name().into(),
                commissioned_ts: Some(at.into()),
                decommissioned_ts: None,
                max_power_kw: unit.rating_kw,
            }));
        let point = ChargePoint {
            name: name.into(),
            run: format!("{:08x}", rand::random::<u32>()),
            station,
            three_phase: unit.charger_type() != ChargerType::AcLevel2,
            limit_kw: None,
            requests: 0,
        };
        self.points.insert(unit.id, point);
    }

    /// Let one station talk until it has nothing left to say.
    fn exchange(&mut self, id: ChargerId, limit_kw: Option<f32>, now: DateTime<Utc>) {
        let Some(point) = self.points.get_mut(&id) else {
            return;
        };
        if !point.station.reachable() {
            point.station.disconnected();
            return;
        }
        point.station.connected();
        loop {
            let mut frames = point.station.take_outbound();
            if frames.is_empty() {
                let limit = limit_kw.filter(|kw| point.limit_kw != Some(*kw));
                let Some(kw) = limit else { break };
                if point.station.registration() != Registration::Accepted {
                    break;
                }
                point.limit_kw = Some(kw);
                frames = point.request("SetChargingProfile", profile(kw, point.three_phase, now));
            }
            for frame in frames {
                point.record(&mut self.log, &frame, now);
                let Frame::Call { id, action, .. } = frame else {
                    continue;
                };
                // Our own requests have reached the station already.
                if id.starts_with('c') {
                    continue;
                }
                let payload = answer(&mut self.transactions, &action, now);
                let reply = Frame::Result { id, payload };
                point.record(&mut self.log, &reply, now);
                if let Err(e) = point.station.receive_frame(reply) {
                    warn!("OCPP: {} refused a reply to {action}: {e}", point.name);
                }
                if action == "BootNotification" {
                    let value = METER_VALUES.to_string();
                    let key = json!({"key":"MeterValueSampleInterval","value":value});
                    for frame in point.request("ChangeConfiguration", key) {
                        point.record(&mut self.log, &frame, now);
                    }
                }
            }
        }
        point.station.take_host_results();
    }
}

impl ChargePoint {
    /// Ask the station for something. The game's dispatch already applies the
    /// only limit that is ever sent, so a station's command has been done.
    fn request(&mut self, action: &str, payload: Value) -> Vec<Frame> {
        self.requests += 1;
        let call = Frame::Call {
            id: format!("c{}", self.requests),
            action: action.into(),
            payload,
        };
        let cursor = self.station.cursor();
        let done = |_: &_| CommandOutcome {
            tick: 0,
            event_cursor: cursor,
            status: CommandStatus::Applied,
            reason: None,
            arrival: None,
        };
        let result = self.station.receive_frame(call.clone());
        if let Err(e) = result.and_then(|()| self.station.dispatch(done)) {
            warn!("OCPP: {} refused {action}: {e}", self.name);
        }
        vec![call]
    }

    fn record(&self, log: &mut Log<OcppLogEntry>, frame: &Frame, now: DateTime<Utc>) {
        let mut frame = frame.clone();
        let (Frame::Call { id, .. } | Frame::Result { id, .. } | Frame::Error { id, .. }) =
            &mut frame;
        *id = format!("{}-{id}", self.run);
        log.rows.push(OcppLogEntry {
            timestamp: now.to_rfc3339(),
            charge_point_id: self.name.clone(),
            action: match &frame {
                Frame::Call { action, .. } => action.clone(),
                _ => String::new(),
            },
            msg: frame.encode(),
        });
    }
}

fn answer(transactions: &mut i32, action: &str, now: DateTime<Utc>) -> Value {
    let accepted = json!({"status":"Accepted"});
    match action {
        "BootNotification" => {
            json!({"status":"Accepted","currentTime":now,"interval":HEARTBEAT})
        }
        "Heartbeat" => json!({"currentTime":now}),
        "Authorize" => json!({"idTagInfo":accepted}),
        "StartTransaction" => {
            *transactions += 1;
            json!({"transactionId":transactions,"idTagInfo":accepted})
        }
        "DataTransfer" => accepted,
        _ => json!({}),
    }
}

/// The most this cabinet can deliver on its own path, whatever it shares with
/// its neighbours. The battery's peak-shaving target isn't a charger's limit.
fn profile(kw: f32, three_phase: bool, now: DateTime<Utc>) -> Value {
    let watts = (f64::from(kw) * 1000.).floor() as i64;
    let phases = if three_phase { 3 } else { 1 };
    json!({"connectorId":0,"csChargingProfiles":{
        "chargingProfileId":1,"stackLevel":0,"validFrom":now,
        "chargingProfilePurpose":"ChargePointMaxProfile","chargingProfileKind":"Absolute",
        "chargingSchedule":{"startSchedule":now,"chargingRateUnit":"W",
            "chargingSchedulePeriod":[{"startPeriod":0,"limit":watts,"numberPhases":phases}]}}})
}

pub fn ocpp_system(mut ocpp: ResMut<Ocpp>, outlets: Res<Outlets>, chargers: Query<&Charger>) {
    let ocpp = &mut *ocpp;
    ocpp.log.trim();
    let now = outlets.time();
    for (batch, tick) in &outlets.batches {
        for event in &batch.events {
            let Transition::ChargerInstalled(unit) = &event.event else {
                continue;
            };
            let fresh = outlets.installed.iter().find(|o| o.charger_id == unit.id);
            let fresh = fresh.expect("installed this frame");
            match Station::attach(fresh, outlets.timeline(batch), Version::V16) {
                Ok(station) => {
                    ocpp.install(&outlets.names[&unit.id], unit, station, &now.to_rfc3339())
                }
                Err(e) => error!("OCPP: no station for {:?}: {e}", unit.id),
            }
        }
        let ids: Vec<_> = ocpp.points.keys().copied().collect();
        for id in ids {
            let point = ocpp.points.get_mut(&id).unwrap();
            if let Err(e) = point.station.observe(batch, *tick) {
                error!("OCPP: {} lost track: {e}", point.name);
            }
            let site = outlets.sites.get(&id.location);
            let unit = site.and_then(|s| s.entity(id));
            let limit = unit.and_then(|e| chargers.get(e).ok()?.profile_kw);
            ocpp.exchange(id, limit, now);
        }
        // It said its last words above.
        let sold = ocpp.points.extract_if(.., |_, p| p.station.is_retired());
        for (_, point) in sold {
            for port in &mut ocpp.ports {
                if port.charge_point_id == point.name && port.decommissioned_ts.is_none() {
                    port.decommissioned_ts = Some(now.to_rfc3339());
                }
            }
        }
    }
}

/// The site's security system tells the operator about an attack through its
/// chargers. A cut cable is an ordinary fault of one charger instead.
pub fn ocpp_attack_system(
    mut ocpp: ResMut<Ocpp>,
    mut attacks: MessageReader<HackerAttackEvent>,
    mut detected: MessageReader<HackerDetectedEvent>,
) {
    let attacks = attacks.read().map(|e| (e.site_id, e.attack_type, false));
    let detected = detected.read().filter(|e| e.auto_blocked);
    let detected = detected.map(|e| (e.site_id, e.attack_type, true));
    for (site, attack, mitigated) in attacks.chain(detected) {
        let (code, name) = match attack {
            HackerAttackType::CableCut => continue,
            HackerAttackType::TransformerOverload => ("CYBER_OVERLOAD", "TransformerOverload"),
            HackerAttackType::PriceSlash => ("CYBER_PRICE_SLASH", "PriceManipulation"),
        };
        let (code, text) = if mitigated {
            let text = format!("CyberAttack: {name} mitigated by Agentic SOC");
            ("CYBER_MITIGATED", text)
        } else {
            (code, format!("CyberAttack: {name}"))
        };
        let alert = json!({"vendorId":"KilowattTycoon","messageId":code,"data":text});
        for (id, point) in &mut ocpp.points {
            if id.location == site
                && let Err(e) = point.station.send("DataTransfer", alert.clone())
            {
                warn!("OCPP: {} can't report an attack: {e}", point.name);
            }
        }
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Ocpp>()
        .init_resource::<super::mirror::Mirror>()
        .add_systems(Startup, super::mirror::configure)
        .add_systems(
            OnEnter(AppState::Loading),
            (reset, super::mirror::reset).chain(),
        )
        .add_systems(
            Update,
            (
                (ocpp_attack_system, ocpp_system)
                    .chain()
                    .after(super::collect_outlets)
                    .run_if(in_state(AppState::Playing)),
                // Always, to send what waits during a pause. After the
                // stations, so a lost link closes its socket at once.
                super::mirror::mirror_system,
            )
                .chain(),
        );
    #[cfg(not(target_arch = "wasm32"))]
    app.add_systems(PostUpdate, super::disk_writer::write_log);
    #[cfg(target_arch = "wasm32")]
    app.add_systems(PostUpdate, feed);
}

/// Transaction numbers go on in a new game, because the endpoint and the
/// files on disk stay the same.
fn reset(mut ocpp: ResMut<Ocpp>) {
    ocpp.log.take();
    ocpp.ports.clear();
    ocpp.points.clear();
}

#[cfg(target_arch = "wasm32")]
fn feed(ocpp: Res<Ocpp>, mut pushed: Local<usize>, mut ports: Local<(usize, usize)>) {
    let log = &ocpp.log;
    crate::protocol_feed::publish("__kwtycoon_ocpp_feed", &log.rows, log.drained, &mut pushed);
    let sold = ocpp.ports.iter().filter(|p| p.decommissioned_ts.is_some());
    let count = (ocpp.ports.len(), sold.count());
    if *ports != count {
        *ports = count;
        crate::protocol_feed::publish_ports(&ocpp.ports);
    }
}
