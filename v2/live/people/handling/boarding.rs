//! Reversible routes from fixed controls to the pavement. Positions in this
//! file use chassis metres (-Z nose), except where explicitly converted.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI};
use traffic::access::{Doorway, door};

mod ladder;
mod launch;

pub(crate) fn door_open(kind: VehicleType, t: f32) -> f32 {
    if kind.is_quarry() {
        // A powered slider stays open until both boots clear the cab.
        window(t, 0.038, 0.159, 0.352, 0.486)
    } else {
        window(t, 0.07, 0.24, 0.80, 0.96)
    }
}

fn window(t: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    ease(t, a, b) * (1. - ease(t, c, d))
}

/// A plateau is a planted shoe. It remains at a fixed patch of the chassis
/// or the pavement as the passenger's pelvis and orientation move past it.
fn path(t: f32, points: &[(f32, Vec3)], lift: f32) -> Vec3 {
    for pair in points.windows(2) {
        let [(a, p), (b, q)] = [pair[0], pair[1]];
        if t <= b {
            let s = ease(t, a, b);
            let arch = 4. * s * (1. - s);
            return p.lerp(q, s) + Vec3::Y * arch * lift.min(p.distance(q) * 0.30);
        }
    }
    points[points.len() - 1].1
}

struct Route {
    pelvis: Vec3,
    shoes: [Vec3; 2],
    yaw: f32,
    pitch: f32,
    roll: f32,
    rise: f32,
}

struct Passage {
    kind: VehicleType,
    door: Doorway,
    hip: Vec3,
    pedals: [Vec3; 2],
    upright: Vec3,
    pavement: [Vec3; 2],
}

impl Passage {
    // A shoe may turn during a swing but must keep its heading while loaded
    // on the pedal, step or pavement, independently of pelvic rotation.
    fn heading(&self, t: f32, s: Side) -> f32 {
        let left = s.s > 0.;
        match self.kind {
            VehicleType::Speedboat => launch::heading(t, left),
            k if k.is_quarry() => ladder::heading(t, left),
            VehicleType::Motorcycle | VehicleType::Scooter | VehicleType::Snowmobile => {
                let after = if left {
                    ease(t, 0.742, 0.969)
                } else {
                    ease(t, 0.551, 0.743)
                };
                PI - FRAC_PI_2 * after
            }
            VehicleType::Bus => {
                let (across, aisle, step, curb) = if left {
                    (
                        (0.185, 0.302),
                        (0.379, 0.498),
                        (0.575, 0.681),
                        (0.783, 0.91),
                    )
                } else {
                    ((0.083, 0.187), (0.30, 0.396), (0.49, 0.595), (0.696, 0.8))
                };
                let turn = |(a, b)| ease(t, a, b);
                PI - FRAC_PI_2 * (turn(across) + turn(aisle) + turn(curb))
                    + 0.55 * (turn(step) - turn(curb))
            }
            _ => {
                let (outward, inside) = if left {
                    (ease(t, 0.19, 0.445), ease(t, 0.674, 0.807))
                } else {
                    (ease(t, 0.335, 0.45), ease(t, 0.52, 0.69))
                };
                PI + 0.45 * outward - (FRAC_PI_2 + 0.45) * inside
            }
        }
    }

