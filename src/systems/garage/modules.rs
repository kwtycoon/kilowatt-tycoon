//! The rack on the work order is a snapshot of the same drawers that
//! serve customers. Accepted changes go back to the live charger in Desk.
use super::*;
use crate::components::{MODULES, PowerModule, PowerRack, RackSpec};

// Older morning handovers had a single power_only switch. Preserve the
// original completion rules for these tickets when they are resumed.
fn read_task<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ServiceTask, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Task(ServiceTask),
        PowerOnly(bool),
    }
    Ok(match Saved::deserialize(d)? {
        Saved::Task(task) => task,
        Saved::PowerOnly(true) => ServiceTask::Power,
        Saved::PowerOnly(false) => ServiceTask::Cable,
    })
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct RackJob {
    pub spec: RackSpec,
    pub rack: PowerRack,
    pub drawer: Option<usize>,
    #[serde(default)]
    pub filter_out: bool,
    #[serde(default)]
    pub filter_checked: bool,
    #[serde(default)]
    pub filter_cleaned: bool,
    #[serde(default)]
    pub filter_replaced: bool,
    #[serde(default)]
    original_filter: u32,
    /// Access to the same module branches from the distribution side.
    #[serde(default)]
    pub rear_open: bool,
    #[serde(default)]
    pub guard_up: bool,
    pub inspected: [bool; MODULES],
    pub purchased: [bool; MODULES],
    #[serde(default, alias = "power_only", deserialize_with = "read_task")]
    pub task: ServiceTask,
    /// Capture the actual condition before the first cleaning gesture.
    /// The opening quote may precede the last customer's departure.
    #[serde(default)]
    pub initial_airflow: Option<f32>,
    original: [u32; MODULES],
}

impl RackJob {
    pub(super) fn new(c: &Charger, head: usize) -> Self {
        let spec = c.rack_spec();
        Self {
            spec,
            rack: c.rack,
            original_filter: c.rack.filter.revision,
            task: c.service_task(head),
            original: c.rack.modules.map(|m| m.revision),
            ..Default::default()
        }
    }

