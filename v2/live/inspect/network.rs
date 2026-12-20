//! Additional meter readings and operations in the normal charger inspector.
//! Bind to the occupant, installation and grant seen when painting the button.
use super::*;
use kilowatt_tycoon::network::{Action as GameAction, Cabinet, Displayed, Session};
use kilowatt_tycoon::ui::input::Interaction;
use kwt_server::{ChargerStatus, Contact, Input, Outlet};

pub(super) fn status(outlet: &Outlet) -> Option<(&'static str, Color)> {
    if outlet.isolated {
        return Some(if outlet.breaker_open {
            ("Breaker open", WARNING)
        } else if outlet.restart.is_some() {
            ("Restarting", GOLD)
        } else {
            ("Main breaker open", WARNING)
        });
    }
    Some(match outlet.status {
        ChargerStatus::Connected if outlet.awaiting_admission => ("Awaiting admission", GOLD),
        ChargerStatus::Connected => ("Connected", MINT),
        ChargerStatus::Reserved => ("Reserved", GOLD),
        ChargerStatus::Suspended => ("Suspended", GOLD),
        ChargerStatus::Unavailable => ("Unavailable", MUTED),
        // The regular inspector already covers these, including repair detail.
        ChargerStatus::Available | ChargerStatus::Charging | ChargerStatus::Faulted => return None,
    })
}

fn occupant(o: &Outlet) -> Option<&Contact> {
    o.contact.as_ref().filter(|c| {
        c.attempt.charger() == o.charger_id
            && c.attempt.number == o.attempt
            && c.session.is_none_or(|s| s.charger == o.charger_id)
    })
}

#[derive(Component)]
struct Reading;

#[derive(Component, Clone, Copy)]
enum Operation {
    Less,
    More,
    Limit,
    Clear,
    Enable,
    Breaker,
    Stop,
    Pause,
    Resume,
    Allow,
    Deny,
}

fn operator_cap(outlet: &Outlet) -> Option<f32> {
    outlet.constraints.get("operator").map(|limit| limit.kw)
}

fn meter_reading(outlet: &Outlet, tick: u64) -> String {
    let unit = outlet.charger_id.serial;
    let mut target = if let Some(contact) = occupant(outlet) {
        let visit: String = contact
            .visit
            .chars()
            .filter(|c| !c.is_control())
            .take(24)
            .collect();
        match contact.session {
            Some(s) => format!("Cabinet {unit}  ·  {visit}  ·  Session {}", s.serial),
            None => format!(
                "Cabinet {unit}  ·  {visit}  ·  Attempt {}",
                contact.attempt.number
            ),
        }
    } else {
        format!("Cabinet {unit}")
    };
    let remaining = |end: u64| {
        let seconds = end.saturating_sub(tick).div_ceil(kwt_server::HZ);
        format!("{}:{:02} left", seconds / 60, seconds % 60)
    };
    if let Some(hold) = &outlet.reservation {
        target.push_str(&format!("  ·  Reserved, {}", remaining(hold.until)));
    }
    // Never display a host-supplied source (it may contain partner IDs).
    // The shortest external deadline can change without the cap changing.
    let external = outlet
        .constraints
        .iter()
        .filter(|(name, _)| *name != "operator")
        .filter_map(|(_, cap)| cap.until)
        .min();
    for (name, expiry) in [
        (
            "Operator",
            outlet.constraints.get("operator").and_then(|cap| cap.until),
        ),
        ("External", external),
    ] {
        if let Some(end) = expiry {
            target.push_str(&format!("\n{name} limit   ·   {}", remaining(end)));
        }
    }
    let cap = match (outlet.limit, operator_cap(outlet)) {
        (_, Some(own)) if outlet.paused_session.is_some() => {
            format!("Paused  ·  Operator {own} kW")
        }
        (_, None) if outlet.paused_session.is_some() => "Paused".into(),
        (Some(active), Some(own)) if active != own => {
            return format!(
                "{target}\nEffective cap {active} kW  ·  Operator {own} kW\nMeter {:.1} Wh",
                outlet.wh
            );
        }
        (Some(active), None) => format!("External cap {active} kW"),
        (Some(active), _) => format!("Cap {active} kW"),
        (None, _) => "Uncapped".into(),
    };
    format!("{target}\n{cap}  ·  Meter {:.1} Wh", outlet.wh)
}

