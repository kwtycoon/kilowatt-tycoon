//! Realistic Cars by vinish.dev, CC BY 4.0. See v2/art/vehicles/README.md.
//! Instance the original mesh primitives so cars share geometry and materials,
//! while each wheel has an independent transform at its authored pivot.
use bevy::{
    ecs::system::SystemParam,
    gltf::{Gltf, GltfMesh, GltfNode},
    light::NotShadowCaster,
    mesh::VertexAttributeValues,
    prelude::*,
};
use std::f32::consts::{FRAC_PI_2, PI};

#[derive(Component)]
pub(super) struct Wheel {
    pub front: bool,
    pub radius: f32,
}

/// Original unsprung position in model space. The live traffic pass
/// keeps these parts level while the body pitches and rolls above them.
#[derive(Component)]
#[allow(dead_code, reason = "The isolated showroom uses a rigid chassis")]
pub(super) struct RoadMount(pub Vec3);

#[derive(Component)]
pub(super) struct AutoLight;

/// Shared by the imported lights and the coachbuilt vehicle assemblies.
#[derive(Component, Clone, Copy)]
#[allow(dead_code, reason = "Only live traffic controls the individual bulbs")]
pub(super) enum Lens {
    Indicator(i8),
    Brake,
    Reverse,
}

struct Body {
    file: &'static str,
    scale: f32,
    hubs: [Vec3; 2],
    port: Vec3,
    slope: f32,
}

// Right front and rear wheel pivots in car coordinates (-Z forward), socket
// centre and slope on the left rear panel. Lengths are unscaled GLB metres.
const BODIES: [Body; 4] = [
    Body {
        file: "electric-fastback",
        scale: 0.98,
        hubs: [vec3(0.80, 0.345, -1.46), vec3(0.805, 0.345, 1.46)],
        port: vec3(-0.933, 0.85, 1.58),
        slope: 0.42,
    },
    Body {
        file: "hot-hatchback",
        scale: 1.,
        hubs: [vec3(0.775, 0.325, -1.32), vec3(0.775, 0.325, 1.28)],
        port: vec3(-0.901, 0.81, 1.40),
        slope: 0.20,
    },
    Body {
        file: "luxury-suv",
        scale: 0.915,
        hubs: [vec3(0.845, 0.390, -1.47), vec3(0.85, 0.390, 1.50)],
        port: vec3(-0.994, 0.94, 1.62),
        slope: 0.05,
    },
    Body {
        file: "sport-sedan",
        scale: 0.945,
        hubs: [vec3(0.80, 0.345, -1.43), vec3(0.80, 0.345, 1.43)],
        port: vec3(-0.919, 0.85, 1.55),
        slope: 0.41,
    },
];

// Stable vehicle identities across trips, saves and captures.
const FLEET: [(usize, [u8; 3]); 6] = [
    (1, [240, 155, 9]),
    (3, [18, 54, 111]),
    (2, [51, 58, 69]),
    (0, [176, 24, 28]),
    (0, [136, 149, 163]),
    (2, [236, 233, 224]),
];

fn body(vehicle: u32) -> &'static Body {
    &BODIES[FLEET[vehicle as usize % FLEET.len()].0]
}

pub(super) fn half_wheelbase(vehicle: u32) -> f32 {
    let [front, rear] = hubs(vehicle);
    (rear.z - front.z) * 0.5
}

pub(super) fn hubs(vehicle: u32) -> [Vec3; 2] {
    let b = body(vehicle);
    b.hubs.map(|v| v * b.scale)
}

/// Source body number and scale for trim fitted to that body in GLB metres.
#[allow(dead_code, reason = "Live traffic adds fleet-specific trim")]
pub(super) fn assembly(vehicle: u32) -> (usize, f32) {
    (FLEET[vehicle as usize % FLEET.len()].0, body(vehicle).scale)
}

pub(super) fn inlet(vehicle: u32) -> Vec3 {
    let b = body(vehicle);
    b.port * b.scale - Vec3::X * 0.024
}

#[derive(Resource)]
pub(super) struct Library {
    cars: [Handle<Gltf>; BODIES.len()],
    paint: [Handle<StandardMaterial>; FLEET.len()],
    glass: Handle<StandardMaterial>,
    tinted: Handle<StandardMaterial>,
    lamp: Handle<StandardMaterial>,
    tail: Handle<StandardMaterial>,
    collar: Handle<StandardMaterial>,
    socket: Handle<StandardMaterial>,
    cylinder: Handle<Mesh>,
}

