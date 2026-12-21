//! What a host can ask for. Built from the model table and the plug rule,
//! so a dashboard never keeps its own copy of either.
use super::{Architecture, Model, NeedRange, VehiclePort, VehicleType};
use crate::connector::{ChargerType, ConnectorStandard};
use serde::{Deserialize, Serialize};

/// One model on sale, with the leads it takes and the stops it makes.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleSpec {
    pub vehicle: VehicleType,
    pub model: String,
    /// The class's stand-in for a visit that names no model.
    pub typical: bool,
    pub battery_kwh: f32,
    pub architecture: Architecture,
    /// Onboard charger rating. Zero when the vehicle only takes DC.
    pub ac_kw: f32,
    /// Fast charging peak. Zero when the vehicle only takes AC.
    pub dc_kw: f32,
    /// The inlet it is sold with. An arrival that names the model and a
    /// connector, but no inlet, uses this one.
    pub inlet: ConnectorStandard,
    /// Leads that charge it through `inlet`, adapters included.
    pub connectors: Vec<ConnectorStandard>,
    /// Every inlet an owner of this class can fit, sold inlet first.
    pub inlets: Vec<InletSpec>,
    /// A realistic stop on each kind of charger the vehicle can use.
    pub targets: Vec<ChargeTarget>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InletSpec {
    pub inlet: ConnectorStandard,
    /// Leads that charge the vehicle through this inlet, adapters included.
    pub connectors: Vec<ConnectorStandard>,
}

/// The range a driver's stop is drawn from on one kind of charger.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChargeTarget {
    pub charger: ChargerType,
    /// Lowest and highest state of charge on arrival. The middle is the
    /// most common.
    pub arrival_soc: [f32; 2],
    /// Where the driver stops charging.
    pub target_soc: f32,
    /// Energy for the highest arrival charge.
    pub min_kwh: f32,
    /// Energy for the most common arrival charge.
    pub typical_kwh: f32,
    /// Energy for the lowest arrival charge.
    pub max_kwh: f32,
}

/// Every model in the engine, grouped by class.
pub fn catalog() -> Vec<VehicleSpec> {
    Model::every().map(VehicleSpec::of).collect()
}

impl VehicleSpec {
    pub fn of(model: &'static Model) -> Self {
        let connectors = |inlet| {
            let port = VehiclePort::of(model, Some(inlet));
            ConnectorStandard::ALL
                .into_iter()
                .filter(|&lead| port.charges_from(lead).is_some())
                .collect()
        };
        let mut inlets = vec![model.inlet];
        inlets.extend(model.kind.inlets().iter().filter(|&&i| i != model.inlet));
        Self {
            vehicle: model.kind,
            model: model.name.into(),
            typical: std::ptr::eq(Model::typical(model.kind), model),
            battery_kwh: model.battery_kwh,
            architecture: model.architecture,
            ac_kw: model.ac_kw,
            dc_kw: model.dc_kw,
            inlet: model.inlet,
            connectors: connectors(model.inlet),
            inlets: inlets
                .into_iter()
                .map(|inlet| InletSpec {
                    inlet,
                    connectors: connectors(inlet),
                })
                .collect(),
            targets: model
                .kind
                .compatible_charger_types()
                .iter()
                .map(|&charger| ChargeTarget::of(model, charger))
                .collect(),
        }
    }
}

impl ChargeTarget {
    fn of(model: &Model, charger: ChargerType) -> Self {
        let NeedRange {
            arrival_soc: [low, high],
            target_soc,
        } = model.need_range(charger);
        let kwh = |soc: f32| model.battery_kwh * (target_soc - soc);
        Self {
            charger,
            arrival_soc: [low, high],
            target_soc,
            min_kwh: kwh(high),
            typical_kwh: kwh((low + high) / 2.),
            max_kwh: kwh(low),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::charger::{Charger, LeadSet};
    use rand::SeedableRng;

    /// The catalog says a lead fits exactly when a charger with that lead
    /// would offer the car a cable.
    #[test]
    fn catalog_connectors_match_what_a_charger_plugs_in() {
        let specs = catalog();
        assert_eq!(specs.len(), Model::every().count());
        for spec in &specs {
            let model = Model::find(spec.vehicle, &spec.model).unwrap();
            assert_eq!(spec.inlets[0].inlet, model.inlet);
            assert_eq!(spec.inlets[0].connectors, spec.connectors);
            assert_eq!(spec.inlets.len(), model.kind.inlets().len());
            for fit in &spec.inlets {
                let port = VehiclePort::of(model, Some(fit.inlet));
                assert_eq!(port.inlet, fit.inlet);
                for lead in ConnectorStandard::ALL {
                    let plugs = [ChargerType::DcFast, ChargerType::AcLevel2]
                        .into_iter()
                        .any(|mode| {
                            let unit = Charger::<()> {
                                leads: Some(LeadSet::single(lead)),
                                charger_type: mode,
                                ..Default::default()
                            };
                            unit.head_for(port).is_some()
                        });
                    assert_eq!(fit.connectors.contains(&lead), plugs, "{spec:?} {lead:?}");
                }
            }
        }
        let typical: Vec<_> = specs.iter().filter(|s| s.typical).collect();
        assert!(
            typical
                .iter()
                .all(|s| Model::typical(s.vehicle).name == s.model)
        );
        // Adapters count. A CCS1 car takes a J1772 lead on AC.
        let ioniq = specs.iter().find(|s| s.model == "Hyundai Ioniq 6").unwrap();
        assert_eq!(
            ioniq.connectors,
            [ConnectorStandard::J1772, ConnectorStandard::Ccs1]
        );
    }

    #[test]
    fn targets_bound_the_stops_drivers_make() {
        let mut rng = rand_chacha::ChaCha12Rng::seed_from_u64(7);
        for spec in catalog() {
            let model = Model::find(spec.vehicle, &spec.model).unwrap();
            let modes = model.kind.compatible_charger_types();
            assert_eq!(spec.targets.len(), modes.len());
            for target in &spec.targets {
                assert!(target.min_kwh < target.typical_kwh && target.typical_kwh < target.max_kwh);
                for _ in 0..200 {
                    let need = model.need(target.charger, &mut rng);
                    assert!((target.min_kwh..=target.max_kwh).contains(&need.kwh));
                }
            }
        }
    }
}