    // Lead with the outside foot. A truck's high sill needs a planted
    // intermediate step and a hand on the grab rail to lower the body.
    fn cab(&self, t: f32) -> Route {
        let d = self.door;
        let [left, right] = self.pedals;
        let [a, b] = self.pavement;
        let high = d.step.is_some();
        // On a tractor the door lies forward of the rear wheel arch.
        let z = if self.kind == VehicleType::Tractor {
            d.sill.z + 0.049
        } else if !high {
            d.sill.z - 0.05
        } else {
            d.seat.z
        };
        let edge = vec3(d.sill.x, self.hip.y + 0.022, z);
        let swing = vec3(d.seat.x - 0.05, d.sill.y + 0.088, d.sill.z - 0.117);
        let landing = d.step.unwrap_or_else(|| a + vec3(0.133, 0., 0.01));
        let mut first = path(
            t,
            &[
                (0.19, left),
                (0.32, swing),
                (0.398, d.sill + vec3(0., 0.068, 0.032)),
                (0.528, landing),
                (0.674, landing),
                (0.807, a),
            ],
            0.045,
        );
        let mut other = path(
            t,
            &[
                (0.335, right),
                (0.45, swing - Vec3::Z * 0.092),
                (0.553, d.sill + vec3(0., 0.058, 0.114)),
                (0.69, b),
            ],
            0.052,
        );
        if high {
            // Clear the upper treads before descending. Without this
            // outward arc the boot and shin take a shortcut through them.
            let swing = |p: Vec3, u: f32, width: f32| {
                let outward = 4. * u * (1. - u);
                p - Vec3::X * (width * outward)
            };
            first = swing(first, ease(t, 0.398, 0.528), 0.135);
            other = swing(other, ease(t, 0.553, 0.69), 0.146);
            if self.kind == VehicleType::Tractor {
                other.z = other.z.lerp(0.085, window(t, 0.471, 0.54, 0.625, 0.69));
            }
        }
        let rise = ease(t, 0.448, 0.793);
        let transfer = if high {
            self.upright.lerp(edge, 0.37) + Vec3::Y * 0.077
        } else {
            self.upright.lerp(edge, 0.42) - Vec3::Y * 0.12
        };
        let pelvis = path(
            t,
            &[
                (0.17, self.hip),
                (0.343, self.hip.lerp(edge, 0.31)),
                (0.495, edge),
                (0.638, transfer),
                (0.792, self.upright),
            ],
            0.,
        );
        let outward = window(t, 0.155, 0.463, 0.464, 0.694);
        let close = window(t, 0.70, 0.815, 0.942, 1.);
        Route {
            pelvis,
            shoes: [first, other],
            yaw: PI + outward * 1.14 - FRAC_PI_2 * ease(t, 0.588, 0.838),
            pitch: 0.47 * window(t, 0.118, 0.418, 0.531, 0.772) + close * 0.144,
            roll: -0.136 * window(t, 0.135, 0.335, 0.441, 0.69),
            rise,
        }
    }

    // The bus door is opposite the seat. Step across the front platform,
    // turn down the aisle, then descend one step at a time through the door.
    fn bus(&self, t: f32) -> Route {
        let d = self.door;
        let deck = d.sill.y;
        let height = deck + self.upright.y - 0.084;
        let [a, b] = self.pavement;
        let lead = vec3(0.164, deck, -0.594);
        let inside = vec3(0.623, deck, 0.307);
        let step = d.step.unwrap();
        let left = path(
            t,
            &[
                (0.185, self.pedals[0]),
                (0.302, lead),
                (0.379, lead),
                (0.498, inside),
                (0.575, inside),
                (0.681, step),
                (0.783, step),
                (0.91, a),
            ],
            0.091,
        );
        let turn = vec3(0.416, deck, -0.353);
        let sill = d.sill + Vec3::Z * 0.041;
        let right = path(
            t,
            &[
                (0.083, self.pedals[1]),
                (0.187, vec3(-0.13, deck, -0.653)),
                (0.30, vec3(-0.13, deck, -0.653)),
                (0.396, turn),
                (0.49, turn),
                (0.595, sill),
                (0.696, sill),
                (0.8, b),
            ],
            0.083,
        );
        let pelvis = path(
            t,
            &[
                (0.076, self.hip),
                (0.177, vec3(-0.245, height - 0.153, -0.623)),
                (0.343, vec3(0.32, height, -0.484)),
                (0.478, vec3(0.546, height, 0.086)),
                (0.602, vec3(0.733, height - 0.057, 0.681)),
                (0.708, step + Vec3::Y * (self.upright.y - 0.162)),
                (0.90, self.upright),
            ],
            0.,
        );
        Route {
            pelvis,
            shoes: [left, right],
            yaw: PI
                - FRAC_PI_2
                    * (ease(t, 0.027, 0.205) + ease(t, 0.296, 0.446) - ease(t, 0.493, 0.68)
                        + 2. * ease(t, 0.655, 0.90)),
            pitch: 0.27 * window(t, 0.019, 0.15, 0.185, 0.32)
                + 0.182 * window(t, 0.53, 0.64, 0.72, 0.90),
            roll: 0.05 * window(t, 0.51, 0.62, 0.735, 0.93),
            rise: ease(t, 0.134, 0.352),
        }
    }

