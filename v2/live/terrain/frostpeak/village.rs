//! Two pedestrian streets flank the original ski run. The bakery clock
//! overlooks the lower square. The upper inns step up the shoulder behind
//! the sled circuit, leaving the chair line and both vehicle gates clear.
use super::*;
use streets::{Clock, turn_row};

mod display;
mod inn;
mod square;

pub(super) const RED: u32 = 0xb41e2b;
pub(super) const GREEN: u32 = 0x166354;
const LAKE: u32 = 0x225884;
pub(super) const GOLD: u32 = 0xe49a34;
pub(super) const LINEN: u32 = 0xffefcc;
pub(super) const IRON: u32 = 0x24323f;
const DIAL: Vec3 = vec3(21.46, 11.71, -44.45);
pub(super) const LANE: f32 = 30.86;

// A flat apron between the trail and the lift, then an uphill shopping
// street. Ease into the slope to keep the sled trail and snowbanks level.
pub(super) fn hill(z: f32) -> f32 {
    let distance = (-z - 52.).max(0.);
    if distance < 6. {
        distance * distance * 0.016
    } else if distance > 31. {
        // The upper terminal turns through a level loading platform.
        31. * 0.192 - 0.016 * (37. - distance).max(0.).powi(2)
    } else {
        (distance - 3.) * 0.192
    }
}

pub(super) fn grade(p: Vec2, original: f32) -> f32 {
    if p.y > -52. || p.y < -133. {
        return original;
    }
    let east = ramp(14.5, 17., p.x) * (1. - ramp(45., 58., p.x));
    let upper = ramp(44., 51., p.x) * (1. - ramp(81., 109., p.x)) * ramp(71., 84., -p.y);
    let west = ramp(17., 22., -p.x) * (1. - ramp(80., 108., -p.x));
    // The west lane levels out before the rear wall of the warming house.
    let platform = if p.x < 0. { hill(p.y + 6.) } else { hill(p.y) };
    let strength = east.max(upper).max(west) * (1. - ramp(106., 133., -p.y));
    original.lerp(platform, strength)
}

pub(super) fn in_town(x: f32, z: f32) -> bool {
    ((15.1..48.3).contains(&x) && (-107.0..-35.).contains(&z))
        || ((44.0..83.8).contains(&x) && (-111.0..-78.).contains(&z))
        || ((-84.0..-15.).contains(&x) && (-88.0..-34.).contains(&z))
        || ((-83.0..-54.).contains(&x) && (-42.0..5.).contains(&z))
}

// The ground floor faces +Z before rotation. Keeping the shop entrance
// as the pivot makes the stone foundation follow the actual street grade.
struct House {
    x: f32,
    z: f32,
    yaw: f32,
    width: f32,
    depth: f32,
    floors: u32,
    trim: u32,
    roof: u32,
    shop: &'static str,
}

#[allow(clippy::too_many_arguments)]
const fn house(
    x: f32,
    z: f32,
    yaw: f32,
    width: f32,
    depth: f32,
    floors: u32,
    trim: u32,
    roof: u32,
    shop: &'static str,
) -> House {
    House {
        x,
        z,
        yaw,
        width,
        depth,
        floors,
        trim,
        roof,
        shop,
    }
}

