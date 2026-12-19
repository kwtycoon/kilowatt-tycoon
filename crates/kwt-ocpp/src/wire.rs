//! The OCPP-J envelope is identical on both negotiated subprotocols.
use crate::{v16, v201};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// OCPP-J frame identifiers shared by both negotiated subprotocols.
pub mod message_type {
    pub const CALL: u64 = 2;
    pub const CALL_RESULT: u64 = 3;
    pub const CALL_ERROR: u64 = 4;
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcppVersion"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Version {
    #[serde(rename = "ocpp1.6")]
    V16,
    #[serde(rename = "ocpp2.0.1")]
    V201,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Station,
    Central,
    Both,
}

impl Version {
    /// Supported WebSocket subprotocols, in release manifest order.
    pub const ALL: [Self; 2] = [Self::V16, Self::V201];

    pub fn from_subprotocol(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.subprotocol() == value)
    }

    pub fn subprotocol(self) -> &'static str {
        match self {
            Self::V16 => "ocpp1.6",
            Self::V201 => "ocpp2.0.1",
        }
    }
    pub fn actions(self) -> &'static [&'static str] {
        match self {
            Self::V16 => v16::ACTIONS,
            Self::V201 => v201::ACTIONS,
        }
    }
    pub fn direction(self, action: &str) -> Option<Direction> {
        match self {
            Self::V16 => v16::direction(action),
            Self::V201 => v201::direction(action),
        }
    }
    /// Only the adapter may originate metering and lifecycle messages.
    pub fn host_can_send(self, action: &str) -> bool {
        match self {
            Self::V16 => action
                .parse::<v16::Action>()
                .is_ok_and(v16::Action::host_can_send),
            Self::V201 => action
                .parse::<v201::Action>()
                .is_ok_and(v201::Action::host_can_send),
        }
    }

    pub fn validate(self, action: &str, payload: &Value, response: bool) -> Result<(), String> {
        if !payload.is_object() {
            return Err("payload must be an object".into());
        }
        // rust-ocpp 2.0.1 uses custom Decimal deserializers without
        // serde(default) for a few optional fields. Adapt only the typed
        // validation copy. The original wire payload always goes to the host.
        let mut typed = payload.clone();
        match (self, action, response) {
            (Self::V201, "TransactionEvent", true) => optional(&mut typed, "totalCost"),
            (Self::V201, "DataTransfer", _) => {
                // OCPP 2.0.1 leaves data optional and vendor-defined.
                if !typed["data"].is_string() {
                    typed["data"] = json!(typed["data"].to_string());
                }
            }
            (Self::V201, "NotifyReport", false) => {
                if let Some(rows) = typed["reportData"].as_array_mut() {
                    for item in rows {
                        if let Some(c) = item.get_mut("variableCharacteristics") {
                            optional(c, "minLimit");
                            optional(c, "maxLimit");
                        }
                    }
                }
            }
            (Self::V201, "SetDisplayMessage", false) => {
                if let Some(info) = typed.get_mut("message") {
                    display(info);
                }
            }
            (Self::V201, "NotifyDisplayMessages", false) => {
                if let Some(rows) = typed["messageInfo"].as_array_mut() {
                    rows.iter_mut().for_each(display);
                }
            }
            (
                _,
                "NotifyEVChargingSchedule"
                | "SetChargingProfile"
                | "RemoteStartTransaction"
                | "RequestStartTransaction"
                | "ReportChargingProfiles"
                | "GetCompositeSchedule",
                _,
            ) => schedules(&mut typed),
            _ => {}
        }
        match self {
            Self::V16 => v16::validate(action, typed, response),
            Self::V201 => v201::validate(action, typed, response),
        }
    }
}

