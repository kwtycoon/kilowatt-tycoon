//! Site decisions. No sockets or backend transaction identifiers here.
use bevy::prelude::*;

/// Optional per-visit holds for the physical bay selection and queue.
/// Hosts supply these before arrivals. Entity keys are local to this world.
#[derive(Resource, Default)]
pub struct VisitHolds(pub std::collections::BTreeMap<Entity, String>);

impl VisitHolds {
    pub fn allows(&self, charger: Entity, visit: &str) -> bool {
        self.0.get(&charger).is_none_or(|owner| owner == visit)
    }
}

#[derive(Component, Default, Debug, Clone)]
pub struct OutletControl {
    /// A confirmed start applies only to this installation and occupant.
    pub supervised: bool,
    pub permit: Option<(Entity, usize)>,
    pub ceiling_kw: Option<f32>,
    pub withdraw: bool,
}

impl OutletControl {
    pub fn admits(&self, occupant: Entity, head: Option<usize>) -> bool {
        !self.withdraw
            && (!self.supervised || head.is_some_and(|lead| self.permit == Some((occupant, lead))))
    }
    pub fn offer(&self, available: f32) -> f32 {
        self.ceiling_kw
            .map_or(available, |kw| available.min(kw.max(0.)))
    }
}

/// An outlet register never inherits previous energy from a visit.
#[derive(serde::Serialize, serde::Deserialize, Default, Debug, Clone, PartialEq)]
pub struct Register {
    pub wh: f64,
    pub opening_wh: f64,
    pub baseline_kwh: f32,
}
impl Register {
    pub fn open(&mut self, kwh: f32) {
        self.opening_wh = self.wh;
        self.baseline_kwh = kwh;
    }
    pub fn read(&mut self, kwh: f32) {
        self.wh = self
            .wh
            .max(self.opening_wh + 1000. * f64::from(kwh - self.baseline_kwh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_visit_can_cross_two_independent_meters() {
        let (mut a, mut b) = (Register::default(), Register::default());
        a.open(0.);
        a.read(12.);
        b.open(12.);
        b.read(30.);
        b.read(30.);
        assert_eq!((a.wh, b.wh), (12000., 18000.));
        b.open(0.);
        b.read(1.);
        assert_eq!((b.opening_wh, b.wh), (18000., 19000.));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PowerConstraint {
    pub kw: f32,
    pub until: Option<u64>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportSource {
    Utility,
    Operator,
}

/// Independent real-power constraints on the AC meter. Neither writer
/// can raise, clear or extend the other writer's limit.
#[derive(
    Resource, Debug, Default, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize,
)]
pub struct ImportLimit {
    pub utility: Option<PowerConstraint>,
    pub operator: Option<PowerConstraint>,
}

impl ImportLimit {
    pub fn effective_kw(self) -> Option<f32> {
        self.utility
            .into_iter()
            .chain(self.operator)
            .map(|c| c.kw)
            .reduce(f32::min)
    }

    pub fn constraint_mut(&mut self, source: ImportSource) -> &mut Option<PowerConstraint> {
        match source {
            ImportSource::Utility => &mut self.utility,
            ImportSource::Operator => &mut self.operator,
        }
    }

    /// Expiry applies before the interval starting at this completed tick.
    pub fn expiring(self, tick: u64) -> impl Iterator<Item = ImportSource> {
        [
            (ImportSource::Utility, self.utility),
            (ImportSource::Operator, self.operator),
        ]
        .into_iter()
        .filter_map(move |(source, limit)| limit?.until.filter(|&end| end <= tick).map(|_| source))
    }
}