// Frontages on a short bend alternate cross-gables, dormers and balconies.
// Keep the low buildings at the base so the uphill roofs remain visible.
const VILLAGE: &[House] = &[
    house(21.46, -42.9, 0., 8.83, 9.7, 2, 0xf9c24a, RED, "LE FOURNIL"),
    house(
        40.38,
        -41.3,
        -0.24,
        8.7,
        8.6,
        3,
        0x78c1c7,
        GREEN,
        "CAFÉ DU LAC",
    ),
    house(
        35.76,
        -55.6,
        -1.51,
        8.16,
        9.07,
        2,
        0xec7c45,
        LAKE,
        "CRÊPERIE",
    ),
    house(
        25.64, -57.55, 1.51, 8.87, 8.32, 3, 0xd96251, GREEN, "LOCATION",
    ),
    house(
        35.24,
        -65.83,
        -1.63,
        10.21,
        8.74,
        3,
        0xf9cc60,
        RED,
        "LA MAILLE",
    ),
    house(
        26.03,
        -67.54,
        1.65,
        9.44,
        8.84,
        3,
        0x81b5c9,
        LAKE,
        "LE RELAIS",
    ),
    house(
        36.09,
        -77.92,
        -1.44,
        11.46,
        10.7,
        4,
        0x75a588,
        GREEN,
        "AUBERGE DES PINS",
    ),
    house(25.53, -80.21, 1.43, 12., 8.28, 4, 0xf2af61, RED, "BISTRO"),
    house(
        31.4,
        -98.,
        0.06,
        21.13,
        10.,
        3,
        0xd26042,
        LAKE,
        "LE BELVÉDÈRE",
    ),
    house(53.5, -87.32, -0.37, 14.17, 10., 4, 0xf0b344, RED, ""),
    house(69.56, -88.6, 0.12, 14., 9.73, 3, 0x83babe, GREEN, ""),
    house(61.05, -101.2, 0., 20., 10., 5, 0xf5dbad, LAKE, ""),
];

const WEST: &[House] = &[
    house(
        -49.14,
        -43.04,
        0.19,
        10.5,
        9.6,
        3,
        0xe47754,
        GREEN,
        "L'ÉRABLIÈRE",
    ),
    house(
        -60.92,
        -41.66,
        0.08,
        12.19,
        10.03,
        2,
        0xf1bd55,
        RED,
        "PÂTISSERIE",
    ),
    house(
        -72.47, -38.25, 0.38, 9.15, 10.98, 3, 0x6bb9bc, LAKE, "LE PATIN",
    ),
    house(-65.47, -29.24, 1.4, 9.93, 9.34, 3, 0xbe5c4f, RED, "FONDUE"),
    house(
        -65.15, -16.85, 1.68, 11.03, 9.48, 3, 0xffe6b3, GREEN, "BOUTIQUE",
    ),
    house(-66.01, -4.1, 1.55, 12.18, 9.42, 2, 0x86b6c7, RED, "SKI"),
    house(-29.37, -63.49, 0.12, 17.49, 9.67, 4, 0xedbc79, GREEN, ""),
    house(-46.75, -64.35, 0., 15.3, 10., 4, 0xf3d3aa, RED, ""),
    house(-63.19, -62.57, 0.15, 15.54, 11.23, 3, 0x55998e, LAKE, ""),
    house(-53.78, -78.99, -0.15, 24., 11.1, 5, 0xdc8749, GREEN, ""),
];

pub(super) fn build(set: &mut Resort, drifts: &mut Surface) {
    // Bake each side separately. Looking across one street shouldn't
    // submit all the window trim on the other side of the resort.
    for homes in [WEST, VILLAGE] {
        let mut row = Block::default();
        for (i, home) in homes.iter().enumerate() {
            let model = inn::build(home, i);
            let y = mountain::ground(home.x, home.z) + 0.045;
            turn_row(
                &mut row,
                model,
                vec3(home.x, y, home.z),
                -home.yaw / FRAC_PI_2,
            );
        }
        set.bake(row);
    }
    let mut plaza = Block::default();
    square::build(set, &mut plaza, drifts);
    set.bake(plaza);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_village_preserves_both_gates_the_slope_and_the_trail() {
        for h in VILLAGE.iter().chain(WEST) {
            let front = vec3(h.x, 0., h.z);
            let rot = Quat::from_rotation_y(h.yaw);
            for i in 0..=6 {
                for k in 0..=6 {
                    let p = front
                        + rot
                            * vec3(
                                h.width * (i as f32 / 6. - 0.5),
                                0.,
                                -h.depth * k as f32 / 6.,
                            );
                    assert!(p.x.abs() > 44. || p.z < -36., "house on lot at {p:?}");
                    assert!(trail::clearance(p.x, p.z) > 3.44, "house on trail at {p:?}");
                    assert!((p.x - 11.7).abs() > 4.5 && (p.x - LANE).abs() > 3.57 || p.z < -95.);
                    let t = ((-p.z - mountain::BASE) / mountain::RUN).clamp(0., 1.);
                    assert!(
                        (p.x - mountain::center(t)).abs() > 11.9,
                        "house beside run at {p:?}"
                    );
                }
            }
        }
    }
}