impl FromWorld for Library {
    fn from_world(world: &mut World) -> Self {
        let live = world.contains_resource::<LiveDoors>();
        let server = world.resource::<AssetServer>();
        let cars = BODIES.map(|b| server.load(format!("kw://v2/art/vehicles/{}.glb", b.file)));
        let cylinder = world
            .resource_mut::<Assets<Mesh>>()
            .add(Cylinder::new(1., 1.));
        let mut mats = world.resource_mut::<Assets<StandardMaterial>>();
        let paint = FLEET.map(|(_, [r, g, b])| {
            mats.add(StandardMaterial {
                base_color: Color::srgb_u8(r, g, b),
                // In the live environment the road stripes reflect from
                // waist height. Keep enough diffuse pigment in the panel
                // that lane markings cannot turn it into a chrome mirror.
                metallic: match (live, r > 220) {
                    (true, true) => 0.17,
                    (true, false) => 0.31,
                    (false, true) => 0.29,
                    (false, false) => 0.49,
                },
                perceptual_roughness: if live { 0.236 } else { 0.161 },
                clearcoat: if live { 0.78 } else { 1. },
                clearcoat_perceptual_roughness: if live { 0.169 } else { 0.105 },
                ..default()
            })
        });
        let glass = |alpha| StandardMaterial {
            base_color: Color::srgba(0.043, 0.087, 0.104, alpha),
            perceptual_roughness: 0.073,
            reflectance: 0.73,
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            cull_mode: None,
            ..default()
        };
        Self {
            cars,
            paint,
            cylinder,
            glass: mats.add(glass(0.69)),
            tinted: mats.add(glass(0.89)),
            lamp: mats.add(StandardMaterial {
                emissive: LinearRgba::rgb(17., 20., 24.),
                ..default()
            }),
            tail: mats.add(StandardMaterial {
                base_color: Color::srgb_u8(246, 22, 16),
                emissive: LinearRgba::rgb(31., 0.15, 0.055),
                ..default()
            }),
            collar: mats.add(StandardMaterial {
                base_color: Color::srgb_u8(160, 169, 178),
                metallic: 0.72,
                perceptual_roughness: 0.24,
                ..default()
            }),
            socket: mats.add(Color::srgb_u8(24, 27, 32)),
        }
    }
}

impl Library {
    pub(super) fn ready(&self, server: &AssetServer) -> bool {
        self.cars.iter().all(|car| {
            if server.is_loaded_with_dependencies(car.id()) {
                return true;
            }
            if let bevy::asset::LoadState::Failed(error) = server.load_state(car.id()) {
                panic!("Vehicle load failed: {error}. Restore assets with node v2/tools/vehicles.mjs --download");
            }
            false
        })
    }
}

/// A pivot on the chassis with its own mesh subtree. The GLB car is rotated
/// to -Z forward below this pivot, exactly as it is below the wheel hubs.
#[derive(Component)]
#[allow(
    dead_code,
    reason = "The shared showcase has no live driver controller"
)]
pub(super) struct FrontDoor(pub u32);

type SplitMeshes = std::collections::HashMap<AssetId<Mesh>, (Handle<Mesh>, Handle<Mesh>)>;

#[derive(Resource, Default)]
pub(super) struct LiveDoors {
    prepared: usize,
    splits: SplitMeshes,
}

impl LiveDoors {
    fn ready(&self) -> bool {
        self.prepared == BODIES.len()
    }
}

/// One byte per original GLB vertex, generated by tools/vehicle-occlusion.py.
/// Keep the moving wheels and doors on the same baked surfaces as their
/// stationary counterparts. No extra entities or render passes.
const SHADE: [&[u8]; 6] = [
    include_bytes!("../art/vehicles/electric-fastback.ao"),
    include_bytes!("../art/vehicles/hot-hatchback.ao"),
    include_bytes!("../art/vehicles/luxury-suv.ao"),
    include_bytes!("../art/vehicles/sport-sedan.ao"),
    include_bytes!("../art/vehicles/scooter.ao"),
    include_bytes!("../art/vehicles/street-motorcycle.ao"),
];

pub(super) fn plate_rect(index: u16) -> [u16; 4] {
    [1027 + (index % 4) * 256, 3 + (index / 4) * 128, 250, 122]
}

