//! Session-scoped OCPI charging profiles. Only the OCPI contribution to
//! the effective limit is removed on expiry, deletion or settlement.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Schedule {
    start: i64,
    duration: Option<u64>,
    periods: Vec<(u64, f32)>,
}
impl Schedule {
    fn parse(body: &Value, clock: &Timeline, voltage: u16) -> Option<Self> {
        let start = match body.get("start_date_time") {
            Some(v) => clock.signed_tick_at(serde_json::from_value(v.clone()).ok()?),
            None => i64::try_from(clock.tick).ok()?,
        };
        let duration = match body.get("duration") {
            Some(v) => Some(v.as_u64().filter(|d| *d > 0)?),
            None => None,
        };
        let multiplier = match body["charging_rate_unit"].as_str()? {
            "W" => 1.,
            "A" => f64::from(voltage),
            _ => return None,
        };
        let items = body["charging_profile_period"]
            .as_array()
            .filter(|v| !v.is_empty() && v.len() <= 1024)?;
        let mut periods = Vec::new();
        for item in items {
            let second = item["start_period"].as_u64()?;
            let limit = item["limit"].as_f64().filter(|v| (0.0..=1e9).contains(v))?;
            if periods.is_empty() && second != 0
                || periods.last().is_some_and(|&(t, _)| t >= second)
                || duration.is_some_and(|d| second >= d)
            {
                return None;
            }
            periods.push((second, (limit * multiplier / 1000.) as f32));
        }
        Some(Self {
            start,
            duration,
            periods,
        })
    }
    fn limit(&self, tick: u64) -> Option<f32> {
        let elapsed = i64::try_from(tick).ok()?.checked_sub(self.start)?;
        let t = u64::try_from(elapsed).ok()? / HZ;
        if self.duration.is_some_and(|d| t >= d) {
            return None;
        }
        self.periods
            .iter()
            .rev()
            .find_map(|&(s, value)| (t >= s).then_some(value))
    }
}
impl Cpo {
    fn profile_response(&self, result: &str) -> Response {
        self.ok(json!({"result":result,"timeout":60}))
    }
    fn profile_busy(&self, id: &str) -> bool {
        self.commands
            .contexts()
            .any(|e| matches!(e,Effect::Profile{session,..} if session==id))
    }
    pub(super) fn profile_request(&mut self, req: &Request, id: &str) -> Response {
        let id = id.to_ascii_uppercase();
        let Some(record) = self
            .sessions
            .get(&id)
            .filter(|s| s.value.status == SessionStatus::Active)
        else {
            return self.profile_response("UNKNOWN_SESSION");
        };
        let Some(port) = self.ports.get(&record.value.evse_uid) else {
            return self.profile_response("REJECTED");
        };
        let url = if req.method == Method::Put {
            req.body["response_url"].as_str()
        } else {
            req.query.response_url.as_deref()
        };
        let Some(url) = url.filter(|url| valid_url(url)) else {
            return self.invalid();
        };
        if self.profile_busy(&id) {
            return self.profile_response("TOO_OFTEN");
        }
        let next = match req.method {
            Method::Put => {
                let Some(schedule) = Schedule::parse(
                    &req.body["charging_profile"],
                    &self.clock,
                    port.equipment.nominal_voltage(),
                ) else {
                    return self.invalid();
                };
                Some(schedule)
            }
            Method::Delete => None,
            Method::Get => {
                let Some(duration) = req.query.duration.filter(|d| (1..=86400).contains(d)) else {
                    return self.invalid();
                };
                let mut periods = vec![];
                let mut last = None;
                for offset in 0..duration {
                    let at = self.clock.tick + u64::from(offset) * HZ;
                    let own = self.profiles.get(&id).and_then(|s| s.limit(at));
                    let kw = own
                        .into_iter()
                        .chain(port.other_kw)
                        .fold(port.equipment.rating_kw, f32::min);
                    if last != Some(kw) {
                        periods.push(json!({"start_period":offset,"limit":(kw*1000.).round()}));
                        last = Some(kw);
                    }
                }
                self.queue(Method::Post,url.into(),json!({"result":"ACCEPTED","profile":{"start_date_time":self.time(),
                    "charging_profile":{"duration":duration,"charging_rate_unit":"W","charging_profile_period":periods}}}),None);
                return self.profile_response("ACCEPTED");
            }
            _ => return self.unsupported(),
        };
        let kw = next.as_ref().and_then(|s| s.limit(self.clock.tick));
        self.issue_profile(&id, next, kw, Some(url.into()));
        self.profile_response("ACCEPTED")
    }
    fn issue_profile(
        &mut self,
        id: &str,
        next: Option<Schedule>,
        kw: Option<f32>,
        callback: Option<String>,
    ) {
        let charger = self.sessions[id].key.charger;
        self.commands.submit(
            Operation::Constraint {
                charger,
                source: "ocpi".into(),
                kw,
                until: None,
            },
            Effect::Profile {
                session: id.into(),
                kw,
                next,
                callback,
            },
        );
    }
    pub(super) fn retire_profile(&mut self, id: &str) {
        self.profiles.remove(id);
        if self.applied.contains_key(id) && !self.profile_busy(id) {
            self.issue_profile(id, None, None, None);
        }
    }
    pub(super) fn advance_profiles(&mut self) {
        let mut dirty = Vec::new();
        for (id, schedule) in &self.profiles {
            let kw = schedule.limit(self.clock.tick);
            if self.applied.get(id).copied() != kw && !self.profile_busy(id) {
                dirty.push((id.clone(), schedule.clone(), kw));
            }
        }
        for (id, schedule, kw) in dirty {
            self.issue_profile(&id, Some(schedule), kw, None);
        }
        let pending: Vec<_> = self
            .applied
            .keys()
            .filter(|id| !self.profiles.contains_key(*id) && !self.profile_busy(id))
            .cloned()
            .collect();
        for id in pending {
            self.issue_profile(&id, None, None, None);
        }
    }
    pub(super) fn profile_result(
        &mut self,
        id: String,
        kw: Option<f32>,
        next: Option<Schedule>,
        callback: Option<String>,
        ok: bool,
    ) {
        let active = self.sessions[&id].value.status == SessionStatus::Active;
        if ok {
            if let Some(kw) = kw {
                self.applied.insert(id.clone(), kw);
            } else {
                self.applied.remove(&id);
            }
            if let Some(next) = next.filter(|_| active) {
                self.profiles.insert(id, next);
            } else {
                self.profiles.remove(&id);
            }
        }
        if let Some(path) = callback {
            self.queue(
                Method::Post,
                path,
                json!({"result":if ok && active {"ACCEPTED"}else{"REJECTED"}}),
                None,
            );
        }
    }
}
