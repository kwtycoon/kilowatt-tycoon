//! The vehicles on sale, with published figures. A visit names its model in
//! `vehicle_name`, and everything about its battery follows from this table.
use super::VehicleType;
use crate::connector::{
    ChargerType,
    ConnectorStandard::{self, *},
};
use rand::Rng;

/// Pack voltage class. Fast chargers here reach 1000 V, so either can use them.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Architecture {
    V400,
    V800,
}
use Architecture::*;

impl Architecture {
    /// Voltage near the end of a charge, when a cable carries the most power.
    pub fn full_volts(self) -> f32 {
        match self {
            Self::V400 => 460.,
            Self::V800 => 920.,
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Model {
    pub name: &'static str,
    pub kind: VehicleType,
    /// Usable capacity. Some buses and machines only publish their total.
    pub battery_kwh: f32,
    pub architecture: Architecture,
    /// Peak on a fast charger. Zero for a vehicle that only takes AC.
    pub dc_kw: f32,
    /// Rating of the onboard charger. Zero for a vehicle that only takes DC.
    pub ac_kw: f32,
    pub inlet: ConnectorStandard,
    /// State of charge where fast charging starts to slow. Fitted to the
    /// published 10 to 80 percent time when there is one.
    pub knee: f32,
}

/// What a driver arrives with, and what they came for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Need {
    pub arrival_soc: f32,
    pub kwh: f32,
}

/// The bounds `Model::need` draws a stop from. The arrival state of charge
/// falls between the two, most often near the middle, and the driver
/// charges to the target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NeedRange {
    pub arrival_soc: [f32; 2],
    pub target_soc: f32,
}

#[allow(clippy::too_many_arguments)]
const fn model(
    kind: VehicleType,
    name: &'static str,
    battery_kwh: f32,
    architecture: Architecture,
    dc_kw: f32,
    ac_kw: f32,
    inlet: ConnectorStandard,
    knee: f32,
) -> Model {
    Model {
        name,
        kind,
        battery_kwh,
        architecture,
        dc_kw,
        ac_kw,
        inlet,
        knee,
    }
}

/// Grouped by class. The first of each stands in for a vehicle we don't know.
#[rustfmt::skip]
static MODELS: &[Model] = {
    use VehicleType::*;
    &[
        model(Compact, "Hyundai Kona Electric", 64.8, V400, 94., 11., Ccs1, 0.30),
        model(Compact, "Chevy Bolt", 65., V400, 55., 11.5, Ccs1, 0.55),
        model(Compact, "Mini Cooper SE", 28.9, V400, 49., 7.4, Ccs1, 0.50),
        model(Compact, "Nissan Leaf", 75.1, V400, 150., 7.2, Nacs, 0.19),
        model(Compact, "Mini Countryman SE", 64.7, V400, 130., 9.6, Ccs1, 0.36),

        model(Sedan, "Hyundai Ioniq 6", 74., V800, 233., 11., Ccs1, 0.39),
        model(Sedan, "BMW i4", 81.3, V400, 200., 11., Ccs1, 0.20),
        model(Sedan, "Polestar 2", 79., V400, 205., 11., Ccs1, 0.15),
        model(Sedan, "Tesla Model 3", 79., V400, 250., 11.5, Nacs, 0.),
        model(Sedan, "Lucid Air", 88., V800, 210., 19.2, Ccs1, 0.30),
        model(Sedan, "Tesla Model 3 RWD", 57., V400, 170., 7.7, Nacs, 0.12),
        model(Sedan, "Tesla Model S", 95., V400, 250., 11.5, Nacs, 0.07),

        model(Crossover, "Hyundai Ioniq 5", 74., V800, 233., 10.9, Ccs1, 0.39),
        model(Crossover, "Kia EV6", 80., V800, 240., 10.9, Nacs, 0.44),
        model(Crossover, "Volkswagen ID.4", 77., V400, 175., 11., Ccs1, 0.28),
        model(Crossover, "Tesla Model Y", 79., V400, 250., 11.5, Nacs, 0.),
        model(Crossover, "Ford Mustang Mach-E", 88., V400, 150., 11., Ccs1, 0.31),
        model(Crossover, "Chevy Equinox EV", 85., V400, 150., 11.5, Ccs1, 0.18),

        model(Suv, "Kia EV9", 96., V800, 215., 10.9, Ccs1, 0.44),
        model(Suv, "BMW iX", 113.4, V400, 195., 11., Ccs1, 0.33),
        model(Suv, "Mercedes EQS SUV", 118., V400, 200., 9.6, Ccs1, 0.46),
        model(Suv, "Tesla Model X", 95., V400, 250., 11.5, Nacs, 0.07),
        model(Suv, "Cadillac Lyriq", 102., V400, 190., 11.5, Ccs1, 0.12),
        model(Suv, "Rivian R1S", 108.5, V400, 220., 11.5, Ccs1, 0.20),
        model(Suv, "Hyundai Ioniq 9", 106., V800, 243., 11., Nacs, 0.42),

        model(Pickup, "Ford F-150 Lightning", 131., V400, 155., 11.3, Ccs1, 0.50),
        model(Pickup, "Rivian R1T", 108.5, V400, 220., 11.5, Ccs1, 0.20),
        model(Pickup, "Chevy Silverado EV", 170., V800, 350., 19.2, Ccs1, 0.07),
        model(Pickup, "Tesla Cybertruck", 123., V800, 325., 11.5, Nacs, 0.),
        model(Pickup, "GMC Hummer EV", 205., V800, 350., 19.2, Ccs1, 0.07),

        model(CamperVan, "Volkswagen ID. Buzz", 86., V400, 200., 11., Ccs1, 0.33),
        model(CamperVan, "Ford E-Transit camper", 89., V400, 176., 19.2, Ccs1, 0.41),
        model(CamperVan, "Mercedes eSprinter camper", 113., V400, 110., 9.6, Ccs1, 0.80),
        model(CamperVan, "Grounded G3", 173.3, V400, 150., 19.2, Ccs1, 0.60),

        model(Bus, "New Flyer Xcelsior", 390., V800, 150., 0., Ccs1, 0.80),
        model(Bus, "Proterra ZX5", 492., V800, 370., 0., Ccs1, 0.70),
        model(Bus, "BYD K9", 446., V800, 150., 0., Ccs1, 0.80),

        model(Semi, "Freightliner eCascadia", 438., V400, 180., 0., Ccs1, 0.75),
        model(Semi, "Tesla Semi", 822., V800, 1200., 0., Mcs, 0.70),
        model(Semi, "Volvo VNR Electric", 452., V800, 250., 0., Ccs1, 0.75),
        model(Semi, "Peterbilt 579EV", 500., V800, 350., 0., Ccs1, 0.75),

        model(Firetruck, "Rosenbauer RTX", 132., V800, 150., 0., Ccs1, 0.70),
        model(Firetruck, "E-ONE Vector", 316., V800, 150., 0., Ccs1, 0.80),

        model(Tractor, "Fendt e107 Vario", 100., V800, 80., 0., Ccs1, 0.75),

        model(HaulTruck, "Volvo A40 Electric", 540., V800, 350., 0., Ccs1, 0.75),
        model(HaulTruck, "Volvo A30 Electric", 270., V800, 350., 0., Ccs1, 0.70),
        model(WheelLoader, "Volvo L120 Electric", 268., V800, 165., 0., Ccs1, 0.75),
        model(WheelLoader, "Cat 950 GC Electric", 256., V800, 290., 0., Ccs1, 0.70),
        model(Excavator, "Volvo EC230 Electric", 450., V800, 250., 0., Ccs1, 0.75),
        model(Bulldozer, "Shantui DE17-X", 228., V800, 120., 0., Ccs1, 0.80),
        model(Bulldozer, "Lumina ML6", 414., V800, 300., 0., Ccs1, 0.75),

        model(Speedboat, "Arc Sport", 232., V400, 225., 11., Ccs1, 0.70),
        model(Speedboat, "Candela C-8", 69., V400, 135., 11., Ccs1, 0.50),
        model(Speedboat, "Nautique GS22E", 124., V400, 80., 10., Ccs1, 0.75),
        model(Speedboat, "X Shore 1", 63., V400, 45., 22., Ccs1, 0.75),
        model(Snowmobile, "Taiga Nomad", 23., V400, 40., 6.6, Ccs1, 0.70),
        model(Snowmobile, "Taiga Nomad Pro", 24., V400, 60., 6.6, Ccs1, 0.75),

        model(Motorcycle, "Zero SR/F", 15.1, V400, 0., 6.6, J1772, 0.),
        model(Motorcycle, "Harley LiveWire", 13.6, V400, 0., 1.4, J1772, 0.),
        model(Motorcycle, "Energica Ego", 18.9, V400, 0., 3.3, J1772, 0.),
        model(Scooter, "Vespa Elettrica", 4.2, V400, 0., 1., J1772, 0.),
        model(Scooter, "Ather 450X", 3.7, V400, 0., 0.65, J1772, 0.),
    ]
};

impl Model {
    pub fn all(kind: VehicleType) -> impl Iterator<Item = &'static Self> {
        MODELS.iter().filter(move |m| m.kind == kind)
    }

