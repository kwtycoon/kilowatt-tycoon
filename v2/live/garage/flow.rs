//! One contextual action on the lot. Reservations stay on the actual
//! charger. This view owns no bookings, synthetic customers or revenue.
use super::*;
use kilowatt_tycoon::{
    components::{DriverState, FaultType, LeadWear, RemoteAction},
    resources::{RepairRequestId, RepairResolution, SiteId, TechStatus},
};

mod visits;
use visits::Visit;
#[cfg(test)]
mod tests;

#[derive(Component, Copy, Clone, Debug, PartialEq, Eq)]
pub(in crate::live) enum Choice {
    Open(Entity),
    Next(Entity, usize, ServiceTask),
    Enable(Entity),
    Release(Entity),
    Later(Entity),
    Hide(Entity, RepairRequestId),
    Watch(Entity, Entity),
    Dismiss(Entity),
}

impl Choice {
    pub fn unit(self) -> Entity {
        match self {
            Self::Open(id)
            | Self::Next(id, ..)
            | Self::Enable(id)
            | Self::Release(id)
            | Self::Later(id)
            | Self::Hide(id, _)
            | Self::Watch(id, _)
            | Self::Dismiss(id) => id,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Request {
    Job(Entity, usize),
    Cable(Entity, usize),
    Enable(Entity),
}

#[derive(Clone, PartialEq, Eq)]
pub(in crate::live) struct Notice {
    pub bay: usize,
    pub title: String,
    pub detail: String,
    pub primary: Option<Choice>,
    pub secondary: Choice,
    pub urgent: bool,
}

impl Notice {
    /// A fault pins its own bay even when the dismiss button belongs
    /// to a different receipt. A next-job shortcut keeps the receipt pinned.
    pub fn marker(&self) -> Entity {
        match self.primary {
            Some(Choice::Open(id)) => id,
            _ => self.secondary.unit(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reason {
    Clear,
    Fault,
    Offline,
    Reserved,
    Reduced,
    Urgent,
    Cooling,
    Maintenance,
    Inspect,
}

impl Reason {
    fn at(id: Entity, c: &Charger, desk: &Desk) -> Self {
        let n = c.rack_spec().count;
        if c.connectors.after_visit.is_some() {
            if desk.busy(id) {
                Self::Reserved
            } else {
                Self::Clear
            }
        } else if c.current_fault.is_some() {
            Self::Fault
        } else if c.rack_offline() {
            Self::Offline
        } else if c.rack.online(n) < n {
            Self::Reduced
        } else if c
            .worn_leads()
            .any(|i| c.connectors.heads[i].wear() >= LeadWear::URGENT)
        {
            Self::Urgent
        } else if n > 0 && c.rack.filter_due() {
            Self::Cooling
        } else if c.rack_degraded() || c.worn_leads().next().is_some() {
            Self::Maintenance
        } else {
            Self::Inspect
        }
    }
}

pub(in crate::live) fn head(c: &Charger) -> usize {
    if c.current_fault.is_some() {
        return c.service_head();
    }
    c.connectors
        .after_visit
        .map(|hold| hold.head)
        .filter(|&i| i < c.lead_count())
        .unwrap_or_else(|| {
            c.worn_leads()
                .max_by(|a, b| {
                    c.connectors.heads[*a]
                        .wear()
                        .total_cmp(&c.connectors.heads[*b].wear())
                })
                .unwrap_or_else(|| c.service_head())
        })
}

/// The station prompt and J use the same queue. "Later" only quiets a
/// particular condition today. A subsequent outage always gets through.
fn next(desk: &Desk, quiet: Option<&[(Entity, Reason)]>) -> Option<(Entity, Reason)> {
    let site = desk.sites.viewed_site_id?;
    desk.units
        .iter()
        .filter_map(|(id, c, owner)| {
            if owner.site_id != site
                || !eligible(c)
                || c.grid_position.is_none()
                || c.connectors.interrupted
                || c.connectors.service
                || c.connectors.callout.is_some()
                || desk.tech.is_charger_queued(id)
            {
                return None;
            }
            if quiet.is_some()
                && c.connectors.after_visit.is_none()
                && (c.is_disabled
                    || (c.current_fault.is_some() && !c.fault_is_detected && !c.fault_discovered)
                    || c.current_fault.is_none()
                        && !c.rack_degraded()
                        && !c.rack.filter_due()
                        && c.worn_leads().next().is_none())
            {
                return None;
            }
            let reason = Reason::at(id, c, desk);
            if quiet.is_some_and(|hidden| {
                reason >= Reason::Maintenance || hidden.contains(&(id, reason))
            }) {
                return None;
            }
            Some((id, reason, number(c), c.rack_spec().count == 0))
        })
        .min_by_key(|&(id, reason, bay, ac)| (reason, desk.busy(id), ac, bay))
        .map(|(id, reason, _, _)| (id, reason))
}

fn job(desk: &Desk, id: Entity, reason: Reason) -> Notice {
    let (_, c, _) = desk.units.get(id).unwrap();
    let lead = head(c);
    let held = c.connectors.after_visit.is_some();
    let task = match c.service_task(lead) {
        ServiceTask::Filter => "Air filter",
        ServiceTask::Power => "Power rack",
        ServiceTask::Cable => {
            if lead == 0 {
                "Cable A"
            } else {
                "Cable B"
            }
        }
    };
    let title = match reason {
        Reason::Clear => "Ready for service".into(),
        Reason::Reserved => match desk.bay_status(id) {
            BayStatus::Occupied(_, DriverState::Charging) => "Driver charging",
            BayStatus::Occupied(..) => "Visit in progress",
            _ => "Driver leaving",
        }
        .into(),
        Reason::Fault => format!(
            "Cable {} {}",
            HEAD[lead],
            if c.current_fault.is_some_and(FaultType::is_theft) {
                "stolen"
            } else {
                "damaged"
            }
        ),
        Reason::Offline => "No rack power".into(),
        Reason::Reduced => "Reduced power".into(),
        Reason::Cooling => "Intake restricted".into(),
        _ => format!("Cable {} worn", HEAD[lead]),
    };
    let detail = match reason {
        Reason::Clear => format!("{task}   ·   Bay held for you"),
        Reason::Reserved => format!("{task}   ·   Next opening held"),
        Reason::Fault => "Replace the lead to reopen".into(),
        Reason::Cooling => {
            let airflow = c.rack.airflow() * 100.;
            if c.rack.filter.dirtiest().is_none() {
                format!("{airflow:.0}% airflow   ·   Embedded dirt")
            } else if desk.busy(id) {
                format!("{airflow:.0}% airflow   ·   Plan a free clean")
            } else {
                format!("{airflow:.0}% airflow   ·   Clean for free")
            }
        }
        Reason::Reduced | Reason::Offline => format!(
            "{:.1} of {:.1} kW available",
            c.conversion().capacity_kw,
            c.rack_spec().nominal_kw()
        ),
        _ => format!(
            "{}% wear · plan a replacement",
            LeadWear::display_percent(c.connectors.heads[lead].wear())
        ),
    };
    Notice {
        bay: number(c),
        title,
        detail,
        primary: Some(Choice::Open(id)),
        secondary: if held {
            Choice::Release(id)
        } else {
            Choice::Later(id)
        },
        urgent: matches!(reason, Reason::Fault | Reason::Offline),
    }
}

/// Freeze the first customer's settlement before another visitor arrives.
/// Read the charger counters after the normal driver payment system runs.
struct Return {
    id: Entity,
    sessions: u32,
    energy: f32,
    revenue: f32,
    display_left: f32,
    paid: Option<String>,
    tried_enable: bool,
    airflow: Option<String>,
    // Actual bill and discount against the approved estimate.
    invoice: Option<ServiceCall>,
}

impl Return {
    fn invoice_total(&self) -> Option<f32> {
        if self.paid.is_some() || self.display_left <= 0. {
            return None;
        }
        self.invoice?.paid
    }

    fn update(&mut self, desk: &Desk, open: bool, dt: f32) -> Option<Notice> {
        let (_, c, owner) = desk.units.get(self.id).ok()?;
        if Some(owner.site_id) != desk.sites.viewed_site_id {
            return None;
        }
        if c.current_fault.is_some() || c.rack_offline() || c.reserved_for_service() {
            // A new problem can end follow-up on the first customer.
            // The invoice is still real even if the bay is offline again.
            self.display_left = (self.display_left - dt).max(0.);
            let amount = self.invoice_total()?;
            return Some(Notice {
                bay: number(c),
                title: "Technician finished".into(),
                detail: format!("${amount:.2} paid"),
                primary: None,
                secondary: Choice::Dismiss(self.id),
                urgent: false,
            });
        }
        if self.paid.is_none() && c.session_count > self.sessions {
            self.paid = Some(format!(
                "{:.1} kWh delivered   ·   ${:.2} earned",
                c.total_energy_delivered_kwh - self.energy,
                c.total_revenue - self.revenue
            ));
            self.display_left = 6.;
        } else if self.paid.is_none() && c.total_energy_delivered_kwh > self.energy {
            // A partial payment for an interrupted visit isn't a successful handoff.
            return None;
        }
        if !c.is_disabled || self.paid.is_some() {
            self.display_left = (self.display_left - dt).max(0.);
        }
        let mut primary = None;
        let (title, detail) = if let Some(paid) = &self.paid {
            ("First visit complete", paid.clone())
        } else if c.is_disabled {
            let hint = if !open {
                "Start the day to enable this bay"
            } else if c.is_on_cooldown(RemoteAction::Enable) {
                "Still disabled · Waiting to retry"
            } else {
                primary = Some(Choice::Enable(self.id));
                if self.tried_enable {
                    "Still disabled · Try again"
                } else {
                    "Enable to accept bookings"
                }
            };
            ("Repaired · disabled", hint.into())
        } else if !open {
            (
                "Ready for opening",
                format!(
                    "{}   ·   Open to take bookings",
                    self.airflow
                        .clone()
                        .unwrap_or_else(|| format!("{:.1} kW", c.conversion().capacity_kw))
                ),
            )
        } else if let BayStatus::Occupied(driver, phase) = desk.bay_status(self.id) {
            primary = Some(Choice::Watch(self.id, driver));
            // A driver can reserve the bay before the first frame back on
            // the lot. Keep the cleaning result beside the visit until the
            // first receipt takes over, even on a fully booked shift.
            let airflow = self.airflow.as_deref();
            if phase == DriverState::Charging && c.current_power_kw > 0. {
                (
                    "Back in use",
                    format!(
                        "{}   ·   {:.0} kW",
                        airflow.unwrap_or("First driver"),
                        c.current_power_kw
                    ),
                )
            } else {
                (
                    "Next driver",
                    airflow.unwrap_or("First visit after service").into(),
                )
            }
        } else {
            (
                "Back in service",
                format!(
                    "{}   ·   {:.1} kW",
                    self.airflow.as_deref().unwrap_or("Ready for a driver"),
                    c.conversion().capacity_kw
                ),
            )
        };
        let (title, detail) = if let Some(call) = self.invoice.filter(|_| self.paid.is_none())
            && let Some(cost) = call.paid
        {
            let saved = call.total() - cost;
            let outcome = if c.is_disabled {
                "Bay disabled".into()
            } else if !open {
                "Ready to open".into()
            } else if let Some(hero) = call.rate.hero() {
                format!("{} · {}× labour", hero.call_sign(), call.rate.multiplier())
            } else if saved >= 0.01 {
                format!("${saved:.2} saved")
            } else {
                "Back in service".into()
            };
            (
                "Technician finished",
                format!("${cost:.2} paid   ·   {outcome}"),
            )
        } else {
            (title, detail)
        };
        Some(Notice {
            bay: number(c),
            title: title.into(),
            detail,
            primary,
            secondary: Choice::Dismiss(self.id),
            urgent: false,
        })
    }
}

#[derive(Resource, Default)]
pub(in crate::live) struct ServiceFlow {
    at: Option<(SiteId, u32)>,
    quiet: Vec<(Entity, Reason)>,
    following: Option<Return>,
    calls: Vec<Visit>,
    cancelled: Option<(Entity, f32)>,
    watching: Option<RepairRequestId>,
    pub notice: Option<Notice>,
    pub(super) guided: bool,
}

impl ServiceFlow {
    pub(super) fn next_job(&self, desk: &Desk) -> Option<Entity> {
        // J and Manage → Garage open the same ticket as the visible
        // button. Manual inspections are still possible after Later.
        match self.notice.as_ref().and_then(|n| n.primary) {
            Some(Choice::Open(id) | Choice::Next(id, ..)) => Some(id),
            _ => next(desk, None).map(|(id, _)| id),
        }
    }

    pub(super) fn handback(&mut self, id: Entity, desk: &Desk, filter: Option<RackJob>) {
        let Ok((_, c, _)) = desk.units.get(id) else {
            return;
        };
        if self.cancelled.is_some_and(|(unit, _)| unit == id) {
            self.cancelled = None;
        }
        self.following = Some(Return {
            id,
            sessions: c.session_count,
            energy: c.total_energy_delivered_kwh,
            revenue: c.total_revenue,
            display_left: 6.,
            paid: None,
            tried_enable: false,
            airflow: filter.map(|r| format!("Airflow {}", r.airflow_change())),
            invoice: None,
        });
        // A successful partial repair needn't immediately ask for the same work.
        self.quiet.retain(|&(e, _)| e != id);
        let reason = Reason::at(id, c, desk);
        if matches!(reason, Reason::Reduced | Reason::Urgent | Reason::Cooling) {
            self.quiet.push((id, reason));
        }
    }

    pub(super) fn update(
        &mut self,
        desk: &mut Desk,
        mode: &mut ViewMode,
        open: bool,
        dt: f32,
        choice: Option<Choice>,
    ) -> Option<Request> {
        let at = desk.sites.viewed_site_id.map(|site| (site, desk.clock.day));
        let changed = self.at != at;
        if changed {
            self.at = at;
            self.cancelled = None;
            self.watching = None;
            self.quiet.clear();
            self.following = None;
        }
        let available = !mode.flat && !desk.clock.day_ending;
        // A hold belongs to this lot and shift. Never leave an invisible
        // reservation in the classic view or on another property.
        for (id, mut c, owner) in &mut desk.units {
            if c.connectors.after_visit.is_some()
                && (!available
                    || changed
                    || !open
                    || Some(owner.site_id) != desk.sites.viewed_site_id
                    || !eligible(&c)
                    || desk.tech.is_charger_queued(id)
                    || c.connectors.interrupted)
            {
                c.connectors.after_visit = None;
            }
        }
        if !available {
            self.notice = None;
            self.following = None;
            return None;
        }
        self.quiet.retain(|&(id, reason)| {
            desk.units
                .get(id)
                .is_ok_and(|(_, c, _)| eligible(c) && Reason::at(id, c, desk) == reason)
        });
        let visible = self.notice.take();
        if let Some(choice) = choice.filter(|a| {
            visible
                .as_ref()
                .is_some_and(|n| n.primary == Some(*a) || n.secondary == *a)
        }) {
            match choice {
                Choice::Open(id) | Choice::Next(id, ..) => {
                    let (_, c, owner) = desk.units.get(id).ok()?;
                    if let Choice::Next(_, bay, task) = choice
                        && (number(c) != bay
                            || c.service_task(head(c)) != task
                            || next(desk, Some(&self.quiet)).map(|(unit, _)| unit) != Some(id))
                    {
                        // A technician or a new fault can supersede this
                        // recommendation between drawing it and tapping it.
                        return None;
                    }
                    if Some(owner.site_id) == desk.sites.viewed_site_id
                        && eligible(c)
                        && !desk.tech.is_charger_queued(id)
                    {
                        return Some(Request::Job(id, head(c)));
                    }
                }
                Choice::Enable(id) => {
                    // Recheck the real unit at click time. A new fault or a
                    // crew taking ownership invalidates a displayed offer.
                    let (_, c, owner) = desk.units.get(id).ok()?;
                    if let Some(r) = self.following.as_mut().filter(|r| r.id == id)
                        && open
                        && Some(owner.site_id) == desk.sites.viewed_site_id
                        && c.is_disabled
                        && c.current_fault.is_none()
                        && !c.rack_offline()
                        && !c.reserved_for_service()
                        && !desk.tech.is_charger_queued(id)
                        && !c.is_on_cooldown(RemoteAction::Enable)
                    {
                        r.tried_enable = true;
                        r.display_left = 6.;
                        return Some(Request::Enable(id));
                    }
                }
                Choice::Release(id) => {
                    if let Ok((_, mut c, _)) = desk.units.get_mut(id) {
                        c.connectors.after_visit = None;
                    }
                }
                Choice::Later(id) => {
                    if let Ok((_, c, _)) = desk.units.get(id) {
                        let reason = Reason::at(id, c, desk);
                        if !c.reserved_for_service() && !self.quiet.contains(&(id, reason)) {
                            self.quiet.push((id, reason));
                        }
                    }
                }
                Choice::Watch(id, driver) => {
                    if matches!(desk.bay_status(id),BayStatus::Occupied(e,_) if e==driver) {
                        mode.follow.enabled = true;
                        mode.follow.target = Some(driver);
                        mode.follow.next = false;
                        mode.follow.manual = false;
                        mode.follow.person = false;
                        mode.detail = None;
                    }
                }
                Choice::Hide(_, request) => {
                    if self.watching == Some(request) {
                        self.watching = None;
                    }
                    if let Some(v) = self.calls.iter_mut().find(|v| v.request == request) {
                        v.hidden = true;
                    }
                }
                Choice::Dismiss(id) if self.cancelled.is_some_and(|(unit, _)| unit == id) => {
                    self.cancelled = None;
                }
                Choice::Dismiss(_) => self.following = None,
            }
        }
        let hired = self.technician(desk, open);
        if let Some(visit) = &hired
            && matches!(visit.secondary, Choice::Hide(_, req) if self.watching == Some(req))
        {
            self.notice = hired;
            return None;
        }
        let dt = if desk.clock.is_paused() { 0. } else { dt };
        let waiting = next(desk, Some(&self.quiet));
        if let Some((id, left)) = self.cancelled {
            // Keep a new outage actionable. Only count time while the
            // cancellation is visible, and never discard another bay's bill.
            let showing = visible
                .as_ref()
                .is_some_and(|n| n.secondary == Choice::Dismiss(id));
            let left = if showing { left - dt } else { left };
            if left <= 0. || !desk.units.contains(id) {
                self.cancelled = None;
            } else if waiting.is_none_or(|(_, reason)| reason > Reason::Offline) {
                self.cancelled = Some((id, left));
                let (_, c, _) = desk.units.get(id).ok()?;
                self.notice = Some(Notice {
                    bay: number(c),
                    title: "Visit cancelled".into(),
                    detail: "Job changed   ·   No charge".into(),
                    primary: None,
                    secondary: Choice::Dismiss(id),
                    urgent: false,
                });
                return None;
            }
        }
        let mut returned = self
            .following
            .as_mut()
            .and_then(|r| r.update(desk, open, dt));
        if returned.is_none() {
            self.following = None;
        } else if self
            .following
            .as_ref()
            .is_some_and(|r| r.display_left <= 0.)
            && returned.as_ref().is_some_and(|n| n.primary.is_none())
        {
            returned = None;
            if self.following.as_ref().is_some_and(|r| r.paid.is_some()) {
                self.following = None;
            }
        }
        if let Some(visit) = hired
            && (self.watching.is_some()
                || waiting.is_none_or(|(_, reason)| reason > Reason::Offline))
            && returned.is_none()
        {
            self.notice = Some(visit);
            return None;
        }
        self.notice = match (waiting, returned) {
            (Some((id, reason)), None) => Some(job(desk, id, reason)),
            (Some((id, reason)), Some(receipt)) if reason <= Reason::Offline => {
                // A second fault can arrive while the technician is on
                // site. Keep the urgent bay's action and the paid bay's
                // receipt together. Dismissing it exposes Later again.
                let mut alert = job(desk, id, reason);
                if matches!(alert.secondary, Choice::Later(_))
                    && let Some(amount) = self.following.as_ref().and_then(Return::invoice_total)
                {
                    alert.detail = format!("Bay {:02} repair   ·   ${amount:.2} paid", receipt.bay);
                    alert.secondary = receipt.secondary;
                }
                Some(alert)
            }
            (Some((id, reason)), Some(mut receipt)) => {
                // Keep the map marker on the completed job. The optional
                // shortcut only opens a quote. Enabling and watching the
                // first driver still take priority over routine service.
                if reason >= Reason::Reduced
                    && receipt.primary.is_none()
                    && self.following.as_ref().is_some_and(|r| {
                        r.id != id
                            && r.paid.is_none()
                            && desk.units.get(r.id).is_ok_and(|(_, c, _)| !c.is_disabled)
                    })
                    && let Ok((_, c, _)) = desk.units.get(id)
                {
                    receipt.primary = Some(Choice::Next(id, number(c), c.service_task(head(c))));
                }
                Some(receipt)
            }
            (None, receipt) => receipt,
        };
        None
    }
}

pub(super) fn reset(mut flow: ResMut<ServiceFlow>) {
    *flow = default();
}

pub(super) fn end_day(mut flow: ResMut<ServiceFlow>, mut chargers: Query<&mut Charger>) {
    for mut c in &mut chargers {
        if c.connectors.after_visit.is_some() {
            c.connectors.after_visit = None;
        }
    }
    let guided = flow.guided;
    *flow = ServiceFlow {
        guided,
        ..default()
    };
}
