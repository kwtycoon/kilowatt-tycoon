//! Signed scope, installation identity, hardware replacement and price cap.
use super::{
    Expense, LabourRate, RepairLedger, RepairRequest, WarrantyTier, labour_bill, parts_bill,
};
use crate::{
    charger::{Charger, ChargerType, FaultType, MODULES, ServiceTask},
    site::SiteId,
};
use bevy::prelude::default;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ServiceCall<R = ()> {
    pub task: ServiceTask,
    pub head: usize,
    pub swivel: bool,
    pub replace_filter: bool,
    modules: [bool; MODULES],
    lead_revisions: [u32; 2],
    module_revisions: [u32; MODULES],
    filter_revision: u32,
    pad: Option<(i32, i32)>,
    model: ChargerType,
    kw: f32,
    pub parts: f32,
    pub warranty: WarrantyTier,
    #[serde(default)]
    pub rate: R,
    pub travel: f32,
    pub work_seconds: f32,
    pub paid: Option<f32>,
    /// Lock the labour minimum at booking. Earlier signed estimates had no minimum.
    #[serde(default)]
    pub minimum_work_minutes: u16,
}

/// Cabinet measurements and elected options at the time of booking.
pub struct Estimate<R = ()> {
    pub task: ServiceTask,
    pub head: usize,
    pub add_guide: bool,
    pub guide_price: f32,
    pub cable_parts: f32,
    pub warranty: WarrantyTier,
    pub rate: R,
    pub travel: f32,
}

pub fn eligible<O>(c: &Charger<O>) -> bool {
    matches!(
        c.current_fault,
        None | Some(FaultType::CableDamage | FaultType::CableTheft)
    ) && !c.connectors.jammed
}

impl<R: LabourRate> ServiceCall<R> {
    pub fn quote<O>(
        c: &Charger<O>,
        estimate: Estimate<R>,
        duration: impl FnOnce(f32) -> f32,
    ) -> Self {
        let Estimate {
            task,
            head,
            add_guide,
            guide_price,
            cable_parts,
            warranty,
            rate,
            travel,
        } = estimate;
        let swivel = task == ServiceTask::Cable && add_guide;
        let spec = c.rack_spec();
        let replace_filter =
            task == ServiceTask::Filter && c.rack.filter_needs_replacement();
        let modules = std::array::from_fn(|i| {
            task == ServiceTask::Power && i < spec.count && c.rack.modules[i].worn()
        });
        let (parts, seconds) = match task {
            ServiceTask::Cable => (
                cable_parts + if swivel { guide_price } else { 0. },
                c.current_fault
                    .unwrap_or(FaultType::CableDamage)
                    .repair_duration_secs(),
            ),
            ServiceTask::Power => {
                let count = modules.iter().filter(|&&worn| worn).count() as f32;
                (count * spec.module_price(), 900. + 300. * count)
            }
            ServiceTask::Filter => (
                if replace_filter {
                    spec.filter_price()
                } else {
                    0.
                },
                600.,
            ),
        };
        Self {
            task,
            head,
            swivel,
            replace_filter,
            modules,
            lead_revisions: c.connectors.revision,
            module_revisions: c.rack.modules.map(|m| m.revision),
            filter_revision: c.rack.filter.revision,
            model: c.charger_type,
            pad: c.grid_position,
            kw: c.rated_power_kw,
            parts,
            warranty,
            travel,
            rate,
            work_seconds: duration(seconds),
            paid: None,
            minimum_work_minutes: if task == ServiceTask::Filter { 30 } else { 0 },
        }
    }

    pub fn replacements(self) -> usize {
        self.modules.iter().filter(|&&swap| swap).count()
    }

    /// The meter includes travel. Only the work at the bay has a minimum,
    /// and a shorter shared trip still reduces the bill.
    fn billable_labour(self, metered: f32) -> f32 {
        if self.minimum_work_minutes == 0 {
            return metered;
        }
        let work = self.work_seconds / 3600. * self.rate.hourly();
        let minimum = f32::from(self.minimum_work_minutes) / 60. * self.rate.hourly();
        let travel = (metered - work).max(0.);
        travel + work.max(minimum)
    }

