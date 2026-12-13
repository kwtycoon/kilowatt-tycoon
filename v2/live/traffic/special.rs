//! Shared coachwork and independent wheel assemblies for the specialty fleet.
//! Metres, front = -Z. The origin is the centre of the leading occupied cell.
use super::vehicle;
use bevy::{light::NotShadowCaster, prelude::*};
use kilowatt_tycoon::components::VehicleType::{self, *};
use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
};

mod boarding;
mod cab;
#[path = "camper.rs"]
pub(in crate::live) mod camper;
mod connector;
mod equipment;
mod fascia;
mod geometry;
mod heavy;
use heavy::truck;
mod light;
mod powertrain;
pub(in crate::live) mod quarry;
pub(in crate::live) mod sled;
use light::{pickup, tractor};
mod wheels;
mod wipers;
use geometry::{Kit, Model};
use wheels::wheel;
pub(super) use wipers::sweep_wipers;

type Finish = (usize, u32);
const INK: Finish = (0, 0x182027);
const RUBBER: Finish = (0, 0x18191a);
const STEEL: Finish = (1, 0xbac4cd);
const GRAPHITE: Finish = (1, 0x515661);
const GLASS: Finish = (2, 0x33495b);
const IVORY: Finish = (3, 0xeeeae0);
const RED: Finish = (3, 0xcd2024);
const GOLD: Finish = (3, 0xf6ad26);
const LIVERY: Finish = (7, 0xffffff);
fn signal(side: f32) -> Finish {
    (if side < 0. { 8 } else { 9 }, 0xff931a)
}
const BRAKE: Finish = (10, 0xff2111);
const REVERSE: Finish = (11, 0xd6e4ed);
const HEAD: Finish = (4, 0xe7f4ff);
const TAIL: Finish = (5, 0xff2311);
const AMBER: Finish = (6, 0xff931a);

const KINDS: [VehicleType; 7] = [Pickup, Bus, Semi, Tractor, Firetruck, Scooter, Motorcycle];
const SIDES: [f32; 2] = [-1., 1.];

// Wheel centers match the fenders. Third axle on tandem chassis trails
// the drive axle, which also sets the effective steering wheelbase.
struct Axle {
    z: f32,
    radius: f32,
    track: f32,
    width: f32,
}
const fn axle(z: f32, radius: f32, track: f32, width: f32) -> Axle {
    Axle {
        z,
        radius,
        track,
        width,
    }
}
/// Both halves use the same local coordinates at zero articulation. The
/// kingpin is above the tractor's drive axle; the two trailer axles steer
/// together about their midpoint.
#[derive(Component)]
pub(super) struct Trailer;
pub(super) const HITCH: f32 = 1.72;
const RIG: [Axle; 4] = [
    axle(-0.94, 0.427, 0.976, 0.274),
    axle(HITCH, 0.427, 0.976, 0.295),
    axle(5.34, 0.427, 0.976, 0.295),
    axle(6.31, 0.427, 0.976, 0.295),
];
pub(super) const BOGIE: f32 = (RIG[2].z + RIG[3].z) * 0.5;
pub(super) const TRACTOR_END: f32 = 2.263;
pub(super) const TRAILER_FRONT: f32 = 1.236;
const SADDLE_HEIGHT: f32 = 0.973;
const TRACTOR_AXLES: usize = 2;

