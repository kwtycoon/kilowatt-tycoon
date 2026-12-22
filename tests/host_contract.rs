//! The default public libraries and the installed Wasm guest need no
//! schema generator. Enable host-schema in development to verify this file.
#![cfg(feature = "host-schema")]

use kwt_company::{Company, player};
use kwt_ocpi::{CommandKind, status, types};
use kwt_ocpp::{Version, message_type};
use kwt_openadr::{path, query};
use kwt_server::{
    ActiveFault, ArrivalRefusal, BusinessReport, CampaignLocation, ChargerStatus, Config,
    FaultRefusal, FaultSkip, HZ, InstalledCharger, NetworkClock, Operation, Scenario, VehicleSpec,
};
use schemars::generate::SchemaSettings;
use serde_json::{Value, json};
use std::{fs, path::Path};

fn contract() -> Value {
    // The root describes a player poll. Other entry points are individually
    // addressable as JSON Schema references under #/definitions.
    assert!(
        kwt_company::resources::SiteArchetype::all_variants()
            .iter()
            .map(|kind| kind.location())
            .eq(CampaignLocation::ALL.iter().copied())
    );
    let mut generator = SchemaSettings::draft07().into_generator();
    generator.subschema_for::<Config>();
    generator.subschema_for::<CampaignLocation>();
    generator.subschema_for::<Scenario>();
    generator.subschema_for::<Operation>();
    generator.subschema_for::<kwt_ocpi::Config>();
    generator.subschema_for::<kwt_openadr::Config>();
    generator.subschema_for::<kwt_ocpi::Request>();
    generator.subschema_for::<types::StartSessionCommand>();
    generator.subschema_for::<types::TokenIdentity>();
    generator.subschema_for::<types::ChargingPreferences>();
    generator.subschema_for::<types::ActiveChargingProfile>();
    generator.subschema_for::<Version>();
    generator.subschema_for::<kwt_ocpp::Admission>();
    let mut schema = generator
        .into_root_schema_for::<player::PollRequest>()
        .to_value();

    // Rust defaults u64::MAX for continuous traffic. JavaScript schema
    // consumers cannot round-trip that sentinel as a JSON number.
    schema["definitions"]["SiteConfig"]["properties"]["arrivals_until"]
        .as_object_mut()
        .unwrap()
        .remove("default");

    // Replies follow the serialization contract. For instance, a missing
    // owner is always emitted as null, while an unchanged snapshot is absent.
    let mut outputs = SchemaSettings::draft07().for_serialize().into_generator();
    outputs.subschema_for::<player::PollResponse>();
    outputs.subschema_for::<ChargerStatus>();
    outputs.subschema_for::<ArrivalRefusal>();
    outputs.subschema_for::<FaultRefusal>();
    outputs.subschema_for::<FaultSkip>();
    outputs.subschema_for::<kwt_company::RepairRefusal>();
    outputs.subschema_for::<VehicleSpec>();
    outputs.subschema_for::<kwt_ocpp::faults::FaultEntry>();
    outputs.subschema_for::<ActiveFault>();
    outputs.subschema_for::<NetworkClock>();
    outputs.subschema_for::<kwt_server::EventBatch>();
    outputs.subschema_for::<kwt_server::CursorError>();
    outputs.subschema_for::<kwt_openadr::Outbound>();
    outputs.subschema_for::<InstalledCharger>();
    outputs.subschema_for::<BusinessReport>();
    outputs.subschema_for::<kwt_ocpp::OfflineReason>();
    outputs.subschema_for::<types::CommandResponseType>();
    outputs.subschema_for::<types::CommandResultType>();
    outputs.subschema_for::<types::EvseStatus>();
    outputs.subschema_for::<types::Capability>();
    outputs.subschema_for::<types::ChargingPreferencesResponse>();
    outputs.subschema_for::<types::SessionStatus>();
    outputs.subschema_for::<types::Location>();
    outputs.subschema_for::<types::Tariff>();
    outputs.subschema_for::<types::Session>();
    outputs.subschema_for::<types::Cdr>();
    outputs.subschema_for::<kwt_ocpi::Response>();
    outputs.subschema_for::<kwt_ocpi::Outbound>();
    for (name, value) in outputs.take_definitions(true) {
        if let Some(previous) = schema["definitions"]
            .as_object_mut()
            .unwrap()
            .insert(name.clone(), value.clone())
        {
            assert_eq!(previous, value, "Ambiguous contract for {name}");
        }
    }

    schema["x-kwt"] = json!({
        "interface": Company::INTERFACE_VERSION,
        "tick_hz": HZ,
        "event_history": kwt_server::EVENT_HISTORY,
        "openadr": {
            "version": kwt_openadr::VERSION,
            "page": kwt_openadr::PAGE,
            "paths": [path::VENS, path::RESOURCES, path::REPORTS, path::EVENTS],
            "query": [query::TARGETS, query::PROGRAM_ID, query::SKIP, query::LIMIT],
        },
        "max_requests": player::MAX_REQUESTS,
        "campaign_locations": CampaignLocation::ALL.iter().map(|location| json!({
            "id": location,
            "name": location.name(),
            "layouts": location.layouts().collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "ocpp_max_stack_level": kwt_ocpp::MAX_STACK_LEVEL,
        "ocpp_measurands": kwt_ocpp::measurand::ALL,
        "ocpp_max_profiles": kwt_ocpp::MAX_PROFILES,
        "restart_ticks": kwt_server::RESTART_TICKS,
        "ocpp_message_type": {
            "CALL": message_type::CALL,
            "CALL_RESULT": message_type::CALL_RESULT,
            "CALL_ERROR": message_type::CALL_ERROR,
        },
        "ocpp": Version::ALL.map(|version| {
            assert_eq!(json!(version), version.subprotocol());
            let host_actions: Vec<_> = version.actions().iter().filter(|a| version.host_can_send(a)).collect();
            json!({
                "name":format!("{version:?}"), "protocol":version,
                "actions":version.actions(), "host_actions":host_actions,
            })
        }),
        "ocpi": {
            "version": kwt_ocpi::VERSION,
            "endpoints": kwt_ocpi::ENDPOINTS,
            "commands": CommandKind::ALL.map(CommandKind::as_str),
            "status": {
                "SUCCESS": status::SUCCESS,
                "CLIENT_ERROR": status::CLIENT_ERROR,
                "INVALID_PARAMETERS": status::INVALID_PARAMETERS,
                "UNKNOWN_LOCATION": status::UNKNOWN_LOCATION,
                "UNKNOWN_TOKEN": status::UNKNOWN_TOKEN,
                "SERVER_ERROR": status::SERVER_ERROR,
            },
        },
    });
    schema
}

#[test]
fn public_messages_match_the_published_contract() {
    let schema = contract();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("spec/embedding.schema.json");
    if std::env::var("KWT_WRITE_SCHEMA").as_deref() == Ok("1") {
        fs::write(&path, serde_json::to_string_pretty(&schema).unwrap() + "\n").unwrap();
    }
    let recorded = fs::read_to_string(path).unwrap();
    let expected = serde_json::to_string_pretty(&schema).unwrap() + "\n";
    assert!(
        expected == recorded,
        "Regenerate spec/embedding.schema.json with KWT_WRITE_SCHEMA=1 and review the change"
    );
}
