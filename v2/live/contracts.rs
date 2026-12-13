//! Restyle the offer raised by the core. Keep its root, blocking and
//! despawn semantics, and the two button types read by its interaction system.
use bevy::{ecs::hierarchy::ChildSpawnerCommands, prelude::*, ui::FocusPolicy};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    components::{ChargerType, VehicleType},
    resources::{
        BuildTool, FleetContractDef, FleetContractManager, FleetOfferAcceptButton,
        FleetOfferBanner, FleetOfferDeclineButton, MultiSiteManager, SiteGrid,
    },
    states::AppState,
    systems::spawn_fleet_offer_banner,
};

use super::{
    deck::money,
    summary::{
        BODY, GOLD, INK, IVORY, LINE, MINT, SLATE, Style, column, columns, footer, highlights, row,
    },
};

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (present.after(spawn_fleet_offer_banner), hover).run_if(in_state(AppState::Playing)),
    );
}

fn present(
    mut commands: Commands,
    server: Res<AssetServer>,
    fleet: Res<FleetContractManager>,
    sites: Res<MultiSiteManager>,
    banners: Query<(Entity, &FleetOfferBanner), Added<FleetOfferBanner>>,
) {
    for (entity, banner) in &banners {
        let Some(site) = sites.active_site() else {
            continue;
        };
        let Some(offer) = fleet
            .offer_for(site.archetype)
            .filter(|o| o.id == banner.contract_id)
        else {
            continue;
        };
        let ui = Style::new(&server);
        commands
            .entity(entity)
            .despawn_children()
            .insert((
                BackgroundColor(Color::srgba(0.01, 0.03, 0.06, 0.6)),
                FocusPolicy::Block,
                Interaction::None,
            ))
            .with_children(|p| {
                p.spawn((
                    Node {
                        border_radius: BorderRadius::all(px(18)),
                        width: px(744),
                        max_width: percent(94),
                        max_height: percent(92),
                        border: UiRect::all(px(1)),
                        ..column(0.)
                    },
                    BackgroundColor(INK),
                    BorderColor::all(LINE),
                    BoxShadow::new(Color::BLACK.with_alpha(0.42), px(0), px(12), px(0), px(42)),
                ))
                .with_children(|p| {
                    p.spawn((
                        ScrollPosition::default(),
                        Node {
                            width: percent(100),
                            overflow: Overflow::scroll_y(),
                            min_height: px(0),
                            ..default()
                        },
                    ))
                    .with_children(|p| {
                        p.spawn(Node {
                            width: percent(100),
                            padding: UiRect::all(px(28)),
                            ..column(22.)
                        })
                        .with_children(|p| {
                            p.spawn(column(6.)).with_children(|p| {
                                p.spawn(Node {
                                    justify_content: JustifyContent::SpaceBetween,
                                    ..row(12.)
                                })
                                .with_children(|p| {
                                    ui.text(p, "FLEET CONTRACT OFFER", 14., GOLD);
                                    p.spawn(Node {
                                        width: Val::Auto,
                                        ..row(7.)
                                    })
                                    .with_children(|p| {
                                        ui.icon(p, "pin", 16., BODY);
                                        ui.text(p, &site.name, 15., BODY);
                                    });
                                });
                                ui.text(p, &offer.company_name, 31., IVORY);
                            });
                            terms(p, &ui, offer);
                            equipment(p, &ui, &offer.vehicle_types, &site.grid);
                        });
                    });
                    footer(p, |p| {
                        ui.text(p, "Active contracts pay a retainer at day end.", 15., BODY);
                        p.spawn(Node {
                            width: Val::Auto,
                            ..row(10.)
                        })
                        .with_children(|p| {
                            button(p, &ui, false, "Decline for today", FleetOfferDeclineButton);
                            button(
                                p,
                                &ui,
                                true,
                                "Accept contract",
                                FleetOfferAcceptButton {
                                    contract_id: banner.contract_id.clone(),
                                },
                            );
                        });
                    });
                });
            });
    }
}

fn hour(value: u32) -> String {
    match value {
        0 | 24 => "midnight".into(),
        1..12 => format!("{value} AM"),
        12 => "noon".into(),
        _ => format!("{} PM", value - 12),
    }
}

pub(super) fn schedule(p: &mut ChildSpawnerCommands, ui: &Style, offer: &FleetContractDef) {
    let vehicle = match &offer.vehicle_types[..] {
        [VehicleType::Bus] => "buses",
        [VehicleType::Scooter] => "scooters",
        _ => "vehicles",
    };
    ui.section(p, "Daily service windows");
    for w in &offer.time_windows {
        ui.line(
            p,
            &format!("{} – {}", hour(w.start_hour), hour(w.end_hour)),
            format!("{} {vehicle}", w.vehicle_count),
            IVORY,
        );
    }
}