fn axles(kind: VehicleType) -> &'static [Axle] {
    const VAN: [Axle; 2] = [
        axle(-1.18, 0.343, 0.794, 0.225),
        axle(1.19, 0.343, 0.794, 0.225),
    ];
    const BUS: [Axle; 2] = [
        axle(-0.79, 0.403, 0.961, 0.26),
        axle(4.16, 0.403, 0.961, 0.26),
    ];
    const ENGINE: [Axle; 3] = [
        axle(-0.95, 0.423, 0.975, 0.267),
        axle(3.43, 0.423, 0.975, 0.292),
        axle(4.42, 0.423, 0.975, 0.292),
    ];
    const FARM: [Axle; 2] = [
        axle(-1.116, 0.451, 0.818, 0.336),
        axle(0.971, 0.681, 0.884, 0.448),
    ];
    const MOTO: [Axle; 2] = [axle(-0.715, 0.300, 0., 0.128), axle(0.715, 0.315, 0., 0.17)];
    const STEP: [Axle; 2] = [
        axle(-0.655, 0.228, 0., 0.115),
        axle(0.655, 0.228, 0., 0.129),
    ];
    match kind {
        Pickup => &VAN,
        Bus => &BUS,
        Semi => &RIG,
        Firetruck => &ENGINE,
        Tractor => &FARM,
        Motorcycle => &MOTO,
        Scooter => &STEP,
        _ => unreachable!(),
    }
}
/// First axle on the trailer. Rigid vehicles have no axles after this index.
fn split(kind: VehicleType) -> usize {
    if kind == Semi {
        TRACTOR_AXLES
    } else {
        axles(kind).len()
    }
}

pub(super) fn wheelbase(kind: VehicleType) -> f32 {
    let [front, rear] = hubs(kind);
    rear.z - front.z
}

pub(super) fn hubs(kind: VehicleType) -> [Vec3; 2] {
    if kind.is_quarry() {
        return quarry::hubs(kind);
    }
    if kind == CamperVan {
        return camper::hubs();
    }
    if kind == Snowmobile {
        return [vec3(0.507, 0., -0.805), vec3(0., 0., 0.87)];
    }
    if kind == Speedboat {
        // Forward and aft stations for the tracking camera. Neither is
        // a road contact and the berth has no wheel stop.
        return [vec3(0., 0., -1.2), vec3(0., 0., 3.1)];
    }
    let pair = axles(kind);
    [0, 1].map(|i| vec3(pair[i].track, pair[i].radius, pair[i].z))
}

/// Additional rigid or pivoting axles, in the same frame used for rendering.
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::live) fn tandem(kind: VehicleType) -> impl Iterator<Item = (Vec3, f32)> {
    let extra = if matches!(kind, Firetruck | Semi) {
        &axles(kind)[2..]
    } else {
        &[]
    };
    extra
        .iter()
        .map(|a| (vec3(a.track, a.radius, a.z), a.width))
}

pub(super) fn bounds(kind: VehicleType) -> (f32, f32, f32) {
    match kind {
        CamperVan => camper::BOUNDS,
        HaulTruck | WheelLoader | Excavator | Bulldozer => quarry::bounds(kind),
        Snowmobile => (-1.543, 1.513, 1.185),
        Speedboat => super::marine::BOUNDS,
        Scooter => (-0.93, 0.99, 0.78),
        Motorcycle => (-1.03, 1.03, 0.84),
        Semi => (-1.98, 7.26, 2.71),
        Bus => (-1.98, 5.72, 2.71),
        Firetruck => (-1.98, 5.72, 2.71),
        Tractor => (-1.91, 1.81, 2.26),
        Pickup => (-1.97, 1.96, 2.14),
        _ => unreachable!(),
    }
}

// Fleet buses and courier scooters inherit their operator colour from the
// actual contract. Trim, glazing and running lights remain untinted.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Paints<'w, 's> {
    materials: ResMut<'w, Assets<StandardMaterial>>,
    liveries: Local<'s, HashMap<[u32; 3], Handle<StandardMaterial>>>,
}
impl Paints<'_, '_> {
    pub(super) fn company(&mut self, color: Color) -> Handle<StandardMaterial> {
        let c = color.to_srgba();
        let k = [c.red, c.green, c.blue].map(f32::to_bits);
        self.liveries
            .entry(k)
            .or_insert_with(|| self.materials.add(company_paint(color)))
            .clone()
    }
}
fn company_paint(color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: color,
        perceptual_roughness: 0.239,
        metallic: 0.284,
        clearcoat: 0.9,
        clearcoat_perceptual_roughness: 0.159,
        ..default()
    }
}

