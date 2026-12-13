//! The vehicle that owns the route also owns the blink phase and brake
//! hold. A detached trailer therefore repeats the signals of its tractor.
use super::*;
use vehicle::Lens;

#[derive(Component, Default)]
pub(super) struct Signals {
    turn: i8,
    since: f32,
    finish: f32,
    brake_until: f32,
    speed: f32,
    reversing: bool,
    previous: Option<(Vec3, f32)>,
}

// Look through the next tile so the driver signals before steering. Grid
// north maps to -Z, with the left side of the authored cab at local -X.
fn upcoming(start: UVec3, next: Option<UVec3>, path: &[UVec3]) -> i8 {
    let mut tile = start;
    let mut last = IVec2::ZERO;
    let mut steps = 0;
    for p in next.into_iter().chain(path.iter().copied()) {
        if tile == p {
            continue;
        }
        let axis = p.xy().as_ivec2() - tile.xy().as_ivec2();
        if last != IVec2::ZERO && axis != last {
            return (last.y * axis.x - last.x * axis.y).signum() as i8;
        }
        steps += 1;
        if steps >= 3 {
            break;
        }
        tile = p;
        last = axis;
    }
    0
}

impl Signals {
    // The projection can change gear part way through a route cell. Read
    // actual signed motion so a backing car keeps its white lamps through
    // a pause, and the brake comes on as it rolls up to its wheel stop.
    fn rolling(&mut self, pose: &Transform, time: f32, initial_speed: f32, turn: i8) {
        let mut speed = initial_speed;
        if let Some((before, previous_time)) = self.previous {
            let elapsed = time - previous_time;
            if elapsed <= 0. {
                return;
            }
            let movement = pose.translation - before;
            let distance = movement.dot(*pose.forward());
            if distance.abs() > 0.0001 {
                self.reversing = distance < 0.;
            }
            speed = movement.length() / elapsed;
        }
        self.previous = Some((pose.translation, time));
        self.update(time, speed, turn);
    }

    fn update(&mut self, time: f32, speed: f32, turn: i8) {
        if speed + 0.2 < self.speed || speed < 0.1 {
            self.brake_until = time + 0.28;
        }
        self.speed = speed;
        if turn != 0 && (self.turn == turn || time >= self.finish) {
            if self.turn != turn || time >= self.finish {
                self.since = time;
            }
            self.turn = turn;
            self.finish = time + 0.25;
        }
    }

    pub(super) fn braking(&self, time: f32) -> bool {
        time < self.brake_until
    }
    pub(super) fn flashing(&self, time: f32, side: i8) -> bool {
        side != 0 && self.turn == side && time < self.finish && (time - self.since) % 0.68 < 0.34
    }
}

pub(super) fn drive(
    clock: Res<GameClock>,
    poses: Res<Poses>,
    mut owners: Query<(&VehicleSource, &mut Signals)>,
    vehicles: Query<(&VehicleMovement, &AgentPos, Option<&NextPos>, Option<&Path>)>,
) {
    for (id, mut lights) in &mut owners {
        let Ok((motion, start, next, route)) = vehicles.get(id.0) else {
            continue;
        };
        if matches!(motion.phase, MovementPhase::Parked | MovementPhase::Exited) {
            if lights.previous.is_some() {
                *lights = Signals {
                    brake_until: clock.total_real_time + 0.22,
                    ..default()
                };
            }
            continue;
        }
        let turn = upcoming(start.0, next.map(|p| p.0), route.map_or(&[], Path::path));
        if let Some(pose) = poses.body.get(&id.0) {
            lights.rolling(
                pose,
                clock.total_real_time,
                motion.rolling_speed * clock.speed.visual_multiplier() / 16.,
                turn,
            );
        }
    }
}

