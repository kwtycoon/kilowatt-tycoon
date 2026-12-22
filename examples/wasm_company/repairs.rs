//! Trusted technician requests, shared by the browser and WASI guests.
use kwt_company::{
    Company, ReturnVisit,
    server::{ChargerId, CommandOutcome},
};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepairRequest {
    charger: ChargerId,
    incident: u64,
    #[serde(default = "first_priority")]
    priority: u8,
    #[serde(default)]
    window: Option<(u64, u64)>,
}

const fn first_priority() -> u8 {
    1
}

impl RepairRequest {
    pub fn schedule(self, company: &mut Company) -> CommandOutcome {
        company.schedule_repair(self.charger, self.incident, self.priority, self.window)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReturnVisitApproval {
    pub charger: ChargerId,
    pub visit: ReturnVisit,
    #[serde(default)]
    pub window: Option<(u64, u64)>,
}

impl ReturnVisitApproval {
    pub fn approve(self, company: &mut Company) -> CommandOutcome {
        company.approve_return_visit(self.charger, self.visit, self.window)
    }
}
