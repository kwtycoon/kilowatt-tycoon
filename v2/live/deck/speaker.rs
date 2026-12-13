//! The same switch on the station bar and the repair toolbar.
use super::{MINT, PAPER};
use crate::live::control::ButtonFace;
use bevy::{ecs::hierarchy::ChildSpawnerCommands, prelude::*};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    audio::{MusicVolume, SoundEnabled},
    resources::{GameClock, GameSpeed, MultiSiteManager, SiteArchetype},
    ui,
};

#[derive(Component)]
pub(super) struct Speaker;
#[derive(Component)]
pub(super) struct Glyph;
#[derive(Component)]
pub(super) struct Caption;

pub(in crate::live) fn speaker(parent: &mut ChildSpawnerCommands, assets: &AssetServer) {
    let icons = ui::SoundToggleIcon {
        on: assets.load("kw://v2/art/icons/sound.png"),
        off: assets.load("kw://v2/art/icons/mute.png"),
    };
    parent
        .spawn((
            Button,
            Speaker,
            ui::SoundToggleButton,
            Name::new("Toggle sound"),
            Node {
                border_radius: BorderRadius::all(px(9)),
                border: ButtonFace::border(),
                width: px(40),
                height: px(40),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            ButtonFace::STANDARD.paint(Interaction::None),
        ))
        .with_children(|button| {
            button.spawn((
                Glyph,
                ImageNode::new(icons.off.clone()),
                icons,
                Pickable::IGNORE,
                Node {
                    width: px(26),
                    height: px(26),
                    ..default()
                },
            ));
            button
                .spawn((
                    Caption,
                    Pickable::IGNORE,
                    Node {
                        border_radius: BorderRadius::all(px(10)),
                        display: Display::None,
                        position_type: PositionType::Absolute,
                        top: px(55),
                        left: px(0),
                        padding: UiRect::axes(px(14), px(10)),
                        ..default()
                    },
                    GlobalZIndex(12500),
                    BackgroundColor(Color::srgba(0.03, 0.06, 0.1, 0.98)),
                ))
                .with_child((
                    Pickable::IGNORE,
                    Text::default(),
                    TextFont {
                        font: assets.load("kw://v2/art/Lato-Bold.ttf").into(),
                        font_size: FontSize::Px(16.),
                        ..default()
                    },
                    TextColor(PAPER),
                    TextLayout::default().with_no_wrap(),
                ));
        });
}

fn title(site: SiteArchetype, speed: GameSpeed) -> &'static str {
    if speed == GameSpeed::Service {
        return "On the Bench";
    }
    let tracks = match site {
        SiteArchetype::ParkingLot => ["Corner Pocket", "Saturday Rush"],
        SiteArchetype::GasStation => ["River Neon", "Express Lane"],
        SiteArchetype::FleetDepot => ["Desert Relay", "Shift Change"],
        SiteArchetype::ScooterHub => ["Café Traffic", "Two-Step Alley"],
        SiteArchetype::Marina => ["Kingston Blue", "Full Wake"],
        SiteArchetype::Curbside => ["Canal Café", "Bridge Rush"],
        SiteArchetype::Frostpeak => ["First Chair", "Fresh Tracks"],
        SiteArchetype::Dirtworks => ["Bedrock", "Haul Road"],
    };
    tracks[usize::from(speed == GameSpeed::Fast)]
}

type GlyphFilter = (With<Glyph>, Without<Speaker>);
type CaptionFilter = (With<Caption>, Without<Glyph>, Without<Speaker>);

pub(super) fn sync(
    (sound, music): (Res<SoundEnabled>, Res<MusicVolume>),
    (sites, clock): (Res<MultiSiteManager>, Res<GameClock>),
    scale: Res<UiScale>,
    mut buttons: Query<
        (
            &mut Node,
            &Interaction,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        With<Speaker>,
    >,
    mut icons: Query<(&mut ImageNode, &mut Node), GlyphFilter>,
    mut captions: Query<(&ChildOf, &Children, &mut Node), CaptionFilter>,
    mut labels: Query<&mut Text>,
) {
    // Reserve extra horizontal room at phone scale without making the
    // whole clock panel taller or pushing the repair controls off screen.
    let width = (32. / scale.0).clamp(40., 76.);
    let height = if clock.in_service() {
        40.
    } else {
        width.min(52.)
    };
    for (mut node, interaction, mut bg, mut border) in &mut buttons {
        if node.width != px(width) || node.height != px(height) {
            node.width = px(width);
            node.height = px(height);
            node.margin = UiRect::vertical(px((40. - height) * 0.5));
        }
        let (fill, edge) = ButtonFace::STANDARD.paint(*interaction);
        bg.set_if_neq(fill);
        border.set_if_neq(edge);
    }
    for (mut icon, mut node) in &mut icons {
        let size = px((width * 0.62).clamp(26., 36.));
        if node.width != size {
            node.width = size;
            node.height = size;
        }
        let color = if sound.0 { MINT } else { PAPER };
        if icon.color != color {
            icon.color = color;
        }
    }
    for (parent, children, mut node) in &mut captions {
        let hovered = buttons
            .get(parent.parent())
            .is_ok_and(|(_, i, ..)| *i == Interaction::Hovered);
        let display = if hovered {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if !hovered {
            continue;
        }
        let Ok(mut text) = labels.get_mut(children[0]) else {
            continue;
        };
        let track = if !sound.0 {
            "Sound off"
        } else if *music == MusicVolume::Off {
            "Effects only"
        } else {
            sites.active_site().map_or("Open for Business", |s| {
                title(s.archetype, clock.running_speed())
            })
        };
        let action = if sound.0 { "Mute" } else { "Turn on" };
        let caption = format!("{track}   ·   {action}  F9");
        if **text != caption {
            **text = caption;
        }
    }
}
