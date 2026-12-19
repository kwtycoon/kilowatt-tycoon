//! Project the game's own visual events onto lightweight camera-facing quads.
//! Their lifetime, colour, progress, and animation stay with the original ECS.
use super::Scene;
use bevy::{camera::visibility::VisibilitySystems, light::NotShadowCaster, prelude::*};
use kilowatt_tycoon::{
    components::{
        AntiTheftShieldIndicator, BelongsToSite, Driver, DriverMood, DriverState, Transformer,
        TransformerVisualTier,
    },
    helpers::{ChargerHitTarget, WorldProjection},
    resources::{ImageAssets, MultiSiteManager, SiteGrid, StructureSize},
    systems::sprite::{
        BrokenChargerIcon, DriverCharacterSprite, FaultPulseVfx, FloatingMoney, FloatingMoneyText,
        FloatingWrench, FrustrationIndicator, HackerLootBubble, HackingGlitchVfx,
        PowerThrottleIcon, RobberLootBubble, SecurityAlertBubble, StealingSparkVfx, TheftAlarmVfx,
        VehicleSoCBar,
    },
};

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, labels);
    app.add_systems(
        PostUpdate,
        draw.after(TransformSystems::Propagate)
            .after(VisibilitySystems::VisibilityPropagate)
            .before(VisibilitySystems::CheckVisibility),
    );
}

struct Quad {
    entity: Entity,
    material: Handle<StandardMaterial>,
    texture: Option<Handle<Image>>,
    target: Option<Entity>,
    color: Color,
}

#[derive(Default)]
struct Pool {
    plane: Option<Handle<Mesh>>,
    wrench: Option<Handle<Image>>,
    quads: Vec<Quad>,
}