    /// The class's stand-in, for a vehicle that does not name its model.
    pub fn typical(kind: VehicleType) -> &'static Self {
        Self::all(kind).next().expect("every class has a model")
    }

    /// Every model on sale, grouped by class.
    pub fn every() -> impl Iterator<Item = &'static Self> {
        MODELS.iter()
    }

    pub fn find(kind: VehicleType, name: &str) -> Option<&'static Self> {
        Self::all(kind).find(|m| m.name == name)
    }

    /// The named model, or the stand-in for a name we don't know.
    pub fn named(kind: VehicleType, name: &str) -> &'static Self {
        Self::find(kind, name).unwrap_or_else(|| Self::typical(kind))
    }

    /// Take turns through the class, so each model is as common as the next.
    pub fn nth(kind: VehicleType, serial: u32) -> &'static Self {
        let count = Self::all(kind).count();
        Self::all(kind).nth(serial as usize % count).unwrap()
    }

    /// Peak the vehicle accepts through `inlet`. A connector it was not sold
    /// with can still hold it back by the current that cable carries.
    pub fn max_kw(&self, mode: ChargerType, inlet: ConnectorStandard) -> f32 {
        if !self.kind.is_compatible_with(mode) {
            return 0.;
        }
        match mode {
            ChargerType::AcLevel2 => self.ac_kw,
            ChargerType::DcFast => self
                .dc_kw
                .min(self.architecture.full_volts() * inlet.dc_amps() / 1000.),
        }
    }

    /// Draw a believable stop. Public fast charging runs from about 38% on
    /// average to 80%, and fleet vehicles come back nearer 30%. Drivers use
    /// Level 2 to top up, about 17 kWh at a workplace. A vehicle without
    /// fast charging nearly fills.
    pub fn need(&self, mode: ChargerType, rng: &mut impl Rng) -> Need {
        let NeedRange {
            arrival_soc: [low, high],
            target_soc: target,
        } = self.need_range(mode);
        // Two draws make the middle of the range the most common.
        let middle = (rng.random::<f32>() + rng.random::<f32>()) / 2.;
        let arrival_soc = low + (high - low) * middle;
        Need {
            arrival_soc,
            kwh: self.battery_kwh * (target - arrival_soc),
        }
    }

    /// Where `need` draws a stop on this kind of charger.
    pub fn need_range(&self, mode: ChargerType) -> NeedRange {
        use VehicleType::*;
        let fleet = self.ac_kw == 0.;
        let (low, high, target) = match (mode, self.kind) {
            (_, Scooter | Motorcycle) => (0.15, 0.55, 0.95),
            (ChargerType::AcLevel2, _) => (0.40, 0.78, TARGET_SOC),
            _ if fleet => (0.15, 0.45, TARGET_SOC),
            _ => (0.10, 0.66, TARGET_SOC),
        };
        NeedRange {
            arrival_soc: [low, high],
            target_soc: target,
        }
    }
}

