//! One transparent mesh for the short tyre wakes in the whole lot.
//! Store points in metres. Moving the camera cannot draw a trail.
use super::{Footprint, Layer};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use kilowatt_tycoon::components::{Driver, DriverMood, VehicleType};
use std::collections::{HashMap, VecDeque};

const LIFETIME: f32 = 0.8;
const LIMIT: usize = 32;
const REACH: f32 = 4.2;

struct Point {
    at: f32,
    middle: Vec3,
    across: Vec3,
    reversing: bool,
}

struct Track {
    seen: bool,
    vehicle: VehicleType,
    mood: DriverMood,
    color: Color,
    last: Vec3,
    points: VecDeque<Point>,
}

#[derive(Default)]
pub(super) struct Trails {
    tracks: HashMap<Entity, Track>,
    surface: Option<(Entity, Handle<Mesh>)>,
}

impl Trails {
    pub(super) fn begin(&mut self) {
        for track in self.tracks.values_mut() {
            track.seen = false;
        }
    }

    pub(super) fn track(
        &mut self,
        id: Entity,
        at: f32,
        body: Footprint,
        tail: Footprint,
        driver: &Driver,
        color: Color,
    ) {
        let mood = driver.mood;
        let vehicle = driver.vehicle_type;
        let center = body.center;
        let track = self.tracks.entry(id).or_insert_with(|| Track {
            seen: true,
            vehicle,
            mood,
            color,
            last: center,
            points: VecDeque::new(),
        });
        track.seen = true;
        track.points.retain(|point| at - point.at < LIFETIME);
        let delta = center - track.last;
        let distance = delta.length();
        if track.mood != mood || track.vehicle != vehicle || distance > 3. {
            // No streak through a resync, a new mood or a repositioned car.
            track.points.clear();
            track.vehicle = vehicle;
            track.mood = mood;
            track.color = color;
            track.last = center;
            return;
        }
        // Sampling by path length keeps the same reach at 30 and 144 Hz.
        if distance < REACH / (LIMIT - 1) as f32 {
            return;
        }
        track.last = center;
        // The trailing edge swaps ends when backing out. Don't connect
        // the two bumpers through the cabin when the driver changes gear.
        let reversing = delta.dot(body.rotation * Vec3::Z) > 0.;
        let end = if reversing { body } else { tail };
        let offset = end.size.y * 0.5 - 0.18;
        let z = if reversing { -offset } else { offset };
        let point = Point {
            at,
            reversing,
            middle: end.center + end.rotation * Vec3::Z * z - Vec3::Y * 0.011,
            across: end.rotation * Vec3::X * end.size.x * 0.5,
        };
        if let Some(last) = track.points.back()
            && (last.reversing != reversing || last.middle.distance(point.middle) > 2.5)
        {
            track.points.clear();
        }
        if track.points.len() == LIMIT {
            track.points.pop_front();
        }
        track.points.push_back(point);
    }

    fn hide(&mut self, commands: &mut Commands) {
        if let Some((entity, _)) = self.surface.take() {
            commands.entity(entity).try_despawn();
        }
    }

    pub(super) fn clear(&mut self, commands: &mut Commands) {
        self.tracks.clear();
        self.hide(commands);
    }

    pub(super) fn finish(&mut self, at: f32, layer: &mut Layer) {
        self.tracks.retain(|_, track| track.seen);
        let mut strip = Ribbon::default();
        for track in self.tracks.values() {
            strip.append(track, at);
        }
        if strip.indices.is_empty() {
            self.hide(layer.commands);
            return;
        }
        if let Some((_, mesh)) = &self.surface
            && let Some(mut surface) = layer.meshes.get_mut(mesh)
        {
            *surface = strip.mesh();
        } else {
            self.hide(layer.commands);
            let mesh = layer.meshes.add(strip.mesh());
            let material = layer.mats.add(StandardMaterial {
                unlit: true,
                cull_mode: None,
                alpha_mode: AlphaMode::Blend,
                ..default()
            });
            let entity = layer
                .commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material),
                    NoFrustumCulling,
                    NotShadowCaster,
                    Pickable::IGNORE,
                ))
                .id();
            self.surface = Some((entity, mesh));
        }
    }
}

