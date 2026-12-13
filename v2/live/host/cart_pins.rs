//! A small hit area on the actual cart, plus larger handles with the
//! operator tool. Edge handles let a phone user pull in an offscreen cart.
use super::*;
use crate::live::{
    cart::Stop,
    inspect::{MINT, PANEL},
    navigation,
};
use kilowatt_tycoon::resources::{CartStop, Spare};

#[derive(Default)]
pub(in crate::live) struct Handles {
    pub body: Option<Rect>,
    pub tag: Option<Rect>,
    pub locker: Option<Rect>,
}

impl Handles {
    pub(in crate::live) fn grabs(&self, p: Vec2) -> bool {
        [self.body, self.tag]
            .into_iter()
            .flatten()
            .any(|r| r.contains(p))
    }
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Pin {
    Cart,
    Locker,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        update
            .after(orders::advance)
            .after(crate::live::sync_camera)
            .before(UiSystems::Prepare),
    );
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update(
    mut commands: Commands,
    server: Res<AssetServer>,
    (scene, mode, state): (Res<Scene>, Res<ViewMode>, Res<State<AppState>>),
    (build, energy, visit): (Res<BuildState>, Res<EnergyView>, Res<VisitCamera>),
    (sites, map): (Res<MultiSiteManager>, Res<MapCache>),
    (window, scale, view): (
        Single<&Window>,
        Res<UiScale>,
        Single<(&Camera, &Transform, &Orbit)>,
    ),
    mut patrol: ResMut<Patrol>,
    modals: Query<(), BlockingModal>,
    garage: Res<crate::live::garage::Garage>,
    hosts: Query<(), With<Host>>,
    mut pins: Query<(Entity, &Pin, &mut Node, &Children)>,
    mut labels: Query<(&mut Text, &mut TextFont)>,
) {
    patrol.cart = default();
    let (camera, lens, orbit) = *view;
    let area = navigation::viewport(&window, camera);
    let drag = match mode.nav.frame.cart {
        Some(navigation::CartGesture::Hold(at)) => Some(at),
        _ => None,
    };
    let size = (0.9 / scale.0).clamp(1., 2.4);
    let box_size = vec2(121., 36.) * size * scale.0;
    let visible = status::visible(&scene, &mode, &state)
        && !mode.manage
        && !visit.meeting()
        && !energy.open
        && modals.is_empty()
        && !hosts.is_empty()
        && garage.active.is_none()
        && build.selected_tool == BuildTool::Select
        && patrol.destination().is_none();
    let handles = sites
        .active_site()
        .zip(map.cached())
        .filter(|_| visible)
        .and_then(|(site, floor)| {
            let cart = Stop::current(&scene, site, floor).cart.translation + Vec3::Y * 0.6;
            let (at, edge) = locator::position(lens, cart, area, area);
            // A small parked cart must leave the adjacent charger selectable.
            if edge.is_none()
                && (patrol.choosing
                    || !matches!(site.parts_cart.stop, CartStop::Bay(_))
                    || orbit.distance < 20.)
            {
                let side =
                    (area.height() / cart.distance(lens.translation).max(1.) * 1.2).clamp(18., 72.);
                patrol.cart.body = Some(Rect::from_center_size(at, Vec2::splat(side)));
            }
            if !(patrol.choosing || drag.is_some()) {
                return None;
            }
            let min = area.min + box_size * 0.5 + 6.;
            let max = area.max - box_size * 0.5 - vec2(6., 68. * size * scale.0);
            if min.x > max.x || min.y + box_size.y > max.y {
                return None;
            }
            let safe = Rect::from_corners(min, max);
            let (handle, _) = locator::position(lens, cart, area, safe);
            let counter = Stop::locker(&scene, site).counter().translation + Vec3::Y * 1.9;
            let (tip, _) = locator::position(lens, counter, area, safe);
            let tag = (handle + Vec2::Y * box_size.y).clamp(min, max);
            let mut rack = (tip - Vec2::Y * box_size.y * 0.64).clamp(min, max);
            if (tag - rack).abs().cmplt(box_size + 6.).all() {
                let d = box_size.y + 6.;
                rack.y = if tag.y - d >= min.y {
                    tag.y - d
                } else {
                    tag.y + d
                };
            }
            let cart_rect = Rect::from_center_size(tag, box_size);
            let locker_rect = Rect::from_center_size(rack, box_size);
            patrol.cart.tag = Some(cart_rect);
            patrol.cart.locker = Some(locker_rect);
            let count = Spare::ALL
                .into_iter()
                .filter(|&p| site.parts_cart.has(p))
                .count();
            let text = if drag.is_some() {
                patrol
                    .cart_hint
                    .clone()
                    .unwrap_or_else(|| "Move cart".into())
            } else {
                format!("Cart   {count} / 4")
            };
            let hand = drag.map_or(cart_rect, |pos| {
                Rect::from_center_size((pos - Vec2::Y * box_size.y).clamp(min, max), box_size)
            });
            Some([
                (Pin::Cart, hand, text),
                (
                    Pin::Locker,
                    locker_rect,
                    if count == 4 {
                        "Parts locker"
                    } else {
                        "Restock   R"
                    }
                    .into(),
                ),
            ])
        });
    let Some(tags) = handles else {
        for (e, ..) in &pins {
            commands.entity(e).try_despawn();
        }
        return;
    };
    for (kind, rect, text) in tags {
        let node = Node {
            position_type: PositionType::Absolute,
            left: px(rect.min.x / scale.0),
            top: px(rect.min.y / scale.0),
            width: px(box_size.x / scale.0),
            height: px(box_size.y / scale.0),
            border: UiRect::all(px(1.5 * size)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        };
        let font_size = 16. * size;
        if let Some((_, _, mut old, children)) = pins.iter_mut().find(|(_, p, ..)| **p == kind) {
            old.set_if_neq(node);
            if let Ok((mut label, mut font)) = labels.get_mut(children[0]) {
                label.set_if_neq(Text::new(text));
                if font.font_size != FontSize::Px(font_size) {
                    font.font_size = FontSize::Px(font_size);
                }
            }
        } else {
            let (fill, ink, z) = if kind == Pin::Cart {
                (Color::srgb_u8(255, 197, 68), PANEL, 23)
            } else {
                (PANEL, MINT, 22)
            };
            commands
                .spawn((
                    kind,
                    #[cfg(target_arch = "wasm32")]
                    kilowatt_tycoon::systems::test_bridge::DragHandle(match kind {
                        Pin::Cart => "PartsCart",
                        Pin::Locker => "PartsLocker",
                    }),
                    Node {
                        border_radius: BorderRadius::all(px(10. * size)),
                        ..node
                    },
                    Pickable::IGNORE,
                    GlobalZIndex(z),
                    BorderColor::all(ink),
                    BackgroundColor(fill),
                ))
                .with_child((
                    Text::new(text),
                    TextColor(ink),
                    Pickable::IGNORE,
                    TextFont {
                        font: server.load("kw://v2/art/Lato-Bold.ttf").into(),
                        font_size: FontSize::Px(font_size),
                        ..default()
                    },
                ));
        }
    }
}
