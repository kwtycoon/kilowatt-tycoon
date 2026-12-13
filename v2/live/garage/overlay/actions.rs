//! Keep every choice within reach of the work. The status sheet holds
//! readings and the quote, while tools and dispatch share one control area.
use super::*;
use kilowatt_tycoon::ui::input::{Button, Interaction};

pub(super) const BASE: f32 = 172.;

pub(super) fn modal(s: &Session) -> bool {
    s.paused || s.incident() || s.work().status == Status::Warning
}

pub(super) fn choosing(s: &Session) -> bool {
    let w = s.work();
    !s.briefing
        && !s.packing()
        && !s.wide
        && !s.travelling()
        && !modal(s)
        && w.location == Location::Panel
        && w.directory
        && !w.off
        && w.remaining <= 0.
        && !w.complete()
}

fn breaker_keys(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session) {
    let w = s.work();
    let cols = s.panel_layout().columns().min(s.breakers.len()).max(1);
    let main = s.actions().0;
    p.spawn(col(4.)).with_children(|grid| {
        for (index, line) in s.breakers.chunks(cols).enumerate() {
            grid.spawn(row(4.)).with_children(|r| {
                let node = Node {
                    height: px(if s.breakers.len() > 12 { 32. } else { 42. }),
                    flex_basis: px(0.),
                    flex_grow: 1.,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                };
                let row_key = (w.board.row_switches() > 0).then_some((
                    Circuit::Row(index),
                    format!("Row {}", index + 1),
                    format!("R{}", index + 1),
                ));
                let bay_keys = line
                    .iter()
                    .map(|&(n, circuit)| (circuit, format!("Breaker {n:02}"), format!("{n:02}")));
                for (circuit, name, label) in row_key.into_iter().chain(bay_keys) {
                    let active = s.chosen && w.circuit == circuit;
                    let a = Do(Action::SelectCircuit(circuit));
                    let suggested = main == Some(a);
                    let is_row = matches!(circuit, Circuit::Row(_));
                    let affected =
                        s.chosen && !is_row && w.board.feeds(w.circuit, w.board.index(circuit));
                    let face = if active {
                        ButtonFace::SELECTED
                    } else if suggested {
                        ButtonFace::PRIMARY
                    } else if affected {
                        ButtonFace::SERVICE
                    } else if is_row {
                        ButtonFace::new(Color::srgb_u8(98, 63, 24), GOLD)
                    } else {
                        ButtonFace::STANDARD
                    };
                    let text = if active || suggested {
                        INK
                    } else if affected {
                        MINT
                    } else if is_row {
                        GOLD
                    } else {
                        PAPER
                    };
                    r.spawn((
                        Button,
                        a,
                        Name::new(name),
                        face,
                        face.paint(Interaction::None),
                        Node {
                            border_radius: BorderRadius::all(px(6.)),
                            border: ButtonFace::border(),
                            ..node.clone()
                        },
                    ))
                    .with_children(|key| {
                        key.spawn(ui.label(label, 16., text));
                        // The same short bar lives under the pilot on the
                        // actual breaker. Draw attention to a live customer.
                        let tint = if active || suggested {
                            INK
                        } else if affected {
                            GOLD
                        } else {
                            MINT
                        };
                        key.spawn((
                            BreakerPilot(circuit),
                            Node {
                                border_radius: BorderRadius::MAX,
                                position_type: PositionType::Absolute,
                                bottom: px(2.),
                                width: percent(47.),
                                height: px(3.),
                                ..default()
                            },
                            BackgroundColor(tint),
                            Pickable::IGNORE,
                        ));
                    });
                }
                // Spare ways preserve the physical directory's alignment.
                for _ in line.len()..cols {
                    r.spawn(node.clone());
                }
            });
        }
    });
}

fn actions(s: &Session) -> Vec<(ButtonAction, usize)> {
    let mut entries = s.numbered_actions();
    if choosing(s) {
        // The grid itself supplies the numbered actions. Preserve keyboard
        // slots and the Enter hint without printing a duplicate answer.
        entries.retain(|(a, _)| !matches!(a,Do(Action::SelectCircuit(c)) if *c!=Circuit::Main));
    }
    entries
}

fn board_title(s: &Session) -> String {
    let branch = if s.chosen {
        format!("{} selected", s.circuit_name(s.work().circuit))
    } else {
        "Select a breaker".into()
    };
    format!("Job   ·   Bay {:02}       {branch}", s.number)
}