// One declaration per action binds its direction and both payload types.
// The same catalogue drives request handling, host calls and correlation.
macro_rules! messages {
    // Host and adapter messages both travel from station to CSMS.
    (@policy Adapter) => { (crate::Direction::Station, false) };
    (@policy Host) => { (crate::Direction::Station, true) };
    (@policy Central) => { (crate::Direction::Central, false) };
    (@policy Both) => { (crate::Direction::Both, true) };
    ($($name:ident $sender:ident $module:ident $request:ident $response:ident;)*) => {
        /// The actions for this protocol version. Parse raw wire names on
        /// receipt and use the typed variant for host decisions.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        pub enum Action { $($name,)* }

        impl Action {
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$name => stringify!($name),)* }
            }

            const fn policy(self) -> (crate::Direction, bool) {
                match self { $(Self::$name => crate::wire::messages!(@policy $sender),)* }
            }

            pub const fn direction(self) -> crate::Direction {
                self.policy().0
            }

            pub const fn host_can_send(self) -> bool {
                self.policy().1
            }
        }

        impl AsRef<str> for Action {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }

        impl std::str::FromStr for Action {
            type Err = String;
            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {
                    $(stringify!($name) => Ok(Self::$name),)*
                    _ => Err(format!("unknown action {value}")),
                }
            }
        }

        pub const ACTIONS: &[&str] = &[$(Action::$name.as_str()),*];

        pub fn direction(action: &str) -> Option<crate::Direction> {
            action.parse::<Action>().ok().map(Action::direction)
        }

        pub(super) fn validate(action: &str, payload: serde_json::Value, response: bool) -> Result<(), String> {
            match action.parse::<Action>()? {
                $(Action::$name => {
                    if response {
                        serde_json::from_value::<messages::$module::$response>(payload).map(|_| ())
                    } else {
                        serde_json::from_value::<messages::$module::$request>(payload).map(|_| ())
                    }.map_err(|e| format!("{action}: {e}"))
                })*
            }
        }
    };
}
pub(crate) use messages;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Frame {
    Call {
        id: String,
        action: String,
        payload: Value,
    },
    Result {
        id: String,
        payload: Value,
    },
    Error {
        id: String,
        code: String,
        description: String,
        details: Value,
    },
}

impl Frame {
    pub fn id(&self) -> &str {
        match self {
            Self::Call { id, .. } | Self::Result { id, .. } | Self::Error { id, .. } => id,
        }
    }
    pub fn parse(raw: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let values = value.as_array().ok_or("expected OCPP array")?;
        let id = values
            .get(1)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty() && s.chars().count() <= 36)
            .ok_or("invalid OCPP message id")?
            .to_owned();
        match values.as_slice() {
            [kind, _, Value::String(action), payload]
                if kind.as_u64() == Some(message_type::CALL) && !action.is_empty() =>
            {
                Ok(Self::Call {
                    id,
                    action: action.clone(),
                    payload: payload.clone(),
                })
            }
            [kind, _, payload]
                if kind.as_u64() == Some(message_type::CALL_RESULT) && payload.is_object() =>
            {
                Ok(Self::Result {
                    id,
                    payload: payload.clone(),
                })
            }
            [
                kind,
                _,
                Value::String(code),
                Value::String(description),
                details,
            ] if kind.as_u64() == Some(message_type::CALL_ERROR) && details.is_object() => {
                Ok(Self::Error {
                    id,
                    code: code.clone(),
                    description: description.clone(),
                    details: details.clone(),
                })
            }
            _ => Err("invalid OCPP envelope".into()),
        }
    }
    pub fn encode(&self) -> String {
        match self {
            Self::Call {
                id,
                action,
                payload,
            } => v16::serialize_call(id, action, payload),
            Self::Result { id, payload } => v16::serialize_callresult(id, payload),
            Self::Error {
                id,
                code,
                description,
                details,
            } => json!([message_type::CALL_ERROR, id, code, description, details]).to_string(),
        }
    }
}

fn optional(value: &mut Value, field: &str) {
    if let Some(obj) = value.as_object_mut() {
        obj.entry(field).or_insert(Value::Null);
    }
}
fn schedules(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, v) in map {
                if key == "chargingSchedule" {
                    if let Some(schedules) = v.as_array_mut() {
                        for schedule in schedules {
                            optional(schedule, "minChargingRate");
                        }
                    } else {
                        optional(v, "minChargingRate");
                    }
                } else if matches!(key.as_str(), "chargingProfile" | "csChargingProfiles") {
                    schedules(v);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(schedules),
        _ => {}
    }
}

// The wire makes display state optional. The library's required enum
// needs a value to check the rest of MessageInfo. Never insert it on wire.
fn display(value: &mut Value) {
    if let Some(obj) = value.as_object_mut() {
        obj.entry("state").or_insert(json!("Idle"));
    }
}