fn delivery_box() -> Kit {
    let mut k = Kit::default();
    k.panel(
        INK,
        vec3(0., 0.885, 0.712),
        vec3(0.398, 0.045, 0.457),
        0.037,
    );
    k.panel(
        LIVERY,
        vec3(0., 1.081, 0.73),
        vec3(0.477, 0.365, 0.442),
        0.045,
    );
    k.panel(
        IVORY,
        vec3(0., 1.196, 0.73),
        vec3(0.484, 0.043, 0.449),
        0.045,
    );
    k.panel(INK, vec3(0., 1.276, 0.73), vec3(0.494, 0.049, 0.459), 0.045);
    for side in SIDES {
        k.graphic(
            vec3(side * 0.24, 1.063, 0.736),
            Vec3::X * side,
            vec2(0.278, 0.134),
            [1536, 768, 512, 256],
        );
        k.face(
            RED,
            vec3(side * 0.132, 0.994, 0.953),
            vec3(0.092, 0.023, 0.008),
            0.007,
        );
        k.block(
            GRAPHITE,
            vec3(side * 0.139, 1.255, 0.505),
            vec3(0.065, 0.065, 0.015),
        );
    }
    k.block(STEEL, vec3(0., 1.221, 0.957), vec3(0.086, 0.112, 0.018));
    k.face(
        INK,
        vec3(0., 1.211, 0.968),
        vec3(0.055, 0.077, 0.011),
        0.012,
    );
    k.tube(STEEL, vec3(0., 1.194, 0.971), vec3(0., 1.194, 0.978), 0.011);
    k
}

struct Assembly {
    body: Model,
    door: Model,
    wheels: Vec<Model>,
    accessory: Model,
}

impl Assembly {
    fn new(kind: VehicleType, meshes: &mut Assets<Mesh>) -> Self {
        let mut body = coachwork(kind);
        let door = boarding::open_cab(&mut body, kind).bake(meshes);
        let body = body.bake(meshes);
        let wheels = axles(kind)
            .iter()
            .filter(|a| a.track > 0.)
            .map(|a| wheel(kind, a).bake(meshes))
            .collect();
        let accessory = match kind {
            Semi => heavy::trailer().bake(meshes),
            Firetruck => heavy::monitor().bake(meshes),
            Scooter => delivery_box().bake(meshes),
            _ => Vec::new(),
        };
        Self {
            body,
            door,
            wheels,
            accessory,
        }
    }
}

#[derive(Resource)]
pub(in crate::live) struct Parts {
    pub(super) plane: Handle<Mesh>,
    pub(super) contact: Handle<StandardMaterial>,
    finishes: [Handle<StandardMaterial>; 7],
    trim: Handle<StandardMaterial>,
    stock: [Handle<StandardMaterial>; 4],
    fascias: [Model; 4],
    sockets: [connector::Socket; 4],
    pin_samples: [Model; 7],
    pub(super) indicators: [Handle<StandardMaterial>; 4],
    wiper: Handle<Mesh>,
    fleet: HashMap<VehicleType, Assembly>,
}

