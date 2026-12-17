//! A marina slip and a drive-through camper bay are both two tiles
//! long, but have different entries, clearances and departure gear.
use super::*;
#[cfg(test)]
use kilowatt_tycoon::components::VehicleType::CamperVan;
use kilowatt_tycoon::components::VehicleType::Speedboat;

/// Northstar consumes a cell exactly at its centre and may not have its
/// next leg until the following frame. Retain the sampled, rounded point.
#[derive(Default)]
pub(super) struct Track {
    last: Option<(Vec3, Vec3, Vec3)>,
    pull_off: Option<Vec3>,
    centre: Option<f32>,
}

const RUN_UP: f32 = 1.6;

impl Track {
    pub fn hold(&self, p: Vec3) -> Option<(Vec3, Vec3)> {
        if self.pull_off == Some(p) {
            return Some((p + Vec3::Z * RUN_UP, self.last?.2));
        }
        self.last
            .filter(|(raw, ..)| raw.distance_squared(p) < EPS * EPS)
            .map(|(_, body, nose)| (body, nose))
    }

    pub fn sample(
        &mut self,
        kind: VehicleType,
        bay: Option<Stall>,
        leg: Leg,
        p: Vec3,
        incoming: Vec3,
    ) -> Option<(Vec3, Vec3)> {
        let (body, heading) = match kind {
            Speedboat => boat(bay, leg, p, incoming),
            vehicle if vehicle.pulls_through() => {
                let (body, tangent) = self.camper(leg, p, incoming, bay.is_none());
                let mut body = bay.map_or(body, |b| b.creep(p, tangent, body));
                let heading = if let Some((_, prev, axis)) = self.last {
                    let rear = crate::live::traffic::fit(kind, None).rear.z;
                    // The inside aisle gives only two straight cells to
                    // align the *rear* axle. Swing slightly out and back
                    // instead of snapping the van square when it stops.
                    let length = if kind.is_quarry() {
                        3. * TILE
                    } else {
                        2. * TILE
                    };
                    if let Some(bay) = bay
                        && bay.arriving
                        && tangent.dot(bay.out) < -0.9999
                        && body.distance_squared(bay.center) <= length * length
                    {
                        let side = bay.out.cross(Vec3::Y);
                        let t = (body - bay.center).dot(bay.out) / length;
                        let deviation = self.centre.get_or_insert_with(|| {
                            // Integral of a sin² correction under the same
                            // drawbar decay used by camper_axis below.
                            let ratio = length / rear;
                            let gain = 2. * rear * (1. + (ratio / std::f32::consts::TAU).powi(2))
                                / ratio.exp_m1();
                            gain * axis.dot(side)
                        });
                        body += side * *deviation * (std::f32::consts::PI * t).sin().powi(2);
                    } else {
                        self.centre = None;
                    }
                    camper_axis(body - prev, axis, rear)
                } else {
                    tangent
                };
                (body, heading)
            }
            _ => return None,
        };
        self.last = Some((p, body, heading));
        Some((body, heading))
    }

    // The northbound queue ends before a bay has been assigned. Leave
    // room *inside* the waiting tile to turn right when called forward.
    // Ordinary rounding needs the outgoing direction one cell earlier.
    fn camper(&mut self, leg: Leg, p: Vec3, incoming: Vec3, unassigned: bool) -> (Vec3, Vec3) {
        let along = leg.direction();
        let t = ((p - leg.start).dot(along) / TILE).clamp(0., 1.);
        if self.pull_off == Some(leg.start) {
            let (body, tangent) = leg.rounded(p, Vec3::ZERO, 3.98);
            let run = (Vec3::Z * RUN_UP - along * (TILE * t)) * (1. - t).powi(2);
            return (body + run, tangent);
        }
        let (body, tangent) = leg.rounded(p, incoming, 3.98);
        self.pull_off = (unassigned && leg.next.is_none() && along.z < -0.99).then_some(leg.end);
        if self.pull_off.is_some() {
            let lag = RUN_UP * t * t * (3. - 2. * t) - TILE * t * t * (1. - t);
            return (body - along * lag, tangent);
        }
        (body, tangent)
    }
}

