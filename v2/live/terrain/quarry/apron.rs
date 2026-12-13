//! A single slip-formed slab. Each pull-through lane has a stop line,
//! tread staining, drains and a numbered apron at the approach end.
use super::*;

const STRAW: u32 = 0xf3bb49;
const CHALK: u32 = 0xf4f2e7;

pub(super) fn build(b: &mut Block, lanes: &[Vec3]) {
    // The expansion joints are in the concrete, not paint on top.
    b.walls.block([1., -0.089, 2.], [96., 0.172, 20.], 0x675d51);
    // The two buildable shoulders are compacted hardstanding. Pins follow
    // the same four-metre grid as power and amenity footprints.
    for (mid, w, d) in [
        (vec3(0., 0., 36.), 120., 12.),
        (vec3(-52., 0., -2.), 16., 32.),
    ] {
        b.gravel.block(
            [mid.x, -0.055, mid.z],
            [w - 0.14, 0.108, d - 0.14],
            0xd0c5b1,
        );
        for x in 0..=(w as i32 / 4) {
            for z in 0..=(d as i32 / 4) {
                let at = mid + vec3(x as f32 * 4. - w * 0.5, 0.002, z as f32 * 4. - d * 0.5);
                for yaw in [0., FRAC_PI_2] {
                    stripe(b, at, vec2(0.315, 0.045), yaw, IVORY);
                }
            }
        }
    }
    for (i, p) in lanes.iter().enumerate() {
        lane(b, *p, i + 1);
    }
    // Drainage across the slab. Cast slots repeat between the truck tyres.
    for z in [-7.22, 11.12] {
        b.fixtures
            .block([1., 0.001, z], [95.92, 0.008, 0.214], 0x58534d);
        for x in -46..49 {
            b.fixtures
                .block([x as f32, 0.005, z], [0.946, 0.005, 0.161], INK);
            for h in [0.217, -0.217] {
                b.fixtures
                    .block([x as f32 + h, 0.009, z], [0.043, 0.009, 0.173], IRON);
            }
        }
        b.fixtures.block([1., 0.008, z], [95.94, 0.005, 0.023], TIN);
    }
    // An unbroken pedestrian crossing behind the charger masts.
    for i in 0..156 {
        let x = -46.25 + i as f32 * 0.612;
        let in_lane = lanes.iter().any(|p| (p.x - x).abs() < 3.05);
        stripe(
            b,
            vec3(x, 0.005, -4.53),
            vec2(0.265, 1.442),
            0.,
            if in_lane { 0xded4bf } else { CHALK },
        );
    }
    for s in SIDES {
        stripe(
            b,
            vec3(1., 0.006, -4.53 + s * 0.821),
            vec2(95.5, 0.084),
            0.,
            STRAW,
        );
    }
    for x in [-57., -27., 3., 33., 54.] {
        for z in [28., -20.] {
            arrow(b, vec3(x, 0.006, z), -FRAC_PI_2);
        }
    }
    arrow(b, vec3(58., 0.006, 4.), PI);
    // A broken shoulder line leads traffic around the turning loop.
    for i in 0..=26 {
        let x = -59. + 4.31 * i as f32;
        for z in [-23.4, 24.63] {
            stripe(b, vec3(x, 0.003, z), vec2(1.88, 0.102), 0., IVORY);
        }
    }
}

fn lane(b: &mut Block, p: Vec3, index: usize) {
    let x = p.x;
    for s in SIDES {
        let rail = x + s * 2.835;
        for (z, length) in [(-6.33, 1.08), (2.12, 11.28), (9.35, 2.84)] {
            stripe(b, vec3(rail, 0.005, z), vec2(0.123, length), 0., CHALK);
        }
        stripe(
            b,
            vec3(rail - 0.547 * s, 0.008, 10.698),
            vec2(1.203, 0.134),
            0.,
            CHALK,
        );
    }
    stripe(b, vec3(x, 0.004, -2.42), vec2(5.62, 0.267), 0., CHALK);
    let id = format!("{index:02}");
    let up = Quat::from_rotation_x(-FRAC_PI_2);
    stripe(b, vec3(x, 0.005, 9.23), vec2(2.84, 2.187), 0., IRON);
    decal(b, &id, vec3(x, 0.009, 9.237), vec2(2.4, 1.657), up, CHALK);
    // Subtle underside hatching distinguishes the machinery envelope
    // from the small passenger-car pads elsewhere in town.
    for i in 0..13 {
        let z = -2.46 + i as f32 * 0.48;
        stripe(b, vec3(x - 4.94, 0.004, z), vec2(2.73, 0.149), 0.276, STRAW);
    }
    for s in SIDES {
        stripe(
            b,
            vec3(x - 4.94 + 1.36 * s, 0.007, 0.42),
            vec2(0.085, 6.67),
            0.,
            STRAW,
        );
    }
    arrow(b, vec3(x, 0.005, -11.84), 0.);
}

fn arrow(b: &mut Block, p: Vec3, yaw: f32) {
    let at = |x, z| p + Quat::from_rotation_y(yaw) * vec3(x, 0., z);
    stripe(b, at(0., 0.12), vec2(0.238, 2.66), yaw, IVORY);
    for s in SIDES {
        stripe(
            b,
            at(0.39 * s, -0.63).with_y(p.y + 0.001),
            vec2(0.239, 1.621),
            yaw + 0.558 * s,
            IVORY,
        );
    }
}