impl FromWorld for Parts {
    fn from_world(world: &mut World) -> Self {
        let trim = world
            .resource::<AssetServer>()
            .load("kw://v2/art/vehicle-trim.png");
        let texture = world
            .resource::<AssetServer>()
            .load("kw://v2/art/contact.png");
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let plane = meshes.add(Plane3d::default().mesh().size(1., 1.));
        // Recording needs every vehicle ready on frame one. Browsers
        // only bake a family when it actually enters the simulation.
        let mut fleet = HashMap::new();
        if !cfg!(target_arch = "wasm32") {
            for kind in KINDS {
                fleet.insert(kind, Assembly::new(kind, &mut meshes));
            }
        }
        let fascias = fascia::prepare(&mut meshes);
        use kilowatt_tycoon::components::ConnectorStandard::*;
        let sockets =
            [Ccs1, J1772, Mcs, Nacs].map(|inlet| connector::Socket::new(&mut meshes, inlet));
        let pin_samples = connector::samples(&mut meshes);
        let wiper = wipers::blade().bake(&mut meshes).remove(0).0;
        let mut mats = world.resource_mut::<Assets<StandardMaterial>>();
        let blue = mats.add(company_paint(Color::srgb_u8(30, 79, 122)));
        let green = mats.add(company_paint(Color::srgb_u8(62, 130, 64)));
        let red = mats.add(company_paint(Color::srgb_u8(205, 32, 36)));
        let teal = mats.add(company_paint(Color::srgb_u8(0, 122, 130)));
        let finishes = [
            (0.677, 0.025, 0.0, [0.; 3]),
            (0.214, 0.696, 0.1, [0.; 3]),
            (0.074, 0.074, 0.33, [0.; 3]),
            (0.273, 0.327, 0.71, [0.; 3]),
            (0.16, 0.1, 0.1, [2.76, 3.15, 3.45]),
            (0.19, 0.14, 0.1, [3.42, 0.03, 0.009]),
            (0.2, 0.13, 0.3, [2.55, 0.63, 0.01]),
        ]
        .map(|(rough, metal, coat, [r, g, b])| {
            mats.add(StandardMaterial {
                perceptual_roughness: rough,
                metallic: metal,
                clearcoat: coat,
                clearcoat_perceptual_roughness: 0.215,
                emissive: LinearRgba::rgb(r, g, b),
                ..default()
            })
        });
        if let Some(mut glass) = mats.get_mut(&finishes[GLASS.0]) {
            glass.base_color = Color::srgba(0.67, 0.79, 0.83, 0.665);
            glass.reflectance = 0.74;
            glass.alpha_mode = AlphaMode::Blend;
        }
        Self {
            plane,
            contact: mats.add(StandardMaterial {
                base_color_texture: Some(texture),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            }),
            finishes,
            trim: mats.add(StandardMaterial {
                base_color_texture: Some(trim),
                alpha_mode: AlphaMode::Mask(0.21),
                perceptual_roughness: 0.364,
                metallic: 0.129,
                ..default()
            }),
            stock: [blue, green, red, teal],
            fascias,
            sockets,
            pin_samples,
            indicators: connector::indicators(&mut mats),
            wiper,
            fleet,
        }
    }
}
impl Parts {
    pub(super) fn shadow(
        &self,
        parent: &mut ChildSpawnerCommands,
        width: f32,
        length: f32,
        z: f32,
    ) {
        parent.spawn((
            Mesh3d(self.plane.clone()),
            MeshMaterial3d(self.contact.clone()),
            NotShadowCaster,
            vehicle::RoadMount(vec3(0., 0.022, z)),
            Transform::from_xyz(0., 0.022, z).with_scale(vec3(width, 1., length)),
        ));
    }
    fn draw(&self, p: &mut ChildSpawnerCommands, model: &Model, paint: &Handle<StandardMaterial>) {
        self.draw_with(p, model, paint, &self.finishes);
    }