fn registration(mesh: &mut Mesh, index: usize) {
    let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
    else {
        return;
    };
    let (mut lo, mut hi) = (Vec2::ONE, Vec2::ZERO);
    for &p in uv.iter() {
        lo = lo.min(Vec2::from(p));
        hi = hi.max(Vec2::from(p));
    }
    let [x, y, w, h] = plate_rect(index as u16).map(f32::from);
    for p in uv {
        let st = (Vec2::from(*p) - lo) / (hi - lo);
        *p = [(x + w * st.x) / 2048., (y + h * st.y) / 1024.];
    }
}

// Keep the wheel centres fixed. Raise the low edge of the sport sedan's
// undertray by 13 mm at map scale, tapering to zero at the bumper skin.
pub(super) fn splitter(y: f32) -> f32 {
    y + ((0.183 - y) / 0.052).clamp(0., 1.) * 0.017
}

/// The original floor pan runs straight through the spokes on the SUV.
/// Tuck both sides inside the wheel wells and leave space for steering.
/// Input and output are in the source +Z forward frame.
pub(super) fn undertray(index: usize, point: &mut [f32; 3]) {
    let hub = BODIES[index].hubs[usize::from(point[2] < 0.)];
    let dz = (point[2] + hub.z).abs();
    let blend = ((hub.y + 0.139 - dz) / 0.139).clamp(0., 1.);
    let inset = if hub.z < 0. { 0.339 } else { 0.204 };
    let excess = (point[0].abs() - hub.x + inset).max(0.);
    point[0] -= point[0].signum() * excess * 0.961 * blend;
}

// Atlas in tools/vehicle-wheels.mjs, projected around each authored pivot.
// Using radial coordinates avoids a wrap seam across the machined faces.
fn wheel_uv(index: usize, name: &str, point: &[f32; 3]) -> [f32; 2] {
    let v = vec2(point[2], point[1]);
    let texel = match name {
        "Disc" => v * (432. / [0.180, 0.175, 0.200, 0.195][index]),
        "Cap" => v * (110. / if index == 0 { 0.0288 } else { 0.032 }),
        "Tyre" => {
            let shoulder = BODIES[index].hubs[0].y - 0.034;
            let t = ((v.length() - shoulder) / 0.028).clamp(0., 1.);
            v.normalize_or_zero() * (468. + t * 40.)
        }
        _ => unreachable!(),
    };
    (Vec2::splat(0.5) - texel / 1024.).to_array()
}

