//! A moving payout, a sprung counterbalance (DC dispensers) and a flexible
//! charging lead. All calculations use metres in the dispenser's local frame.
use super::{Deployment, charger};
use crate::live::bay;
use bevy::prelude::*;
use charger::{NODES, SUPPORT};
const END: usize = NODES - 1;
type Line = [Vec3; NODES];
// Four corners for each of the three obstacles plus the two cable ends.
const WAYPOINTS: usize = 14;

#[derive(Clone, Copy)]
struct Hull {
    center: Vec2,
    half: Vec2,
    right: Vec2,
}

impl Hull {
    fn local(self, p: Vec2) -> Vec2 {
        let v = p - self.center;
        vec2(v.dot(self.right), v.dot(self.right.perp()))
    }

    fn world(self, p: Vec2) -> Vec2 {
        self.center + self.right * p.x + self.right.perp() * p.y
    }

    // Liang-Barsky interval clipped against a vehicle or dispenser footprint.
    fn blocks(self, from: Vec2, to: Vec2) -> bool {
        let a = self.local(from);
        let delta = self.local(to) - a;
        let (mut entry, mut exit) = (0.0_f32, 1.0_f32);
        for k in 0..2 {
            if delta[k].abs() < 1e-6 {
                if a[k].abs() >= self.half[k] {
                    return false;
                }
            } else {
                let lo = (-self.half[k] - a[k]) / delta[k];
                let hi = (self.half[k] - a[k]) / delta[k];
                entry = entry.max(lo.min(hi));
                exit = exit.min(lo.max(hi));
            }
        }
        exit > entry + 1e-5
    }

    fn project(self, p: Vec2) -> Vec2 {
        let mut q = self.local(p);
        let gap = self.half - q.abs();
        if gap.min_element() <= 0. {
            return p;
        }
        let axis = usize::from(gap.y < gap.x);
        q[axis] = self.half[axis].copysign(q[axis]);
        self.world(q)
    }
}

pub(super) struct Clearance {
    cabinet: Hull,
    hanger: Option<Vec3>,
    vehicle: Option<Hull>,
    // Vehicle-local Z and side inset below a recessed socket.
    recess: Vec2,
    close_to_inlet: bool,
    actor: Option<Vec2>,
    legs: Option<[[Vec3; 4]; 2]>,
    r: f32,
}