type Marker = Or<(
    With<BrokenChargerIcon>,
    With<DriverCharacterSprite>,
    With<VehicleSoCBar>,
    With<PowerThrottleIcon>,
    With<FrustrationIndicator>,
    With<AntiTheftShieldIndicator>,
    With<FaultPulseVfx>,
    With<TheftAlarmVfx>,
    With<StealingSparkVfx>,
    With<HackingGlitchVfx>,
)>;

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    scene: Res<Scene>,
    (mode, garage): (Res<super::ViewMode>, Res<super::garage::Garage>),
    selected: Res<kilowatt_tycoon::resources::SelectedChargerEntity>,
    sites: Res<MultiSiteManager>,
    (assets, server): (Res<ImageAssets>, Res<AssetServer>),
    camera: Single<&GlobalTransform, With<super::Orbit>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut pool: Local<Pool>,
    repairs: super::equipment::Repairs,
    anchors: Query<(
        &GlobalTransform,
        &BelongsToSite,
        Option<&InheritedVisibility>,
        Option<&Driver>,
        Option<&kilowatt_tycoon::components::Charger>,
    )>,
    markers: Query<
        (
            &Sprite,
            Option<&BrokenChargerIcon>,
            Option<&DriverCharacterSprite>,
            Option<&VehicleSoCBar>,
            Option<&PowerThrottleIcon>,
            Option<&FrustrationIndicator>,
            Option<&ChildOf>,
            Option<&FaultPulseVfx>,
            Option<&TheftAlarmVfx>,
            Option<&StealingSparkVfx>,
            Option<&HackingGlitchVfx>,
        ),
        Marker,
    >,
    floats: Query<
        (
            &GlobalTransform,
            &Sprite,
            Option<&FloatingMoney>,
            Option<&FloatingWrench>,
        ),
        Or<(With<FloatingMoney>, With<FloatingWrench>)>,
    >,
    transformers: Query<&Transformer>,
    pins: Query<&super::welcome::assistance::LotPin>,
) {
    let Pool {
        plane,
        wrench,
        quads,
    } = &mut *pool;
    let mut count = 0;
    if scene.active
        && garage.active.is_none()
        && mode.photo.is_none()
        && mode.detail.is_none()
        && let Some(site) = sites.active_site()
    {
        let plane = plane.get_or_insert_with(|| meshes.add(Rectangle::default()));
        let rotation = camera.rotation();
        let right = rotation * Vec3::X;
        let up = rotation * Vec3::Y;
        let forward = rotation * Vec3::Z;
        let scale = |p: Vec3| (camera.translation().distance(p) * 0.013).clamp(0.59, 1.86);
        let mut emit = |commands: &mut Commands,
                        target: Option<Entity>,
                        position: Vec3,
                        size: Vec2,
                        image: Option<&Handle<Image>>,
                        color: Color| {
            let transform = Transform::from_translation(position)
                .with_rotation(rotation)
                .with_scale(size.extend(1.));
            let texture = image.cloned();
            if let Some(q) = quads.get_mut(count) {
                if (q.texture != texture || q.color != color)
                    && let Some(mut mat) = mats.get_mut(&q.material)
                {
                    mat.base_color_texture = texture.clone();
                    mat.base_color = color;
                    q.texture = texture;
                    q.color = color;
                }
                commands
                    .entity(q.entity)
                    .insert((transform, GlobalTransform::from(transform)));
            } else {
                let material = mats.add(StandardMaterial {
                    unlit: true,
                    alpha_mode: AlphaMode::Blend,
                    base_color: color,
                    base_color_texture: texture.clone(),
                    ..default()
                });
                let entity = commands
                    .spawn((
                        Mesh3d(plane.clone()),
                        MeshMaterial3d(material.clone()),
                        transform,
                        GlobalTransform::from(transform),
                        NotShadowCaster,
                    ))
                    .id();
                quads.push(Quad {
                    entity,
                    material,
                    texture,
                    target: None,
                    color,
                });
            }
            // A pooled quad may change roles when a car or a fault disappears.
            let q = &mut quads[count];
            if q.target != target {
                if let Some(charger) = target {
                    commands.entity(q.entity).insert(ChargerHitTarget(charger));
                } else {
                    commands.entity(q.entity).remove::<ChargerHitTarget>();
                }
                q.target = target;
            }
            count += 1;
        };
        let offset = site.world_offset();
        let base_height = |p: Vec2| {
            let (x, y) = SiteGrid::world_to_grid(p - offset);
            if site.grid.canopy_covering_tile(x, y).is_some() {
                5.5
            } else {
                2.36
            }
        };
        for (sprite, fault, mood, bar, throttle, frustrated, parent, pulse, theft, spark, hack) in
            &markers
        {
            let actor = fault
                .map(|i| i.charger_entity)
                .or_else(|| mood.map(|i| i.driver_entity))
                .or_else(|| bar.map(|i| i.driver_entity))
                .or_else(|| throttle.map(|i| i.charger_entity))
                .or_else(|| frustrated.map(|i| i.driver_entity))
                .or_else(|| pulse.map(|i| i.charger_entity))
                .or_else(|| theft.map(|i| i.charger_entity))
                .or_else(|| spark.map(|i| i.charger_entity))
                .or_else(|| hack.map(|i| i.hacker_entity))
                .or_else(|| parent.map(ChildOf::parent));
            let Some((gt, owner, visible, driver, unit)) =
                actor.and_then(|id| anchors.get(id).ok())
            else {
                continue;
            };
            if scene.site != Some(owner.site_id) || visible.is_some_and(|v| !v.get()) {
                continue;
            }
            let world = gt.translation().truncate();
            let p = scene.map(world);
            let s = scale(p);
            let anchor = p + Vec3::Y * base_height(world);
            if mood.is_some() && driver.is_none_or(|d| d.mood == DriverMood::Neutral) {
                continue;
            }
            // The active rescue already points to its handle. Leave other
            // faults clickable even when two cars need help at once.
            if (fault.is_some() || pulse.is_some())
                && pins.iter().any(|pin| Some(pin.unit) == actor)
            {
                continue;
            }
            // At inspection range the lamp, caption and grinder particles
            // replace the alert rings and flashing map sprite. Keep the
            // clickable fault marker overhead.
            if (mode.follow.enabled || camera.translation().distance(anchor) < 10.)
                && (hack.is_some() || theft.is_some() || pulse.is_some() || spark.is_some())
            {
                continue;
            }
            let repair = actor
                .zip(unit)
                .filter(|_| fault.is_some() || pulse.is_some())
                .and_then(|(id, c)| repairs.progress(id, c, site));
            if repair.is_some() && pulse.is_some() {
                continue;
            }
            if bar.is_some() || repair.is_some() {
                if mode.follow.enabled
                    || (selected.0.is_some() && camera.translation().distance(anchor) < 17.)
                    || (repair.is_some() && camera.translation().distance(anchor) < 6.5)
                {
                    // The inspector or caption already gives exact progress and power.
                    continue;
                }
                let charge = driver
                    .filter(|d| d.state == DriverState::Charging)
                    .map(Driver::charge_progress);
                if let Some(fill) = repair.or(charge) {
                    let target = fault.map(|f| f.charger_entity);
                    if repair.is_some() {
                        let icon = wrench
                            .get_or_insert_with(|| server.load("kw://v2/art/icons/wrench.png"));
                        let center = anchor + up * 0.76 * s;
                        for (offset, color) in [
                            (-up * 0.036 * s, Color::srgb_u8(10, 21, 34)),
                            (forward * 0.018, Color::srgb_u8(255, 202, 100)),
                        ] {
                            emit(
                                &mut commands,
                                target,
                                center + offset,
                                Vec2::splat(1.10 * s),
                                Some(icon),
                                color,
                            );
                        }
                    }
                    emit(
                        &mut commands,
                        target,
                        anchor,
                        vec2(1.98, 0.175) * s,
                        None,
                        Color::srgba(0.02, 0.03, 0.05, 0.9),
                    );
                    if fill > 0.001 {
                        let origin = anchor + forward * 0.018 - right * 0.91 * s * (1. - fill);
                        emit(
                            &mut commands,
                            target,
                            origin,
                            vec2(1.82 * fill, 0.105) * s,
                            None,
                            Color::srgb_u8(95, 232, 185),
                        );
                    }
                }
                continue;
            }
            let (at, width) = if let Some(v) = pulse {
                (p + Vec3::Y * 1.24, 2.25 + 0.35 * v.pulse_time.sin())
            } else if theft.is_some() || hack.is_some() {
                (anchor + up * 0.68 * s, 1.55 * s)
            } else if spark.is_some() {
                (p + Vec3::Y * 1.15 + forward * 0.68, 0.97)
            } else if mood.is_some() {
                (anchor + up * 0.69 * s, 0.98 * s)
            } else if frustrated.is_some() {
                (anchor + (right * 0.91 + up * 0.66) * s, 0.82 * s)
            } else if fault.is_some() {
                (anchor + up * 0.65 * s, 1.43 * s)
            } else if throttle.is_some() {
                (anchor + up * 0.55 * s, 1.14 * s)
            } else {
                (anchor - right * 0.71 * s, 0.68 * s)
            };
            emit(
                &mut commands,
                fault.map(|i| i.charger_entity),
                at,
                Vec2::splat(width),
                Some(&sprite.image),
                sprite.color,
            );
        }
        // Undo the sprite's screen-up animation before lifting it vertically.
        for (gt, sprite, cash, wrench) in &floats {
            let (rise, age) = if let Some(f) = cash {
                (20. + 40. * f.lifetime, f.lifetime / f.max_lifetime)
            } else if let Some(f) = wrench {
                (
                    if f.rotation_speed == 0. { 20. } else { 15. } + 50. * f.lifetime,
                    f.lifetime / f.max_lifetime,
                )
            } else {
                continue;
            };
            let world = gt.translation().truncate() - Vec2::Y * rise;
            let (x, y) = SiteGrid::world_to_grid(world - offset);
            if !site.grid.is_valid(x, y) {
                continue;
            }
            let p = scene.map(world) + Vec3::Y * (base_height(world) + 0.7 + 2. * age);
            emit(
                &mut commands,
                None,
                p,
                Vec2::splat((1.55 - 0.45 * age) * scale(p)),
                Some(&sprite.image),
                sprite.color,
            );
        }
        for transformer in &transformers {
            if scene.site != Some(transformer.site_id) {
                continue;
            }
            let (x, y) = transformer.grid_pos;
            let world = offset + SiteGrid::multi_tile_center(x, y, StructureSize::TwoByTwo);
            let p = scene.map(world);
            if transformer.on_fire {
                continue;
            }
            if transformer.destroyed || transformer.visual_tier != TransformerVisualTier::Normal {
                let icon = if transformer.destroyed
                    || transformer.visual_tier == TransformerVisualTier::Critical
                {
                    &assets.icon_fault
                } else {
                    &assets.icon_warning
                };
                emit(
                    &mut commands,
                    None,
                    p + Vec3::Y * 4.4,
                    Vec2::splat(1.85 * scale(p)),
                    Some(icon),
                    Color::WHITE,
                );
            }
        }
    }
    for q in quads.drain(count..) {
        commands.entity(q.entity).try_despawn();
    }
}

