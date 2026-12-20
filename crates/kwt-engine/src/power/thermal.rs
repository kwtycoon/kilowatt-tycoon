//! Phase loading and transformer protection run after customer delivery.
//! Use the frozen input flow even if the last visit has already closed.
use super::{Phase, PhaseLoads, Transformer, VoltageState};
use crate::{
    charger::{Charger, ChargerType},
    dispatch::{Service, position},
    site::{BelongsToSite, SiteId},
};
use bevy::prelude::*;
#[derive(Event, Message, Debug, Clone)]
pub struct TransformerWarningEvent {
    pub temperature: f32,
    pub is_critical: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverloadSeverity {
    Warning,
    Critical,
}

pub struct ThermalStep<'a> {
    pub site: SiteId,
    pub service: Service<'a>,
    pub closed: bool,
    pub seconds: f32,
    pub ambient_c: f32,
    pub shed_load: bool,
}

pub struct ThermalResult {
    pub throttle: f32,
    pub warning: Option<TransformerWarningEvent>,
}

impl ThermalStep<'_> {
    /// Clear loads at closing but leave the last operating temperature and
    /// throttle intact. An incident always overrides optional load shedding.
    pub fn apply<O: Send + Sync + 'static>(
        &self,
        phase_loads: &mut PhaseLoads,
        voltage: &mut VoltageState,
        chargers: &Query<(&Charger<O>, &BelongsToSite)>,
        transformers: &mut Query<&mut Transformer>,
    ) -> Option<ThermalResult> {
        phase_loads.reset();
        if self.closed {
            for mut bank in transformers.iter_mut() {
                if bank.site_id == self.site {
                    bank.current_load_kva = 0.;
                }
            }
            return None;
        }
        let mut dc_load_kva = 0.;

        // Match dispatch's physical order so phase loads and temperature
        // are reproducible even if the restored ECS iterates differently.
        let mut loads: Vec<_> = chargers
            .iter()
            .filter(|(_, owner)| owner.site_id == self.site)
            .map(|(c, _)| (position(&c.id, c.grid_position), c))
            .collect();
        loads.sort_by_key(|(key, _)| *key);
        for (_, charger) in loads {
            // A final partial session may have closed its meter by this point.
            let apparent_power_kva = if charger.flow.settled {
                charger.flow.input_kva
            } else {
                charger.input_kva(charger.current_power_kw)
            };
            if charger.charger_type == ChargerType::DcFast {
                dc_load_kva += apparent_power_kva;
            } else {
                phase_loads.add_load(charger.phase, apparent_power_kva);
            }
        }
        for phase in [Phase::A, Phase::B, Phase::C] {
            phase_loads.add_load(phase, dc_load_kva / 3.);
        }

        let total_load_kva = phase_loads.total_load();

        let total_site_kva = self.service.grid.total_transformer_capacity();
        // Track hottest transformer for warning events (only fire one warning per site)
        let mut hottest_temp: f32 = 0.0;
        let mut any_warning = false;
        let mut any_critical = false;

        // Protection stays open even after the damaged unit leaves the grid.
        let mut outage = self.service.grid.transformer_outage();

        // Update each transformer at this site with its proportional load (in kVA)
        for mut transformer in transformers.iter_mut() {
            // Only process transformers belonging to this site
            if transformer.site_id != self.site {
                continue;
            }

            // Burning or destroyed transformers are out of service until replaced.
            if transformer.on_fire || transformer.destroyed {
                transformer.current_load_kva = 0.0;
                outage = true;
                continue;
            }

            // Update ambient temperature based on site climate
            transformer.ambient_temp_c = self.ambient_c;

            // Proportional load distribution: load = total_load * (this_kva / total_kva)
            let load_share = if total_site_kva > 0.0 {
                dc_load_kva * (transformer.rating_kva / total_site_kva)
            } else {
                0.0
            };
            transformer.current_load_kva = load_share;

            transformer.update_temperature(self.seconds);
            transformer.update_visual_tier();

            // Track hottest transformer
            if transformer.current_temp_c > hottest_temp {
                hottest_temp = transformer.current_temp_c;
            }

            // Check for warnings on this transformer
            if transformer.is_critical() {
                any_critical = true;
            } else if transformer.is_warning() {
                any_warning = true;
            }
        }

        let throttle = if outage {
            0.
        } else if !self.shed_load {
            1.
        } else if hottest_temp >= 90. {
            0.25
        } else if hottest_temp >= 75. {
            1.0 - 0.5 * ((hottest_temp - 75.0) / 15.0)
        } else {
            1.
        };
        let warning = (any_critical || any_warning).then_some(TransformerWarningEvent {
            temperature: hottest_temp,
            is_critical: any_critical,
        });
        // Calculate voltage sag based on load vs capacity (using kVA)
        let capacity = self.service.effective_capacity_kva();
        if outage {
            voltage.current_voltage_pct = 0.;
        } else if capacity > 0.0 {
            let load_ratio = total_load_kva / capacity;
            // Simple voltage sag model: voltage drops under heavy load
            let voltage_pct = (100.0 - load_ratio * 10.0).clamp(75.0, 100.0);
            voltage.current_voltage_pct = voltage_pct;
        }

        Some(ThermalResult { throttle, warning })
    }
}

#[derive(Debug, Default)]
pub struct OverloadUpdate {
    pub warning: Option<OverloadSeverity>,
    pub progress: f32,
    pub ignited: bool,
}

impl Transformer {
    /// Extinguishing a bank leaves it out of service until it is replaced.
    pub fn extinguish(&mut self) {
        self.on_fire = false;
        self.destroyed = true;
        self.firetruck_dispatched = false;
        self.current_temp_c = self.ambient_temp_c + 10.;
        self.overload_seconds = 0.;
    }

    /// Emit each threshold crossing and ignition once. The host handles
    /// emergency dispatch and any financial consequences.
    pub fn advance_overload(&mut self, seconds: f32) -> OverloadUpdate {
        if self.on_fire || self.destroyed {
            return OverloadUpdate::default();
        }
        // Fire risk is temperature-driven, not load-threshold-driven.
        // Sustained high utilization (even within rated capacity) heats the
        // transformer over time. Once it crosses the critical temperature
        // threshold (90 C), the fire countdown starts ticking — and the
        // more excess load being pulled, the faster it accelerates.
        if self.is_critical() {
            self.overload_seconds += seconds * self.excess_pull_factor();
        } else {
            // Cool down when temperature drops below critical.
            // Warning zone cools slowly; normal zone cools faster.
            let cooldown_rate = if self.is_warning() { 1.0 } else { 2.0 };
            self.overload_seconds = (self.overload_seconds - seconds * cooldown_rate).max(0.0);
            if self.overload_seconds <= 0.0 {
                self.last_warning_level = 0;
            }
        }

        let overload_pct = self.overload_progress();

        let warning = if overload_pct >= 0.67 && self.last_warning_level < 2 {
            self.last_warning_level = 2;
            Some(OverloadSeverity::Critical)
        } else if overload_pct >= 0.33 && self.last_warning_level < 1 {
            self.last_warning_level = 1;
            Some(OverloadSeverity::Warning)
        } else {
            None
        };
        let ignited = self.overload_seconds >= Self::FIRE_IGNITION_OVERLOAD_SECONDS;
        if ignited {
            self.on_fire = true;
            self.firetruck_dispatched = false;
            self.overload_seconds = Self::FIRE_IGNITION_OVERLOAD_SECONDS;
            self.last_warning_level = 0;
        }
        OverloadUpdate {
            warning,
            progress: overload_pct,
            ignited,
        }
    }
}
