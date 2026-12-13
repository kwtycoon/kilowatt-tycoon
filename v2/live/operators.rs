//! The operator cards use the same articulated GLBs as the station. The web
//! picker starts on portraits taken by these cameras. Studio lights exist
//! only while a model is on screen and never light the lot.
use bevy::{
    camera::{
        Exposure,
        visibility::{RenderLayers, VisibilityRange},
    },
    ecs::{hierarchy::ChildSpawnerCommands, system::SystemParam},
    gltf::{Gltf, GltfMesh, GltfNode},
    mesh::morph::MeshMorphWeights,
    prelude::*,
    render::render_resource::TextureFormat,
    ui::UiSystems,
};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    resources::{CharacterKind, PlayerProfile},
    states::{CharacterCard, SetupStep},
};

use CharacterKind::{Ant, Mallard, Raccoon};

mod finishes;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use finishes::Vane;
mod inspection;
pub(super) use inspection::Hint;
use inspection::Inspection;
mod meter;

const STUDIO_ANGLES: [f32; 3] = [0.13, -0.29, -0.08];
// Keep the same framing and square badge crop at half resolution on WebGL.
const PORTRAIT_SIZE: UVec2 = if cfg!(target_arch = "wasm32") {
    UVec2::new(416, 384)
} else {
    UVec2::new(832, 768)
};

#[derive(Component)]
pub(super) struct Portrait(pub CharacterKind);

/// Full figure with a draggable turntable, as on the pause screen.
#[derive(Component)]
pub(super) struct FullLength;

#[derive(Resource)]
struct Art {
    files: [Handle<Gltf>; 3],
    #[cfg(target_arch = "wasm32")]
    prints: [Handle<Image>; 3],
    service: Handle<Gltf>,
    plumage: Option<finishes::Plumage>,
    meter: meter::Lcd,
    images: [Handle<Image>; 3],
    floor: Handle<Mesh>,
    backdrop: [Handle<StandardMaterial>; 3],
    #[cfg(not(target_arch = "wasm32"))]
    diffuse: Handle<Image>,
    #[cfg(not(target_arch = "wasm32"))]
    specular: Handle<Image>,
}

const FIGURES: [&str; 3] = ["ant", "mallard", "doc"];

impl FromWorld for Art {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        #[cfg(not(target_arch = "wasm32"))]
        let files = FIGURES.map(|name| assets.load(format!("kw://v2/art/operators/{name}.glb")));
        #[cfg(target_arch = "wasm32")]
        let files = default();
        #[cfg(target_arch = "wasm32")]
        let prints =
            FIGURES.map(|name| assets.load(format!("kw://v2/art/operators/{name}-portrait.jpg")));
        let service = assets.load("kw://v2/art/operators/service.glb");
        #[cfg(not(target_arch = "wasm32"))]
        let (diffuse, specular) = (
            assets.load("kw://v2/art/lighting/street-diffuse.ktx2"),
            assets.load("kw://v2/art/lighting/street-specular.ktx2"),
        );
        let mut textures = world.resource_mut::<Assets<Image>>();
        let images = std::array::from_fn(|_| {
            textures.add(Image::new_target_texture(
                PORTRAIT_SIZE.x,
                PORTRAIT_SIZE.y,
                TextureFormat::Rgba8UnormSrgb,
                None,
            ))
        });
        let floor = world.resource_mut::<Assets<Mesh>>().add(studio_wall());
        let backdrop = [0x36566e, 0x325963, 0x414877].map(|tint| {
            world
                .resource_mut::<Assets<StandardMaterial>>()
                .add(StandardMaterial {
                    base_color: super::lot::color(tint),
                    perceptual_roughness: 0.89,
                    ..default()
                })
        });
        Self {
            files,
            #[cfg(target_arch = "wasm32")]
            prints,
            service,
            plumage: None,
            meter: meter::Lcd::new(world),
            images,
            #[cfg(not(target_arch = "wasm32"))]
            diffuse,
            #[cfg(not(target_arch = "wasm32"))]
            specular,
            floor,
            backdrop,
        }
    }
}

