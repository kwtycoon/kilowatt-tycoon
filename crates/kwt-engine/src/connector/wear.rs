use super::ConnectorStandard;
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LeadWear {
    pub cycles: u32,
    pub delivered_kwh: f64,
    pub contacts: [f32; 7],
    pub latch: f32,
    pub shell: f32,
    /// Load-dependent wear of the MCS coolant circuit.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cooling: f32,
    /// Additional fatigue at this lead's cable exit from inlet movement.
    pub flex: f32,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.
}

impl LeadWear {
    pub fn issue(&self, standard: ConnectorStandard) -> Option<&'static str> {
        if standard != ConnectorStandard::Mcs || self.wear() < Self::WORN {
            return None;
        }
        if self.cooling >= self.wear() {
            Some("Cooling circuit")
        } else if self.contacts[0].max(self.contacts[1]) >= self.wear() {
            Some("Ethernet pair")
        } else {
            None
        }
    }

    /// Service thresholds shared by the inspection and the operations list.
    pub const WORN: f32 = 0.55;
    pub const URGENT: f32 = 0.80;

    pub fn display_percent(value: f32) -> u8 {
        // A lead just below a maintenance threshold should never appear
        // to have reached it in the list, inspection or follow camera.
        (value * 100.).floor().clamp(0., 100.) as u8
    }

    /// A badly worn socket or latch limits the assembly. Cosmetic marks on
    /// the moulding never directly reduce the charging rate.
    pub fn wear(&self) -> f32 {
        (self.contacts.iter().copied().fold(self.latch, f32::max) + self.flex)
            .max(self.cooling)
            .min(1.)
    }

    pub fn condition(&self) -> &'static str {
        match self.wear() {
            w if w >= 1. => "Worn out",
            w if w >= Self::URGENT => "Replace soon",
            w if w >= Self::WORN => "Worn",
            w if w >= 0.25 => "Used",
            _ if self.cycles > 0 => "Good",
            _ => "New",
        }
    }

    /// Forecast the cycle on which the first functional part reaches
    /// its limit, at this lead's average wear per visit. A different load
    /// mix or change to maintenance spending will change the forecast.
    pub fn cycles_left(&self) -> Option<u32> {
        let wear = self.wear();
        if wear >= 1. {
            Some(0)
        } else if self.cycles < 3 || wear <= 0. {
            None
        } else {
            Some(((1. - wear) * self.cycles as f32 / wear).ceil() as u32)
        }
    }

    fn load_contacts(&self, standard: ConnectorStandard) -> f32 {
        let i = standard.power_pair();
        self.contacts[i].max(self.contacts[i + 1])
    }

    pub fn power_factor(&self, standard: ConnectorStandard) -> f32 {
        let scale = ((self.load_contacts(standard) - Self::WORN) / (1. - Self::WORN)).clamp(0., 1.);
        let cooling = if standard == ConnectorStandard::Mcs {
            ((self.cooling - Self::WORN) / (1. - Self::WORN)).clamp(0., 1.)
        } else {
            0.
        };
        1. - (0.28 * scale).max(0.55 * cooling)
    }

    pub fn jam_multiplier(&self) -> f32 {
        let scale = ((self.wear() - 0.36) / 0.64).clamp(0., 1.);
        1. + 3. * scale * scale
    }

    /// Share the same small set of surface finishes between the installed
    /// plug and the close inspection. Keep the continuous values for play.
    pub fn finishes(&self) -> ([u8; 7], u8) {
        let band = |x: f32| {
            [0.012, 0.25, Self::WORN, Self::URGENT]
                .into_iter()
                .filter(|b| x >= *b)
                .count() as u8
        };
        (
            self.contacts.map(band),
            band(self.shell.max(self.latch) + self.flex),
        )
    }

    pub fn mate(&mut self, standard: ConnectorStandard, stress: f32) {
        self.cycles = self.cycles.saturating_add(1);
        self.latch = (self.latch + 0.016 * stress).min(1.);
        self.shell = (self.shell + 0.020 * stress).min(1.);
        // Mating scuffs pilot and proximity contacts even in a session
        // that never receives power. Spare cavities stay completely clean.
        let rates = match standard {
            ConnectorStandard::Mcs => [0.018, 0.017, 0.010, 0.011, 0.011, 0.012, 0.013],
            ConnectorStandard::Ccs1 => [0., 0., 0.010, 0.012, 0.013, 0.014, 0.015],
            ConnectorStandard::Nacs => [0.013, 0.014, 0.010, 0.012, 0.011, 0., 0.],
            ConnectorStandard::J1772 => [0.014, 0.015, 0.010, 0.012, 0.013, 0., 0.],
        };
        for (wear, rate) in self.contacts.iter_mut().zip(rates) {
            *wear = (*wear + rate * stress).min(1.);
        }
    }

    pub fn deliver(
        &mut self,
        standard: ConnectorStandard,
        dc: bool,
        kwh: f32,
        load: f32,
        stress: f32,
    ) {
        if kwh <= 0. {
            return;
        }
        self.delivered_kwh += kwh as f64;
        if standard == ConnectorStandard::Mcs {
            // Sustained high-current visits age the cooling loop faster
            // than short sessions, where mating wear dominates.
            self.cooling = (self.cooling
                + kwh * stress * (0.25 + 0.75 * load.clamp(0., 1.).powi(2)) / 4700.)
                .min(1.);
        }
        let thermal = kwh * (0.33 + load.clamp(0., 1.) * 0.67) * stress
            / if standard == ConnectorStandard::Mcs {
                9000.
            } else if dc {
                3000.
            } else {
                1800.
            };
        let i = standard.power_pair();
        self.contacts[i] = (self.contacts[i] + thermal * 0.96).min(1.);
        self.contacts[i + 1] = (self.contacts[i + 1] + thermal).min(1.);
    }
}
