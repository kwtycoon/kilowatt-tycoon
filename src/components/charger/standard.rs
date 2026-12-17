//! The cabinet limits power. Its installed leads determine which inlets fit.
//! Keep the original seven wear slots so a saved contact keeps its identity.
use super::{CONTACT_NAMES, CONTACTS, Charger, ChargerType};
use crate::components::{VehiclePort, VehicleType};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum ConnectorStandard {
    J1772,
    Ccs1,
    Nacs,
    Mcs,
}

impl ConnectorStandard {
    pub const fn name(self) -> &'static str {
        match self {
            Self::J1772 => "J1772",
            Self::Ccs1 => "CCS1",
            Self::Nacs => "NACS",
            Self::Mcs => "MCS",
        }
    }

    pub const fn positions(self) -> usize {
        match self {
            Self::J1772 | Self::Nacs => 5,
            Self::Ccs1 | Self::Mcs => 7,
        }
    }

    pub const fn terminals(self) -> std::ops::Range<usize> {
        match self {
            Self::Ccs1 => 2..7,
            _ => 0..self.positions(),
        }
    }

    pub const fn labels(self, dc: bool) -> [&'static str; 7] {
        match self {
            Self::Mcs => ["PHY1", "PHY2", "PE", "ID", "CE", "DC−", "DC+"],
            Self::Nacs if dc => ["DC+", "DC−", "PE", "CP", "PP", "", ""],
            Self::Nacs => ["L1", "L2/N", "PE", "CP", "PP", "", ""],
            Self::Ccs1 | Self::J1772 => CONTACTS,
        }
    }

    pub const fn descriptions(self, dc: bool) -> [&'static str; 7] {
        match self {
            Self::Mcs => [
                "Ethernet +",
                "Ethernet −",
                "Protective earth",
                "Insertion detection",
                "Charge enable",
                "DC negative",
                "DC positive",
            ],
            Self::Nacs => [
                if dc { "DC positive" } else { "Line 1" },
                if dc {
                    "DC negative"
                } else {
                    "Line 2 / neutral"
                },
                "Protective earth",
                "Control pilot",
                "Proximity pilot",
                "",
                "",
            ],
            Self::Ccs1 | Self::J1772 => CONTACT_NAMES,
        }
    }

    pub const fn power_pair(self) -> usize {
        match self {
            Self::J1772 | Self::Nacs => 0,
            Self::Ccs1 | Self::Mcs => 5,
        }
    }

    pub const fn supports(self, mode: ChargerType) -> bool {
        match self {
            Self::J1772 => matches!(mode, ChargerType::AcLevel2),
            Self::Ccs1 | Self::Mcs => matches!(mode, ChargerType::DcFast),
            Self::Nacs => true,
        }
    }

    pub fn fits(self, inlet: Self) -> bool {
        self == inlet || (self == Self::J1772 && inlet == Self::Ccs1)
    }
}

/// Leads A and B share one channel. B is absent on a single-lead dispenser.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LeadSet {
    pub a: ConnectorStandard,
    pub b: Option<ConnectorStandard>,
}

/// KWT2 stored the literal "CCS" even on Level 2 chargers. Preserve the
/// original value until the player actually buys a new set of leads.
pub(super) mod saved_leads {
    use super::*;
    pub fn serialize<S: serde::Serializer>(
        set: &Option<LeadSet>,
        writer: S,
    ) -> Result<S::Ok, S::Error> {
        match set {
            Some(leads) => leads.serialize(writer),
            None => writer.serialize_str("CCS"),
        }
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        reader: D,
    ) -> Result<Option<LeadSet>, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Saved {
            Installed(LeadSet),
            Legacy(String),
        }
        match Saved::deserialize(reader)? {
            Saved::Installed(set) => Ok(Some(set)),
            Saved::Legacy(text) if text == "CCS" => Ok(None),
            _ => Err(serde::de::Error::custom("unknown connector set")),
        }
    }
}

impl LeadSet {
    pub const fn single(a: ConnectorStandard) -> Self {
        Self { a, b: None }
    }

    pub const fn dual(a: ConnectorStandard, b: ConnectorStandard) -> Self {
        Self { a, b: Some(b) }
    }

    pub fn count(self) -> usize {
        1 + usize::from(self.b.is_some())
    }

    pub fn standard(self, head: usize) -> ConnectorStandard {
        match head {
            0 => self.a,
            1 => self.b.expect("no second lead"),
            _ => panic!("invalid lead"),
        }
    }

    pub fn matching(self, port: VehiclePort, mode: ChargerType) -> Option<usize> {
        if !port.kind.is_compatible_with(mode) {
            return None;
        }
        (0..self.count()).find(|&head| {
            let lead = self.standard(head);
            lead.supports(mode) && lead.fits(port.inlet)
        })
    }

    pub fn mixed(self) -> bool {
        self.b.is_some_and(|b| b != self.a)
    }

    pub fn accepts(self, vehicle: VehicleType, mode: ChargerType) -> bool {
        vehicle.is_compatible_with(mode)
            && (0..self.count()).any(|i| {
                let standard = self.standard(i);
                standard.supports(mode) && vehicle.inlet_for(standard).is_some()
            })
    }

    pub fn legacy(mode: ChargerType, kw: f32) -> Self {
        use ConnectorStandard::*;
        match mode {
            ChargerType::AcLevel2 => Self::single(J1772),
            ChargerType::DcFast if kw as u32 != 100 && kw > 20. => Self::dual(Ccs1, Ccs1),
            ChargerType::DcFast => Self::single(Ccs1),
        }
    }
}

impl Charger {
    pub fn lead_set(&self) -> LeadSet {
        self.leads
            .unwrap_or_else(|| LeadSet::legacy(self.charger_type, self.rated_power_kw))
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
    use crate::resources::ChargerPadType;

    #[test]
    fn legacy_connector_string_keeps_the_original_head_count_and_wear() {
        use crate::components::Charger;
        for pad in [
            ChargerPadType::L2,
            ChargerPadType::DCFC50,
            ChargerPadType::DCFC100,
            ChargerPadType::DCFC150,
            ChargerPadType::DCFC350,
        ] {
            let mut old = Charger {
                charger_type: pad.to_charger_type(),
                rated_power_kw: pad.power_kw(),
                ..Default::default()
            };
            let head = pad.lead_set().count() - 1;
            old.connectors.heads[head].cycles = 17;
            let data = serde_json::to_value(&old).unwrap();
            assert_eq!(data["connector_type"], "CCS");
            assert!(data["connectors"]["heads"][head].get("cooling").is_none());
            let loaded: Charger = serde_json::from_value(data).unwrap();
            assert_eq!(loaded.lead_set(), pad.lead_set());
            assert_eq!(loaded.connectors.heads[head].cycles, 17);
        }
    }

    #[test]
    fn one_inlet_per_visit_and_a_shared_power_limit() {
        use crate::components::{Charger, Driver, VehiclePort};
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
        assert_eq!(car.requested_kw(&dispenser), 200.);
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
            (Semi, 1000.),
            (HaulTruck, 1000.),
            (WheelLoader, 500.),
            (Excavator, 600.),
            (Bulldozer, 450.),
        ] {
            let mcs = VehiclePort::new(kind, Some(Mcs));
            assert_eq!(mcs.max_kw(DcFast), limit);
            assert_eq!(VehiclePort::from(kind).max_kw(DcFast), 350.);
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
        assert_eq!(LeadSet::legacy(DcFast, 1000.).a, Ccs1);
    }
}
