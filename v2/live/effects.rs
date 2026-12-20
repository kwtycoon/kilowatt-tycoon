//! Shared 3D markers use live equipment and vehicle poses. The other effects
//! mirror the map's sprite events when a local campaign is running.
mod reactions;
use super::Scene;
use bevy::{camera::visibility::VisibilitySystems, light::NotShadowCaster, prelude::*};
use kilowatt_tycoon::{
    components::{AntiTheftShieldIndicator, BelongsToSite, Transformer, TransformerVisualTier},
    helpers::{ChargerHitTarget, WorldProjection},
    resources::{ImageAssets, MultiSiteManager, SiteGrid, StructureSize},
    systems::sprite::{
        FloatingMoney, FloatingMoneyText, FloatingWrench, HackerLootBubble, HackingGlitchVfx,
        PowerThrottleIcon, RobberLootBubble, SecurityAlertBubble, StealingSparkVfx, TheftAlarmVfx,
    },
};

/// The UI lays out speech and power meters before the next frame's
/// traffic pass. Reserve the last rendered positions like other world labels.
#[derive(Resource, Default)]
pub(super) struct MarkerAreas(pub std::collections::HashMap<Entity, Rect>);

pub(super) fn install(app: &mut App) {
    app.init_resource::<MarkerAreas>()
        .add_systems(Update, labels);
    app.add_systems(
        PostUpdate,
        draw.after(super::traffic::Track)
            .after(super::hud::WorldLabels)
            .after(TransformSystems::Propagate)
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
    quads: Vec<Quad>,
}

// Reuse materials and entities across frames. Billboards and ground
// decals share one plane. Only the actual service marker accepts a hit.
struct Layer<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    plane: &'a Handle<Mesh>,
    quads: &'a mut Vec<Quad>,
    mats: &'a mut Assets<StandardMaterial>,
    meshes: &'a mut Assets<Mesh>,
    rotation: Quat,
    count: usize,
}

impl Layer<'_, '_, '_> {
    fn paint(
        &mut self,
        target: Option<Entity>,
        transform: Transform,
        image: Option<&Handle<Image>>,
        color: Color,
    ) {
        let texture = image.cloned();
        if let Some(q) = self.quads.get_mut(self.count) {
            if (q.texture != texture || q.color != color)
                && let Some(mut mat) = self.mats.get_mut(&q.material)
            {
                mat.base_color_texture = texture.clone();
                mat.base_color = color;
                q.texture = texture;
                q.color = color;
            }
            self.commands
                .entity(q.entity)
                .insert((transform, GlobalTransform::from(transform)));
        } else {
            let material = self.mats.add(StandardMaterial {
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                base_color: color,
                base_color_texture: texture.clone(),
                ..default()
            });
            let entity = self
                .commands
                .spawn((
                    Mesh3d(self.plane.clone()),
                    MeshMaterial3d(material.clone()),
                    transform,
                    GlobalTransform::from(transform),
                    NotShadowCaster,
                    Pickable::IGNORE,
                ))
                .id();
            self.quads.push(Quad {
                entity,
                material,
                texture,
                target: None,
                color,
            });
        }
        let q = &mut self.quads[self.count];
        if q.target != target {
            if let Some(charger) = target {
                self.commands
                    .entity(q.entity)
                    .insert(ChargerHitTarget(charger));
            } else {
                self.commands.entity(q.entity).remove::<ChargerHitTarget>();
            }
            q.target = target;
        }
        self.count += 1;
    }

    fn billboard(
        &mut self,
        target: Option<Entity>,
        position: Vec3,
        size: Vec2,
        image: Option<&Handle<Image>>,
        color: Color,
    ) {
        self.paint(
            target,
            Transform::from_translation(position)
                .with_rotation(self.rotation)
                .with_scale(size.extend(1.)),
            image,
            color,
        );
    }

    fn icon(&mut self, target: Option<Entity>, position: Vec3, size: f32, image: &Handle<Image>) {
        self.billboard(
            target,
            position,
            Vec2::splat(size),
            Some(image),
            // The native HDR lens compresses bright UI colours. Match the
            // white keyline on the web's linear target after tonemapping.
            if cfg!(target_arch = "wasm32") {
                Color::WHITE
            } else {
                Color::linear_rgb(1.7, 1.7, 1.7)
            },
        );
    }

    fn decal(
        &mut self,
        position: Vec3,
        rotation: Quat,
        size: Vec2,
        image: &Handle<Image>,
        color: Color,
    ) {
        self.paint(
            None,
            Transform::from_translation(position)
                .with_rotation(rotation)
                .with_scale(size.extend(1.)),
            Some(image),
            color,
        );
    }

    fn progress(&mut self, target: Option<Entity>, anchor: Vec3, scale: f32, fill: f32) {
        self.billboard(
            target,
            anchor,
            vec2(1.15, 0.103) * scale,
            None,
            Color::srgba(0.02, 0.03, 0.05, 0.92),
        );
        if fill > 0.001 {
            let shift = self.rotation * vec3(-0.53 * scale * (1. - fill), 0., 0.018);
            self.billboard(
                target,
                anchor + shift,
                vec2(1.06 * fill, 0.062) * scale,
                None,
                Color::srgb_u8(95, 232, 185),
            );
        }
    }
}