// A curved paper sweep catches the background light without a horizon
// line. Contact shadows ground the figurine when viewed full length.
fn studio_wall() -> Mesh {
    use bevy::{
        asset::RenderAssetUsages,
        mesh::{Indices, PrimitiveTopology},
    };
    let mut xyz = Vec::new();
    let mut normal = Vec::new();
    let mut indices = Vec::new();
    for i in 0..=18u32 {
        let a = i.saturating_sub(1).min(16) as f32 * std::f32::consts::FRAC_PI_2 / 16.;
        let (s, c) = a.sin_cos();
        let y = if i == 18 { 5. } else { 1. - c };
        let z = if i == 0 { 3. } else { -0.45 - s };
        for x in [-4., 4.] {
            xyz.push([x, y - 0.003, z]);
            normal.push([0., c, s]);
        }
        if i > 0 {
            let j = (i - 1) * 2;
            indices.extend([j, j + 1, j + 3, j, j + 3, j + 2]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, xyz)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normal)
    .with_inserted_indices(Indices::U32(indices))
}

fn index(kind: CharacterKind) -> usize {
    match kind {
        Ant => 0,
        Mallard => 1,
        Raccoon => 2,
    }
}

#[derive(Component)]
struct Joint {
    kind: CharacterKind,
    limb: Limb,
    rest: Quat,
}

#[derive(Clone, Copy, Debug)]
enum Limb {
    Chest,
    Head,
    Antenna(f32),
    SecondHand,
    ArmL,
    ArmR,
    WristL,
    WristR,
    Grip(Vec3),
    Tail,
}

/// Each primitive of the jaw shares two weights, Speak and Round.
#[derive(Component)]
pub(super) struct AntMouth;

/// The lower half of Mallard's bill can articulate independently of
/// the head. It shares a material in the portrait and field editions.
#[derive(Component)]
pub(super) struct LowerBill;

/// Signed side in model space. The radio is on Antonia's left (+X).
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct Antenna {
    pub(super) side: f32,
}

#[derive(SystemParam)]
pub(super) struct Models<'w> {
    art: Res<'w, Art>,
    assets: Res<'w, AssetServer>,
    surfaces: Res<'w, crate::live::models::Surfaces>,
    files: Res<'w, Assets<Gltf>>,
    nodes: Res<'w, Assets<GltfNode>>,
    meshes: Res<'w, Assets<GltfMesh>>,
}
impl Models<'_> {
    pub(super) fn service_ready(&self) -> bool {
        self.assets
            .is_loaded_with_dependencies(self.art.service.id())
    }

    /// These glTF nodes have independent pivots. The forecourt rig supplies
    /// the joint hierarchy, leaving portrait props and poses untouched.
    pub(super) fn service_part(
        &self,
        commands: &mut Commands,
        parent: Entity,
        name: &str,
    ) -> Entity {
        self.glove_part(commands, parent, name, None)
    }

    /// The service rig was authored for a right hand. Bake the left
    /// reflection into the vertices so culling and lighting see the outer
    /// surface on both gloves. The shared source mesh is never modified.
    pub(super) fn glove_part(
        &self,
        commands: &mut Commands,
        parent: Entity,
        name: &str,
        mut mirror: Option<&mut Assets<Mesh>>,
    ) -> Entity {
        let file = self.files.get(&self.art.service).expect("service model");
        let node = self.nodes.get(&file.named_nodes[name]).unwrap();
        let parts = self.meshes.get(node.mesh.as_ref().unwrap()).unwrap();
        commands
            .spawn((
                Name::new(format!("Service {name}")),
                ChildOf(parent),
                Transform::IDENTITY,
                Visibility::Inherited,
            ))
            .with_children(|p| {
                for prim in &parts.primitives {
                    p.spawn((
                        Mesh3d(if let Some(meshes) = mirror.as_deref_mut() {
                            let mut mirrored = meshes
                                .get(&prim.mesh)
                                .expect("loaded service surface")
                                .clone();
                            mirrored.scale_by(vec3(-1., 1., 1.));
                            mirrored
                                .invert_winding()
                                .expect("indexed service triangles");
                            if let Some(bevy::mesh::VertexAttributeValues::Float32x4(tangents)) =
                                mirrored.attribute_mut(Mesh::ATTRIBUTE_TANGENT)
                            {
                                for tangent in tangents {
                                    tangent[3] *= -1.;
                                }
                            }
                            meshes.add(mirrored)
                        } else {
                            prim.mesh.clone()
                        }),
                        MeshMaterial3d(self.surfaces.get(prim.material.as_ref().unwrap()).clone()),
                        Pickable::IGNORE,
                    ));
                }
            })
            .id()
    }

    pub(super) fn ready(&self, kind: CharacterKind) -> bool {
        (kind != Mallard || self.art.plumage.is_some())
            && self
                .assets
                .is_loaded_with_dependencies(self.art.files[index(kind)].id())
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn surfaces(
        &self,
        kind: CharacterKind,
    ) -> impl Iterator<Item = Handle<StandardMaterial>> {
        self.files
            .get(&self.art.files[index(kind)])
            .expect("operator")
            .materials
            .iter()
            .map(|m| self.surfaces.get(m).clone())
    }
    pub(super) fn pose(
        &self,
        parent: &mut ChildSpawnerCommands,
        kind: CharacterKind,
        layers: &RenderLayers,
    ) {
        let file = self.files.get(&self.art.files[index(kind)]).unwrap();
        self.joint(parent, kind, layers, &file.named_nodes["Base"]);
    }
    fn joint(
        &self,
        parent: &mut ChildSpawnerCommands,
        kind: CharacterKind,
        layers: &RenderLayers,
        id: &Handle<GltfNode>,
    ) {
        let node = self.nodes.get(id).expect("operator joint");
        let mut joint = parent.spawn((
            node.transform,
            Visibility::Inherited,
            Name::new(node.name.clone()),
        ));
        let limb = match node.name.as_str() {
            "Base" | "Lids" | "Plumes" | "Jaw" => None,
            "Chest" => Some(Limb::Chest),
            "Head" => Some(Limb::Head),
            "AntennaL" | "AntennaR" => {
                let antenna = Antenna {
                    side: node.transform.translation.x.signum(),
                };
                joint.insert(antenna);
                Some(Limb::Antenna(antenna.side))
            }
            "SecondHand" => Some(Limb::SecondHand),
            "ArmL" | "ArmR" if kind == Ant => {
                // Both gloved hands and the plug must rotate around one
                // axis through the two shoulder pivots in chest space.
                let file = self.files.get(&self.art.files[index(kind)]).unwrap();
                let pivot = |name: &str| {
                    self.nodes
                        .get(&file.named_nodes[name])
                        .unwrap()
                        .transform
                        .translation
                };
                Some(Limb::Grip((pivot("ArmL") - pivot("ArmR")).normalize()))
            }
            "ArmL" => Some(Limb::ArmL),
            "ArmR" => Some(Limb::ArmR),
            "WristL" => Some(Limb::WristL),
            "WristR" => Some(Limb::WristR),
            "Tail" => Some(Limb::Tail),
            _ => panic!("Unknown operator joint {}", node.name),
        };
        if let Some(limb) = limb {
            joint.insert(Joint {
                kind,
                limb,
                rest: node.transform.rotation,
            });
        }
        joint.with_children(|parts| {
            if kind == Raccoon && node.name == "WristR" {
                self.art.meter.mount(parts, layers);
            }
            if let Some(mesh) = node.mesh.as_ref().and_then(|h| self.meshes.get(h)) {
                for prim in &mesh.primitives {
                    let material = prim.material.as_ref().expect("operator surface");
                    let mut surface =
                        parts.spawn((Mesh3d(prim.mesh.clone()), layers.clone(), Pickable::IGNORE));
                    if let Some(handle) = self
                        .art
                        .plumage
                        .as_ref()
                        .and_then(|p| p.get(&material.id()))
                    {
                        surface.insert(MeshMaterial3d(handle.clone()));
                    } else {
                        surface.insert(MeshMaterial3d(self.surfaces.get(material).clone()));
                    }
                    if kind == Mallard
                        && node.name == "Head"
                        && self
                            .files
                            .get(&self.art.files[index(kind)])
                            .and_then(|file| file.named_materials.get("Warm lower mandible"))
                            == Some(material)
                    {
                        surface.insert(LowerBill);
                    }
                    if node.name == "Lids" {
                        surface.insert((
                            Eyelids { kind, elapsed: 0. },
                            MeshMorphWeights::Value {
                                weights: vec![0.; 2],
                            },
                        ));
                    } else if node.name == "Jaw" {
                        surface.insert((
                            AntMouth,
                            MeshMorphWeights::Value {
                                weights: vec![0.; 2],
                            },
                        ));
                    } else if node.name == "Plumes" {
                        // A 5 mm vane is under a pixel from the station
                        // camera. Keep the continuous coat and its shader
                        // at all ranges, fading only the overlapping webs.
                        surface.insert(VisibilityRange {
                            start_margin: 0.0..0.0,
                            #[cfg(not(target_arch = "wasm32"))]
                            end_margin: 14.0..22.0,
                            // WebGL2 uses CPU culling without a dither pass.
                            #[cfg(target_arch = "wasm32")]
                            end_margin: 18.0..18.0,
                            use_aabb: false,
                        });
                    }
                }
            }
            for child in &node.children {
                self.joint(parts, kind, layers, child);
            }
        });
    }
}

