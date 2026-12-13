//! Compact links into the exact lead that needs attention. This is separate
//! from faults. A worn connector can keep earning money at reduced power.
use super::{ViewMode, panel};
use crate::live::control::ButtonFace;
use crate::live::inspect::{DIM, GOLD, INK, PAPER, WARNING};
use bevy::prelude::*;
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, LeadWear},
    resources::{MultiSiteManager, SiteId},
    ui::{NavigationState, OperationsPanel, SecondaryNav},
};

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::live) struct InspectLead {
    pub unit: Entity,
    pub head: usize,
}

#[derive(Debug, PartialEq, Eq)]
struct Reading {
    target: InspectLead,
    name: String,
    percent: u8,
    critical: bool,
}

#[derive(Component, Default)]
pub(super) struct List(Vec<Reading>);

fn service_list<'a>(
    site: SiteId,
    all: impl IntoIterator<Item = (Entity, &'a Charger, &'a BelongsToSite)>,
) -> Vec<Reading> {
    let mut due = Vec::new();
    for (unit, charger, owner) in all {
        if owner.site_id != site || charger.current_fault.is_some() {
            continue;
        }
        for head in charger.worn_leads() {
            let name = charger
                .id
                .strip_prefix("chg_")
                .map_or_else(|| charger.name.clone(), |n| format!("Charger {n}"));
            let lead = charger.connectors.heads[head];
            let wear = lead.wear();
            let standard = charger.lead_set().standard(head);
            let name = format!(
                "{name} · {}",
                lead.issue(standard).unwrap_or(standard.name())
            );
            due.push(Reading {
                target: InspectLead { unit, head },
                name,
                percent: LeadWear::display_percent(wear),
                critical: wear >= LeadWear::URGENT,
            });
        }
    }
    due.sort_by_key(|row| {
        (
            std::cmp::Reverse(row.percent),
            row.name.clone(),
            row.target.head,
        )
    });
    due
}

pub(super) fn mount(mut commands: Commands, panels: Query<Entity, Added<OperationsPanel>>) {
    for panel in &panels {
        let slot = commands
            .spawn((
                List::default(),
                Node {
                    border_radius: BorderRadius::all(px(9.)),
                    display: Display::None,
                    width: percent(100.),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6.),
                    flex_shrink: 0.,
                    padding: UiRect::all(px(12.)),
                    ..default()
                },
                BackgroundColor(INK),
            ))
            .id();
        commands.entity(panel).insert_children(0, &[slot]);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn refresh(
    mut commands: Commands,
    mode: Res<ViewMode>,
    nav: Res<NavigationState>,
    mut slots: Query<(Entity, &mut List, &mut Node)>,
    sites: Res<MultiSiteManager>,
    chargers: Query<(Entity, &Charger, &BelongsToSite)>,
    assets: Res<AssetServer>,
    mut buttons: Query<(&Interaction, &mut BackgroundColor, &mut BorderColor), With<InspectLead>>,
) {
    let Ok((root, mut list, mut layout)) = slots.single_mut() else {
        return;
    };
    if !mode.compact || !mode.drawer || nav.secondary != SecondaryNav::StatsOperations {
        if layout.display != Display::None {
            layout.display = Display::None;
        }
        return;
    }
    let readings = sites
        .viewed_site_id
        .map(|id| service_list(id, chargers))
        .unwrap_or_default();
    let shown = if readings.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    if layout.display != shown {
        layout.display = shown;
    }
    for (interaction, mut fill, mut border) in &mut buttons {
        let (bg, edge) = ButtonFace::STANDARD.paint(*interaction);
        fill.set_if_neq(bg);
        border.set_if_neq(edge);
    }
    if readings == list.0 {
        return;
    }
    list.0 = readings;
    let font = &assets.load("kw://v2/art/Lato-Bold.ttf");
    commands
        .entity(root)
        .despawn_children()
        .with_children(|content| {
            if list.0.is_empty() {
                return;
            }
            content
                .spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|r| {
                    r.spawn(panel::text(font, "Connector wear", 17., PAPER));
                    r.spawn(panel::text(
                        font,
                        &format!("{} due", list.0.len()),
                        14.,
                        GOLD,
                    ));
                });
            // Leave room for queued dispatches and faults on large properties.
            // Servicing a lead brings the next one into the list immediately.
            for reading in list.0.iter().take(3) {
                let lead = if reading.target.head == 0 { "A" } else { "B" };
                let tint = if reading.critical { WARNING } else { GOLD };
                content
                    .spawn((
                        Button,
                        reading.target,
                        Node {
                            border_radius: BorderRadius::all(px(7.)),
                            padding: UiRect::axes(px(9.), px(6.)),
                            border: ButtonFace::border(),
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        ButtonFace::STANDARD.paint(Interaction::None),
                    ))
                    .with_children(|row| {
                        row.spawn(panel::text(
                            font,
                            &format!("{}   /   {lead}", reading.name),
                            14.,
                            PAPER,
                        ));
                        row.spawn(panel::text(
                            font,
                            &format!("{}%", reading.percent),
                            15.,
                            tint,
                        ));
                        row.spawn(panel::text(font, "Inspect   ›", 14., PAPER));
                    });
            }
            if list.0.len() > 3 {
                content.spawn(panel::text(
                    font,
                    "Showing the three most worn leads.",
                    13.,
                    DIM,
                ));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::components::FaultType;

    #[test]
    fn wear_is_local_and_distinct_from_faults_and_tracks_each_head() {
        let mut c = Charger::default();
        let local = BelongsToSite::new(SiteId(7));
        let other = BelongsToSite::new(SiteId(8));
        c.connectors.heads[0].contacts[6] = 0.56;
        c.connectors.heads[1].latch = 0.997;
        let mut fault = c.clone();
        fault.current_fault = Some(FaultType::CableDamage);
        let list = service_list(
            local.site_id,
            [
                (Entity::from_bits(9), &c, &local),
                (Entity::from_bits(10), &fault, &local),
                (Entity::from_bits(11), &c, &other),
            ],
        );
        assert_eq!(list.len(), 2);
        assert_eq!(
            list[0].target,
            InspectLead {
                unit: Entity::from_bits(9),
                head: 1
            }
        );
        assert_eq!(list[0].percent, 99);
        assert!(list[0].critical);
        assert_eq!(list[1].target.head, 0);
    }
}
