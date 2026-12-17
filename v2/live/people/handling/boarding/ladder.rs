//! Leave the sliding door backwards, then descend facing the machine.
//! The charging visit runs the same transfer in reverse on departure.
use super::*;
use traffic::quarry::ladder;

const EDGE: f32 = 0.323;
const LANDED: f32 = 0.947;

pub(super) fn heading(t: f32, left: bool) -> f32 {
    let release = if left { (0.089, 0.236) } else { (0.174, EDGE) };
    PI - FRAC_PI_2 * ease(t, release.0, release.1)
}

fn stride(t: f32, steps: usize) -> f32 {
    (t - EDGE).max(0.) * steps as f32 / (LANDED - EDGE)
}

impl Passage {
    pub(super) fn climb(&self, t: f32) -> Route {
        let frame = ladder(self.kind);
        let top = frame.rungs + 1;
        let count = top + 1; // Bring the trailing boot to the ground.
        let phase = stride(t, count);
        let deck = frame.tread(top);
        let sill = self.door.sill;

        let shoes = std::array::from_fn(|i| {
            let side = [LEFT, RIGHT][i].s;
            let boot = |rung: usize| {
                if rung == 0 {
                    self.pavement[i]
                } else {
                    frame.tread(rung)
                        - vec3(if rung == top { 0.023 } else { 0.089 }, 0., side * 0.127)
                }
            };
            if t < EDGE {
                let delay = i as f32 * 0.085;
                return path(
                    t,
                    &[
                        (0.079 + delay, self.pedals[i]),
                        (0.154 + delay, sill + vec3(0.047, 0.089, -0.135 * side)),
                        (0.238 + delay, boot(top)),
                    ],
                    0.052,
                );
            }
            // On each stride one foot supports the body while the other
            // clears the stair nosings. Never tween through a steel tread.
            let mut shoe = boot(top);
            for k in (i..count).step_by(2) {
                let u = ease(phase - k as f32, 0.043, 0.926);
                if u == 0. {
                    break;
                }
                let next = boot(top.saturating_sub(k + 1));
                let clearance = 4. * u * (1. - u);
                shoe = shoe.lerp(next, u) + vec3(-0.302, 0.028, 0.) * clearance;
            }
            shoe
        });
        // Tuck under the car roof, rotate out through the opening, then
        // transfer weight downwards with the descending boot. Take a short
        // step away from the frame once the first foot reaches the apron.
        let height = self.upright.y;
        let rim = deck + vec3(-0.298, height - 0.141, 0.);
        let inside = sill.with_y(sill.y + height - 0.242);
        let pelvis = if t < EDGE {
            path(
                t,
                &[
                    (0.064, self.hip),
                    (0.143, self.hip.lerp(inside, 0.525)),
                    (0.207, inside),
                    (EDGE, rim),
                ],
                0.012,
            )
        } else {
            let bin = phase.floor();
            let load = (bin + ease(phase - bin, 0.11, 0.924)).min(top as f32);
            let low = rim - Vec3::Y * (load * deck.y / top as f32);
            let grip = ease(phase, 0., 0.62) * (1. - ease(phase, count as f32 - 2., count as f32));
            let shift = vec3(-0.117, 0., 0.039 * (phase * PI).sin()) * grip;
            (low + shift).lerp(self.upright, ease(phase, top as f32 - 0.44, count as f32))
        };
        Route {
            pelvis,
            shoes,
            yaw: PI - FRAC_PI_2 * ease(t, 0.095, 0.282),
            pitch: 0.447 * window(t, 0.06, 0.16, 0.248, 0.357)
                + 0.166 * window(t, 0.261, 0.394, 0.872, 1.),
            roll: -0.091 * window(t, 0.102, 0.177, 0.247, EDGE),
            rise: ease(t, 0.177, EDGE),
        }
    }
}

pub(super) fn brace(body: &mut Body, vehicle: Transform, kind: VehicleType, handle: Vec3, t: f32) {
    latch(body, LEFT, handle, window(t, 0.006, 0.038, 0.077, 0.134));
    let frame = ladder(kind);
    let top = frame.rungs + 1;
    let stride_height = frame.center.y / top as f32;
    let phase = stride(t, top + 1);
    for (i, side) in [LEFT, RIGHT].into_iter().enumerate() {
        // Reach for the yellow return first. Walk each hand down its rail
        // while the opposite hand remains planted on the previous hold.
        let mut height = frame.center.y + 0.719;
        let mut release = 0.;
        for k in (i..top).step_by(2) {
            let u = ease(phase - k as f32, 0., 0.73);
            let below = frame.center.y - (k + 1) as f32 * stride_height;
            let target = (below + 1.208).min(frame.center.y + 0.719);
            let travel = (height - target).abs();
            release += 4. * u * (1. - u) * travel.min(0.48) * 0.21;
            height = height.lerp(target, u);
        }
        let rail = frame.rail(-side.s, height) - Vec3::X * release;
        let hold = if i == 0 {
            window(t, 0.159, 0.292, 0.814, 0.948)
        } else {
            window(t, 0.188, 0.311, 0.857, 0.995)
        };
        latch(body, side, vehicle.transform_point(rail), hold);
    }
}