fn wheel_details(mesh: &mut Mesh, index: usize, name: &str) {
    match name {
        "Disc" | "Cap" | "Tyre" => {
            if let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            {
                let uv: Vec<_> = points.iter().map(|p| wheel_uv(index, name, p)).collect();
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
            }
        }
        "Sidewall" => {
            if let Some(VertexAttributeValues::Float32x2(uv)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
            {
                for [u, _] in uv {
                    *u = 1. - u.abs() * 0.5;
                }
            }
        }
        "Bolt" => {
            // Enlarge the hex head about its own seat, not about the wheel.
            let pitch = 2. * PI / 5.;
            let circle = if index == 2 { 0.060 } else { 0.054 };
            if let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
            {
                for p in points {
                    let phase = ((p[2].atan2(p[1]) / pitch).floor() + 0.5) * pitch;
                    let (sin, cos) = phase.sin_cos();
                    p[0] += 0.003;
                    p[1] += (p[1] - circle * cos) * 0.24;
                    p[2] += (p[2] - circle * sin) * 0.24;
                }
            }
        }
        _ => {}
    }
}

pub(super) fn finish_body(
    index: usize,
    file: &Gltf,
    server: &AssetServer,
    primitives: &Assets<GltfMesh>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    for (name, handle) in &file.named_materials {
        let Some(m) = materials.get_mut(handle) else {
            continue;
        };
        match name.as_ref() {
            "Plate" => {
                m.base_color_texture = Some(server.load("kw://v2/art/vehicle-trim.png"));
                m.metallic = 0.124;
                m.perceptual_roughness = 0.37;
            }
            "Paint_Mint" | "Paint_Cream" | "Paint_Orange" | "Paint_Graphite" | "Frame_Red" => {
                m.clearcoat = 0.85;
                m.clearcoat_perceptual_roughness = 0.14;
                m.perceptual_roughness = 0.255;
            }
            "Disc" | "Cap" | "Tyre" | "Sidewall" if index < 4 => {
                m.base_color = Color::WHITE;
                m.base_color_texture = Some(server.load(if name.as_ref() == "Sidewall" {
                    "kw://v2/art/vehicle-sidewall.png"
                } else {
                    "kw://v2/art/vehicle-wheel.png"
                }));
                m.normal_map_texture = None;
                (m.metallic, m.perceptual_roughness) = match name.as_ref() {
                    "Disc" => (0.68, 0.312),
                    "Cap" => (0.53, 0.24),
                    _ => (0., 0.712),
                };
            }
            "Bolt" if index < 4 => {
                m.base_color = Color::srgb_u8(223, 218, 205);
                m.metallic = 0.78;
                m.perceptual_roughness = 0.19;
            }
            "Alloy" | "Alloy_Dark" | "Alloy_Silver" | "Chrome" | "Disc" | "Steel" => {
                m.metallic = 0.86;
                m.perceptual_roughness = m.perceptual_roughness.clamp(0.138, 0.312);
            }
            "Tyre" | "Sidewall" => {
                m.perceptual_roughness = 0.68;
                m.base_color = Color::srgb_u8(207, 210, 213);
            }
            "Seat_Cream" | "Seat_Insert_Cream" => m.base_color = Color::srgb_u8(222, 211, 203),
            "Mirror" => m.perceptual_roughness = 0.113,
            _ => {}
        }
    }
    let mut illumination = SHADE[index];
    for group in &file.meshes {
        let group = primitives.get(group).expect("loaded chassis");
        for primitive in &group.primitives {
            let mesh = meshes.get_mut(&primitive.mesh).expect("loaded primitive");
            let (ao, rest) = illumination.split_at(mesh.count_vertices());
            illumination = rest;
            let name = file
                .named_materials
                .iter()
                .find(|(_, handle)| Some(*handle) == primitive.material.as_ref())
                .map_or("", |(name, _)| name.as_ref());
            if name == "Plate" {
                registration(mesh, index);
            }
            let wheel = index < 4 && group.name.starts_with("Wheel_");
            if wheel {
                wheel_details(mesh, index, name);
            }
            if let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
            {
                // The stamped Northland plates are narrower than the stock
                // road plates. Keep the backing frame and bolts aligned.
                if index < 4 && matches!(name, "Plate" | "Plate_Back") {
                    for point in points {
                        point[0] *= 0.743;
                    }
                } else if index < 4 && matches!(name, "Under" | "Arch" | "Chassis") {
                    for point in points {
                        if name == "Under" {
                            undertray(index, point);
                        }
                        if index == 3 {
                            point[1] = splitter(point[1]);
                        }
                    }
                }
            }
            // The alloy is diamond cut on the outer face and graphite
            // down the spoke flanks. Reuse the baked occlusion channel.
            let machined = wheel && matches!(name, "Alloy" | "Alloy_Dark" | "Alloy_Black");
            if !machined && ao.iter().all(|&v| v == 255) {
                continue;
            }
            let mut colors: Vec<_> = ao
                .iter()
                .map(|&v| {
                    let light = f32::from(v) / 255.;
                    [light, light, light, 1.]
                })
                .collect();
            if machined
                && let Some(VertexAttributeValues::Float32x3(normals)) =
                    mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
            {
                for (color, n) in colors.iter_mut().zip(normals) {
                    let finish = 0.31 + 0.69 * n[0].max(0.).powi(3);
                    for channel in &mut color[..3] {
                        *channel *= finish;
                    }
                }
            }
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        }
    }
    assert!(illumination.is_empty(), "vehicle shading is out of date");
}

// The stock GLBs draw the same filler seam twice, once on each quarter.
// Omit just these overlaid lines. Solid paint continues beneath them.
pub(super) fn filler_outline(car: usize, triangle: usize) -> bool {
    let (left, right, count) = [
        (5356, 10719, 168),
        (5580, 11002, 180),
        (6166, 12231, 228),
        (5844, 11555, 180),
    ][car];
    (left..left + count).contains(&triangle) || (right..right + count).contains(&triangle)
}

/// Triangle islands measured on the four SHA-checked glTF bodies (see
/// tools/vehicles.mjs). These are triangle numbers within each material,
/// *not* shared vertices. In particular the window, sash and mirror must
/// move with the original paint instead of leaving ghost glass in the jamb.
fn on_door(car: usize, material: &str, face: usize, p: Vec3) -> bool {
    let island = |first: [usize; 4], count: [usize; 4]| {
        (first[car]..first[car] + count[car]).contains(&face)
    };
    let (front, rear, belt) = [
        (-0.89, 0.166, 0.966),
        (-0.784, 0.231, 0.95),
        (-0.82, 0.174, 1.126),
        (-0.769, 0.222, 0.974),
    ][car];
    let left = p.x < -0.55;
    let edge = left && (front..rear).contains(&p.z);
    match material {
        paint if paint.starts_with("Paint_") => {
            island([5537, 6140, 7009, 6116], [1816, 2032, 2258, 2000])
                || island([11755, 13378, 0, 14219], [92, 400, 0, 400])
                || island([11941, 0, 16575, 0], [840, 0, 840, 0])
        }
        "Glass" => island([748, 413, 459, 721], [253, 401, 261, 417]),
        "Seal" => island([68, 84, 241, 0], [211, 221, 237, 188]),
        "Mirror" | "Handle_Cup" => edge,
        "Lamp_Amber" => left && p.x < -0.84 && p.y > 0.888 && (-0.82..-0.41).contains(&p.z),
        "Trim" => island([834, 2186, 1594, 2096], [88; 4]),
        "Seat" | "Seat_Cream" => island([4518, 4516, 4515, 4240], [44; 4]),
        "Speaker" => edge,
        "Chrome" => island([1220, 2300, 2250, 1312], [44; 4]),
        "Carbon" => car == 3 && (728..1568).contains(&face),
        "Satin" => car == 2 && (edge || (2673..2767).contains(&face)),
        "Piano" => {
            island([2058, 1795, 994, 1549], [608, 1448, 608, 608])
                || island([2986, 3432, 1602, 2157], [44; 4])
                || (edge && p.y > belt - 0.04 && p.z > -0.716)
        }
        // Inner door cards share a continuous shell with the rear trim.
        // Cut on its fine tessellation, leaving the fixed A/B pillars,
        // carpet, rocker, seat and windshield frit on the car.
        "Skin" => edge && p.y <= belt + 0.046 && p.x < -0.694,
        "Gap" => edge && p.x < -0.746 && p.y > 0.45 && p.y < belt,
        _ => false,
    }
}

#[allow(
    dead_code,
    clippy::too_many_arguments,
    reason = "Only the live controller registers the door preparation system"
)]
pub(super) fn prepare_doors(
    mut doors: ResMut<LiveDoors>,
    library: Res<Library>,
    server: Res<AssetServer>,
    files: Res<Assets<Gltf>>,
    nodes: Res<Assets<GltfNode>>,
    primitives: Res<Assets<GltfMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if doors.ready() || !library.ready(&server) {
        return;
    }
    // Each body needs its vertex shading and a full triangle scan. Keep
    // the fleet hidden until every door is ready, but yield between cars
    // on the browser thread so it can service the operator picker.
    for (car, handle) in library.cars.iter().enumerate().skip(doors.prepared) {
        let file = files.get(handle).expect("loaded vehicle");
        finish_body(car, file, &server, &primitives, &mut meshes, &mut materials);
        let root = nodes
            .get(&file.named_nodes["Body"])
            .expect("vehicle body node");
        let body = primitives
            .get(root.mesh.as_ref().unwrap())
            .expect("vehicle body");
        for primitive in &body.primitives {
            let Some(source) = primitive.material.as_ref() else {
                continue;
            };
            let Some((name, _)) = file.named_materials.iter().find(|(_, h)| *h == source) else {
                continue;
            };
            let mesh = meshes.get(&primitive.mesh).expect("vehicle primitive");
            let positions = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            let Some(indices) = mesh.indices() else {
                continue;
            };
            let mut fixed = Vec::with_capacity(indices.len());
            let mut moving = vec![];
            let mut tri = [0; 3];
            for (i, vertex) in indices.iter().enumerate() {
                tri[i % 3] = vertex as u32;
                if i % 3 != 2 {
                    continue;
                }
                if name.as_ref() == "Gap" && filler_outline(car, i / 3) {
                    continue;
                }
                let [a, b, c] = tri.map(|j| Vec3::from(positions[j as usize]));
                let p = (a + b + c) * vec3(-1., 1., -1.) / 3.;
                if on_door(car, name, i / 3, p) {
                    moving.extend(tri);
                } else {
                    fixed.extend(tri);
                }
            }
            if moving.is_empty() {
                continue;
            }
            assert!(!fixed.is_empty(), "unrecognised car material {name}");
            let mut frame = mesh.clone();
            let mut leaf = mesh.clone();
            frame.insert_indices(bevy::mesh::Indices::U32(fixed));
            leaf.insert_indices(bevy::mesh::Indices::U32(moving));
            // Discard the unused body vertices from the much smaller moving
            // primitive, including from its local pick and culling envelope.
            leaf.duplicate_vertices();
            doors
                .splits
                .insert(primitive.mesh.id(), (meshes.add(frame), meshes.add(leaf)));
        }
        doors.prepared += 1;
        if cfg!(target_arch = "wasm32") {
            break;
        }
    }
}

