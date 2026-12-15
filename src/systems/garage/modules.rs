//! The rack on the work order is a snapshot of the same drawers that
//! serve customers. Accepted changes go back to the live charger in Desk.
use super::*;
use crate::components::{MODULES, PowerModule, PowerRack, RackSpec};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct RackJob {
    pub spec: RackSpec,
    pub rack: PowerRack,
    pub drawer: Option<usize>,
    pub inspected: [bool; MODULES],
    pub purchased: [bool; MODULES],
    pub power_only: bool,
    original: [u32; MODULES],
}

impl RackJob {
    pub(super) fn new(c: &Charger) -> Self {
        let spec = c.rack_spec();
        Self {
            spec,
            rack: c.rack,
            power_only: c.current_fault.is_none() && c.rack.degraded(spec.count),
            original: c.rack.modules.map(|m| m.revision),
            ..Default::default()
        }
    }

    pub fn available_kw(self) -> f32 {
        self.spec.convert(self.rack).capacity_kw
    }

    pub fn next_drawer(self) -> Option<usize> {
        let mut slots = 0..self.spec.count;
        let all_out = self.rack.online(self.spec.count) == 0;
        slots
            .clone()
            .find(|&i| {
                let m = self.rack.modules[i];
                !m.online() && (all_out || !self.inspected[i])
            })
            .or_else(|| slots.find(|&i| !self.inspected[i] && self.rack.modules[i].worn()))
    }

    pub(super) fn valid(self, c: &Charger) -> bool {
        // Legacy held jobs predate the rack and carry no drawer charges.
        if self == Self::default() {
            return c.rack == PowerRack::default();
        }
        let n = self.spec.count;
        self.spec == c.rack_spec()
            && self.rack == c.rack
            && (!self.power_only || n > 0 && c.current_fault.is_none())
            && self.drawer.is_none_or(|i| i < n && self.inspected[i])
            && (0..MODULES).all(|i| {
                (i < n || !self.inspected[i])
                    && (!self.purchased[i] || self.inspected[i])
                    && self.original[i].checked_add(u32::from(self.purchased[i]))
                        == Some(self.rack.modules[i].revision)
            })
    }

    pub(super) fn slide(&mut self, index: usize) -> Result<&'static str, &'static str> {
        if index >= self.spec.count {
            return Err("No drawer here.");
        }
        match self.drawer {
            Some(i) if i != index => Err("Stow the open drawer first."),
            Some(_) => {
                self.drawer = None;
                Ok("Drawer locked back into the rack.")
            }
            None => {
                self.inspected[index] = true;
                self.drawer = Some(index);
                Ok("Drawer extended. The part can be inspected on its rails.")
            }
        }
    }

    pub fn switching(self, index: usize) -> &'static str {
        let m = self.rack.modules[index];
        if m.tripped {
            "Reset module"
        } else if m.isolated {
            "Enable module"
        } else {
            "Put on standby"
        }
    }

    pub(super) fn toggle(&mut self, index: usize) -> Result<&'static str, &'static str> {
        if self.drawer != Some(index) {
            return Err("Pull that drawer first.");
        }
        let m = &mut self.rack.modules[index];
        if m.tripped {
            if m.heat > 0.8 {
                return Err("Still hot. Allow it to cool or replace the module.");
            }
            m.tripped = false;
            m.isolated = false;
            Ok(if m.worn() {
                "Reset accepted. Worn components still limit output."
            } else {
                "Reset accepted. Module available for startup."
            })
        } else {
            m.isolated = !m.isolated;
            Ok(if m.isolated {
                "On standby. Its share of capacity is unavailable."
            } else {
                "Module enabled for the next startup."
            })
        }
    }

    pub(super) fn replace(&mut self, index: usize, funds: f32) -> Result<f32, &'static str> {
        if self.drawer != Some(index) {
            return Err("Pull that drawer first.");
        }
        if self.purchased[index] {
            return Err("This drawer already has a new module.");
        }
        let price = self.spec.module_price();
        if !funds.is_finite() || funds < price {
            return Err("Insufficient cash. You can still return this drawer.");
        }
        self.rack.modules[index] = PowerModule {
            revision: self.original[index]
                .checked_add(1)
                .ok_or("No spare available.")?,
            ..Default::default()
        };
        self.purchased[index] = true;
        Ok(price)
    }
}

impl Work {
    pub fn serviced(&self) -> bool {
        self.slots[self.quote.target].assembly == Assembly::Replacement
            || self.power.power_only && self.power.inspected.contains(&true)
    }
}

impl Work {
    pub fn test_summary(&self) -> String {
        if let Some(pulse) = self.pulse {
            if pulse.peak_kw < 0.01 {
                return "No load measured. Check available site power.".into();
            }
            let note = if pulse.peak_kw + 0.1 < pulse.target_kw {
                "Site limited"
            } else if self.power.rack.degraded(self.power.spec.count) {
                "Reduced rack capacity"
            } else {
                "Full output"
            };
            return format!(
                "{note}   ·   {:.1} of {:.1} kW",
                pulse.peak_kw, pulse.target_kw
            );
        }
        match self.test {
            Test::Loaded => "Bench check complete. No power drawn.".into(),
            Test::Startup => "Startup passed. Output under load is untested.".into(),
            _ => self.facts.into(),
        }
    }
}
