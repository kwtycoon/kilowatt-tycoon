//! Serviceable parts of a charging lead. A cycle is charged to the head
//! that actually entered the vehicle, including interrupted sessions. Heat
//! exposure is integrated from delivered energy, independent of frame rate.
//! These are compressed gameplay values, not maintenance specifications.
use super::{Charger, ChargerTier, ChargerType, ConnectorStandard, FaultType};

pub use crate::connector::{CONTACT_NAMES, CONTACTS};

pub use crate::connector::LeadWear;

/// The work the player came to do. This is independent of the selected
/// cable, which is also needed for a DC load test.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ServiceTask {
    #[default]
    Cable,
    Power,
    Filter,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceHold {
    pub head: usize,
    pub task: ServiceTask,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Connectors {
    /// A is on the right when facing the screen. B is the second lead on
    /// dual cabinets. Both are served by the same original power channel.
    pub heads: [LeadWear; 2],
    pub engaged: Option<usize>,
    /// A failed disconnect holds the nose through retries and the wait for
    /// help. A generic cable fault or theft never sets this flag.
    pub jammed: bool,
    /// The occupant makes a second release attempt before calling for help.
    pub retry: Option<ReleaseRetry>,
    /// Physical identity stays with this head even when the opposite cable
    /// was the last one used.
    #[serde(default)]
    pub revision: [u32; 2],
    #[serde(default)]
    pub reinforced_guide: [bool; 2],
    #[serde(default)]
    pub finish: u8,
    #[serde(default)]
    pub damaged_head: Option<usize>,
    /// A running work order owns all disassembly. It cannot be written into
    /// a morning snapshot as if the station were intact.
    #[serde(skip)]
    pub service: bool,
    /// A hired technician owns the next opening until this work order closes.
    /// Unlike a briefing, this reservation survives the end of the shift.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callout: Option<super::RepairRequestId>,
    /// Reserve the next opening for a task and lead. The current visit
    /// keeps the meter and the physical bay. No crew or parts are committed.
    /// This expires with the shift and is never a saved, unfinished repair.
    #[serde(skip)]
    pub after_visit: Option<ServiceHold>,
    /// A neighbouring supply was opened during a session. Settle delivered energy once.
    #[serde(skip)]
    pub interrupted: bool,
    #[serde(skip)]
    pub instant: bool,
    last: usize,
    load_factor: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ReleaseRetry {
    pub remaining: f32,
    pub clears: bool,
}

impl<O> Charger<O> {
    /// Called only when the vehicle itself has been removed during cleanup.
    /// Never carry a customer assistance request into an empty bay.
    pub fn cancel_stuck_connector(&mut self) {
        if self.connectors.retry.take().is_some() {
            self.connectors.jammed = false;
        }
        if self.current_fault == Some(FaultType::StuckConnector) {
            self.current_fault = None;
            self.fault_occurred_at = None;
            self.fault_detected_at = None;
            self.fault_is_detected = false;
            self.fault_discovered = false;
            self.connectors.jammed = false;
        }
    }

    pub fn lead_count(&self) -> usize {
        self.lead_set().count()
    }

    pub fn worn_leads(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.lead_count()).filter(|&i| self.connectors.heads[i].wear() >= LeadWear::WORN)
    }

    pub fn last_head(&self) -> usize {
        self.connectors
            .engaged
            .unwrap_or(self.connectors.last)
            .min(self.lead_count() - 1)
    }

    pub fn connector_name(&self) -> &'static str {
        self.lead_set().standard(self.inspection_head()).name()
    }

    /// Pick the same work in the inspector, the station queue and the quote.
    /// A cable fault or a fully offline rack can supersede an earlier booking.
    pub fn service_task(&self, head: usize) -> ServiceTask {
        let count = self.rack_spec().count;
        if self.current_fault.is_some() || count == 0 {
            ServiceTask::Cable
        } else if self.rack_offline() {
            ServiceTask::Power
        } else if let Some(hold) = self.connectors.after_visit {
            hold.task
        } else if self.rack.online(count) < count {
            ServiceTask::Power
        } else if self.connectors.heads[head].wear() >= LeadWear::URGENT {
            ServiceTask::Cable
        } else if self.rack.filter_due() {
            ServiceTask::Filter
        } else if self.rack_degraded() {
            ServiceTask::Power
        } else if self.connectors.heads[head].wear() < LeadWear::WORN
            && self.rack.airflow() < 0.995
            && self.rack.filter.dirtiest().is_some()
        {
            // On a walk-up, offer free cleaning before a new, healthy cable.
            ServiceTask::Filter
        } else {
            ServiceTask::Cable
        }
    }

    pub fn inspection_head(&self) -> usize {
        self.connectors.engaged.unwrap_or_else(|| {
            let [a, b] = self.connectors.heads;
            usize::from(self.lead_count() == 2 && b.wear() > a.wear())
        })
    }

    pub fn engaged_head(&self) -> Option<&LeadWear> {
        self.connectors
            .engaged
            .map(|head| &self.connectors.heads[head])
    }

    pub fn mate_connector(&mut self, head: usize, maintenance: f32) {
        if head >= self.lead_count() || self.connectors.engaged.is_some() {
            return;
        }
        let quality = match self.tier {
            ChargerTier::Value => 1.24,
            ChargerTier::Standard => 1.,
            ChargerTier::Premium => 0.76,
        };
        let care = 1.20 - 0.02 * maintenance.clamp(0., 30.);
        self.connectors.load_factor = quality * care;
        self.connectors.last = head;
        self.idle = None;
        self.connectors.engaged = Some(head);
        self.connectors.jammed = false;
        self.connectors.retry = None;
        self.connectors.interrupted = false;
        let old_latch = self.connectors.heads[head].latch;
        let standard = self.lead_set().standard(head);
        self.connectors.heads[head].mate(standard, self.connectors.load_factor);
        // The swivel bears the side load when pulling and re-stowing a
        // connector. It does not improve the electrical contact surfaces.
        if self.connectors.reinforced_guide[head] {
            let latch = &mut self.connectors.heads[head].latch;
            *latch = old_latch + (*latch - old_latch) * 0.7;
        }
    }

    pub fn apply_contact_load(&mut self, kwh: f32, kw: f32) {
        if let Some(i) = self.connectors.engaged {
            let standard = self.lead_set().standard(i);
            self.connectors.heads[i].deliver(
                standard,
                self.charger_type == ChargerType::DcFast,
                kwh,
                kw / self.rated_power_kw.max(1.),
                self.connectors.load_factor,
            );
        }
    }

    /// The pedestal is fixed. As the vessel rides the swell the seated
    /// ferrule moves with it. The AC cord has more give than a heavy DC
    /// lead. Coefficients compress years of flexing into tycoon timescales.
    pub fn apply_wave_load(
        &mut self,
        lake: &(impl CableMotion + ?Sized),
        berth: bevy::prelude::Transform,
        fraction: f32,
    ) {
        let Some(i) = self.connectors.engaged else {
            return;
        };
        let dc = self.charger_type == ChargerType::DcFast;
        let travel = lake.travel(berth, dc, self.rated_power_kw, fraction);
        let fatigue = if dc {
            0.26 + 0.001 * self.rated_power_kw.min(350.)
        } else {
            0.065
        };
        let fatigue = if self.connectors.reinforced_guide[i] {
            fatigue * 0.55
        } else {
            fatigue
        };
        let flex = &mut self.connectors.heads[i].flex;
        *flex = (*flex + travel * fatigue * self.connectors.load_factor).min(1.);
    }

    pub fn service_head(&self) -> usize {
        self.connectors
            .damaged_head
            .filter(|&i| i < self.lead_count())
            .unwrap_or_else(|| match self.current_fault {
                Some(FaultType::CableTheft) => 0,
                Some(FaultType::CableDamage) => self.connectors.last.min(self.lead_count() - 1),
                _ => self.inspection_head(),
            })
    }

    pub fn fit_new_lead(&mut self, head: usize) {
        self.failed_vehicle = None;
        self.connectors.heads[head] = LeadWear::default();
        self.connectors.revision[head] = self.connectors.revision[head].saturating_add(1);
    }

    pub fn repair_connector(&mut self, fault: FaultType) {
        if fault == FaultType::StuckConnector {
            // The customer still has to withdraw and stow this same head.
            self.connectors.retry = None;
            self.connectors.jammed = false;
        }
        if matches!(fault, FaultType::CableDamage | FaultType::CableTheft) {
            // A manual repair has already installed and invoiced the actual
            // part. Shared completion still clears the fault exactly once.
            if !self.connectors.service {
                self.fit_new_lead(self.service_head());
            }
            self.connectors.damaged_head = None;
        }
    }

    pub fn connector_price(&self) -> i32 {
        self.connector_price_for(self.inspection_head())
    }

    pub fn connector_price_for(&self, head: usize) -> i32 {
        let standard = self.lead_set().standard(head);
        let base = if standard == ConnectorStandard::Mcs {
            600
        } else if self.charger_type == ChargerType::AcLevel2 {
            55
        } else if self.rated_power_kw > 150. {
            220
        } else {
            145
        };
        base + match (standard, self.charger_type) {
            (ConnectorStandard::Nacs, ChargerType::AcLevel2) => 25,
            (ConnectorStandard::Nacs, ChargerType::DcFast) => 50,
            _ => 0,
        }
    }
}

/// Motion of a vessel relative to the connector boot, in metres.
pub trait CableMotion {
    fn travel(
        &self,
        berth: bevy::prelude::Transform,
        dc: bool,
        rated_kw: f32,
        fraction: f32,
    ) -> f32;
}