#[derive(Default)]
struct Ribbon {
    vertices: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Ribbon {
    fn append(&mut self, track: &Track, at: f32) {
        let color = track.color.to_linear();
        let mut distance = 0.;
        let mut last = None;
        // Follow the rear tyre or centre belt of a bike or snowmobile.
        // Other vehicles have two tracks. All fade by time and distance.
        use VehicleType::*;
        let single = matches!(track.vehicle, Scooter | Motorcycle | Snowmobile);
        let row: &[(f32, f32)] = if single {
            &[
                (-0.65, 0.),
                (-0.25, 0.52),
                (0., 1.),
                (0.25, 0.52),
                (0.65, 0.),
            ]
        } else {
            &[
                (-1.04, 0.),
                (-0.84, 0.5),
                (-0.73, 1.),
                (-0.62, 0.5),
                (-0.16, 0.025),
                (0.16, 0.025),
                (0.62, 0.5),
                (0.73, 1.),
                (0.84, 0.5),
                (1.04, 0.),
            ]
        };
        for sample in track.points.iter().rev() {
            if let Some(p) = last {
                distance += sample.middle.distance(p);
            }
            let strength = (1. - ((at - sample.at) / LIFETIME).max(distance / REACH)).max(0.);
            let start = self.vertices.len() as u32;
            for (i, &(side, alpha)) in row.iter().enumerate() {
                let x = if single { 0. } else { 0.73 * side.signum() };
                let pos = sample.middle + sample.across * (x + (side - x) * strength);
                let c = if alpha == 1. {
                    color.mix(&LinearRgba::WHITE, 0.18)
                } else {
                    color
                };
                self.vertices.push(pos.to_array());
                self.colors
                    .push([c.red, c.green, c.blue, alpha * 0.44 * strength]);
                if last.is_some() && i != 0 {
                    let b = start + i as u32;
                    let a = b - row.len() as u32;
                    self.indices.extend([a - 1, a, b, b, b - 1, a - 1]);
                }
            }
            last = Some(sample.middle);
            if strength <= 0. {
                break;
            }
        }
    }

    fn mesh(self) -> Mesh {
        let len = self.vertices.len();
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.vertices)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; len])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0., 0.]; len])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(trails: &mut Trails, at: f32, z: f32, mood: DriverMood) -> usize {
        let pose = Transform::from_xyz(0., 0., z);
        let (body, _) = Footprint::body(VehicleType::Sedan, &pose, default());
        let id = Entity::PLACEHOLDER;
        let driver = Driver {
            mood,
            vehicle_type: VehicleType::Sedan,
            ..default()
        };
        trails.track(id, at, body, body, &driver, Color::WHITE);
        trails.tracks[&id].points.len()
    }

    #[test]
    fn stop_reverse_changes_of_mood_and_resync_do_not_leave_streaks() {
        use DriverMood::*;
        let mut trails = Trails::default();
        assert_eq!(step(&mut trails, 0., 0., Happy), 0);
        assert_eq!(step(&mut trails, 0.1, 0., Happy), 0);
        assert_eq!(step(&mut trails, 0.2, -1., Happy), 1);
        assert_eq!(step(&mut trails, 0.3, -2., Happy), 2);
        assert_eq!(step(&mut trails, 0.4, -1.5, Happy), 1);
        assert_eq!(step(&mut trails, 0.5, -1., Angry), 0);
        assert_eq!(step(&mut trails, 0.6, 0., Angry), 1);
        assert_eq!(step(&mut trails, 0.7, 10., Angry), 0);
        assert_eq!(step(&mut trails, 0.8, 11., Angry), 1);
        assert_eq!(step(&mut trails, 1.7, 11., Angry), 0);
    }

    #[test]
    fn small_vehicles_leave_one_centred_wake_and_clear_it_in_reverse() {
        for kind in [
            VehicleType::Scooter,
            VehicleType::Motorcycle,
            VehicleType::Snowmobile,
        ] {
            let mut trails = Trails::default();
            let id = Entity::PLACEHOLDER;
            let driver = Driver {
                vehicle_type: kind,
                mood: DriverMood::Happy,
                ..default()
            };
            let sample = |trails: &mut Trails, t, z| {
                let (body, _) = Footprint::body(kind, &Transform::from_xyz(0., 0., z), default());
                trails.track(id, t, body, body, &driver, Color::WHITE);
            };
            sample(&mut trails, 0., 0.);
            sample(&mut trails, 0.1, -0.3);
            sample(&mut trails, 0.2, -0.6);
            let mut mesh = Ribbon::default();
            mesh.append(&trails.tracks[&id], 0.2);
            let peak = mesh.colors.iter().position(|c| c[3] > 0.4).unwrap();
            assert!(mesh.vertices[peak][0].abs() < 0.001);
            sample(&mut trails, 0.3, -0.3);
            assert_eq!(trails.tracks[&id].points.len(), 1);
        }
    }

    #[test]
    fn one_bounded_ribbon_fades_with_distance_at_different_refresh_rates() {
        for fps in [30, 60, 144] {
            let mut trails = Trails::default();
            for frame in 0..=fps {
                let t = frame as f32 / fps as f32;
                assert!(step(&mut trails, t, -9. * t, DriverMood::Happy) <= LIMIT);
            }
            let mut ribbon = Ribbon::default();
            ribbon.append(&trails.tracks[&Entity::PLACEHOLDER], 1.);
            assert!(!ribbon.indices.is_empty());
            assert!(
                ribbon
                    .indices
                    .iter()
                    .all(|&i| (i as usize) < ribbon.vertices.len())
            );
            let span =
                (ribbon.vertices.first().unwrap()[2] - ribbon.vertices.last().unwrap()[2]).abs();
            assert!((REACH - 0.2..=REACH + 0.4).contains(&span));
            assert!(ribbon.colors.iter().all(|c| (0. ..=0.45).contains(&c[3])));
        }
    }
}
