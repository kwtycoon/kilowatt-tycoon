//! Normalize the two smart charging profiles once. The same evaluator drives
//! real limits and GetCompositeSchedule. Durations are in simulation seconds.
use super::*;
use chrono::{DateTime, Utc};

/// Highest accepted priority, independent of how many schedules fit in memory.
pub const MAX_STACK_LEVEL: u32 = 200;
pub const MAX_PROFILES: usize = 64;
pub const MAX_SCHEDULE_PERIODS: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Purpose {
    Maximum,
    Default,
    Transaction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Profile {
    id: i32,
    scope: u32,
    purpose: Purpose,
    level: u32,
    from: Option<i64>,
    to: Option<i64>,
    anchor: Option<i64>,
    recurring: Option<u64>,
    duration: Option<u64>,
    steps: Vec<(u64, f32)>,
    raw: Value,
    attempt: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Profiles(Vec<Profile>);

fn timestamp(raw: &Value, key: &str, clock: &Timeline) -> Result<Option<i64>, String> {
    raw.get(key)
        .map(|v| {
            let date: DateTime<Utc> =
                serde_json::from_value(v.clone()).map_err(|e| format!("{key}: {e}"))?;
            Ok(clock.signed_tick_at(date))
        })
        .transpose()
}

impl Profile {
    fn value(&self, tick: u64, scope: u32, opened: Option<(u64, u64)>) -> Option<f32> {
        let tick = i64::try_from(tick).ok()?;
        if (self.scope != 0 && self.scope != scope)
            || self.from.is_some_and(|t| tick < t)
            || self.to.is_some_and(|t| tick >= t)
            || self.attempt.is_some_and(|a| opened.map(|p| p.0) != Some(a))
        {
            return None;
        }
        let start = self.anchor.or_else(|| i64::try_from(opened?.1).ok())?;
        let mut seconds = u64::try_from(tick.checked_sub(start)?).ok()? / HZ;
        if let Some(cycle) = self.recurring {
            seconds %= cycle;
        }
        if self.duration.is_some_and(|d| seconds >= d) {
            return None;
        }
        self.steps
            .iter()
            .rev()
            .find(|(s, _)| *s <= seconds)
            .map(|(_, v)| *v)
    }
}

impl Profiles {
    pub(super) fn limit(&self, tick: u64, scope: u32, opened: Option<(u64, u64)>) -> Option<f32> {
        let best = |purpose| {
            self.0
                .iter()
                .filter(|p| p.purpose == purpose)
                .filter_map(|p| Some(((p.level, p.scope), p.value(tick, scope, opened)?)))
                .max_by_key(|(rank, _)| *rank)
                .map(|(_, v)| v)
        };
        let normal = best(Purpose::Transaction).or_else(|| best(Purpose::Default));
        normal
            .into_iter()
            .chain(best(Purpose::Maximum))
            .reduce(f32::min)
    }
    pub(super) fn retire(&mut self, attempt: u64) {
        self.0.retain(|p| p.attempt != Some(attempt));
    }
    fn remove(&mut self, request: &Value) -> bool {
        let id = request["id"]
            .as_i64()
            .or(request["chargingProfileId"].as_i64());
        let criteria = request.get("chargingProfileCriteria").unwrap_or(request);
        let scope = criteria["connectorId"]
            .as_u64()
            .or(criteria["evseId"].as_u64());
        let retain = |p: &Profile| {
            if let Some(id) = id {
                return i64::from(p.id) != id;
            }
            scope.is_some_and(|s| s != u64::from(p.scope))
                || criteria["stackLevel"]
                    .as_u64()
                    .is_some_and(|s| s != u64::from(p.level))
                || (criteria.get("chargingProfilePurpose").is_some()
                    && criteria["chargingProfilePurpose"] != p.raw["chargingProfilePurpose"])
        };
        let previous = self.0.len();
        self.0.retain(retain);
        previous != self.0.len()
    }
}

impl Station {
    pub(super) fn selected_scope(&self) -> u32 {
        if self.version == Version::V201 {
            1
        } else {
            self.plug
                .as_ref()
                .map_or(0, |p| p.attempt.connector.number.into())
        }
    }

    pub(super) fn operating_point(&self) -> Option<(u64, u64)> {
        let plug = self.plug.as_ref()?;
        let tx = self.transactions.get(&plug.attempt.number)?;
        (!tx.ended).then_some((plug.attempt.number, tx.opened))
    }

    fn profile(&self, body: &Value, scope: u32, remote: bool) -> Result<Profile, String> {
        if !self.valid_scope(scope) {
            return Err("unknown connector or EVSE".into());
        }
        let id = body["chargingProfileId"]
            .as_i64()
            .or(body["id"].as_i64())
            .and_then(|n| i32::try_from(n).ok())
            .ok_or("missing profile ID")?;
        let level = body["stackLevel"]
            .as_u64()
            .filter(|n| *n <= u64::from(MAX_STACK_LEVEL))
            .ok_or("invalid stack level")? as u32;
        let purpose = match body["chargingProfilePurpose"].as_str() {
            Some("ChargePointMaxProfile" | "ChargingStationMaxProfile")
                if scope == 0 && !remote =>
            {
                Purpose::Maximum
            }
            Some("TxDefaultProfile") if !remote => Purpose::Default,
            Some("TxProfile") if scope > 0 => Purpose::Transaction,
            _ => return Err("invalid profile purpose".into()),
        };
        let attempt = if purpose == Purpose::Transaction {
            let plug = self.plug.as_ref().ok_or("no connected vehicle")?;
            if scope != self.selected_scope() {
                return Err("wrong charging outlet".into());
            }
            if !remote {
                let tx = self
                    .transactions
                    .get(&plug.attempt.number)
                    .filter(|t| !t.ended)
                    .ok_or("no active transaction")?;
                // 1.6 may leave it out and mean the session on this connector.
                let implied = self.version == Version::V16 && body.get("transactionId").is_none();
                if !implied && !tx.matches(&body["transactionId"], self.version) {
                    return Err("wrong transaction".into());
                }
            } else if body.get("transactionId").is_some() {
                return Err("premature transaction id".into());
            }
            Some(plug.attempt.number)
        } else {
            if body.get("transactionId").is_some() {
                return Err("unexpected transaction id".into());
            }
            None
        };
        let now = i64::try_from(self.clock.tick).map_err(|_| "invalid clock")?;
        let from = timestamp(body, "validFrom", &self.clock)?;
        let to = timestamp(body, "validTo", &self.clock)?;
        if to.is_some_and(|end| end <= from.unwrap_or(now) || end <= now) {
            return Err("expired profile".into());
        }
        let raw = &body["chargingSchedule"];
        let schedule = if self.version == Version::V16 {
            raw
        } else {
            // A cabinet has exactly one current conversion path.
            let all = raw
                .as_array()
                .filter(|a| !a.is_empty() && a.len() <= 3)
                .ok_or("invalid schedule count")?;
            all.iter()
                .find(|s| s["chargingRateUnit"] == "W")
                .unwrap_or(&all[0])
        };
        let anchor = timestamp(schedule, "startSchedule", &self.clock)?;
        let (anchor, recurring) = match body["chargingProfileKind"].as_str() {
            Some("Absolute") => (Some(anchor.or(from).unwrap_or(now)), None),
            Some("Recurring") => (
                Some(anchor.ok_or("missing startSchedule")?),
                Some(match body["recurrencyKind"].as_str() {
                    Some("Daily") => 86400,
                    Some("Weekly") => 7 * 86400,
                    _ => return Err("missing recurrence".into()),
                }),
            ),
            Some("Relative") if anchor.is_none() && purpose != Purpose::Maximum => (None, None),
            _ => return Err("unsupported profile kind".into()),
        };
        let duration = schedule
            .get("duration")
            .map(|v| v.as_u64().filter(|n| *n > 0).ok_or("invalid duration"))
            .transpose()?;
        let periods = schedule["chargingSchedulePeriod"]
            .as_array()
            .filter(|p| !p.is_empty() && p.len() <= MAX_SCHEDULE_PERIODS)
            .ok_or("invalid periods")?;
        let mut steps = Vec::new();
        for p in periods {
            let start = p["startPeriod"].as_u64().ok_or("invalid period")?;
            if (steps.is_empty() && start != 0)
                || steps.last().is_some_and(|&(s, _)| s >= start)
                || duration.is_some_and(|d| d <= start)
            {
                return Err("periods must start at zero and increase within the schedule".into());
            }
            let limit = p["limit"]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0. && *v <= 1e9)
                .ok_or("invalid limit")? as f32;
            let phases = p
                .get("numberPhases")
                .map_or(Some(1), Value::as_u64)
                .ok_or("invalid phase count")?;
            if !matches!(phases, 1..=3) {
                return Err("invalid phase count".into());
            }
            // Level 2 here is single-phase and DC current has no phases, so
            // a phase count never multiplies the limit.
            let kw = match schedule["chargingRateUnit"].as_str() {
                Some("W") => limit / 1000.,
                Some("A") => limit * self.voltage() / 1000.,
                _ => return Err("unsupported rate unit".into()),
            };
            steps.push((start, kw));
        }
        Ok(Profile {
            id,
            scope,
            purpose,
            level,
            from,
            to,
            anchor,
            recurring,
            duration,
            steps,
            raw: body.clone(),
            attempt,
        })
    }

    pub(super) fn add_profile(
        &self,
        body: &Value,
        scope: u32,
        remote: bool,
    ) -> Result<Profiles, String> {
        let next = self.profile(body, scope, remote)?;
        let mut set = self.profiles.clone();
        set.0.retain(|p| {
            p.id != next.id
                && (p.purpose, p.scope, p.level) != (next.purpose, next.scope, next.level)
        });
        if set.0.len() >= MAX_PROFILES {
            return Err("profile capacity reached".into());
        }
        set.0.push(next);
        Ok(set)
    }

    /// Lowest limit set by anyone except this CSMS.
    fn other_limit(&self, tick: u64) -> Option<f32> {
        self.others
            .iter()
            .filter(|c| c.until.is_none_or(|end| end > tick))
            .map(|c| c.kw)
            .reduce(f32::min)
    }

    /// What the outlet offers the car now: its rating under the OCPP limit
    /// the company applied and every other limit. Wear and heat are not
    /// counted.
    pub(super) fn offered_kw(&self) -> f32 {
        self.applied
            .into_iter()
            .chain(self.other_limit(self.clock.tick))
            .fold(self.equipment.rating_kw, f32::min)
            .max(0.)
    }

    /// Only 2.0.1 has messages for this. Changes while the CSMS is away are
    /// reported once, as the value that applies when it returns.
    pub(super) fn report_other_limit(&mut self) {
        if self.version != Version::V201
            || self.retired
            || !self.powered()
            || !self.online()
            || self.link.registration != Registration::Accepted
        {
            return;
        }
        let kw = self.other_limit(self.clock.tick);
        if kw == self.reported_limit {
            return;
        }
        self.reported_limit = kw;
        if let Some(kw) = kw {
            self.notify(
                "NotifyChargingLimit",
                json!({"evseId":1,"chargingLimit":{"chargingLimitSource":"Other"},
                    "chargingSchedule":[{"id":1,"startSchedule":self.time(),"chargingRateUnit":"W","minChargingRate":0,
                        "chargingSchedulePeriod":[{"startPeriod":0,"limit":(kw*10000.).round()/10.}]}]}),
            );
        } else {
            self.notify(
                "ClearedChargingLimit",
                json!({"evseId":1,"chargingLimitSource":"Other"}),
            );
        }
    }

    pub(super) fn refresh_limit(&mut self) {
        if self.retired
            || self
                .commands
                .contexts()
                .any(|p| matches!(p, Effect::Profile { .. }))
        {
            return;
        }
        let kw = self.profiles.limit(
            self.clock.tick,
            self.selected_scope(),
            self.operating_point(),
        );
        if kw != self.applied {
            self.issue_limit(kw, None);
        }
    }

    fn issue_limit(&mut self, kw: Option<f32>, change: Option<(String, Profiles)>) {
        self.submit(
            Operation::Constraint {
                charger: self.equipment.id,
                source: "ocpp".into(),
                kw,
                until: None,
            },
            Effect::Profile { kw, change },
        );
    }

    pub(super) fn change_profiles(&mut self, id: &str, next: Profiles) {
        if self
            .commands
            .contexts()
            .any(|p| matches!(p, Effect::Profile { .. }))
        {
            self.reply_status(
                id,
                if self.incoming_action(id) == "ClearChargingProfile" {
                    "Unknown"
                } else {
                    "Rejected"
                },
            );
            return;
        }
        let kw = next.limit(
            self.clock.tick,
            self.selected_scope(),
            self.operating_point(),
        );
        if kw == self.applied {
            self.profiles = next;
            self.reply_status(id, "Accepted");
        } else {
            self.issue_limit(kw, Some((id.into(), next)));
        }
    }

    pub(super) fn profile_request(&mut self, id: &str, action: &str, p: &Value) {
        let scope = p["connectorId"]
            .as_u64()
            .or(p["evseId"].as_u64())
            .unwrap_or(0) as u32;
        match action {
            "SetChargingProfile" => {
                let raw = p.get("csChargingProfiles").unwrap_or(&p["chargingProfile"]);
                match self.add_profile(raw, scope, false) {
                    Ok(next) => self.change_profiles(id, next),
                    Err(_) => self.reply_status(id, "Rejected"),
                }
            }
            "ClearChargingProfile" => {
                let mut next = self.profiles.clone();
                if next.remove(p) {
                    self.change_profiles(id, next)
                } else {
                    self.reply_status(id, "Unknown")
                }
            }
            "GetChargingProfiles" => {
                let criteria = &p["chargingProfile"];
                let mut reports = BTreeMap::<u32, Vec<Value>>::new();
                for item in &self.profiles.0 {
                    if p.get("evseId").is_some() && item.scope != scope {
                        continue;
                    }
                    if criteria["chargingProfileId"]
                        .as_array()
                        .is_some_and(|ids| !ids.contains(&json!(item.id)))
                        || criteria["stackLevel"]
                            .as_u64()
                            .is_some_and(|n| n != u64::from(item.level))
                        || criteria
                            .get("chargingProfilePurpose")
                            .is_some_and(|v| *v != item.raw["chargingProfilePurpose"])
                    {
                        continue;
                    }
                    reports
                        .entry(item.scope)
                        .or_default()
                        .push(item.raw.clone());
                }
                self.reply_status(
                    id,
                    if reports.is_empty() {
                        "NoProfiles"
                    } else {
                        "Accepted"
                    },
                );
                let count = reports.len();
                for (i, (scope, profiles)) in reports.into_iter().enumerate() {
                    self.notify("ReportChargingProfiles",json!({"requestId":p["requestId"],"evseId":scope,"chargingLimitSource":"CSO","chargingProfile":profiles,"tbc":i+1<count}));
                }
            }
            "GetCompositeSchedule" => {
                let Some(duration) = p["duration"].as_u64().filter(|d| (1..=86400).contains(d))
                else {
                    self.reply_status(id, "Rejected");
                    return;
                };
                if !self.valid_scope(scope) {
                    self.reply_status(id, "Rejected");
                    return;
                }
                let unit = p["chargingRateUnit"].as_str().unwrap_or("W");
                let voltage = if unit == "A" { self.voltage() } else { 1. };
                let mut steps = Vec::new();
                let mut last = None;
                for second in 0..duration {
                    let at = self.clock.tick + second * HZ;
                    let kw = self
                        .profiles
                        .limit(at, scope, self.operating_point())
                        .into_iter()
                        .chain(self.other_limit(at))
                        .fold(self.equipment.rating_kw, f32::min);
                    if last != Some(kw) {
                        steps.push(
                            json!({"startPeriod":second,"limit":(kw*10000./voltage).round()/10.}),
                        );
                        last = Some(kw);
                    }
                }
                let start = self.time();
                let mut schedule = json!({"duration":duration,"chargingRateUnit":unit,"chargingSchedulePeriod":steps});
                let reply = if self.version == Version::V16 {
                    schedule["startSchedule"] = json!(start);
                    json!({"status":"Accepted","connectorId":scope,"scheduleStart":start,"chargingSchedule":schedule})
                } else {
                    schedule["evseId"] = json!(scope);
                    schedule["scheduleStart"] = json!(start);
                    json!({"status":"Accepted","schedule":schedule})
                };
                self.reply(id, reply);
            }
            _ => unreachable!(),
        }
    }
}
