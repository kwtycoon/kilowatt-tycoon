//! A high-roof electric touring conversion. The origin is the centre of
//! the leading bay, with the rear half extending into the following bay.
//! The shell, glass and driver door are split once and instanced together.
use super::{
    cab::{SATIN, SEAL, VINYL},
    *,
};
use crate::live::traffic::{
    DriverSeat,
    access::{Doorway, Motion},
};

#[path = "camper/coach.rs"]
mod coach;
#[path = "camper/interior.rs"]
mod interior;
#[path = "camper/touring.rs"]
mod touring;

pub(in crate::live) const BOUNDS: (f32, f32, f32) = (-1.85, 4.15, 2.34);
const AXLES: [Axle; 2] = [
    axle(-0.97, 0.368, 0.88, 0.235),
    axle(2.70, 0.368, 0.88, 0.235),
];
const PIVOT: f32 = -0.513;
const LATCH: f32 = 0.518;
const SILL: f32 = 0.491;
const WAIST: f32 = 1.236;
const EAVE: f32 = 2.114;
const PAINT_X: f32 = 1.016;
const MARINE: Finish = (3, 0x182f39);
const COPPER: Finish = (1, 0xe7aa66);
const PORCELAIN: Finish = (3, 0xf4eee0);

pub(in crate::live) fn hubs() -> [Vec3; 2] {
    AXLES.each_ref().map(|a| vec3(a.track, a.radius, a.z))
}

pub(in crate::live) fn inlet() -> Transform {
    Transform::from_xyz(-PAINT_X - 0.045, 0.91, -1.44)
        .with_rotation(Quat::from_rotation_y(-PI * 0.5))
}

pub(in crate::live) fn driver_seat() -> DriverSeat {
    let hip = vec3(-0.493, 0.924, 0.073);
    let hub = vec3(hip.x, 1.277, -0.424);
    DriverSeat {
        hip,
        grips: SIDES.map(|s| hub + Vec3::X * (0.178 * s)),
        foot: SIDES.map(|s| vec3(hip.x + s * 0.109, SILL, -0.475)),
        head_max: 2.135,
    }
}

pub(in crate::live) fn door() -> Doorway {
    Doorway {
        seat: driver_seat().hip,
        sill: vec3(-0.911, SILL, -0.076),
        step: Some(vec3(-1.054, 0.285, -0.076)),
        // Step aft of the B pillar before drawing the tall door closed.
        ground: vec3(-1.47, 0., 0.74),
        handle: vec3(-1.031, 1.133, 0.33),
        grab: vec3(-0.951, 1.293, 0.533),
        hinged: true,
        pivot: vec3(-1., 0., PIVOT),
        angle: -1.085,
        slide: Vec3::ZERO,
    }
}

#[derive(Resource)]
pub(in crate::live) struct Library {
    body: Model,
    door: Model,
    tyres: Model,
    paints: [Handle<StandardMaterial>; 4],
    finishes: [Handle<StandardMaterial>; 7],
    trim: Handle<StandardMaterial>,
    shadow: (Handle<Mesh>, Handle<StandardMaterial>),
    wiper: Handle<Mesh>,
}

fn body() -> (Kit, Kit) {
    let mut k = Kit::default();
    let mut leaf = Kit::default();
    coach::shell(&mut k, &mut leaf);
    interior::cabin(&mut k);
    touring::conversion(&mut k);
    (k, leaf)
}

impl FromWorld for Library {
    fn from_world(world: &mut World) -> Self {
        let (shell, leaf) = body();
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let body = shell.bake(&mut meshes);
        let door = leaf.bake(&mut meshes);
        // The same road alloy and tyre profile at all four corners.
        let tyres = wheel(Pickup, &AXLES[0]).bake(&mut meshes);
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let paints = [[34, 113, 123], [59, 104, 142], [154, 73, 46], [95, 118, 86]]
            .map(|[r, g, b]| materials.add(company_paint(Color::srgb_u8(r, g, b))));
        let source = world.resource::<Parts>();
        Self {
            body,
            door,
            tyres,
            paints,
            finishes: source.finishes.clone(),
            trim: source.trim.clone(),
            shadow: (source.plane.clone(), source.contact.clone()),
            wiper: source.wiper.clone(),
        }
    }
}