    fn gross_labour(self) -> f32 {
        self.billable_labour((self.travel + self.work_seconds) / 3600. * self.rate.hourly())
    }

    pub fn travel_cost(self) -> f32 {
        self.travel / 3600. * self.rate.hourly() * self.warranty.labor_cost_multiplier()
    }

    pub fn labour(self) -> f32 {
        self.gross_labour() * self.warranty.labor_cost_multiplier()
    }

    pub fn total(self) -> f32 {
        self.parts + self.labour()
    }

    pub fn matches<O>(self, r: &RepairRequest<R>, c: &Charger<O>, site: SiteId) -> bool {
        r.status.is_open()
            && r.site_id == site
            && r.charger_id == c.id
            && c.connectors.callout == Some(r.id)
            && !c.connectors.service
            && r.fault_type == c.current_fault
            && (r.fault_type.is_none()
                || (self.task == ServiceTask::Cable
                    && Some(r.occurred_at) == c.fault_occurred_at
                    && self.head == c.service_head()))
            && self.installed(c)
    }

    pub(super) fn installed<O>(self, c: &Charger<O>) -> bool {
        eligible(c)
            && self.head < c.lead_count()
            && self.model == c.charger_type
            && self.pad == c.grid_position
            && self.kw == c.rated_power_kw
            && self.lead_revisions == c.connectors.revision
            && self.module_revisions == c.rack.modules.map(|m| m.revision)
            && self.filter_revision == c.rack.filter.revision
            && self.paid.is_none()
            && self.total().is_finite()
            && self.parts >= 0.
            && self.work_seconds > 0.
            && self.travel >= 0.
    }

    /// Apply only the approved scope to the *live* installation. A real
    /// cable fault gets its one replacement when the fault is resolved.
    /// The caller must validate the signed request against the installation
    /// before completing work. Replaying a paid receipt posts no charges.
    pub fn finish<O>(
        &mut self,
        c: &mut Charger<O>,
        ledger: &mut impl RepairLedger,
        labour: f32,
        prepaid: bool,
    ) -> f32 {
        if let Some(paid) = self.paid {
            return paid;
        }
        let mut extra = self.parts;
        match self.task {
            ServiceTask::Cable => {
                if let Some(fault) = c.current_fault {
                    if !prepaid {
                        extra -= parts_bill(ledger, fault, c, self.warranty);
                    }
                } else {
                    c.fit_new_lead(self.head);
                }
                c.connectors.reinforced_guide[self.head] |= self.swivel;
            }
            ServiceTask::Power => {
                for (m, swap) in c.rack.modules.iter_mut().zip(self.modules) {
                    if swap {
                        let revision = m.revision.saturating_add(1);
                        *m = default();
                        m.revision = revision;
                    }
                }
            }
            ServiceTask::Filter if self.replace_filter => {
                let revision = c.rack.filter.revision.saturating_add(1);
                c.rack.filter = default();
                c.rack.filter.revision = revision;
            }
            ServiceTask::Filter => c.rack.filter.sweep(),
        }
        // Reset cool tripped drawers at commissioning. Wear, deliberate
        // standby and unaffected parts survive a cable or filter visit.
        let count = c.rack_spec().count;
        if self.task != ServiceTask::Cable {
            c.rack.revision = c.rack.revision.wrapping_add(1);
        }
        for m in &mut c.rack.modules[..count] {
            if m.tripped || self.task == ServiceTask::Power {
                // A hot drawer remains latched until it has cooled.
                let _ = m.reset();
            }
        }
        if extra > 0. {
            ledger.expense(Expense::Parts, extra, 0.);
        }
        // A shared trip can lower the agreed maximum. The host's
        // location and other assignments never affect this bill.
        let gross = self
            .billable_labour(labour * self.rate.multiplier())
            .min(self.gross_labour());
        let theft = c.current_fault == Some(FaultType::CableTheft);
        let cost = self.parts + labour_bill(ledger, theft, gross, self.warranty);
        c.total_repair_opex += cost;
        self.paid = Some(cost);
        c.connectors.callout = None;
        cost
    }
}