type Marker = Or<(
    With<PowerThrottleIcon>,
    With<AntiTheftShieldIndicator>,
    With<TheftAlarmVfx>,
    With<StealingSparkVfx>,
    With<HackingGlitchVfx>,
)>;

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    scene: Res<Scene>,
    (mode, garage): (Res<super::ViewMode>, Res<super::garage::Garage>),
    mut reactions: reactions::Reactions,
    sites: Res<MultiSiteManager>,
    assets: Res<ImageAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut pool: Local<Pool>,
    anchors: Query<(
        &GlobalTransform,
        &BelongsToSite,
        Option<&InheritedVisibility>,
    )>,
    markers: Query<
        (
            &Sprite,
            Option<&PowerThrottleIcon>,
            Option<&ChildOf>,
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
) {
    let Pool { plane, quads } = &mut *pool;
    let mut count = 0;
    if scene.active
        && garage.active.is_none()
        && mode.photo.is_none()
        && mode.detail.is_none()
        && let Some(site) = sites.active_site()
    {
        let plane = plane.get_or_insert_with(|| meshes.add(Rectangle::default()));
        let (_, camera) = *reactions.camera;
        let rotation = camera.rotation();
        let right = rotation * Vec3::X;
        let up = rotation * Vec3::Y;
        let scale = |p: Vec3| (camera.translation().distance(p) * 0.013).clamp(0.59, 1.86);
        let mut layer = Layer {
            commands: &mut commands,
            quads,
            plane,
            mats: &mut mats,
            meshes: &mut meshes,
            rotation,
            count: 0,
        };
        reactions.draw(&scene, site, &mode, &mut layer);
        let offset = site.world_offset();
        let base_height = |p: Vec2| {
            let (x, y) = SiteGrid::world_to_grid(p - offset);
            if site.grid.canopy_covering_tile(x, y).is_some() {
                5.5
            } else {
                2.36
            }
        };
        for (sprite, throttle, parent, theft, spark, hack) in &markers {
            let actor = throttle
                .map(|i| i.charger_entity)
                .or_else(|| theft.map(|i| i.charger_entity))
                .or_else(|| spark.map(|i| i.charger_entity))
                .or_else(|| hack.map(|i| i.hacker_entity))
                .or_else(|| parent.map(ChildOf::parent));
            let Some((gt, owner, visible)) = actor.and_then(|id| anchors.get(id).ok()) else {
                continue;
            };
            if scene.site != Some(owner.site_id) || visible.is_some_and(|v| !v.get()) {
                continue;
            }
            let world = gt.translation().truncate();
            let p = scene.map(world);
            let s = scale(p);
            let anchor = p + Vec3::Y * base_height(world);
            if (mode.follow.enabled || camera.translation().distance(anchor) < 10.)
                && (hack.is_some() || theft.is_some() || spark.is_some())
            {
                continue;
            }
            let (at, width) = if theft.is_some() || hack.is_some() {
                (anchor + up * 0.68 * s, 1.55 * s)
            } else if spark.is_some() {
                (p + Vec3::Y * 1.15 + rotation * Vec3::Z * 0.68, 0.97)
            } else if throttle.is_some() {
                (anchor + up * 0.55 * s, 1.14 * s)
            } else {
                (anchor - right * 0.71 * s, 0.68 * s)
            };
            layer.billboard(
                None,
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
            layer.billboard(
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
                layer.billboard(
                    None,
                    p + Vec3::Y * 4.4,
                    Vec2::splat(1.85 * scale(p)),
                    Some(icon),
                    Color::WHITE,
                );
            }
        }
        count = layer.count;
    } else {
        reactions.clear(&mut commands);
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