// Let the last 40 cm of a heavy lead bend in toward the inset connector
// on a truck. The rest must remain outside the mirrors, wheels and steps.
fn approach_weight(distance: f32) -> f32 {
    let u = (1. - distance / 0.40).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

impl Clearance {
    pub(super) fn suspended(model: usize, target: Deployment, pin: Vec3) -> Self {
        let s = charger::size(model);
        let r = charger::radius(model);
        let vehicle = target.vehicle.map(|(pose, (min, max, width))| Hull {
            center: (pose.translation + pose.rotation * Vec3::Z * ((min + max) * 0.5)).xz(),
            // Small bikes have wide handlebars, but the cable passes
            // below them along the fairing and tyres.
            half: vec2(if width < 0.90 { width * 0.68 } else { width }, max - min) * 0.5
                + Vec2::splat(r + 0.031),
            right: (pose.rotation * Vec3::X).xz().normalize_or(Vec2::X),
        });
        let boot = target.plug.transform_point(charger::tail(model));
        let close_to_inlet = target.engaged
            || vehicle.is_some_and(|v| {
                let q = v.local(boot.xz());
                q.y.abs() < v.half.y
                    && q.x.abs() < v.half.x + 0.49
                    && (target.plug.rotation * Vec3::Z).xz().dot(v.right).abs() > 0.75
            });
        let recess = vehicle.filter(|v| v.half.x > 1.).map_or(Vec2::ZERO, |v| {
            let q = v.local(boot.xz());
            if q.y.abs() + 0.40 < v.half.y {
                vec2(q.y, (v.half.x - q.x.abs() + 0.12).clamp(0., 0.36))
            } else {
                Vec2::ZERO
            }
        });
        Self {
            hanger: (model != 1).then_some(pin),
            cabinet: Hull {
                center: Vec2::ZERO,
                half: vec2(s.width, s.depth) * 0.5 + Vec2::splat(r + 0.032),
                right: Vec2::X,
            },
            vehicle,
            recess,
            close_to_inlet,
            actor: target.actor.map(|p| p.xz()),
            legs: target.legs,
            r,
        }
    }

    // The reel has a direct line to the hanger. The boundary of its
    // usable arc is the ray tangent to the front corner of the housing.
    // Test the actual swinging saddle, not just its static payout target.
    fn clear_tether(&self, saddle: &mut Vec3) {
        let Some(pin) = self.hanger else { return };
        let pin = pin.xz();
        let side = pin.x.signum();
        let edge = self.cabinet.half;
        if saddle.x * side > edge.x {
            return;
        }
        let ray = vec2(side * (edge.y - pin.y), pin.x.abs() - edge.x).normalize_or(Vec2::Y);
        let distance = (saddle.xz() - pin).dot(ray);
        if distance < 0. {
            saddle.x -= ray.x * distance;
            saddle.z -= ray.y * distance;
        }
    }

    // A segment's ends may each be clear while its middle cuts a corner
    // or bridges a wheel stop. Project points on the span and distribute
    // their corrections by inverse mass. Leave both end fittings pinned.
    // The smoothing curve has a 6 mm maximum deviation from each chord.
    fn finish(&self, line: &mut Line) {
        let mut housing = self.cabinet;
        housing.half -= Vec2::splat(0.019);
        for _ in 0..3 {
            let mut moved = false;
            for i in 1..END - 1 {
                let (a, b) = (line[i], line[i + 1]);
                let low = a.y.min(b.y) < bay::CREST - bay::DECK + self.r + 0.012;
                let crosses = a.z.min(b.z) < housing.half.y && housing.blocks(a.xz(), b.xz());
                if !low && !crosses {
                    continue;
                }
                let n = (a.distance(b) / 0.022).ceil().max(2.) as usize;
                for j in 1..n {
                    let t = j as f32 / n as f32;
                    let q = line[i].lerp(line[i + 1], t);
                    let mut shift = Vec3::ZERO;
                    if low {
                        // Include the jacket, half a sampling interval, and
                        // the smoothing curve's displacement in both axes.
                        let surface = bay::floor_under(q.xz(), self.r + 0.017);
                        shift.y = (surface - bay::DECK + self.r + 0.010 - q.y).max(0.);
                    }
                    if crosses {
                        let correction = housing.project(q.xz()) - q.xz();
                        shift.x = correction.x;
                        shift.z = correction.y;
                    }
                    if shift.length_squared() < 1e-10 {
                        continue;
                    }
                    let u = if i == 1 { 0. } else { 1. - t };
                    let v = if i + 1 == END - 1 { 0. } else { t };
                    shift /= (u * u + v * v).max(0.04);
                    line[i] += shift * u;
                    line[i + 1] += shift * v;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
            self.clear_tether(&mut line[SUPPORT]);
        }
    }

    // The hip, knee and ankle move independently when the customer
    // squats. Project onto tapered capsules along the actual posed bones.
    fn clear_legs(&self, mut p: Vec3) -> Vec3 {
        let Some(legs) = &self.legs else {
            return p;
        };
        if self
            .actor
            .is_some_and(|a| p.xz().distance_squared(a) > 1.45)
        {
            return p;
        }
        for leg in legs {
            for (i, bone) in leg.windows(2).enumerate() {
                let (wide, narrow) = [(0.128, 0.103), (0.103, 0.068), (0.085, 0.083)][i];
                let a = bone[0];
                let along = bone[1] - a;
                let t = (along.dot(p - a) / along.length_squared().max(1e-5)).clamp(0., 1.);
                let center = a + along * t;
                let radius = wide + (narrow - wide) * t + self.r + 0.015;
                let away = p - center;
                if away.length_squared() < radius * radius {
                    p = center + away.normalize_or(Vec3::NEG_Z) * radius;
                }
            }
        }
        p
    }

    // A single paid-out segment can span a shin. Resolve the segment
    // interiors as well, distributing corrections over the unpinned ends.
    fn clear_spans(&self, line: &mut Line) {
        if self.legs.is_none() {
            return;
        }
        for i in 1..END - 1 {
            if line[i].distance_squared(line[i + 1]) < 0.01 {
                continue;
            }
            for t in [1. / 3., 2. / 3.] {
                let p = line[i].lerp(line[i + 1], t);
                let correction = self.clear_legs(p) - p;
                if i > 1 {
                    line[i] += correction;
                }
                if i < END - 2 {
                    line[i + 1] += correction;
                }
            }
        }
    }

    pub(super) fn project(&self, v: &mut Vec3) {
        *v = self.clear_legs(*v);
        let mut p = v.xz();
        let push = |p: Vec2, center: Vec2, radius: f32| {
            let delta = p - center;
            if delta.length_squared() < radius * radius {
                center + delta.normalize_or(Vec2::Y) * radius
            } else {
                p
            }
        };
        if let Some(person) = self.actor
            && self.legs.is_none_or(|legs| v.y > legs[0][0].y - 0.1)
        {
            p = push(p, person, 0.215 + self.r);
        }
        if v.y < 1.08 + self.r {
            let radius = if v.y < 0.075 { 0.17 } else { 0.093 };
            p = push(
                p,
                vec2(bay::POST.x.copysign(p.x), bay::POST.y),
                radius + self.r,
            );
        }
        p = self.cabinet.project(p);
        if let Some(mut body) = self.vehicle {
            if self.recess.y > 0. {
                let gap = (body.local(p).y - self.recess.x).abs();
                body.half.x -= self.recess.y * approach_weight(gap);
            }
            p = body.project(p);
        }
        // Also test either side of a particle so a span bridging two nodes
        // clears the slab lip and both edges of the tyre stop.
        let floor = bay::floor_under(p, self.r + 0.024) - bay::DECK;
        *v = vec3(p.x, v.y.max(floor + self.r + 0.006), p.y);
    }

    // A direct path suffices for most stalls. When the socket faces away
    // from the dispenser, seed the chain around the nearest visible corners.
    // This also handles loading an existing session without the walk-up.
    fn path(&self, a: Vec2, b: Vec2) -> Route {
        // Protect the space between the driver's feet as well as the two
        // rigid bodies. A node pushed out radially by itself can still
        // leave the span to its neighbour crossing a leg.
        let legs = self
            .actor
            // At the socket, pass under the rider's hands on the vehicle
            // side. An enclosing rectangle around both feet can otherwise
            // force a full loop behind the standing rider in a narrow gap.
            .filter(|p| !self.close_to_inlet && p.distance(a).min(p.distance(b)) > 0.27)
            .map(|center| Hull {
                center,
                half: Vec2::splat(0.175 + self.r),
                right: Vec2::X,
            });
        Route::around([Some(self.cabinet), self.vehicle, legs], a, b)
    }
}

// Round the dispenser and both bollards before joining the simulated
// straight-line escape. The runner starts at the hands-on working stance,
// while the original map sprite stands at the centre of the pad.
pub(in crate::live) fn departure(
    model: usize,
    at: Vec2,
    exit: Vec2,
    distance: f32,
) -> (Vec2, Vec2) {
    const JOIN: f32 = 5.;
    let forward = exit.normalize_or(Vec2::Y);
    if distance >= JOIN {
        return (forward * distance, forward);
    }
    let size = charger::size(model);
    let bounds = |center, half| {
        Some(Hull {
            center,
            half,
            right: Vec2::X,
        })
    };
    let post = |side| bounds(bay::POST * vec2(side, 1.), Vec2::splat(0.32));
    let cabinet = bounds(
        Vec2::ZERO,
        0.5 * vec2(size.width, size.depth) + Vec2::splat(0.35),
    );
    let path = Route::around([cabinet, post(1.), post(-1.)], at, forward * JOIN);
    (
        path.at(distance * path.length / JOIN),
        (path.at(0.1) - at).normalize_or(forward),
    )
}

impl Route {
    fn around(hulls: [Option<Hull>; 3], a: Vec2, b: Vec2) -> Self {
        let clear = |p, q| hulls.iter().flatten().all(|h| !h.blocks(p, q));
        if clear(a, b) {
            return Route::direct(a, b);
        }
        let mut nodes = [a; WAYPOINTS];
        nodes[1] = b;
        let mut len = 2;
        for hull in hulls.into_iter().flatten() {
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    nodes[len] = hull.world((hull.half + Vec2::splat(0.085)) * vec2(x, y));
                    len += 1;
                }
            }
        }
        let mut cost = [f32::INFINITY; WAYPOINTS];
        let mut previous = [0; WAYPOINTS];
        let mut done = [false; WAYPOINTS];
        cost[0] = 0.;
        loop {
            let Some(i) = (0..len)
                .filter(|&i| !done[i] && cost[i].is_finite())
                .min_by(|&i, &j| cost[i].total_cmp(&cost[j]))
            else {
                return Route::direct(a, b);
            };
            if i == 1 {
                break;
            }
            done[i] = true;
            for j in 0..len {
                let d = cost[i] + nodes[i].distance(nodes[j]);
                if !done[j] && d < cost[j] && clear(nodes[i], nodes[j]) {
                    cost[j] = d;
                    previous[j] = i;
                }
            }
        }
        let mut route = Route {
            points: [a; WAYPOINTS],
            len: 0,
            length: cost[1],
        };
        let mut i = 1;
        while i != 0 {
            route.points[route.len] = nodes[i];
            route.len += 1;
            i = previous[i];
        }
        route.len += 1;
        route.points[..route.len].reverse();
        route
    }
}

struct Route {
    points: [Vec2; WAYPOINTS],
    len: usize,
    length: f32,
}

impl Route {
    fn direct(a: Vec2, b: Vec2) -> Self {
        let mut points = [a; WAYPOINTS];
        points[1] = b;
        Self {
            points,
            len: 2,
            length: a.distance(b),
        }
    }
    fn at(&self, mut distance: f32) -> Vec2 {
        for i in 1..self.len {
            let (a, b) = (self.points[i - 1], self.points[i]);
            let span = a.distance(b);
            if i + 1 < self.len {
                let c = self.points[i + 1];
                // The points are 85 mm outside the obstacle. A quadratic
                // join trims at most half the run, inside that allowance.
                let run = 0.162_f32.min(0.48 * span.min(b.distance(c)));
                let offset = distance - span;
                if run > 1e-5 && offset.abs() <= run {
                    let u = 0.5 + 0.5 * offset / run;
                    return b + run
                        * ((a - b).normalize() * (1. - u).powi(2) + (c - b).normalize() * u * u);
                }
            }
            if distance <= span {
                return a.lerp(b, distance / span.max(1e-6));
            }
            distance -= span;
        }
        self.points[self.len - 1]
    }
}

struct Guide {
    points: Line,
    clip: Option<Vec3>,
    extended: f32,
}

impl Guide {
    fn new(model: usize, target: Deployment, clearance: &Clearance) -> Self {
        let mut points = charger::retracted(model, target.side);
        let end = target.plug.transform_point(charger::tail(model));
        let movement = end - points[END];
        let reach = (movement.length() / 0.87).min(1.);
        let extended = reach * reach * (3. - 2. * reach);
        let clip = clearance.hanger;
        if reach < 0.0001 {
            return Self {
                points,
                clip,
                extended: 0.,
            };
        }

        // Pin a short length at either end to the ferrule tangent. The
        // counterweight picks up the lower bight as the lead pays out.
        points[END] = end;
        let axis = target.plug.rotation * charger::grip(model).rotation * Vec3::Y;
        let boot = end.distance(points[END - 1] + movement);
        points[END - 1] = clearance.clear_legs(end - axis * boot);
        let start = points[1];
        let finish = points[END - 1];
        // A truck's picking envelope includes its mirrors and tyres. Route
        // outside that envelope until the last span reaches the recessed port.
        let approach = clearance
            .vehicle
            .map_or(finish.xz(), |body| body.project(finish.xz()));
        let route = clearance.path(start.xz(), approach);
        let mut takeoff = (0.35 * route.length).min(1.45);
        // The overhead support stays on its dispenser side when the
        // cable goes around the far side of the cabinet.
        if let Some(pin) = clip
            && clearance.cabinet.blocks(pin.xz(), route.at(takeoff))
        {
            // An inlet on the opposite side of a single-lead unit may
            // need the swivel just beyond a corner. Stop at the last
            // clear line of sight from the reel to the clamp.
            let mut lo = 0.;
            for _ in 0..9 {
                let d = (lo + takeoff) * 0.5;
                if clearance.cabinet.blocks(pin.xz(), route.at(d)) {
                    takeoff = d;
                } else {
                    lo = d;
                }
            }
            takeoff = lo;
        }
        // A spring hanger wraps the reinforced jacket over a finite saddle.
        // Round off the intersection of the two hanging spans before solving
        // particle lengths. The reduction has zero slope at both boundaries,
        // and cancels the slope discontinuity at the centre of the saddle.
        let span = route.length - takeoff;
        let left_sag = 0.17 + 0.115 * takeoff;
        // A check takes up a little slack at the boot. On a stiff release
        // the outer span draws taut and the counterweight yields. The
        // segment constraints carry the rebound after each pull.
        let tension = target.pull.clamp(0., 1.) * extended;
        let right_sag = (0.21 + 0.155 * span).min(0.98) * (1. - 0.046 * tension);
        let saddle = (0.26 + 4. * charger::radius(model)).min(0.47 * takeoff.min(span));
        let lift = start.y + 0.078 + 0.55 * saddle - 0.015 * tension;
        let change = (lift - start.y + 4. * left_sag) / takeoff.max(0.01)
            + (lift - finish.y + 4. * right_sag) / span.max(0.01);
        for (i, p) in points.iter_mut().enumerate().take(END - 1).skip(2) {
            let f = (i - 1) as f32 / (END - 2) as f32;
            let (t, along, y0, y1, sag) = if clip.is_none() {
                (
                    f,
                    f * route.length,
                    start.y,
                    finish.y,
                    (0.32 + 0.16 * route.length).min(1.04) * (1. - 0.028 * tension),
                )
            } else if i <= SUPPORT {
                let t = (i - 1) as f32 / (SUPPORT - 1) as f32;
                (t, t * takeoff, start.y, lift, left_sag)
            } else {
                // Keep several material points on the bend even if the
                // free span is much longer than the sling-side bight.
                let links = (END - 1 - SUPPORT) as f32;
                let f = (i - SUPPORT) as f32 / links;
                let pace = (0.34 * saddle * links / span.max(0.001)).clamp(0.10, 1.);
                let t = f * (pace + (1. - pace) * f * (2. - f));
                (t, takeoff + span * t, lift, finish.y, right_sag)
            };
            let q =
                route.at(along) + (finish.xz() - approach) * approach_weight(route.length - along);
            let mut y = y0 + (y1 - y0) * t - 4. * t * (1. - t) * sag;
            if clip.is_some() && saddle > 0.001 {
                let within = (saddle - (along - takeoff).abs()).max(0.);
                y -= 0.25 * change * within * within / saddle;
            }
            let guide = vec3(q.x, y, q.y);
            *p = (*p + movement * (f * f)).lerp(guide, extended);
            clearance.project(p);
        }
        if clip.is_some() {
            saddle_constraint(&mut points, clearance);
        }
        ease_boot(&mut points, clearance, extended);
        Self {
            points,
            clip,
            extended,
        }
    }
}

// The reinforced end of the jacket cannot turn through a right angle in
// one link. Lay the last five free links along a bend tangent to the grip
// and to the hanging span. Sample more densely near the strain relief so
// the bend survives a long payout. Keep projection authoritative at a knee
// or the edge of a low dock.
fn ease_boot(line: &mut Line, clearance: &Clearance, extended: f32) {
    const LINKS: usize = 5;
    const JOINT: usize = END - 1;
    const JOIN: usize = JOINT - LINKS;
    let a = line[JOINT];
    let d = line[JOIN];
    let reach = a.distance(d);
    let tangent = (a - line[END]).normalize_or_zero();
    let free = (line[JOIN - 1] - d).normalize_or_zero();
    let b = a + tangent * (0.54 * reach).min(0.14 + 5. * clearance.r);
    let c = d - free * (0.39 * reach);
    for i in 1..LINKS {
        let f = i as f32 / LINKS as f32;
        let t = f * (0.62 + 0.38 * f);
        let u = 1. - t;
        let curve = a * (u * u * u) + (b * u + c * t) * (3. * u * t) + d * (t * t * t);
        let p = &mut line[JOINT - i];
        *p = p.lerp(curve, extended);
        clearance.project(p);
    }
}

// The rigid part of the jacket is clamped to the swivel. Resist folding
// across it, preserving link lengths on either side of the attachment. The
// final projection gives the driver, cabinet and padding priority.
fn saddle_constraint(line: &mut Line, clearance: &Clearance) {
    clearance.clear_tether(&mut line[SUPPORT]);
    let center = line[SUPPORT];
    let left = center - line[SUPPORT - 1];
    let right = line[SUPPORT + 1] - center;
    let (Some(a), Some(b)) = (left.try_normalize(), right.try_normalize()) else {
        return;
    };
    if a.dot(b) > 0.974 {
        return;
    }
    let tangent = (a + b).normalize_or(a);
    for (index, distance) in [(SUPPORT - 1, -left.length()), (SUPPORT + 1, right.length())] {
        let p = &mut line[index];
        let axis = ((*p - center) / distance)
            .lerp(tangent, 0.58)
            .normalize_or(tangent);
        *p = center + axis * distance;
        clearance.project(p);
    }
}

pub(in crate::live) struct Cable {
    pub(in crate::live) points: Line,
    previous: Line,
    guide: Guide,
    model: usize,
    tether: f32,
    step: f32,
}

impl Cable {
    #[cfg(test)]
    pub(in crate::live) fn new(model: usize, target: Deployment) -> Self {
        Self::suspended(model, target, charger::anchor(model, target.side))
    }

    pub(in crate::live) fn suspended(model: usize, target: Deployment, pin: Vec3) -> Self {
        let clearance = Clearance::suspended(model, target, pin);
        let mut guide = Guide::new(model, target, &clearance);
        if guide.extended > 0. {
            clearance.finish(&mut guide.points);
        }
        let tether = guide.clip.map_or(0., |p| p.distance(guide.points[SUPPORT]));
        Self {
            points: guide.points,
            previous: guide.points,
            guide,
            model,
            tether,
            step: 0.,
        }
    }

    pub(in crate::live) fn advance(&mut self, target: Deployment, dt: f32) {
        let pin = self.guide.clip.unwrap_or_default();
        let clearance = Clearance::suspended(self.model, target, pin);
        let next = Guide::new(self.model, target, &clearance);
        if dt <= 0. && self.guide.points == next.points {
            return;
        }
        if dt <= 0. || next.extended == 0. || next.points[END].distance(self.points[END]) > 1.8 {
            *self = Self::suspended(self.model, target, pin);
            return;
        }
        // Keep the impulses at normal speed even during simulation jumps.
        let duration = dt.min(0.2);
        let steps = (duration * 96.).ceil() as usize;
        let h = duration / steps as f32;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let path = std::array::from_fn(|i| self.guide.points[i].lerp(next.points[i], t));
            self.substep(&path, &clearance, next.extended, h);
        }
        clearance.finish(&mut self.points);
        self.guide = next;
    }

    fn substep(&mut self, path: &Line, clearance: &Clearance, extended: f32, h: f32) {
        // A damped Verlet chain. The guide represents the released cable
        // length and preferred bend, not an override of particle positions.
        let momentum = if self.step > 0. {
            (-5.6 * h).exp() * h / self.step
        } else {
            0.
        };
        self.step = h;
        let mut length = [0.; END];
        for (i, span) in path.windows(2).enumerate() {
            length[i] = span[0].distance(span[1]);
        }
        for (i, p) in self.points.iter_mut().enumerate() {
            let offset = ((*p - self.previous[i]) * momentum).clamp_length_max(4.2 * h);
            self.previous[i] = *p;
            if (2..END - 1).contains(&i) {
                let spring = (path[i] - *p) * (58. + 280. * (1. - extended));
                *p += offset + (spring - Vec3::Y * (9.81 * extended)) * (h * h);
            } else {
                *p = path[i];
            }
        }
        if let Some(anchor) = self.guide.clip {
            // The reel pays out immediately under a pull but winds in at
            // a governed speed. Its line transmits tension, never compression.
            let desired = anchor.distance(path[SUPPORT]);
            self.tether = (self.tether - h * 1.65).max(desired);
        }
        for pass in 0_u32..7 {
            for j in 1..END - 1 {
                let i = if pass.is_multiple_of(2) {
                    j
                } else {
                    END - 1 - j
                };
                let delta = self.points[i + 1] - self.points[i];
                let distance = delta.length();
                let error = delta * (1. - length[i] / distance.max(1e-6));
                if i > 1 {
                    self.points[i] += error * if i == END - 2 { 1. } else { 0.5 };
                }
                if i < END - 2 {
                    self.points[i + 1] -= error * if i == 1 { 1. } else { 0.5 };
                }
            }
            if let Some(anchor) = self.guide.clip {
                self.points[SUPPORT] =
                    anchor + (self.points[SUPPORT] - anchor).clamp_length_max(self.tether);
            }
            if pass.is_multiple_of(2) {
                clearance.clear_spans(&mut self.points);
            }
            for (i, &guide) in path.iter().enumerate().take(END - 1).skip(2) {
                let mid = (self.points[i - 1] + self.points[i + 1]) * 0.5;
                let p = &mut self.points[i];
                let bend = if self.guide.clip.is_some() && i.abs_diff(SUPPORT) <= 1 {
                    0.143
                } else if i >= END - 5 {
                    0.115
                } else {
                    0.053
                };
                *p = p.lerp(mid, bend);
                // The moulded sleeve stiffens the first few centimetres.
                // Farther down the loop the free jacket can still swing.
                if i >= END - 4 {
                    let stiffness = [0.066, 0.23, 0.65][i - (END - 4)];
                    *p = p.lerp(guide, extended * stiffness);
                }
                // Limit transient excursions around the paid-out path. A
                // moving collision must not drag a loop around a person.
                let slack = if clearance.close_to_inlet { 0.16 } else { 0.39 };
                *p = guide + (*p - guide).clamp_length_max(slack);
                clearance.project(p);
            }
            if self.guide.clip.is_some() {
                saddle_constraint(&mut self.points, clearance);
            }
        }
        // A change of side at a bumper can switch the shortest path by
        // half a metre. Limit how fast the free jacket follows that change
        // even when the length constraints converge within one solver step.
        // Leave the plug, the ferrules and contact constraints authoritative.
        for (i, point) in self.points.iter_mut().enumerate().take(END - 1).skip(2) {
            let from = self.previous[i];
            let delta = *point - from;
            let travel = 4.8 * h;
            if delta.length_squared() > travel * travel {
                *point = from + delta.normalize() * travel;
                clearance.project(point);
            }
        }
        if self.guide.clip.is_some() {
            clearance.clear_tether(&mut self.points[SUPPORT]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(model: usize, sign: f32) -> Deployment {
        let socket = Transform::from_xyz(0.948 * sign, 0.89, 5.48)
            .with_rotation(Quat::from_rotation_y(sign * std::f32::consts::FRAC_PI_2));
        Deployment {
            side: charger::side(model, socket.translation),
            plug: charger::seated(socket),
            vehicle: Some((Transform::from_xyz(0., -0.055, 4.), (-1.9, 1.9, 1.8))),
            actor: None,
            legs: None,
            latch: 0.,
            engaged: true,
            indicator: 2,
            pull: 0.,
        }
    }

    #[test]
    fn two_pulls_load_the_span_and_hoist_without_shifting_either_ferrule() {
        for model in 1..=5 {
            for side in [-1., 1.] {
                let mut d = fixture(model, side);
                let mut control = Cable::new(model, d);
                let mut loaded = Cable::new(model, d);
                for _ in 0..2 {
                    let mut peak = 0_f32;
                    for frame in 0..30 {
                        control.advance(d, 1. / 60.);
                        let pull = (std::f32::consts::PI * frame as f32 / 29.).sin().max(0.);
                        loaded.advance(Deployment { pull, ..d }, 1. / 60.);
                        assert_eq!(control.points[END], loaded.points[END]);
                        assert_eq!(control.points[0], loaded.points[0]);
                        for (rest, p) in control.points.iter().zip(loaded.points) {
                            peak = peak.max(rest.distance(p));
                        }
                    }
                    assert!(
                        (0.003..0.15).contains(&peak),
                        "model {model} load response {peak}"
                    );
                    let hold = loaded.points;
                    loaded.advance(d, 0.);
                    assert_eq!(hold, loaded.points);
                    d.latch = 1.;
                }
            }
        }
    }

    #[test]
    fn a_crouched_knee_deflects_the_wire_even_between_particle_centres() {
        let mut d = fixture(4, 1.);
        d.actor = Some(vec3(1.53, 0., 2.1));
        let knee = vec3(1.37, 0.47, 2.1);
        let leg = [
            vec3(1.58, 0.79, 2.1),
            knee,
            vec3(1.56, 0.11, 2.1),
            vec3(1.39, 0.055, 2.1),
        ];
        d.legs = Some([leg, leg.map(|p| p + Vec3::Z * 0.42)]);
        let clearance = Clearance::suspended(4, d, charger::anchor(4, d.side));
        let mut line = [knee - vec3(0.065, 0., 0.145); NODES];
        line[12..].fill(knee - vec3(0.065, 0., -0.145));
        for _ in 0..7 {
            clearance.clear_spans(&mut line);
        }
        for n in 0..=20 {
            let p = line[11].lerp(line[12], n as f32 / 20.);
            assert!(p.distance(knee) > 0.10 + charger::radius(4));
        }
    }

    #[test]
    fn motorcycle_lead_cannot_follow_the_rider_up_around_the_waist() {
        let mut d = fixture(1, -1.);
        d.vehicle = Some((Transform::from_xyz(0., -0.055, 4.), (-1.03, 1.02, 0.78)));
        let socket = Transform::from_xyz(-0.204, 0.56, 4.19)
            .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2));
        d.plug = charger::seated(socket);
        let mut cable = Cable::new(1, d);
        for frame in 0..=60 {
            let t = frame as f32 / 60.;
            let origin = vec3(-0.74 - t * 0.08, 0., 4.26 + t * 0.67);
            d.actor = Some(origin);
            d.legs = Some([-0.14, 0.14].map(|w| {
                [
                    origin + vec3(-0.08, 0.52 + 0.39 * t, w),
                    origin + vec3(0.31 * (1. - t), 0.43, w * 1.25),
                    origin + vec3(0., 0.07, w),
                    origin + vec3(0.18, 0.03, w),
                ]
            }));
            cable.advance(d, 1. / 60.);
            for p in cable.points {
                if p.z > 3.4 {
                    assert!(
                        p.y < 0.56 && p.z < 4.49,
                        "loop on rider at step {frame}: {p:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn lead_reaches_either_side_and_keeps_clear_of_parked_car() {
        for model in 1..=5 {
            for sign in [-1., 1.] {
                let d = fixture(model, sign);
                let mut cable = Cable::new(model, d);
                for step in 0..=12 {
                    for p in cable.points {
                        assert!(p.is_finite() && p.y >= -0.05 + charger::radius(model));
                        assert!(
                            p.x.abs() >= 0.9 + charger::radius(model)
                                || p.z <= 2.1 - charger::radius(model),
                            "Model {model} socket {sign} step {step} clipped car at {p:?}"
                        );
                        let s = charger::size(model);
                        assert!(
                            p.x.abs() >= 0.5 * s.width + charger::radius(model)
                                || p.z.abs() >= 0.5 * s.depth + charger::radius(model)
                        );
                    }
                    cable.advance(d, 0.14);
                }
                let still = cable.points;
                cable.advance(d, 0.);
                assert_eq!(still, cable.points);
            }
        }
    }

    #[test]
    fn supported_cable_has_a_rounded_tangent_under_load() {
        for model in 2..=5 {
            for sign in [-1., 1.] {
                let d = fixture(model, sign);
                let mut cable = Cable::new(model, d);
                for frame in 0..=60 {
                    let p = &cable.points;
                    let inbound = p[SUPPORT] - p[SUPPORT - 1];
                    let outbound = p[SUPPORT + 1] - p[SUPPORT];
                    let bend = inbound.angle_between(outbound);
                    assert!(
                        bend < 0.64,
                        "kink of {bend} rad on {model} side {sign} frame {frame}"
                    );
                    assert!(p[SUPPORT].y > 0.62, "reel failed to lift the lead");
                    cable.advance(d, 1. / 30.);
                }
            }
        }
    }

    #[test]
    fn pull_pause_and_rewind_preserve_both_ferrules_and_retire_to_the_stock_mesh() {
        for model in 1..=5 {
            let mut d = fixture(model, -1.);
            let inset = d.plug;
            let rest = charger::holster(model, d.side);
            let outlet = charger::outlet(model) * vec3(d.side, 1., 1.);
            d.plug = rest;
            let mut cable = Cable::new(model, d);
            assert_eq!(cable.points, charger::retracted(model, d.side));
            for i in 0..=64 {
                let t = 1. - (i as f32 / 32. - 1.).abs();
                d.plug = Transform::from_translation(rest.translation.lerp(inset.translation, t))
                    .with_rotation(rest.rotation.slerp(inset.rotation, t));
                d.actor = Some(vec3(-1.54, 0., d.plug.translation.z));
                cable.advance(d, [1. / 60., 1. / 15., 0.21][i % 3]);
                let tail = d.plug.transform_point(charger::tail(model));
                assert!(
                    cable
                        .points
                        .iter()
                        .all(|p| p.is_finite() && p.length() < 9.)
                );
                assert!(cable.points[END].distance(tail) < 1e-5);
                assert!(cable.points[0].distance(outlet) < 1e-5);
                let stationary = cable.points;
                cable.advance(d, 0.);
                assert_eq!(stationary, cable.points);
            }
            assert_eq!(cable.points, charger::retracted(model, d.side));
        }
    }
}