// Use the same displayed tick as the cabinet. A pad can be reused after
// a refit, so an outlet index alone must never select a historical invoice.
fn service_reading(
    calendar: &kwt_server::operations::Calendar,
    tech: &kilowatt_tycoon::network::Technician,
    outlet: &Outlet,
) -> Option<String> {
    use kwt_engine::technician::TechStatus;
    use kwt_server::operations::Status;
    let job = calendar
        .orders
        .values()
        .filter(|job| job.charger_id == outlet.charger_id)
        .max_by_key(|job| (job.filed, job.incident))?;
    let status = match job.status {
        Status::Requested => "Requested".into(),
        Status::Approved => "Booked".into(),
        Status::Travelling => "En route".into(),
        Status::OnSite => match tech.state {
            TechStatus::Repairing => match tech.remaining {
                Some(seconds) => format!("Repairing · {:.0} s left", seconds.ceil()),
                None => "Repairing".into(),
            },
            TechStatus::LeavingSite => "Finishing".into(),
            _ => "On site".into(),
        },
        Status::Resolved => "Complete".into(),
        Status::NeedsRetry => "Retry needed".into(),
        Status::Cancelled => "Cancelled".into(),
        Status::Reschedule => "Reschedule".into(),
    };
    let mut line = format!("Job {} · {status}", job.incident);
    if let Some(cents) = job.invoice_cents {
        line.push_str(&format!(" · ${:.2}", cents as f64 / 100.));
    }
    Some(line)
}

// The operator can only edit their own ceiling. An independently imposed
// ceiling still applies when this setting is raised or removed.
fn cap_change(op: Operation, outlet: &Outlet) -> Option<(&'static str, Option<f32>)> {
    let own = operator_cap(outlet);
    let kw = own.unwrap_or_else(|| {
        if outlet.paused_session.is_some() {
            outlet
                .constraints
                .values()
                .map(|c| c.kw)
                .fold(outlet.rating, f32::min)
        } else {
            outlet.limit.unwrap_or(outlet.rating).min(outlet.rating)
        }
    });
    match op {
        Operation::Less if kw > 0. => Some(("−10 kW", Some((kw - 10.).max(0.)))),
        Operation::More if own.is_some() && kw < outlet.rating => {
            Some(("+10 kW", Some((kw + 10.).min(outlet.rating))))
        }
        Operation::Limit if outlet.rating > 60. && own != Some(60.) => Some(("60 kW", Some(60.))),
        Operation::Clear if own.is_some() => Some(("Clear", None)),
        _ => None,
    }
}

#[derive(Component, Default)]
struct Binding {
    generation: u64,
    revision: Option<u32>,
    entity: Option<Entity>,
    installation: u64,
    site: u32,
    // An operator can change a power cap across visits. Admission and
    // stopping must still refer to the exact contact that was displayed.
    contact: Option<(usize, Contact)>,
    input: Option<Input>,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, press).add_systems(
        PostUpdate,
        paint.after(style_buttons).before(UiSystems::Prepare),
    );
}

pub(super) fn controls(parent: &mut ChildSpawnerCommands, font: &Handle<Font>) {
    use Operation::*;
    parent.spawn((
        Reading,
        Name::new("Inspector/Meter"),
        label(font, "", 13., DIM),
    ));
    for group in [
        &[
            (Less, "Lower cap"),
            (More, "Raise cap"),
            (Limit, "Limit to 60 kW"),
            (Clear, "Clear cap"),
        ][..],
        &[
            (Enable, "Toggle availability"),
            (Breaker, "Toggle charger breaker"),
        ],
        &[
            (Pause, "Pause charging"),
            (Resume, "Resume charging"),
            (Stop, "Stop charging"),
            (Allow, "Admit visit"),
            (Deny, "Decline visit"),
        ],
    ] {
        parent.spawn(row()).with_children(|buttons| {
            for &(key, name) in group {
                buttons
                    .spawn((button(true, 30.), key, Name::new(name), Binding::default()))
                    .with_child(label(font, "", 13., PAPER));
            }
        });
    }
}

