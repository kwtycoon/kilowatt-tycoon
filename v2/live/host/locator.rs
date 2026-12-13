//! The operator remains easy to find when the model is only a few pixels
//! tall or the player has moved the camera across the property.
use super::*;
use crate::live::{
    hud::{WorldLabels, marker_bounds},
    inspect::{MINT, PANEL, PAPER},
    navigation,
    welcome::assistance,
};
use kilowatt_tycoon::ui::input::{Button, Interaction};

#[derive(Component)]
struct Pin(CharacterKind, f32);
#[derive(Component)]
struct Arrow;

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        update
            .after(orders::advance)
            .after(assistance::track_pin)
            .before(WorldLabels)
            .before(UiSystems::Prepare),
    );
}

// Keep the repair pin pointing at the actual bay. Move the name tag the
// shortest distance that leaves both controls visible and tappable.
fn beside_pin(at: Vec2, size: Vec2, area: Rect, pin: Rect) -> Option<Vec2> {
    if Rect::from_corners(at, at + size).intersect(pin).is_empty() {
        return Some(at);
    }
    [
        vec2(at.x, pin.max.y),
        vec2(at.x, pin.min.y - size.y),
        vec2(pin.max.x, at.y),
        vec2(pin.min.x - size.x, at.y),
    ]
    .into_iter()
    .filter(|&p| area.contains(p) && area.contains(p + size))
    .min_by(|a, b| a.distance_squared(at).total_cmp(&b.distance_squared(at)))
}

#[test]
fn a_hero_at_the_repaired_bay_leaves_the_pin_and_its_stem_visible() {
    let size = vec2(116., 36.);
    let at = vec2(100., 112.);
    let pin = Rect::new(118., 50., 166., 122.);
    let area = Rect::new(0., 0., 400., 200.);
    assert_eq!(beside_pin(at, size, area, pin), Some(vec2(100., 122.)));
    let short = Rect::new(0., 0., 400., 150.);
    assert_eq!(beside_pin(at, size, short, pin), Some(vec2(166., 112.)));
    assert_eq!(beside_pin(at, size, area, area), None);
}

