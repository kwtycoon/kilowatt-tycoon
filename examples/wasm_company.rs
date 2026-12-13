//! Portable bindings for the full game authority. An embedding host
//! owns the compiled module, cadence, grants, storage and all connections.
#![cfg(target_arch = "wasm32")]

use kwt_company::{Company, player::PlayerSessions};
use kwt_server::{Command, Config, HZ, NetworkId};
use wasm_bindgen::prelude::*;

#[cfg(feature = "host-protocols")]
#[path = "wasm_company/protocols.rs"]
mod protocols;

#[wasm_bindgen]
pub struct GameCompany(Company, PlayerSessions);

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RepairRequest {
    charger: kwt_server::ChargerId,
    incident: u64,
    #[serde(default = "first_priority")]
    priority: u8,
    #[serde(default)]
    window: Option<(u64, u64)>,
}

const fn first_priority() -> u8 {
    1
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ReturnVisitApproval {
    charger: kwt_server::ChargerId,
    visit: kwt_company::ReturnVisit,
    #[serde(default)]
    window: Option<(u64, u64)>,
}

impl GameCompany {
    fn from_company(company: Company) -> Self {
        let players = PlayerSessions::new(&company);
        Self(company, players)
    }
}

#[wasm_bindgen]
impl GameCompany {
    #[wasm_bindgen(constructor)]
    pub fn new(configs: &str) -> Result<Self, String> {
        Self::with_id(NetworkId::default().as_str(), configs)
    }

    pub fn with_id(network_id: &str, configs: &str) -> Result<Self, String> {
        let sites: Vec<Config> = serde_json::from_str(configs).map_err(|e| e.to_string())?;
        Company::with_id(NetworkId::new(network_id)?, sites).map(Self::from_company)
    }

    /// Start on a supplied UTC second, with per-site local offsets.
    pub fn with_epoch(network_id: &str, epoch: &str, configs: &str) -> Result<Self, String> {
        let epoch = epoch.parse().map_err(|_| "invalid UTC epoch")?;
        let sites: Vec<Config> = serde_json::from_str(configs).map_err(|e| e.to_string())?;
        Company::with_epoch(NetworkId::new(network_id)?, epoch, sites).map(Self::from_company)
    }

    /// Pass Date.now() from the host. Round tick zero down to the whole
    /// second and use ticks_due to service the initial fractional second.
    pub fn live(network_id: &str, now_ms: f64, configs: &str) -> Result<Self, String> {
        let sites: Vec<Config> = serde_json::from_str(configs).map_err(|e| e.to_string())?;
        Company::live(NetworkId::new(network_id)?, unix_ms(now_ms)?, sites).map(Self::from_company)
    }

    pub fn network_id(&self) -> String {
        self.0.network().id().as_str().to_owned()
    }

    /// Optional all-site player policy. Issue the opaque token in the host
    /// after authenticating the connection. The guest owns no timer or I/O.
    pub fn join_player(&mut self, token: &str, now_ms: f64) -> Result<(), String> {
        self.1.join(token, unix_ms(now_ms)?).map_err(str::to_owned)
    }

    pub fn leave_player(&mut self, token: &str) {
        self.1.leave(token);
    }

    pub fn expire_players(&mut self, now_ms: f64) -> Result<(), String> {
        self.1.expire(unix_ms(now_ms)?);
        Ok(())
    }

    /// Send the response only to this authenticated tab. The caller still
    /// advances the simulation separately and must store the whole group.
    pub fn poll_player(
        &mut self,
        token: &str,
        now_ms: f64,
        request: &str,
    ) -> Result<String, String> {
        let input =
            serde_json::from_str(request).map_err(|e| format!("Invalid request or batch: {e}"))?;
        let reply = self.1.poll(&mut self.0, token, unix_ms(now_ms)?, input)?;
        serde_json::to_string(&reply).map_err(|e| e.to_string())
    }

    /// Private. Contains connection tokens. Save alongside checkpoint().
    pub fn player_state(&self) -> Result<String, String> {
        self.1.checkpoint(&self.0)
    }

    /// Use once on the restored company before accepting connections.
    pub fn restore_players(&mut self, saved: &str) -> Result<(), String> {
        let sessions = PlayerSessions::restore(&self.0, saved)?;
        if !self.1.is_new() {
            return Err("Cannot replace active player state".into());
        }
        self.1 = sessions;
        Ok(())
    }

    /// Read the network clock without advancing or serializing the sites.
    pub fn clock(&self) -> Result<String, String> {
        serde_json::to_string(&self.0.clock()).map_err(|e| e.to_string())
    }

    /// Remaining fixed steps as of a host Unix timestamp in milliseconds.
    pub fn ticks_due(&self, now_ms: f64) -> Result<u64, String> {
        Ok(self.0.ticks_due(unix_ms(now_ms)?))
    }

    /// Trusted host timezone update, expressed as the new absolute offset.
    /// Repeating the same offset after a retry is harmless.
    pub fn set_utc_offset(&mut self, site: u32, offset_seconds: i32) -> Result<(), String> {
        self.0.set_utc_offset(site, offset_seconds)
    }

    pub fn execute(&mut self, command: &str) -> Result<String, String> {
        serde_json::to_string(&self.0.execute_json(command)?).map_err(|e| e.to_string())
    }

    /// Only for a trusted host. Never forward arbitrary player input here.
    pub fn operate(&mut self, command: &str) -> Result<String, String> {
        let command = Command::from_json(command).map_err(|e| e.to_string())?;
        if !matches!(command, Command::Operate { .. }) {
            return Err("expected a network operation".into());
        }
        serde_json::to_string(&self.0.execute(&command)).map_err(|e| e.to_string())
    }

    /// Replace fixture traffic and schedule deterministic inputs before stepping.
    pub fn configure_scenario(&mut self, plan: &str) -> Result<(), String> {
        self.0
            .configure_scenario(serde_json::from_str(plan).map_err(|e| e.to_string())?)
    }

    /// Trusted host operation. A larger priority wins among eligible repairs.
    pub fn dispatch_repair(
        &mut self,
        charger: &str,
        incident: u64,
        priority: u8,
    ) -> Result<String, String> {
        let charger = serde_json::from_str(charger).map_err(|e| e.to_string())?;
        serde_json::to_string(&self.0.dispatch_repair(charger, incident, priority))
            .map_err(|e| e.to_string())
    }

    /// Trusted host operation. `request` is `{ charger, incident, priority?,
    /// window? }`, the window being `[from, to]` in network ticks. Without a
    /// window the visit is booked within the next day. A refusal reason is a
    /// `RepairRefusal` name.
    pub fn schedule_repair(&mut self, request: &str) -> Result<String, String> {
        let RepairRequest {
            charger,
            incident,
            priority,
            window,
        } = serde_json::from_str(request).map_err(|e| e.to_string())?;
        let outcome = self.0.schedule_repair(charger, incident, priority, window);
        serde_json::to_string(&outcome).map_err(|e| e.to_string())
    }

    /// Trusted host operation. The player's "send again" for a failed visit
    /// listed in a snapshot's `property.return_visits`. `request` is
    /// `{ charger, visit, window? }`. A refusal reason is a
    /// `RepairRefusal` name.
    pub fn approve_return_visit(&mut self, request: &str) -> Result<String, String> {
        let ReturnVisitApproval {
            charger,
            visit,
            window,
        } = serde_json::from_str(request).map_err(|e| e.to_string())?;
        let outcome = self.0.approve_return_visit(charger, visit, window);
        serde_json::to_string(&outcome).map_err(|e| e.to_string())
    }

    /// Trusted host operation. The driver drives in during the step that
    /// ends at `arrival.tick`. Fields left out are chosen by KWT, and an
    /// applied outcome's `arrival` holds the driver it sends. A refusal
    /// reason is an `ArrivalRefusal` name.
    pub fn dispatch_driver(&mut self, arrival: &str) -> Result<String, String> {
        let arrival = serde_json::from_str(arrival).map_err(|e| e.to_string())?;
        serde_json::to_string(&self.0.execute(&Command::Arrive { arrival }))
            .map_err(|e| e.to_string())
    }

    /// Trusted host operation. The fault happens in the step that ends at
    /// `fault.tick`, as a normal fault of its type. A refusal reason is a
    /// `FaultRefusal` name. A fault that cannot happen when due is reported
    /// by a `fault_skipped` transition.
    pub fn inject_fault(&mut self, fault: &str) -> Result<String, String> {
        let fault = serde_json::from_str(fault).map_err(|e| e.to_string())?;
        serde_json::to_string(&self.0.execute(&Command::Fault { fault })).map_err(|e| e.to_string())
    }

    /// Cumulative physical outcomes and accrued game operating profit.
    pub fn business_report(&self) -> Result<String, String> {
        serde_json::to_string(&self.0.business_report()).map_err(|e| e.to_string())
    }

    pub fn events_since(&self, after: u64) -> Result<String, String> {
        let batch = self
            .0
            .network()
            .events_since(after)
            .map_err(|e| e.to_string())?;
        serde_json::to_string(&batch).map_err(|e| e.to_string())
    }

    pub fn apply(&mut self, command: &str) -> Result<(), String> {
        self.0.apply_json(command)
    }

    /// Return charger identities and physical connectors, without advancing.
    pub fn equipment(&self) -> Result<String, String> {
        serde_json::to_string(&self.0.network().equipment().collect::<Vec<_>>())
            .map_err(|e| e.to_string())
    }

    /// Every charger with a fault now, without advancing.
    pub fn active_faults(&self) -> Result<String, String> {
        serde_json::to_string(&self.0.network().faults().collect::<Vec<_>>())
            .map_err(|e| e.to_string())
    }

    pub fn snapshot_since(&mut self, after: u64) -> Result<String, String> {
        self.0
            .snapshot_since(after, |_| true)
            .map(|v| v.to_string())
            .map_err(|e| e.to_string())
    }

    /// Steps without building a graphical snapshot. Supply a bounded count.
    pub fn step(&mut self, ticks: u32) -> Result<(), String> {
        if u64::from(ticks) > HZ {
            return Err("at most one simulated second per batch".into());
        }
        for _ in 0..ticks {
            self.0.step();
        }
        Ok(())
    }

    pub fn advance(&mut self, ticks: u32) -> Result<String, String> {
        self.step(ticks)?;
        Ok(self.0.snapshot_for(|_| true).to_string())
    }

    pub fn checkpoint(&mut self) -> Result<String, String> {
        self.0.checkpoint()
    }

    pub fn restore(checkpoint: &str) -> Result<Self, String> {
        Company::restore(checkpoint).map(Self::from_company)
    }
}

/// Every vehicle model KWT simulates, with the leads it takes and the
/// stops its drivers make. Needs no company.
#[wasm_bindgen]
pub fn vehicle_catalog() -> Result<String, String> {
    serde_json::to_string(&kwt_server::vehicle_catalog()).map_err(|e| e.to_string())
}

fn unix_ms(value: f64) -> Result<i64, String> {
    if value.fract() != 0. || value.abs() > 8_640_000_000_000_000. {
        return Err("expected a Unix timestamp in integer milliseconds".into());
    }
    Ok(value as i64)
}
