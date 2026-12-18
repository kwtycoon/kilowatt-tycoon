//! Lightweight background riders. All contacts are authored in metres
//! relative to the skis, chair seat or running boards of the sled.
use super::*;
const COATS: [u32; 6] = [0xf34424, 0xf0c637, 0x009bb4, 0xd02373, 0x2264af, 0x98c836];
const BOOT: u32 = 0x202534;

fn oval(b: &mut Batch, p: Vec3, r: Vec3, colour: u32) {
    b.add(
        Sphere::new(1.).mesh().uv(10, 7),
        p,
        r,
        Quat::IDENTITY,
        colour,
    );
}

fn padded(b: &mut Batch, a: Vec3, z: Vec3, r: f32, c: u32) {
    let axis = z - a;
    b.add(
        Sphere::new(1.).mesh().uv(8, 6),
        (a + z) * 0.5,
        vec3(r, axis.length() * 0.52 + r * 0.66, r),
        Quat::from_rotation_arc(Vec3::Y, axis.normalize()),
        c,
    );
}

fn jacket(b: &mut Batch, coat: u32, hip: Vec3, neck: Vec3, elbow: Vec3, hand: Vec3) {
    let band = if coat == COATS[1] { BLUE } else { IVORY };
    for i in 0..5 {
        let t = i as f32 * 0.197;
        oval(
            b,
            hip.lerp(neck, t),
            vec3(0.204 + 0.035 * t, 0.119, 0.164),
            if i == 3 { band } else { coat },
        );
    }
    oval(b, neck + Vec3::Z * 0.101, vec3(0.182, 0.131, 0.135), coat);
    for s in [-1., 1.] {
        let mirror = vec3(s, 1., 1.);
        let a = neck - Vec3::Y * 0.092 + Vec3::X * s * 0.204;
        padded(b, a, mirror * elbow, 0.086, coat);
        padded(b, mirror * elbow, mirror * hand, 0.079, coat);
        oval(b, mirror * hand, vec3(0.064, 0.068, 0.094), BOOT);
    }
    let head = neck + vec3(0., 0.116, -0.042);
    oval(b, head, vec3(0.133, 0.151, 0.152), BOOT);
    oval(b, head + Vec3::Y * 0.059, vec3(0.148, 0.125, 0.163), band);
    oval(
        b,
        head + vec3(0., 0.016, -0.113),
        vec3(0.14, 0.065, 0.065),
        0x2176a5,
    );
    oval(
        b,
        head + vec3(0., 0.021, -0.13),
        vec3(0.12, 0.043, 0.055),
        0xef9939,
    );
}

fn leg(b: &mut Batch, a: Vec3, knee: Vec3, ankle: Vec3, shoe: u32) {
    padded(b, a, knee, 0.116, DARK);
    padded(b, knee, ankle, 0.108, DARK);
    oval(
        b,
        ankle + vec3(0., -0.042, -0.049),
        vec3(0.091, 0.102, 0.178),
        shoe,
    );
}

fn ski(b: &mut Batch, p: Vec3, len: f32, width: f32, colour: u32) {
    let tip = p - Vec3::Z * len * 0.5;
    b.block(p.to_array(), [width, 0.043, len], colour);
    beam(b, tip, tip + vec3(0., 0.088, -0.146), width, 0.036, colour);
    b.block(
        (tip + Vec3::Z * 0.28 + Vec3::Y * 0.023).to_array(),
        [width * 0.88, 0.008, 0.21],
        IVORY,
    );
}

pub(super) fn passenger(i: usize) -> Mesh {
    let x = (i as f32 - 1.) * 0.69;
    let mut rider = Batch::default();
    let hip = vec3(0., -2.377, 0.047);
    jacket(
        &mut rider,
        COATS[i],
        hip,
        hip + vec3(0., 0.527, -0.04),
        vec3(0.308, -2.145, -0.014),
        vec3(0.183, -2.192, -0.411),
    );
    for s in [-1., 1.] {
        leg(
            &mut rider,
            hip + Vec3::X * 0.14 * s,
            vec3(0.141 * s, -2.39, -0.377),
            vec3(0.151 * s, -2.86, -0.467),
            DARK,
        );
        ski(
            &mut rider,
            vec3(0.151 * s, -3.024, -0.49),
            1.56,
            0.097,
            COATS[i],
        );
    }
    let mut person = rider.0.unwrap();
    person.transform_by(Transform::from_xyz(x, 0., 0.));
    person
}

pub(super) fn skier(i: usize) -> Batch {
    let mut b = Batch::default();
    let board = i % 3 == 2;
    let hip = vec3(0., 0.777, 0.11);
    let coat = COATS[i];
    let hand = if board {
        vec3(0.656, 0.91, -0.173)
    } else {
        vec3(0.348, 0.819, -0.336)
    };
    jacket(
        &mut b,
        coat,
        hip,
        vec3(0., 1.206, -0.136),
        vec3(0.402, 0.932, 0.037),
        hand,
    );
    for s in [-1., 1.] {
        let boot = if board {
            vec3(0., 0.18, s * 0.28)
        } else {
            vec3(s * 0.161, 0.18, 0.025)
        };
        leg(
            &mut b,
            hip + Vec3::X * 0.14 * s,
            vec3(0.159 * s, 0.48, -0.222 + s * 0.086),
            boot,
            BOOT,
        );
        if !board {
            ski(&mut b, boot - Vec3::Y * 0.156, 1.63, 0.111, coat);
            b.rod(
                hand * vec3(s, 1., 1.),
                vec3(0.54 * s, 0.051, 0.57),
                0.017,
                STEEL,
            );
        }
    }
    if board {
        ski(&mut b, vec3(0., 0.023, 0.), 1.48, 0.269, coat);
    }
    b
}

fn carving(i: usize, t: f32) -> (Vec3, f32) {
    let turn = t * TAU * 3. + i as f32 * 2.47;
    let lane = (i % 3) as f32 - 1.;
    let x = mountain::center(t) + lane * 5.77 + turn.sin() * 3.335;
    let p = vec3(
        x,
        mountain::piste(t) - 0.036,
        -mountain::BASE - t * mountain::RUN,
    );
    (p, 0.38 * turn.sin())
}

pub(super) fn descent(i: usize, time: f32) -> Transform {
    let t = (i as f32 * 0.381966 - time / (20. + (i % 5) as f32 * 1.77)).rem_euclid(1.);
    let (a, lean) = carving(i, t);
    let mut pose = Transform::from_translation(a).looking_at(carving(i, t - 0.001).0, Vec3::Y);
    pose.rotate_local_z(-lean);
    pose.scale *= 0.051 + 0.949 * ramp(0., 0.038, t.min(1. - t));
    pose
}

pub(super) fn standing(b: &mut Batch, p: Vec3, i: usize) {
    let hip = p + Vec3::Y * 0.868;
    jacket(
        b,
        COATS[(i * 5 + 1) % 6],
        hip,
        hip + vec3(0., 0.526, -0.038),
        p + vec3(0.273, 1.064, -0.092),
        p + vec3(0.183, 1.023, -0.467),
    );
    for s in [-1., 1.] {
        leg(
            b,
            hip + Vec3::X * 0.13 * s,
            p + vec3(0.134 * s, 0.489, -0.127),
            p + vec3(0.159 * s, 0.142, s * 0.044),
            BOOT,
        );
    }
}
