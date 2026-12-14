//! All furniture is inside the glass. The galley faces the sliding entry,
//! leaving a clear aisle between the two captain's seats and the rear berth.
use super::*;

const OAK: Finish = (0, 0xa06b47);
const EDGE: Finish = (0, 0x775036);
const LINEN: Finish = (0, 0xe3d7bc);
const DENIM: Finish = (0, 0x385666);

pub(super) fn cabin(k: &mut Kit) {
    k.driver(CamperVan, 0.47);
    let hip = driver_seat().hip;
    k.seat(vec3(-hip.x, hip.y - 0.084, hip.z), 0.47);
    k.panel(
        GRAPHITE,
        vec3(-hip.x, 0.646, hip.z),
        vec3(0.362, 0.307, 0.353),
        0.048,
    );
    // Two levels to the dash, with an angled driver binnacle and a central
    // head unit visible through the cab door. Leave the footwell recessed.
    k.panel(
        VINYL,
        vec3(0., 1.037, -0.987),
        vec3(1.811, 0.307, 0.48),
        0.093,
    );
    k.panel(
        INK,
        vec3(0., 1.197, -0.973),
        vec3(1.808, 0.063, 0.506),
        0.097,
    );
    k.face(
        (0, 0x535254),
        vec3(0., 1.106, -0.759),
        vec3(1.738, 0.13, 0.062),
        0.055,
    );
    k.panel(
        SEAL,
        vec3(hip.x, 1.222, -0.835),
        vec3(0.437, 0.163, 0.278),
        0.075,
    );
    k.face(
        (1, 0x142a37),
        vec3(hip.x, 1.238, -0.697),
        vec3(0.335, 0.09, 0.021),
        0.018,
    );
    k.face(
        SEAL,
        vec3(0., 1.228, -0.744),
        vec3(0.329, 0.223, 0.037),
        0.031,
    );
    k.face(
        (1, 0x24455b),
        vec3(0., 1.236, -0.721),
        vec3(0.301, 0.161, 0.014),
        0.011,
    );
    for s in SIDES {
        for x in [0.236, 0.76] {
            k.face(
                SEAL,
                vec3(s * x, 1.111, -0.728),
                vec3(0.114, 0.074, 0.027),
                0.011,
            );
            for y in [1.096, 1.115, 1.134] {
                k.block(GRAPHITE, vec3(s * x, y, -0.712), vec3(0.095, 0.005, 0.009));
            }
        }
        k.tube(
            STEEL,
            vec3(s * 0.101, 1.049, -0.733),
            vec3(s * 0.101, 1.049, -0.693),
            0.026,
        );
        k.panel(
            (0, 0x383b40),
            vec3(s * 0.462, 2.031, -0.352),
            vec3(0.639, 0.074, 0.378),
            0.053,
        );
    }
    k.tube(INK, vec3(0., 2.065, -0.457), vec3(0., 1.913, -0.523), 0.024);
    k.face(
        SEAL,
        vec3(0., 1.904, -0.51),
        vec3(0.267, 0.093, 0.061),
        0.038,
    );
    k.face(
        SATIN,
        vec3(0., 1.906, -0.476),
        vec3(0.244, 0.068, 0.014),
        0.022,
    );
    // Timber floor, galley and suspended lockers, visible through the
    // panoramic windows rather than painted over them.
    k.panel(
        OAK,
        vec3(0., 0.521, 2.018),
        vec3(1.781, 0.084, 3.113),
        0.047,
    );
    for n in -5..=5 {
        k.block(
            EDGE,
            vec3(0.137 * n as f32, 0.564, 2.018),
            vec3(0.007, 0.004, 3.071),
        );
    }
    k.panel(
        EDGE,
        vec3(-0.663, 0.911, 1.396),
        vec3(0.532, 0.722, 1.481),
        0.039,
    );
    for i in 0..3 {
        let z = 0.929 + i as f32 * 0.462;
        k.side(
            OAK,
            vec3(-0.397, 0.954, z),
            vec3(0.035, 0.569, 0.437),
            0.014,
        );
        k.side(
            SATIN,
            vec3(-0.379, 1.169, z),
            vec3(0.016, 0.019, 0.212),
            0.008,
        );
    }
    k.panel(
        (0, 0xe1d9c8),
        vec3(-0.659, 1.269, 1.391),
        vec3(0.587, 0.05, 1.531),
        0.037,
    );
    k.panel(
        STEEL,
        vec3(-0.632, 1.293, 1.684),
        vec3(0.334, 0.017, 0.388),
        0.049,
    );
    k.panel(
        GRAPHITE,
        vec3(-0.632, 1.297, 1.684),
        vec3(0.311, 0.014, 0.36),
        0.041,
    );
    k.line(
        STEEL,
        &[
            vec3(-0.849, 1.292, 1.617),
            vec3(-0.849, 1.472, 1.617),
            vec3(-0.818, 1.508, 1.617),
            vec3(-0.716, 1.508, 1.617),
            vec3(-0.693, 1.478, 1.617),
        ],
        0.014,
    );
    k.panel(
        SEAL,
        vec3(-0.64, 1.295, 1.027),
        vec3(0.371, 0.019, 0.411),
        0.039,
    );
    k.hoop(GRAPHITE, vec3(-0.64, 1.304, 1.027), Vec3::Y, 0.129, 0.004);
    for s in SIDES {
        k.panel(
            EDGE,
            vec3(s * 0.799, 1.992, 2.512),
            vec3(0.239, 0.184, 2.88),
            0.039,
        );
        for j in 0..3 {
            let z = 1.583 + j as f32 * 0.929;
            k.side(
                LINEN,
                vec3(0.674 * s, 1.992, z),
                vec3(0.033, 0.151, 0.911),
                0.013,
            );
            k.block(
                GRAPHITE,
                vec3(0.652 * s, 1.956, z),
                vec3(0.015, 0.018, 0.122),
            );
        }
        k.panel(
            (3, 0xffda91),
            vec3(s * 0.783, 1.898, 2.508),
            vec3(0.052, 0.014, 2.757),
            0.015,
        );
    }
    // Transverse bunk with a contrasting folded blanket and two bolsters.
    k.panel(EDGE, vec3(0., 0.904, 3.093), vec3(1.816, 0.723, 1.54), 0.06);
    k.panel(
        LINEN,
        vec3(0., 1.276, 3.103),
        vec3(1.781, 0.193, 1.549),
        0.092,
    );
    k.panel(
        DENIM,
        vec3(-0.323, 1.364, 3.103),
        vec3(1.14, 0.098, 1.545),
        0.073,
    );
    for x in [-0.184, -0.139, 0.134] {
        k.block(LINEN, vec3(x, 1.415, 3.103), vec3(0.027, 0.011, 1.459));
    }
    for s in SIDES {
        k.cushion(
            (0, 0xf2eadd),
            vec3(0.614, 1.436, 3.112 + s * 0.334),
            vec3(0.473, 0.177, 0.611),
            0.137,
            Quat::from_rotation_z(0.235),
        );
    }
    // Thin pleated blackout curtains gathered at each rear pillar.
    for s in SIDES {
        for z in [2.273, 3.693] {
            for j in -2..=2 {
                let edge = vec3(
                    s * (0.857 + 0.023 * (j as f32).cos()),
                    1.654,
                    z + j as f32 * 0.037,
                );
                k.panel(
                    if j % 2 == 0 { LINEN } else { (0, 0xb3a893) },
                    edge,
                    vec3(0.045, 0.558, 0.049),
                    0.019,
                );
            }
            k.block(DENIM, vec3(s * 0.89, 1.596, z), vec3(0.045, 0.056, 0.193));
        }
    }
}
