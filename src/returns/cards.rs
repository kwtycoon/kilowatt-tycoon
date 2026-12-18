//! Copy for the shared classic and perspective controls. Reports describe
//! settled visits. Cards describe only the job on the property being viewed.
use super::{Booking, Customer, Job, Phase, ReturnVisits, Shortfall, SiteId, Visit};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisitCard {
    pub title: String,
    pub detail: String,
    /// Empty when there's no further action, e.g. a booking in progress.
    pub action: &'static str,
    pub can_skip: bool,
    pub pending: bool,
    pub recovery_pad: Option<(i32, i32)>,
}

impl Customer {
    fn reward(self) -> &'static str {
        match self {
            Self::Cabs => "taxi stand",
            Self::Couriers => "courier stop",
            Self::Crew => "crew stop",
            Self::Campers => "RV stop",
            Self::Launches => "water taxi stop",
            Self::Quarry => "quarry stop",
            Self::Patrol => "ski patrol stop",
        }
    }
}

impl Booking {
    fn group(self) -> String {
        let noun = match self.customer {
            Customer::Cabs => "cab",
            Customer::Couriers => "scooter",
            Customer::Crew => "pickup",
            Customer::Campers => "RV",
            Customer::Launches => "boat",
            Customer::Quarry => "loader",
            Customer::Patrol => "snowmobile",
        };
        let n = self.count;
        format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
    }

    fn brief(self) -> String {
        format!("{} by {} AM", self.group(), self.deadline)
    }

    fn service(self) -> String {
        let each = if self.count == 1 { "" } else { " each" };
        format!("{} · {} kWh{each}", self.brief(), self.customer.target())
    }
}

impl Visit {
    fn shortfall(&self, b: Booking) -> String {
        let reason = match self.phase {
            Phase::Missed(Shortfall::Approaching) => "Still arriving. Keep a closer bay free.",
            Phase::Missed(Shortfall::Charging) => "Still charging. Try a faster unit.",
            Phase::Missed(Shortfall::Interrupted) => "Service interrupted. Check the charger.",
            Phase::Missed(Shortfall::Left) => "A driver left early. Check the wait.",
            _ => "No bay in time. Keep one open at midnight.",
        };
        format!(
            "{}/{} ready by {} AM. {reason}",
            self.served(),
            b.count,
            b.deadline
        )
    }

    fn result(&self, b: Booking) -> String {
        if self.regular {
            format!("{} · {} ready on time.", b.customer.name(), b.group())
        } else {
            format!(
                "You earned a {}. {} will return.",
                b.customer.reward(),
                b.customer.name()
            )
        }
    }
}

pub(super) fn closing(old: Option<&Visit>, next: &Visit) -> String {
    if let Some(v) = old {
        match (&v.job, v.phase) {
            (Job::Booking(b), Phase::Met) => return v.result(*b),
            (Job::Booking(b), Phase::Missed(_) | Phase::Accepted) => return v.shortfall(*b),
            _ => {}
        }
    }
    let recovered = old.is_some_and(|v| v.phase == Phase::Met);
    match &next.job {
        Job::Booking(b) => {
            let lead = if recovered {
                "Back online"
            } else if next.regular {
                "Returning"
            } else {
                "New offer"
            };
            format!("{lead} · {} · {}", b.customer.name(), b.brief())
        }
        Job::Restore { unit, .. } => format!("Next shift · Bring {unit} back online."),
        Job::Reopen => "Next shift · Restore power and open a working bay.".into(),
        Job::Welcome => "Next shift · Get a driver fully charged.".into(),
    }
}

