//! Device settings and local authorization are per charger. The 1.6
//! configuration keys and 2.0.1 device variables share one store.
use super::*;

const LOCAL_CAPACITY: usize = 1024;
const LOCAL_BATCH: usize = 256;
const VARIABLES: &[(&str, &str, &str)] = &[
    ("OCPPCommCtrlr", "HeartbeatInterval", "HeartbeatInterval"),
    (
        "SampledDataCtrlr",
        "TxUpdatedInterval",
        "MeterValueSampleInterval",
    ),
    (
        "SampledDataCtrlr",
        "TxUpdatedMeasurands",
        "MeterValuesSampledData",
    ),
    ("AuthCacheCtrlr", "Enabled", "AuthorizationCacheEnabled"),
    ("LocalAuthListCtrlr", "Enabled", "LocalAuthListEnabled"),
    ("LocalAuthListCtrlr", "Entries", "LocalAuthListMaxLength"),
    (
        "AuthCtrlr",
        "AuthorizeRemoteStart",
        "AuthorizeRemoteTxRequests",
    ),
    ("AuthCtrlr", "LocalPreAuthorize", "LocalPreAuthorize"),
    (
        "SmartChargingCtrlr",
        "ProfileStackLevel",
        "ChargeProfileMaxStackLevel",
    ),
    (
        "SmartChargingCtrlr",
        "ChargingScheduleMaxPeriods",
        "ChargingScheduleMaxPeriods",
    ),
    (
        "SmartChargingCtrlr",
        "MaxChargingProfilesInstalled",
        "MaxChargingProfilesInstalled",
    ),
];

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Configuration {
    pub heartbeat: u32,
    pub sample: u32,
    /// What each reading carries.
    #[serde(default = "every_measurand")]
    pub measurands: Vec<String>,
    pub remote_auth: bool,
    pub list_enabled: bool,
    pub preauthorize: bool,
    pub cache_enabled: bool,
    pub list_version: i32,
    pub statuses: BTreeMap<String, Value>,
    list: BTreeMap<String, Value>,
    cache: BTreeMap<String, Value>,
}

impl Default for Configuration {
    fn default() -> Self {
        Self {
            heartbeat: 60,
            sample: 1,
            measurands: every_measurand(),
            remote_auth: false,
            list_enabled: true,
            preauthorize: false,
            cache_enabled: false,
            list_version: 0,
            statuses: BTreeMap::new(),
            list: BTreeMap::new(),
            cache: BTreeMap::new(),
        }
    }
}

fn every_measurand() -> Vec<String> {
    measurand::ALL.map(String::from).to_vec()
}

/// A comma-separated list of known measurands. Empty stops the readings.
fn parse_measurands(input: &str) -> Option<Vec<String>> {
    input
        .split(',')
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map(|m| measurand::ALL.contains(&m).then(|| m.to_string()))
        .collect()
}

fn token_key(token: &Value) -> Option<String> {
    let tag = token.as_str().or(token["idToken"].as_str())?;
    if tag.trim().is_empty() || tag.chars().count() > if token.is_string() { 20 } else { 36 } {
        return None;
    }
    Some(format!(
        "{}:{tag}",
        token["type"].as_str().unwrap_or("Local")
    ))
}