impl Library {
    pub(in crate::live) fn spawn(&self, parent: &mut ChildSpawnerCommands, id: Entity) {
        let paint = &self.paints[id.index_u32() as usize % self.paints.len()];
        let draw = |p: &mut ChildSpawnerCommands, model: &Model| {
            for (mesh, slot) in model {
                let material = match *slot {
                    geometry::TRIM => &self.trim,
                    7 => paint,
                    8 | 9 => &self.finishes[AMBER.0],
                    10 => &self.finishes[TAIL.0],
                    11 => &self.finishes[IVORY.0],
                    i => &self.finishes[i],
                };
                let mut part = p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
                use vehicle::Lens;
                match *slot {
                    8 => {
                        part.insert(Lens::Indicator(-1));
                    }
                    9 => {
                        part.insert(Lens::Indicator(1));
                    }
                    10 => {
                        part.insert(Lens::Brake);
                    }
                    11 => {
                        part.insert(Lens::Reverse);
                    }
                    geometry::TRIM | 2 => {
                        part.insert(NotShadowCaster);
                    }
                    _ => {}
                }
            }
        };
        draw(parent, &self.body);
        parent
            .spawn((
                Motion::Door(CamperVan),
                Transform::IDENTITY,
                Visibility::Inherited,
            ))
            .with_children(|pivot| draw(pivot, &self.door));
        let patch = |p: &mut ChildSpawnerCommands, position: Vec3, width: f32, length: f32| {
            p.spawn((
                Mesh3d(self.shadow.0.clone()),
                MeshMaterial3d(self.shadow.1.clone()),
                vehicle::RoadMount(position),
                Transform::from_translation(position).with_scale(vec3(width, 1., length)),
                NotShadowCaster,
            ));
        };
        patch(parent, vec3(0., 0.022, 1.15), 2.89, 8.1);
        for hub in hubs() {
            for x in [-hub.x, hub.x] {
                let point = hub.with_x(x);
                patch(parent, point.with_y(0.024), 0.706, 0.92);
                parent
                    .spawn((
                        vehicle::Wheel {
                            front: hub.z < 0.,
                            radius: hub.y,
                        },
                        vehicle::RoadMount(point),
                        Transform::from_translation(point),
                        Visibility::Inherited,
                    ))
                    .with_children(|axle| draw(axle, &self.tyres));
            }
        }
        Parts::lamp_pair(
            parent,
            vec3(0.664, 0.867, -1.784),
            2.61,
            Color::srgb_u8(228, 240, 255),
        );
        Parts::lamp_pair(
            parent,
            vec3(0.896, 1.04, 4.052),
            1.51,
            Color::srgb_u8(255, 31, 12),
        );
        wipers::Screen::new(CamperVan).spawn(parent, &self.wiper, &self.finishes[INK.0]);
    }
}

#[cfg(test)]
pub(super) fn check_panels(out: &mut Vec<[Vec3; 3]>) {
    let (shell, door) = body();
    out.extend(shell.triangles());
    out.extend(door.triangles());
    let rim = wheel(Pickup, &AXLES[0]);
    for hub in hubs() {
        for x in [-hub.x, hub.x] {
            out.extend(rim.triangles().map(|a| a.map(|p| p + hub.with_x(x))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_and_open_van_fit_the_marked_lane() {
        let (shell, leaf) = body();
        let (front, tail, width) = BOUNDS;
        for part in [&shell, &leaf] {
            part.check_bounds(front - 0.0001, tail + 0.0001);
            for p in part.vertices() {
                assert!(
                    p.x.abs() <= width * 0.5 && p.y <= 2.83,
                    "outside touring envelope {p:?}"
                );
            }
        }
        let entry = door();
        assert_eq!(entry.seat, driver_seat().hip);
        assert!(leaf.vertices().any(|p| p.distance(entry.handle) < 0.091));
        for n in 0..=20 {
            let pose = entry.motion(n as f32 / 20.);
            for p in leaf.vertices() {
                let world = pose.transform_point(p);
                assert!(
                    world.x > -1.97 && world.z > -0.66,
                    "door sweep at {world:?}"
                );
                assert!(
                    world.xz().distance(entry.ground.xz()) > 0.24,
                    "door sweeps through the standing driver at {world:?}"
                );
            }
        }
    }

    #[test]
    fn parked_port_has_a_solid_back_and_a_clear_approach() {
        use crate::live::traffic::geometry::Panels;
        let panels = Panels::new(CamperVan, None);
        let socket = inlet();
        for z in [-0.067, 0., 0.067] {
            for y in [-0.099, -0.035, 0.051] {
                let p = socket.translation + vec3(0., y, z);
                assert!(
                    panels.hits(p + Vec3::X * 0.038, p + Vec3::X * 0.051, 0.001),
                    "unsupported seal at {p:?}"
                );
                assert!(
                    !panels.hits(p - Vec3::X * 0.508, p, 0.018),
                    "blocked inlet at {p:?}"
                );
            }
        }
        for point in [door().step.unwrap(), door().sill] {
            assert!(panels.hits(point - Vec3::Y * 0.023, point + Vec3::Y * 0.013, 0.002));
        }
    }
}
