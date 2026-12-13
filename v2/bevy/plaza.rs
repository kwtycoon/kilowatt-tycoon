//! The forecourt has one coordinate system. Ground is y = 0, distances in metres.
use super::{Game, Status, charger, environment, lot, traffic, vehicle};
use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    light::{EnvironmentMapLight, NotShadowCaster},
    prelude::*,
};
use serde::Deserialize;
use std::f32::consts::PI;

#[derive(Clone, Copy, Deserialize, Resource)]
struct Orbit {
    yaw: f32,
    pitch: f32,
    radius: f32,
    target: Vec3,
}
impl Orbit {
    fn transform(&self) -> Transform {
        let (s, c) = self.yaw.sin_cos();
        let (up, flat) = self.pitch.sin_cos();
        Transform::from_translation(self.target + self.radius * vec3(s * flat, up, c * flat))
            .looking_at(self.target, Vec3::Y)
    }
}

#[derive(Deserialize, Resource)]
pub(super) struct Site {
    pub spacing: f32,
    pub parking_depth: f32,
    pub charger_offset: f32,
    pub charger_depth: f32,
    pub turn_radius: f32,
    pub canopy_center: f32,
    camera: Orbit,
}

impl Site {
    fn read() -> Result<Self, String> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/v2/bevy/site.json");
        let file = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let s: Self = serde_json::from_str(&file).map_err(|e| e.to_string())?;
        if !(3.8..=4.25).contains(&s.spacing)
            || !(6.05..=6.35).contains(&s.parking_depth)
            || !(1.5..=1.7).contains(&s.charger_offset)
            || !(7.0..=7.9).contains(&s.charger_depth)
            || !(4.0..=4.55).contains(&s.turn_radius)
            || !(-8.2..=-7.45).contains(&s.canopy_center)
            || !(0.22..=1.48).contains(&s.camera.pitch)
            || !(5.0..=43.).contains(&s.camera.radius)
        {
            return Err("Site dimensions outside the supported forecourt or camera bounds".into());
        }
        Ok(s)
    }
    pub fn car(&self, id: usize) -> Vec3 {
        let lane = (id - 1) % 4;
        vec3(
            (lane as f32 - 1.5) * self.spacing,
            0.,
            if id <= 4 {
                self.parking_depth
            } else {
                -self.parking_depth
            },
        )
    }
    pub fn rotation(&self, id: usize) -> Quat {
        if id <= 4 {
            Quat::from_rotation_y(PI)
        } else {
            Quat::IDENTITY
        }
    }
    pub fn charger(&self, id: usize) -> Vec3 {
        let car = self.car(id);
        let sign = car.z.signum();
        vec3(
            car.x + sign * self.charger_offset,
            0.,
            sign * self.charger_depth,
        )
    }
    fn marker(&self, id: usize, status: Status) -> Vec3 {
        if status == Status::Empty {
            self.car(id) + Vec3::Y * 0.55
        } else {
            self.charger(id) + Vec3::Y * 2.52
        }
    }
}

#[derive(Resource)]
pub(super) struct Art {
    charger: Handle<Image>,
    sign: Handle<Image>,
    sky: EnvironmentMapLight,
    alert: Handle<Image>,
    plus: Handle<Image>,
    contact: Handle<Image>,
}
impl Art {
    pub(super) fn ready(&self, server: &AssetServer) -> bool {
        [
            &self.sign,
            &self.alert,
            &self.plus,
            &self.contact,
            &self.sky.specular_map,
            &self.sky.diffuse_map,
            &self.charger,
        ]
        .iter()
        .all(|h| server.is_loaded_with_dependencies(h.id()))
    }
}

