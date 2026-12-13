//! Short pedestrian paths in the charger frame (+Z runs into the bay).
//! Arc-length sampling keeps planted feet and carried leads at the same speed
//! through a bend, and allows the same route to be walked back facing forwards.
use super::plan::ease;
use bevy::prelude::*;

#[derive(Clone, Copy)]
pub(super) struct Stride {
    pub root: Transform,
    pub neighbors: [Transform; 2],
    pub metres: f32,
    pub walk: f32,
}

struct Point {
    p: Vec3,
    metres: f32,
}

pub(super) struct Path {
    samples: Vec<Point>,
    start: Transform,
    end: Transform,
    pub duration: f32,
    ramp: f32,
}

impl Path {
    /// The diagonal across the gap between a bumper and the island must
    /// clear both cabinet and guards, even with a right-only AC dispenser.
    pub fn between(
        base: Transform,
        start: Transform,
        end: Transform,
        width: f32,
        carrying: bool,
        parallel: bool,
    ) -> Self {
        // Route to the cabinet, then reverse the waypoints for the loaded leg.
        let local =
            |t: Transform| (base.rotation.inverse() * (t.translation - base.translation)).xz();
        let (vehicle, dock) = if carrying {
            (local(end), local(start))
        } else {
            (local(start), local(end))
        };
        let sign = vehicle.x.signum();
        let aisle = sign * (width * 0.5 + 0.29).max(vehicle.x.abs()).min(1.75);
        let approach = dock.x.signum() * 0.85;
        let mut points = vec![vehicle];
        if parallel {
            // A pull-through bay has a continuous walkway along the driver's
            // side. The door faces the cabinet and doesn't need a detour.
            points.push(vec2(dock.x.lerp(vehicle.x, 0.6), 1.54));
        } else {
            // Leave the doorway laterally clear of the wing mirror and tyres.
            let run = (vehicle.y - 1.38).max(0.);
            if run > 1.35 {
                points.push(vec2(aisle, vehicle.y - 0.5));
            }
            if vehicle.x * dock.x < 0. {
                points.push(vec2(aisle, 1.38));
                points.push(vec2(approach, 1.33));
            } else {
                points.push(vec2(aisle, 1.68));
            }
        }
        points.push(vec2(approach, 0.74));
        points.push(dock);
        if carrying {
            points.reverse();
        }
        let ground = |p: Vec2| {
            let height = -base.translation.y * ease(p.y, 0.77, 1.02);
            base.transform_point(vec3(p.x, height, p.y))
        };
        let mut samples = vec![Point {
            p: start.translation,
            metres: 0.,
        }];
        let mut push = |p: Vec3| {
            let prev = samples.last().unwrap();
            let step = prev.p.distance(p);
            if step > 0.00001 {
                samples.push(Point {
                    p,
                    metres: prev.metres + step,
                });
            }
        };
        // Trim each corner by at most half of its adjacent segment. Sample
        // straight parts as well to put both soles on the service island.
        let mut last = points[0];
        let line = |from: Vec2, to: Vec2, add: &mut dyn FnMut(Vec3)| {
            let n = (from.distance(to) / 0.075).ceil().max(1.) as u32;
            for j in 1..=n {
                add(ground(from.lerp(to, j as f32 / n as f32)));
            }
        };
        for triple in points.windows(3) {
            let (a, b, c) = (triple[0], triple[1], triple[2]);
            let trim = 0.48 * a.distance(b).min(b.distance(c)).min(1.16);
            let entry = b + (a - b).normalize_or_zero() * trim;
            let exit = b + (c - b).normalize_or_zero() * trim;
            line(last, entry, &mut push);
            for j in 1..=12 {
                let u = j as f32 / 12.;
                push(ground(entry.lerp(b, u).lerp(b.lerp(exit, u), u)));
            }
            last = exit;
        }
        line(last, *points.last().unwrap(), &mut push);
        let length = samples.last().unwrap().metres;
        // Turning from the parallel RV inlet towards the rack is almost
        // a full about-face. Take an extra beat before the first stride
        // so the outstretched hand and connector do not whip round.
        let ramp = if carrying && parallel {
            0.82
        } else if carrying {
            0.58
        } else {
            0.46
        };
        let speed = if carrying { 1.23 } else { 1.49 };
        let duration = (length / speed + ramp).max(2. * ramp + 0.15);
        Self {
            samples,
            start,
            end,
            duration,
            ramp,
        }
    }

    fn point(&self, metres: f32) -> Vec3 {
        let i = self
            .samples
            .partition_point(|p| p.metres < metres)
            .clamp(1, self.samples.len() - 1);
        let (a, b) = (&self.samples[i - 1], &self.samples[i]);
        a.p.lerp(
            b.p,
            ((metres - a.metres) / (b.metres - a.metres)).clamp(0., 1.),
        )
    }

    pub fn sample(&self, t: f32, returning: bool) -> Stride {
        let length = self.samples.last().unwrap().metres;
        let time = t.clamp(0., self.duration);
        let left = self.duration - time;
        let ramp = self.ramp;
        let speed = length / (self.duration - ramp);
        let distance = if time < ramp {
            speed * time * time / (2. * ramp)
        } else if left < ramp {
            length - speed * left * left / (2. * ramp)
        } else {
            speed * (time - ramp * 0.5)
        };
        self.at(distance, returning, time.min(left))
    }

    fn frame(&self, distance: f32, returning: bool, elapsed: f32) -> Transform {
        let tangent = self.point(distance + 0.20) - self.point(distance - 0.20);
        let travel = if returning { -tangent } else { tangent };
        let heading = Quat::from_rotation_y(travel.x.atan2(travel.z));
        let turn = if distance < self.samples.last().unwrap().metres * 0.5 {
            self.start
        } else {
            self.end
        };
        let rotation = turn
            .rotation
            .slerp(heading, ease(elapsed, 0., self.ramp * 1.17));
        Transform::from_translation(self.point(distance)).with_rotation(rotation)
    }

    /// Invert the speed ramp at a walker's footfall. Distances in the
    /// return direction start at the vehicle socket or charger holster.
    pub fn footfall(&self, metres: f32, returning: bool) -> (Transform, f32, f32) {
        let length = self.samples.last().unwrap().metres;
        let speed = length / (self.duration - self.ramp);
        let travelled = metres.clamp(0., length);
        let d = if returning {
            length - travelled
        } else {
            travelled
        };
        let seconds = d.min(length - d) / speed;
        let time = if seconds < self.ramp * 0.5 {
            (2. * self.ramp * seconds).sqrt()
        } else {
            seconds + 0.5 * self.ramp
        };
        (
            self.frame(d, returning, time),
            ease(time, 0., self.ramp),
            travelled,
        )
    }

    fn at(&self, distance: f32, returning: bool, elapsed: f32) -> Stride {
        let length = self.samples.last().unwrap().metres;
        let metres = if returning {
            length - distance
        } else {
            distance
        };
        let neighbors = [metres - 0.36, metres + 0.36].map(|m| self.footfall(m, returning).0);
        let walk = ease(elapsed, 0., self.ramp);
        Stride {
            root: self.frame(distance, returning, elapsed),
            neighbors,
            metres,
            walk,
        }
    }
}