#[derive(Component)]
pub(super) struct Studio {
    kind: CharacterKind,
    full: bool,
}
#[derive(Component)]
pub(super) struct Turntable {
    pub(super) kind: CharacterKind,
    angle: f32,
    offset: f32,
    full: bool,
}

/// Only a card on the picker can start an automatic turn. The name badge,
/// saved-company screen and pause screen all use their own framing.
#[derive(Resource, Default)]
struct Preview {
    selected: Option<CharacterKind>,
    frames: u8,
    elapsed: f32,
    #[cfg(target_arch = "wasm32")]
    blend: [f32; 3],
}

impl Preview {
    fn showing(&self, kind: CharacterKind) -> bool {
        self.selected == Some(kind) && self.frames >= 3
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(Component)]
struct Cover(CharacterKind);

/// Keep the original photograph over a cold render target. The camera
/// starts at the same portrait framing, then pulls back once it is visible.
#[cfg(target_arch = "wasm32")]
pub(super) fn cover(p: &mut ChildSpawnerCommands, assets: &AssetServer, kind: CharacterKind) {
    let name = FIGURES[index(kind)];
    p.spawn((
        Cover(kind),
        ImageNode::new(assets.load(format!("kw://v2/art/operators/{name}-portrait.jpg"))),
        Node {
            position_type: PositionType::Absolute,
            border_radius: BorderRadius::top(px(12)),
            width: percent(100),
            height: percent(100),
            ..default()
        },
        Pickable::IGNORE,
    ));
}

#[derive(Component)]
pub(super) struct StudioLens {
    full: bool,
    pub(super) kind: CharacterKind,
}

fn frame(full: bool) -> Transform {
    let (eye, aim) = if full {
        (vec3(0., 1.26, 5.55), vec3(0., 0.92, 0.))
    } else {
        (vec3(0., 1.526, 3.05), vec3(0., 1.325, 0.))
    };
    Transform::from_translation(eye).looking_at(aim, Vec3::Y)
}

fn preview(
    mut view: ResMut<Preview>,
    profile: Res<PlayerProfile>,
    time: Res<Time<Real>>,
    cards: Query<&CharacterCard>,
    stages: Query<&Studio>,
    #[cfg(target_arch = "wasm32")] mut covers: Query<(&Cover, &mut ImageNode)>,
) {
    let selected = profile
        .character
        .filter(|&kind| cards.iter().any(|c| c.kind == kind));
    if selected != view.selected {
        view.selected = selected;
        view.frames = 0;
        view.elapsed = 0.;
    }
    let dt = time.delta_secs().min(0.1);
    if let Some(kind) = selected
        && stages.iter().any(|s| s.kind == kind && !s.full)
    {
        view.frames = view.frames.saturating_add(1);
        if view.showing(kind) {
            view.elapsed += dt;
        }
    }
    #[cfg(target_arch = "wasm32")]
    for (cover, mut image) in &mut covers {
        let i = index(cover.0);
        let direction = if view.showing(cover.0) { 1. } else { -1. };
        view.blend[i] = (view.blend[i] + direction * dt / 0.22).clamp(0., 1.);
        let alpha = 1. - view.blend[i];
        if image.color.alpha() != alpha {
            image.color.set_alpha(alpha);
        }
    }
}

fn focus(
    view: Res<Preview>,
    inspection: Res<Inspection>,
    time: Res<Time<Real>>,
    mut cameras: Query<(&StudioLens, &mut Transform)>,
) {
    for (lens, mut t) in &mut cameras {
        let detail = inspection.0[index(lens.kind)];
        let dest = if detail.active() {
            detail.frame()
        } else {
            frame(lens.full || (view.showing(lens.kind) && view.elapsed > 0.12))
        };
        let speed = if detail.active() || lens.full {
            17.
        } else {
            7.
        };
        let f = 1. - (-time.delta_secs().min(0.1) * speed).exp();
        t.translation = t.translation.lerp(dest.translation, f);
        t.rotation = t.rotation.slerp(dest.rotation, f);
    }
}

fn studio(
    commands: &mut Commands,
    models: &Models,
    grounding: &super::host::Grounding,
    kind: CharacterKind,
    full: bool,
) {
    let i = index(kind);
    let layer = RenderLayers::layer(8 + i);
    let art = &models.art;
    let base_yaw = STUDIO_ANGLES[i];
    commands
        .spawn((
            Studio { kind, full },
            Transform::default(),
            Visibility::Inherited,
            Name::new(format!("{} studio", kind.display_name())),
        ))
        .with_children(|stage| {
            stage.spawn((
                Camera3d::default(),
                bevy::camera::RenderTarget::from(art.images[i].clone()),
                Camera {
                    order: -10 + i as isize,
                    ..default()
                },
                Projection::Perspective(PerspectiveProjection {
                    fov: 0.365,
                    ..default()
                }),
                StudioLens { full, kind },
                frame(full),
                Exposure { ev100: 9.38 },
                AmbientLight {
                    color: Color::srgb_u8(232, 237, 255),
                    brightness: 95.,
                    ..default()
                },
                #[cfg(not(target_arch = "wasm32"))]
                bevy::light::EnvironmentMapLight {
                    diffuse_map: art.diffuse.clone(),
                    specular_map: art.specular.clone(),
                    intensity: 730.,
                    ..default()
                },
                super::lighting::studio(0.085),
                super::lighting::antialiasing(),
                layer.clone(),
            ));
            stage.spawn((
                Mesh3d(art.floor.clone()),
                MeshMaterial3d(art.backdrop[i].clone()),
                layer.clone(),
            ));
            // Broad warm key, sky fill, a thin strip along the silhouette and
            // a separate wash aimed at the curved sweep.
            for (j, (pos, target, color, strength, radius)) in [
                (vec3(-2.1, 3.75, 2.8), Vec3::Y, 0xffeddc, 725_000., 0.64),
                (vec3(2.25, 1.8, 2.15), Vec3::Y, 0xd1e6ff, 239_000., 0.55),
                (
                    vec3(1.15, 2.85, -1.1),
                    Vec3::Y * 1.15,
                    0xafedff,
                    340_000.,
                    0.32,
                ),
                (
                    vec3(-1.15, 1.28, -0.41),
                    vec3(0., 1.35, -1.43),
                    0x8cd5ff,
                    31_000.,
                    0.25,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                stage.spawn((
                    SpotLight {
                        color: super::lot::color(color),
                        intensity: strength,
                        range: 8.,
                        radius,
                        inner_angle: 0.30,
                        outer_angle: 0.72,
                        shadow_maps_enabled: j == 0,
                        shadow_depth_bias: 0.004,
                        shadow_normal_bias: 0.6,
                        ..default()
                    },
                    Transform::from_translation(pos).looking_at(target, Vec3::Y),
                    layer.clone(),
                ));
            }
            stage
                .spawn((
                    Turntable {
                        kind,
                        angle: base_yaw,
                        offset: 0.,
                        full,
                    },
                    Transform::from_rotation(Quat::from_rotation_y(base_yaw)),
                    Visibility::Inherited,
                ))
                .with_children(|model| {
                    models.pose(model, kind, &layer);
                    grounding.shadows(model, kind, &layer);
                });
        });
}

fn mount(
    mut commands: Commands,
    models: Models,
    grounding: Res<super::host::Grounding>,
    #[cfg(target_arch = "wasm32")] view: Res<Preview>,
    mut cards: Query<(&Portrait, &mut ImageNode, Has<FullLength>, &Node)>,
    stages: Query<(Entity, &Studio)>,
) {
    let mut required = [None; 3];
    for (portrait, mut image, full, node) in &mut cards {
        let i = index(portrait.0);
        // On web the initial deal uses frames from these exact cameras.
        // Do not start three offscreen PBR passes behind still portraits.
        #[cfg(target_arch = "wasm32")]
        if !models.ready(portrait.0)
            || (!full && view.selected != Some(portrait.0) && view.blend[i] == 0.)
        {
            if image.image != models.art.prints[i] {
                image.image = models.art.prints[i].clone();
                let size = PORTRAIT_SIZE.as_vec2() * 2.;
                image.rect = (node.width == node.height)
                    .then_some(Rect::from_center_size(size * 0.5, Vec2::splat(size.y)));
            }
            continue;
        }
        required[i] = Some(full);
        if image.image != models.art.images[i] {
            image.image = models.art.images[i].clone();
            // Cards are 308 x 284. Square profile badges crop the centre
            // of the same render rather than stretching its proportions.
            let size = PORTRAIT_SIZE.as_vec2();
            image.rect = (node.width == node.height)
                .then_some(Rect::from_center_size(size * 0.5, Vec2::splat(size.y)));
        }
    }
    for (entity, stage) in &stages {
        let request = &mut required[index(stage.kind)];
        if *request == Some(stage.full) {
            *request = None;
        } else {
            commands.entity(entity).despawn();
        }
    }
    for kind in CharacterKind::all() {
        if let Some(full) = required[index(kind)]
            && models.ready(kind)
        {
            studio(&mut commands, &models, &grounding, kind, full);
        }
    }
}

fn spin(
    time: Res<Time<Real>>,
    inspection: Res<Inspection>,
    view: Res<Preview>,
    controls: Query<(&Interaction, &CharacterCard)>,
    mut turns: Query<(&mut Turntable, &mut Transform)>,
) {
    let t = time.elapsed_secs();
    let dt = time.delta_secs().min(0.1);
    for (mut table, mut transform) in &mut turns {
        let kind = table.kind;
        let over = controls
            .iter()
            .any(|(a, c)| c.kind == kind && *a != Interaction::None);
        let base = STUDIO_ANGLES[index(kind)];
        let detail = inspection.0[index(kind)];
        let held = detail.drag.is_some();
        table.offset += detail.drag.unwrap_or(0.);
        let target = if table.full {
            let idle = if detail.active() || held {
                0.
            } else {
                0.11 * (t * 0.53).sin()
            };
            base + table.offset + idle
        } else if view.selected == Some(kind) {
            if view.elapsed > 0.45 && !held && !detail.active() {
                table.offset += dt * std::f32::consts::TAU / 8.;
            }
            base + table.offset
        } else if over {
            -0.55 * base + (t * 1.1).sin() * 0.12
        } else {
            base + (t * 0.71 + index(kind) as f32).sin() * 0.033
        };
        // On a return from a multi-turn preview always take the short arc.
        if !table.full && view.selected != Some(kind) {
            table.offset = 0.;
        }
        let d = (target - table.angle + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        table.angle += d * (1. - (-dt * if held { 28. } else { 6. }).exp());
        transform.rotation = Quat::from_rotation_y(table.angle);
    }
}

#[derive(Default)]
struct Greeting {
    selecting: Option<CharacterKind>,
    meeting: bool,
    starts: [Option<f32>; 3],
}

impl Greeting {
    fn cue(&mut self, now: f32, selected: Option<CharacterKind>, together: bool, meeting: bool) {
        let choice = selected.filter(|_| together);
        if choice.is_some() && self.selecting.is_none() {
            // Stagger greetings in the operator picker.
            self.starts = [Some(now), Some(now + 0.18), Some(now + 0.35)];
        } else if let Some(kind) = choice
            && choice != self.selecting
        {
            self.starts[index(kind)] = Some(now);
        }
        if let Some(kind) = selected
            && meeting
            && !self.meeting
        {
            // Let the lens reach the sidewalk before the host greets us.
            self.starts[index(kind)] = Some(now + 0.48);
        }
        self.meeting = meeting;
        self.selecting = choice;
    }

    fn motion(&self, now: f32, kind: CharacterKind, limb: Limb) -> Quat {
        let Some(start) = self.starts[index(kind)] else {
            return Quat::IDENTITY;
        };
        let time = now - start;
        if !(0.0..1.9).contains(&time) {
            return Quat::IDENTITY;
        }
        let smooth = |from: f32, to: f32| {
            let x = ((time - from) / (to - from)).clamp(0., 1.);
            x * x * (3. - 2. * x)
        };
        let lift = smooth(0., 0.53) - smooth(0.98, 1.8);
        let nod = smooth(0.28, 0.61) - smooth(0.61, 0.97);
        let settle = smooth(0.86, 1.16) - smooth(1.16, 1.78);
        let (yaw, pitch, roll) = match (kind, limb) {
            // Both hands stay on the connector throughout the lift.
            (Ant, Limb::Grip(axis)) => return Quat::from_axis_angle(axis, -0.23 * lift),
            (Ant, Limb::Head) => (0.09 * lift, 0.163 * nod - 0.04 * settle, -0.04 * lift),
            (Ant, Limb::Antenna(side)) => {
                // The radio side perks up first, then the free tip follows.
                let delay = if side > 0. { 0. } else { 0.13 };
                let perk = smooth(0.18 + delay, 0.41 + delay) - smooth(0.41 + delay, 0.86 + delay);
                (0., -0.12 * perk + 0.055 * settle, side * 0.16 * perk)
            }
            (Ant, Limb::Chest) => (-0.09 * lift, 0.05 * nod, 0.),
            // Mallard raises his takeaway cup. The bag stays by his side.
            (Mallard, Limb::ArmR) => (0.06 * lift, -0.154 * lift, -0.12 * lift),
            (Mallard, Limb::Head) => (-0.09 * lift, 0.14 * nod - 0.1 * settle, 0.10 * lift),
            (Mallard, Limb::Chest) => (0.11 * lift, 0.03 * nod, -0.03 * lift),
            // Doc checks the meter, turns it out to show the player and
            // flicks his tail a beat later.
            (Raccoon, Limb::ArmR) => (0.08 * nod, -0.29 * lift, -0.223 * lift + 0.08 * settle),
            (Raccoon, Limb::WristR) => (0.125 * nod, 0.089 * lift, 0.031 * settle),
            (Raccoon, Limb::Head) => (-0.257 * nod, 0.179 * nod, 0.08 * settle),
            (Raccoon, Limb::Chest) => (0.09 * lift, 0.05 * nod, 0.),
            (Raccoon, Limb::Tail) => (0.28 * (nod - settle), 0., 0.12 * lift),
            _ => return Quat::IDENTITY,
        };
        Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll)
    }
}

impl Greeting {
    fn rotation(&self, now: f32, kind: CharacterKind, limb: Limb) -> Quat {
        // The cup and case are part of the gripping hand. Bend the wrist to
        // keep both level as the shoulder rises and the torso turns. Preserve
        // yaw so the wrist follows the arm rather than pointing at the camera.
        if kind == Mallard && matches!(limb, Limb::WristR | Limb::WristL) {
            let arm = if matches!(limb, Limb::WristR) {
                Limb::ArmR
            } else {
                Limb::ArmL
            };
            let parent = self.rotation(now, kind, Limb::Chest) * self.rotation(now, kind, arm);
            return Quat::from_rotation_arc(Vec3::Y, parent.inverse() * Vec3::Y);
        }
        let t = now + index(kind) as f32 * 1.61;
        let breath = (t * 2.42).sin();
        let tilt = match limb {
            Limb::Chest => vec3(0.012 * breath, 0.015 * (t * 1.57).sin(), 0.007 * breath),
            Limb::Head => vec3(
                -0.023 * breath,
                0.084 * (t * 1.33).sin(),
                0.038 * (t * 0.93).cos(),
            ),
            Limb::Antenna(side) => vec3(
                0.041 * (t * 2.42 - side * 0.54).sin(),
                0.03 * (t * 1.33 + side).cos(),
                side * 0.053 * (t * 1.97 - side).sin(),
            ),
            Limb::SecondHand => {
                let tick = (now.rem_euclid(60.) * 5.).floor();
                return Quat::from_rotation_z(-tick * std::f32::consts::TAU / 300.);
            }
            // Doc has one thumb inside a pocket sewn to the chest mesh.
            Limb::ArmL if kind == Raccoon => Vec3::ZERO,
            Limb::Grip(_) | Limb::WristL | Limb::WristR => Vec3::ZERO,
            Limb::ArmR => vec3(-0.028 * breath, 0., 0.025 * (t * 1.15).cos()),
            Limb::ArmL => vec3(0.02 * breath, 0., 0.019 * (t * 1.4).cos()),
            Limb::Tail => vec3(0.08 * breath, 0.19 * (t * 1.62).sin(), 0.036 * breath),
        };
        self.motion(now, kind, limb) * Quat::from_euler(EulerRot::YXZ, tilt.y, tilt.x, tilt.z)
    }
}

/// The lashes and the lid surface have matching poses on the corneal arc.
/// Both start their clock on spawn so a new portrait always opens looking up.
#[derive(Component)]
pub(super) struct Eyelids {
    pub(super) kind: CharacterKind,
    elapsed: f32,
}

pub(super) fn blink_weights(seconds: f32) -> [f32; 2] {
    // Short downward stroke, a moment of contact and a slower reopening.
    // An occasional double blink breaks the regular breathing rhythm.
    let phase = seconds.rem_euclid(21.6);
    let Some(t) = [1.32, 4.13, 6.29, 9.98, 10.34, 13.31, 17.61]
        .into_iter()
        .map(|start| phase - start)
        .find(|t| (0.0..0.25).contains(t))
    else {
        return [0.; 2];
    };
    let x = (t / 0.078).min((0.25 - t) / 0.134).clamp(0., 1.);
    lid_pose(x)
}

fn drake_blink(seconds: f32) -> [f32; 2] {
    // His two curved margins meet from opposite sides. The short closure
    // and slower release have a rhythm independent of Antonia's.
    let phase = seconds.rem_euclid(19.3);
    let t = [2.69, 5.62, 7.37, 11.34, 15.16, 17.59]
        .into_iter()
        .map(|start| phase - start)
        .find(|t| (0.0..0.19).contains(t));
    t.map_or([0.; 2], |t| {
        lid_pose((t / 0.062).min((0.19 - t) / 0.083).clamp(0., 1.))
    })
}

fn lid_pose(x: f32) -> [f32; 2] {
    let close = x * x * (3. - 2. * x);
    [2. * close.min(1. - close), (2. * close - 1.).max(0.)]
}

fn blink(time: Res<Time<Real>>, mut lids: Query<(&mut Eyelids, &mut MeshMorphWeights)>) {
    for (mut clock, weights) in &mut lids {
        let drake = clock.kind == Mallard;
        clock.elapsed =
            (clock.elapsed + time.delta_secs().min(0.08)) % if drake { 19.3 } else { 21.6 };
        let target = if drake {
            drake_blink(clock.elapsed)
        } else {
            blink_weights(clock.elapsed)
        };
        crate::live::models::set_weights(weights, &target);
    }
}

fn pose(
    time: Res<Time<Real>>,
    mut joints: Query<(&Joint, &mut Transform)>,
    profile: Res<PlayerProfile>,
    setup: Option<Res<SetupStep>>,
    visit: Res<super::host::VisitCamera>,
    mut greeting: Local<Greeting>,
) {
    let now = time.elapsed_secs();
    greeting.cue(
        now,
        profile.character,
        setup.as_deref() == Some(&SetupStep::CharacterSelection),
        visit.meeting(),
    );
    for (joint, mut transform) in &mut joints {
        transform.rotation = joint.rest * greeting.rotation(now, joint.kind, joint.limb);
    }
}

// The selected operator reuses the same glTF in the picker and on site.
// Loading a saved company or browsing locations needs no picker models.
#[cfg(target_arch = "wasm32")]
fn request_figures(
    mut art: ResMut<Art>,
    assets: Res<AssetServer>,
    profile: Res<PlayerProfile>,
    scene: Res<super::Scene>,
    view: Res<Preview>,
) {
    let Some(kind) = profile
        .character
        .filter(|&kind| scene.active || view.selected == Some(kind))
    else {
        return;
    };
    let i = index(kind);
    if art.files[i].path().is_none() {
        let name = FIGURES[i];
        art.files[i] = assets.load(format!("kw://v2/art/operators/{name}.glb"));
    }
}

// Only the card photos are required for selection. The actual articulated
// models load independently for the turntable and the station.
#[cfg(target_arch = "wasm32")]
fn track_portraits(art: Res<Art>, mut loading: ResMut<kilowatt_tycoon::states::LoadingData>) {
    for file in &art.prints {
        loading
            .tracked_assets
            .push(kilowatt_tycoon::states::TrackedAsset {
                path: file.path().unwrap().to_string(),
                handle: file.clone().untyped(),
            });
    }
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct RestPose;

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Portraits;

pub(super) fn install(app: &mut App) {
    #[cfg(target_arch = "wasm32")]
    app.add_systems(
        OnEnter(kilowatt_tycoon::states::AppState::Loading),
        track_portraits.after(kilowatt_tycoon::states::start_asset_loading),
    )
    .add_systems(
        Update,
        request_figures.run_if(
            in_state(kilowatt_tycoon::states::AppState::Playing)
                .or_else(in_state(kilowatt_tycoon::states::AppState::Paused)),
        ),
    );
    app.add_plugins(MaterialPlugin::<finishes::Vane>::default())
        .init_resource::<Art>()
        .init_resource::<Preview>()
        .init_resource::<Inspection>()
        .add_systems(Update, finishes::prepare)
        .add_systems(
            PostUpdate,
            meter::refresh.after(TransformSystems::Propagate),
        )
        .add_systems(
            PostUpdate,
            (
                preview,
                mount,
                inspection::inspect,
                focus,
                spin,
                pose.in_set(RestPose),
                blink.in_set(RestPose),
            )
                .chain()
                .in_set(Portraits)
                .before(TransformSystems::Propagate)
                .before(UiSystems::Prepare),
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drake_opens_and_closes_independently() {
        assert_eq!(drake_blink(1.42), [0.; 2]);
        assert_eq!(drake_blink(2.78), [0., 1.]);
        assert_eq!(blink_weights(2.78), [0.; 2]);
        for t in 0..19300 {
            let [a, b] = drake_blink(t as f32 * 0.001);
            assert!(a >= 0. && b >= 0. && a + b <= 1.);
        }
    }

    #[test]
    fn lids_close_on_the_cornea_with_an_open_rest_pose() {
        assert_eq!(blink_weights(0.), [0., 0.]);
        assert_eq!(blink_weights(1.42), [0., 1.]);
        assert_eq!(blink_weights(1.59), [0., 0.]);
        assert_eq!(blink_weights(21.6), [0., 0.]);
        let mut contacts = 0;
        let mut prev = 0.;
        for i in 0..21600 {
            let [half, full] = blink_weights(i as f32 * 0.001);
            assert!(half.min(full) >= 0. && half + full <= 1.);
            let closed = 0.5 * half + full;
            assert!((prev - closed).abs() < 0.021);
            if closed == 1. && prev < 1. {
                contacts += 1;
            }
            prev = closed;
        }
        assert_eq!(contacts, 7);
    }

    #[test]
    fn hosts_greet_once_on_arrival_then_return_to_the_idle_pose() {
        for kind in [Ant, Mallard, Raccoon] {
            let mut cue = Greeting::default();
            for tick in 0..90 {
                let t = tick as f32 / 30.;
                cue.cue(t, Some(kind), false, true);
                let nod = cue
                    .motion(t, kind, Limb::Head)
                    .angle_between(Quat::IDENTITY);
                if !(14..=71).contains(&tick) {
                    assert!(nod < 0.001);
                } else if tick == 33 {
                    assert!(nod > 0.13);
                }
            }
        }
    }

    #[test]
    fn hand_poses_hold_through_breathing_and_gestures() {
        let mut cue = Greeting::default();
        cue.cue(0., Some(Mallard), true, false);
        for frame in 0..600 {
            let t = frame as f32 / 60.;
            let torso = cue.rotation(t, Mallard, Limb::Chest);
            for (arm, wrist) in [(Limb::ArmL, Limb::WristL), (Limb::ArmR, Limb::WristR)] {
                let hand = cue.rotation(t, Mallard, wrist);
                let held = torso * cue.rotation(t, Mallard, arm) * hand;
                assert!((held * Vec3::Y).distance(Vec3::Y) < 1e-4);
                assert!(hand.angle_between(Quat::IDENTITY) < 0.27);
            }
            assert_eq!(cue.rotation(t, Raccoon, Limb::ArmL), Quat::IDENTITY);
            assert!(
                cue.rotation(t, Raccoon, Limb::WristR)
                    .angle_between(Quat::IDENTITY)
                    < 0.175
            );
        }
    }

    #[test]
    fn radio_side_antenna_perks_first_and_both_settle() {
        let mut cue = Greeting::default();
        cue.cue(0., Some(Ant), true, false);
        let turn = |t, side| {
            cue.motion(t, Ant, Limb::Antenna(side))
                .angle_between(Quat::IDENTITY)
        };
        assert!(turn(0.29, 1.) > 0.07);
        assert!(turn(0.29, -1.) < 0.001);
        for side in [-1., 1.] {
            assert!(turn(0.49, side) > 0.15);
            assert!(turn(1.82, side) < 0.001);
        }
    }

    #[test]
    fn stopwatch_ticks_clockwise_in_the_plane_of_the_dial() {
        let cue = Greeting::default();
        let point = |seconds| cue.rotation(seconds, Ant, Limb::SecondHand) * Vec3::Y;
        assert_eq!(point(0.19), Vec3::Y);
        assert!(point(0.20).x > 0.02);
        for (seconds, axis) in [
            (15., Vec3::X),
            (30., -Vec3::Y),
            (45., -Vec3::X),
            (60., Vec3::Y),
        ] {
            assert!(point(seconds).distance(axis) < 0.00001);
        }
    }

    #[test]
    fn both_grips_keep_the_same_plug_transform_when_lifting() {
        let mut cue = Greeting::default();
        cue.cue(0., Some(Ant), true, false);
        let l = vec3(0.235, 0.371, 0.);
        let r = vec3(-0.235, 0.371, 0.);
        let plug = vec3(0., 0.027, 0.359);
        for tick in 0..60 {
            let rotation = cue.motion(tick as f32 / 30., Ant, Limb::Grip((l - r).normalize()));
            let left = l + rotation * (plug - l);
            let right = r + rotation * (plug - r);
            assert!(left.distance(right) < 0.00001);
            if tick == 24 {
                assert!(left.y > plug.y + 0.07);
            }
        }
    }
}
