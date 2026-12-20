//! Keep the selected job, parts estimate and booking decision together.
use super::*;
use kilowatt_tycoon::ui::input::Button;

pub(super) fn decision(
    p: &mut ChildSpawnerCommands,
    ui: &Style,
    s: &Session,
    small: bool,
    portrait: bool,
) {
    let w = s.work();
    let target = HEAD[w.quote.target];
    p.spawn(row(9.)).with_children(|r| {
        r.spawn(ui.icon("wrench", 22., GOLD));
        r.spawn(ui.label(
            format!("Reopen bay {:02}", s.number),
            if small { 21. } else { 24. },
            PAPER,
        ));
    });
    let issue = match w.quote.fault {
        Some(FaultType::CableTheft) => "missing",
        _ if s.cut => "cut",
        _ => "damaged",
    };
    p.spawn(ui.label(
        format!("Cable {target} is {issue}. Choose who will replace it."),
        16.,
        PAPER,
    ));
    if let Some((message, _)) = s.note {
        p.spawn(ui.label(message, 14., WARNING));
    }
    if w.head != w.quote.target {
        p.spawn(ui.label(
            format!(
                "Cable {} is the spare. Select {target} to clear the fault.",
                HEAD[w.head]
            ),
            14.,
            GOLD,
        ));
    }
    for (action, key) in s.numbered_actions() {
        ui.action(p, s, action, key, small);
    }
    p.spawn(row(6.)).with_children(|r| {
        ui.small(r, &s.label(PartsAndCosts), PartsAndCosts, s.parts_expanded);
    });
    if s.parts_expanded {
        cart::manifest(p, ui, s);
        sheet(p, ui, s);
        if w.power.rack.degraded(w.power.spec.count) {
            p.spawn(ui.label("Restoring full rack power is optional.", 14., DIM));
        }
        if s.can_hire() {
            p.spawn(ui.label("Technician bills on completion.", 14., DIM));
        }
    }
    if portrait {
        p.spawn((Live::Station, ui.label("", 14., MINT)));
    }
}

pub(super) fn sheet(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session) {
    let w = s.work();
    let task = w.power.task;
    let available = s.occupancy == BayStatus::Free;
    if w.power.spec.count > 0 && w.quote.fault.is_none() && (available || s.can_defer) {
        p.spawn(row(5.)).with_children(|r| {
            for choice in [ServiceTask::Cable, ServiceTask::Power, ServiceTask::Filter] {
                let a = Do(Action::Plan(choice));
                ui.small(r, &s.label(a), a, choice == task);
            }
        });
    }
    match task {
        ServiceTask::Filter => {
            let rack = w.power.rack;
            let color = if rack.filter_due() { GOLD } else { PAPER };
            ui.metric(
                p,
                "Airflow now",
                format!("{:.0}%", rack.airflow() * 100.),
                color,
            );
            if rack.filter.dirtiest().is_some() {
                ui.metric(
                    p,
                    "DIY sweep",
                    format!("Free  ·  {:.0}% airflow", rack.airflow_after_sweep() * 100.),
                    MINT,
                );
            } else {
                ui.metric(p, "DIY inspection", "Free".into(), MINT);
            }
            if rack.filter.embedded > 0. {
                ui.metric(
                    p,
                    "DIY replacement",
                    format!("0% dust  ·  ${:.0}", w.power.spec.filter_price()),
                    DIM,
                );
            }
        }
        ServiceTask::Power => {
            rack_card(p, ui, s, available);
            ui.metric(p, "Reset", "Free".into(), MINT);
            ui.metric(
                p,
                "New module",
                format!("${:.0} each", w.power.spec.module_price()),
                GOLD,
            );
        }
        ServiceTask::Cable if available => {
            rack_card(p, ui, s, false);
            p.spawn(col(7.)).with_children(|q| cable(q, ui, s));
        }
        ServiceTask::Cable => {
            ui.metric(
                p,
                &format!("Cable {}", HEAD[w.quote.target]),
                format!("${:.0} to replace", w.next_price()),
                GOLD,
            );
        }
    }
    if !available {
        p.spawn(ui.label(
            if s.can_defer {
                "Hold for DIY or book a technician after this visit."
            } else if s.reservation.is_some() {
                "Your reservation stays in place."
            } else {
                "Bay reserved. No new bookings until you leave."
            },
            14.,
            MINT,
        ));
    }
    if s.can_hire()
        && let Some(call) = s.estimate
    {
        let scope = match call.task {
            ServiceTask::Cable => format!("Cable {}", HEAD[call.head]),
            ServiceTask::Filter if call.replace_filter => "New filter".into(),
            ServiceTask::Filter => "Clean filter".into(),
            ServiceTask::Power => match call.replacements() {
                0 => "Reset rack".into(),
                1 => "1 new module".into(),
                count => format!("{count} new modules"),
            },
        };
        let scope = if call.parts > 0. {
            format!("{scope}  ·  {}", price(call.parts))
        } else {
            scope
        };
        ui.metric(p, "Technician", scope, PAPER);
        if let Some(reason) = call.rate.reason() {
            ui.metric(
                p,
                &reason,
                format!("{}× labour", call.rate.multiplier()),
                GOLD,
            );
        }
        let color = if s.affordable { PAPER } else { WARNING };
        if call.minimum_work_minutes > 0 {
            let travel = call.travel_cost();
            ui.metric(
                p,
                "Labour minimum",
                format!(
                    "{} min  ·  {}",
                    call.minimum_work_minutes,
                    price(call.labour() - travel)
                ),
                color,
            );
            if call.travel > 0. {
                ui.metric(p, "Travel", price(travel), color);
            }
        } else {
            let labour = if call.travel > 0. {
                "Travel + labour"
            } else {
                "On-site labour"
            };
            ui.metric(p, labour, price(call.labour()), color);
        }
    }
    if s.practice {
        p.spawn(ui.label(
            "Practice only. Your company save stays unchanged.",
            13.,
            DIM,
        ));
    }
}