    // A step-through scooter leaves a gap in front of the saddle. On a
    // motorcycle the trailing boot has to clear the pillion from behind.
    fn bike(&self, t: f32) -> Route {
        let [a, b] = self.pavement;
        let scooter = self.kind == VehicleType::Scooter;
        let planted = vec3(
            if self.kind == VehicleType::Snowmobile {
                -0.48
            } else {
                -0.391
            },
            0.,
            if scooter { 0.272 } else { 0.103 },
        );
        let left = path(
            t,
            &[
                (0.027, self.pedals[0]),
                (0.252, planted),
                (0.742, planted),
                (0.969, a),
            ],
            0.062,
        );
        let right = if scooter {
            path(
                t,
                &[
                    (0.257, self.pedals[1]),
                    (0.451, vec3(0.026, 0.496, -0.069)),
                    (0.591, vec3(-0.303, 0.425, -0.076)),
                    (0.743, b),
                ],
                0.048,
            )
        } else {
            path(
                t,
                &[
                    (0.193, self.pedals[1]),
                    (0.317, vec3(0.33, 0.68, 0.476)),
                    (0.489, vec3(0.017, 1.058, 0.57)),
                    (0.604, vec3(-0.373, 0.839, 0.548)),
                    (0.759, b),
                ],
                0.094,
            )
        };
        let sway = window(t, 0.039, 0.331, 0.535, 0.815);
        let hip = self.door.seat + vec3(-0.263, 0.165, -0.054);
        let pelvis = path(
            t,
            &[
                (0.022, self.hip),
                (0.259, vec3(-0.108, 0.934, self.hip.z)),
                (0.48, hip),
                (0.742, self.upright + vec3(0.125, -0.057, 0.051)),
                (0.939, self.upright),
            ],
            0.,
        );
        Route {
            pelvis,
            shoes: [left, right],
            yaw: PI - FRAC_PI_2 * ease(t, 0.566, 0.94),
            pitch: sway * if scooter { 0.271 } else { 0.514 },
            roll: -0.157 * sway,
            rise: ease(t, 0.064, 0.867),
        }
    }
}

fn latch(pose: &mut Body, side: Side, point: Vec3, power: f32) {
    if power <= 0. {
        return;
    }
    let i = side.arm;
    let from = pose.j[i].translation;
    let dir = (point - from + Vec3::Y * 0.125).normalize_or(Vec3::Z);
    let inward = -Vec3::X * side.s;
    let orientation = pose.palm(side, dir, inward - Vec3::Y * 0.39);
    let offset = orientation * (pose.b[side.knuckle] - pose.b[i + 2]);
    let target = point - offset;
    let length = pose.b[i].distance(pose.b[i + 1]) + pose.b[i + 1].distance(pose.b[i + 2]);
    // Release a swinging panel as it leaves the hand's reach.
    let delta = target - from;
    let contact = 1. - ease(delta.length() - length, 0.016, 0.184);
    let wrist = from + delta.clamp_length_max(length * 1.025);
    pose.arm(
        side,
        Hand {
            wrist: placed(wrist, orientation),
            curl: 0.88,
            tip: 0.64,
        },
        power * contact,
    );
}