impl Configuration {
    pub(super) fn track_status(&mut self, action: &str, payload: &Value) {
        if matches!(
            action,
            "FirmwareStatusNotification"
                | "DiagnosticsStatusNotification"
                | "LogStatusNotification"
                | "PublishFirmwareStatusNotification"
        ) {
            self.statuses.insert(action.into(), payload.clone());
        }
    }
    pub(super) fn local(&self, token: &Value, now: DateTime<Utc>) -> Option<bool> {
        if !self.preauthorize {
            return None;
        }
        let key = token_key(token)?;
        let value = self
            .list
            .get(&key)
            .filter(|_| self.list_enabled)
            .or_else(|| self.cache.get(&key).filter(|_| self.cache_enabled))?;
        if let Some(until) = value.get("expiryDate").or(value.get("cacheExpiryDateTime")) {
            let until: DateTime<Utc> = serde_json::from_value(until.clone()).ok()?;
            if until <= now {
                return None;
            }
        }
        Some(value["status"] == "Accepted")
    }
    pub(super) fn cache(&mut self, token: &Value, info: &Value) {
        if self.cache_enabled
            && let Some(key) = token_key(token)
        {
            if self.cache.len() >= LOCAL_CAPACITY && !self.cache.contains_key(&key) {
                self.cache.pop_first();
            }
            self.cache.insert(key, info.clone());
        }
    }
    pub(super) fn clear_cache(&mut self) {
        self.cache.clear();
    }
    pub(super) fn update_list(&mut self, p: &Value) -> &'static str {
        let version = p["listVersion"]
            .as_i64()
            .or(p["versionNumber"].as_i64())
            .unwrap_or(-1) as i32;
        let diff = p["updateType"] == "Differential";
        if version <= 0 || diff && version <= self.list_version {
            return "VersionMismatch";
        }
        let mut next = if diff {
            self.list.clone()
        } else {
            BTreeMap::new()
        };
        let mut seen = std::collections::BTreeSet::new();
        let list = p["localAuthorizationList"]
            .as_array()
            .map_or(&[][..], |v| &v[..]);
        if list.len() > LOCAL_BATCH {
            return "Failed";
        }
        for entry in list {
            let Some(key) = token_key(entry.get("idTag").unwrap_or(&entry["idToken"])) else {
                return "Failed";
            };
            if !seen.insert(key.clone()) {
                return "Failed";
            }
            if let Some(info) = entry.get("idTagInfo").or(entry.get("idTokenInfo")) {
                next.insert(key, info.clone());
            } else if diff {
                next.remove(&key);
            } else {
                return "Failed";
            }
        }
        if next.len() > LOCAL_CAPACITY {
            return "Failed";
        }
        self.list = next;
        self.list_version = version;
        "Accepted"
    }

    fn settings(&self, connectors: usize) -> BTreeMap<&'static str, (bool, String)> {
        BTreeMap::from([
            ("HeartbeatInterval",(false,self.heartbeat.to_string())),
            ("MeterValueSampleInterval",(false,self.sample.to_string())),
            ("AuthorizeRemoteTxRequests",(false,self.remote_auth.to_string())),
            ("AuthorizationCacheEnabled",(false,self.cache_enabled.to_string())),
            ("LocalAuthListEnabled",(false,self.list_enabled.to_string())),
            ("LocalPreAuthorize",(false,self.preauthorize.to_string())),
            ("LocalAuthListMaxLength",(true,LOCAL_CAPACITY.to_string())),
            ("SendLocalListMaxLength",(true,LOCAL_BATCH.to_string())),
            ("NumberOfConnectors",(true,connectors.to_string())),
            ("GetConfigurationMaxKeys",(true,"64".into())),
            ("LocalAuthorizeOffline",(true,"false".into())),
            ("MeterValuesSampledData",(false,self.measurands.join(","))),
            ("ReserveConnectorZeroSupported",(true,"true".into())),
            ("SupportedFeatureProfiles",(true,"Core,FirmwareManagement,LocalAuthListManagement,Reservation,SmartCharging,RemoteTrigger".into())),
            ("ChargeProfileMaxStackLevel",(true,MAX_STACK_LEVEL.to_string())),
            ("ChargingScheduleAllowedChargingRateUnit",(true,"Current,Power".into())),
            ("ChargingScheduleMaxPeriods",(true,MAX_SCHEDULE_PERIODS.to_string())),
            ("MaxChargingProfilesInstalled",(true,MAX_PROFILES.to_string())),
        ])
    }
    fn change(&mut self, key: &str, input: &str) -> &'static str {
        let boolean = match input.to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        };
        let interval = input.parse::<u32>().ok();
        let measurands = parse_measurands(input);
        match key {
            "HeartbeatInterval" if interval.is_some_and(|v| v > 0) => {
                self.heartbeat = interval.unwrap()
            }
            "MeterValueSampleInterval" if interval.is_some() => self.sample = interval.unwrap(),
            "MeterValuesSampledData" if measurands.is_some() => {
                self.measurands = measurands.unwrap()
            }
            "AuthorizeRemoteTxRequests" if boolean.is_some() => self.remote_auth = boolean.unwrap(),
            "AuthorizationCacheEnabled" if boolean.is_some() => {
                self.cache_enabled = boolean.unwrap()
            }
            "LocalAuthListEnabled" if boolean.is_some() => self.list_enabled = boolean.unwrap(),
            "LocalPreAuthorize" if boolean.is_some() => self.preauthorize = boolean.unwrap(),
            _ if self.settings(0).contains_key(key) => return "Rejected",
            _ => return "NotSupported",
        }
        "Accepted"
    }
}