#[derive(Resource)]
pub(super) struct Bulbs {
    amber: [Handle<StandardMaterial>; 2],
    red: [Handle<StandardMaterial>; 2],
    white: [Handle<StandardMaterial>; 2],
}
impl FromWorld for Bulbs {
    fn from_world(world: &mut World) -> Self {
        let mut mats = world.resource_mut::<Assets<StandardMaterial>>();
        let mut lens = |base_color: Color, emissive| {
            mats.add(StandardMaterial {
                base_color,
                perceptual_roughness: 0.194,
                metallic: 0.14,
                clearcoat: 0.35,
                emissive,
                ..default()
            })
        };
        let amber = Color::srgb_u8(245, 118, 15);
        let red = Color::srgb_u8(209, 31, 24);
        let white = Color::srgb_u8(201, 209, 224);
        Self {
            amber: [
                lens(amber, LinearRgba::rgb(0.19, 0.058, 0.002)),
                lens(amber, LinearRgba::rgb(11.5, 3.85, 0.031)),
            ],
            red: [
                lens(red, LinearRgba::rgb(0.78, 0.012, 0.006)),
                lens(red, LinearRgba::rgb(10.2, 0.126, 0.04)),
            ],
            white: [
                lens(white, LinearRgba::BLACK),
                lens(white, LinearRgba::rgb(5.1, 5.6, 6.4)),
            ],
        }
    }
}

pub(super) fn illuminate(
    clock: Res<GameClock>,
    bulbs: Res<Bulbs>,
    vehicles: Query<&Signals>,
    parents: Query<&ChildOf>,
    mut lamps: Query<(&ChildOf, &Lens, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let time = clock.total_real_time;
    for (parent, lens, mut mat) in &mut lamps {
        // A trailer, a bike fork or an imported body can sit between the
        // optics and the driving entity. Most bulbs are direct children.
        let Some(signal) = vehicles.get(parent.parent()).ok().or_else(|| {
            vehicles
                .get(parents.get(parent.parent()).ok()?.parent())
                .ok()
        }) else {
            continue;
        };
        let target = match *lens {
            Lens::Indicator(side) => &bulbs.amber[signal.flashing(time, side) as usize],
            Lens::Brake => &bulbs.red[signal.braking(time) as usize],
            Lens::Reverse => &bulbs.white[signal.reversing as usize],
        };
        if &mat.0 != target {
            mat.0 = target.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backing_lights_follow_the_rendered_arc_and_hold_during_pause() {
        let mut lights = Signals::default();
        let pose = |z| Transform::from_xyz(0., 0., z);
        lights.rolling(&pose(0.), 0., 1., 0);
        lights.rolling(&pose(0.36), 0.1, 1., 0);
        assert!(lights.reversing);
        lights.rolling(&pose(0.39), 0.2, 1., 0);
        lights.rolling(&pose(0.39), 0.2, 1., 0);
        assert!(lights.reversing && lights.braking(0.2));
        lights.rolling(&pose(0.35), 0.3, 1., 0);
        assert!(!lights.reversing);
    }
    #[test]
    fn predicts_turns_across_two_waypoints_and_ignores_duplicates() {
        let start = UVec3::new(4, 3, 0);
        let next = start + UVec3::X;
        let east = next + UVec3::X;
        assert_eq!(upcoming(start, Some(next), &[east, east + UVec3::Y]), -1);
        assert_eq!(upcoming(start, None, &[next, next, next - UVec3::Y]), 1);
        assert_eq!(upcoming(start, Some(next), &[start]), 0);
        assert_eq!(upcoming(start, None, &[]), 0);
    }
    #[test]
    fn braking_and_blinking_hold_through_a_pause_and_finish_after_a_turn() {
        let mut signal = Signals::default();
        signal.update(1., 110., 1);
        assert!(signal.flashing(1., 1) && !signal.flashing(1., -1) && !signal.braking(1.));
        signal.update(1.22, 82., 1);
        assert!(signal.flashing(1.22, 1) && signal.braking(1.22));
        signal.update(1.42, 70., 1);
        assert!(!signal.flashing(1.42, 1));
        signal.update(1.58, 68., 1);
        assert!(signal.flashing(1.71, 1));
        assert!(!signal.flashing(1.92, 1) && !signal.braking(1.92));
    }
}
