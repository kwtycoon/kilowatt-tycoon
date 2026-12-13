//! Weather, transformer fires and emergency response effects.
//! One depth-ordered transparent mesh per active station. Simulation state
//! owns the heat field, vehicles, timing and extinguishing outcome.
mod dust;
mod precipitation;
use super::{
    Scene, terrain,
    traffic::{FIRE_MONITOR, FIRE_OUTLET, Poses, Track},
};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, VisibilitySystems},
    light::NotShadowCaster,
    mesh::Indices,
    prelude::*,
    render::render_resource::{Extent3d, PrimitiveTopology, TextureDimension, TextureFormat},
};
pub(super) use dust::Dust;
use kilowatt_tycoon::{
    components::Transformer,
    resources::{GameClock, MultiSiteManager, SiteGrid, StructureSize},
    systems::power::{EmergencyFiretruck, FiretruckPhase, PixelFire},
};
use kwt_engine::grid::geometry::transformer_size_m;
use std::f32::consts::TAU;

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        render
            .after(Track)
            .before(VisibilitySystems::CheckVisibility),
    );
}

fn unit(seed: u32) -> f32 {
    let m = seed.wrapping_mul(0x9e3779b9);
    let m = (m ^ (m >> 16)).wrapping_mul(0x85ebca6b);
    (m ^ (m >> 13)) as f32 / u32::MAX as f32
}

pub(super) fn noise(p: Vec2) -> f32 {
    let g = p.floor();
    let seed = ((g.x + 128.) as u32) + 353 * (g.y + 128.) as u32;
    let t = p - g;
    let u = t * t * (Vec2::splat(3.) - 2. * t);
    let a = unit(seed).lerp(unit(seed + 1), u.x);
    let b = unit(seed + 353).lerp(unit(seed + 354), u.x);
    a.lerp(b, u.y)
}