// Project the model through the real optical center, then intersect the ray
// with the inset rectangle. Clamping x/y separately points at the wrong bay.
pub(super) fn position(
    camera: &Transform,
    point: Vec3,
    rect: Rect,
    safe: Rect,
) -> (Vec2, Option<f32>) {
    let eye = camera.rotation.inverse() * (point - camera.translation);
    let direction = vec2(eye.x, -eye.y);
    let middle = rect.center();
    if eye.z < -0.01 {
        let projected =
            middle + direction * (rect.height() * 0.5 / (navigation::FOV * 0.5).tan() / -eye.z);
        if safe.contains(projected) {
            return (projected, None);
        }
    }
    let d = direction.try_normalize().unwrap_or(Vec2::Y);
    let edge = |a: f32, lo: f32, hi: f32, delta: f32| {
        if delta.abs() < 0.0001 {
            f32::INFINITY
        } else {
            ((if delta < 0. { lo } else { hi }) - a) / delta
        }
    };
    let t = edge(middle.x, safe.min.x, safe.max.x, d.x)
        .min(edge(middle.y, safe.min.y, safe.max.y, d.y));
    (middle + d * t, Some(d.to_angle()))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update(
    mut commands: Commands,
    assets: Res<AssetServer>,
    (scene, mode, state): (Res<Scene>, Res<ViewMode>, Res<State<AppState>>),
    (visit, patrol): (Res<VisitCamera>, Res<Patrol>),
    (build, selected, energy): (Res<BuildState>, Res<SelectedChargerEntity>, Res<EnergyView>),
    (window, scale): (Single<&Window>, Res<UiScale>),
    view: Single<(&Camera, &Transform, &Orbit)>,
    modals: Query<(), BlockingModal>,
    hosts: Query<(&Host, &Transform)>,
    service: Query<&Node, (With<assistance::LotPin>, Without<Pin>)>,
    mut pins: Query<(Entity, &Pin, &mut Node, &Interaction, &mut BackgroundColor)>,
    mut arrows: Query<(&mut ImageNode, &mut UiTransform), With<Arrow>>,
) {
    let (camera, lens, orbit) = *view;
    // Most of the HUD scales down to fit an entire desktop station.
    // Keep the map pin a usable tap target on a phone.
    let size = (0.89 / scale.0).clamp(1., 2.5);
    let compact = size > 1.16;
    let height = 36. * size;
    let marker = hosts
        .single()
        .ok()
        .filter(|_| {
            status::visible(&scene, &mode, &state)
                && !mode.manage
                && !patrol.choosing
                && mode.nav.frame.cart.is_none()
                && !visit.meeting()
                && !energy.open
                && selected.0.is_none()
                && modals.is_empty()
                && build.selected_tool == BuildTool::Select
        })
        .and_then(|(host, pose)| {
            let area = navigation::viewport(&window, camera);
            let rect = Rect::from_corners(area.min / scale.0, area.max / scale.0);
            let width = if host.kind.call_sign().len() > 4 {
                116.
            } else {
                90.
            };
            let width = (width - if compact { 18. } else { 0. }) * size;
            let pad = vec2(width * 0.5 + 12., height * 0.5 + 6.);
            let bottom = if patrol.away || patrol.choosing {
                68. * status::size(&scale)
            } else {
                0.
            };
            if rect.width() < pad.x * 2. || rect.height() < (pad.y + bottom) * 2. {
                return None;
            }
            let safe = Rect::from_corners(rect.min + pad, rect.max - pad - Vec2::Y * bottom);
            // At eye level the point above a tall character can leave
            // the frame even though their entire torso is in plain view.
            if orbit.distance < 14.
                && !patrol.choosing
                && position(lens, pose.translation + Vec3::Y, rect, rect)
                    .1
                    .is_none()
            {
                return None;
            }
            let (at, edge) = position(lens, pose.translation + Vec3::Y * 2.18, rect, safe);
            let pos = vec2(
                at.x - width * 0.5,
                at.y - if edge.is_some() { height * 0.5 } else { height },
            );
            let area = Rect::from_corners(rect.min + 4., rect.max - 4. - Vec2::Y * bottom);
            let mut pos = pos.max(area.min);
            if let Some(pin) = service.iter().find_map(|node| marker_bounds(node, true)) {
                pos = beside_pin(pos, vec2(width, height), area, pin)?;
            }
            Some((host.kind, width, pos, edge))
        });
    let Some((kind, width, at, edge)) = marker else {
        for (id, ..) in &pins {
            commands.entity(id).try_despawn();
        }
        return;
    };
    let icon = assets.load(if edge.is_some() {
        "kw://v2/art/icons/arrow.png"
    } else {
        "kw://v2/art/icons/pin.png"
    });
    let rotation = UiTransform::from_rotation(Rot2::radians(edge.unwrap_or(0.)));
    if let Ok((id, pin, mut node, hover, mut color)) = pins.single_mut() {
        if pin.0 == kind && pin.1 == size {
            if node.left != px(at.x) || node.top != px(at.y) {
                node.left = px(at.x);
                node.top = px(at.y);
            }
            color.set_if_neq(BackgroundColor(if *hover == Interaction::None {
                PANEL
            } else {
                PANEL.mix(&MINT, 0.19)
            }));
            if let Ok((mut img, mut tf)) = arrows.single_mut() {
                if img.image != icon {
                    img.image = icon;
                }
                tf.set_if_neq(rotation);
            }
            return;
        }
        commands.entity(id).try_despawn();
    }
    let font = assets.load("kw://v2/art/Lato-Bold.ttf");
    commands
        .spawn((
            Pin(kind, size),
            Visit,
            Button,
            Name::new("Find hero"),
            GlobalZIndex(18),
            BackgroundColor(PANEL),
            BorderColor::all(MINT.with_alpha(0.68)),
            Node {
                border_radius: BorderRadius::MAX,
                position_type: PositionType::Absolute,
                top: px(at.y),
                left: px(at.x),
                width: px(width),
                height: px(height),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                column_gap: px(6. * size),
                border: UiRect::all(px(size)),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn((
                Arrow,
                ImageNode::new(icon).with_color(MINT),
                rotation,
                Node {
                    width: px(16. * size),
                    height: px(16. * size),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            for (part, font_size, tint) in [(kind.call_sign(), 15., PAPER), ("O", 13., MINT)] {
                if compact && part == "O" {
                    continue;
                }
                let mut label = p.spawn((
                    Text::new(part),
                    TextColor(tint),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(font_size * size),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                if part == "O" {
                    label.insert((
                        Node {
                            border_radius: BorderRadius::all(px(4.)),
                            padding: UiRect::axes(px(4.), px(1.)),
                            ..default()
                        },
                        BackgroundColor(MINT.with_alpha(0.13)),
                    ));
                }
            }
        });
}