// Text2d renders only in the map camera. Reflect the original text in UI
// space so the amount and incident outcome remain legible at any zoom.
#[allow(clippy::type_complexity)]
fn labels(
    mut commands: Commands,
    perspective: WorldProjection,
    sites: Res<MultiSiteManager>,
    messages: Query<
        (
            Entity,
            &Text2d,
            &TextColor,
            &GlobalTransform,
            Option<&ChildOf>,
            Option<&SecurityAlertBubble>,
            Option<&HackerLootBubble>,
            Option<&RobberLootBubble>,
        ),
        Or<(
            With<FloatingMoneyText>,
            With<SecurityAlertBubble>,
            With<HackerLootBubble>,
            With<RobberLootBubble>,
        )>,
    >,
    receipts: Query<(&GlobalTransform, &FloatingMoney)>,
    actors: Query<(&GlobalTransform, &BelongsToSite)>,
    mut labels: Local<std::collections::HashMap<Entity, Entity>>,
) {
    let mut previous = std::mem::take(&mut *labels);
    if let Some(view) = perspective.active().filter(|v| v.site.is_some())
        && let Some(site) = sites.active_site()
    {
        for (source, text, color, gt, parent, alert, hacker, robber) in &messages {
            let (world, height, shift) =
                if let Some((gt, money)) = parent.and_then(|p| receipts.get(p.parent()).ok()) {
                    let pos = gt.translation() - Vec3::Y * (20. + 40. * money.lifetime);
                    let (x, y) = SiteGrid::world_to_grid(pos.truncate() - site.world_offset());
                    let base = if site.grid.canopy_covering_tile(x, y).is_some() {
                        6.2
                    } else {
                        3.06
                    };
                    (pos, base + 2. * money.lifetime / money.max_lifetime, 13.)
                } else if let Some(alert) = alert {
                    (
                        gt.translation() - Vec3::Y * (40. + 25. * alert.lifetime),
                        3.1 + alert.lifetime,
                        -47.,
                    )
                } else {
                    let actor = hacker
                        .map(|m| m.hacker_entity)
                        .or_else(|| robber.map(|m| m.robber_entity));
                    let Some((gt, owner)) = actor.and_then(|id| actors.get(id).ok()) else {
                        continue;
                    };
                    if owner.site_id != site.id {
                        continue;
                    }
                    (gt.translation(), 2.71, -3.4 * text.0.len() as f32)
                };
            let (x, y) = SiteGrid::world_to_grid(world.truncate() - site.world_offset());
            if !site.grid.is_valid(x, y) {
                continue;
            }
            let Some(p) = view.overlay(world, 0., height) else {
                continue;
            };
            let id = previous.remove(&source).unwrap_or_else(|| {
                commands
                    .spawn((
                        Text::new(text.0.clone()),
                        TextFont {
                            font_size: FontSize::Px(13.),
                            ..default()
                        },
                        TextShadow {
                            offset: Vec2::splat(1.5),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .id()
            });
            commands.entity(id).insert((
                TextColor(color.0),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(p.x + shift),
                    top: px(p.y - 8.),
                    ..default()
                },
            ));
            labels.insert(source, id);
        }
    }
    for id in previous.into_values() {
        commands.entity(id).try_despawn();
    }
}
