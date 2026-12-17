//! Dirtworks' vehicle library. A single set of parts serves driven, working
//! and staged machines. All hard points are in metres in the leading cell's
//! frame, nose towards -Z. Only load this geometry when entering the quarry.
use super::super::{
    DriverSeat,
    access::{self, Doorway},
};
use super::*;
use kilowatt_tycoon::resources::{MultiSiteManager, SiteArchetype};

mod cab;
pub(in crate::live) use cab::spec as ladder;
mod crawler;
mod earth;
mod loader;
mod markings;
mod motion;
mod rubber;
pub(in crate::live) use rubber::stud;
mod truck;
pub(in crate::live) use motion::{Action, Run};

const PAINT: Finish = (3, 0xf9a41e);
const SHADE: Finish = (3, 0xc8730f);
const LIP: Finish = (3, 0xffce59);
const HYDRO: Finish = (0, 0x22272b);
const FRAME: Finish = (1, 0x353c41);
const PLATE: Finish = (1, 0x707578);
const CHROME: Finish = (1, 0xe4e5e3);
const BLUE: Finish = (3, 0x27c7cb);
const DUST: Finish = (0, 0x906048);

pub(in crate::live) fn bounds(kind: VehicleType) -> (f32, f32, f32) {
    match kind {
        HaulTruck => (-1.99, 7.95, 3.96),
        WheelLoader => (-1.97, 6.72, 3.47),
        Excavator => (-1.98, 7.25, 3.48),
        Bulldozer => (-1.99, 6.36, 3.90),
        _ => unreachable!("not a quarry machine"),
    }
}

/// Tyre centres or front and rear track idlers. Rear duals on the hauler
/// share one hub per side. The inside tyres travel on the same shaft.
pub(in crate::live) fn hubs(kind: VehicleType) -> [Vec3; 2] {
    let (gauge, radius, z) = match kind {
        HaulTruck => (1.534, 1.102, [0.12, 5.66]),
        WheelLoader => (1.208, 0.882, [1.02, 5.23]),
        Excavator => (1.212, 0.491, [1.89, 6.01]),
        Bulldozer => (1.169, 0.551, [0.32, 4.79]),
        _ => unreachable!(),
    };
    z.map(|z| vec3(gauge, radius, z))
}

/// Painted service face. The CCS housing stands proud of this datum.
pub(in crate::live) fn port(kind: VehicleType) -> Vec3 {
    match kind {
        HaulTruck => vec3(-1.765, 1.162, 1.786),
        WheelLoader => vec3(-1.425, 1.123, 2.287),
        Excavator => vec3(-1.587, 1.211, 1.405),
        // Above the outer edge of the push arm. A recessed socket here
        // puts the rescuer's stance between the arm and the track.
        Bulldozer => vec3(-1.844, 1.362, 0.79),
        _ => unreachable!(),
    }
}

#[derive(Default)]
struct Geometry {
    undercarriage: Kit,
    house: Kit,
    door: Kit,
    moving: Vec<(Part, Kit)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pin {
    Frame,
    House,
    Lift,
    Stick,
    Bucket,
}

#[derive(Clone, Copy, Component)]
enum Part {
    Rigid(Pin),
    Load,
    Ram {
        toe: (Pin, Vec3),
        clevis: (Pin, Vec3),
        rod: bool,
    },
    Roller {
        at: Vec3,
        steer: bool,
    },
    Track(Run),
}

impl Geometry {
    fn build(kind: VehicleType) -> Self {
        let mut g = Geometry::default();
        match kind {
            HaulTruck => truck::build(&mut g),
            WheelLoader => loader::build(&mut g),
            Excavator | Bulldozer => crawler::build(&mut g, kind),
            _ => unreachable!(),
        }
        cab::fit(&mut g, kind);
        g.moving.push((
            Part::Rigid(Pin::Frame),
            std::mem::take(&mut g.undercarriage),
        ));
        g.moving
            .push((Part::Rigid(Pin::House), std::mem::take(&mut g.house)));
        g
    }

