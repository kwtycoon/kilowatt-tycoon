//! The solo game's roaming partner for OCPI 2.3.0. `kwt-ocpi` is the charge
//! point operator of all sites. This takes what it publishes, acknowledges
//! it, and keeps it for F2.
use bevy::prelude::*;
use chrono::SecondsFormat;
use kwt_ocpi::{Config, Cpo, Method, Outbound, Site, module, status};
use kwt_server::{ChargerId, Location};
use serde_json::{Value, json};
use std::collections::BTreeMap;

use super::{Log, Outlets};
use crate::components::hacker::HackerAttackType;
use crate::events::{HackerAttackEvent, HackerDetectedEvent};
use crate::resources::{GameClock, MultiSiteManager};
use crate::states::AppState;

#[derive(Debug, Clone, serde::Serialize)]
pub struct OcpiLogEntry {
    pub timestamp: String,
    pub party_id: String,
    pub object_type: &'static str,
    pub action: &'static str,
    /// What the message is about, if its body doesn't say so or calls it
    /// something else. The charger has the same name as in the OCPP log.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charger: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub msg: String,
}

#[derive(Resource, Default)]
pub struct Ocpi {
    pub log: Log<OcpiLogEntry>,
    cpo: Option<Cpo>,
}

fn row(cpo: &Cpo, names: &BTreeMap<ChargerId, String>, sent: &Outbound, now: &str) -> OcpiLogEntry {
    let body = &sent.body;
    let folder = sent.path.split('/').next().unwrap_or_default();
    let last = sent.path.rsplit('/').next();
    let (object_type, action) = match (folder, sent.method) {
        (module::LOCATIONS, Method::Put) => ("Location", "Location PUT"),
        (module::LOCATIONS, _) => ("EVSE", "EVSE Status"),
        (module::TARIFFS, Method::Put) => ("Tariff", "Tariff PUT"),
        (module::TARIFFS, _) => ("Tariff", "Tariff DELETE"),
        (module::SESSIONS, _) => ("Session", "Session PUT"),
        (module::CDRS, _) => ("CDR", "CDR POST"),
        _ => ("Other", "Message"),
    };
    let evse = match object_type {
        "EVSE" => last,
        "Session" => body["evse_uid"].as_str(),
        "CDR" => body["cdr_location"]["evse_uid"].as_str(),
        _ => None,
    };
    let named = |uid| {
        names
            .iter()
            .find(|(id, _)| cpo.config().evse_uid(**id) == uid)
    };
    let charger = evse.and_then(named);
    let session = match object_type {
        "Session" => &body["id"],
        "CDR" => &body["session_id"],
        _ => &Value::Null,
    };
    OcpiLogEntry {
        timestamp: body["last_updated"].as_str().unwrap_or(now).into(),
        party_id: cpo.config().party_id.clone(),
        object_type,
        action,
        charger: charger.map(|(_, name)| name.clone()),
        site: charger.map(|(id, _)| id.location.0),
        session_id: session.as_str().map(str::to_owned),
        msg: match body {
            Value::Null => json!({"id":last}).to_string(),
            body => body.to_string(),
        },
    }
}

pub fn ocpi_system(
    mut ocpi: ResMut<Ocpi>,
    outlets: Res<Outlets>,
    sites: Res<MultiSiteManager>,
    clock: Res<GameClock>,
) {
    let ocpi = &mut *ocpi;
    ocpi.log.trim();
    let Some((first, _)) = outlets.batches.first() else {
        return;
    };
    if ocpi.cpo.is_none() {
        let config = Config {
            push_every_seconds: 60,
            ..default()
        };
        match Cpo::open(outlets.timeline(first), config, &[]) {
            Ok(cpo) => ocpi.cpo = Some(cpo),
            Err(e) => {
                error!("OCPI: can't open the operator: {e}");
                return;
            }
        }
    }
    let Some(cpo) = &mut ocpi.cpo else { return };
    let no_visits = BTreeMap::new();
    let properties: Vec<_> = outlets
        .sites
        .iter()
        .filter_map(|(&id, property)| {
            let site = sites.get_site(id)?;
            let location = Location {
                id,
                name: &site.name,
                installation: 0,
                tariff: &site.service_strategy.pricing,
                price_per_kwh: site.customer_price(clock.game_time),
                outlets: &property.outlets,
            };
            Some(Site {
                location,
                supervised: false,
                visits: &no_visits,
            })
        })
        .collect();
    let now = outlets.time().to_rfc3339_opts(SecondsFormat::Millis, true);
    for (batch, tick) in &outlets.batches {
        if let Err(e) = cpo.observe(batch, *tick, &properties) {
            error!("OCPI: lost track: {e}");
        }
    }
    for sent in cpo.take_outbound() {
        ocpi.log.rows.push(row(cpo, &outlets.names, &sent, &now));
        if let Err(e) = cpo.receive_response(sent.id, &json!({"status_code":status::SUCCESS})) {
            warn!("OCPI: {e}");
        }
    }
    cpo.forget_settled();
}

/// Not an OCPI message. The viewer shows an incident next to the operator's
/// own messages, under its own type.
pub fn ocpi_attack_system(
    mut ocpi: ResMut<Ocpi>,
    outlets: Res<Outlets>,
    mut attacks: MessageReader<HackerAttackEvent>,
    mut detected: MessageReader<HackerDetectedEvent>,
) {
    let name = |attack| match attack {
        HackerAttackType::TransformerOverload => "TransformerOverload",
        HackerAttackType::PriceSlash => "PriceManipulation",
        HackerAttackType::CableCut => "CableCut",
    };
    let attacks = attacks.read().map(|e| {
        let action = match e.attack_type {
            HackerAttackType::CableCut => "PhysicalDamage",
            _ => "CyberAttack",
        };
        (
            action,
            json!({"attack_type":name(e.attack_type),"site_id":format!("{:?}", e.site_id)}),
        )
    });
    let detected = detected
        .read()
        .filter(|e| e.auto_blocked && e.attack_type != HackerAttackType::CableCut)
        .map(|e| {
            let body = json!({"attack_type":name(e.attack_type),"mitigation":"AgenticSOC",
                "site_id":format!("{:?}", e.site_id)});
            ("CyberAttackMitigated", body)
        });
    let now = outlets.time().to_rfc3339_opts(SecondsFormat::Millis, true);
    for (action, body) in attacks.chain(detected) {
        ocpi.log.rows.push(OcpiLogEntry {
            timestamp: now.clone(),
            party_id: Config::default().party_id,
            object_type: "Incident",
            action,
            charger: None,
            site: None,
            session_id: None,
            msg: body.to_string(),
        });
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Ocpi>()
        .add_systems(OnEnter(AppState::Loading), reset)
        .add_systems(
            Update,
            (ocpi_system, ocpi_attack_system)
                .chain()
                .after(super::collect_outlets)
                .run_if(in_state(AppState::Playing)),
        );
    #[cfg(target_arch = "wasm32")]
    app.add_systems(PostUpdate, feed);
}

fn reset(mut ocpi: ResMut<Ocpi>) {
    ocpi.log.take();
    ocpi.cpo = None;
}

#[cfg(target_arch = "wasm32")]
fn feed(ocpi: Res<Ocpi>, mut pushed: Local<usize>) {
    let log = &ocpi.log;
    crate::protocol_feed::publish("__kwtycoon_ocpi_feed", &log.rows, log.drained, &mut pushed);
}