fn terms(p: &mut ChildSpawnerCommands, ui: &Style, offer: &FleetContractDef) {
    let (category, icon) = match &offer.vehicle_types[..] {
        [VehicleType::Bus] => ("Buses per day", "bus"),
        [VehicleType::Scooter] => ("Scooters per day", "plug"),
        _ => ("Vehicles per day", "car"),
    };
    highlights(
        p,
        ui,
        [
            ("coins", "Daily retainer", money(offer.daily_payment), MINT),
            (
                "zap",
                "Charging rate",
                format!("${:.2} / kWh", offer.contracted_price_per_kwh),
                IVORY,
            ),
            (icon, category, offer.vehicles_per_day.to_string(), IVORY),
        ],
    );
    columns(
        p,
        |p| schedule(p, ui, offer),
        |p| {
            ui.section(p, "Missed charges");
            ui.text(
                p,
                format!(
                    "Lose {} and {} reputation per miss.",
                    money(offer.penalty_per_miss),
                    offer.reputation_penalty_per_miss
                ),
                16.,
                GOLD,
            );
            let limit = offer.max_breaches_before_termination;
            let fine = money(offer.termination_fine);
            ui.text(
                p,
                format!("At {limit} total misses across all days, the contract ends and you pay an extra {fine}."),
                16.,
                BODY,
            );
        },
    );
}

// The schedule describes visits, not simultaneous demand. Only show
// installed compatible bays and actual tool prices, never a made-up quota.
fn equipment(p: &mut ChildSpawnerCommands, ui: &Style, types: &[VehicleType], grid: &SiteGrid) {
    let Some((kind, label, hint)) = advice(types, grid.has_transformer()) else {
        return;
    };
    let count = grid
        .get_charger_bays()
        .iter()
        .filter(|(_, _, pad)| pad.to_charger_type() == kind)
        .count();
    p.spawn((
        Node {
            border_radius: BorderRadius::all(px(11)),
            padding: UiRect::axes(px(17), px(14)),
            ..row(15.)
        },
        BackgroundColor(SLATE),
    ))
    .with_children(|p| {
        ui.icon(p, "hammer", 21., GOLD);
        p.spawn(Node {
            flex_grow: 1.,
            flex_basis: px(0),
            min_width: px(0),
            ..column(5.)
        })
        .with_children(|p| {
            p.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                ..row(10.)
            })
            .with_children(|p| {
                ui.text(p, label, 17., IVORY);
                ui.text(
                    p,
                    format!("{count} installed"),
                    16.,
                    if count == 0 { GOLD } else { MINT },
                );
            });
            ui.text(p, hint, 15., BODY);
        });
    });
}

fn advice(types: &[VehicleType], transformer: bool) -> Option<(ChargerType, &'static str, String)> {
    let [vehicle] = types else { return None };
    let [kind] = vehicle.compatible_charger_types() else {
        return None;
    };
    let (label, hint) = match kind {
        ChargerType::DcFast => {
            let prices = BuildTool::all_placeables().iter();
            let bay = prices
                .clone()
                .filter(|t| t.is_dcfc())
                .map(BuildTool::cost)
                .min()?;
            let power = if transformer {
                "Check transformer capacity before adding more bays.".to_owned()
            } else {
                let unit = prices
                    .filter(|t| t.is_transformer())
                    .map(BuildTool::cost)
                    .min()?;
                format!(
                    "Add a transformer from {} to power them.",
                    money(unit as f32)
                )
            };
            (
                "DC fast chargers",
                format!("Chargers start at {} each. {power}", money(bay as f32)),
            )
        }
        ChargerType::AcLevel2 => (
            "Level 2 chargers",
            format!(
                "Each charger costs {}. Level 2 works without a transformer.",
                money(BuildTool::ChargerL2.cost() as f32)
            ),
        ),
    };
    Some((*kind, label, hint))
}

#[derive(Component)]
struct Choice(bool);

fn button(
    p: &mut ChildSpawnerCommands,
    ui: &Style,
    accept: bool,
    label: &str,
    marker: impl Component,
) {
    let color = if accept { MINT } else { SLATE };
    p.spawn((
        Button,
        Choice(accept),
        marker,
        Node {
            border_radius: BorderRadius::all(px(9)),
            height: px(45),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(19)),
            border: UiRect::all(px(1)),
            ..default()
        },
        BackgroundColor(color),
        BorderColor::all(if accept { MINT } else { LINE }),
    ))
    .with_children(|p| ui.text(p, label, 17., if accept { INK } else { IVORY }));
}

fn hover(mut buttons: Query<(&Choice, &Interaction, &mut BackgroundColor), Changed<Interaction>>) {
    for (choice, interaction, mut bg) in &mut buttons {
        bg.0 = match (choice.0, *interaction) {
            (true, Interaction::Hovered) => Color::srgb_u8(155, 247, 202),
            (true, Interaction::Pressed) => Color::srgb_u8(88, 209, 148),
            (true, Interaction::None) => MINT,
            (false, Interaction::Hovered) => Color::srgb_u8(42, 67, 88),
            (false, Interaction::Pressed) => LINE,
            (false, Interaction::None) => SLATE,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kilowatt_tycoon::resources::builtin_fleet_contracts;

    #[test]
    fn fleet_equipment_tracks_real_compatibility_and_transformer_state() {
        for def in builtin_fleet_contracts() {
            let (kind, _, empty) = advice(&def.vehicle_types, false).unwrap();
            assert!(def.vehicle_types[0].is_compatible_with(kind));
            let (_, _, fitted) = advice(&def.vehicle_types, true).unwrap();
            match kind {
                ChargerType::DcFast => {
                    assert!(empty.contains("Add a transformer"));
                    assert!(!fitted.contains("Add a transformer"));
                }
                ChargerType::AcLevel2 => assert_eq!(empty, fitted),
            }
            assert_eq!(hour(def.time_windows.last().unwrap().end_hour), "midnight");
        }
    }
}
