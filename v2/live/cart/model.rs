//! One frame for both the lot and the close-up. At a cabinet the transit
//! cases come off and the cradle spacing matches its actual cassettes.
use super::*;
use crate::live::{ViewMode, garage::Garage};
use kilowatt_tycoon::resources::{MultiSiteManager, Spare};

#[derive(Component)]
pub(in crate::live) struct Cart {
    model: usize,
    markings: Entity,
}
#[derive(Component)]
struct Case(Spare);
#[derive(Component)]
struct Locker;

pub(in crate::live) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        draw.after(host::advance)
            .before(TransformSystems::Propagate),
    );
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw(
    mut commands: Commands,
    scene: Res<Scene>,
    mode: Res<ViewMode>,
    sites: Res<MultiSiteManager>,
    garage: Res<Garage>,
    patrol: Res<host::Patrol>,
    mut map: ResMut<host::MapCache>,
    hero: Query<(), With<host::Host>>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut carts: Query<(Entity, &mut Cart, &mut Transform, &mut Visibility), Without<Locker>>,
    mut lockers: Query<(Entity, &mut Transform), With<Locker>>,
    mut cases: Query<(&Case, &mut Visibility, &mut Transform), (Without<Cart>, Without<Locker>)>,
) {
    let Some(site) = sites
        .active_site()
        .filter(|s| scene.active && scene.site == Some(s.id) && !mode.flat && !hero.is_empty())
    else {
        for (e, ..) in &carts {
            commands.entity(e).try_despawn();
        }
        for (e, ..) in &lockers {
            commands.entity(e).try_despawn();
        }
        return;
    };
    let stop = Stop::current(&scene, site, map.surface(&scene, site));
    let counter = Stop::locker(&scene, site).counter();
    let dock = garage.active.as_ref().and_then(|s| s.repair_tray());
    let (frame, model) = dock.unwrap_or((stop.cart, 2));
    // The detail lens sits inside the loaded cart at the entrance. Hide the
    // whole frame for this shot so the cases retain their individual states.
    let visibility = if mode.portrait == Some(host::Shot::Detail) {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    if let Ok((_, mut pose)) = lockers.single_mut() {
        pose.set_if_neq(counter);
    } else {
        commands.spawn((
            Name::new("Parts locker"),
            Locker,
            counter,
            Mesh3d(meshes.add(cabinet::parts_locker())),
            MeshMaterial3d(materials.add(StandardMaterial {
                perceptual_roughness: 0.53,
                ..default()
            })),
            Pickable::IGNORE,
        ));
    }
    let show = |part| {
        let loaded = patrol.transfer.is_some_and(|t| t.part == part);
        if dock.is_none() && (site.parts_cart.has(part) || loaded) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    if let Ok((e, mut cart, mut pose, mut visible)) = carts.single_mut() {
        pose.set_if_neq(frame);
        visible.set_if_neq(visibility);
        if cart.model != model {
            cart.model = model;
            let (body, ink) = cabinet::cart_frame(model);
            commands.entity(e).insert(Mesh3d(meshes.add(body)));
            commands
                .entity(cart.markings)
                .insert(Mesh3d(meshes.add(ink)));
        }
        for (case, mut visible, mut position) in &mut cases {
            visible.set_if_neq(show(case.0));
            position.set_if_neq(
                patrol
                    .transfer
                    .filter(|t| t.part == case.0)
                    .map_or(Transform::IDENTITY, |t| t.local),
            );
        }
    } else {
        let paint = materials.add(StandardMaterial {
            perceptual_roughness: 0.45,
            metallic: 0.14,
            ..default()
        });
        let (body, ink) = cabinet::cart_frame(model);
        let markings = commands
            .spawn((
                Name::new("Cart markings"),
                Mesh3d(meshes.add(ink)),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color_texture: Some(server.load("kw://v2/art/charger/service.png")),
                    perceptual_roughness: 0.44,
                    ..default()
                })),
                bevy::light::NotShadowCaster,
                Pickable::IGNORE,
            ))
            .id();
        commands
            .spawn((
                Name::new("Parts cart"),
                Cart { model, markings },
                frame,
                visibility,
                Mesh3d(meshes.add(body)),
                MeshMaterial3d(paint.clone()),
                Pickable::IGNORE,
            ))
            .add_child(markings)
            .with_children(|p| {
                for (i, spare) in Spare::ALL.into_iter().enumerate() {
                    p.spawn((
                        Name::new(spare.name()),
                        Case(spare),
                        show(spare),
                        Mesh3d(meshes.add(cabinet::travel_case(i))),
                        MeshMaterial3d(paint.clone()),
                        Pickable::IGNORE,
                    ));
                }
            });
    }
}
