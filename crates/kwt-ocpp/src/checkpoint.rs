//! Adapter state is versioned independently of the simulation checkpoint.
use super::*;

#[derive(Serialize)]
struct Save<'a> {
    format: u32,
    station: &'a Station,
}
#[derive(Deserialize)]
struct Load {
    format: u32,
    station: Station,
}

impl Station {
    pub const CHECKPOINT_VERSION: u32 = 3;
    fn check(&self, network: &Network) -> Result<(), String> {
        self.clock.check(network)?;
        if !self.link.host_requests.is_empty() {
            return Err("drain device requests before checkpointing".into());
        }
        let outlet = network.outlet(self.charger());
        if self.retired && outlet.is_none() {
            return Ok(());
        }
        let outlet = outlet.ok_or("unknown charger")?;
        if outlet.equipment() != self.equipment
            || outlet.status != self.status
            || outlet.controller_powered() != self.powered()
            || outlet.offline != self.link.lost
            || !self.powered() && self.link.registration != Registration::Unregistered
            || outlet.active_fault != self.fault
            || outlet.hardware != self.hardware
            || outlet.wh != self.meter_wh
            || outlet.contact.as_ref().map(|c| c.attempt) != self.plug.as_ref().map(|p| p.attempt)
            || outlet.reservation != self.reservation
            || outlet.constraints.get("ocpp").map(|limit| limit.kw) != self.applied
        {
            return Err("station does not match simulation".into());
        }
        for (n, tx) in &self.transactions {
            if tx.attempt.charger() != self.charger()
                || tx.attempt.number != *n
                || tx.confirmed && self.version == Version::V16 && tx.central_id.is_none()
                || !tx.ended
                    && !outlet
                        .contact
                        .as_ref()
                        .is_some_and(|c| c.attempt == tx.attempt && c.session == tx.session)
            {
                return Err("inconsistent transaction mapping".into());
            }
        }
        Ok(())
    }
    pub fn checkpoint(&self, network: &Network) -> Result<String, String> {
        self.check(network)?;
        serde_json::to_string(&Save {
            format: Self::CHECKPOINT_VERSION,
            station: self,
        })
        .map_err(|e| e.to_string())
    }
    pub fn restore(network: &Network, saved: &str) -> Result<Self, String> {
        let load: Load =
            serde_json::from_str(saved).map_err(|e| format!("OCPP checkpoint: {e}"))?;
        if load.format != Self::CHECKPOINT_VERSION {
            return Err(format!(
                "unsupported OCPP checkpoint version {} (expected {})",
                load.format,
                Self::CHECKPOINT_VERSION
            ));
        }
        load.station.check(network)?;
        let mut station = load.station;
        station.read_limits(network);
        Ok(station)
    }
}