/// Track the leading cell but make the rear axle roll along the van's
/// own axis. For a chord of length d, the half-angle tangent of the
/// drawbar error decays by exp(-d / offset). This also holds at a stop.
fn camper_axis(chord: Vec3, nose: Vec3, offset: f32) -> Vec3 {
    let distance = chord.length();
    if distance < 1e-6 {
        return nose;
    }
    let travel = chord / distance;
    let cos = nose.dot(travel);
    if cos < -0.75 {
        return nose;
    }
    let angle = nose.cross(travel).y.atan2(cos);
    let drag = (-distance / offset).exp();
    let yaw = angle - 2. * ((angle * 0.5).tan() * drag).atan();
    (Quat::from_rotation_y(yaw) * nose).normalize()
}

const R: f32 = 3.36;
const PIVOT: f32 = TILE - R;
const HOLD: f32 = 0.23;

/// The reversing boat keeps its bow pointing at the shore. Once beyond
/// the fingers, swing the stern upstream, slow to rest, then head down the
/// fairway. Return the physical bow direction through the gear change.
fn boat(bay: Option<Stall>, leg: Leg, p: Vec3, incoming: Vec3) -> (Vec3, Vec3) {
    let along = leg.direction();
    // The waiting pocket points ashore too. A boat may already have its
    // next slip assigned (Arriving) or none when its patience runs out.
    // Follow the real direction of travel regardless of customer state.
    let out = bay.map_or(Vec3::NEG_Z, |b| b.out);
    if along.dot(out) > 0.99 {
        if let Some(exit) = leg.turn() {
            // The turn centre follows an arc of radius R about a
            // point 64 cm behind the leading datum. At most 2.72 m
            // upstream at the stop, inside the reserved traffic gap.
            let t = ((p - leg.start).dot(along) / TILE).clamp(0., 1.);
            let blend = t * t * (3. - 2. * t);
            let angle = FRAC_PI_2 * blend + TILE / R * t * (1. - t).powi(2);
            let (sin, cos) = angle.sin_cos();
            let nose = exit * sin - along * cos;
            let pivot = leg.end + R * (along * (sin - 1.) + exit * (cos - 1.));
            return (pivot + nose * PIVOT, nose);
        }
        return (bay.map_or(p, |b| b.creep(p, -along, p)), -along);
    }
    if incoming.dot(out) > 0.99 && along.dot(out).abs() < EPS {
        let d = (p - leg.start).dot(along);
        let t = ((d - HOLD) / (TILE - HOLD)).clamp(0., 1.);
        let crawl = (TILE + R - PIVOT) * t * t * (3. - 2. * t) - (TILE - HOLD) * t * t * (1. - t);
        return (leg.start + along * (PIVOT - R + crawl), along);
    }

    // The main fairway feeds straight fingers. Use a circular sweep
    // through each 90-degree turn, meeting the straight at unit velocity.
    let corner = if let Some(exit) = leg.turn() {
        Some((leg.end, along, exit, (p - leg.end).dot(along)))
    } else if incoming != Vec3::ZERO && incoming.dot(along).abs() < EPS {
        Some((leg.start, incoming, along, (p - leg.start).dot(along)))
    } else {
        None
    };
    if let Some((at, a, b, d)) = corner {
        let t = (0.5 + 0.5 * d / TILE).clamp(0., 1.);
        let angle = FRAC_PI_2 * t + (2. - FRAC_PI_2) * t * (1. - t) * (1. - 2. * t);
        let (sin, cos) = angle.sin_cos();
        return (
            at + TILE * (a * (sin - 1.) + b * (1. - cos)),
            a * cos + b * sin,
        );
    }
    (bay.map_or(p, |b| b.creep(p, along, p)), along)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::traffic;

    // Follow every cardinal step at 20 Hz at four metres per second,
    // including the sample on which Northstar switches route segments.
    fn run(
        points: &[Vec3],
        stall: Stall,
        queue: Option<Vec3>,
        mut visit: impl FnMut(Vec3, Vec3, Vec3),
    ) {
        let mut cells = vec![points[0]];
        for span in points.windows(2) {
            let direction = (span[1] - span[0]).normalize();
            let count = (span[0].distance(span[1]) / TILE).round() as usize;
            for i in 1..=count {
                cells.push(span[0] + direction * (TILE * i as f32));
            }
        }
        let mut guide = Guide::default();
        let mut last = cells[0];
        let mut nose = if stall.arriving { Vec3::X } else { -stall.out };
        let mut assignment = queue.is_none().then_some(stall);
        for (i, pair) in cells.windows(2).enumerate() {
            if queue == Some(pair[0]) {
                assignment = Some(stall);
            }
            let leg = Leg {
                start: pair[0],
                end: pair[1],
                next: cells.get(i + 2).copied().filter(|_| queue != Some(pair[1])),
            };
            for k in 0..=20 {
                let p = leg.start.lerp(leg.end, k as f32 / 20.);
                let (body, heading) = guide
                    .sample(p, nose, Some(leg), assignment, stall.fit.kind)
                    .unwrap();
                let advance = body.distance(last);
                let yaw = nose.cross(heading).length().atan2(nose.dot(heading));
                // Car::follow has a hard limit on steering per metre.
                // Exceeding this would leave the visible nose lagging.
                assert!(
                    yaw <= advance * 0.31 + 0.0001,
                    "{p:?} turns {yaw} over {advance}"
                );
                assert!(advance < 0.545, "{p:?} jumped {advance}");
                if k == 20 {
                    assert_eq!(
                        guide.sample(p, nose, None, assignment, stall.fit.kind),
                        Some((body, heading))
                    );
                }
                if stall.fit.kind == CamperVan {
                    let rear = body - heading * stall.fit.rear.z;
                    let previous = last - nose * stall.fit.rear.z;
                    let skid = (rear - previous).dot((heading + nose).normalize().cross(Vec3::Y));
                    assert!(skid.abs() < 0.001, "rear axle moved sideways by {skid}");
                }
                visit(p, body, heading);
                last = body;
                nose = heading;
            }
        }
        assert!(last.distance(*cells.last().unwrap()) < EPS);
        let facing = if stall.arriving {
            -stall.out
        } else if stall.fit.kind == Speedboat {
            Vec3::X
        } else {
            Vec3::Z
        };
        assert!(nose.dot(facing) > 0.9999);
    }

    #[test]
    fn bow_stays_ashore_until_clear_and_stern_fits_reserved_fairway_gap() {
        let grid = |x, z| vec3(x, 0., z);
        let (bow, aft, width) = traffic::bounds(Speedboat);
        for x in [-30., -18., -6., 6., 18., 30.] {
            let center = grid(x, -14.);
            let corner = grid(x, -34.);
            let bay = Stall {
                center,
                out: Vec3::NEG_Z,
                arriving: true,
                fit: traffic::fit(Speedboat, None),
            };
            let check = |p: Vec3, body: Vec3, nose: Vec3| {
                if p.z > -29.99 {
                    assert!(nose.dot(Vec3::Z) > 0.99999);
                    assert!((body.x - x).abs() < EPS);
                }
                if p.z > -20. {
                    assert!(body.x - width * 0.5 > x - 1.27);
                    assert!(body.z - bow < -12.02);
                }
                if p.z <= -30. && p.x >= x {
                    let upstream = body.x - nose.x * aft - nose.z.abs() * width * 0.5;
                    let waiting_bow = x - 2.38 * TILE - bow;
                    assert!(
                        upstream - waiting_bow > 0.25,
                        "{p:?}: {upstream} {waiting_bow}"
                    );
                }
            };
            run(&[grid(-46., -34.), corner, center], bay, None, check);
            run(
                &[center, corner, grid(46., -34.)],
                Stall {
                    arriving: false,
                    ..bay
                },
                None,
                check,
            );
        }
    }

    #[test]
    fn waiting_boat_backs_out_whether_called_forward_or_leaving_early() {
        let waiting = vec3(-42., 0., -22.);
        let mouth = vec3(-42., 0., -34.);
        let next = Stall {
            center: vec3(-30., 0., -14.),
            out: Vec3::NEG_Z,
            arriving: true,
            fit: traffic::fit(Speedboat, None),
        };
        for assignment in [Some(next), None] {
            let mut guide = Guide::default();
            let cells = [
                mouth - Vec3::X * TILE,
                mouth,
                mouth + Vec3::Z * TILE,
                waiting - Vec3::Z * TILE,
                waiting,
                waiting - Vec3::Z * TILE,
                mouth + Vec3::Z * TILE,
                mouth,
                mouth + Vec3::X * TILE,
            ];
            let mut body = cells[0];
            let mut nose = Vec3::X;
            for (i, pair) in cells.windows(2).enumerate() {
                let leg = Leg {
                    start: pair[0],
                    end: pair[1],
                    next: cells.get(i + 2).copied().filter(|_| i != 3),
                };
                let stall = if i < 4 { None } else { assignment };
                for j in 0..=20 {
                    let p = pair[0].lerp(pair[1], j as f32 / 20.);
                    let (pos, bow) = guide.sample(p, nose, Some(leg), stall, Speedboat).unwrap();
                    assert!(pos.distance(body) < 0.545 && nose.dot(bow) > 0.99);
                    if pos.z > -29.99 {
                        assert!(bow.dot(Vec3::Z) > 0.9999);
                    }
                    (body, nose) = (pos, bow);
                }
            }
            assert!(nose.dot(Vec3::X) > 0.9999);
        }
    }

    #[test]
    fn campers_pull_through_every_shoreside_bay_on_their_wheels() {
        let grid = |x, z| vec3(x, 0., z);
        let (front, aft, width) = traffic::bounds(CamperVan);
        let fit = traffic::fit(CamperVan, None);
        for x in [-22., -10., 2., 14., 26., 38.] {
            let center = grid(x, 10.);
            let bay = Stall {
                center,
                out: Vec3::Z,
                arriving: true,
                fit,
            };
            let check = |_: Vec3, body: Vec3, nose: Vec3| {
                let lateral = nose.cross(Vec3::Y);
                for axle in [fit.front, fit.rear] {
                    let wheel = body - nose * axle.z;
                    assert!(wheel.x + lateral.x.abs() * axle.x + 0.13 < 48.);
                }
                // The six charge cabinets sit one cell to the west of
                // the bay centres. Include all four corners of each sill.
                for pad in [-26., -14., -2., 10., 22., 34.] {
                    let delta = grid(pad, 10.) - body;
                    let along = delta.dot(-nose);
                    let separation = along - along.clamp(front, aft);
                    let across = (delta.dot(lateral).abs() - width * 0.5).max(0.);
                    assert!(separation.hypot(across) > 1.7);
                }
            };
            run(&[grid(-46., 34.), grid(x, 34.), center], bay, None, check);
            for waiting in [-38., -30.] {
                let queue = grid(waiting, 22.);
                run(
                    &[
                        grid(-46., 34.),
                        grid(waiting, 34.),
                        queue,
                        grid(x, 22.),
                        center,
                    ],
                    bay,
                    Some(queue),
                    check,
                );
            }
            run(
                &[center, grid(x, -2.), grid(46., -2.), grid(46., 34.)],
                Stall {
                    arriving: false,
                    ..bay
                },
                None,
                check,
            );
        }
    }
}
