//! Serviceable parts of a charging lead. A cycle is charged to the head
//! that actually entered the vehicle, including interrupted sessions. Heat
//! exposure is integrated from delivered energy, independent of frame rate.
//! These are compressed gameplay values, not maintenance specifications.
use super::{Charger, ChargerTier, ChargerType, ConnectorStandard, FaultType};

/// Front view of a North American vehicle inlet. The matching plug face is
/// mirrored when turned towards the viewer. The DC head has clearance for
/// the two unused upper AC pins, with no metal terminals in those positions.
/// Use CS (the Type 1 connection switch) for the proximity circuit.
pub const CONTACTS: [&str; 7] = ["L2/N", "L1", "PE", "CP", "CS", "DC−", "DC+"];
pub const CONTACT_NAMES: [&str; 7] = [
    "Line 2 / neutral",
    "Line 1",
    "Protective earth",
    "Control pilot",
    "Connection switch",
    "DC negative",
    "DC positive",
];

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

    fn mate(&mut self, standard: ConnectorStandard, stress: f32) {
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

    fn deliver(&mut self, standard: ConnectorStandard, dc: bool, kwh: f32, load: f32, stress: f32) {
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

/// The work the player came to do. This is independent of the selected
/// cable, which is also needed for a DC load test.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ServiceTask {
    #[default]
    Cable,
    Power,
    Filter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceHold {
    pub head: usize,
    pub task: ServiceTask,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Connectors {
    /// A is on the right when facing the screen. B is the second lead on
    /// dual cabinets. Both are served by the same original power channel.
    pub heads: [LeadWear; 2],
    pub engaged: Option<usize>,
    /// A failed disconnect holds the nose through retries and the wait for
    /// help. A generic cable fault or theft never sets this flag.
    pub jammed: bool,
    /// Physical identity stays with this head even when the opposite cable
    /// was the last one used. Older companies get the factory kit.
    #[serde(default)]
    pub revision: [u32; 2],
    #[serde(default)]
    pub reinforced_guide: [bool; 2],
    #[serde(default)]
    pub finish: u8,
    #[serde(default)]
    pub damaged_head: Option<usize>,
    /// A running work order owns all disassembly. It cannot be written into
    /// a morning snapshot as if the station were intact.
    #[serde(skip)]
    pub service: bool,
    /// A hired technician owns the next opening until this work order closes.
    /// Unlike a briefing, this reservation survives the end of the shift.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callout: Option<crate::resources::RepairRequestId>,
    /// Reserve the next opening for a task and lead. The current visit
    /// keeps the meter and the physical bay. No crew or parts are committed.
    /// This expires with the shift and is never a saved, unfinished repair.
    #[serde(skip)]
    pub after_visit: Option<ServiceHold>,
    /// A neighbouring supply was opened during a session. Settle delivered energy once.
    #[serde(skip)]
    pub interrupted: bool,
    #[serde(skip)]
    pub(crate) instant: bool,
    last: usize,
    load_factor: f32,
}

impl Charger {
    /// Called only when the vehicle itself has been removed during cleanup.
    /// Never carry a customer assistance request into an empty bay.
    pub fn cancel_stuck_connector(&mut self) {
        if self.current_fault == Some(FaultType::StuckConnector) {
            self.current_fault = None;
            self.fault_occurred_at = None;
            self.fault_detected_at = None;
            self.fault_is_detected = false;
            self.fault_discovered = false;
            self.connectors.jammed = false;
        }
    }

    pub fn lead_count(&self) -> usize {
        self.lead_set().count()
    }

    pub fn worn_leads(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.lead_count()).filter(|&i| self.connectors.heads[i].wear() >= LeadWear::WORN)
    }

    pub fn last_head(&self) -> usize {
        self.connectors
            .engaged
            .unwrap_or(self.connectors.last)
            .min(self.lead_count() - 1)
    }

    pub fn connector_name(&self) -> &'static str {
        self.lead_set().standard(self.inspection_head()).name()
    }

    /// Pick the same work in the inspector, the station queue and the quote.
    /// A cable fault or a fully offline rack can supersede an earlier booking.
    pub fn service_task(&self, head: usize) -> ServiceTask {
        let count = self.rack_spec().count;
        if self.current_fault.is_some() || count == 0 {
            ServiceTask::Cable
        } else if self.rack_offline() {
            ServiceTask::Power
        } else if let Some(hold) = self.connectors.after_visit {
            hold.task
        } else if self.rack.online(count) < count {
            ServiceTask::Power
        } else if self.connectors.heads[head].wear() >= LeadWear::URGENT {
            ServiceTask::Cable
        } else if self.rack.filter_due() {
            ServiceTask::Filter
        } else if self.rack_degraded() {
            ServiceTask::Power
        } else if self.connectors.heads[head].wear() < LeadWear::WORN
            && self.rack.airflow() < 0.995
            && self.rack.filter.dirtiest().is_some()
        {
            // On a walk-up, offer free cleaning before a new, healthy cable.
            ServiceTask::Filter
        } else {
            ServiceTask::Cable
        }
    }

    pub fn inspection_head(&self) -> usize {
        self.connectors.engaged.unwrap_or_else(|| {
            let [a, b] = self.connectors.heads;
            usize::from(self.lead_count() == 2 && b.wear() > a.wear())
        })
    }

    pub fn engaged_head(&self) -> Option<&LeadWear> {
        self.connectors
            .engaged
            .map(|head| &self.connectors.heads[head])
    }

    pub fn mate_connector(&mut self, head: usize, maintenance: f32) {
        if head >= self.lead_count() || self.connectors.engaged.is_some() {
            return;
        }
        let quality = match self.tier {
            ChargerTier::Value => 1.24,
            ChargerTier::Standard => 1.,
            ChargerTier::Premium => 0.76,
        };
        let care = 1.20 - 0.02 * maintenance.clamp(0., 30.);
        self.connectors.load_factor = quality * care;
        self.connectors.last = head;
        self.connectors.engaged = Some(head);
        self.connectors.jammed = false;
        let old_latch = self.connectors.heads[head].latch;
        let standard = self.lead_set().standard(head);
        self.connectors.heads[head].mate(standard, self.connectors.load_factor);
        // The swivel bears the side load when pulling and re-stowing a
        // connector. It does not improve the electrical contact surfaces.
        if self.connectors.reinforced_guide[head] {
            let latch = &mut self.connectors.heads[head].latch;
            *latch = old_latch + (*latch - old_latch) * 0.7;
        }
    }

    pub fn apply_contact_load(&mut self, kwh: f32, kw: f32) {
        if let Some(i) = self.connectors.engaged {
            let standard = self.lead_set().standard(i);
            self.connectors.heads[i].deliver(
                standard,
                self.charger_type == ChargerType::DcFast,
                kwh,
                kw / self.rated_power_kw.max(1.),
                self.connectors.load_factor,
            );
        }
    }

    /// The pedestal is fixed. As the vessel rides the swell the seated
    /// ferrule moves with it. The AC cord has more give than a heavy DC
    /// lead. Coefficients compress years of flexing into tycoon timescales.
    pub fn apply_wave_load(
        &mut self,
        lake: &crate::resources::marina::Lake,
        berth: bevy::prelude::Transform,
        fraction: f32,
    ) {
        let Some(i) = self.connectors.engaged else {
            return;
        };
        let dc = self.charger_type == ChargerType::DcFast;
        let boot = crate::resources::marina::boot(dc, self.rated_power_kw);
        let travel = lake.flex_metres(berth, boot, fraction);
        let fatigue = if dc {
            0.26 + 0.001 * self.rated_power_kw.min(350.)
        } else {
            0.065
        };
        let fatigue = if self.connectors.reinforced_guide[i] {
            fatigue * 0.55
        } else {
            fatigue
        };
        let flex = &mut self.connectors.heads[i].flex;
        *flex = (*flex + travel * fatigue * self.connectors.load_factor).min(1.);
    }

    pub fn service_head(&self) -> usize {
        self.connectors
            .damaged_head
            .filter(|&i| i < self.lead_count())
            .unwrap_or_else(|| match self.current_fault {
                Some(FaultType::CableTheft) => 0,
                Some(FaultType::CableDamage) => self.connectors.last.min(self.lead_count() - 1),
                _ => self.inspection_head(),
            })
    }

    pub fn fit_new_lead(&mut self, head: usize) {
        self.connectors.heads[head] = LeadWear::default();
        self.connectors.revision[head] = self.connectors.revision[head].saturating_add(1);
    }

    pub fn repair_connector(&mut self, fault: FaultType) {
        if fault == FaultType::StuckConnector {
            // The customer still has to withdraw and stow this same head.
            self.connectors.jammed = false;
        }
        if matches!(fault, FaultType::CableDamage | FaultType::CableTheft) {
            // A manual repair has already installed and invoiced the actual
            // part. Shared completion still clears the fault exactly once.
            if !self.connectors.service {
                self.fit_new_lead(self.service_head());
            }
            self.connectors.damaged_head = None;
        }
    }

    pub fn connector_price(&self) -> i32 {
        self.connector_price_for(self.inspection_head())
    }

    pub fn connector_price_for(&self, head: usize) -> i32 {
        let standard = self.lead_set().standard(head);
        let base = if standard == ConnectorStandard::Mcs {
            600
        } else if self.charger_type == ChargerType::AcLevel2 {
            55
        } else if self.rated_power_kw > 150. {
            220
        } else {
            145
        };
        base + match (standard, self.charger_type) {
            (ConnectorStandard::Nacs, ChargerType::AcLevel2) => 25,
            (ConnectorStandard::Nacs, ChargerType::DcFast) => 50,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        resources::GameState,
        systems::{connector_quote, release_connector, replace_connector},
    };

    #[test]
    fn displayed_wear_agrees_with_service_thresholds() {
        for (threshold, percent) in [
            (0.25, 25),
            (LeadWear::WORN, 55),
            (LeadWear::URGENT, 80),
            (1., 100),
        ] {
            assert_eq!(LeadWear::display_percent(threshold - 0.0001), percent - 1);
            assert_eq!(LeadWear::display_percent(threshold), percent);
        }
    }

    #[test]
    fn physical_cycles_and_energy_only_age_the_mated_contacts() {
        let mut c = Charger::default();
        c.apply_contact_load(45., 50.);
        assert_eq!(c.connectors.heads, [LeadWear::default(); 2]);
        c.mate_connector(1, 10.);
        let once = c.connectors;
        c.mate_connector(1, 10.);
        c.mate_connector(0, 10.);
        assert_eq!(c.connectors, once);
        c.apply_contact_load(44., 46.);
        let lead = c.connectors.heads[1];
        assert_eq!(c.connectors.heads[0], LeadWear::default());
        assert_eq!(lead.cycles, 1);
        assert_eq!(lead.delivered_kwh, 44.);
        assert_eq!(lead.contacts[..2], [0., 0.]);
        assert_eq!(lead.contacts[2..5], once.heads[1].contacts[2..5]);
        assert!(lead.contacts[5] > once.heads[1].contacts[5]);
        assert!(lead.contacts[6] > lead.contacts[5]);
        release_connector(&mut c, 10.);
        c.mate_connector(0, 10.);
        assert_eq!(c.connectors.heads[1], lead);

        let mut ac = Charger {
            charger_type: ChargerType::AcLevel2,
            rated_power_kw: 11.,
            ..Default::default()
        };
        ac.mate_connector(0, 10.);
        let pins = ac.connectors.heads[0].contacts;
        ac.apply_contact_load(16., 11.);
        let lead = ac.connectors.heads[0];
        assert_eq!(lead.contacts[5..], [0., 0.]);
        assert!(lead.contacts[0] > pins[0] && lead.contacts[1] > pins[1]);
        assert_eq!(lead.contacts[2..], pins[2..]);
    }

    #[test]
    fn a_mixed_replacement_only_resets_the_billed_head() {
        let mut c = Charger {
            leads: Some(crate::resources::ChargerPadType::DCFC150Mixed.lead_set()),
            rated_power_kw: 150.,
            ..Default::default()
        };
        c.mate_connector(0, 10.);
        release_connector(&mut c, 0.);
        let a = c.connectors.heads[0];
        c.mate_connector(1, 10.);
        let cold = c.connectors.heads[1].contacts;
        c.apply_contact_load(40., 150.);
        let warm = c.connectors.heads[1].contacts;
        assert!(warm[0] > cold[0] && warm[1] > cold[1]);
        assert_eq!(warm[2..], cold[2..]);
        assert_eq!(warm[5..], [0., 0.]);
        release_connector(&mut c, 0.);
        assert_eq!([0, 1].map(|i| c.connector_price_for(i)), [145, 195]);
        c.connectors.damaged_head = Some(0);
        assert_eq!(FaultType::CableDamage.parts_price(&c), 350.);
        c.connectors.damaged_head = Some(1);
        assert_eq!(FaultType::CableDamage.parts_price(&c), 400.);
        c.fit_new_lead(1);
        assert_eq!(c.connectors.heads, [a, LeadWear::default()]);
    }

    #[test]
    fn mcs_short_visits_wear_data_pins_and_sustained_load_wears_cooling() {
        let pad = crate::resources::ChargerPadType::MCS1000;
        for (kwh, issue) in [(1., "Ethernet pair"), (360., "Cooling circuit")] {
            let mut c = Charger {
                leads: Some(pad.lead_set()),
                rated_power_kw: pad.power_kw(),
                ..Default::default()
            };
            for _ in 0..160 {
                c.mate_connector(0, 10.);
                c.apply_contact_load(kwh, 1000.);
                release_connector(&mut c, 0.);
                if c.current_fault.is_some() {
                    break;
                }
            }
            assert_eq!(c.current_fault, Some(FaultType::CableDamage));
            assert_eq!(FaultType::CableDamage.parts_price(&c), 1_200.);
            assert_eq!(
                c.connectors.heads[0].issue(ConnectorStandard::Mcs),
                Some(issue)
            );
            c.repair_connector(FaultType::CableDamage);
            assert_eq!(c.connectors.heads[0], LeadWear::default());
        }
    }

    #[test]
    fn mcs_heats_only_the_two_power_contacts_and_replaces_one_lead() {
        let pad = crate::resources::ChargerPadType::MCS1000;
        let mut c = Charger {
            charger_type: pad.to_charger_type(),
            rated_power_kw: pad.power_kw(),
            leads: Some(pad.lead_set()),
            ..Default::default()
        };
        let available = c.get_derated_power();
        c.mate_connector(0, 10.);
        let pins = c.connectors.heads[0].contacts;
        assert!(pins.iter().all(|&wear| wear > 0.));
        c.apply_contact_load(240., 900.);
        let used = c.connectors.heads[0].contacts;
        assert_eq!(used[..5], pins[..5]);
        assert!(used[5] > pins[5] && used[6] > pins[6]);
        c.apply_contact_load(30_000., 1000.);
        assert!(c.get_derated_power() < available);
        release_connector(&mut c, 30.);
        assert_eq!(c.current_fault, Some(FaultType::CableDamage));
        c.repair_connector(FaultType::CableDamage);
        assert_eq!(c.connectors.heads, [LeadWear::default(); 2]);
        assert_eq!(c.connectors.revision, [1, 0]);
        assert_eq!(c.connector_name(), "MCS");
    }

    #[test]
    fn wave_fatigue_tracks_only_connected_motion_and_respects_care() {
        use crate::resources::{WeatherType, marina};
        let slip = marina::berth(10, 14, 24, 22);
        let run = |fps: usize, weather: WeatherType, care: f32| {
            let mut c = Charger::default();
            let mut lake = marina::Lake::default();
            let dt = 1. / fps as f32;
            c.mate_connector(1, care);
            let mated = c.connectors.heads[1];
            for _ in 0..fps * 4 {
                lake.advance(dt, dt, weather);
                c.apply_wave_load(&lake, slip, 1.);
            }
            let worn = c.connectors.heads[1];
            assert!(worn.flex > 0. && worn.wear() > mated.wear());
            assert_eq!(worn.contacts, mated.contacts);
            assert_eq!(worn.cycles, 1);
            assert_eq!(c.connectors.heads[0], LeadWear::default());
            // Still water, pause, a zero-length session, and an unmated
            // connector must not generate additional fatigue.
            lake.advance(dt, dt, weather);
            c.apply_wave_load(&lake, slip, 0.);
            lake.advance(0., dt, weather);
            c.apply_wave_load(&lake, slip, 1.);
            lake.advance(dt, dt, weather);
            lake.previous.strength = 0.;
            lake.now.strength = 0.;
            c.apply_wave_load(&lake, slip, 1.);
            release_connector(&mut c, 1.);
            lake.advance(dt, dt, weather);
            c.apply_wave_load(&lake, slip, 1.);
            assert_eq!(c.connectors.heads[1], worn);
            worn.flex
        };
        let typical = run(60, WeatherType::Sunny, 10.);
        for fps in [12, 24, 30, 120] {
            let other = run(fps, WeatherType::Sunny, 10.);
            assert!(
                (typical - other).abs() < 0.00015,
                "{fps} fps {other} versus {typical}"
            );
        }
        assert!(run(60, WeatherType::Heatwave, 10.) < typical);
        assert!(run(60, WeatherType::Rainy, 10.) > typical);
        assert!(run(60, WeatherType::Sunny, 30.) < typical);
    }

    #[test]
    fn wave_damage_is_serviceable_after_the_boat_releases_the_lead() {
        use crate::resources::{WeatherType, marina};
        let mut c = Charger::default();
        let slip = marina::berth(19, 14, 24, 22);
        let mut lake = marina::Lake::default();
        c.mate_connector(1, 0.);
        for _ in 0..150 {
            lake.advance(0.5, 0.5, WeatherType::Rainy);
            c.apply_wave_load(&lake, slip, 1.);
        }
        assert_eq!(c.connectors.heads[1].wear(), 1.);
        assert_eq!(c.current_fault, None);
        release_connector(&mut c, 300.);
        assert_eq!(c.current_fault, Some(FaultType::CableDamage));
        c.repair_connector(FaultType::CableDamage);
        assert_eq!(c.connectors.heads, [LeadWear::default(); 2]);
    }

    #[test]
    fn load_is_independent_of_time_step_and_responds_to_maintenance() {
        let run = |ticks: usize, maintenance: f32| {
            let mut c = Charger::default();
            c.mate_connector(0, maintenance);
            for _ in 0..ticks {
                c.apply_contact_load(30. / ticks as f32, 40.);
            }
            c.connectors.heads[0]
        };
        let one = run(1, 10.);
        assert!((run(900, 10.).wear() - one.wear()).abs() < 0.000005);
        assert!(run(1, 30.).wear() < one.wear());
        assert!(run(1, 0.).wear() > one.wear());
    }

    #[test]
    fn service_estimate_uses_this_leads_actual_history_and_survives_a_change_in_load() {
        let mut c = Charger::default();
        let visit = |c: &mut Charger, kwh| {
            c.mate_connector(1, 10.);
            c.apply_contact_load(kwh, 46.);
            release_connector(c, 100.);
        };
        for _ in 0..2 {
            visit(&mut c, 40.);
            assert_eq!(c.connectors.heads[1].cycles_left(), None);
        }
        visit(&mut c, 40.);
        let forecast = c.connectors.heads[1].cycles_left().unwrap();
        for _ in 0..10 {
            visit(&mut c, 40.);
        }
        assert_eq!(c.connectors.heads[1].cycles_left(), Some(forecast - 10));
        visit(&mut c, 160.);
        assert!(c.connectors.heads[1].cycles_left().unwrap() < forecast - 11);
        visit(&mut c, 4000.);
        assert_eq!(c.connectors.heads[1].cycles_left(), Some(0));
        assert_eq!(c.connectors.heads[0].cycles_left(), None);
        c.repair_connector(FaultType::CableDamage);
        assert_eq!(c.connectors.heads[1].cycles_left(), None);
    }

    #[test]
    fn a_worn_lead_derates_only_its_own_session_and_enters_existing_fault_repair() {
        let mut c = Charger {
            connector_jam_chance: 0.03,
            ..Default::default()
        };
        let (kw, jam) = (c.get_derated_power(), c.effective_jam_chance());
        for _ in 0..24 {
            c.mate_connector(1, 10.);
            c.apply_contact_load(44., 46.);
            release_connector(&mut c, 100.);
        }
        c.mate_connector(0, 10.);
        assert_eq!(c.get_derated_power(), kw);
        assert_eq!(c.effective_jam_chance(), jam);
        release_connector(&mut c, 200.);
        c.mate_connector(1, 10.);
        assert!(c.get_derated_power() < kw);
        assert!(c.effective_jam_chance() > jam);
        c.apply_contact_load(2000., 46.);
        assert_eq!(c.current_fault, None);
        release_connector(&mut c, 301.);
        assert_eq!(c.current_fault, Some(FaultType::CableDamage));
        assert_eq!(c.fault_occurred_at, Some(301.));
        c.repair_connector(FaultType::GroundFault);
        assert_eq!(c.connectors.heads[1].wear(), 1.);
        c.repair_connector(FaultType::CableDamage);
        assert_eq!(c.connectors.heads[1], LeadWear::default());
        assert_eq!(c.connectors.heads[0].cycles, 1);
    }

    #[test]
    fn preventive_replacement_cannot_double_charge_or_reset_the_other_head() {
        let mut game = GameState::default();
        game.reset_with_cash(400.);
        let mut c = Charger::default();
        c.mate_connector(1, 10.);
        assert!(connector_quote(&c, 1, false, &game).is_err());
        release_connector(&mut c, 10.);
        c.mate_connector(0, 10.);
        release_connector(&mut c, 20.);
        let spare = c.connectors.heads[0];
        assert!(replace_connector(&mut c, 1, true, &mut game).is_err());
        assert_eq!(game.cash, 400.);
        let paid = replace_connector(&mut c, 1, false, &mut game).unwrap();
        assert_eq!(c.total_repair_opex, paid as f32);
        assert_eq!(game.cash, 400. - paid as f32);
        assert!(replace_connector(&mut c, 1, false, &mut game).is_err());
        assert_eq!(c.connectors.heads[0], spare);
        assert_eq!(c.connectors.heads[1], LeadWear::default());
        assert!(game.ledger.is_balanced());
        assert!(game.ledger.verify_cash(game.cash).is_ok());
        game.reset_with_cash(1.);
        assert!(replace_connector(&mut c, 0, false, &mut game).is_err());
        assert_eq!(c.connectors.heads[0], spare);
    }
}
