//! Choose who will do the work first. Browse parts and finishes on their own pages.
use super::*;
use crate::live::{
    connector_icon::Plug,
    connector_status::{Condition, Severity},
};
use kilowatt_tycoon::ui::input::Button;

pub(super) fn decision(
    p: &mut ChildSpawnerCommands,
    ui: &Style,
    s: &Session,
    small: bool,
    portrait: bool,
) {
    let w = s.work();
    let title = match s.quote_page {
        QuotePage::Service if w.quote.fault.is_some() => format!("Reopen bay {:02}", s.number),
        QuotePage::Service => format!("Service bay {:02}", s.number),
        QuotePage::Parts => s.label(PartsAndCosts),
        QuotePage::Customize => s.label(CustomizeCable),
    };
    p.spawn(row(9.)).with_children(|r| {
        if s.quote_page == QuotePage::Service {
            r.spawn(ui.icon("wrench", 22., GOLD));
        }
        r.spawn(ui.label(title, if small { 20. } else { 22. }, PAPER));
        let action = if s.quote_page == QuotePage::Service {
            PartsAndCosts
        } else {
            BackToQuote
        };
        ui.small(r, &s.label(action), action, false);
    });
    if let Some((message, _)) = s.note {
        p.spawn(ui.label(message, 14., WARNING));
    }
    match s.quote_page {
        QuotePage::Service => {
            tasks(p, ui, s);
            overview(p, ui, s);
            if w.head != w.quote.target && w.quote.fault.is_some() {
                p.spawn(ui.label(
                    format!(
                        "Select cable {} in Parts & costs to clear the fault.",
                        HEAD[w.quote.target]
                    ),
                    14.,
                    GOLD,
                ));
            }
            if s.practice {
                p.spawn(ui.label(
                    "Practice only. Your company save stays unchanged.",
                    13.,
                    DIM,
                ));
            }
            for (action, key) in s.numbered_actions() {
                if action == Exit && actions::offers_hints(s) {
                    p.spawn(row(8.)).with_children(|r| {
                        r.spawn(Node {
                            flex_grow: 1.,
                            flex_basis: px(0.),
                            min_width: px(0.),
                            ..default()
                        })
                        .with_children(|slot| ui.action(slot, s, action, key, small));
                        actions::hints(r, ui, s, portrait);
                    });
                } else {
                    ui.action(p, s, action, key, small);
                }
            }
        }
        QuotePage::Parts => {
            cable(p, ui, s);
            sheet(p, ui, s);
            cart::manifest(p, ui, s);
            if w.power.rack.degraded(w.power.spec.count) {
                p.spawn(ui.label("Restoring full rack power is optional.", 14., DIM));
            }
            if s.can_hire() {
                p.spawn(ui.label("Technician bills on completion.", 14., DIM));
            }
        }
        QuotePage::Customize => customize(p, ui, s),
    }
    if portrait {
        p.spawn((Live::Station, ui.label("", 14., MINT)));
    }
}

fn tasks(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session) {
    let w = s.work();
    let available = s.occupancy == BayStatus::Free;
    if w.power.spec.count > 0 && w.quote.fault.is_none() && (available || s.can_defer) {
        p.spawn(row(5.)).with_children(|r| {
            for choice in [ServiceTask::Cable, ServiceTask::Power, ServiceTask::Filter] {
                let a = Do(Action::Plan(choice));
                ui.small(r, &s.label(a), a, choice == w.power.task);
            }
        });
    }
}