    fn draw_with(
        &self,
        p: &mut ChildSpawnerCommands,
        model: &Model,
        paint: &Handle<StandardMaterial>,
        finishes: &[Handle<StandardMaterial>; 7],
    ) {
        for (mesh, slot) in model {
            let mut node = p.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(if *slot == LIVERY.0 {
                    paint.clone()
                } else if matches!(slot, 8 | 9) {
                    finishes[AMBER.0].clone()
                } else if *slot == BRAKE.0 {
                    finishes[TAIL.0].clone()
                } else if *slot == REVERSE.0 {
                    finishes[3].clone()
                } else if *slot == geometry::TRIM {
                    self.trim.clone()
                } else {
                    finishes[*slot].clone()
                }),
            ));
            use vehicle::Lens;
            match *slot {
                8 => {
                    node.insert(Lens::Indicator(-1));
                }
                9 => {
                    node.insert(Lens::Indicator(1));
                }
                10 => {
                    node.insert(Lens::Brake);
                }
                11 => {
                    node.insert(Lens::Reverse);
                }
                _ => {}
            }
            if *slot == GLASS.0 || *slot == geometry::TRIM {
                node.insert(NotShadowCaster);
            }
        }
    }
    pub(super) fn special(
        &mut self,
        meshes: &mut Assets<Mesh>,
        p: &mut ChildSpawnerCommands,
        kind: VehicleType,
        company: Option<Handle<StandardMaterial>>,
    ) {
        self.fleet
            .entry(kind)
            .or_insert_with(|| Assembly::new(kind, meshes));
        let m = &self.fleet[&kind];
        let (front, rear, w) = super::bounds(kind);
        let [blue, green, red, teal] = &self.stock;
        let paint = company.as_ref().unwrap_or(match kind {
            Bus | Scooter => teal,
            Tractor => green,
            Firetruck | Motorcycle => red,
            _ => blue,
        });
        self.draw(p, &m.body, paint);
        if !m.door.is_empty() {
            p.spawn((
                super::access::Motion::Door(kind),
                Transform::IDENTITY,
                Visibility::Inherited,
            ))
            .with_children(|leaf| self.draw(leaf, &m.door, paint));
        }
        if matches!(kind, Bus | Semi | Firetruck | Pickup) {
            wipers::Screen::new(kind).spawn(p, &self.wiper, &self.finishes[INK.0]);
        }
        if kind == Firetruck {
            p.spawn((
                super::FireMonitor,
                Visibility::Inherited,
                Transform::from_translation(super::FIRE_MONITOR),
            ))
            .with_children(|head| self.draw(head, &m.accessory, paint));
        }
        if kind == Scooter && company.is_some() {
            self.draw(p, &m.accessory, paint);
        }
        // Place the cast pools below the lamp clusters. Two-wheelers use
        // a single centreline light, other vehicles have a wide twin beam.
        let (low_beam, tail) = match kind {
            Motorcycle => (vec3(0., 0.848, front), vec3(0., 0.791, rear)),
            Scooter => (vec3(0., 1.02, front), vec3(0., 0.721, rear)),
            Pickup => (vec3(0.568, 0.786, front), vec3(0.789, 0.806, rear)),
            Tractor => (vec3(0.393, 1.105, front), vec3(0.829, 1.129, rear)),
            _ => (vec3(0.789, 0.764, front), vec3(0.839, 0.591, rear)),
        };
        self.wheels(p, kind, paint, 0..split(kind));
        Self::lamp_pair(p, low_beam, 2.6, Color::srgb_u8(223, 240, 255));
        let tail_lights = |p: &mut ChildSpawnerCommands| {
            Self::lamp_pair(p, tail, 1.52, Color::srgb_u8(255, 35, 12))
        };
        if kind == Semi {
            self.shadow(
                p,
                1.28 * w,
                1.43 * (TRACTOR_END - front),
                (TRACTOR_END + front) * 0.5,
            );
            p.spawn((Trailer, Transform::IDENTITY, Visibility::Inherited))
                .with_children(|trailer| {
                    self.draw(trailer, &m.accessory, paint);
                    self.wheels(trailer, kind, paint, split(kind)..RIG.len());
                    self.shadow(
                        trailer,
                        1.34 * w,
                        (rear - TRAILER_FRONT) * 1.45,
                        (rear + TRAILER_FRONT) * 0.5,
                    );
                    tail_lights(trailer);
                });
        } else {
            self.shadow(p, 1.43 * w, (rear - front) * 1.52, (rear + front) * 0.5);
            if matches!(kind, Bus | Firetruck) {
                self.shadow(p, 1.24 * w, 4.18, -0.286);
            }
            tail_lights(p);
        }
    }
    fn wheels(
        &self,
        p: &mut ChildSpawnerCommands,
        kind: VehicleType,
        paint: &Handle<StandardMaterial>,
        indices: std::ops::Range<usize>,
    ) {
        let m = &self.fleet[&kind];
        for i in indices {
            let axle = &axles(kind)[i];
            let radius = axle.radius;
            for sign in SIDES {
                let x = axle.track * sign;
                p.spawn((
                    Mesh3d(self.plane.clone()),
                    MeshMaterial3d(self.contact.clone()),
                    NotShadowCaster,
                    vehicle::RoadMount(vec3(x, 0.024, axle.z)),
                    Transform::from_xyz(x, 0.024, axle.z).with_scale(vec3(
                        axle.width * 3.,
                        1.,
                        radius * 2.45,
                    )),
                ));
                let Some(model) = m.wheels.get(i) else { break };
                p.spawn((
                    vehicle::Wheel {
                        front: axle.z < 0.,
                        radius,
                    },
                    vehicle::RoadMount(vec3(x, radius, axle.z)),
                    Transform::from_xyz(x, radius, axle.z),
                    Visibility::Inherited,
                ))
                .with_children(|hub| self.draw(hub, model, paint));
            }
        }
    }
    fn lamp_pair(p: &mut ChildSpawnerCommands, anchor: Vec3, range: f32, color: Color) {
        for side in SIDES {
            let aim = anchor.z.signum();
            let origin = vec3(side * anchor.x, anchor.y, anchor.z + aim * 0.084);
            p.spawn((
                vehicle::AutoLight,
                SpotLight {
                    color,
                    intensity: 0.,
                    range,
                    radius: 0.14,
                    inner_angle: 0.3,
                    outer_angle: 0.92,
                    ..default()
                },
                Transform::from_translation(origin).looking_to(vec3(0., -0.92, aim), Vec3::Y),
            ));
            if anchor.x == 0. {
                break;
            }
        }
    }
}

