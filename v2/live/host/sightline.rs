//! Keep an open view of the operator without hiding equipment or changing
//! the heading the player uses to steer. Work in the actual bay/vehicle axes.
use super::*;
use crate::live::{charger, equipment, observe};
use bevy::{
    ecs::system::SystemParam,
    math::bounding::{Aabb2d, RayCast2d},
};
use kilowatt_tycoon::components::{BelongsToSite, Charger};

#[derive(SystemParam)]
pub(super) struct Scenery<'w, 's> {
    units: Query<'w, 's, (Entity, &'static Charger, &'static BelongsToSite)>,
    traffic: observe::Subjects<'w, 's>,
}

// A camera looking down over an upright body needs the steepest line
// from the operator's shins to the near top edge of any intervening object.
// Clear this line and the whole torso and head are also in view.
const SHINS: f32 = 0.36;
const MAX_TILT: f32 = 1.49;

struct Block {
    origin: Vec2,
    to_local: Mat2,
    half: Vec2,
    rise: f32,
}

#[derive(Default)]
pub(super) struct View {
    feet: Vec3,
    blocks: Vec<Block>,
    side: Option<f32>,
}

impl View {
    pub fn survey(
        &mut self,
        feet: Vec3,
        scene: &Scene,
        site: &SiteState,
        scenery: &Scenery,
        station: Option<Entity>,
    ) -> Option<Transform> {
        let mut post = None;
        self.feet = feet;
        self.blocks.clear();
        for (id, unit, owner) in &scenery.units {
            if owner.site_id == site.id
                && let Some(grid) = unit.grid_position
            {
                let base = equipment::mounting(scene, site, grid);
                self.cabinet(&base, equipment::model_for(unit));
                if station == Some(id) {
                    post = Some(base);
                }
            }
        }
        scenery.traffic.vehicle_boxes(|_, pose, (center, half)| {
            self.add(pose, center, half + Vec3::Y * 0.13);
        });
        post
    }

    pub fn moved_to(&mut self, feet: Vec3) {
        let step = feet - self.feet;
        if step == Vec3::ZERO {
            return;
        }
        for block in &mut self.blocks {
            block.origin += block.to_local * step.xz();
            block.rise -= step.y;
        }
        self.feet = feet;
    }

    fn cabinet(&mut self, pose: &Transform, model: usize) {
        let s = charger::size(model);
        // Include holsters, controls and the top lip.
        let half = vec3(s.width + 0.25, s.height + 0.12, s.depth + 0.16) * 0.5;
        self.add(pose, Vec3::Y * half.y, half);
    }

    fn add(&mut self, pose: &Transform, center: Vec3, half: Vec3) {
        let center = pose.translation + pose.rotation * center;
        let delta = self.feet - center;
        let rise = half.y - delta.y - SHINS;
        if rise <= 0. || delta.xz().length_squared() > (34. + half.length()).powi(2) {
            return;
        }
        let to_local = Mat2::from_angle(pose.rotation.to_euler(EulerRot::YXZ).0);
        let origin = to_local * delta.xz();
        // A shoulder-width corridor gives advance warning at corners.
        // If already leaning in, leave room to look out from the gap.
        let gap = (origin.abs() - half.xz()).max_element();
        if gap > 0. {
            self.blocks.push(Block {
                origin,
                to_local,
                half: half.xz() + Vec2::splat(0.21_f32.min(gap * 0.5)),
                rise,
            });
        }
    }

    fn tilt(&self, eye: Vec3) -> f32 {
        let offset = (eye - self.feet).xz();
        let Ok((direction, distance)) = Dir2::new_and_length(offset) else {
            return 0.;
        };
        let mut tilt = 0_f32;
        for block in &self.blocks {
            let ray = RayCast2d::new(
                block.origin,
                Dir2::new_unchecked(block.to_local * *direction),
                distance + 0.09,
            );
            let bounds = Aabb2d::new(Vec2::ZERO, block.half);
            if let Some(entry) = ray.aabb_intersection_at(&bounds) {
                tilt = tilt.max(block.rise.atan2(entry));
            }
        }
        tilt.min(MAX_TILT)
    }

    fn clear(&self, shot: Orbit) -> bool {
        let eye = shot.eye();
        let line = eye - self.feet - Vec3::Y * SHINS;
        line.y.atan2(line.xz().length()) >= self.tilt(eye)
    }

    // In an automatic shot prefer a small sidestep to a bird's-eye view.
    // Hold the chosen side while walking past the same obstruction.
    pub fn frame(&mut self, shot: Orbit, auto: bool) -> Orbit {
        if !auto || self.clear(shot) {
            self.side = None;
            return shot;
        }
        let mut other = Orbit {
            focus: self.feet + Vec3::Y * 0.96,
            pitch: shot.pitch.max(0.28),
            distance: shot.distance.clamp(4.6, 5.2),
            ..shot
        };
        if let Some(yaw) = self.side
            && self.clear(Orbit { yaw, ..other })
        {
            other.yaw = yaw;
            return other;
        }
        for angle in [0.35, 0.70, 1.05, 1.4, 1.9, 2.45, std::f32::consts::PI] {
            for sign in [-1., 1.] {
                other.yaw = shot.yaw + sign * angle;
                if self.clear(other) {
                    self.side = Some(other.yaw);
                    return other;
                }
            }
        }
        self.side = None;
        self.lift(&mut other);
        other
    }