// Two turbulent masks, a soft falloff for mist and a hot core for embers.
// Sample centers are inset so the edges of the atlas remain transparent.
fn atlas() -> Image {
    const N: u32 = 128;
    let mut data = Vec::with_capacity((4 * N * N * 4) as usize);
    for y in 0..2 * N {
        for x in 0..2 * N {
            let q = (vec2((x % N) as f32, (y % N) as f32) + 0.5) * (2. / N as f32) - Vec2::ONE;
            let r = (1. - q.length_squared()).max(0.);
            let tile = x / N + 2 * (y / N);
            let opacity = if tile <= 1 {
                let p = q * if tile == 0 {
                    vec2(3.9, 1.9)
                } else {
                    vec2(2.4, 2.6)
                };
                let field = noise(p) * 0.54
                    + noise(p * 2.23) * 0.28
                    + noise(p * 4.56) * 0.13
                    + noise(p * 9.24) * 0.05;
                ((field - 0.53 + 0.40 * r) * 2.9).clamp(0., 1.) * r.sqrt()
            } else if tile == 2 {
                r.powi(3)
            } else {
                (0.88 * r.powi(12) + 0.12 * r * r).min(1.)
            };
            data.extend([255, 255, 255, (opacity * 255.) as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: N * 2,
            height: N * 2,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}

struct Particle {
    center: Vec3,
    span: Vec2,
    tilt: f32,
    color: [f32; 4],
    tile: u32,
}

#[derive(Default)]
struct Plume(Vec<Particle>);
impl Plume {
    fn add(&mut self, tile: u32, center: Vec3, span: Vec2, tilt: f32, color: [f32; 4]) {
        self.0.push(Particle {
            center,
            span,
            tilt,
            color,
            tile,
        });
    }

    fn fire(&mut self, base: Vec3, width: f32, time: f32, strength: f32, heat: Option<&PixelFire>) {
        // Curl hot plumes towards the prevailing wind and let the cooler
        // particles expand as they rise. The heat buffer modulates each vent.
        for i in 0..82 {
            let seed = i * 311;
            let v = unit(seed + 1);
            let t = (unit(seed + 2) + time * (0.74 + 0.63 * unit(seed + 3))).fract();
            let phase = time * 4.5 + v * 46.;
            let heat = heat
                .and_then(|f| {
                    let u = (v * (f.width - 1) as f32) as usize;
                    f.heat
                        .get(u + ((f.height - 6) * f.width) as usize)
                        .map(|&h| h as f32 / 36.)
                })
                .unwrap_or(1.);
            let w = (0.44 + unit(seed + 7) * 0.81) * (0.62 + 0.38 * heat) * strength.sqrt();
            let p = base
                + vec3(
                    (v - 0.5) * width + 0.17 * phase.sin() + 0.62 * t * t,
                    -0.18 + t * (1.52 + unit(seed + 5) * 2.86) * strength,
                    (unit(seed + 4) - 0.5) * 2.86 + 0.22 * (phase * 0.66).cos() * t,
                );
            let fade = (1. - t) * strength;
            self.add(
                0,
                p,
                vec2(1.38, 2.46) * w * (1.12 - t * 0.41),
                0.16 * phase.sin() - 0.12 * t,
                [
                    5.8 * fade + 1.6,
                    2.55 * fade.powi(2) + 0.15,
                    0.23 * fade.powi(3),
                    0.80 * fade,
                ],
            );
        }
        self.smoke(base, width, time, strength, 0.);
        for i in 0..52 {
            let s = i * 151 + 1;
            let t = (unit(s) + time * (0.47 + unit(s + 2))).fract();
            let x = unit(s + 3) * 2. - 1.;
            let p = base
                + vec3(
                    x * (width * 0.5 + 1.5 * t) + 1.6 * t * t,
                    t * (4. + 5.4 * unit(s + 4)),
                    (unit(s + 5) - 0.5) * 3.26,
                );
            self.add(
                2,
                p,
                vec2(0.043, 0.21),
                -0.15 - x * 0.22,
                [12., 2.91, 0.24, (1. - t) * strength],
            );
        }
    }

    // Keep the last billows moving after the water stops. Pale steam
    // clears first, leaving a narrowing trail of cooler grey smoke.
    fn smoke(&mut self, base: Vec3, width: f32, time: f32, strength: f32, age: f32) {
        let fade = (1. - age / SMOKE_SECONDS).max(0.);
        if fade == 0. {
            return;
        }
        for i in 0..55 {
            let s = i * 61 + 1;
            let speed = 0.186 + unit(s + 1) * 0.21;
            let t = (unit(s) + time * speed).fract();
            let jitter = (unit(s + 3) - 0.5) * 2.;
            let across = unit(s + 2) - 0.5;
            // Sample at emission so steam already aloft keeps rising.
            let cool = (age - t / speed).clamp(0., 1.);
            let cloud = vec3(
                jitter * (1.63 + 2.6 * t) + 4.8 * t * t,
                1.25 + 12.6 * t,
                across * (3.1 + 4.5 * t),
            );
            let vent = if i % 3 == 0 { 0.24 } else { -0.18 };
            let curl = (time * 2.3 - t * 9. + vent * 8.).sin();
            let wisp = vec3(
                width * vent + (jitter + curl) * (0.08 + 0.44 * t) + 2.7 * t * t,
                0.07 + 5.6 * t,
                across * (0.25 + 1.6 * t),
            );
            let opacity = ((4.5 + cool * 11.) * t).min(1.) * (1. - t) * 0.69 * fade;
            let c = 0.033 + unit(s + 4) * 0.058 + t * 0.13;
            let glow = (1. - t * 4.).max(0.) * strength;
            let steam =
                (1. - strength) * 0.56 * (1. - cool) + cool * (0.38 - 0.32 * t + 0.14 * jitter);
            let size = (2.3 + 4.9 * t + 1.65 * unit(s + 8)).lerp(0.68 + 3.4 * t, cool);
            self.add(
                1,
                base + cloud.lerp(wisp, cool),
                vec2(size, size * (1. + 0.46 * cool)),
                unit(s + 11) * TAU + time * jitter * 0.58,
                [
                    c + glow * 0.56 + steam,
                    c + glow * 0.095 + steam,
                    c * 1.075 + glow * 0.01 + steam,
                    opacity,
                ],
            );
        }
    }

    fn spray(&mut self, start: Vec3, target: Vec3, time: f32, camera: Quat) {
        let arc = |t: f32| start.lerp(target, t) + Vec3::Y * (t * (1. - t) * 4.9);
        let facing = camera.inverse();
        let along = (facing * (target - start)).truncate();
        let width = along.length() / 88.;
        for i in 0..145 {
            let t = (i as f32 / 145. + time * 2.08).fract();
            let dir = (facing * (arc(t + 0.001) - arc(t))).truncate();
            let tilt = (-dir.x).atan2(dir.y);
            let u = i * 251;
            let scatter = vec3(unit(u), unit(u + 1), unit(u + 2)) - Vec3::splat(0.5);
            let p = arc(t) + scatter * (0.04 + 0.38 * t * t);
            self.add(
                2,
                p,
                vec2(0.138 + 0.427 * t * t, 0.27 + width * 2.2),
                tilt,
                [0.81, 1.01, 1.16, 0.90 - 0.31 * t],
            );
            self.add(
                3,
                p + scatter * 0.83 * t,
                vec2(0.064, 0.24),
                tilt,
                [1.34, 1.54, 1.81, 0.73],
            );
        }
        for i in 0..38 {
            let s = i * 41 + 1;
            let t = (time * 1.8 + unit(s)).fract();
            let p = target
                + vec3(
                    (unit(s + 1) - 0.5) * 3.5,
                    t * 1.98,
                    (unit(s + 2) - 0.5) * 3.5,
                ) * t.sqrt();
            self.add(
                1,
                p,
                Vec2::splat(0.4 + 1.8 * t),
                unit(s + 3) * TAU,
                [0.78, 0.88, 0.92, 0.44 * (1. - t)],
            );
        }
    }

    fn mesh(&mut self, eye: Quat) -> Mesh {
        let forward = eye * Vec3::NEG_Z;
        self.0
            .sort_unstable_by(|a, b| b.center.dot(forward).total_cmp(&a.center.dot(forward)));
        let n = self.0.len() * 4;
        let mut positions = Vec::with_capacity(n);
        let mut uv = Vec::with_capacity(n);
        let mut colors = Vec::with_capacity(n);
        let mut indices = Vec::with_capacity(n * 3 / 2);
        for p in &self.0 {
            let origin = vec2((p.tile % 2) as f32, (p.tile / 2) as f32) * 0.5;
            let base = positions.len() as u32;
            let turn = eye * Quat::from_rotation_z(p.tilt);
            for v in [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y] {
                positions.push(
                    (p.center + turn * ((v - Vec2::splat(0.5)) * p.span).extend(0.)).to_array(),
                );
                uv.push((origin + v * 0.5).to_array());
                colors.push(p.color);
            }
            indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![(-forward).to_array(); n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
    }
}

const SMOKE_SECONDS: f32 = 16.;

#[derive(Default)]
struct Batch {
    last_burning: std::collections::HashMap<Entity, f32>,
    mesh: Handle<Mesh>,
    entity: Option<Entity>,
    material: Option<Handle<StandardMaterial>>,
    lamps: Vec<Entity>,
    sprites: Plume,
}

#[allow(clippy::too_many_arguments)]
fn render(
    mut commands: Commands,
    mut batch: Local<Batch>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    clock: Res<GameClock>,
    environment: Res<kilowatt_tycoon::resources::EnvironmentState>,
    poses: Res<Poses>,
    camera: Single<&GlobalTransform, With<super::Orbit>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    transformers: Query<(Entity, &Transformer)>,
    heat: Query<&PixelFire>,
    responders: Query<(Entity, &EmergencyFiretruck)>,
    dust: Query<&Dust>,
) {
    let Batch {
        last_burning,
        mesh,
        entity,
        material,
        lamps,
        sprites,
    } = &mut *batch;
    sprites.0.clear();
    let mut used = 0;
    let mut illuminate = |p: Vec3, color: Color, intensity: f32, range: f32| {
        let t = Transform::from_translation(p);
        let light = (
            PointLight {
                color,
                intensity,
                range,
                radius: 0.39,
                ..default()
            },
            t,
            GlobalTransform::from(t),
        );
        if let Some(&id) = lamps.get(used) {
            commands.entity(id).insert(light);
        } else {
            lamps.push(commands.spawn(light).id());
        }
        used += 1;
    };
    let time = clock.total_real_time;
    // Track the physical unit even in the flat view. Loading cold wreckage
    // or replacing a bank on the same pad must never restart the plume.
    last_burning.retain(|id, last| {
        (0.0..SMOKE_SECONDS).contains(&(time - *last)) && transformers.contains(*id)
    });
    for (id, t) in &transformers {
        if t.on_fire {
            last_burning.insert(id, time);
        }
    }
    let view = camera.rotation();
    if scene.active
        && let Some(site) = sites.active_site()
    {
        precipitation::draw(sprites, &scene, site, &environment.weather, &camera, time);
        if matches!(
            site.archetype,
            kilowatt_tycoon::resources::SiteArchetype::Dirtworks
                | kilowatt_tycoon::resources::SiteArchetype::Frostpeak
        ) {
            let wet = site.archetype == kilowatt_tycoon::resources::SiteArchetype::Dirtworks
                && environment.weather.current_weather
                    == kilowatt_tycoon::resources::WeatherType::Rainy;
            for cloud in &dust {
                cloud.append(sprites, clock.game_time / 3600., wet);
            }
        }
        for (&id, &last) in last_burning.iter() {
            let Ok((_, transformer)) = transformers.get(id) else {
                continue;
            };
            if transformer.site_id != site.id {
                continue;
            }
            let (x, y) = transformer.grid_pos;
            let p = scene.map(
                site.world_offset() + SiteGrid::multi_tile_center(x, y, StructureSize::TwoByTwo),
            );
            let size = transformer_size_m(transformer.rating_kva);
            let base = p + Vec3::Y * size.y;
            if transformer.destroyed {
                sprites.smoke(base, size.x, time, 0., time - last);
                continue;
            }
            if !transformer.on_fire {
                continue;
            }
            let strength = responders
                .iter()
                .find(|(_, v)| v.transformer_entity == id && v.phase == FiretruckPhase::Spraying)
                .map_or(1., |(_, v)| {
                    (v.spray_seconds_remaining / 6.5).clamp(0.065, 1.)
                });
            sprites.fire(
                base,
                size.x,
                time,
                strength,
                heat.iter().find(|f| f.transformer_entity == id),
            );
            let light = base + vec3(0.4 * (time * 4.5).sin(), 0.66, 0.38);
            illuminate(
                light,
                Color::srgb(1., 0.44, 0.085),
                (161000. + 23500. * (time * 18.2).cos() + 20600. * (time * 9.74).sin()) * strength,
                17.,
            );
        }
        for (id, engine) in &responders {
            if engine.site_id != site.id {
                continue;
            }
            let Some(pose) = poses.body.get(&id) else {
                continue;
            };
            if engine.phase == FiretruckPhase::Spraying
                && let Ok((_, t)) = transformers.get(engine.transformer_entity)
            {
                let target =
                    scene.map(engine.target_world) + Vec3::Y * transformer_size_m(t.rating_kva).y;
                let pivot = pose.transform_point(FIRE_MONITOR);
                let direction = ((target - pivot) * vec3(1., 0., 1.)).normalize_or_zero();
                let outlet = pivot + Vec3::Y * FIRE_OUTLET.y - direction * FIRE_OUTLET.z;
                sprites.spray(outlet, target, time, view);
            }
            // Only vehicles on a call light up the street.
            if engine.phase != FiretruckPhase::Returning {
                let side = if (time * 2.6).fract() < 0.5 { 1. } else { -1. };
                let p = pose.transform_point(vec3(0.53 * side, 2.68, -1.204));
                let offset = *camera.back() * 0.19;
                sprites.add(
                    3,
                    p + offset,
                    vec2(1.47, 1.03),
                    0.,
                    [28., 0.38, 0.125, 0.91],
                );
                illuminate(
                    p + Vec3::Y * 0.235,
                    Color::srgb(1., 0.054, 0.016),
                    15600.,
                    7.,
                );
            }
        }
    }
    for e in lamps.drain(used..) {
        commands.entity(e).try_despawn();
    }
    if sprites.0.is_empty() {
        if let Some(e) = entity.take() {
            commands.entity(e).try_despawn();
        }
        return;
    }
    if let Some(mut existing) = meshes.get_mut(&*mesh) {
        *existing = sprites.mesh(view);
    } else {
        *mesh = meshes.add(sprites.mesh(view));
    }
    if entity.is_none() {
        let material = material.get_or_insert_with(|| {
            mats.add(StandardMaterial {
                base_color_texture: Some(images.add(atlas())),
                unlit: true,
                cull_mode: None,
                alpha_mode: AlphaMode::Blend,
                ..default()
            })
        });
        *entity = Some(
            commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    NoFrustumCulling,
                    NotShadowCaster,
                    Pickable::IGNORE,
                ))
                .id(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn residual_smoke_fades_without_flames_or_embers() {
        let opacity = |age| {
            let mut plume = Plume::default();
            plume.smoke(Vec3::ZERO, 4., 11., 0., age);
            assert!(plume.0.iter().all(|p| p.tile == 1));
            plume.0.iter().map(|p| p.color[3]).sum::<f32>()
        };
        assert!(opacity(0.) > opacity(8.));
        assert!(opacity(8.) > 0.);
        assert_eq!(opacity(SMOKE_SECONDS), 0.);
    }

    #[test]
    fn spray_reaches_the_equipment_from_the_moving_outlet() {
        let mut droplets = Plume::default();
        let nozzle = vec3(0., 2.9, 0.);
        let cabinet = vec3(5., 3.1, -6.);
        droplets.spray(nozzle, cabinet, 0., Quat::IDENTITY);
        assert!(droplets.0[0].center.distance(nozzle) < 0.05);
        assert!(droplets.0.iter().any(|s| s.center.distance(cabinet) < 0.25));
        assert!(droplets.0.iter().any(|s| s.center.y > 4.));
        let count = droplets.0.len();
        assert_eq!(droplets.mesh(Quat::IDENTITY).count_vertices(), 4 * count);
    }
}
