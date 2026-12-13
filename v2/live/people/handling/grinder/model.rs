//! Three batched surfaces per actor. The spinning wheel has its own local
//! origin, so the worn label and hub turn independently of the partial guard.
use super::*;
use crate::live::scenery::Batch;

const INK: u32 = 0x14171b;
const GRIP: u32 = 0x282c2e;
const GOLD: u32 = 0xf39417;
const AMBER: u32 = 0xab5012;
const ALLOY: u32 = 0x979d9e;
const STEEL: u32 = 0x565e65;

fn axis(part: &mut Batch, p: Vec3, dir: Vec3, radius: f32, length: f32, color: u32) {
    let shape = Cylinder::new(radius, length).mesh().resolution(36).build();
    part.add(
        shape,
        p,
        Vec3::ONE,
        Quat::from_rotation_arc(Vec3::Y, dir),
        color,
    );
}

fn bead(part: &mut Batch, p: Vec3, size: Vec3, color: u32) {
    let shape = Sphere::new(1.).mesh().uv(24, 12);
    part.add(shape, p, size, Quat::IDENTITY, color);
}

fn stripe(part: &mut Batch, p: Vec3, size: Vec3, rot: Quat, color: u32) {
    part.add(Cuboid::default().into(), p, size, rot, color);
}

// Rounded corners on the three steps of the battery shell.
fn pack(part: &mut Batch, y: f32, w: f32, h: f32, d: f32, color: u32) {
    let c = vec3(0., y, -0.303);
    let r = 0.011;
    part.block(c.to_array(), [w - 2. * r, h, d], color);
    part.block(c.to_array(), [w, h, d - 2. * r], color);
    for x in [-1., 1.] {
        for z in [-1., 1.] {
            let p = c + vec3(x * (w * 0.5 - r), 0., z * (d * 0.5 - r));
            axis(part, p, Vec3::Y, r, h, color);
        }
    }
}

