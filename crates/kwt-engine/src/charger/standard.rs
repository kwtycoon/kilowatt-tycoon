//! The cabinet limits power. Its installed leads determine which inlets fit.
//! Keep the original seven wear slots so a saved contact keeps its identity.
use super::Charger;
#[cfg(test)]
use super::ChargerType;
pub use crate::connector::{ConnectorStandard, LeadSet};
use crate::driver::{VehiclePort, VehicleType};

impl<O> Charger<O> {
    pub fn lead_set(&self) -> LeadSet {
        self.leads
            .unwrap_or_else(|| LeadSet::factory(self.charger_type, self.rated_power_kw))
    }

    /// Prefer an already mated cable, otherwise let the physical controller
    /// choose the nearer side when both are equivalent.
    pub fn head_for(&self, port: VehiclePort) -> Option<usize> {
        let leads = self.lead_set();
        let index = leads.matching(port, self.charger_type)?;
        Some(if leads.mixed() {
            index
        } else {
            self.connectors.engaged.unwrap_or(index)
        })
    }

    pub fn accepts_vehicle(&self, vehicle: VehicleType) -> bool {
        self.lead_set().accepts(vehicle, self.charger_type)
    }
}

#[cfg(test)]
mod tests {
    use super::{ChargerType::*, ConnectorStandard::*, LeadSet, VehicleType::*};
    use crate::grid::ChargerPadType;
    type Charger = super::Charger<()>;

    #[test]
    fn saved_leads_keep_the_installed_head_count_and_wear() {
        for pad in [
            ChargerPadType::L2,
            ChargerPadType::DCFC50,
            ChargerPadType::DCFC100,
            ChargerPadType::DCFC150,
            ChargerPadType::DCFC350,
        ] {
            let mut unit = Charger {
                leads: Some(pad.lead_set()),
                charger_type: pad.to_charger_type(),
                rated_power_kw: pad.power_kw(),
                ..Default::default()
            };
            let head = pad.lead_set().count() - 1;
            unit.connectors.heads[head].cycles = 17;
            let data = serde_json::to_value(&unit).unwrap();
            assert_eq!(
                data["connector_type"],
                serde_json::to_value(pad.lead_set()).unwrap()
            );
            assert!(data["connectors"]["heads"][head].get("cooling").is_none());
            let loaded: Charger = serde_json::from_value(data).unwrap();
            assert_eq!(loaded.lead_set(), pad.lead_set());
            assert_eq!(loaded.connectors.heads[head].cycles, 17);
        }
    }

    #[test]
    fn one_inlet_per_visit_and_a_shared_power_limit() {
        use crate::driver::{Driver, VehiclePort};
        let mut dispenser = Charger {
            leads: Some(LeadSet::dual(Ccs1, Nacs)),
            rated_power_kw: 350.,
            ..Default::default()
        };
        let mut car = Driver {
            vehicle_type: Sedan,
            inlet: Some(Nacs),
            ..Default::default()
        };
        assert_eq!(dispenser.head_for(car.port()), Some(1));
        assert_eq!(car.requested_kw(&dispenser), 233.);
        assert!(!ChargerPadType::L2.accepts_port(car.port()));
        assert!(ChargerPadType::L2Nacs.accepts_port(car.port()));
        assert!(!ChargerPadType::DCFC350.accepts_port(car.port()));
        dispenser.mate_connector(1, 10.);
        dispenser.mate_connector(0, 10.);
        assert_eq!(dispenser.connectors.engaged, Some(1));
        car.inlet = Some(Ccs1);
        assert_eq!(dispenser.head_for(car.port()), Some(0));
        assert!(ChargerPadType::L2.accepts_port(car.port()));
        assert!(!ChargerPadType::L2Nacs.accepts_port(car.port()));
        for (kind, limit) in [
            (Semi, 180.),
            (HaulTruck, 350.),
            (WheelLoader, 165.),
            (Excavator, 250.),
            (Bulldozer, 120.),
        ] {
            let mcs = VehiclePort::new(kind, Some(Mcs));
            assert_eq!(mcs.max_kw(DcFast), limit);
            // The machine sets its power, whichever connector it carries.
            assert_eq!(VehiclePort::from(kind).max_kw(DcFast), limit);
            assert!(!ChargerPadType::DCFC350.accepts_port(mcs));
            assert!(!ChargerPadType::MCS1000.accepts_port(kind.into()));
        }
    }

    #[test]
    fn physical_fit_and_supply_are_both_required() {
        assert!(J1772.fits(Ccs1) && !Ccs1.fits(J1772));
        assert!(!Mcs.fits(Ccs1) && !Nacs.fits(Ccs1));
        assert!(LeadSet::single(Nacs).accepts(Sedan, AcLevel2));
        assert!(LeadSet::single(Nacs).accepts(Sedan, DcFast));
        assert_eq!(Sedan.inlet_for(J1772), Some(Ccs1));
        assert_eq!(Scooter.inlet_for(J1772), Some(J1772));
        assert_eq!(HaulTruck.inlet_for(Mcs), Some(Mcs));
        assert_eq!(HaulTruck.inlet_for(Ccs1), Some(Ccs1));
        assert!(!LeadSet::single(J1772).accepts(Semi, AcLevel2));
        assert!(!LeadSet::single(J1772).accepts(Sedan, DcFast));
        assert!(!LeadSet::single(Ccs1).accepts(Sedan, AcLevel2));
        let mcs = ChargerPadType::MCS1000;
        for vehicle in [HaulTruck, WheelLoader, Excavator, Bulldozer, Semi] {
            assert!(mcs.accepts_vehicle(vehicle));
            assert!(ChargerPadType::DCFC350.accepts_vehicle(vehicle));
        }
        for vehicle in [Sedan, Scooter, Bus, Speedboat, CamperVan] {
            assert!(!mcs.accepts_vehicle(vehicle));
        }
        assert_eq!(LeadSet::factory(DcFast, 1000.).a, Ccs1);
    }
}
