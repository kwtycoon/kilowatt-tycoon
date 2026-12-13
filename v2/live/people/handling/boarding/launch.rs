//! A reversible transfer through the lowered starboard gunwale. Keep the
//! feet facing the bow until the crew has a stable foothold on the pontoon.
use super::*;

impl Passage {
    pub(super) fn launch(&self, t: f32) -> Route {
        let d = self.door;
        let [left, right] = self.pedals;
        let [a, b] = self.pavement;
        // Gunwale top is teak at sill height. The narrow gap between the
        // rubber rail and finger lies between the two right-foot holds.
        let first = d.ground + vec3(-0.207, 0., -0.114);
        let deck = vec3(d.seat.x + 0.147, left.y, d.sill.z - 0.227);
        let sill = d.sill - Vec3::X * 0.058;
        let leading = path(
            t,
            &[
                (0.067, right),
                (0.183, d.sill + vec3(-0.223, 0.052, -0.219)),
                (0.267, d.sill),
                (0.363, d.sill),
                (0.503, first),
                (0.814, first),
                (0.958, b),
            ],
            0.085,
        );
        let trailing = path(
            t,
            &[
                (0.272, left),
                (0.352, deck),
                (0.508, deck),
                (0.558, d.sill + vec3(-0.199, 0.041, -0.126)),
                (0.606, sill),
                (0.65, sill),
                (0.805, a),
            ],
            0.101,
        );
        // Move the hips off the cushion before standing. Sit back a little
        // for the drop from the sill and turn towards the hull at rest.
        let level = self.upright.y;
        let pelvis = path(
            t,
            &[
                (0.062, self.hip),
                (
                    0.265,
                    self.hip + (d.sill - self.hip) * vec3(0.44, 0., 0.625),
                ),
                (
                    0.385,
                    d.sill.with_y(self.hip.y + 0.063) - vec3(0.185, 0., 0.027),
                ),
                (0.56, d.sill.with_y(level - 0.111) + vec3(0.18, 0., -0.097)),
                (
                    0.687,
                    d.sill.with_y(level - 0.086) + vec3(0.321, 0., -0.045),
                ),
                (0.816, self.upright - vec3(0.137, 0.027, -0.01)),
                (0.963, self.upright),
            ],
            0.,
        );
        let brace = window(t, 0.048, 0.276, 0.355, 0.558);
        Route {
            pelvis,
            shoes: [trailing, leading],
            yaw: PI - 0.235 * window(t, 0.073, 0.257, 0.46, 0.625)
                + FRAC_PI_2 * ease(t, 0.596, 0.933),
            pitch: 0.853 * brace + 0.188 * window(t, 0.38, 0.502, 0.652, 0.853),
            roll: 0.183 * brace - 0.074 * window(t, 0.504, 0.61, 0.67, 0.825),
            rise: ease(t, 0.286, 0.675),
        }
    }
}

// Change headings only during the swing of the corresponding shoe.
pub(super) fn heading(t: f32, left: bool) -> f32 {
    let inside = if left {
        ease(t, 0.65, 0.805)
    } else {
        0.17 * ease(t, 0.363, 0.503) + 0.83 * ease(t, 0.814, 0.958)
    };
    PI + FRAC_PI_2 * inside
}

// Curl the fingers round the 30 mm upright immediately below the curved
// windscreen handle. The left hand releases the helm only once this hand
// has taken the load. Release before transferring weight to the pier.
pub(super) fn brace(body: &mut Body, chassis: Transform, d: Doorway, t: f32) {
    let weight = window(t, 0.097, 0.258, 0.362, 0.485);
    if weight <= 0. {
        return;
    }
    let rail = chassis.mul_transform(placed(d.grab - Vec3::Y * 0.061, Quat::from_rotation_y(PI)));
    let mut grip = body.around(RIGHT, rail, false, 0.015);
    let wrist = grip.wrist.translation;
    body.shoulder(RIGHT, wrist, weight);
    let i = RIGHT.arm;
    let reach = body.b[i].distance(body.b[i + 1]) + body.b[i + 1].distance(body.b[i + 2]);
    let shoulder = body.j[i].translation;
    grip.wrist.translation = shoulder + (wrist - shoulder).clamp_length_max(reach);
    body.arm(RIGHT, grip, weight);
}

#[cfg(test)]
#[test]
fn each_crossing_has_a_stationary_support_foot_and_clears_the_gap() {
    let kind = VehicleType::Speedboat;
    let d = door(kind, None);
    let seat = traffic::driver_seat(kind).unwrap();
    let passage = Passage {
        kind,
        door: d,
        hip: seat.hip + Vec3::Y * 0.153,
        pedals: seat.foot,
        upright: d.ground + Vec3::Y * 0.926,
        pavement: [
            d.ground + vec3(-0.107, 0., 0.138),
            d.ground + vec3(0.035, 0., -0.138),
        ],
    };
    // Sample both ends of each short interval. A planted shoe cannot
    // slide or swivel while the other crosses from one surface to another.
    for i in 0..500 {
        let t = i as f32 / 500.;
        let u = (i + 1) as f32 / 500.;
        let here = passage.launch(t);
        let next = passage.launch(u);
        let mut support = false;
        for (index, foot) in here.shoes.into_iter().enumerate() {
            if (1.08..1.27).contains(&foot.x) {
                assert!(foot.y > d.sill.y, "step into the gap at {t}: {foot}");
            }
            let surface = if foot.x >= 1.27 {
                d.ground.y
            } else if foot.x >= 0.812 {
                d.sill.y
            } else {
                seat.foot[index].y
            };
            support |= (foot.y - surface).abs() < 1e-5
                && foot.distance(next.shoes[index]) < 1e-5
                && (heading(t, index == 0) - heading(u, index == 0)).abs() < 1e-5;
        }
        assert!(support, "both feet moving at {t}");
    }
}
