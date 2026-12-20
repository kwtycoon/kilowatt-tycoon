//! A profile belongs to a single physical sale. The station revalidates
//! that identity on every write and releases its limit when the sale ends.
use super::*;

const SOURCE: &str = "ocpi";
const TIMEOUT_SECONDS: u64 = 60;
const MAX_PERIODS: usize = 1024;

const UPDATE_SECONDS: u32 = 3600;

/// A successful SET subscribes the sender until charging ends, including
/// after clearing the requested limit or letting it expire.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Watch {
    dirty: bool,
    published: Vec<ChargingProfilePeriod>,
}

impl Port {
    pub fn observe_limits(&mut self, outlet: &kwt_server::Outlet) {
        let own = kwt_server::session_constraint_key(SOURCE);
        let profile = outlet.constraints.get(&own).copied();
        let pause = outlet.paused_session.map(|_| PowerConstraint {
            kw: 0.,
            until: None,
        });
        let others = pause.into_iter().chain(
            outlet
                .constraints
                .iter()
                .filter_map(|(source, &limit)| (source != &own).then_some(limit)),
        );
        if let Some(watch) = &mut self.watch {
            watch.dirty |= profile != self.profile_limit
                || others.clone().ne(self.other_limits.iter().copied());
        }
        self.profile_limit = profile;
        self.other_limits.clear();
        self.other_limits.extend(others);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Schedule {
    // Absolute tick boundaries, including instants before the simulation epoch.
    end: Option<i64>,
    periods: Vec<(i64, f32)>,
}

fn rate(value: f64) -> Option<f64> {
    ((0.0..=1e9).contains(&value) && (value * 10.).fract() == 0.).then_some(value)
}

impl Schedule {
    pub(super) fn valid(&self) -> bool {
        (1..=MAX_PERIODS).contains(&self.periods.len())
            && self.periods.windows(2).all(|p| p[0].0 < p[1].0)
            && self.periods.iter().all(|&(tick, kw)| {
                kw.is_finite() && kw >= 0. && self.end.is_none_or(|end| tick < end)
            })
    }

    fn parse(body: &Value, clock: &Timeline, started: u64, voltage: u16) -> Option<Self> {
        let profile: ChargingProfile = serde_json::from_value(body.clone()).ok()?;
        let start = match profile.start_date_time {
            Some(v) => clock.signed_tick_at(wire::timestamp(&v)?),
            None => i64::try_from(started).ok()?,
        };
        let boundary = |seconds: u32| start.checked_add(i64::from(seconds) * HZ as i64);
        let end = match profile.duration {
            Some(0) => return None,
            Some(v) => Some(boundary(v)?),
            None => None,
        };
        let multiplier = match profile.charging_rate_unit {
            ChargingRateUnit::W => 1.,
            ChargingRateUnit::A => f64::from(voltage),
        };
        if let Some(minimum) = profile.min_charging_rate {
            // This is a hint to the allocator, never permission to exceed a maximum.
            rate(minimum)?;
        }
        let items = profile.charging_profile_period;
        if items.is_empty() || items.len() > MAX_PERIODS {
            return None;
        }
        let mut periods = Vec::with_capacity(items.len());
        for item in items {
            let at = boundary(item.start_period)?;
            let limit = rate(item.limit)?;
            if periods.is_empty() && at != start
                || periods.last().is_some_and(|&(t, _)| t >= at)
                || end.is_some_and(|t| at >= t)
            {
                return None;
            }
            periods.push((at, (limit * multiplier / 1000.) as f32));
        }
        Some(Self { end, periods })
    }

    fn finished(&self, tick: u64) -> bool {
        self.end.is_some_and(|t| t <= tick as i64)
    }

    fn limit(&self, tick: u64) -> Option<PowerConstraint> {
        if self.finished(tick) {
            return None;
        }
        let next = self
            .periods
            .partition_point(|&(start, _)| start <= tick as i64);
        let kw = self.periods.get(next.checked_sub(1)?)?.1;
        let until = self
            .periods
            .get(next)
            .map(|p| p.0)
            .or(self.end)
            .map(|t| t as u64);
        Some(PowerConstraint { kw, until })
    }
}

/// Return the planned limits at the known change points. Work is proportional
/// to the number of periods, not to the requested duration in seconds.
fn composite(
    port: &Port,
    own: Option<&Schedule>,
    now: u64,
    duration: u32,
) -> Vec<ChargingProfilePeriod> {
    let mut offsets = vec![0];
    let mut add = |tick: u64| {
        let offset = tick.saturating_sub(now).div_ceil(HZ);
        if offset < u64::from(duration) {
            offsets.push(offset);
        }
    };
    if let Some(schedule) = own {
        for tick in schedule.periods.iter().map(|p| p.0).chain(schedule.end) {
            if let Ok(tick) = u64::try_from(tick) {
                add(tick);
            }
        }
    }
    for tick in port.other_limits.iter().filter_map(|c| c.until) {
        add(tick);
    }
    offsets.sort_unstable();
    offsets.dedup();
    let mut periods = Vec::new();
    let mut previous = None;
    for offset in offsets {
        let at = now + offset * HZ;
        let kw = port
            .other_limits
            .iter()
            .copied()
            .chain(own.and_then(|s| s.limit(at)))
            .filter(|c| c.until.is_none_or(|end| at < end))
            .map(|c| c.kw)
            .fold(port.equipment.rating_kw, f32::min);
        let watts = (f64::from(kw) * 10_000.).round() / 10.;
        if previous != Some(watts) {
            periods.push(ChargingProfilePeriod {
                start_period: offset as u32,
                limit: watts,
            });
            previous = Some(watts);
        }
    }
    periods
}

impl Cpo {
    fn active_profile(&self, id: &str, duration: u32) -> ActiveChargingProfile {
        let port = &self.ports[&self.sessions[id].value.evse_uid];
        ActiveChargingProfile {
            start_date_time: self.time(),
            charging_profile: ChargingProfile {
                start_date_time: None,
                duration: Some(duration),
                charging_rate_unit: ChargingRateUnit::W,
                min_charging_rate: None,
                charging_profile_period: composite(
                    port,
                    self.profiles.get(id),
                    self.clock.tick,
                    duration,
                ),
            },
        }
    }

    fn notify_changes(&mut self) {
        let changed: Vec<_> = self
            .ports
            .iter()
            .filter_map(|(uid, port)| {
                let watch = port.watch.as_ref()?;
                let id = port.session_id.as_ref()?;
                (watch.dirty && !self.profile_busy(id)).then(|| (uid.clone(), id.clone()))
            })
            .collect();
        for (uid, id) in changed {
            let profile = self.active_profile(&id, UPDATE_SECONDS);
            let watch = self.ports.get_mut(&uid).unwrap().watch.as_mut().unwrap();
            watch.dirty = false;
            if watch.published != profile.charging_profile.charging_profile_period {
                watch
                    .published
                    .clone_from(&profile.charging_profile.charging_profile_period);
                self.queue(
                    Method::Put,
                    format!("{}/{id}", module::CHARGING_PROFILES),
                    json!(profile),
                    None,
                );
            }
        }
    }

    fn profile_response(&self, result: &str) -> Response {
        self.ok(json!({"result":result,"timeout":TIMEOUT_SECONDS}))
    }
    pub(super) fn profile_callback(&mut self, path: String, result: &str) {
        self.queue(Method::Post, path, json!({"result":result}), None);
    }
    fn profile_busy(&self, id: &str) -> bool {
        self.commands
            .contexts()
            .any(|e| matches!(e,Effect::Profile{session,..} if session==id))
    }
    pub(super) fn profile_request(&mut self, req: &Request, id: &str) -> Response {
        let id = id.to_ascii_uppercase();
        let Some(record) = self
            .peer_record(&id)
            .filter(|s| s.value.status == SessionStatus::Active)
        else {
            return self.profile_response("UNKNOWN_SESSION");
        };
        let Some(port) = self.ports.get(&record.value.evse_uid) else {
            return self.profile_response("REJECTED");
        };
        let url = match req.method {
            Method::Put => req.body["response_url"].as_str(),
            Method::Get | Method::Delete => req.query.response_url.as_deref(),
            _ => return self.unsupported(),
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
                    record.charge.as_ref().unwrap().started,
                    port.equipment.nominal_voltage(),
                ) else {
                    return self.invalid();
                };
                if schedule.finished(self.clock.tick) {
                    return self.profile_response("REJECTED");
                }
                Some(schedule)
            }
            Method::Delete => {
                if !self.profiles.contains_key(&id) && port.profile_limit.is_none() {
                    self.profile_callback(url.into(), "UNKNOWN");
                    return self.profile_response("ACCEPTED");
                }
                None
            }
            Method::Get => {
                let Some(duration) = req.query.duration.filter(|d| (1..=86400).contains(d)) else {
                    return self.invalid();
                };
                let profile = self.active_profile(&id, duration);
                self.queue(
                    Method::Post,
                    url.into(),
                    json!({"result":"ACCEPTED","profile":profile}),
                    None,
                );
                return self.profile_response("ACCEPTED");
            }
            _ => return self.unsupported(),
        };
        self.issue_profile(&id, next, Some((req.request_id.clone(), url.into())));
        self.profile_response("ACCEPTED")
    }
    fn issue_profile(
        &mut self,
        id: &str,
        next: Option<Schedule>,
        request: Option<(String, String)>,
    ) {
        let (request_id, callback) = request.unzip();
        let session = self.sessions[id].charge.as_ref().unwrap().key;
        let limit = next.as_ref().and_then(|s| s.limit(self.clock.tick));
        self.commands.submit(
            Operation::SessionConstraint {
                session,
                source: SOURCE.into(),
                kw: limit.map(|c| c.kw),
                until: limit.and_then(|c| c.until),
            },
            Effect::Profile {
                session: id.into(),
                request_id,
                next,
                callback,
                deadline: self.clock.tick.saturating_add(TIMEOUT_SECONDS * HZ),
            },
        );
    }
    pub(super) fn retire_profile(&mut self, id: &str) {
        self.profiles.remove(id);
        let expired = self.commands.expire(|effect| {
            matches!(effect,
            Effect::Profile { session,.. } | Effect::Preference { session,.. } if session == id)
        });
        for effect in expired {
            if let Effect::Profile {
                callback: Some(path),
                ..
            } = effect
            {
                self.profile_callback(path, "REJECTED");
            }
        }
    }
    pub(super) fn advance_profiles(&mut self) {
        let now = self.clock.tick;
        self.profiles.retain(|_, s| !s.finished(now));
        let mut dirty = Vec::new();
        for (id, schedule) in &self.profiles {
            let port = &self.ports[&self.sessions[id].value.evse_uid];
            if port.profile_limit != schedule.limit(now) && !self.profile_busy(id) {
                dirty.push((id.clone(), schedule.clone()));
            }
        }
        for (id, schedule) in dirty {
            self.issue_profile(&id, Some(schedule), None);
        }
        self.notify_changes();
    }
    pub(super) fn profile_result(
        &mut self,
        id: String,
        next: Option<Schedule>,
        callback: Option<String>,
        ok: bool,
    ) {
        let accepted = ok && self.sessions[&id].value.status == SessionStatus::Active;
        if accepted {
            let uid = &self.sessions[&id].value.evse_uid;
            let port = self.ports.get_mut(uid).unwrap();
            if next.is_some() || port.watch.is_some() {
                port.watch.get_or_insert_default().dirty = true;
            }
            if let Some(next) = next {
                self.profiles.insert(id, next);
            } else {
                self.profiles.remove(&id);
            }
        }
        if let Some(path) = callback {
            self.profile_callback(path, if accepted { "ACCEPTED" } else { "REJECTED" });
        }
    }
}
