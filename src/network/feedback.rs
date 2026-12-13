//! Correlation for this game's input. IDs stay in the tab, outside the game
//! commands and the company checkpoint. The host can reply in any order.
use super::{
    Action, Batch, Intent, Operation, Order, ReturnVisit, Session, Snapshot, Submission, Transition,
};
use crate::resources::SiteId;
use crate::ui::feedback::{Phase, Response};
use kwt_server::{AttemptId, ChargerId, CommandOutcome, CommandStatus, Input, SessionId};
use std::collections::{BTreeMap, VecDeque};

fn outlet(frame: &Snapshot, id: ChargerId) -> Option<&kwt_server::Outlet> {
    frame
        .sites
        .iter()
        .find(|s| s.id == id.location.0)?
        .outlets
        .iter()
        .find(|o| o.charger_id == id)
}

// Both counters survive disconnection or repair. A delayed reply can still
// confirm that work until a new visit or fault takes over the cabinet.
#[derive(Clone, Copy)]
enum Target {
    Visit(ChargerId, u64),
    Fault(ChargerId, u64),
    // The host sends the new observation before the replies from that poll.
    // A refusal can still explain the race to the player who issued it.
    ReplacedAt(u64),
}

impl Target {
    fn for_intent(intent: &Intent, frame: &Snapshot) -> Option<Self> {
        let Intent::Command(c) = intent else {
            return None;
        };
        let id = c.charger_id?;
        match &c.action {
            Action::Operate {
                input:
                    Input::Admission { attempt, .. }
                    | Input::Stop { attempt, .. }
                    | Input::SetSuspended { attempt, .. },
            } => Some(Self::Visit(id, *attempt)),
            Action::Reboot { fault_revision, .. } => Some(Self::Fault(id, *fault_revision)),
            Action::Dispatch { .. }
            | Action::Retry { .. }
            | Action::Hero {
                order: Order::Repair { .. } | Order::Restart { .. },
            } => Some(Self::Fault(id, outlet(frame, id)?.fault_revision)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Completion {
    Immediate,
    Start(AttemptId),
    Decline(AttemptId),
    Stop(SessionId),
    Withdraw(ChargerId),
    Repair(ChargerId, u64, u32),
    // Elective work creates a fresh incident at booking. Only a newer
    // request at this same installation can complete the response.
    Rack(ChargerId, Option<u64>),
}

impl Completion {
    fn for_operation(op: &Operation) -> Self {
        match *op {
            Operation::Authorize {
                attempt,
                allow: true,
                ..
            } => Self::Start(attempt),
            Operation::Authorize {
                attempt,
                allow: false,
                ..
            } => Self::Decline(attempt),
            Operation::Stop { session } => Self::Stop(session),
            Operation::Availability {
                charger,
                enabled: false,
            } => Self::Withdraw(charger),
            _ => Self::Immediate,
        }
    }

    fn observed(self, event: &Transition) -> Option<Result<&'static str, &'static str>> {
        use Transition::*;
        match (self, event) {
            (Self::Start(id), ChargingStarted { attempt, .. }) if id == *attempt => {
                Some(Ok("Charging started"))
            }
            (Self::Start(id), VehicleDisconnected(c)) if id == c.attempt => {
                Some(Err("Disconnected before charging"))
            }
            (Self::Decline(id), VehicleDisconnected(c)) if id == c.attempt => {
                Some(Ok("Disconnected"))
            }
            (Self::Stop(id), ChargingStopped { reading, .. }) if id == reading.session => {
                Some(Ok("Charging stopped"))
            }
            (
                Self::Withdraw(id),
                AvailabilityChanged {
                    charger,
                    enabled: true,
                },
            ) if id == *charger => Some(Err("Withdrawal cancelled")),
            _ => None,
        }
    }

    fn reported(self, frame: &Snapshot) -> Option<Result<&'static str, &'static str>> {
        use kwt_server::operations::Status;
        let outlet = |id| outlet(frame, id);
        match self {
            Self::Immediate => None,
            Self::Start(id) => {
                let contact = outlet(id.charger())?.contact.as_ref()?;
                (contact.attempt == id && contact.session.is_some())
                    .then_some(Ok("Charging started"))
            }
            Self::Decline(id) => {
                let o = outlet(id.charger())?;
                (o.contact.is_none() && o.attempt == id.number).then_some(Ok("Disconnected"))
            }
            Self::Stop(id) => {
                let o = outlet(id.charger)?;
                (o.contact.as_ref().is_some_and(|c| c.session == Some(id)) && !o.charging)
                    .then_some(Ok("Charging stopped"))
            }
            // AvailabilityChanged records the request. Actual withdrawal
            // can be much later, once the existing lead has been released.
            Self::Withdraw(id) => outlet(id)?.disabled.then_some(Ok("Withdrawn from service")),
            Self::Rack(id, previous) => {
                let job = frame
                    .calendar
                    .orders
                    .values()
                    .filter(|j| j.charger_id == id && previous.is_none_or(|n| j.incident > n))
                    .min_by_key(|j| j.incident)?;
                Self::Repair(id, job.incident, 1).reported(frame)
            }
            Self::Repair(id, incident, attempt) => {
                // Attempts advance on departure. A booked job can be
                // cancelled or miss its window while still in the queue.
                let job = frame.calendar.orders.values().find(|job| {
                    job.charger_id == id
                        && job.incident == incident
                        && (job.attempt == attempt
                            || (matches!(job.status, Status::Cancelled | Status::Reschedule)
                                && job.attempt.checked_add(1) == Some(attempt)))
                })?;
                match job.status {
                    Status::Resolved => Some(Ok("Repair complete")),
                    Status::NeedsRetry => Some(Err("Repair needs another visit")),
                    Status::Cancelled => Some(Err("Service cancelled")),
                    Status::Reschedule => Some(Err("Service needs rescheduling")),
                    _ => None,
                }
            }
        }
    }
}

pub(crate) fn action_label(action: &Action) -> &'static str {
    match action {
        Action::Build { .. } => "Station layout",
        Action::Upgrade { id } => id.display_name(),
        Action::Strategy { control, .. } | Action::SetStrategy { control, .. } => control.label(),
        Action::PowerOffer { .. } => "Power controls",
        Action::Traffic => "Traffic",
        Action::Hero { order } => match order {
            Order::Guard { .. } => "Guard charger",
            Order::Repair { .. } => "Hero repair",
            Order::Restart { .. } => "Hero restart",
            Order::Cart { .. } => "Parts cart",
            Order::Restock => "Restock",
            Order::Recall => "Recall hero",
            _ => "Move hero",
        },
        Action::Operate { input } => match input {
            Input::Admission { allow: true, .. } => "Admit visit",
            Input::Admission { allow: false, .. } => "Decline visit",
            Input::Stop { .. } => "Stop charging",
            Input::SetSuspended {
                suspended: true, ..
            } => "Pause charging",
            Input::SetSuspended {
                suspended: false, ..
            } => "Resume charging",
            Input::Limit { .. } => "Charger limit",
            Input::Import { .. } => "Grid import limit",
            Input::Availability { .. } => "Availability",
            Input::Breaker { open: true, .. } => "Open breaker",
            Input::Breaker { open: false, .. } => "Close breaker",
            Input::MainBreaker { open: true } => "Open main breaker",
            Input::MainBreaker { open: false } => "Close main breaker",
            _ => "Station",
        },
        Action::Dispatch { .. } | Action::Retry { .. } => "Technician",
        Action::ServiceRack { offer, .. } => crate::ui::fault_text::rack_action(offer.work),
        Action::Reboot { .. } => "Reboot",
        Action::CableProtection { .. } => "Cable protection",
    }
}

pub(super) struct Request {
    site: Option<SiteId>,
    label: &'static str,
    subject: Completion,
    target: Option<Target>,
    pending: Option<(u64, u64)>,
    observed: Option<Evidence>,
    quiet: bool,
}

#[derive(Clone, Copy)]
struct Evidence {
    at: Observation,
    result: Result<&'static str, &'static str>,
}

#[derive(Clone, Copy)]
enum Observation {
    Event(u64),
    Frame(u64),
}

impl Evidence {
    fn after(self, (tick, cursor): (u64, u64)) -> bool {
        match self.at {
            Observation::Event(sequence) => sequence > cursor,
            Observation::Frame(at) => at > tick,
        }
    }

    fn response(self, request: &Request) -> Response {
        match self.result {
            Ok(message) => request.response(Phase::Applied, message),
            Err(reason) => request.response(Phase::Rejected, reason),
        }
    }
}

impl Request {
    pub(super) fn new(intent: &Intent, frame: &Snapshot) -> Self {
        let mut quiet = false;
        let (site, label, subject) = match intent {
            Intent::Command(c) => {
                quiet = matches!(
                    c.action,
                    Action::Hero {
                        order: Order::Stride { .. } | Order::Stop
                    }
                );
                let effect = match &c.action {
                    Action::Operate { input } => frame
                        .sites
                        .iter()
                        .find(|s| s.id == c.site)
                        .and_then(|s| Operation::bind(SiteId(c.site), &s.outlets, input).ok())
                        .as_ref()
                        .map_or(Completion::Immediate, Completion::for_operation),
                    Action::ServiceRack { .. } => {
                        c.charger_id.map_or(Completion::Immediate, |id| {
                            let prior = frame
                                .calendar
                                .orders
                                .values()
                                .filter(|j| j.charger_id == id)
                                .map(|j| j.incident)
                                .max();
                            Completion::Rack(id, prior)
                        })
                    }
                    Action::Dispatch { incident, .. }
                    | Action::Retry {
                        visit: ReturnVisit { incident, .. },
                        ..
                    } => c.charger_id.map_or(Completion::Immediate, |id| {
                        let attempt = frame
                            .calendar
                            .orders
                            .values()
                            .find(|job| job.charger_id == id && job.incident == *incident)
                            .map_or(1, |o| o.attempt.saturating_add(1));
                        Completion::Repair(id, *incident, attempt)
                    }),
                    _ => Completion::Immediate,
                };
                (Some(SiteId(c.site)), action_label(&c.action), effect)
            }
            Intent::Control(_) => (None, "Network control", Completion::Immediate),
        };
        Self {
            site,
            label,
            subject,
            target: Target::for_intent(intent, frame),
            pending: None,
            observed: None,
            quiet,
        }
    }

    fn response(&self, state: Phase, detail: &str) -> Response {
        Response::new(self.site, state, self.label, detail)
    }
}

#[derive(Default)]
pub(crate) struct Tracker {
    next: u32,
    waiting: BTreeMap<u32, Request>,
    updates: VecDeque<Response>,
    pub reset: bool,
}

impl Tracker {
    pub fn pop(&mut self) -> Option<Response> {
        self.updates.pop_front()
    }

    pub fn clear(&mut self) {
        self.waiting.clear();
        self.updates.clear();
        self.reset = true;
    }

    fn push(&mut self, message: Response) {
        if self.updates.len() == 64 {
            self.updates.pop_front();
        }
        self.updates.push_back(message);
    }

    pub fn failed(&mut self, site: u32, label: &'static str, reason: &str) {
        self.push(Response::new(
            Some(SiteId(site)),
            Phase::Rejected,
            label,
            reason,
        ));
    }

    pub(super) fn track(&mut self, request: Request) -> u32 {
        // Older integrations may never echo an outcome. Do not grow without
        // bound or let continuous steering evict an accepted repair.
        self.next = self.next.wrapping_add(1).max(1);
        if !request.quiet {
            if self.waiting.len() >= 64 {
                if let Some((&id, _)) = self.waiting.iter().find(|(_, r)| r.pending.is_none()) {
                    self.waiting.remove(&id);
                } else {
                    self.waiting.pop_first();
                }
            }
            self.push(request.response(Phase::Waiting, ""));
            self.waiting.insert(self.next, request);
        }
        self.next
    }

    pub fn observe(&mut self, sequence: u64, event: &Transition) {
        if self.waiting.is_empty() || matches!(event, Transition::MeterUpdated(_)) {
            return;
        }
        self.resolve(Observation::Event(sequence), |subject| {
            subject.observed(event)
        });
    }

    pub fn frame(&mut self, frame: &Snapshot) {
        // Never complete an old job against its replacement. Keep an
        // unanswered request only for a rejection from this same update.
        self.waiting.retain(|_, r| {
            let current = match r.target {
                None => return true,
                Some(Target::ReplacedAt(_)) => return false,
                Some(Target::Visit(id, n)) => outlet(frame, id).is_some_and(|o| o.attempt == n),
                Some(Target::Fault(id, n)) => {
                    outlet(frame, id).is_some_and(|o| o.fault_revision == n)
                }
            };
            if !current {
                r.target = Some(Target::ReplacedAt(frame.tick));
            }
            current || r.pending.is_none()
        });
        if let Some(batch) = &frame.transitions {
            for e in &batch.events {
                self.observe(e.sequence, &e.event);
            }
        }
        self.resolve(Observation::Frame(frame.tick), |subject| {
            subject.reported(frame)
        });
    }

    fn resolve(
        &mut self,
        at: Observation,
        lookup: impl Fn(Completion) -> Option<Result<&'static str, &'static str>>,
    ) {
        let mut ready = Vec::new();
        self.waiting.retain(|_, r| {
            if r.observed.is_none()
                && let Some(result) = lookup(r.subject)
            {
                let evidence = Evidence { at, result };
                if let Some(boundary) = r.pending {
                    if evidence.after(boundary) {
                        ready.push(evidence.response(r));
                        return false;
                    }
                } else {
                    r.observed = Some(evidence);
                }
            }
            true
        });
        for reply in ready {
            self.push(reply);
        }
    }
}

impl Session {
    pub fn take_batch(&mut self) -> Option<Batch> {
        let revision = self.control.as_ref()?.revision;
        let mut requests: Vec<_> = self
            .pending
            .drain(..)
            .map(|(intent, request)| Submission {
                id: self.feedback.track(request),
                intent,
            })
            .collect();
        if requests.len() < kwt_company::player::MAX_REQUESTS
            && let Some(edit) = self.next_placement()
        {
            requests.push(edit);
        }
        (!requests.is_empty()).then_some(Batch { revision, requests })
    }

    /// Returns false for a late or duplicate response. The station view
    /// continues to read only from snapshots, including after a rejection.
    pub fn outcome(&mut self, id: u32, outcome: CommandOutcome) -> bool {
        self.placement_outcome(id, outcome.status);
        let Some(mut request) = self.feedback.waiting.remove(&id) else {
            return false;
        };
        if let Some(Target::ReplacedAt(tick)) = request.target
            && (outcome.status != CommandStatus::Rejected || tick != outcome.tick)
        {
            return false;
        }
        let response = match outcome.status {
            CommandStatus::Rejected => request.response(
                Phase::Rejected,
                outcome
                    .reason
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Request declined"),
            ),
            CommandStatus::Applied => request.response(Phase::Applied, ""),
            CommandStatus::Pending => {
                if request.pending.is_some() {
                    self.feedback.waiting.insert(id, request);
                    return false;
                }
                let boundary = (outcome.tick, outcome.event_cursor);
                if let Some(done) = request.observed
                    && done.after(boundary)
                {
                    done.response(&request)
                } else {
                    let msg = request.response(
                        Phase::Pending,
                        match request.subject {
                            Completion::Start(_) => "Waiting for charging to start",
                            Completion::Decline(_) => "Waiting for disconnect",
                            Completion::Stop(_) => "Waiting for charging to stop",
                            Completion::Withdraw(_) => "After this visit",
                            Completion::Repair(..) | Completion::Rack(..) => "Service requested",
                            Completion::Immediate => "Pending",
                        },
                    );
                    request.pending = Some(boundary);
                    request.observed = None;
                    self.feedback.waiting.insert(id, request);
                    msg
                }
            }
        };
        self.feedback.push(response);
        true
    }
}
