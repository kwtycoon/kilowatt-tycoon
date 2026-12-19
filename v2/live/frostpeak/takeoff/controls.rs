//! A tap pauses on the current picture and offers a way back to the
//! station. Keyboard pauses stay clean for still photography.

use super::*;
use bevy::ecs::system::SystemParam;
use kilowatt_tycoon::ui::input::Button;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Resume,
    Replay,
    Play,
}

#[derive(SystemParam)]
pub(super) struct Pointer<'w, 's> {
    mouse: ResMut<'w, ButtonInput<MouseButton>>,
    touches: ResMut<'w, Touches>,
    pending: Local<'s, Option<u64>>,
    window: Single<'w, 's, &'static Window>,
    ui_scale: Res<'w, UiScale>,
    assets: Res<'w, AssetServer>,
    buttons: Query<
        'w,
        's,
        (
            &'static Action,
            &'static ComputedNode,
            &'static UiGlobalTransform,
        ),
    >,
}

impl Pointer<'_, '_> {
    pub(super) fn read(
        &mut self,
        commands: &mut Commands,
        take: &mut Take,
        lens: Entity,
        view: &Camera,
    ) -> Option<Action> {
        let finger = self
            .touches
            .iter_just_released()
            .next()
            .map(|t| t.position());
        let tap = crate::live::photo::exit_tap(&mut self.touches, &mut self.pending);
        let click = self.mouse.just_pressed(MouseButton::Left);
        // No press should also open a station drawer or order the hero to move.
        self.touches.clear();
        self.mouse.reset_all();
        if take.controls.is_some() && self.ui_scale.is_changed() {
            take.hide_controls(commands);
            take.controls = Some(menu(commands, lens, &self.assets, self.ui_scale.0));
        }
        let point = if tap {
            finger
        } else if click {
            self.window.cursor_position()
        } else {
            None
        }?;
        if take.controls.is_some() {
            let offset = view
                .viewport
                .as_ref()
                .map_or(Vec2::ZERO, |v| v.physical_position.as_vec2());
            let physical = point * self.window.scale_factor() - offset;
            return self
                .buttons
                .iter()
                .find_map(|(&action, node, transform)| {
                    node.contains_point(*transform, physical).then_some(action)
                })
                .or(Some(Action::Resume));
        }
        take.frozen = true;
        take.controls = Some(menu(commands, lens, &self.assets, self.ui_scale.0));
        None
    }
}

impl Take {
    pub(super) fn hide_controls(&mut self, commands: &mut Commands) {
        if let Some(panel) = self.controls.take() {
            commands.entity(panel).try_despawn();
        }
    }
}

fn menu(commands: &mut Commands, camera: Entity, assets: &AssetServer, ui_scale: f32) -> Entity {
    // The lot scales a 1600 × 900 dashboard down to the device. This
    // three-button menu fits at its intended 46 logical pixels per button.
    let size = |points: f32| points / ui_scale.max(0.1);
    let font = assets.load("kw://v2/art/Lato-Bold.ttf");
    let french = option("lang=fr-CA");
    let ink = Color::srgb_u8(12, 26, 42);
    let paper = Color::srgb_u8(240, 246, 252);
    let amber = Color::srgb_u8(255, 201, 74);
    commands
        .spawn((
            Name::new("The Off-Season · Paused"),
            UiTargetCamera(camera),
            GlobalZIndex(100),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                bottom: px(size(18.)),
                column_gap: px(size(6.)),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|row| {
            for (action, en, fr) in [
                (Action::Resume, "Resume", "Reprendre"),
                (Action::Replay, "Replay", "Revoir"),
                (Action::Play, "Play Frostpeak", "Jouer à Frostpeak"),
            ] {
                let name = if french { fr } else { en };
                let launch = action == Action::Play;
                row.spawn((
                    Button,
                    action,
                    Name::new(match action {
                        Action::Resume => "FrostpeakResume",
                        Action::Replay => "FrostpeakReplay",
                        Action::Play => "FrostpeakPlay",
                    }),
                    Node {
                        border_radius: BorderRadius::all(px(size(10.))),
                        padding: UiRect::horizontal(px(size(11.))),
                        height: px(size(46.)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(if launch { amber } else { ink }),
                ))
                .with_child((
                    Text::new(name),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(size(15.)),
                        ..default()
                    },
                    TextColor(if launch { ink } else { paper }),
                ));
            }
        })
        .id()
}