fn action_grid(
    p: &mut ChildSpawnerCommands,
    ui: &Style,
    s: &Session,
    entries: &[(ButtonAction, usize)],
    cols: usize,
    small: bool,
) {
    for line in entries.chunks(cols) {
        p.spawn(row(8.)).with_children(|r| {
            for &(a, index) in line {
                r.spawn(Node {
                    flex_grow: 1.,
                    flex_basis: px(0.),
                    min_width: px(0.),
                    ..default()
                })
                .with_children(|slot| ui.action(slot, s, a, index, small));
            }
        });
    }
}

pub(super) fn offers_hints(s: &Session) -> bool {
    s.can_guide() && s.work().remaining <= 0. && !s.travelling() && !s.leaving()
}

// Keep the toggle out of the numbered choices. Showing a recommendation
// must never take a shortcut away from a repair step.
pub(super) fn hints(r: &mut ChildSpawnerCommands, ui: &Style, s: &Session, compact: bool) {
    let label = s.label(Guidance);
    let (face, ink) = if s.guided {
        (ButtonFace::SELECTED, INK)
    } else {
        (ButtonFace::STANDARD, PAPER)
    };
    r.spawn((
        Button,
        Guidance,
        Name::new(label.clone()),
        face,
        Node {
            border_radius: BorderRadius::all(px(8.)),
            border: ButtonFace::border(),
            height: px(if compact { 39. } else { 36. }),
            flex_shrink: 0.,
            padding: UiRect::horizontal(px(9.)),
            column_gap: px(6.),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        face.paint(Interaction::None),
    ))
    .with_children(|button| {
        button.spawn(ui.icon("help", 16., if s.guided { INK } else { GOLD }));
        button.spawn(ui.label(label, 14., ink));
        if !compact {
            ui.shortcut(button, "G", ink);
        }
    });
}

pub(super) fn portrait_actions(p: &mut ChildSpawnerCommands, ui: &Style, s: &Session, small: bool) {
    if s.leaving() && !s.paused {
        ui.small(p, "Stop packing", Pack, false);
        return;
    }
    if offers_hints(s) {
        p.spawn(spaced()).with_children(|r| {
            if s.briefing {
                r.spawn(ui.label("Who handles the job?", 16., PAPER));
            } else {
                r.spawn((
                    Clock,
                    ui.label("", 14., PAPER),
                    Node {
                        // The clock is populated after layout. Give it the
                        // rest of the row even when its text starts empty.
                        flex_basis: px(0.),
                        flex_grow: 1.,
                        min_width: px(0.),
                        ..default()
                    },
                ));
            }
            hints(r, ui, s, true);
        });
    } else if s.briefing && s.occupancy == BayStatus::Free {
        p.spawn(ui.label("Who handles the job?", 16., PAPER));
    }
    if choosing(s) {
        breaker_keys(p, ui, s);
        action_grid(p, ui, s, &actions(s), 2, true);
        return;
    }
    let entries = actions(s);
    if !s.briefing && !modal(s) && (entries.len() >= 4 || s.work().power.filter_out) {
        action_grid(p, ui, s, &entries, 2, true);
    } else {
        for (a, i) in entries {
            ui.action(p, s, a, i, small);
        }
    }
}

pub(super) fn dock(root: &mut ChildSpawnerCommands, ui: &Style, s: &Session, area: f32) {
    if modal(s) {
        return;
    }
    let w = s.work();
    let entries = actions(s);
    let moving = s.travelling() || w.remaining > 0. && !w.complete();
    let tool = s.tool;
    let heading = if s.briefing {
        if s.occupancy == BayStatus::Free {
            "Who handles the job?"
        } else {
            "Driver at the bay"
        }
    } else if s.leaving() {
        "Leaving repair"
    } else if s.packing() {
        "Unfinished repair"
    } else if w.complete() {
        "Job complete"
    } else if s.placing() {
        "Move the cart"
    } else if s.empty_at_bay() {
        "Out of cables"
    } else if let Some(run) = &s.delivery.run {
        run.label()
    } else if s.travelling() {
        "On the way"
    } else if tool.is_some() {
        "Tool in hand"
    } else if s.wide {
        "Station overview"
    } else if w.location == Location::Panel {
        "Power panel"
    } else {
        "Charger"
    };
    let picking = choosing(s);
    let width = match entries.len() {
        _ if picking => 1100_f32,
        _ if tool.is_some() => 885_f32,
        0 => 560.,
        1 => 510.,
        2 | 4 => 770.,
        _ => 1040.,
    }
    .min(area - 32.);
    root.spawn(Node {
        position_type: PositionType::Absolute,
        bottom: px(12.),
        width: percent(100.),
        justify_content: JustifyContent::Center,
        ..default()
    })
    .with_children(|r| {
        r.spawn((
            Name::new("Service actions"),
            Node {
                border_radius: BorderRadius::all(px(12.)),
                width: px(width),
                padding: UiRect::axes(px(14.), px(10.)),
                border: UiRect::all(px(1.)),
                ..col(8.)
            },
            badge(),
            FocusPolicy::Block,
            Interaction::None,
        ))
        .with_children(|panel| {
            if let Some(t) = tool {
                panel.spawn(row(14.)).with_children(|r| {
                    r.spawn(Node {
                        flex_grow: 1.,
                        flex_basis: px(0.),
                        ..col(6.)
                    })
                    .with_children(|left| {
                        instrument(left, ui, s, t, false);
                    });
                    r.spawn(Node {
                        width: px(263.),
                        ..col(7.)
                    })
                    .with_children(|right| {
                        ui.action(right, s, Apply, 0, false);
                        ui.action(right, s, PutDown, 1, false);
                    });
                });
                return;
            }
            panel.spawn(spaced()).with_children(|r| {
                if s.leaving() {
                    r.spawn((Live::ExitActivity, ui.label("", 16., PAPER)));
                    r.spawn(Node {
                        width: px(158.),
                        flex_shrink: 0.,
                        ..default()
                    })
                    .with_children(|slot| ui.small(slot, "Stop packing", Pack, false));
                    return;
                }
                let left = if picking {
                    board_title(s)
                } else if s.briefing {
                    heading.to_owned()
                } else if let Some(test) = w.measuring() {
                    use voltage::{Mode::*, Stage::*};
                    match test.stage() {
                        _ if test.detected() => "Stop   ·   Voltage present",
                        TryStart => "Checking restart",
                        Discharge => "DC discharge interval",
                        OpenHatch => "Opening rear hatch",
                        CloseHatch => "Closing rear hatch",
                        Prove(Ac) => "AC   ·   1 of 3   Prove meter",
                        Measure(Ac, ..) => "AC   ·   2 of 3   Test input",
                        Reprove(Ac) => "AC   ·   3 of 3   Recheck meter",
                        Prove(Dc) => "DC   ·   1 of 3   Prove meter",
                        Measure(Dc, ..) => "DC   ·   2 of 3   Test bus",
                        Reprove(Dc) => "DC   ·   3 of 3   Recheck meter",
                        Withdraw => "Removing leads",
                    }
                    .to_owned()
                } else if moving && !s.travelling() {
                    s.guidance()
                } else {
                    format!("{}   ·   Bay {:02}", heading, s.number)
                };
                r.spawn(ui.label(left, 16., PAPER));
                if s.briefing && s.occupancy == BayStatus::Free {
                    r.spawn(ui.label("Technician bills on completion", 15., DIM));
                } else if picking && matches!(s.actions().0, Some(Do(Action::SelectCircuit(_)))) {
                    r.spawn(ui.label("Enter   ·   Select highlighted breaker", 15., GOLD));
                } else if picking && s.chosen {
                    r.spawn((Live::Impact, ui.label("", 15., DIM)));
                } else if !s.briefing && !offers_hints(s) {
                    r.spawn(ui.label(format!("Playing as {}", s.name()), 15., MINT));
                }
                if offers_hints(s) {
                    hints(r, ui, s, false);
                }
            });
            if moving || s.leaving() {
                panel
                    .spawn((
                        Node {
                            border_radius: BorderRadius::MAX,
                            width: percent(100.),
                            height: px(5.),
                            ..default()
                        },
                        BackgroundColor(TILE),
                    ))
                    .with_child((
                        Progress,
                        Node {
                            border_radius: BorderRadius::MAX,
                            height: percent(100.),
                            ..default()
                        },
                        BackgroundColor(if w.measuring().is_some_and(|m| m.detected()) {
                            WARNING
                        } else {
                            MINT
                        }),
                    ));
                return;
            }
            if picking {
                panel.spawn(row(16.)).with_children(|r| {
                    r.spawn(Node {
                        flex_grow: 1.,
                        flex_basis: px(0.),
                        ..col(4.)
                    })
                    .with_children(|p| breaker_keys(p, ui, s));
                    r.spawn(Node {
                        width: px((width * 0.50).min(494.)),
                        ..col(6.)
                    })
                    .with_children(|p| action_grid(p, ui, s, &entries, 2, true));
                });
            } else {
                let cols = if entries.len() == 4 { 2 } else { 3 };
                action_grid(panel, ui, s, &entries, cols, false);
            }
        });
    });
}
