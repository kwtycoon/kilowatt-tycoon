//! One condition per installed lead. A severed cable is a physical break,
//! while a reported cable fault may be internal to the plug or its cooling.
use crate::components::{Charger, ConnectorStandard, FaultType, LeadWear};
use bevy::prelude::Color;

const DIM: Color = Color::srgb_u8(171, 190, 211);
const GOLD: Color = Color::srgb_u8(255, 196, 66);
const WARNING: Color = Color::srgb_u8(255, 131, 115);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Normal,
    Worn,
    Urgent,
    Failed,
}

#[derive(Clone, Copy, Debug)]
pub struct Condition {
    pub severity: Severity,
    pub label: &'static str,
    pub percent: u8,
}

impl Condition {
    pub fn installed(c: &Charger, head: usize, severed: bool) -> Self {
        let fault = c.current_fault.filter(|&fault| {
            head == c.service_head()
                && (c.fault_is_detected
                    || c.fault_discovered
                    || severed
                    || fault == FaultType::CableTheft)
        });
        Self::new(
            c.lead_set().standard(head),
            c.connectors.heads[head],
            fault,
            severed,
        )
    }

    /// Build a reading from the reported fault on this particular lead.
    pub fn new(
        standard: ConnectorStandard,
        lead: LeadWear,
        fault: Option<FaultType>,
        severed: bool,
    ) -> Self {
        let wear = lead.wear();
        let issue = lead.issue(standard);
        let (severity, label) = match fault {
            Some(FaultType::CableTheft) => (Severity::Failed, "Missing"),
            Some(FaultType::CableDamage) if severed => (Severity::Failed, "Cut"),
            Some(FaultType::CableDamage) => (Severity::Failed, issue.unwrap_or("Damaged")),
            _ => {
                let severity = if wear >= LeadWear::URGENT {
                    Severity::Urgent
                } else if wear >= LeadWear::WORN {
                    Severity::Worn
                } else {
                    Severity::Normal
                };
                (severity, issue.unwrap_or_else(|| lead.condition()))
            }
        };
        Self {
            severity,
            label,
            percent: LeadWear::display_percent(wear),
        }
    }

    pub fn color(self) -> Color {
        match self.severity {
            Severity::Normal => DIM,
            Severity::Worn => GOLD,
            Severity::Urgent | Severity::Failed => WARNING,
        }
    }

    pub fn reading(self) -> String {
        match self.severity {
            Severity::Normal => format!("{}% wear", self.percent),
            Severity::Failed => self.label.into(),
            _ => format!("{} · {}%", self.label, self.percent),
        }
    }

    pub fn worst(c: &Charger, severed: bool) -> Option<(usize, Self)> {
        (0..c.lead_count())
            .map(|i| (i, Self::installed(c, i, severed)))
            .filter(|(_, state)| state.severity != Severity::Normal)
            .max_by_key(|(i, state)| (state.severity, state.percent, *i == 0))
    }

    /// Keep an unrelated outage or a degraded rack visible in the headline.
    /// The individual plug controls can show wear alongside another fault.
    pub fn alert(c: &Charger, severed: bool) -> Option<(String, Color)> {
        let (i, condition) = Self::worst(c, severed)?;
        if condition.severity != Severity::Failed
            && (c.current_fault.is_some() || c.rack_degraded())
        {
            return None;
        }
        let cable = if c.lead_count() == 1 {
            "Cable"
        } else {
            ["Cable A", "Cable B"][i]
        };
        Some((format!("{cable} · {}", condition.label), condition.color()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{ConnectorStandard::*, LeadSet};

    #[test]
    fn damage_stays_on_the_affected_lead_even_when_the_other_lead_is_worn() {
        let mut c = Charger {
            leads: Some(LeadSet::dual(Ccs1, Nacs)),
            current_fault: Some(FaultType::CableDamage),
            fault_is_detected: false,
            ..Default::default()
        };
        c.connectors.damaged_head = Some(1);
        c.connectors.heads[0].latch = LeadWear::URGENT;
        let alert = |c: &Charger| Condition::alert(c, false).unwrap();
        assert!(Condition::alert(&c, false).is_none());
        assert_eq!(
            Condition::alert(&c, true).unwrap(),
            ("Cable B · Cut".into(), WARNING)
        );
        c.fault_is_detected = true;
        assert_eq!(alert(&c).0, "Cable B · Damaged");
        assert_eq!(
            Condition::installed(&c, 0, true).reading(),
            "Replace soon · 80%"
        );
        c.current_fault = Some(FaultType::CableTheft);
        assert_eq!(alert(&c).0, "Cable B · Missing");
        c.current_fault = None;
        assert_eq!(alert(&c).0, "Cable A · Replace soon");
        c.connectors.heads[0] = Default::default();
        assert!(Condition::alert(&c, true).is_none());
    }

    #[test]
    fn single_leads_ignore_unused_slots_and_flag_the_actual_thresholds() {
        let mut c = Charger {
            leads: Some(LeadSet::single(Mcs)),
            ..Default::default()
        };
        c.connectors.heads[1].latch = 1.;
        c.connectors.heads[0].latch = LeadWear::WORN - 0.001;
        assert!(Condition::alert(&c, false).is_none());
        assert_eq!(Condition::installed(&c, 0, false).reading(), "54% wear");
        c.connectors.heads[0].latch = LeadWear::WORN;
        assert_eq!(
            Condition::alert(&c, false).unwrap(),
            ("Cable · Worn".into(), GOLD)
        );
        c.connectors.heads[0].cooling = LeadWear::URGENT;
        assert_eq!(
            Condition::alert(&c, false).unwrap(),
            ("Cable · Cooling circuit".into(), WARNING)
        );
    }
}
