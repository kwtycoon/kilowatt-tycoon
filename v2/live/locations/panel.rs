//! Presentation of the native station list and the separate rental review.
use super::super::hud::PhotoCrop;
use super::*;
use kilowatt_tycoon::resources::BuildTool;
use kilowatt_tycoon::ui::input::{Button, Interaction};

const PANEL: Color = Color::srgb_u8(10, 22, 36);
const TILE: Color = Color::srgb_u8(24, 40, 58);
const LINE: Color = Color::srgb_u8(54, 75, 95);
const INK: Color = Color::srgb_u8(9, 38, 37);
const CURRENT: Color = Color::srgb_u8(18, 51, 56);
pub(super) const MINT: Color = Color::srgb_u8(116, 233, 176);
pub(super) const GOLD: Color = Color::srgb_u8(255, 202, 79);
pub(super) const PAPER: Color = Color::srgb_u8(245, 246, 235);
pub(super) const SUB: Color = Color::srgb_u8(177, 194, 211);

#[derive(Resource)]
pub(super) struct Art {
    font: Handle<Font>,
    pin: Handle<Image>,
    zap: Handle<Image>,
    coins: Handle<Image>,
    hammer: Handle<Image>,
    photos: HashMap<SiteArchetype, Handle<Image>>,
}

pub(super) fn load(mut commands: Commands, server: Res<AssetServer>) {
    let photos = crate::live::preview::site::catalog()
        .iter()
        .map(|layout| {
            (
                layout.map,
                server.load(format!("kw://v2/live/locations/{}.jpg", layout.photo)),
            )
        })
        .collect();
    commands.insert_resource(Art {
        font: server.load("kw://v2/art/Lato-Bold.ttf"),
        pin: server.load("kw://v2/art/icons/pin.png"),
        zap: server.load("kw://v2/art/icons/zap.png"),
        coins: server.load("kw://v2/art/icons/coins.png"),
        hammer: server.load("kw://v2/art/icons/hammer.png"),
        photos,
    });
}

impl Art {
    fn label(&self, value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
        (
            Text::new(value),
            TextFont {
                font: self.font.clone().into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(color),
            Pickable::IGNORE,
        )
    }
    fn photo(&self, kind: SiteArchetype, large: bool) -> impl Bundle {
        let (width, height) = if large { (348., 174.) } else { (82., 50.) };
        (
            ImageNode::new(self.photos[&kind].clone()),
            PhotoCrop::new(width / height, 0.5),
            Node {
                border_radius: BorderRadius::all(px(if large { 11. } else { 7. })),
                width: px(width),
                height: px(height),
                flex_shrink: 0.,
                ..default()
            },
            Pickable::IGNORE,
        )
    }
    fn specs(&self, parent: &mut ChildSpawnerCommands, entry: &Listing) {
        parent
            .spawn((
                Node {
                    width: Val::Auto,
                    ..row(18., 5.)
                },
                Pickable::IGNORE,
            ))
            .with_children(|r| {
                r.spawn(icon(&self.zap, GOLD, 15.));
                r.spawn(self.label(format!("{:.0} kVA", entry.capacity), 14., GOLD));
                if let Some(count) = entry.bays {
                    r.spawn(self.label(format!("  ·   {count} bays"), 14., SUB));
                }
            });
    }
}

fn icon(handle: &Handle<Image>, tint: Color, size: f32) -> impl Bundle {
    (
        ImageNode::new(handle.clone()).with_color(tint),
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.,
            ..default()
        },
        Pickable::IGNORE,
    )
}

fn row(h: f32, gap: f32) -> Node {
    Node {
        width: percent(100),
        height: px(h),
        align_items: AlignItems::Center,
        column_gap: px(gap),
        flex_shrink: 0.,
        ..default()
    }
}
fn spread(h: f32) -> Node {
    Node {
        justify_content: JustifyContent::SpaceBetween,
        ..row(h, 0.)
    }
}
fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(gap),
        ..default()
    }
}

