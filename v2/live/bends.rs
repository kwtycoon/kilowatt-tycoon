//! Continuous road-space poses from Northstar's cardinal route. Keep the
//! gameplay cell, reservations and timing authoritative, including stops
//! when another driver has the right of way.
use super::bay;
use bevy::prelude::*;
use kilowatt_tycoon::components::VehicleType;
use std::f32::consts::FRAC_PI_2;
mod freight;
mod marina;

const TILE: f32 = bay::PITCH;
const EPS: f32 = 0.001;

/// Lateral lead needed to centre a trailing axle after a sin² steering
/// correction. Integrate its exponential response over the remaining run.
pub(super) fn alignment_swing(length: f32, drawbar: f32, sideways: f32) -> f32 {
    let ratio = length / drawbar;
    let gain = 2. * drawbar * (1. + (ratio / std::f32::consts::TAU).powi(2)) / ratio.exp_m1();
    gain * sideways
}

#[derive(Clone, Copy)]
pub(super) struct Leg {
    pub start: Vec3,
    pub end: Vec3,
    pub next: Option<Vec3>,
}

impl Leg {
    fn direction(self) -> Vec3 {
        (self.end - self.start).normalize_or_zero()
    }

    fn turn(self) -> Option<Vec3> {
        let exit = (self.next? - self.end).try_normalize()?;
        (exit.dot(self.direction()).abs() < EPS).then_some(exit)
    }

    // Average the polyline over a moving interval [-r, r] in route
    // distance. Its integral is piecewise quadratic. Both ends can
    // contribute at once, so consecutive corners form one lane change.
    fn rounded(self, point: Vec3, incoming: Vec3, radius: f32) -> (Vec3, Vec3) {
        let along = self.direction();
        let s = (point - self.start).dot(along);
        let e = (self.end - point).dot(along);
        let first = if incoming.dot(along).abs() < EPS && incoming != Vec3::ZERO {
            along - incoming
        } else {
            Vec3::ZERO
        };
        let last = self.turn().unwrap_or(along) - along;
        let a = (1. - s / radius).clamp(0., 1.);
        let b = (1. - e / radius).clamp(0., 1.);
        let body = point + 0.25 * radius * (first * a * a + last * b * b);
        let tangent = along + 0.5 * (last * b - first * a);
        (body, tangent.normalize_or_zero())
    }
}

/// When reversing, turn the rear away from the exit. Bring the vehicle to
/// rest pointing down the lane, then accelerate in the forward gear.
#[derive(Clone, Copy)]
struct Reverse {
    at: Vec3,
    incoming: Vec3,
    outgoing: Vec3,
    radius: f32,
}

impl Reverse {
    fn sample(self, point: Vec3) -> Option<(Vec3, Vec3)> {
        let r = self.radius;
        let offset = point - self.at;
        let a = offset.dot(self.incoming);
        let b = offset.dot(self.outgoing);
        if !(-r..=EPS).contains(&a) || !(-EPS..=r).contains(&b) || a.abs().min(b.abs()) > EPS {
            return None;
        }
        if a + b >= 0. {
            let t = (b / r).clamp(0., 1.);
            return Some((
                self.at + self.outgoing * r * (t * t * (5. - 3. * t) - 1.),
                self.outgoing,
            ));
        }
        let t = 1. + a / r;
        let (sin, cos) = (FRAC_PI_2 * t * (1. + t - t * t)).sin_cos();
        Some((
            self.at + r * (self.incoming * (sin - 1.) - self.outgoing * (1. - cos)),
            self.incoming * cos - self.outgoing * sin,
        ))
    }
}

/// A bay with no clear approach from the aisle is reached from the
/// adjacent lane. Join the last two segments in a single lateral shift.
/// Play the same curve backwards when reversing out of a curbside space.
#[derive(Clone, Copy)]
struct Dock {
    center: Vec3,
    side: Vec3,
    outward: Vec3,
    leaving: bool,
}