pub(super) fn geometry() -> [Mesh; 3] {
    let mut shell = Batch::default();
    let mut metal = Batch::default();
    let mut disc = Batch::default();
    // Cast head and bearing housing. Countersunk pads pick up highlights
    // at the seam where the bare alloy meets the overmould.
    let neck = vec3(0., 0.057, -0.109);
    axis(&mut metal, Vec3::Y * 0.024, Vec3::Y, 0.024, 0.037, STEEL);
    axis(&mut metal, Vec3::Y * 0.035, Vec3::Y, 0.0245, 0.013, ALLOY);
    bead(
        &mut metal,
        vec3(0., 0.052, -0.021),
        vec3(0.037, 0.034, 0.043),
        ALLOY,
    );
    axis(
        &mut metal,
        vec3(0., 0.055, -0.044),
        Vec3::Z,
        0.039,
        0.041,
        STEEL,
    );
    axis(
        &mut metal,
        vec3(0., 0.055, -0.061),
        Vec3::Z,
        0.041,
        0.009,
        ALLOY,
    );
    axis(
        &mut shell,
        vec3(0., 0.084, -0.008),
        Vec3::Y,
        0.015,
        0.014,
        INK,
    );
    axis(
        &mut shell,
        vec3(0., 0.092, -0.008),
        Vec3::Y,
        0.011,
        0.008,
        AMBER,
    );
    let motor = vec3(0., 0.057, -0.114);
    axis(&mut shell, motor, Vec3::Z, 0.040, 0.097, GOLD);
    bead(
        &mut shell,
        neck - Vec3::Z * 0.045,
        vec3(0.039, 0.039, 0.048),
        GOLD,
    );
    for side in [-1., 1.] {
        for y in [0.041, 0.071] {
            let p = vec3(side * 0.023, y, -0.059);
            axis(&mut metal, p, Vec3::Z, 0.007, 0.022, STEEL);
            axis(&mut shell, p + Vec3::Z * 0.011, Vec3::Z, 0.003, 0.001, INK);
        }
        for i in 0..6 {
            let z = -0.075 - i as f32 * 0.0056;
            stripe(
                &mut shell,
                vec3(side * 0.039, 0.058, z),
                vec3(0.004, 0.023, 0.0026),
                Quat::from_rotation_x(-0.29),
                INK,
            );
        }
        shell.block([side * 0.039, 0.057, -0.134], [0.004, 0.021, 0.047], INK);
        shell.block(
            [side * 0.041, 0.058, -0.135],
            [0.002, 0.008, 0.034],
            0xd4d2c8,
        );
        for i in 0..3 {
            shell.block(
                [side * 0.042, 0.058, -0.146 + i as f32 * 0.005],
                [0.002, 0.008, 0.002],
                AMBER,
            );
        }
    }

    // The same handle frames drive the finger and palm constraints.
    axis(&mut shell, REAR, Vec3::Z, REAR_R, 0.154, GRIP);
    for i in 0..12 {
        axis(
            &mut shell,
            REAR + Vec3::Z * (i as f32 * 0.0068 - 0.039),
            Vec3::Z,
            REAR_R + 0.0009,
            0.0026,
            INK,
        );
    }
    shell.block([0., 0.032, -0.218], [0.017, 0.010, 0.065], AMBER);
    shell.block([0., 0.031, -0.216], [0.013, 0.013, 0.038], GOLD);
    let handle = FRONT - Vec3::X * 0.063;
    axis(&mut metal, handle, Vec3::X, 0.013, 0.078, STEEL);
    axis(&mut shell, FRONT, Vec3::X, FRONT_R, 0.133, GRIP);
    for x in [-0.066, 0.066] {
        axis(&mut shell, FRONT + Vec3::X * x, Vec3::X, 0.023, 0.009, INK);
    }
    for i in 0..13 {
        axis(
            &mut shell,
            FRONT + Vec3::X * (i as f32 * 0.009 - 0.054),
            Vec3::X,
            FRONT_R + 0.0007,
            0.002,
            INK,
        );
    }
    bead(
        &mut shell,
        vec3(0., 0.053, -0.301),
        vec3(0.035, 0.031, 0.041),
        GOLD,
    );
    pack(&mut shell, 0.033, 0.067, 0.031, 0.065, GOLD);
    pack(&mut shell, 0.010, 0.074, 0.016, 0.079, INK);
    pack(&mut shell, -0.016, 0.081, 0.038, 0.086, GRIP);
    pack(&mut shell, -0.036, 0.082, 0.008, 0.087, INK);
    for s in [-1., 1.] {
        shell.block([s * 0.038, 0.008, -0.302], [0.007, 0.015, 0.034], GOLD);
        for j in 0..5 {
            shell.block(
                [s * 0.041, -0.015, -0.324 + j as f32 * 0.010],
                [0.003, 0.021, 0.004],
                INK,
            );
        }
    }
    for i in 0..3 {
        shell.block(
            [-0.011 + i as f32 * 0.011, -0.008, -0.347],
            [0.008, 0.004, 0.002],
            0x97db66,
        );
    }

    // Curled steel rear shroud. The wheel edge stays visible out front.
    for i in 0..36 {
        let rot = Quat::from_rotation_y(TAU * (0.26 + 0.48 * (i as f32 + 0.5) / 36.));
        for (r, y, d, h) in [
            (0.054, 0.011, 0.047, 0.003),
            (0.076, 0.001, 0.003, 0.021),
            (0.074, -0.009, 0.006, 0.003),
        ] {
            stripe(
                &mut metal,
                rot * vec3(0., y, r),
                vec3(0.0068, h, d),
                rot,
                0x343a41,
            );
        }
    }
    axis(&mut disc, Vec3::ZERO, Vec3::Y, RADIUS, 0.003, 0x4f4841);
    for s in [-1., 1.] {
        for (y, r, col) in [
            (0.00155, 0.069, 0x928575),
            (0.00168, 0.0675, 0x3d3938),
            (0.0018, 0.062, INK),
            (0.00197, 0.051, AMBER),
            (0.00214, 0.048, 0x22343c),
            (0.00235, 0.029, 0xdbd7c6),
        ] {
            axis(&mut disc, Vec3::Y * (y * s), Vec3::Y, r, 0.0002, col);
        }
        for i in 0..4 {
            let rot = Quat::from_rotation_y(i as f32 * TAU * 0.25);
            stripe(
                &mut disc,
                rot * vec3(0., s * 0.00228, 0.038),
                vec3(0.022, 0.00045, 0.006),
                rot,
                if i == 3 { GOLD } else { 0xded7c8 },
            );
        }
    }
    axis(&mut disc, Vec3::ZERO, Vec3::Y, 0.021, 0.011, STEEL);
    axis(&mut disc, Vec3::ZERO, Vec3::Y, 0.014, 0.013, ALLOY);
    [shell, metal, disc].map(|batch| batch.0.unwrap())
}