pub(super) fn spawn(commands: &mut Commands, art: &Art, choices: &Choices) {
    let review = choices
        .entries
        .iter()
        .find(|e| choices.confirm == Some(e.kind) && e.site.is_none());
    // UiScale preserves at least 1600 × 900 logical pixels. Keep the picker
    // anchored beneath the station name when the window is taller.
    commands
        .spawn((
            Picker,
            Name::new("Stations"),
            Node {
                border_radius: BorderRadius::all(px(16)),
                position_type: PositionType::Absolute,
                top: px(84),
                left: px(16),
                bottom: px(84),
                width: px(if review.is_some() { 380 } else { 488 }),
                max_height: px(732),
                padding: UiRect::all(px(15)),
                border: UiRect::all(px(1)),
                // At 900 logical pixels the list has room for eight 64 px
                // cards, both section labels, the header and the balance.
                ..column(if review.is_some() { 8. } else { 5. })
            },
            BackgroundColor(PANEL),
            BorderColor::all(LINE),
            BoxShadow::new(Color::BLACK.with_alpha(0.34), px(0), px(6), px(1), px(20)),
            GlobalZIndex(400),
            FocusPolicy::Block,
            Interaction::None,
        ))
        .with_children(|p| {
            p.spawn(spread(40.)).with_children(|header| {
                if review.is_some() {
                    control(header, art, Control::Back, "‹   Back", 76.);
                    header.spawn(art.label("Review rental", 20., PAPER));
                } else {
                    header
                        .spawn((
                            Node {
                                align_items: AlignItems::Center,
                                column_gap: px(9),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|t| {
                            t.spawn(icon(&art.pin, MINT, 25.));
                            t.spawn(art.label("Stations", 25., PAPER));
                        });
                }
                control(header, art, Control::Close, "×", 34.);
            });
            if let Some(entry) = review {
                quote(p, art, entry, choices.running);
            } else {
                list(p, art, choices);
            }
        });
}

fn control(p: &mut ChildSpawnerCommands, art: &Art, kind: Control, name: &str, width: f32) {
    p.spawn((
        Button,
        kind,
        Node {
            border_radius: BorderRadius::all(px(8)),
            width: px(width),
            height: px(34),
            border: UiRect::all(px(1)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(TILE),
        BorderColor::all(LINE),
    ))
    .with_child(art.label(
        name,
        if matches!(kind, Control::Close) {
            23.
        } else {
            15.
        },
        PAPER,
    ));
}

fn list(p: &mut ChildSpawnerCommands, art: &Art, choices: &Choices) {
    for owned in [true, false] {
        let mut entries = choices
            .entries
            .iter()
            .filter(|e| e.site.is_some() == owned)
            .collect::<Vec<_>>();
        if entries.is_empty() {
            continue;
        }
        entries.sort_by_key(|e| e.site != choices.current);
        let section = if owned {
            "YOUR STATIONS"
        } else {
            "AVAILABLE TO RENT"
        };
        p.spawn((spread(23.), Pickable::IGNORE)).with_children(|r| {
            r.spawn(art.label(section, 13., SUB));
            r.spawn(art.label(entries.len().to_string(), 14., PAPER));
        });
        for entry in entries {
            card(p, art, entry, choices);
        }
    }
    p.spawn((
        Node {
            padding: UiRect::horizontal(px(3)),
            ..spread(38.)
        },
        Pickable::IGNORE,
    ))
    .with_children(|r| {
        r.spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: px(7),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|c| {
            c.spawn(icon(&art.coins, MINT, 18.));
            c.spawn((art.label("", 16., PAPER), Reading::Cash));
        });
        r.spawn(art.label(
            if choices.running {
                "Switch after closing"
            } else {
                "Cash available"
            },
            14.,
            if choices.running { GOLD } else { SUB },
        ));
    });
}

fn card(p: &mut ChildSpawnerCommands, art: &Art, e: &Listing, choices: &Choices) {
    let current = e.site.is_some() && e.site == choices.current;
    let mut tile = p.spawn((
        Node {
            border_radius: BorderRadius::all(px(11)),
            width: percent(100),
            height: px(64),
            flex_grow: 1.,
            flex_shrink: 0.,
            padding: UiRect::axes(px(8), px(6)),
            border: UiRect::all(px(1)),
            align_items: AlignItems::Center,
            column_gap: px(12),
            ..default()
        },
        BackgroundColor(if current { CURRENT } else { TILE }),
        BorderColor::all(if current { MINT.with_alpha(0.78) } else { LINE }),
    ));
    if let Some(site_id) = e.site {
        if !current && !choices.running {
            tile.insert((
                Button,
                Name::new(format!("Visit {}", e.name)),
                Control::Visit,
                Destination(e.kind),
                ui::SiteTab { site_id },
            ));
        }
    } else {
        tile.insert((
            Button,
            Name::new(format!("Review {}", e.name)),
            Control::Review(e.kind),
            Destination(e.kind),
        ));
    }
    tile.with_children(|t| {
        t.spawn(art.photo(e.kind, false));
        t.spawn((
            Node {
                flex_grow: 1.,
                ..column(3.)
            },
            Pickable::IGNORE,
        ))
        .with_children(|details| {
            details
                .spawn((spread(22.), Pickable::IGNORE))
                .with_children(|line| {
                    line.spawn(art.label(&e.name, 18., PAPER));
                    art.specs(line, e);
                });
            details
                .spawn((spread(25.), Pickable::IGNORE))
                .with_children(|f| {
                    let action = match e.site {
                        Some(id) => {
                            f.spawn((
                                art.label("", 14., SUB),
                                Reading::Station(id),
                                Node {
                                    max_width: px(234),
                                    ..default()
                                },
                            ));
                            match (current, choices.running) {
                                (true, true) => "Open",
                                (true, false) => "Current",
                                (false, true) => "Owned",
                                (false, false) => "Visit  ›",
                            }
                        }
                        None => {
                            f.spawn((art.label("", 14., PAPER), Reading::Rent(e.rent)));
                            if e.affordable {
                                "Review  ›"
                            } else {
                                "Details  ›"
                            }
                        }
                    };
                    let enabled = !current && (e.site.is_none() || !choices.running);
                    let primary = e.site.is_none() && e.affordable;
                    f.spawn((
                        Node {
                            border_radius: BorderRadius::all(px(7)),
                            height: px(25),
                            min_width: px(80),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        BackgroundColor(if primary {
                            MINT
                        } else if enabled {
                            Color::srgb_u8(40, 65, 87)
                        } else {
                            Color::NONE
                        }),
                        Pickable::IGNORE,
                    ))
                    .with_child(art.label(
                        action,
                        15.,
                        if primary {
                            INK
                        } else if current || enabled {
                            MINT
                        } else {
                            SUB
                        },
                    ));
                });
        });
    });
}

fn audience(kind: SiteArchetype) -> &'static str {
    match kind {
        SiteArchetype::ParkingLot => "Retail parking · Cars & SUVs",
        SiteArchetype::GasStation => "Highway stop · Cars & pickups",
        SiteArchetype::FleetDepot => "Fleet depot · Heavy trucks",
        SiteArchetype::Marina => "Speedboats & camper vans",
        SiteArchetype::Curbside => "Curbside · City cars",
        SiteArchetype::Frostpeak => "Ski resort · Cars & snowmobiles",
        SiteArchetype::Dirtworks => "Quarry · Heavy equipment",
        SiteArchetype::ScooterHub => "Scooters & motorcycles · L2",
    }
}

fn quote(p: &mut ChildSpawnerCommands, art: &Art, e: &Listing, running: bool) {
    let hint = match e.kind {
        SiteArchetype::ParkingLot => {
            "Serve local shoppers with Level 2 chargers. Add DC fast charging for shorter visits."
        }
        SiteArchetype::GasStation => {
            "Drivers here make short highway stops. Add a transformer and DC fast chargers."
        }
        SiteArchetype::FleetDepot => {
            "Buses and heavy trucks need DC fast charging. Start with a transformer and a DC charger."
        }
        SiteArchetype::Curbside => {
            "Ottawa, Ontario. Four parallel bays share 100 kVA. Start with a Level 2 post on either curb."
        }
        SiteArchetype::Frostpeak => {
            "Equip a car bay by the lodge and a snowmobile lane on the trail. Sleds take Level 2 or CCS1 up to 40 kW."
        }
        SiteArchetype::Dirtworks => {
            "Six drive-through lanes for electric haul trucks, loaders, excavators and dozers. Install a transformer and DC fast chargers."
        }
        SiteArchetype::Marina => {
            "Kingston, Ontario. Six boat slips and six pull-through RV bays share a grid. Equip one of each."
        }
        SiteArchetype::ScooterHub => {
            "Scooters and motorcycles use Level 2 chargers. You can start without a transformer."
        }
    };
    p.spawn((
        Node {
            flex_grow: 1.,
            justify_content: JustifyContent::SpaceBetween,
            ..column(12.)
        },
        Pickable::IGNORE,
    ))
    .with_children(|q| {
        q.spawn(art.photo(e.kind, true));
        q.spawn((column(6.), Pickable::IGNORE)).with_children(|d| {
            d.spawn(art.label(&e.name, 23., PAPER));
            d.spawn(art.label(audience(e.kind), 14., SUB));
            art.specs(d, e);
            d.spawn(art.label(hint, 16., SUB));
        });
        let (equipment, cost) = match e.kind {
            SiteArchetype::ParkingLot | SiteArchetype::ScooterHub | SiteArchetype::Curbside => {
                ("One 11.5 kW Level 2 charger", BuildTool::ChargerL2.cost())
            }
            SiteArchetype::Marina | SiteArchetype::Frostpeak => (
                "Two Level 2 chargers, one on each side",
                2 * BuildTool::ChargerL2.cost(),
            ),
            _ => (
                "500 kVA transformer + 150 kW DC charger",
                BuildTool::Transformer500kVA.cost() + BuildTool::ChargerDCFC150.cost(),
            ),
        };
        q.spawn((
            Node {
                border_radius: BorderRadius::all(px(9)),
                padding: UiRect::all(px(12)),
                ..column(5.)
            },
            BackgroundColor(Color::srgb_u8(20, 34, 49)),
            Pickable::IGNORE,
        ))
        .with_children(|box_| {
            box_.spawn((spread(20.), Pickable::IGNORE))
                .with_children(|r| {
                    r.spawn((
                        Node {
                            align_items: AlignItems::Center,
                            column_gap: px(6),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|t| {
                        t.spawn(icon(&art.hammer, GOLD, 16.));
                        t.spawn(art.label("Suggested setup", 14., PAPER));
                    });
                    r.spawn((
                        art.label("", 14., PAPER),
                        Reading::Equipment {
                            cost: cost as f32,
                            rent: e.rent,
                        },
                    ));
                });
            box_.spawn(art.label(equipment, 14., SUB));
        });
        q.spawn((
            Node {
                border_radius: BorderRadius::all(px(11)),
                width: percent(100),
                padding: UiRect::all(px(15)),
                border: UiRect::all(px(1)),
                ..column(10.)
            },
            BackgroundColor(TILE),
            BorderColor::all(LINE),
            Pickable::IGNORE,
        ))
        .with_children(|bill| {
            bill.spawn((spread(22.), Pickable::IGNORE))
                .with_children(|row| {
                    row.spawn(art.label("Current cash", 16., SUB));
                    row.spawn((art.label("", 16., PAPER), Reading::Cash));
                });
            bill.spawn((spread(22.), Pickable::IGNORE))
                .with_children(|row| {
                    row.spawn(art.label("One-time rent", 16., SUB));
                    row.spawn(art.label(format!("−{}", money(e.rent)), 16., PAPER));
                });
            bill.spawn((
                Node {
                    height: px(1),
                    width: percent(100),
                    ..default()
                },
                BackgroundColor(LINE),
                Pickable::IGNORE,
            ));
            bill.spawn((spread(26.), Pickable::IGNORE))
                .with_children(|row| {
                    row.spawn(art.label("Cash after rent", 17., PAPER));
                    row.spawn((art.label("", 20., MINT), Reading::Remaining(e.rent)));
                });
        });
        q.spawn((column(12.), Pickable::IGNORE))
            .with_children(|footer| {
                let note = if running {
                    "Equipment costs extra. Visit after closing."
                } else {
                    "Equipment costs extra. You’ll switch to this site."
                };
                footer.spawn(art.label(note, 14., SUB));
                let mut button = footer.spawn((
                    Node {
                        border_radius: BorderRadius::all(px(10)),
                        width: percent(100),
                        height: px(46),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        border: UiRect::all(px(1)),
                        ..default()
                    },
                    BackgroundColor(if e.affordable { MINT } else { TILE }),
                    BorderColor::all(if e.affordable { MINT } else { LINE }),
                ));
                if e.affordable {
                    button
                        .insert((
                            Button,
                            Name::new("Confirm rent"),
                            Control::Confirm,
                            Destination(e.kind),
                            ui::RentSiteButton {
                                archetype: e.kind,
                                rent_cost: e.rent,
                            },
                        ))
                        .with_child(art.label(
                            format!("Confirm rent   ·   {}", money(e.rent)),
                            17.,
                            INK,
                        ));
                } else {
                    button.with_child((art.label("", 16., GOLD), Reading::Shortfall(e.rent)));
                }
            });
    });
}

pub(super) fn highlight(
    mut buttons: Query<(
        &Control,
        &Interaction,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
) {
    for (control, interaction, mut bg, mut edge) in &mut buttons {
        let on = *interaction != Interaction::None;
        let (fill, line) = match (*control, on) {
            (Control::Confirm, true) => (Color::srgb_u8(159, 249, 203), MINT),
            (Control::Confirm, false) => (MINT, MINT),
            (_, true) => (Color::srgb_u8(34, 57, 77), MINT.with_alpha(0.78)),
            (_, false) => (TILE, LINE),
        };
        bg.set_if_neq(BackgroundColor(fill));
        edge.set_if_neq(BorderColor::all(line));
    }
}