#[derive(SystemParam)]
pub(super) struct Models<'w> {
    library: Res<'w, Library>,
    doors: Option<Res<'w, LiveDoors>>,
    server: Res<'w, AssetServer>,
    files: Res<'w, Assets<Gltf>>,
    nodes: Res<'w, Assets<GltfNode>>,
    meshes: Res<'w, Assets<GltfMesh>>,
}

impl Models<'_> {
    #[allow(dead_code, reason = "The showcase uses the closed-body entry point")]
    pub(super) fn spawn_live(&self, parent: &mut ChildSpawnerCommands, vehicle: u32) {
        debug_assert!(self.doors.is_some());
        self.spawn(parent, vehicle);
    }
    pub(super) fn ready(&self) -> bool {
        self.library.ready(&self.server) && self.doors.as_ref().is_none_or(|d| d.ready())
    }

    pub(super) fn spawn(&self, parent: &mut ChildSpawnerCommands, vehicle: u32) {
        let lib = &self.library;
        let cuts = self.doors.as_ref().map(|doors| &doors.splits);
        let live = cuts.is_some();
        let mut moving = vec![];
        let variant = vehicle as usize % FLEET.len();
        let index = FLEET[variant].0;
        let b = &BODIES[index];
        let file = self.files.get(&lib.cars[index]).expect("loaded vehicle");
        let flip = Quat::from_rotation_y(PI);

        // The source GLBs have an identity body node and five direct children.
        // Keep the hub axes aligned with the car (-Z forward) by applying the
        // change of basis to the mesh below each hub, not to the pivot.
        for handle in &file.nodes {
            let node = self.nodes.get(handle).expect("loaded vehicle node");
            let Some(mesh) = node.mesh.as_ref().and_then(|h| self.meshes.get(h)) else {
                continue;
            };
            let pivot = flip * (node.transform.translation * b.scale);
            let mut hub = parent.spawn((
                Transform::from_translation(pivot).with_scale(Vec3::splat(b.scale)),
                Visibility::default(),
            ));
            if node.name.starts_with("Wheel_") {
                if live {
                    hub.insert(RoadMount(pivot));
                }
                hub.insert(Wheel {
                    front: pivot.z < 0.,
                    radius: pivot.y,
                });
            }
            hub.with_children(|parts| {
                for primitive in &mesh.primitives {
                    let Some(source) = primitive.material.as_ref() else {
                        continue;
                    };
                    let name = file
                        .named_materials
                        .iter()
                        .find(|(_, handle)| *handle == source)
                        .map_or("", |(name, _)| name.as_ref());
                    if live && name == "Exhaust" {
                        continue;
                    }
                    let material = match name {
                        "Glass" => &lib.glass,
                        "Glass_Dark" => &lib.tinted,
                        "LED" => &lib.lamp,
                        "LED_Red" => &lib.tail,
                        paint if paint.starts_with("Paint_") => &lib.paint[variant],
                        _ => source,
                    };
                    let fixed = if let Some((fixed, door)) =
                        cuts.and_then(|s| s.get(&primitive.mesh.id()))
                    {
                        moving.push((door.clone(), material.clone(), name));
                        fixed
                    } else {
                        &primitive.mesh
                    };
                    let mut part = parts.spawn((
                        Mesh3d(fixed.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::from_rotation(flip * node.transform.rotation),
                    ));
                    if name.starts_with("Glass") || name.starts_with("Lens") {
                        part.insert(NotShadowCaster);
                    }
                    if live && name == "LED_Red" {
                        part.insert(Lens::Brake);
                    } else if live && name == "Lamp_Amber" {
                        part.insert(Lens::Indicator(1));
                    }
                }
            });
        }

        if live {
            parent
                .spawn((
                    FrontDoor(vehicle),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                ))
                .with_children(|door| {
                    for (mesh, material, name) in moving {
                        let mut part = door.spawn((
                            Mesh3d(mesh),
                            MeshMaterial3d(material),
                            Transform::from_rotation(flip).with_scale(Vec3::splat(b.scale)),
                        ));
                        if name.starts_with("Glass") {
                            part.insert(NotShadowCaster);
                        } else if name == "Lamp_Amber" {
                            part.insert(Lens::Indicator(-1));
                        }
                    }
                });
        }

        // Small local pools keep the lights grounded on wet paving. The
        // lamps move with the car so their reflections follow it into a bay.
        let bumper = half_wheelbase(vehicle) + 0.88;
        for side in [-1., 1.] {
            for (z, color, intensity, range) in [
                (-bumper - 0.38, 0xe0eeff, 14100., 2.4),
                (bumper + 0.26, 0xff2110, 4300., 1.52),
            ] {
                parent.spawn((
                    AutoLight,
                    SpotLight {
                        color: super::lot::color(color),
                        intensity,
                        range,
                        radius: 0.11,
                        inner_angle: 0.21,
                        outer_angle: 0.86,
                        ..default()
                    },
                    Transform::from_xyz(side * 0.69, 0.63, z)
                        .looking_to(vec3(0., -0.95, z.signum()), Vec3::Y),
                ));
            }
        }

        if live {
            return;
        }
        let tilt = Quat::from_rotation_z(FRAC_PI_2 - b.slope);
        for (radius, depth, inset, material) in [
            (0.112, 0.055, 0.032, &lib.collar),
            (0.101, 0.022, 0.009, &lib.socket),
        ] {
            parent.spawn((
                Mesh3d(lib.cylinder.clone()),
                MeshMaterial3d(material.clone()),
                Transform {
                    translation: inlet(vehicle) - tilt * Vec3::Y * inset,
                    rotation: tilt,
                    scale: vec3(radius, depth, radius),
                },
            ));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::Value;

    // Check actual authored triangle islands without an AssetServer, window,
    // renderer or network. A model update must not silently move a door onto
    // its passenger-side counterpart, the boot or a fixed windshield.
    fn attribute<'a>(json: &Value, bin: &'a [u8], key: &Value) -> impl Iterator<Item = &'a [u8]> {
        let index = |n: &Value| n.as_u64().unwrap_or_default() as usize;
        let acc = &json["accessors"][index(key)];
        let view = &json["bufferViews"][index(&acc["bufferView"])];
        let offset = index(&view["byteOffset"]) + index(&acc["byteOffset"]);
        let size = match (acc["type"].as_str().unwrap(), index(&acc["componentType"])) {
            ("VEC3", 5126) => 12,
            ("SCALAR", 5125) => 4,
            ("SCALAR", 5123) => 2,
            ("SCALAR", 5121) => 1,
            _ => panic!("changed vehicle layout"),
        };
        let stride = index(&view["byteStride"]).max(size);
        (0..index(&acc["count"]))
            .map(move |n| &bin[offset + n * stride..offset + n * stride + size])
    }

    pub(crate) fn inspect_mesh(
        file: &str,
        node: &str,
        mut visit: impl FnMut(&str, &[Vec3], &[usize]),
    ) -> Vec3 {
        let bytes = std::fs::read(format!(
            "{}/v2/art/vehicles/{}.glb",
            env!("CARGO_MANIFEST_DIR"),
            file
        ))
        .unwrap();
        let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let json: Value = serde_json::from_slice(&bytes[20..20 + len]).unwrap();
        let bin = &bytes[28 + len..];
        let node = json["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["name"] == node)
            .unwrap();
        let mesh = node["mesh"].as_u64().unwrap() as usize;
        for prim in json["meshes"][mesh]["primitives"].as_array().unwrap() {
            let material = json["materials"][prim["material"].as_u64().unwrap() as usize]["name"]
                .as_str()
                .unwrap();
            let points: Vec<_> = attribute(&json, bin, &prim["attributes"]["POSITION"])
                .map(|data| {
                    let coord = |i: usize| f32::from_le_bytes(data[i..i + 4].try_into().unwrap());
                    vec3(-coord(0), coord(4), -coord(8))
                })
                .collect();
            let indices: Vec<_> = attribute(&json, bin, &prim["indices"])
                .map(|data| {
                    let mut bytes = [0; 4];
                    bytes[..data.len()].copy_from_slice(data);
                    u32::from_le_bytes(bytes) as usize
                })
                .collect();
            visit(material, &points, &indices);
        }
        let coord = |i: usize| node["translation"][i].as_f64().unwrap_or(0.) as f32;
        vec3(-coord(0), coord(1), -coord(2))
    }

    #[test]
    fn moving_wheel_parts_sample_only_their_own_atlas_region() {
        for (index, body) in BODIES.iter().enumerate() {
            let mut count = 0;
            inspect_mesh(body.file, "Wheel_FL", |material, points, _| {
                let region = match material {
                    "Cap" => 0.0..128.,
                    "Disc" => 158.0..448.,
                    "Tyre" => 458.0..512.,
                    _ => return,
                };
                count += 1;
                for v in points {
                    let uv = Vec2::from(wheel_uv(index, material, &[-v.x, v.y, -v.z]));
                    let texel = uv.distance(Vec2::splat(0.5)) * 1024.;
                    assert!(
                        region.contains(&texel),
                        "{} {material} at {uv:?}",
                        body.file
                    );
                }
            });
            assert_eq!(count, 3);
        }
    }

    #[test]
    fn electric_floor_pan_recesses_clear_the_wheel_faces_and_low_stops() {
        for (index, body) in BODIES.iter().enumerate() {
            let mut altered = 0;
            inspect_mesh(body.file, "Body", |material, vertices, _| {
                if material != "Under" {
                    return;
                }
                for &v in vertices {
                    let mut p = [-v.x, v.y, -v.z];
                    undertray(index, &mut p);
                    let hub = body.hubs[usize::from(v.z > 0.)];
                    if (v.z - hub.z).abs() < hub.y {
                        assert!(p[0].abs() < hub.x - 0.149);
                        altered += usize::from(p[0] != -v.x);
                    }
                    let y = if index == 3 { splitter(p[1]) } else { p[1] };
                    assert!(y * body.scale * 0.83 > 0.11, "{} at {p:?}", body.file);
                }
            });
            assert!(altered > 10);
        }
    }

    #[test]
    fn baked_attenuation_matches_the_vertices_of_every_source_mesh() {
        for (index, ao) in SHADE.iter().enumerate() {
            let name = match index {
                4 => "scooter",
                5 => "street-motorcycle",
                _ => BODIES[index].file,
            };
            let bytes = std::fs::read(format!(
                "{}/v2/art/vehicles/{name}.glb",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
            let json: Value = serde_json::from_slice(&bytes[20..20 + len]).unwrap();
            let vertices: usize = json["meshes"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|m| m["primitives"].as_array().unwrap())
                .map(|p| {
                    let id = p["attributes"]["POSITION"].as_u64().unwrap() as usize;
                    json["accessors"][id]["count"].as_u64().unwrap() as usize
                })
                .sum();
            assert_eq!(vertices, ao.len(), "{name}: rebake vehicle occlusion");
            assert!(ao.iter().any(|&v| v < 128) && ao.contains(&255));
        }
    }

    #[test]
    fn original_driver_door_islands_include_the_window_and_keep_the_opposite_side_fixed() {
        for (car, body) in BODIES.iter().enumerate() {
            let mut counts = [0; 4];
            inspect_mesh(body.file, "Body", |material, points, indices| {
                let mut fixed = 0;
                for (i, tri) in indices.as_chunks::<3>().0.iter().enumerate() {
                    let center = (points[tri[0]] + points[tri[1]] + points[tri[2]]) / 3.;
                    if material == "Gap" && filler_outline(car, i) {
                        assert!(
                            center.x.abs() > 0.83
                                && center.z > 1.36
                                && (0.74..1.11).contains(&center.y)
                        );
                        continue;
                    }
                    if on_door(car, material, i, center) {
                        assert!(
                            center.x < -0.54 && (-1.02..0.264).contains(&center.z),
                            "{} unexpectedly moves {material} triangle {i}: {center:?}",
                            body.file
                        );
                        match material {
                            m if m.starts_with("Paint_") => counts[0] += 1,
                            "Glass" => counts[1] += 1,
                            "Mirror" => counts[2] += 1,
                            "Skin" => counts[3] += 1,
                            _ => {}
                        }
                    } else {
                        fixed += 1;
                        assert!(
                            !(center.x < -0.77
                                && (0.536..0.761).contains(&center.y)
                                && (-0.34..-0.08).contains(&center.z)
                                && (material == "Skin" || material.starts_with("Paint_"))),
                            "static skin across {} driver opening at {center:?}",
                            body.file
                        );
                    }
                }
                assert!(fixed > 0);
            });
            let [paint, glass, mirror, liner] = counts;
            assert!(
                paint > 1800 && glass > 230 && mirror > 80 && liner > 200,
                "{} missing door hardware: {counts:?}",
                body.file
            );
        }
    }
}