impl Dock {
    fn distance(self, point: Vec3) -> Option<f32> {
        let delta = point - self.center;
        let across = delta.dot(self.side);
        let along = delta.dot(self.outward);
        if !(-EPS..=TILE + EPS).contains(&across)
            || !(-EPS..=TILE + EPS).contains(&along)
            || along > EPS && (across - TILE).abs() > EPS
        {
            return None;
        }
        Some((across + along).clamp(0., 2. * TILE))
    }

    fn sample(self, point: Vec3) -> Option<(Vec3, Vec3)> {
        let t = self.distance(point)? / (2. * TILE);
        let lateral = t * t * (3. - 2. * t);
        let body = self.center + TILE * (self.side * lateral + self.outward * t);
        let tangent = (self.outward + self.side * (6. * t * (1. - t))).normalize();
        Some((body, if self.leaving { tangent } else { -tangent }))
    }

    /// The island is *between* this aisle and the wheel stop. A diagonal
    /// shortcut crosses the tyre barrier. Instead trace the rear axle:
    /// pull past the cabinet, steer across the mouth, brake, then back
    /// along a tangent arc and unwind the steering before tyre contact.
    /// Through both arcs the inside and outside wheels share a turn centre.
    fn back_in(self, point: Vec3, fit: bay::Fit) -> Option<(Vec3, Vec3)> {
        let progress = 2. * TILE - self.distance(point)?;
        let away = -self.outward;
        let across = -self.side;
        let axle = fit.rear.z;
        let cut = 1.225_f32;
        let (sin, cos) = cut.sin_cos();
        let radius = (fit.rear.z - fit.front.z)
            .mul_add(1.19, 0.035)
            .clamp(2.25, 2.91);
        let rest = -axle - fit.pull_in(true);
        let line_up = rest + 0.31;
        let entry = line_up - TILE * cos / sin;
        let run = TILE + axle + entry;
        let arc = radius * cut;
        let diagonal = TILE / sin;
        let forward = run + arc + diagonal;
        let reverse = arc + line_up - rest;
        let pivot = 5.10;
        let shifting = 0.22;
        let change = progress > pivot;
        let d = if change {
            // Zero speed at both the gear change and the final stop.
            let u = ((progress - pivot - shifting) / (2. * TILE - pivot - shifting)).clamp(0., 1.);
            reverse * (1. - u * u * (3. - 2. * u))
        } else {
            // Match the incoming lane's unit speed, then brake for reverse.
            let u = progress / pivot;
            forward * u * u * (3. - 2. * u) + progress * (1. - u).powi(2)
        };
        let (start, straight, turn) = if change {
            (away * rest, line_up - rest, d - (line_up - rest))
        } else {
            (self.side * TILE - away * (TILE + axle), run, d - run)
        };
        let (s, c) = (turn.clamp(0., arc) / radius).sin_cos();
        let nose = away * c + across * s;
        let rear = start
            + away * d.min(straight)
            + radius * (away * s + across * (1. - c))
            + nose * (turn - arc).max(0.);
        let body = self.center + rear + nose * axle;
        Some((body, if change != self.leaving { -nose } else { nose }))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Stall {
    pub center: Vec3,
    pub out: Vec3,
    pub arriving: bool,
    pub fit: bay::Fit,
}

impl Stall {
    pub fn stop(self, nose: Vec3) -> Vec3 {
        self.center - self.out * self.fit.pull_in(nose.dot(self.out) > 0.)
    }

    // Remap the last part of the approach by remaining *route* distance.
    // Unit tangent at the join, zero speed as the tyre comes to rest.
    fn creep(self, point: Vec3, nose: Vec3, body: Vec3) -> Vec3 {
        let distance = point.distance(self.center);
        let u = (distance / 1.68).min(1.);
        if u >= 1. {
            return body;
        }
        let stop = self.stop(nose);
        body + (stop - self.center) * ((1. - u).powi(2) * (1. + 2. * u))
            - (body - self.center) * (1. - u).powi(2)
    }

    // When the aisle continues straight past the stall there is only one
    // tile of manoeuvring room. Ease the yaw along that whole last tile.
    fn lateral(self, point: Vec3, nose: Vec3) -> Option<(Vec3, Vec3)> {
        let rel = point - self.center;
        if rel.z.abs() > EPS || rel.x.abs() > TILE || rel.x.abs() <= EPS {
            return None;
        }
        let side = Vec3::X * rel.x.signum();
        let t = rel.x.abs() / TILE;
        let shift = if self.arriving || nose.dot(self.out) >= 0. {
            self.out
        } else {
            -self.out
        };
        let body =
            self.center + TILE * (side * (t * t * (2. - t)) + shift * (t * (1. - t).powi(2)));
        let (sin, cos) = (FRAC_PI_2 * t * t * (3. - 2. * t)).sin_cos();
        let tangent = side * sin + shift * cos;
        Some((body, if self.arriving { -tangent } else { tangent }))
    }
}

#[derive(Default)]
pub(super) struct Guide {
    last: Option<Leg>,
    incoming: Vec3,
    earlier: Vec3,
    reverse: Option<Reverse>,
    dock: Option<Dock>,
    marina: marina::Track,
}

impl Guide {
    pub fn sample(
        &mut self,
        point: Vec3,
        nose: Vec3,
        leg: Option<Leg>,
        stall: Option<Stall>,
        kind: VehicleType,
    ) -> Option<(Vec3, Vec3)> {
        // A reservation can lapse for a frame while the route cursor
        // consumes a corner. Finish that leg without snapping the rig to
        // the cell centre. Never extrapolate beyond the reserved segment.
        let Some(leg) = leg.or_else(|| {
            self.last.filter(|l| {
                kind == VehicleType::Semi
                    && point == point.clamp(l.start.min(l.end), l.start.max(l.end))
            })
        }) else {
            return self.marina.hold(point);
        };
        if self.last.map(|l| l.start) != Some(leg.start) {
            self.earlier = self.incoming;
            self.incoming = self.last.map_or(Vec3::ZERO, |prev| {
                (leg.start - prev.start).normalize_or_zero()
            });
        }
        self.last = Some(leg);
        let along = leg.direction();
        if let Some(sample) = self.marina.sample(kind, stall, leg, point, self.incoming) {
            return Some(sample);
        }
        let long = kind.footprint_length_tiles() > 1;
        if let Some(bay) = stall {
            let side_entry = bay.arriving && leg.next == Some(bay.center) && along.x.abs() < EPS;
            let side_exit = !bay.arriving && leg.start == bay.center && along.z.abs() < EPS;
            if (side_entry || side_exit)
                && let Some(turn) = leg.turn()
            {
                self.dock = Some(Dock {
                    center: bay.center,
                    side: if side_entry { -turn } else { along },
                    outward: if side_entry { -along } else { turn },
                    leaving: side_exit,
                });
            }
            if let Some(dock) = self.dock
                && dock.center == bay.center
                && dock.leaving != bay.arriving
            {
                let sample = if dock.outward.dot(bay.out) < -0.99 && !long {
                    dock.back_in(point, bay.fit)
                } else {
                    dock.sample(point)
                        .map(|(p, dir)| (bay.creep(point, nose, p), dir))
                };
                if let Some(sample) = sample {
                    self.reverse = None;
                    return Some(sample);
                }
            }
            self.dock = None;
            if (leg.end == bay.center || leg.start == bay.center)
                && let Some(sample) = bay.lateral(point, nose)
            {
                return Some((bay.creep(point, nose, sample.0), sample.1));
            }
        }
        if let Some(reverse) = self.reverse {
            if let Some((body, tangent)) = reverse.sample(point) {
                // On a one-cell exit the next bend starts before the
                // reverse manoeuvre has finished. Round the actual body
                // position so the two curves meet at the same tangent.
                if leg.start == reverse.at && along == reverse.outgoing {
                    return Some(leg.rounded(body, along, reverse.radius));
                }
                return Some((body, tangent));
            }
            self.reverse = None;
            // We may already have crossed into a new cell this frame.
            self.incoming = reverse.outgoing;
            self.earlier = Vec3::ZERO;
        }
        let radius = if long { 3.94 } else { 2.64 };
        if nose.dot(along) < -0.75
            && let Some(outgoing) = leg.turn()
            && point.distance(leg.end) <= radius
        {
            let turn = Reverse {
                at: leg.end,
                incoming: along,
                outgoing,
                radius,
            };
            self.reverse = Some(turn);
            return turn.sample(point);
        }
        let (body, tangent) = if kind == VehicleType::Semi && nose.dot(along) > -0.75 {
            leg.freight(point, self.incoming, self.earlier)
        } else {
            leg.rounded(point, self.incoming, radius)
        };
        let body = stall.map_or(body, |b| b.creep(point, nose, body));
        Some((body, tangent))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_close_turns_share_a_continuous_tangent() {
        for r in [2.64, 3.94] {
            for side in [Vec3::Z, Vec3::NEG_Z] {
                let x = Vec3::X;
                let at = Vec3::ZERO;
                let next = side * TILE;
                let segments = [
                    Leg {
                        start: -x * TILE,
                        end: at,
                        next: Some(next),
                    },
                    Leg {
                        start: at,
                        end: next,
                        next: Some(next + x * TILE),
                    },
                    Leg {
                        start: next,
                        end: next + x * TILE,
                        next: None,
                    },
                ];
                let mut prev = (segments[0].start, x);
                for (i, leg) in segments.iter().enumerate() {
                    for step in 0..=40 {
                        let p = leg.start.lerp(leg.end, step as f32 / 40.);
                        let sample = leg.rounded(p, [x, x, side][i], r);
                        assert!(prev.0.distance(sample.0) < 0.101);
                        assert!(prev.1.dot(sample.1) > 0.998);
                        if step == 0 {
                            assert!(prev.0.distance(sample.0) < 0.00001);
                            assert!(prev.1.distance(sample.1) < 0.00001);
                        }
                        prev = sample;
                    }
                }
            }
        }
    }

    #[test]
    fn lateral_stalls_enter_and_leave_aligned() {
        for side in [Vec3::X, Vec3::NEG_X] {
            for outward in [Vec3::Z, Vec3::NEG_Z] {
                for leaving in [true, false] {
                    let dock = Dock {
                        center: Vec3::ZERO,
                        side,
                        outward,
                        leaving,
                    };
                    let start = TILE * (side + outward);
                    let dir = if leaving { outward } else { -outward };
                    assert_eq!(dock.sample(start), Some((start, dir)));
                    assert_eq!(dock.sample(Vec3::ZERO), Some((Vec3::ZERO, dir)));
                    assert!(dock.sample(-side * TILE).is_none());
                }
            }
        }
    }

    #[test]
    fn one_cell_after_reversing_flows_into_the_next_bend() {
        for kind in [VehicleType::Compact, VehicleType::Bus] {
            for exit in [Vec3::Z, Vec3::NEG_Z] {
                let mut guide = Guide::default();
                let lane = Vec3::X * TILE;
                let end = lane + exit * TILE;
                let back = Leg {
                    start: Vec3::Z * TILE,
                    end: Vec3::ZERO,
                    next: Some(lane),
                };
                let mut prev = guide
                    .sample(Vec3::ZERO, Vec3::Z, Some(back), None, kind)
                    .unwrap();
                for leg in [
                    Leg {
                        start: Vec3::ZERO,
                        end: lane,
                        next: Some(end),
                    },
                    Leg {
                        start: lane,
                        end,
                        next: None,
                    },
                ] {
                    for i in 0..100 {
                        let p = leg.start.lerp(leg.end, i as f32 / 100.);
                        let sample = guide.sample(p, prev.1, Some(leg), None, kind).unwrap();
                        assert!(prev.0.distance(sample.0) < 0.12);
                        assert!(prev.1.dot(sample.1) > 0.998);
                        prev = sample;
                    }
                }
            }
        }
    }

    #[test]
    fn back_in_clears_the_stop_posts_and_curb_in_both_directions() {
        use crate::live::traffic;
        use kilowatt_tycoon::components::VehicleType::*;
        for (kind, variant) in [
            (Compact, Some(0)),
            (Sedan, Some(1)),
            (Sedan, Some(4)),
            (Suv, Some(2)),
            (Crossover, Some(3)),
            (Pickup, None),
        ] {
            let fit = traffic::fit(kind, variant);
            let (front, rear, width) = traffic::bounds(kind);
            for side in [Vec3::X, -Vec3::X] {
                for out in [Vec3::Z, -Vec3::Z] {
                    let dock = Dock {
                        center: Vec3::ZERO,
                        side,
                        outward: -out,
                        leaving: false,
                    };
                    let mut before = TILE * (side - out);
                    let mut heading = out;
                    let mut reversed = false;
                    let mut pauses = 0;
                    for i in 0..=800 {
                        let left = (800 - i) as f32 * 0.01;
                        let point = side * left.min(TILE) - out * (left - TILE).max(0.);
                        let (pos, motion) = dock.back_in(point, fit).unwrap();
                        let departure = Dock {
                            leaving: true,
                            ..dock
                        }
                        .back_in(point, fit)
                        .unwrap();
                        assert_eq!(departure, (pos, -motion));
                        let backing = motion.dot(heading) < 0.;
                        let nose = if backing { -motion } else { motion };
                        let step = pos - before;
                        if i > 0 && step.length() < 0.00001 {
                            pauses += 1;
                        }
                        if reversed != backing {
                            assert!(step.length() < 0.001 && backing);
                            reversed = backing;
                        }
                        assert!(step.length() < 0.043 && nose.dot(heading) > 0.999);
                        let right = nose.cross(Vec3::Y);
                        let nearest = |p: Vec3| {
                            let offset = p - pos;
                            let z = -offset.dot(nose);
                            vec2(
                                (offset.dot(right).abs() - 0.5 * width).max(0.),
                                z - z.clamp(front, rear),
                            )
                            .length()
                        };
                        for sign in [-1., 1.] {
                            let post = side * sign * bay::POST.x - out * (TILE - bay::POST.y);
                            assert!(nearest(post) > 0.093, "{kind:?} grazed a post at {pos:?}");
                            for axle in [fit.front, fit.rear] {
                                let hub = pos - nose * axle.z + right * (sign * axle.x);
                                let lateral = (hub.dot(side).abs() - bay::HALF_SPAN).max(0.);
                                let along = (hub.dot(out) + bay::STOP).abs();
                                let margin = lateral.hypot(along) - bay::rolling_clearance(axle.y);
                                assert!(
                                    margin > 0.025,
                                    "{kind:?} hit the kerb, margin {margin} at {pos:?}"
                                );
                            }
                            let corner = pos - front * nose + sign * 0.5 * width * right;
                            assert!(
                                corner.dot(out) < 4.28,
                                "{kind:?} left the apron at {corner:?}"
                            );
                        }
                        before = pos;
                        heading = nose;
                    }
                    assert!(pauses >= 20 && reversed);
                    assert!(before.distance(-out * fit.pull_in(true)) < 0.0001);
                    assert!(heading.dot(out) > 0.99999);
                }
            }
        }
    }

    #[test]
    fn reversing_out_lines_up_for_forward_exit_without_a_spin() {
        for radius in [2.64, 3.94] {
            let bend = Reverse {
                at: Vec3::ZERO,
                incoming: Vec3::NEG_Z,
                outgoing: Vec3::X,
                radius,
            };
            let (before, reverse) = bend.sample(Vec3::Z * 0.001).unwrap();
            let (after, forward) = bend.sample(Vec3::X * 0.001).unwrap();
            assert!(before.distance(after) < 0.001);
            assert!(reverse.dot(forward) < -0.999);
            assert_eq!(
                bend.sample(Vec3::X * radius).unwrap(),
                (Vec3::X * radius, Vec3::X)
            );
            assert!(bend.sample(Vec3::X * 4.).is_none());
        }
    }
}