pub(super) fn install(app: &mut App) {
    let site = Site::read().expect("v2 forecourt");
    let mut orbit = site.camera;
    let args: Vec<_> = std::env::args().collect();
    if args.iter().any(|a| a == "--detail") {
        orbit = Orbit {
            target: site.charger(4) + vec3(-0.49, 0.97, 0.),
            yaw: -0.54,
            pitch: 0.255,
            radius: 8.3,
        };
    }
    if args.iter().any(|a| a == "--lineup") {
        orbit = Orbit {
            target: vec3(-1.6, 1.38, -6.5),
            yaw: -0.76,
            pitch: 0.26,
            radius: 15.6,
        };
    }
    app.insert_resource(bevy::pbr::DefaultOpaqueRendererMethod::deferred())
        .insert_resource(orbit)
        .insert_resource(site)
        .add_systems(Startup, (setup, lot::prepare, environment::setup))
        .add_systems(
            Update,
            (controls, lot::populate, lot::sun, select, markers).chain(),
        );
    traffic::install(app);
    app.add_systems(PostUpdate, equipment.before(TransformSystems::Propagate));
}

#[derive(Component)]
pub(super) struct Pin(usize);
#[derive(Component)]
pub(super) struct Warning(usize);
#[derive(Resource)]
pub(super) struct CarShadow(pub Handle<Mesh>, pub Handle<StandardMaterial>);

fn setup(
    mut commands: Commands,
    orbit: Res<Orbit>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    use bevy::{
        anti_alias::taa::TemporalAntiAliasing,
        pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceReflections},
        post_process::bloom::Bloom,
        render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection, Hdr},
    };
    let sky = EnvironmentMapLight {
        diffuse_map: server.load("v2/art/lighting/street-diffuse.ktx2"),
        specular_map: server.load("v2/art/lighting/street-specular.ktx2"),
        intensity: 2600.,
        ..default()
    };
    commands.spawn((
        Camera3d::default(),
        sky.clone(),
        Hdr,
        Msaa::Off,
        ScreenSpaceReflections {
            perceptual_roughness_threshold: 0.179,
            linear_steps: 32,
            thickness: 0.36,
            ..default()
        },
        ScreenSpaceAmbientOcclusion::default(),
        TemporalAntiAliasing::default(),
        Bloom {
            intensity: 0.083,
            ..Bloom::OLD_SCHOOL
        },
        ColorGrading::with_identical_sections(
            ColorGradingGlobal {
                post_saturation: 1.01,
                temperature: 0.009,
                ..default()
            },
            ColorGradingSection {
                contrast: 1.035,
                ..default()
            },
        ),
        Projection::Perspective(PerspectiveProjection {
            fov: 0.59,
            ..default()
        }),
        orbit.transform(),
    ));
    let art = Art {
        sky,
        charger: server.load("v2/art/charger/atlas.png"),
        sign: server.load("v2/art/sign.png"),
        contact: server.load("v2/art/contact.png"),
        alert: server.load("v2/art/icons/alert.png"),
        plus: server.load("v2/art/icons/plus.png"),
    };
    for id in 1..=8 {
        commands
            .spawn((
                Pin(id),
                Node {
                    position_type: PositionType::Absolute,
                    display: Display::None,
                    ..default()
                },
                ImageNode::default(),
                BorderRadius::all(percent(50.)),
                GlobalZIndex(5),
            ))
            .with_child((
                Text::new("!"),
                TextColor(Color::WHITE),
                TextFont {
                    font: server.load("v2/art/Lato-Bold.ttf"),
                    font_size: 19.,
                    ..default()
                },
                Warning(id),
                Node {
                    position_type: PositionType::Absolute,
                    top: percent(25.),
                    ..default()
                },
            ));
    }
    commands.insert_resource(CarShadow(
        meshes.add(Plane3d::default().mesh().size(3.22, 6.37)),
        mats.add(StandardMaterial {
            base_color_texture: Some(art.contact.clone()),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        }),
    ));
    commands.insert_resource(art);
}

