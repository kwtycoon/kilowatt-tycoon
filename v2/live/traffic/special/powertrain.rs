//! Electric conversions for the imported two-wheelers. Fill the former
//! exhaust space without changing the floorboard, peg or suspension pivots.
use super::*;

const CAST: Finish = (1, 0x454d52);
const JACKET: Finish = (0, 0xd45f22);

fn fastener(k: &mut Kit, p: Vec3) {
    k.lathe(
        STEEL,
        p,
        Vec3::X,
        &[(-0.004, 0.006), (0.004, 0.006)],
        6,
        true,
    );
}

fn conduit(k: &mut Kit, path: [Vec3; 5]) {
    for section in path.windows(2) {
        k.tube(JACKET, section[0], section[1], 0.009);
    }
    for [a, b] in [[path[0], path[1]], [path[4], path[3]]] {
        k.tube(INK, a, a + (b - a).normalize() * 0.026, 0.014);
    }
}

pub(super) fn street(k: &mut Kit) {
    // The cooler, drive housing and chain remain on the street bike. A
    // tapered enclosure runs down from the cooler to a satin skid plate.
    k.body(
        CAST,
        &[
            (0.181, 0.176, -0.204, 0.108, 0.022),
            (0.218, 0.208, -0.257, 0.124, 0.024),
            (0.306, 0.218, -0.311, 0.091, 0.029),
            (0.418, 0.216, -0.333, -0.177, 0.026),
            (0.574, 0.199, -0.362, -0.202, 0.024),
        ],
    );
    k.body(
        STEEL,
        &[
            (0.172, 0.168, -0.204, 0.108, 0.019),
            (0.181, 0.195, -0.223, 0.115, 0.019),
            (0.201, 0.212, -0.246, 0.127, 0.018),
        ],
    );
    for side in SIDES {
        k.side(
            INK,
            vec3(side * 0.104, 0.277, -0.126),
            vec3(0.016, 0.104, 0.275),
            0.025,
        );
        k.graphic(
            vec3(side * 0.113, 0.277, -0.161),
            Vec3::X * side,
            vec2(0.139, 0.06),
            [1792, 672, 256, 96],
        );
        for y in [0.247, 0.307] {
            for z in [-0.247, -0.009] {
                fastener(k, vec3(side * 0.113, y, z));
            }
        }
        for i in 0..9 {
            let y = 0.354 + i as f32 * 0.021;
            let z = -0.267 - i as f32 * 0.004;
            k.block(
                GRAPHITE,
                vec3(side * 0.108, y, z),
                vec3(0.022, 0.009, 0.091),
            );
        }
        let x = side * 0.123;
        conduit(
            k,
            [
                vec3(x * 0.8, 0.272, -0.062),
                vec3(x, 0.272, -0.062),
                vec3(x, 0.247, -0.028),
                vec3(x, 0.253, 0.014),
                vec3(x * 0.74, 0.322, 0.041),
            ],
        );
    }
}

pub(super) fn scooter(k: &mut Kit) {
    k.panel(
        CAST,
        vec3(0., 0.218, -0.133),
        vec3(0.249, 0.097, 0.423),
        0.031,
    );
    k.panel(
        GRAPHITE,
        vec3(0., 0.189, -0.133),
        vec3(0.257, 0.019, 0.431),
        0.019,
    );
    for side in SIDES {
        for z in [-0.308, -0.207, -0.105, 0.012] {
            fastener(k, vec3(side * 0.125, 0.227, z));
        }
    }

    // Outer motor cover on the fixed right-hand swing arm.
    let hub = vec3(0.103, 0.228, 0.655);
    k.lathe(
        CAST,
        hub,
        Vec3::X,
        &[
            (-0.013, 0.101),
            (0.012, 0.103),
            (0.018, 0.092),
            (0.021, 0.066),
        ],
        32,
        true,
    );
    k.lathe(
        STEEL,
        hub,
        Vec3::X,
        &[
            (0.016, 0.077),
            (0.022, 0.074),
            (0.022, 0.065),
            (0.017, 0.062),
        ],
        32,
        false,
    );
    k.tube(INK, hub + Vec3::X * 0.018, hub + Vec3::X * 0.024, 0.058);
    for i in 0..8 {
        let (s, c) = (i as f32 * TAU / 8.).sin_cos();
        fastener(k, hub + vec3(0.018, c * 0.087, s * 0.087));
    }
    conduit(
        k,
        [
            vec3(0.103, 0.252, 0.438),
            vec3(0.114, 0.224, 0.461),
            vec3(0.114, 0.216, 0.495),
            vec3(0.11, 0.222, 0.537),
            vec3(0.099, 0.232, 0.572),
        ],
    );
}