fn cable(q: &mut ChildSpawnerCommands, ui: &Style, s: &Session) {
    let w = s.work();
    q.spawn(row(6.)).with_children(|r| {
        for i in 0..w.count {
            let family = s.leads.standard(i);
            let state = if i == w.quote.target && s.cut {
                if w.quote.fault == Some(FaultType::CableTheft) {
                    "Missing".into()
                } else {
                    "Cut".into()
                }
            } else if let Some(issue) = w.original[i].issue(family) {
                issue.to_string()
            } else {
                format!("{}% worn", LeadWear::display_percent(w.original[i].wear()))
            };
            ui.small(
                r,
                &format!("{} · {}   ·   {state}", HEAD[i], family.name()),
                Do(Action::Select(i)),
                w.head == i,
            );
        }
    });
    q.spawn(row(6.)).with_children(|r| {
        for i in 0..3 {
            let a = Do(Action::Finish(i));
            ui.small(r, &s.label(a), a, w.finish == i);
        }
    });
    if !w.guides[w.head] {
        q.spawn(row(6.)).with_children(|r| {
            ui.small(
                r,
                if w.stock[w.head] {
                    "Swivel selected    +$85   ·   Remove"
                } else {
                    "Add swivel guide    +$85"
                },
                Do(Action::Upgrade),
                w.stock[w.head],
            );
        });
    }
    if w.stock[w.head] {
        q.spawn(ui.label("30% less latch wear, 45% less wave flex", 13., MINT));
    }
    if w.quote.hardware > w.quote.net {
        ui.metric(
            q,
            "Warranty credit",
            format!("\u{24}{:.0}", w.quote.hardware - w.quote.net),
            MINT,
        );
    }
}

fn price(amount: f32) -> String {
    if (amount.round() - amount).abs() < 0.005 {
        crate::live::deck::money(amount.round())
    } else {
        format!("${amount:.2}")
    }
}

/// Put both the commitment and the price on the actual tap targets.
/// The on-cabinet sheet remains available for the parts breakdown.
pub(super) fn role(
    p: &mut ChildSpawnerCommands,
    ui: &Style,
    s: &Session,
    action: ButtonAction,
    call: ServiceCall,
    small: bool,
) {
    let diy = action == Hero;
    let label = s.label(action);
    let note = if diy {
        match call.task {
            ServiceTask::Cable if s.cable_brief() => {
                format!("{} parts  ·  Do the work yourself", price(call.parts))
            }
            ServiceTask::Cable => format!("{} parts  ·  No labour", price(call.parts)),
            ServiceTask::Filter => "Clean for free  ·  Parts extra".into(),
            ServiceTask::Power => "Reset for free  ·  Parts extra".into(),
        }
    } else if !s.affordable {
        format!("{}  ·  Short on cash", price(call.total()))
    } else {
        let how = if s.occupancy == BayStatus::Free {
            "Keep managing"
        } else {
            "After visit"
        };
        format!("Up to {}  ·  {how}", price(call.total()))
    };
    let color = if diy { INK } else { PAPER };
    let fill = if diy {
        GOLD
    } else {
        Color::srgb_u8(22, 66, 68)
    };
    let accent = if diy {
        INK.with_alpha(0.83)
    } else if s.affordable {
        MINT
    } else {
        WARNING
    };
    p.spawn((
        Button,
        action,
        Ink(fill),
        Name::new(label.clone()),
        Node {
            border_radius: BorderRadius::all(px(8.)),
            height: px(if small { 47. } else { 59. }),
            padding: UiRect::horizontal(px(if small { 9. } else { 13. })),
            ..spaced()
        },
        BackgroundColor(fill),
    ))
    .with_children(|r| {
        if !small {
            r.spawn(ui.icon(if diy { "wrench" } else { "clock" }, 22., accent));
        }
        r.spawn((
            Node {
                flex_grow: 1.,
                min_width: px(0.),
                ..col(2.)
            },
            Pickable::IGNORE,
        ))
        .with_children(|words| {
            words.spawn(ui.label(label, if small { 14. } else { 17. }, color));
            words.spawn(ui.label(note, if small { 12. } else { 14. }, accent));
        });
        r.spawn(ui.label(if diy { "Enter" } else { "T" }, 12., accent));
    });
}