/// Charging slows sharply past here, so this is where most drivers leave.
pub const TARGET_SOC: f32 = 0.8;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::charging::AcceptanceCurve;
    use ChargerType::{AcLevel2, DcFast};

    #[test]
    fn every_model_fits_its_class_and_its_cable() {
        for m in MODELS {
            assert!(m.kind.inlets().contains(&m.inlet), "{m:?}");
            assert!(std::ptr::eq(Model::named(m.kind, m.name), m), "{m:?}");
            assert!((0. ..=0.8).contains(&m.knee) && m.battery_kwh > 0.);
            for (mode, kw) in [(DcFast, m.dc_kw), (AcLevel2, m.ac_kw)] {
                assert_eq!(m.kind.is_compatible_with(mode), kw > 0., "{m:?}");
                assert_eq!(m.max_kw(mode, m.inlet), kw, "{m:?}");
            }
        }
        // Voltage, not the battery, limits a 400 V car on a smaller cable.
        let car = Model::named(VehicleType::Sedan, "Tesla Model 3");
        assert_eq!(car.max_kw(DcFast, Ccs1), 230.);
        let truck = Model::named(VehicleType::Pickup, "Tesla Cybertruck");
        assert_eq!(truck.max_kw(DcFast, Ccs1), 325.);
    }

    /// Published times from 10 to 80 percent, in minutes.
    #[test]
    fn fast_charging_takes_as_long_as_the_makers_say() {
        use VehicleType::*;
        for (kind, name, published) in [
            (Compact, "Hyundai Kona Electric", 43.),
            (Compact, "Nissan Leaf", 35.),
            (Compact, "Mini Cooper SE", 30.),
            (Sedan, "Hyundai Ioniq 6", 18.),
            (Sedan, "Tesla Model 3", 28.),
            (Sedan, "BMW i4", 28.),
            (Crossover, "Hyundai Ioniq 5", 18.),
            (Crossover, "Tesla Model Y", 28.),
            (Crossover, "Ford Mustang Mach-E", 36.),
            (Crossover, "Chevy Equinox EV", 40.),
            (Suv, "Kia EV9", 24.),
            (Suv, "Mercedes EQS SUV", 31.),
            (Suv, "Cadillac Lyriq", 40.),
            (Pickup, "Chevy Silverado EV", 38.),
            (CamperVan, "Volkswagen ID. Buzz", 26.),
            (CamperVan, "Ford E-Transit camper", 28.),
            (CamperVan, "Mercedes eSprinter camper", 42.),
        ] {
            let m = Model::named(kind, name);
            assert_eq!(m.name, name);
            let mut curve = AcceptanceCurve {
                peak_kw: m.dc_kw,
                knee: m.knee,
                capacity_kwh: m.battery_kwh,
                soc: 0.1,
            };
            let mut seconds = 0.;
            while curve.soc < 0.8 {
                curve.soc += curve.average_kw(m.dc_kw, 1.) / 3600. / m.battery_kwh;
                seconds += 1.;
            }
            let minutes = seconds / 60.;
            assert!(
                (minutes / published - 1_f32).abs() < 0.06,
                "{name}: {minutes}"
            );
        }
    }

    #[cfg(feature = "northstar")]
    #[test]
    fn stops_match_what_public_chargers_record() {
        use rand::SeedableRng;
        let mut rng = rand_chacha::ChaCha12Rng::seed_from_u64(1);
        let mut mean = |mode, kinds: &[VehicleType]| {
            let mut sum = (0., 0.);
            for i in 0..20_000_u32 {
                let m = Model::nth(kinds[i as usize % kinds.len()], i / kinds.len() as u32);
                let need = m.need(mode, &mut rng);
                assert!(need.kwh > 0. && need.arrival_soc >= 0.1);
                assert!(need.arrival_soc + need.kwh / m.battery_kwh < 0.951);
                sum = (sum.0 + need.arrival_soc, sum.1 + need.kwh);
            }
            (sum.0 / 20_000., sum.1 / 20_000.)
        };
        use VehicleType::*;
        let cars = [Compact, Sedan, Crossover, Suv];
        let (soc, kwh) = mean(DcFast, &cars);
        assert!((0.37..0.39).contains(&soc), "{soc}");
        assert!((30.0..40.0).contains(&kwh), "{kwh}");
        let (_, kwh) = mean(AcLevel2, &cars);
        assert!((14.0..20.0).contains(&kwh), "{kwh}");
        let (soc, _) = mean(DcFast, &[Bus, Semi]);
        assert!((0.29..0.31).contains(&soc), "{soc}");
    }
}