fn coachwork(kind: VehicleType) -> Kit {
    let mut k = Kit::default();
    match kind {
        Scooter => powertrain::scooter(&mut k),
        Motorcycle => powertrain::street(&mut k),
        Pickup => pickup(&mut k),
        Tractor => tractor(&mut k),
        Bus | Semi | Firetruck => truck(&mut k, kind),
        _ => unreachable!(),
    }
    k
}

/// Parked coachwork in physical metres. Include the actual closing
/// panels, wheel assemblies, running boards and unarticulated trailer.
#[cfg(test)]
pub(super) fn check_panels(kind: VehicleType, variant: Option<u32>, out: &mut Vec<[Vec3; 3]>) {
    if kind.is_quarry() {
        return quarry::check_panels(kind, out);
    }
    if kind == CamperVan {
        return camper::check_panels(out);
    }
    if kind == Speedboat {
        return super::marine::panels(out);
    }
    if kind == Snowmobile {
        return sled::panels(out);
    }
    if let Some(v) = variant {
        let (i, scale) = vehicle::assembly(v);
        out.extend(
            fascia::car(i)
                .triangles()
                .map(|tri| tri.map(|p| p * (scale * super::CAR_SCALE))),
        );
        return;
    }
    let mut body = coachwork(kind);
    let door = boarding::open_cab(&mut body, kind);
    out.extend(body.triangles());
    out.extend(door.triangles());
    if kind == Semi {
        out.extend(heavy::trailer().triangles());
    }
    if kind == Scooter {
        out.extend(delivery_box().triangles());
    }
    for axle in axles(kind).iter().filter(|a| a.track > 0.) {
        let hub = wheel(kind, axle);
        for sign in SIDES {
            let center = vec3(sign * axle.track, axle.radius, axle.z);
            out.extend(hub.triangles().map(|tri| tri.map(|p| p + center)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_vehicle_can_be_built_without_the_rest_of_the_fleet() {
        for kind in KINDS {
            let mut meshes = Assets::<Mesh>::default();
            let vehicle = Assembly::new(kind, &mut meshes);
            assert!(!vehicle.body.is_empty(), "{kind:?}");
            let pairs = axles(kind).iter().filter(|a| a.track > 0.).count();
            assert_eq!(vehicle.wheels.len(), pairs, "{kind:?}");
            assert!(vehicle.wheels.iter().all(|wheel| !wheel.is_empty()));
            assert_eq!(
                !vehicle.accessory.is_empty(),
                matches!(kind, Semi | Firetruck | Scooter),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn specialty_bodies_fit_their_reserved_cells() {
        for kind in KINDS {
            let tail = f32::from(kind.footprint_length_tiles()) * 4. - 2.;
            coachwork(kind).check(tail);
            assert!(wheelbase(kind) > 1.);
            for a in axles(kind) {
                assert!(a.z - a.radius >= -2. && a.z + a.radius <= tail);
            }
        }
    }
}
