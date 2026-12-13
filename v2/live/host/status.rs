//! A single contextual direction while giving an order, then one line
//! for a current assignment. No permanent panel or full-screen overlay.
use super::*;
use crate::live::inspect::{DIM, MINT, PANEL, PAPER, TILE};
use kilowatt_tycoon::resources::{HeroAssignment, Spare};
use kilowatt_tycoon::ui::input::{Button, Interaction};

#[derive(Component)]
struct Prompt(f32);

pub(super) fn size(scale: &UiScale) -> f32 {
    (0.78 / scale.0).clamp(1., 2.2)
}
#[derive(Component)]
struct Hint;
#[derive(Component)]
struct Control;
#[derive(Component)]
struct Watch;

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (prompt, trail)
            .after(orders::advance)
            .before(UiSystems::Prepare)
            .before(TransformSystems::Propagate),
    );
}

pub(super) fn visible(scene: &Scene, mode: &ViewMode, state: &State<AppState>) -> bool {
    scene.active
        && *state.get() == AppState::Playing
        && mode.photo.is_none()
        && !mode.flat
        && !mode.locations
        && !mode.follow.enabled
        && !mode.view_controls
        && !mode.drawer
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn prompt(
    mut commands: Commands,
    server: Res<AssetServer>,
    (scene, mode, state): (Res<Scene>, Res<ViewMode>, Res<State<AppState>>),
    patrol: Res<Patrol>,
    (hero, units, sites): (
        Res<HeroAssignment>,
        Query<&kilowatt_tycoon::components::Charger>,
        Res<MultiSiteManager>,
    ),
    visit: Res<VisitCamera>,
    selected: Res<SelectedChargerEntity>,
    modals: Query<(), BlockingModal>,
    hosts: Query<(&Host, &motion::Action, &Transform)>,
    pins: Query<&crate::live::welcome::assistance::LotPin>,
    overlay: Query<(Entity, &Prompt)>,
    scale: Res<UiScale>,
    mut lines: Query<&mut Text, With<Hint>>,
    mut controls: Query<
        (
            &mut Order,
            &Children,
            &Interaction,
            &mut BackgroundColor,
            &mut Name,
        ),
        With<Control>,
    >,
    mut watches: Query<
        (&mut Node, &Interaction, &mut BackgroundColor),
        (With<Watch>, Without<Control>),
    >,
    mut label: Query<&mut Text, Without<Hint>>,
) {
    let display = hosts
        .single()
        .ok()
        .filter(|_| {
            visible(&scene, &mode, &state)
                && !visit.meeting()
                && modals.is_empty()
                && selected.0.is_none()
        })
        .and_then(|(host, action, pose)| {
            let name = orders::call_sign(host.kind);
            if patrol.choosing {
                let prompt = patrol
                    .message()
                    .unwrap_or(if mode.nav.frame.cart.is_some() {
                        "Drop on a charger or the locker"
                    } else if *action == motion::Action::Run {
                        "Running   ·   Release to stop"
                    } else {
                        "Tap to move   ·   Hold to run   ·   Drag cart"
                    });
                let mut line = format!("{name}   ·   {prompt}");
                if mode.nav.frame.cart.is_none()
                    && let Some(site) = sites.active_site().filter(|s| !s.parts_cart.full())
                {
                    let empty = Spare::ALL
                        .into_iter()
                        .filter(|&p| !site.parts_cart.has(p))
                        .map(Spare::name)
                        .collect::<Vec<_>>()
                        .join(", ");
                    line.push_str(&format!(
                        "\nOut of {}   ·   Restock [R]",
                        empty.to_lowercase()
                    ));
                }
                Some((line, Order::Cancel, "Cancel   Esc"))
            } else if pins.iter().any(|pin| pin.operator) {
                // Watch and Recall already belong to the active call.
                None
            } else if let Some(task) = patrol.journey(pose.translation.xz(), &units) {
                Some((format!("{name}   ·   {task}"), Order::Stop, "Stop here"))
            } else if *action == motion::Action::Observe {
                Some((
                    format!("{name}   ·   Watching the technician"),
                    Order::Recall,
                    "Recall",
                ))
            } else if let Some(status) = patrol.status(&hero) {
                Some((format!("{name}   ·   {status}"), Order::Recall, "Recall"))
            } else {
                None
            }
        });
    let scale = size(&scale);
    let mut keep = false;
    for (root, prompt) in &overlay {
        if display.is_none() || prompt.0 != scale {
            commands.entity(root).try_despawn();
        } else {
            keep = true;
        }
    }
    let Some((title, cmd, button)) = display else {
        return;
    };
    let watch = if matches!(cmd, Order::Recall | Order::Stop) {
        Display::Flex
    } else {
        Display::None
    };
    if keep {
        for mut line in &mut lines {
            line.set_if_neq(Text::new(&title));
        }
        for (mut node, press, mut bg) in &mut watches {
            if node.display != watch {
                node.display = watch;
            }
            bg.set_if_neq(BackgroundColor(if *press == Interaction::None {
                TILE
            } else {
                TILE.mix(&MINT, 0.2)
            }));
        }
        for (mut order, children, i, mut bg, mut name) in &mut controls {
            if name.as_str() != button {
                *name = Name::new(button);
            }
            order.set_if_neq(cmd);
            bg.set_if_neq(BackgroundColor(if *i != Interaction::None {
                TILE.mix(&DIM, 0.25)
            } else {
                TILE
            }));
            for child in children.iter() {
                if let Ok(mut t) = label.get_mut(child) {
                    t.set_if_neq(Text::new(button));
                }
            }
        }
        return;
    }
    let font = TextFont {
        font: server.load("kw://v2/art/Lato-Bold.ttf").into(),
        font_size: FontSize::Px(16. * scale),
        ..default()
    };
    commands
        .spawn((
            Prompt(scale),
            GlobalZIndex(29),
            FocusPolicy::Block,
            Interaction::None,
            BackgroundColor(PANEL.with_alpha(0.97)),
            BorderColor::all(MINT.with_alpha(0.33)),
            Node {
                border_radius: BorderRadius::all(px(13)),
                position_type: PositionType::Absolute,
                right: px(16),
                bottom: px(84),
                max_width: percent(90),
                padding: UiRect::axes(px(11), px(8)),
                border: UiRect::all(px(1)),
                column_gap: px(12. * scale),
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn((
                ImageNode::new(server.load("kw://v2/art/icons/shield.png")).with_color(MINT),
                Node {
                    width: px(20. * scale),
                    height: px(20. * scale),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            p.spawn((
                Hint,
                Text::new(title),
                font.clone(),
                TextColor(PAPER),
                Pickable::IGNORE,
            ));
            p.spawn((
                Name::new("View operator"),
                Watch,
                Visit,
                Button,
                BackgroundColor(TILE),
                Node {
                    border_radius: BorderRadius::all(px(8)),
                    display: watch,
                    padding: UiRect::axes(px(12. * scale), px(8. * scale)),
                    ..default()
                },
            ))
            .with_child((
                Text::new(if scale > 1.16 {
                    "View"
                } else {
                    "Hero view   O"
                }),
                font.clone(),
                TextColor(MINT),
                Pickable::IGNORE,
            ));
            p.spawn((
                Control,
                Button,
                Name::new(button),
                cmd,
                BackgroundColor(TILE),
                Node {
                    border_radius: BorderRadius::all(px(8)),
                    padding: UiRect::axes(px(12. * scale), px(8. * scale)),
                    ..default()
                },
            ))
            .with_child((Text::new(button), font, TextColor(MINT), Pickable::IGNORE));
        });
}

struct Guide {
    mat: Handle<StandardMaterial>,
    ring: Handle<Mesh>,
    dot: Handle<Mesh>,
    entities: Vec<Entity>,
}

// Keep a dark edge against pale paving and a luminous centre over grass.
// Each marker is one shared mesh, depth tested against the actual station.
fn marker(ring: bool) -> Mesh {
    let ink = [0.015, 0.055, 0.078, 1.];
    let mint = [0.27, 2.55, 1.42, 1.];
    let band = |inner, outer, color: [f32; 4]| {
        let mut mesh = if inner == 0. {
            Mesh::from(Circle::new(outer))
        } else {
            Mesh::from(Annulus::new(inner, outer))
        };
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![color; mesh.count_vertices()]);
        mesh
    };
    if ring {
        let mut mesh = band(0.315, 0.369, ink);
        mesh.merge(&band(0.369, 0.514, mint)).unwrap();
        mesh.merge(&band(0.514, 0.568, ink)).unwrap();
        mesh
    } else {
        let mut mesh = band(0., 0.102, mint);
        mesh.merge(&band(0.102, 0.147, ink)).unwrap();
        mesh
    }
}

#[allow(clippy::too_many_arguments)]
fn trail(
    mut commands: Commands,
    mut guide: Local<Option<Guide>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    (scene, mode, state): (Res<Scene>, Res<ViewMode>, Res<State<AppState>>),
    patrol: Res<Patrol>,
    map: Res<orders::MapCache>,
    hosts: Query<&Transform, With<Host>>,
    (pointer, projection): (Res<GamePointer>, WorldProjection),
    visit: Res<VisitCamera>,
    orbit: Single<&Orbit>,
) {
    let active = visible(&scene, &mode, &state)
        && !visit.meeting()
        && (patrol.choosing
            || patrol.destination().is_some()
            || (patrol.away && orbit.distance > 14.));
    let Some(at) = hosts.single().ok().filter(|_| active) else {
        if let Some(g) = guide.as_mut() {
            for id in g.entities.drain(..) {
                commands.entity(id).try_despawn();
            }
        }
        return;
    };
    let g = guide.get_or_insert_with(|| Guide {
        mat: materials.add(StandardMaterial {
            unlit: true,
            ..default()
        }),
        ring: meshes.add(marker(true)),
        dot: meshes.add(marker(false)),
        entities: Vec::new(),
    });
    let mut n = 0;
    // A thin in-world mark can fall below one pixel at site scale. Keep
    // the pips legible in the overview without enlarging them in closeups.
    let level = (orbit.distance / 29.).clamp(1., 2.55);
    let mut mark = |p: Vec2, ring: bool, size: f32| {
        let y = map.cached().map_or(at.translation.y, |s| s.height(p));
        let pose = Transform::from_xyz(p.x, y + 0.046 * level + 0.02, p.y)
            .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
            .with_scale(Vec3::splat(size * if ring { level.sqrt() } else { level }));
        let mesh = Mesh3d(if ring { g.ring.clone() } else { g.dot.clone() });
        if let Some(&e) = g.entities.get(n) {
            commands.entity(e).insert((pose, mesh));
        } else {
            let id = commands
                .spawn((
                    pose,
                    mesh,
                    MeshMaterial3d(g.mat.clone()),
                    NotShadowCaster,
                    Pickable::IGNORE,
                    Name::new("Operator route"),
                ))
                .id();
            g.entities.push(id);
        }
        n += 1;
    };
    let mut prev = at.translation.xz();
    mark(prev, true, 1.3);
    if patrol.choosing {
        if let Some(p) = pointer
            .screen_position
            .and_then(|p| projection.active()?.world_at(p))
        {
            mark(scene.map(p).xz(), true, 1.);
        }
    } else if let Some(goal) = patrol.destination() {
        mark(goal, true, 1.1);
        let mut gap = 0.93 * level.sqrt();
        for stop in patrol.directions() {
            let along = stop - prev;
            let length = along.length();
            while gap < length {
                let p = prev + along * (gap / length);
                if p.distance(goal) > 0.74 * level.sqrt() {
                    mark(p, false, 1.);
                }
                gap += 0.78 * level.sqrt();
            }
            gap -= length;
            prev = stop;
        }
    }
    for e in g.entities.drain(n..) {
        commands.entity(e).try_despawn();
    }
}
