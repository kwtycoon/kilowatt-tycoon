//! Non-billable wear test using an isolated sample and the regular
//! mating, power and load equations. Dragging only reads the history.
use kilowatt_tycoon::components::{Charger, ConnectorStandard, LeadWear};

pub(super) struct Preview {
    history: Vec<LeadWear>,
    index: usize,
    pub kwh: u32,
    pub dragging: bool,
}

impl Preview {
    pub fn new(unit: &Charger, head: usize, maintenance: f32) -> Self {
        let mut sample = Charger {
            charger_type: unit.charger_type,
            leads: unit.leads,
            rated_power_kw: unit.rated_power_kw,
            tier: unit.tier,
            ..Default::default()
        };
        let kwh = match unit.lead_set().standard(head) {
            ConnectorStandard::Mcs => 240,
            _ if unit.charger_type == kilowatt_tycoon::components::ChargerType::AcLevel2 => 12,
            _ => 40,
        };
        let mut history = vec![LeadWear::default()];
        // With no competing loads the cabinet supplies its available kW.
        // Integrate one kWh at a time so derating affects the test itself.
        for _ in 0..160 {
            sample.mate_connector(head, maintenance);
            for _ in 0..kwh {
                sample.apply_contact_load(1., sample.get_derated_power());
            }
            let lead = sample.connectors.heads[head];
            history.push(lead);
            if lead.wear() >= 1. {
                break;
            }
            sample.connectors.engaged = None;
        }
        // Contrast a worn lead with a fresh one and vice versa.
        let index = if unit.connectors.heads[head].wear() >= LeadWear::WORN {
            0
        } else {
            history
                .iter()
                .position(|h| h.wear() >= LeadWear::URGENT)
                .unwrap_or(history.len() - 1)
        };
        Self {
            history,
            index,
            kwh,
            dragging: false,
        }
    }

    pub fn current(&self) -> LeadWear {
        self.history[self.index]
    }

    pub fn limit(&self) -> usize {
        self.history.len() - 1
    }

    pub fn fraction(&self) -> f32 {
        self.index as f32 / (self.history.len() - 1) as f32
    }

    pub fn seek(&mut self, x: f32) {
        self.index = (x.clamp(0., 1.) * (self.history.len() - 1) as f32).round() as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::components::ChargerTier;

    #[test]
    fn samples_reach_their_limit_under_all_tiers_and_care_levels_without_touching_a_live_lead() {
        use kilowatt_tycoon::resources::ChargerPadType::*;
        for model in [L2, DCFC150, MCS1000] {
            for tier in [
                ChargerTier::Value,
                ChargerTier::Standard,
                ChargerTier::Premium,
            ] {
                let mut unit = Charger {
                    charger_type: model.to_charger_type(),
                    rated_power_kw: model.power_kw(),
                    leads: Some(model.lead_set()),
                    tier,
                    ..Default::default()
                };
                unit.mate_connector(0, 10.);
                unit.apply_contact_load(4., 10.);
                let original = unit.connectors;
                let mut previous = 0;
                for budget in [0., 10., 30.] {
                    let mut test = Preview::new(&unit, 0, budget);
                    assert!(test.current().wear() >= LeadWear::URGENT);
                    test.seek(1.);
                    assert_eq!(test.current().wear(), 1.);
                    assert!(test.current().cycles > previous);
                    previous = test.current().cycles;
                    for age in 0..=previous {
                        test.seek(age as f32 / previous as f32);
                        assert_eq!(test.current().cycles, age);
                        assert_eq!(test.current().delivered_kwh, (age * test.kwh) as f64);
                    }
                    test.seek(0.);
                    assert_eq!(test.current(), LeadWear::default());
                    assert_eq!(unit.connectors, original);
                }
            }
        }
    }
}
