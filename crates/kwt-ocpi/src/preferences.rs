//! A driver's goal is distinct from an eMSP's hard charging profile.
//! REGULAR spreads the outstanding session energy to the expected departure.
//! FAST releases only this preference. Both use the connector's ordinary tariff.
use super::*;

const SOURCE: &str = "ocpi-preferences";
const REVIEW: u64 = 30 * HZ;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) struct Goal {
    kwh: f64,
    departure: u64,
    kw: f32,
    review: u64,
}

fn required_kw(needed: f64, delivered: f64, ticks: u64) -> f64 {
    (needed - delivered).max(0.) * (3600 * HZ) as f64 / ticks as f64
}

impl Port {
    fn maximum_kw(&self) -> f32 {
        self.equipment
            .rating_kw
            .min(self.driver_kw.unwrap_or(f32::MAX))
    }
}

impl Cpo {
    fn preference_busy(&self, id: &str) -> bool {
        self.commands
            .contexts()
            .any(|e| matches!(e, Effect::Preference { session,.. } if session == id))
    }

    pub(super) fn preferences_request(&mut self, id: &str, req: &Request) -> Response {
        let body = &req.body;
        use ChargingPreferencesResponse::*;
        let id = id.to_ascii_uppercase();
        let Some(session) = self.peer_record(&id).map(|r| &r.value) else {
            return self.missing();
        };
        let Ok(prefs) = serde_json::from_value::<ChargingPreferences>(body.clone()) else {
            return self.invalid();
        };
        let until = match prefs.departure_time.as_deref() {
            Some(value) => {
                let Some(time) = wire::timestamp(value) else {
                    return self.invalid();
                };
                Some(self.clock.tick_at(time))
            }
            None => None,
        };
        let now = self.clock.tick;
        if session.status != SessionStatus::Active
            || self.preference_busy(&id)
            || until.is_some_and(|t| t <= now)
        {
            return self.ok(json!(NotPossible));
        }
        let port = &self.ports[&session.evse_uid];
        if !port.reachable() {
            return self.ok(json!(NotPossible));
        }
        if matches!(prefs.profile_type, ProfileType::Cheap | ProfileType::Green) {
            return self.ok(json!(ProfileTypeNotSupported));
        }
        if prefs.energy_need.is_some_and(|kwh| {
            kwh < 0.
                || port
                    .driver_kwh
                    .is_some_and(|target| kwh > f64::from(target))
        }) {
            return self.ok(json!(NotPossible));
        }
        let goal = match (until, prefs.energy_need) {
            (Some(departure), Some(kwh)) => {
                let kw = required_kw(kwh, session.kwh, departure - now);
                if kw > f64::from(port.maximum_kw()) {
                    return self.ok(json!(NotPossible));
                }
                (prefs.profile_type == ProfileType::Regular && kw > 0.).then_some(Goal {
                    kwh,
                    departure,
                    kw: kw as f32,
                    review: now + REVIEW,
                })
            }
            _ if prefs.profile_type == ProfileType::Fast => None,
            (None, _) => return self.ok(json!(DepartureRequired)),
            (_, None) => return self.ok(json!(EnergyNeedRequired)),
        };
        // Permission to discharge does not require discharging the vehicle.
        if goal.is_some() || port.preference.is_some() {
            self.issue_preference(&id, goal, Some(req.request_id.clone()));
        }
        self.ok(json!(Accepted))
    }

    fn issue_preference(&mut self, id: &str, goal: Option<Goal>, request_id: Option<String>) {
        let session = self.sessions[id].charge.as_ref().unwrap().key;
        self.commands.submit(
            Operation::SessionConstraint {
                session,
                source: SOURCE.into(),
                kw: goal.map(|g| g.kw),
                until: goal.map(|g| g.departure),
            },
            Effect::Preference {
                session: id.into(),
                request_id,
                goal,
                deadline: self.clock.tick + 60 * HZ,
            },
        );
    }

    /// Catch up after another limit bound or the vehicle was paused. A missed
    /// target never overrides another source's limit or changes a driver's order.
    pub(super) fn advance_preferences(&mut self) {
        let now = self.clock.tick;
        let mut changes = Vec::new();
        for port in self.ports.values_mut() {
            let Some(mut goal) = port.preference else {
                continue;
            };
            let Some(id) = &port.session_id else { continue };
            if now >= goal.departure {
                port.preference = None;
            } else if now >= goal.review && port.reachable() {
                goal.review = now + REVIEW;
                port.preference = Some(goal);
                let kw = required_kw(goal.kwh, self.sessions[id].value.kwh, goal.departure - now)
                    .min(f64::from(port.maximum_kw())) as f32;
                if (kw - goal.kw).abs() >= 0.001 {
                    changes.push((id.clone(), Goal { kw, ..goal }));
                }
            }
        }
        for (id, goal) in changes {
            if !self.preference_busy(&id) {
                self.issue_preference(&id, Some(goal), None);
            }
        }
    }
}