    // Start rising before the lens reaches a corner. The user's requested
    // pitch stays untouched, so the normal damping settles back down on exit.
    pub fn anticipate(&self, orbit: &mut Orbit) {
        let shot = *orbit;
        for (offset, weight) in [(0., 1.), (0.16, 0.92), (0.32, 0.6), (0.48, 0.27)] {
            for sign in [-1., 1.] {
                let probe = Orbit {
                    yaw: shot.yaw + offset * sign,
                    ..shot
                };
                let rise = self.tilt(probe.eye()) - shot.pitch;
                orbit.pitch = orbit.pitch.max(shot.pitch + weight * rise);
                if offset == 0. {
                    break;
                }
            }
        }
    }

    /// A clear destination alone does not protect the sweep from the map.
    /// Keep the intended orbit separate, so crossing the back of a cabinet
    /// never changes the player's zoom, compass direction or walking axes.
    pub fn lift(&self, orbit: &mut Orbit) {
        if self.clear(*orbit) {
            return;
        }
        let focus = self.feet + Vec3::Y * 0.96;
        orbit.distance = orbit.eye().distance(focus).max(2.25);
        orbit.focus = focus;
        orbit.pitch = orbit.pitch.max(self.tilt(orbit.eye()));
    }
}

/// Exercise all six authored maps in the shared walking/parking fixture.
#[cfg(test)]
pub(super) fn check_bay(
    scene: &Scene,
    site: &SiteState,
    unit: &Charger,
    base: Transform,
    parked: (kilowatt_tycoon::components::VehicleType, Transform),
) {
    use super::orders::{Post, stand};
    let mut patrol = Patrol::default();
    patrol.away = true;
    for post in [Post::Guard(1.), Post::Guard(-1.), Post::Work, Post::Observe] {
        let (pos, facing) = stand(scene, site, unit, post).unwrap();
        let feet = vec3(pos.x, base.translation.y, pos.y);
        let pose = Transform::from_translation(feet).with_rotation(facing);
        let mut view = View { feet, ..default() };
        for (x, y, _) in site.grid.get_charger_bays() {
            let grid = site
                .grid
                .get_tile(x, y)
                .unwrap()
                .linked_charger_pad
                .unwrap();
            view.cabinet(&equipment::mounting(scene, site, grid), 4);
        }
        let target = follow_operator(&mut VisitCamera::default(), &patrol, Some(base), &pose, 80.);
        let open = view.frame(target, true);
        assert!(view.clear(open) && open.pitch < 0.5);
        let (center, half) = observe::body(parked.0);
        view.add(&parked.1, center, half);
        let occupied = view.frame(target, true);
        assert!(
            view.clear(occupied),
            "blocked at {:?} {pos:?} beside {:?}",
            site.archetype,
            parked.0
        );
        let mut orbit = Orbit::default();
        for _ in 0..30 {
            orbit.approach(occupied, 1. / 30.);
            view.lift(&mut orbit);
            assert!(
                view.clear(orbit),
                "blocked zoom at {:?} {pos:?}",
                site.archetype
            );
        }
        assert!(orbit.focus.distance(occupied.focus) < 0.03);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looking_at(feet: Vec3, block: Vec3) -> Orbit {
        let direction = block - feet;
        Orbit {
            focus: feet + Vec3::Y * 0.96,
            yaw: direction.x.atan2(direction.z),
            pitch: 0.15,
            distance: 4.15,
            ..default()
        }
    }

    #[test]
    fn a_hero_click_never_frames_the_back_of_the_charger() {
        for model in 0..=5 {
            for facing in [
                0.,
                f32::to_radians(90.),
                f32::to_radians(-90.),
                std::f32::consts::PI,
                0.52,
            ] {
                let base = Transform::from_xyz(1.7, 0.12, -6.8)
                    .with_rotation(Quat::from_rotation_y(facing));
                for post in [guard_post(1.), guard_post(-1.), vec3(0., 0., 0.85)] {
                    let feet = base.transform_point(post);
                    let mut view = View { feet, ..default() };
                    view.cabinet(&base, model);
                    let original = looking_at(feet, base.translation);
                    assert!(!view.clear(original));
                    let framed = view.frame(original, true);
                    assert!(view.clear(framed));
                    assert!(
                        framed.pitch < 0.5,
                        "turn to the open aisle before looking straight down"
                    );
                    assert!(framed.yaw != original.yaw);
                    assert_eq!(view.frame(original, true).yaw, framed.yaw);
                    assert_eq!(view.frame(framed, true).yaw, framed.yaw);
                    for i in 0..120 {
                        let mut orbit = Orbit {
                            yaw: original.yaw + i as f32 * std::f32::consts::TAU / 120.,
                            ..original
                        };
                        let yaw = orbit.yaw;
                        view.lift(&mut orbit);
                        assert!(view.clear(orbit));
                        assert_eq!(orbit.yaw, yaw);
                        assert!((orbit.distance - original.distance).abs() < 0.001);
                    }
                }
            }
        }
    }

    #[test]
    fn large_vehicles_also_block_shots_but_only_between_hero_and_lens() {
        let mut view = View::default();
        let mut target = looking_at(Vec3::ZERO, Vec3::Z);
        let truck = vec3(1.13, 1.65, 4.2);
        let pose = Transform::from_xyz(0., 0., 6.)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        view.add(&pose, Vec3::Y * truck.y, truck);
        assert!(view.clear(target));
        target.distance = 8.;
        assert!(!view.clear(target));
        view.anticipate(&mut target);
        assert!(view.clear(target));
        let back = Orbit {
            yaw: std::f32::consts::PI,
            pitch: 0.15,
            ..target
        };
        assert!(view.clear(back));
        assert_eq!(view.frame(back, true).yaw, back.yaw);
    }
}
