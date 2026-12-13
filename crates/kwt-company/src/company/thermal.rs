//! The host advances overload protection on every lot after the physical
//! load sample. The shared game models automatic suppression in host ticks.
//! No client animation or arrival of a truck can complete this work.
use super::*;

const SUPPRESSION_TICKS: u64 = FIRE_SUPPRESSION_SECONDS as u64 * HZ;

#[derive(Serialize, Deserialize)]
pub(super) struct Response {
    site: u32,
    pad: (i32, i32),
    until: u64,
}

impl Company {
    pub(super) fn advance_transformers(&mut self) {
        let tick = self.network.tick;
        let state = &mut self.campaign;
        let mut incidents = Vec::new();
        for (&id, station) in &mut self.network.sites {
            let mut failed = Vec::new();
            for index in 0..station.site().grid.transformers.len() {
                let Some(entity) = station.site().grid.transformers[index].entity else {
                    continue;
                };
                let Some(mut bank) = station.world_mut().get_mut::<Transformer>(entity) else {
                    continue;
                };
                if bank.on_fire {
                    if state
                        .fire_responses
                        .iter()
                        .any(|r| r.site == id && r.pad == bank.grid_pos && r.until == tick)
                    {
                        bank.extinguish();
                    }
                } else if bank.advance_overload(1. / HZ as f32).ignited {
                    bank.firetruck_dispatched = true;
                    failed.push(bank.grid_pos);
                    state.fire_responses.push(Response {
                        site: id,
                        pad: bank.grid_pos,
                        until: tick + SUPPRESSION_TICKS,
                    });
                    state.game.record_transformer_fire();
                }
            }
            if !failed.is_empty() {
                let mut physical = station.world_mut().resource_mut::<StationSite>();
                let lot = state.sites.get_site_mut(SiteId(id)).unwrap();
                for &pad in &failed {
                    physical.grid.record_transformer_failure(pad);
                    lot.grid.record_transformer_failure(pad);
                }
                incidents.push((id, failed));
            }
        }
        state.fire_responses.retain(|r| r.until > tick);
        for (id, failed) in incidents {
            self.record_fire(id, failed);
        }
    }

    // A checkpoint must never strand a burning transformer or let a timer
    // act on a different bank after a refit.
    pub(super) fn validate_fire_responses(&self) -> Result<(), String> {
        let mut burning = std::collections::BTreeSet::new();
        for (&id, station) in &self.network.sites {
            for pad in &station.site().grid.transformers {
                if let Some(bank) = pad
                    .entity
                    .and_then(|e| station.world().get::<Transformer>(e))
                    && bank.on_fire
                {
                    if !station.site().grid.transformer_outage()
                        || bank.destroyed
                        || bank.grid_pos != pad.pos
                    {
                        return Err("invalid burning transformer".into());
                    }
                    burning.insert((id, bank.grid_pos));
                }
            }
        }
        for r in &self.campaign.fire_responses {
            if !(1..=SUPPRESSION_TICKS).contains(&r.until.saturating_sub(self.network.tick))
                || !burning.remove(&(r.site, r.pad))
            {
                return Err("invalid fire response".into());
            }
        }
        if !burning.is_empty() {
            return Err("missing fire response".into());
        }
        Ok(())
    }
}