impl Station {
    fn setting(&mut self, key: &str, input: &str) -> &'static str {
        let status = self.config.change(key, input);
        if key == "HeartbeatInterval" && status == "Accepted" {
            self.link.due = self
                .clock
                .tick
                .saturating_add(u64::from(self.config.heartbeat) * HZ);
        }
        status
    }
    pub(super) fn configure(&mut self, id: &str, action: &str, p: &Value) {
        let settings = self.config.settings(self.equipment.connectors.len());
        match action {
            "ChangeConfiguration" => {
                let status = self.setting(
                    p["key"].as_str().unwrap_or(""),
                    p["value"].as_str().unwrap_or(""),
                );
                self.reply_status(id, status);
            }
            "GetConfiguration" => {
                let selected = p["key"].as_array().filter(|v| !v.is_empty());
                let known:Vec<_>=settings.iter().filter(|(key,_)|selected.is_none_or(|keys|keys.contains(&json!(key))))
                    .map(|(key,(readonly,value))|json!({"key":key,"readonly":readonly,"value":value})).collect();
                let unknown: Vec<_> = selected
                    .into_iter()
                    .flatten()
                    .filter(|v| !settings.contains_key(v.as_str().unwrap_or("")))
                    .collect();
                let mut value = json!({});
                if !known.is_empty() {
                    value["configurationKey"] = json!(known);
                }
                if !unknown.is_empty() {
                    value["unknownKey"] = json!(unknown);
                }
                self.reply(id, value);
            }
            "GetVariables" | "SetVariables" => {
                let set = action == "SetVariables";
                let field = if set {
                    "setVariableData"
                } else {
                    "getVariableData"
                };
                let mut results = Vec::new();
                for item in p[field].as_array().into_iter().flatten() {
                    let comp = &item["component"];
                    let var = &item["variable"];
                    let mut result = json!({"component":comp,"variable":var});
                    let component = comp["name"].as_str().unwrap_or("");
                    let variable = var["name"].as_str().unwrap_or("");
                    let status = if comp.get("evse").is_some()
                        || comp.get("instance").is_some()
                        || !VARIABLES
                            .iter()
                            .any(|(c, _, _)| component.eq_ignore_ascii_case(c))
                    {
                        "UnknownComponent"
                    } else if let Some((_, _, key)) = VARIABLES.iter().find(|(c, v, _)| {
                        component.eq_ignore_ascii_case(c)
                            && variable.eq_ignore_ascii_case(v)
                            && var.get("instance").is_none()
                    }) {
                        if item.get("attributeType").is_some_and(|v| v != "Actual") {
                            "NotSupportedAttributeType"
                        } else if set {
                            self.setting(key, item["attributeValue"].as_str().unwrap_or(""))
                        } else {
                            result["attributeValue"] = json!(settings[key].1);
                            "Accepted"
                        }
                    } else {
                        "UnknownVariable"
                    };
                    result["attributeStatus"] = json!(status);
                    if let Some(kind) = item.get("attributeType") {
                        result["attributeType"] = kind.clone();
                    }
                    results.push(result);
                }
                self.reply(
                    id,
                    if set {
                        json!({"setVariableResult":results})
                    } else {
                        json!({"getVariableResult":results})
                    },
                );
            }
            "GetBaseReport" | "GetReport" => {
                let mut data = Vec::new();
                let requested = p["componentVariable"].as_array();
                for &(component, variable, key) in VARIABLES {
                    if requested.is_some_and(|want| {
                        !want.iter().any(|v| {
                            v["component"]["name"] == component
                                && v.get("variable")
                                    .is_none_or(|name| name["name"] == variable)
                        })
                    }) {
                        continue;
                    }
                    let (read_only, value) = &settings[key];
                    if p["reportBase"] == "ConfigurationInventory" && *read_only {
                        continue;
                    }
                    let mut report = json!({"component":{"name":component},"variable":{"name":variable},
                        "variableAttribute":[{"type":"Actual","value":value,"mutability":if *read_only{"ReadOnly"}else{"ReadWrite"},"persistent":true}]});
                    if p["reportBase"] == "FullInventory" {
                        report["variableCharacteristics"] = if key == "MeterValuesSampledData" {
                            json!({"dataType":"MemberList","valuesList":measurand::ALL.join(","),"supportsMonitoring":false})
                        } else {
                            json!({"dataType":if value.parse::<bool>().is_ok(){"boolean"}else{"integer"},"supportsMonitoring":false})
                        };
                    }
                    data.push(report);
                }
                if data.is_empty() {
                    self.reply_status(id, "EmptyResultSet");
                } else {
                    self.reply_status(id, "Accepted");
                    self.notify("NotifyReport",json!({"requestId":p["requestId"],"generatedAt":self.time(),"seqNo":0,"tbc":false,"reportData":data}));
                }
            }
            _ => unreachable!(),
        }
    }
}
