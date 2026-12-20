//! The data link between a DC charger and the car. A CCS or NACS lead
//! carries it on the pilot wire (HomePlug Green PHY, 2 to 28 MHz), right
//! beside conductors full of converter noise. The site's radio plays no
//! part. See spec/RF.md for the sources.
use crate::{
    charger::{Charger, ChargerType},
    connector::ConnectorStandard,
};

/// How well a new lead keeps converter noise off the pilot wire, and what a
/// worn-out one loses. These are the commonest and the worst cable measured.
const ISOLATION_DB: f32 = 22.;
const WEAR_DB: f32 = 10.;
/// How far a healthy converter stays below its noise limit. Tuned for play.
const QUIET_DB: f32 = 10.;
/// Signal lost along a 10 m lead.
const LEAD_LOSS_DB: f32 = 6.;
/// Noise limit over signal level, less what the modem tolerates.
const REQUIRED_DB: f32 = 20.;
/// The link degrades over this range below zero margin, then breaks.
const LOST_DB: f32 = 4.;

/// Share of communication faults that a sound lead still has. No field rate
/// is published. This is the average of the old radio-based odds over the
/// eight campaign maps under load.
const BASELINE: f32 = 1. / 3.;

impl<O> Charger<O> {
    /// Spare decibels on the lead in use, or the worse one when idle. AC
    /// charging has no data link, and MCS uses a twisted pair that shrugs
    /// converter noise off.
    pub fn cable_margin_db(&self) -> Option<f32> {
        use ConnectorStandard::{Ccs1, Nacs};
        let head = self.inspection_head();
        (self.charger_type == ChargerType::DcFast
            && matches!(self.lead_set().standard(head), Ccs1 | Nacs))
        .then(|| {
            let isolation = ISOLATION_DB - WEAR_DB * self.connectors.heads[head].wear();
            isolation + QUIET_DB - LEAD_LOSS_DB - REQUIRED_DB
        })
    }

    /// Scales the communication share of the random faults.
    pub fn cable_fault_multiplier(&self) -> f32 {
        let lost = self
            .cable_margin_db()
            .map_or(0., |margin| (-margin / LOST_DB).clamp(0., 1.));
        BASELINE + (1. - BASELINE) * lost
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{charger::LeadSet, grid::ChargerPadType};

    #[test]
    fn worn_power_line_leads_lose_the_car_and_other_leads_do_not() {
        let mut c = Charger::<()>::from_pad((1, 1), ChargerPadType::DCFC150, 1);
        for (wear, margin, odds) in [
            (0., 6., BASELINE),
            (0.6, 0., BASELINE),
            (0.8, -2., 2. / 3.),
            (1., -4., 1.),
        ] {
            c.connectors.heads[0].latch = wear;
            assert!((c.cable_margin_db().unwrap() - margin).abs() < 1e-4);
            assert!((c.cable_fault_multiplier() - odds).abs() < 1e-4);
        }
        // Megawatt and AC leads carry no power-line data.
        c.leads = Some(LeadSet::single(ConnectorStandard::Mcs));
        assert_eq!(c.cable_margin_db(), None);
        let mut ac = Charger::<()>::from_pad((1, 1), ChargerPadType::L2Nacs, 2);
        ac.connectors.heads[0].latch = 1.;
        assert_eq!(ac.cable_margin_db(), None);
        assert_eq!(ac.cable_fault_multiplier(), BASELINE);
    }
}