#[allow(clippy::too_many_arguments)]
fn controls(
    mut site: ResMut<Site>,
    mut orbit: ResMut<Orbit>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    wheel: Res<AccumulatedMouseScroll>,
    time: Res<Time>,
    game: Res<Game>,
    shot: Option<Res<super::Capture>>,
    mut focus: Local<Option<Orbit>>,
) {
    if let Some(recording) = shot
        && recording.orbit
        && recording.moving
    {
        let t =
            recording.frames.saturating_sub(super::WARM_UP) as f32 / (recording.total - 1) as f32;
        let u = t.clamp(0., 1.);
        orbit.yaw = site.camera.yaw + 0.62 * u * u * (3. - 2. * u);
        orbit.radius = site.camera.radius - 3.4 * (PI * u).sin();
        orbit.pitch = site.camera.pitch + 0.045 * (PI * u).sin();
    }
    if keys.just_pressed(KeyCode::F5) {
        *focus = None;
        match Site::read() {
            Ok(s) => {
                *site = s;
                *orbit = site.camera;
            }
            Err(e) => warn!("Kept current layout. {e}"),
        }
    }
    if keys.just_pressed(KeyCode::Digit0) {
        *focus = Some(site.camera);
    }
    if keys.just_pressed(KeyCode::KeyF)
        && let Some(id) = game.selected
    {
        let target = if game.view.bays[id - 1].model == 0 {
            site.car(id)
        } else {
            site.charger(id)
        };
        *focus = Some(Orbit {
            target: target + vec3(if id <= 4 { -0.49 } else { 0.49 }, 0.97, 0.),
            yaw: if id <= 4 { -0.54 } else { 0.33 },
            pitch: 0.29,
            radius: 8.3,
        });
    }
    let key = |k| if keys.pressed(k) { 1. } else { 0. };
    orbit.yaw += (key(KeyCode::KeyE) - key(KeyCode::KeyQ)) * time.delta_secs() * 1.1;
    if mouse.pressed(MouseButton::Right) {
        orbit.yaw -= motion.delta.x * 0.005;
        orbit.pitch = (orbit.pitch + motion.delta.y * 0.005).clamp(0.22, 1.48);
    }
    let mut delta = vec2(
        key(KeyCode::KeyD) - key(KeyCode::KeyA),
        key(KeyCode::KeyS) - key(KeyCode::KeyW),
    ) * time.delta_secs()
        * 0.55;
    if mouse.pressed(MouseButton::Middle) {
        delta -= motion.delta * 0.00075;
    }
    if delta != Vec2::ZERO
        || wheel.delta.y != 0.
        || mouse.pressed(MouseButton::Right)
        || keys.any_pressed([KeyCode::KeyQ, KeyCode::KeyE])
    {
        *focus = None;
    }
    if let Some(goal) = *focus {
        let mix = 1. - (-time.delta_secs() * 8.).exp();
        let angle = (goal.yaw - orbit.yaw + PI).rem_euclid(2. * PI) - PI;
        orbit.yaw += angle * mix;
        orbit.target = orbit.target.lerp(goal.target, mix);
        orbit.pitch += (goal.pitch - orbit.pitch) * mix;
        orbit.radius += (goal.radius - orbit.radius) * mix;
        if angle.abs() < 0.001
            && (goal.radius - orbit.radius).abs() < 0.005
            && (goal.pitch - orbit.pitch).abs() < 0.001
            && goal.target.distance(orbit.target) < 0.005
        {
            *orbit = goal;
            *focus = None;
        }
    }
    let shift = Quat::from_rotation_y(orbit.yaw) * vec3(delta.x, 0., delta.y) * orbit.radius;
    orbit.target = (orbit.target + shift).clamp(vec3(-11., 0., -11.), vec3(11., 2., 11.));
    let step = match wheel.unit {
        MouseScrollUnit::Line => 0.11,
        MouseScrollUnit::Pixel => 0.002,
    };
    orbit.radius = (orbit.radius * (-step * wheel.delta.y).exp()).clamp(5., 43.);
    **camera = orbit.transform();
}

