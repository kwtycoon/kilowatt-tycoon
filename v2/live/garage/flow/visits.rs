//! The existing lot card reads the durable technician request. Leaving
//! Garage, hiding this card or following a customer cannot cancel a job.
use super::*;

pub(super) struct Visit {
    id: Entity,
    pub(super) request: RepairRequestId,
    pub(super) hidden: bool,
}

impl ServiceFlow {
    fn booked(&mut self, id: Entity, request: RepairRequestId) {
        if !self.calls.iter().any(|v| v.request == request) {
            self.calls.push(Visit {
                id,
                request,
                hidden: false,
            });
        }
    }

    pub(in crate::live::garage) fn show_visit(&mut self, id: Entity, request: RepairRequestId) {
        self.booked(id, request);
        // An explicit choice replaces the previous bay's handback or the
        // automatic suggestion. Keep targeting this exact job until hidden.
        self.following = None;
        self.notice = None;
        self.watching = Some(request);
        if let Some(v) = self.calls.iter_mut().find(|v| v.request == request) {
            v.hidden = false;
        }
    }

    pub(super) fn technician(&mut self, desk: &Desk, open: bool) -> Option<Notice> {
        // Also pick up visits restored from a checkpoint or another site.
        for (id, c, _) in &desk.units {
            if let Some(request) = c.connectors.callout {
                self.booked(id, request);
            }
        }
        self.calls
            .retain(|v| desk.units.contains(v.id) && desk.request(v.request).is_some());
        let here = |v: &Visit| {
            desk.request(v.request)
                .is_some_and(|r| Some(r.site_id) == desk.sites.viewed_site_id)
        };
        if let Some(i) = self
            .calls
            .iter()
            .position(|v| here(v) && desk.request(v.request).is_some_and(|r| !r.status.is_open()))
        {
            let v = self.calls.remove(i);
            if self.watching == Some(v.request) {
                self.watching = None;
            }
            let r = desk.request(v.request)?;
            if r.resolution == Some(RepairResolution::Resolved)
                && let Some(call) = r.service
                && call.paid.is_some()
            {
                self.handback(v.id, desk, None);
                if let Some(receipt) = &mut self.following {
                    receipt.invoice = Some(call);
                }
            } else if r.resolution == Some(RepairResolution::Cancelled)
                && r.service.is_some_and(|call| call.paid.is_none())
            {
                // A different fault can void a booking while the driver
                // is still in the bay. Report it even if progress was hidden.
                self.cancelled = Some((v.id, 6.));
            }
        }
        let active = desk.tech.active_request_id();
        let v = self
            .calls
            .iter()
            .filter(|v| {
                !v.hidden && here(v) && desk.request(v.request).is_some_and(|r| r.status.is_open())
            })
            .min_by_key(|v| {
                (
                    Some(v.request) != self.watching,
                    Some(v.request) != active,
                    v.request.0,
                )
            })?;
        let (_, c, _) = desk.units.get(v.id).ok()?;
        let request = desk.request(v.request)?;
        let call = request.service?;
        let waiting =
            request.status == kilowatt_tycoon::resources::RepairRequestStatus::WaitingForBay;
        let task = match call.task {
            ServiceTask::Cable => "Cable",
            ServiceTask::Power => "Power rack",
            ServiceTask::Filter => "Air filter",
        };
        let status = if waiting {
            "Booked after visit"
        } else if !open {
            "Booked for opening"
        } else if Some(v.request) != active {
            "Technician queued"
        } else {
            match desk.tech.status() {
                TechStatus::EnRoute => "Technician en route",
                TechStatus::WaitingAtSite | TechStatus::WalkingOnSite => "Technician on site",
                TechStatus::Repairing => "Technician working",
                _ => "Technician queued",
            }
        };
        let detail = if !open {
            format!("{task}   ·   Start day to begin")
        } else if desk.clock.is_paused() {
            "Resume the clock to continue".to_string()
        } else if active == Some(v.request) && desk.tech.status() == TechStatus::Repairing {
            let fraction =
                1. - desk.tech.repair_remaining().unwrap_or_default() / call.work_seconds;
            let progress = equipment::repair_percent(fraction);
            format!("{task}   ·   {progress}%")
        } else {
            format!("{task}   ·   Up to ${:.2}", call.total())
        };
        Some(Notice {
            bay: number(c),
            title: status.into(),
            detail,
            primary: None,
            secondary: Choice::Hide(v.id, v.request),
            urgent: false,
        })
    }
}