pub(super) fn sheet(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session) {
    let w = s.work();
    let task = w.power.task;
    let available = s.occupancy == BayStatus::Free;
    if !s.cable_brief() {
        tasks(p, ui, s);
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
            if w.power.rack.degraded(w.power.spec.count) {
                rack_card(p, ui, s, false);
            }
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
        if !s.cable_brief() || call.head != w.head {
            ui.metric(p, "Technician", scope, PAPER);
        }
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
        if s.cable_brief() {
            ui.metric(
                p,
                "Technician total",
                format!("Up to {}", price(call.total())),
                color,
            );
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

pub(super) fn condition(s: &Session, i: usize) -> Condition {
    let w = s.work();
    let fault = w.quote.fault.filter(|_| i == w.quote.target);
    Condition::new(s.leads.standard(i), w.original[i], fault, s.cut)
}

// The service page shows what is actually on the cabinet. Only the parts
// page changes the chosen lead, so these readings have no button treatment.
fn overview(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session) {
    if s.leads.b.is_none() {
        return selected(p, ui, s);
    }
    p.spawn(row(6.)).with_children(|r| {
        for (i, head) in HEAD.iter().enumerate() {
            let family = s.leads.standard(i);
            let state = condition(s, i);
            r.spawn(Node {
                flex_grow: 1.,
                flex_basis: px(0.),
                min_width: px(0.),
                height: px(43.),
                align_items: AlignItems::Center,
                column_gap: px(6.),
                ..default()
            })
            .with_children(|slot| {
                slot.spawn(Plug(family).icon(38.));
                slot.spawn(col(1.)).with_children(|lines| {
                    lines.spawn(ui.label(format!("Cable {head} · {}", family.name()), 14., PAPER));
                    lines.spawn((
                        Name::new(format!("Reading/Garage/Cable{head}")),
                        ui.label(state.reading(), 14., state.color()),
                    ));
                });
                if state.severity >= Severity::Urgent {
                    slot.spawn(ui.icon("warning", 16., state.color()));
                }
            });
        }
    });
}

fn selected(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session) {
    let i = s.work().head;
    let family = s.leads.standard(i);
    let state = condition(s, i);
    let head = if s.leads.b.is_some() {
        [" A", " B"][i]
    } else {
        ""
    };
    p.spawn(row(9.)).with_children(|r| {
        r.spawn(Plug(family).icon(42.));
        r.spawn((
            ui.label(format!("Cable{head}  ·  {}", family.name()), 16., PAPER),
            Node {
                flex_grow: 1.,
                ..default()
            },
        ));
        if state.severity >= Severity::Urgent {
            r.spawn(ui.icon("warning", 17., state.color()));
        }
        r.spawn((
            Name::new(format!("Reading/Garage/Cable{}", HEAD[i])),
            ui.label(state.reading(), 15., state.color()),
        ));
    });
}

fn cable(q: &mut ChildSpawnerCommands, ui: &Style, s: &Session) {
    let w = s.work();
    if w.count == 1 {
        selected(q, ui, s);
    } else {
        q.spawn(row(6.)).with_children(|r| {
            for (i, head) in HEAD.iter().enumerate().take(w.count) {
                let family = s.leads.standard(i);
                let state = condition(s, i);
                let title = format!("{head} · {}", family.name());
                let (face, ink) = if w.head == i {
                    let face = match state.severity {
                        Severity::Normal => ButtonFace::SELECTED,
                        Severity::Worn => ButtonFace::PRIMARY,
                        Severity::Urgent | Severity::Failed => ButtonFace::new(WARNING, WARNING),
                    };
                    (face, INK)
                } else {
                    (ButtonFace::connector(state.severity), PAPER)
                };
                let state = state.reading();
                r.spawn((
                    Button,
                    Name::new(format!("{title} · {state}")),
                    Do(Action::Select(i)),
                    face,
                    Node {
                        height: px(52.),
                        flex_grow: 1.,
                        flex_basis: px(0.),
                        min_width: px(0.),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        column_gap: px(8.),
                        border: ButtonFace::border(),
                        border_radius: BorderRadius::all(px(8.)),
                        ..default()
                    },
                    face.paint(Interaction::None),
                ))
                .with_children(|tile| {
                    tile.spawn(Plug(family).icon(37.));
                    tile.spawn((col(0.), Pickable::IGNORE))
                        .with_children(|lines| {
                            lines.spawn(ui.label(title, 14., ink));
                            lines.spawn(ui.label(state, 13., ink));
                        });
                });
            }
        });
    }
    q.spawn(row(6.)).with_children(|r| {
        ui.small(r, &s.label(CustomizeCable), CustomizeCable, false);
    });
    parts_price(q, ui, w);
    if w.head == w.quote.target && w.quote.hardware > w.quote.net {
        ui.metric(
            q,
            "Warranty credit",
            price(w.quote.hardware - w.quote.net),
            MINT,
        );
    }
}

fn customize(q: &mut ChildSpawnerCommands, ui: &Style, s: &Session) {
    let w = s.work();
    selected(q, ui, s);
    ui.metric(q, "Charger finish", "Included".into(), DIM);
    q.spawn(row(6.)).with_children(|r| {
        for i in 0..3 {
            let a = Do(Action::Finish(i));
            ui.small(r, &s.label(a), a, w.finish == i);
        }
    });
    if w.guides[w.head] {
        q.spawn(ui.label("Swivel guide installed", 14., MINT));
    } else {
        q.spawn(row(6.)).with_children(|r| {
            let action = if w.stock[w.head] {
                "Remove swivel guide"
            } else {
                "Add swivel guide"
            };
            let sign = if w.stock[w.head] { "−" } else { "+" };
            ui.small(
                r,
                &format!("{action}    {sign}{}", price(GUIDE_PRICE)),
                Do(Action::Upgrade),
                w.stock[w.head],
            );
        });
    }
    q.spawn(ui.label(
        "Swivel guides reduce latch wear by 30% and wave flex by 45%.",
        13.,
        DIM,
    ));
    parts_price(q, ui, w);
}

fn parts_price(q: &mut ChildSpawnerCommands, ui: &Style, w: &Work) {
    q.spawn(spaced()).with_children(|r| {
        r.spawn((
            Name::new("Reading/Garage/Lead"),
            ui.label(format!("Cable {} parts", HEAD[w.head]), 13., DIM),
        ));
        r.spawn((
            Name::new("Reading/Garage/Parts"),
            ui.label(price(w.next_price()), 14., PAPER),
        ));
    });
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
    let face = if diy {
        ButtonFace::PRIMARY
    } else if s.affordable {
        ButtonFace::SERVICE
    } else {
        ButtonFace::Disabled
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
        face,
        Name::new(label.clone()),
        Node {
            border_radius: BorderRadius::all(px(8.)),
            border: ButtonFace::border(),
            height: px(if small { 47. } else { 59. }),
            padding: UiRect::horizontal(px(if small { 7. } else { 11. })),
            ..spaced()
        },
        face.paint(Interaction::None),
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
        if diy || s.affordable {
            ui.shortcut(r, if diy { "Enter" } else { "T" }, accent);
        } else {
            r.spawn(ui.icon("lock", 15., DIM));
        }
    });
}