// Intersect the cursor ray with the visible equipment before testing asphalt.
fn select(
    window: Single<&Window>,
    cam: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    site: Res<Site>,
    mut game: ResMut<Game>,
    mouse: Res<ButtonInput<MouseButton>>,
    ui: Query<&Interaction>,
    parked: Res<traffic::Parked>,
) {
    if !mouse.just_pressed(MouseButton::Left) || ui.iter().any(|i| *i != Interaction::None) {
        return;
    }
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let Ok(ray) = cam.0.viewport_to_world(cam.1, cursor) else {
        return;
    };
    let mut nearest = f32::INFINITY;
    let mut hit = None;
    for b in &game.view.bays {
        let id = b.id;
        if matches!(b.status, Status::Empty | Status::Fault)
            && cam
                .0
                .world_to_viewport(cam.1, site.marker(id, b.status))
                .is_ok_and(|pt| pt.distance(cursor) < 26.)
        {
            hit = Some(id);
            break;
        }
        let mut test = |center: Vec3, half: Vec3| {
            let a = (center - half - ray.origin) / *ray.direction;
            let z = (center + half - ray.origin) / *ray.direction;
            let enter = a.min(z).max_element();
            if enter >= 0. && enter <= a.max(z).min_element() && enter < nearest {
                hit = Some(id);
                nearest = enter;
            }
        };
        if b.model != 0 {
            test(site.charger(id) + Vec3::Y, vec3(0.54, 1.07, 0.54));
        }
        if parked.0[b.id - 1].is_some() {
            test(site.car(id) + Vec3::Y * 0.68, vec3(1., 0.7, 2.3));
        }
        test(site.car(id), vec3(site.spacing * 0.5, 0.015, 2.98));
    }
    game.select(hit);
}