#[allow(clippy::too_many_arguments)]
pub(in super::super) fn board(
    skin: &Skin,
    look: u8,
    kind: VehicleType,
    entity: Entity,
    body: Transform,
    stand: Transform,
    t: f32,
    motion: &Motion,
) -> (Transform, Pose) {
    let seated = cabin::driver(kind, entity, body, look);
    let bike = seated.is_none();
    let (start, seat) = seated.map(|(r, s)| (r, Some(s))).unwrap_or((
        placed(body.translation, body.rotation * Quat::from_rotation_y(PI)),
        None,
    ));
    let mut sitting = Motion::new(start.translation, motion.time);
    sitting.cabin = seat;
    sitting.steering = motion.steering;
    sitting.impatience = motion.impatience;
    let role = if bike {
        Role::Rider(kind, look)
    } else {
        Role::Cabin(look)
    };
    let seated = sitting.solve(role, &skin.bind);
    if t <= 0. {
        return (start, seated);
    }
    let mut traveller = Body::new(skin);
    traveller.stand();
    if t >= 1. {
        return (stand, traveller.pose());
    }
    let d = door(kind, traffic::passenger(kind, entity));
    let at = |root: Transform, p: Vec3| local(body, root.transform_point(p));
    let passage = Passage {
        kind,
        door: d,
        hip: at(start, seated.joints[0].translation),
        pedals: [LEFT, RIGHT].map(|s| {
            at(
                start,
                seated.joints[s.leg + 2].translation - Vec3::Y * skin.bind[s.leg + 2].y,
            )
        }),
        upright: at(stand, traveller.j[0].translation),
        pavement: [LEFT, RIGHT].map(|s| at(stand, traveller.sole(s).translation)),
    };
    let bus = kind == VehicleType::Bus;
    let boat = kind == VehicleType::Speedboat;
    let route = if bike {
        passage.bike(t)
    } else if bus {
        passage.bus(t)
    } else if kind.is_quarry() {
        passage.climb(t)
    } else if boat {
        passage.launch(t)
    } else {
        passage.cab(t)
    };
    let transfer = leave_controls(t);
    let scale = start.scale.lerp(stand.scale, route.rise);
    // Transfer the root off the seat before the pavement shadow fades in.
    // The pelvis trajectory remains independent of this reference plane.
    let floor = start
        .translation
        .y
        .lerp(stand.translation.y, ease(t, 0.18, 0.45));
    let rotation = (body.rotation * Quat::from_rotation_y(route.yaw))
        .slerp(stand.rotation, ease(t, 0.842, 0.987));
    let mut center = start
        .translation
        .lerp(body.transform_point(route.pelvis), transfer);
    center.y = floor;
    let root = placed(center, rotation).with_scale(scale);
    let here = |p| local(root, body.transform_point(p));
    let mut hip = here(route.pelvis);
    let feet = route.shoes.map(here);
    // Keep both legs within the skin's reach as weight changes feet.
    for (s, foot) in [LEFT, RIGHT].into_iter().zip(feet) {
        let i = s.leg;
        let b = &skin.bind;
        let length = b[i].distance(b[i + 1]) + b[i + 1].distance(b[i + 2]);
        let delta = hip + b[i] - b[0] - foot - Vec3::Y * b[i + 2].y;
        hip -= (delta - delta.clamp_length_max(length * 1.015)).clamp_length_max(0.142)
            * window(t, 0.20, 0.33, 0.81, 0.966);
    }
    // Turn with the panel and lower the torso to the latch on compact cars.
    let panel = here(d.handle_at(door_open(kind, t)));
    let close = if d.hinged && !kind.is_quarry() {
        window(t, 0.667, 0.814, 0.936, 1.)
    } else {
        0.
    };
    let turn = Quat::from_rotation_y(panel.x.atan2(panel.z).clamp(0., 1.08) * close)
        * Quat::from_rotation_z(route.roll)
        * Quat::from_rotation_x(route.pitch + 0.156 * close);
    hip.y -= (hip.y - panel.y + 0.032).clamp(0., 0.23) * close;
    traveller.lean(hip - traveller.j[0].translation, turn);
    let raised = if bike {
        window(t, 0.192, 0.33, 0.545, 0.757)
    } else {
        0.
    };
    for (s, foot) in [LEFT, RIGHT].into_iter().zip(feet) {
        let far = if s.s < 0. { raised } else { 0. };
        let pole = vec3(
            s.s * (0.055 + 0.24 * (1. - route.rise) + far * 1.5),
            far * 0.66,
            1.,
        );
        let heading = passage.heading(t, s);
        let shoe = placed(
            foot,
            rotation.inverse()
                * body.rotation
                * Quat::from_rotation_y(heading + s.s * 0.051)
                * Quat::from_rotation_x(far * 0.42),
        );
        let knee = Quat::from_rotation_y((heading - route.yaw) * 0.51) * pole;
        traveller.leg(s, shoe, knee);
        traveller.relax(s);
        if !bike {
            // Keep the hands over the thighs as the outside arm clears
            // the door jamb. Dropping a hand to the side here would take
            // the fingers down through the cushion or the rear panel.
            let wrist = traveller.j[s.arm].translation + vec3(0.012 * s.s, -0.287, 0.198);
            let hand = Hand {
                wrist: placed(
                    wrist,
                    traveller.palm(s, vec3(-0.28 * s.s, -0.57, 0.79), vec3(-s.s, -0.42, 0.)),
                ),
                curl: 0.26,
                tip: 0.18,
            };
            let until = if bus { 0.29 } else { 0.56 };
            traveller.arm(s, hand, window(t, 0.012, 0.128, until, until + 0.17));
        }
        let let_go = if boat {
            if s.s > 0. {
                ease(t, 0.193, 0.326)
            } else {
                ease(t, 0.046, 0.175)
            }
        } else if bike {
            if s.s > 0. {
                ease(t, 0.49, 0.763)
            } else {
                ease(t, 0.175, 0.425)
            }
        } else if s.s > 0. || bus {
            ease(t, 0., 0.069)
        } else {
            ease(t, 0.19, 0.362)
        };
        if let_go < 1. {
            let fixed = seated.joints[s.arm + 2];
            let wrist = relative(root, start.mul_transform(fixed));
            let hand = Hand {
                wrist,
                curl: 1.16,
                tip: 1.16,
            };
            traveller.arm(s, hand, 1. - let_go);
        }
    }

    if kind.is_quarry() {
        ladder::brace(&mut traveller, relative(root, body), kind, panel, t);
    } else if d.hinged {
        latch(
            &mut traveller,
            LEFT,
            panel,
            window(t, 0.008, 0.07, 0.128, 0.232),
        );
        let grab = if d.step.is_some() { LEFT } else { RIGHT };
        latch(
            &mut traveller,
            grab,
            here(if d.step.is_some() {
                d.grab
            } else {
                d.grab + vec3(-0.068, 0., -0.045)
            }),
            window(t, 0.241, 0.357, 0.482, 0.683),
        );
        latch(
            &mut traveller,
            LEFT,
            panel,
            window(t, 0.674, 0.816, 0.946, 1.),
        );
    } else if bus {
        latch(
            &mut traveller,
            LEFT,
            here(d.grab),
            window(t, 0.483, 0.53, 0.672, 0.795),
        );
    } else if boat {
        launch::brace(&mut traveller, relative(root, body), d, t);
    }
    let gaze = if kind.is_quarry() {
        here(d.handle).lerp(here(d.ground), ease(t, 0.11, 0.32))
    } else if boat {
        here(d.grab)
            .lerp(here(d.sill), ease(t, 0.105, 0.267))
            .lerp(here(d.ground), ease(t, 0.28, 0.456))
    } else if bike {
        here(d.handle)
    } else if d.hinged {
        here(d.sill).lerp(panel, ease(t, 0.58, 0.76))
    } else {
        here(d.sill)
    };
    traveller.gaze(gaze, window(t, 0., 0.108, 0.737, 1.) * 0.61);
    // Keep the existing moving cabin pose at t=0, including steering and
    // the rider's helmet anchor. Whole-body blending is confined to release.
    for (j, previous) in traveller.j.iter_mut().zip(seated.joints) {
        *j = blend(previous, *j, transfer);
    }
    (root, traveller.pose())
}