impl ReturnVisits {
    pub fn progress(&self, site: SiteId) -> Option<String> {
        let visit = self.jobs.get(&site)?;
        let phase = visit.phase;
        Some(match (&visit.job, phase) {
            (_, Phase::Skipped) => return None,
            (Job::Booking(b), Phase::Offered) => format!("Offer · {}", b.brief()),
            (Job::Booking(b), Phase::Standing) => format!("Regulars · {}", b.brief()),
            (Job::Booking(b), Phase::Accepted) => {
                format!(
                    "{} · {}/{} by {} AM",
                    b.customer.name(),
                    visit.served(),
                    b.count,
                    b.deadline
                )
            }
            (Job::Booking(b), Phase::Met) => format!("{} · All ready on time", b.customer.name()),
            (Job::Booking(b), Phase::Missed(_)) => format!(
                "{} · {}/{} on time",
                b.customer.name(),
                visit.served(),
                b.count
            ),
            (Job::Welcome, Phase::Met) => "Customer fully charged".into(),
            (_, Phase::Met) => "Back online · Goal complete".into(),
            (Job::Restore { removed: true, .. }, _) => "Replace the missing charger".into(),
            (Job::Restore { unit, .. }, _) => format!("Restore {unit}"),
            (Job::Reopen, _) => "Open a working bay".into(),
            (Job::Welcome, _) => "Finish a charge".into(),
        })
    }

    pub fn card(&self, site: SiteId) -> Option<VisitCard> {
        let v = self.jobs.get(&site)?;
        let pending = v.phase == Phase::Offered;
        let (title, detail, action) = match (&v.job, v.phase) {
            (_, Phase::Skipped) => return None,
            (Job::Booking(b), phase) => {
                let name = b.customer.name();
                let (detail, action) = match phase {
                    Phase::Offered => (
                        format!(
                            "{}. Arrivals start at midnight. Earn a {} and regular bookings.",
                            b.service(),
                            b.customer.reward()
                        ),
                        "Take booking",
                    ),
                    Phase::Standing => (
                        format!(
                            "{}. Your regulars arrive at midnight unless you skip today.",
                            b.service()
                        ),
                        "",
                    ),
                    Phase::Accepted if v.dispatched == 0 => {
                        (format!("{}. Booked for midnight.", b.service()), "")
                    }
                    Phase::Accepted => (
                        format!(
                            "{}. {} arrived, {} charged in full.",
                            b.service(),
                            v.dispatched,
                            v.served()
                        ),
                        "",
                    ),
                    Phase::Met => (v.result(*b), ""),
                    Phase::Missed(_) => (
                        format!("{} You'll get another chance.", v.shortfall(*b)),
                        "",
                    ),
                    Phase::Skipped => unreachable!(),
                };
                (name.to_string(), detail, action)
            }
            (Job::Welcome, Phase::Met) => (
                "Charge complete".into(),
                "A driver got the full charge they requested.".into(),
                "",
            ),
            (_, Phase::Met) => (
                "Back online".into(),
                "The bay is ready for customers again.".into(),
                "",
            ),
            (
                Job::Restore {
                    unit,
                    removed: true,
                    ..
                },
                _,
            ) => (
                "Replace the charger".into(),
                format!("Install a working charger in the bay where you removed {unit}."),
                if pending { "Take job" } else { "" },
            ),
            (Job::Restore { unit, fault, .. }, _) => {
                let guidance = match fault {
                    Some(f) if f.requires_technician() => {
                        "Send help from the charger controls. Repairs progress during service."
                    }
                    Some(_) => "Use the charger controls to clear the fault during service.",
                    None => "Enable it in the charger controls to restore service.",
                };
                let reason = fault.map_or("Disabled", |f| f.display_name());
                (
                    format!("Restore {unit}"),
                    format!("{reason} · {guidance}"),
                    "Show charger",
                )
            }
            (Job::Reopen, _) => (
                "Open a working bay".into(),
                "Restore site power and have a working charger. Fast chargers need a transformer."
                    .into(),
                if pending { "Take job" } else { "" },
            ),
            (Job::Welcome, _) => (
                "Finish a charge".into(),
                "Deliver the full energy requested by one driver before closing.".into(),
                if pending { "Take job" } else { "" },
            ),
        };
        Some(VisitCard {
            title,
            detail,
            action,
            can_skip: v.can_skip(),
            pending,
            recovery_pad: if let Job::Restore { pad, .. } = v.job {
                Some(pad)
            } else {
                None
            },
        })
    }
}