    pub fn airflow_change(self) -> String {
        let current = (self.rack.airflow() * 100.).round();
        let before = self.initial_airflow.map(|n| (n * 100.).round());
        if let Some(prior) = before.filter(|v| *v != current) {
            format!("{prior:.0}% → {current:.0}%")
        } else {
            format!("{current:.0}%")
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

    // Heat and dust change with use. A newer physical assembly, however,
    // invalidates the ticket before the next gesture can be accepted.
    #[cfg(feature = "graphics")]
    pub(super) fn same_hardware(&self, c: &Charger) -> bool {
        self.rack.filter.revision == c.rack.filter.revision
            && self.rack.modules.map(|m| m.revision) == c.rack.modules.map(|m| m.revision)
    }

    #[cfg(feature = "graphics")]
    pub(super) fn valid(self, c: &Charger) -> bool {
        // Legacy held jobs predate the rack and carry no drawer charges.
        if self == Self::default() {
            return c.rack == PowerRack::default();
        }
        let n = self.spec.count;
        let mut original = self.spec;
        // Old AC holds recorded the generic tier efficiency on a through path.
        if n == 0 && original.efficiency == c.tier.efficiency() {
            original.efficiency = 1.;
        }
        original == c.rack_spec()
            && self.rack == c.rack
            && (self.task == ServiceTask::Cable || n > 0 && c.current_fault.is_none())
            && self
                .initial_airflow
                .is_none_or(|a| self.filter_checked && (0.0..=1.).contains(&a))
            && self.drawer.is_none_or(|i| i < n && self.inspected[i])
            && (!self.filter_out || self.filter_checked && self.drawer.is_none())
            && (!self.filter_checked || n > 0)
            && (!self.filter_cleaned || self.filter_checked)
            && (!self.filter_replaced || self.filter_cleaned)
            && self
                .original_filter
                .checked_add(u32::from(self.filter_replaced))
                == Some(self.rack.filter.revision)
            && (!self.rear_open || n > 0 && self.drawer.is_none() && !self.filter_out)
            && (!self.guard_up || self.rear_open)
            && (0..MODULES).all(|i| {
                (i < n || !self.inspected[i])
                    && (!self.purchased[i] || self.inspected[i])
                    && self.original[i].checked_add(u32::from(self.purchased[i]))
                        == Some(self.rack.modules[i].revision)
            })
    }

    pub(super) fn filter(&mut self) -> Result<&'static str, &'static str> {
        if self.spec.count == 0 {
            return Err("No cooling tray on this charger.");
        }
        if self.drawer.is_some() {
            return Err("Stow the power drawer to clear the cooling tray.");
        }
        self.initial_airflow.get_or_insert(self.rack.airflow());
        self.filter_out = !self.filter_out;
        self.filter_checked = true;
        Ok(if self.filter_out {
            "Filter extended. Tap the dusty pleats or swipe across them."
        } else {
            "Cooling tray seated."
        })
    }

    pub(super) fn knock_filter(&mut self, section: usize) -> Result<&'static str, &'static str> {
        if !self.filter_out {
            return Err("Pull out the filter first.");
        }
        if !self.rack.filter.knock(section) {
            return Err("No loose dust on that section.");
        }
        self.filter_cleaned = true;
        Ok(if self.rack.filter.dirtiest().is_some() {
            "Dust released. Tap a dark section to clear more."
        } else {
            "No more loose dust. Slide the filter home."
        })
    }

    pub(super) fn clean_filter(&mut self) -> Result<&'static str, &'static str> {
        if !self.filter_out {
            return Err("Pull out the filter first.");
        }
        let f = &mut self.rack.filter;
        if f.dirtiest().is_none() {
            return Err("No loose dust left.");
        }
        f.sweep();
        self.filter_cleaned = true;
        Ok("Loose dust cleared. Only the embedded layer remains.")
    }

    pub(super) fn replace_filter(&mut self, funds: f32) -> Result<f32, &'static str> {
        if !self.filter_out {
            return Err("Pull out the filter first.");
        }
        if self.filter_replaced || self.rack.filter.loading() == 0. {
            return Err("This filter is already fresh.");
        }
        let cost = self.spec.filter_price();
        if !funds.is_finite() || funds < cost {
            return Err(if self.rack.filter.dirtiest().is_some() {
                "Not enough cash. Knock the dust off for free."
            } else {
                "Not enough cash. You can reuse this element."
            });
        }
        let revision = self
            .original_filter
            .checked_add(1)
            .ok_or("No filter available.")?;
        self.rack.filter = crate::components::AirFilter {
            revision,
            ..Default::default()
        };
        self.filter_replaced = true;
        self.filter_cleaned = true;
        Ok(cost)
    }

    pub(super) fn slide(&mut self, index: usize) -> Result<&'static str, &'static str> {
        if self.filter_out {
            return Err("Stow the cooling tray first.");
        }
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
        if index >= self.spec.count {
            return Err("This cabinet has no such module.");
        }
        if self.rear_open {
            if !self.guard_up {
                return Err("Lift the branch guard first.");
            }
        } else if self.drawer != Some(index) {
            return Err("Pull that drawer first.");
        }
        let m = &mut self.rack.modules[index];
        if m.tripped {
            if m.heat > 0.8 {
                return Err("Still hot. Allow it to cool or replace the module.");
            }
            self.inspected[index] = true;
            m.tripped = false;
            m.isolated = false;
            Ok(if m.worn() {
                "Reset accepted. Worn components still limit output."
            } else {
                "Reset accepted. Module available for startup."
            })
        } else {
            self.inspected[index] = true;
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
            || match self.power.task {
                ServiceTask::Cable => false,
                ServiceTask::Filter => {
                    self.power.filter_checked
                        && (self.power.filter_cleaned
                            || self.power.rack.filter.dirtiest().is_none())
                }
                ServiceTask::Power => {
                    self.power.inspected.contains(&true)
                        || self.power.filter_cleaned
                        || self.power.filter_checked
                            && self.power.rack.filter_due()
                            && self.power.rack.filter.dirtiest().is_none()
                }
            }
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