    fn ram(&mut self, a: (Pin, Vec3), b: (Pin, Vec3), r: f32) {
        for rod in [false, true] {
            let mut k = Kit::default();
            let steel = if rod { CHROME } else { SHADE };
            let width = if rod { r * 0.598 } else { r };
            k.tube(steel, Vec3::ZERO, Vec3::Y, width);
            k.tube(
                if rod { FRAME } else { PAINT },
                Vec3::Y * 0.06,
                Vec3::Y * 0.12,
                width * 1.10,
            );
            if !rod {
                k.tube(FRAME, Vec3::Y * 0.915, Vec3::Y * 0.986, r * 1.064);
                k.tube(PLATE, Vec3::Y * 0.865, Vec3::Y * 0.91, r * 1.029);
            }
            self.moving.push((
                Part::Ram {
                    toe: a,
                    clevis: b,
                    rod,
                },
                k,
            ));
        }
    }
}

/// Surface supports and swing limits are tested against the same individual
/// triangles as the rendered assembly, including its closed cab door.
#[cfg(test)]
pub(super) fn check_panels(kind: VehicleType, out: &mut Vec<[Vec3; 3]>) {
    let g = Geometry::build(kind);
    let pose = Action::new(kind);
    out.extend(g.door.triangles());
    for (joint, kit) in g.moving {
        let t = pose.at(joint);
        out.extend(
            kit.triangles()
                .map(|face| face.map(|p| t.transform_point(p))),
        );
    }
}

pub(in crate::live) fn seat(kind: VehicleType) -> DriverSeat {
    cab::spec(kind).seat()
}
pub(in crate::live) fn door(kind: VehicleType) -> Doorway {
    cab::spec(kind).door()
}

struct Rig {
    parts: Vec<(Part, Model)>,
    door: Model,
}

#[derive(Resource, Default)]
pub(in crate::live) struct Library {
    rigs: HashMap<VehicleType, Rig>,
    finishes: [Handle<StandardMaterial>; 7],
    clay: Handle<StandardMaterial>,
}

pub(in crate::live::traffic) fn install(app: &mut App) {
    app.init_resource::<Library>()
        .add_systems(Update, prepare)
        .add_systems(
            PostUpdate,
            motion::perform.before(TransformSystems::Propagate),
        );
}

fn prepare(
    sites: Res<MultiSiteManager>,
    mut library: ResMut<Library>,
    mut meshes: ResMut<Assets<Mesh>>,
    parts: Res<Parts>,
    server: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !library.rigs.is_empty()
        || !sites
            .active_site()
            .is_some_and(|s| s.archetype == SiteArchetype::Dirtworks)
    {
        return;
    }
    use crate::live::scenery::masonry;
    use geometry::Exposure;
    library.finishes = parts.finishes.clone();
    let mill = masonry(&server, "mill");
    for (slot, roughness, metallic, coat) in [
        (0, 0.794, 0.02, 0.),
        (1, 0.353, 0.733, 0.079),
        (3, 0.389, 0.259, 0.423),
    ] {
        library.finishes[slot] = materials.add(StandardMaterial {
            perceptual_roughness: roughness,
            metallic,
            clearcoat: coat,
            clearcoat_perceptual_roughness: 0.28,
            ..mill.clone()
        });
    }
    library.clay = materials.add(StandardMaterial {
        perceptual_roughness: 0.941,
        reflectance: 0.19,
        ..masonry(&server, "quarry")
    });
    for kind in VehicleType::QUARRY_FLEET {
        let geometry = Geometry::build(kind);
        let rig = Rig {
            parts: geometry
                .moving
                .into_iter()
                .map(|(link, kit)| {
                    let wear = match link {
                        Part::Load => Exposure::Stone,
                        Part::Roller { at, .. } => Exposure::Tyre(at.y),
                        Part::Track(_) => Exposure::Crawler,
                        _ => Exposure::Body,
                    };
                    (link, kit.weather(wear).bake(&mut meshes))
                })
                .collect(),
            door: geometry.door.weather(Exposure::Body).bake(&mut meshes),
        };
        library.rigs.insert(kind, rig);
    }
}

impl Library {
    pub(in crate::live) fn ready(&self) -> bool {
        !self.rigs.is_empty()
    }

    pub(in crate::live) fn spawn(
        &self,
        parent: &mut ChildSpawnerCommands,
        parts: &Parts,
        kind: VehicleType,
        traffic: bool,
    ) {
        let rig = &self.rigs[&kind];

        let idle = Action::new(kind);
        let (front, rear, width) = bounds(kind);
        parts.shadow(
            parent,
            width * 1.47,
            (rear - front) * 1.28,
            (rear + front) * 0.5,
        );
        for (part, group) in &rig.parts {
            let mut node = parent.spawn((idle.at(*part), Visibility::Inherited));
            if traffic {
                match *part {
                    Part::Load if kind == Excavator => {
                        node.insert(Visibility::Hidden);
                    }
                    Part::Roller { at, steer } => {
                        node.insert((
                            vehicle::Wheel {
                                front: steer,
                                radius: at.y,
                            },
                            vehicle::RoadMount(at),
                        ));
                    }
                    Part::Track(track) => {
                        node.insert(track);
                    }
                    _ => {}
                }
            } else {
                node.insert(*part);
            }
            node.with_children(|p| parts.draw_with(p, group, &self.clay, &self.finishes));
        }
        let mut entry = parent.spawn((Transform::IDENTITY, Visibility::Inherited));
        if traffic {
            entry.insert(access::Motion::Door(kind));
        } else {
            entry.insert(Part::Rigid(Pin::House));
        }
        entry.with_children(|p| parts.draw_with(p, &rig.door, &self.clay, &self.finishes));
        if traffic {
            Parts::lamp_pair(
                parent,
                vec3(1.08, 1.76, front),
                3.15,
                Color::srgb_u8(245, 245, 234),
            );
            Parts::lamp_pair(
                parent,
                vec3(1.02, 1.83, rear),
                1.62,
                Color::srgb_u8(255, 48, 12),
            );
        } else {
            parts.access(
                parent,
                kind,
                None,
                if kind == HaulTruck {
                    kilowatt_tycoon::components::ConnectorStandard::Mcs
                } else {
                    kilowatt_tycoon::components::ConnectorStandard::Ccs1
                },
            );
        }
    }
}