pub(super) fn markers(
    cam: Single<(&Camera, &Transform), With<Camera3d>>,
    site: Res<Site>,
    mut game: ResMut<Game>,
    art: Res<Art>,
    mut warnings: Query<(&Warning, &mut Visibility, &mut TextFont)>,
    mut pins: Query<(&Pin, &mut Node, &mut ImageNode, &mut BackgroundColor)>,
) {
    let Some(size) = cam.0.logical_viewport_size() else {
        return;
    };
    let scale = (size.y / 941.).clamp(0.7, 1.4);
    for (id, mut v, mut font) in &mut warnings {
        *v = if game.view.bays[id.0 - 1].status == Status::Fault {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        font.font_size = 19. * scale;
    }
    for (pin, mut node, mut icon, mut bg) in &mut pins {
        node.justify_content = JustifyContent::Center;
        let id = pin.0;
        let b = game.view.bays[id - 1];
        let empty = b.status == Status::Empty;
        let pos = site.marker(id, b.status);
        let project = |p| {
            cam.0
                .world_to_viewport(&GlobalTransform::from(*cam.1), p)
                .ok()
        };
        if game.selected == Some(id) {
            let anchor = if empty {
                pos
            } else {
                site.charger(id) + Vec3::Y * 1.15
            };
            game.anchor = project(anchor)
                .unwrap_or(size * 0.5)
                .clamp(Vec2::ZERO, size);
        }
        let Some(point) = project(pos).filter(|_| empty || b.status == Status::Fault) else {
            node.display = Display::None;
            continue;
        };
        let d = 42. * (size.y / 941.).clamp(0.7, 1.4);
        node.display = Display::Flex;
        node.width = px(d);
        node.height = px(d);
        node.left = px(point.x - d * 0.5);
        node.top = px(point.y - d * 0.5);
        icon.image = if empty {
            art.plus.clone()
        } else {
            art.alert.clone()
        };
        icon.color = if empty {
            Color::WHITE
        } else {
            lot::color(0xea3824)
        };
        bg.0 = if empty {
            Color::srgba(0.07, 0.12, 0.16, 0.7)
        } else {
            Color::NONE
        };
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Equipment {
    model: usize,
    status: Status,
    car: Option<u32>,
    selected: bool,
}
#[derive(Default)]
struct Installed([Option<(Entity, Equipment)>; 8]);

#[allow(clippy::too_many_arguments)]
fn equipment(
    mut commands: Commands,
    site: Res<Site>,
    art: Res<Art>,
    game: Res<Game>,
    parked: Res<traffic::Parked>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut installed: Local<Installed>,
) {
    for b in &game.view.bays {
        let i = b.id - 1;
        let car = parked.0[i];
        let status = if b.status == Status::Charging && car.is_none() {
            Status::Available
        } else {
            b.status
        };
        let state = Equipment {
            model: b.model,
            status,
            car,
            selected: game.selected == Some(b.id) && game.tool.is_none(),
        };
        if let Some((entity, prev)) = installed.0[i] {
            if !site.is_changed() && state == prev {
                continue;
            }
            commands.entity(entity).despawn();
        }
        let p = site.charger(b.id);
        let yaw = Quat::from_rotation_y(if b.id <= 4 { -0.32 } else { -0.16 });
        let mut group = commands.spawn((Transform::default(), Visibility::default()));
        group.with_children(|root| {
            let center = if b.model == 0 { site.car(b.id) } else { p };
            let shadow = mats.add(StandardMaterial {
                base_color_texture: Some(art.contact.clone()),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
            let mut shade = |loc: Vec3, w: f32, d: f32| {
                root.spawn((
                    Mesh3d(meshes.add(Plane3d::default().mesh().size(w, d))),
                    MeshMaterial3d(shadow.clone()),
                    NotShadowCaster,
                    Transform::from_translation(loc + Vec3::Y * 0.018),
                ));
            };
            if b.model != 0 {
                shade(p, 1.92, 1.95);
            }

            if state.selected {
                root.spawn((
                    Mesh3d(meshes.add(Torus::new(0.73, 0.785))),
                    MeshMaterial3d(mats.add(StandardMaterial {
                        unlit: true,
                        ..lot::finish(0xffc529, 0.6, 0.)
                    })),
                    NotShadowCaster,
                    Transform::from_translation(center + Vec3::Y * 0.035),
                ));
            }
            if b.model == 0 {
                return;
            }
            root.spawn((
                Transform::from_translation(p).with_rotation(yaw),
                Visibility::default(),
            ))
            .with_children(|parent| {
                charger::spawn(
                    parent,
                    &mut meshes,
                    &mut mats,
                    b.model,
                    b.id,
                    match status {
                        Status::Charging => charger::Status::Charging,
                        Status::Available | Status::Arriving => charger::Status::Available,
                        Status::Fault => charger::Status::Fault,
                        _ => charger::Status::Disabled,
                    },
                    art.charger.clone(),
                )
            });
            if let Some(driver) = car
                && status == Status::Charging
            {
                let a = p + yaw * charger::outlet(b.model);
                let side = site.rotation(b.id) * Vec3::NEG_X;
                let end = site.car(b.id) + site.rotation(b.id) * vehicle::inlet(driver);
                let elbow = end + side * 0.19;
                let near = p.z > 0.;
                let exit = a + yaw * Vec3::X * if near { 0.42 } else { 0.09 } - Vec3::Y * 0.43;
                let guide = p + vec3(0.35, 0.12, -p.z.signum() * 1.6);
                let mut path = Vec::with_capacity(30);
                for n in 0..=24 {
                    let t = n as f32 / 24.;
                    let u = 1. - t;
                    let point = a * u.powi(3)
                        + exit * (3. * t * u * u)
                        + guide * (3. * t * t * u)
                        + elbow * t.powi(3)
                        - Vec3::Y * 0.24 * (PI * t).sin();
                    path.push((point, 0.031));
                }
                path.extend([
                    (elbow.lerp(end, 0.1), 0.058),
                    (elbow.lerp(end, 0.68), 0.058),
                    (elbow.lerp(end, 0.78), 0.073),
                    (end, 0.073),
                ]);
                root.spawn((
                    Mesh3d(meshes.add(charger::lead(&path))),
                    MeshMaterial3d(mats.add(lot::finish(0xffffff, 0.56, 0.))),
                ));
            }
        });
        installed.0[i] = Some((group.id(), state));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_stop_has_a_unique_space_and_reachable_socket() {
        let site = Site::read().unwrap();
        for id in 1..=8 {
            let p = site.car(id);
            for other in 1..id {
                assert!(p.distance(site.car(other)) >= site.spacing - 0.001);
            }
            assert!((p + site.rotation(id) * Vec3::NEG_Z).z.abs() > p.z.abs());
            for driver in 1..=6 {
                let inlet = p + site.rotation(id) * vehicle::inlet(driver);
                assert!(inlet.distance(site.charger(id)) < 4.);
            }
        }
    }
}