fn press(
    mut session: ResMut<Session>,
    shown: Option<Res<Displayed>>,
    menus: Query<&RadialMenu, With<DockedInspector>>,
    buttons: Query<(&Interaction, &Operation, &Binding), Changed<Interaction>>,
) {
    let (Some(shown), Ok(menu)) = (shown, menus.single()) else {
        return;
    };
    for (interaction, op, b) in &buttons {
        if *interaction != Interaction::Pressed
            || b.generation != session.generation()
            || b.revision != session.control().map(|c| c.revision)
            || Some(menu.charger_entity) != b.entity
            || (shown.0.id, shown.0.installation) != (b.site, b.installation)
            || b.contact.as_ref().is_some_and(|(index, expected)| {
                shown.0.outlets.get(*index).and_then(occupant) != Some(expected)
            })
        {
            continue;
        }
        let Some(input) = b.input.clone() else {
            continue;
        };
        if let Input::Limit { outlet, kw, .. } = &input
            && shown
                .0
                .outlets
                .get(*outlet)
                .and_then(|o| cap_change(*op, o))
                .map(|(_, limit)| limit)
                != Some(*kw)
        {
            continue;
        }
        let _ = session.act(b.site, GameAction::Operate { input });
    }
}

#[allow(clippy::type_complexity)]
fn paint(
    session: Res<Session>,
    shown: Option<Res<Displayed>>,
    menus: Query<&RadialMenu, With<DockedInspector>>,
    cabinets: Query<&Cabinet>,
    mut buttons: Query<(&Operation, &mut Binding, &mut Node, &Children)>,
    mut labels: Query<(&mut Text, &mut TextColor, Has<Reading>)>,
) {
    use Operation::*;
    let (Some(shown), Ok(menu)) = (shown, menus.single()) else {
        return;
    };
    let site = &shown.0;
    let Ok(&Cabinet(outlet)) = cabinets.get(menu.charger_entity) else {
        return;
    };
    let Some(o) = site.outlets.get(outlet) else {
        return;
    };
    let mut reading = meter_reading(o, site.tick);
    if let Some(frame) = session.displayed_frame()
        && let Some(progress) = service_reading(&frame.calendar, &site.technician, o)
    {
        reading.push('\n');
        reading.push_str(&progress);
    }
    for (mut text, _, is_reading) in &mut labels {
        if is_reading && text.0 != reading {
            text.0.clone_from(&reading);
        }
    }
    let off = o.disabled || o.withdrawing;
    let contact = occupant(o);
    for (op, mut b, mut node, children) in &mut buttons {
        b.input = None;
        node.display = Display::None;
        if !session.can_operate() {
            continue;
        }
        let (name, color, input) = match op {
            Less | More | Limit | Clear => {
                let Some((label, kw)) = cap_change(*op, o) else {
                    continue;
                };
                (
                    label,
                    PAPER,
                    Input::Limit {
                        outlet,
                        kw,
                        until: None,
                    },
                )
            }
            Breaker => (
                if o.breaker_open {
                    "Close breaker"
                } else {
                    "Open breaker"
                },
                if o.breaker_open { MINT } else { WARNING },
                Input::Breaker {
                    outlet,
                    open: !o.breaker_open,
                },
            ),
            Enable if !o.isolated => (
                if off { "Enable" } else { "Disable" },
                PAPER,
                Input::Availability {
                    outlet,
                    enabled: off,
                },
            ),
            Pause | Resume
                if !o.isolated && o.charging && contact.is_some_and(|c| c.session.is_some()) =>
            {
                let suspended = matches!(op, Pause);
                if o.paused_session.is_some() == suspended {
                    continue;
                }
                (
                    if suspended { "Pause" } else { "Resume" },
                    if suspended { GOLD } else { MINT },
                    Input::SetSuspended {
                        outlet,
                        attempt: o.attempt,
                        suspended,
                    },
                )
            }
            Stop if !o.isolated && o.charging && contact.is_some_and(|c| c.session.is_some()) => (
                "Stop charge",
                WARNING,
                Input::Stop {
                    outlet,
                    attempt: o.attempt,
                },
            ),
            Allow | Deny if o.awaiting_admission => {
                let Some(fitted) = contact.filter(|c| c.session.is_none()) else {
                    continue;
                };
                let allow = matches!(op, Allow);
                if allow && off {
                    continue;
                }
                (
                    if allow { "Admit" } else { "Decline" },
                    if allow { MINT } else { WARNING },
                    Input::Admission {
                        outlet,
                        visit: fitted.visit.clone(),
                        attempt: fitted.attempt.number,
                        allow,
                    },
                )
            }
            _ => continue,
        };
        *b = Binding {
            generation: session.generation(),
            revision: session.control().map(|c| c.revision),
            entity: Some(menu.charger_entity),
            installation: site.installation,
            site: site.id,
            contact: match op {
                Allow | Deny | Stop | Pause | Resume => contact.cloned().map(|c| (outlet, c)),
                _ => None,
            },
            input: Some(input),
        };
        node.display = Display::Flex;
        if let Ok((mut text, mut tint, _)) = labels.get_mut(children[0]) {
            if text.0 != name {
                text.0 = name.into();
            }
            tint.set_if_neq(TextColor(color));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadlines_follow_the_displayed_tick_and_keep_host_source_names_private() {
        let mut outlet = Outlet::default();
        for (source, seconds) in [("operator", 91), ("partner-42", 15)] {
            outlet.constraints.insert(
                source.into(),
                kwt_server::PowerConstraint {
                    kw: 40.,
                    until: Some(seconds * kwt_server::HZ),
                },
            );
        }
        let text = meter_reading(&outlet, 10 * kwt_server::HZ);
        assert!(text.contains("Operator limit   ·   1:21 left"));
        assert!(text.contains("External limit   ·   0:05 left"));
        assert!(!text.contains("partner-42"));
        outlet.constraints.remove("operator");
        let text = meter_reading(&outlet, 12 * kwt_server::HZ);
        assert!(!text.contains("Operator limit"));
        assert!(text.contains("External limit   ·   0:03 left"));
    }

    #[test]
    fn cap_controls_edit_only_the_operator_setting() {
        use Operation::*;
        let mut o = Outlet::default();
        o.rating = 150.;
        o.limit = Some(60.);
        // An effective reading alone never grants control of a ceiling.
        assert!(meter_reading(&o, 0).contains("External cap 60 kW"));
        assert_eq!(cap_change(Less, &o), Some(("−10 kW", Some(50.))));
        assert_eq!(cap_change(Clear, &o), None);

        let cap = |kw| kwt_server::PowerConstraint { kw, until: None };
        o.constraints.insert("external".into(), cap(40.));
        o.limit = Some(40.);
        assert!(meter_reading(&o, 0).contains("External cap 40 kW"));
        assert_eq!(cap_change(Less, &o), Some(("−10 kW", Some(30.))));
        assert_eq!(cap_change(More, &o), None);
        assert_eq!(cap_change(Clear, &o), None);

        o.constraints.insert("operator".into(), cap(60.));
        let text = meter_reading(&o, 0);
        assert!(text.contains("Effective cap 40 kW") && text.contains("Operator 60 kW"));
        assert_eq!(cap_change(Less, &o), Some(("−10 kW", Some(50.))));
        assert_eq!(cap_change(More, &o), Some(("+10 kW", Some(70.))));
        assert_eq!(cap_change(Limit, &o), None);
        assert_eq!(cap_change(Clear, &o), Some(("Clear", None)));

        o.constraints.clear();
        o.limit = Some(0.);
        o.paused_session = Some(kwt_server::SessionId {
            charger: o.charger_id,
            serial: 1,
        });
        assert!(meter_reading(&o, 0).contains("Paused"));
        assert_eq!(cap_change(Clear, &o), None);
        assert_eq!(cap_change(Less, &o), Some(("−10 kW", Some(140.))));
    }
}
