//! Nappa gloves for conversation. All finger segments are parented at
//! their knuckles. Only the riding pair is moulded to a throttle.
use super::*;

pub(in crate::live::host::motion::frostpeak) struct Glove {
    pub root: Entity,
    side: f32,
    joints: [[Entity; 3]; 5],
}

impl Glove {
    fn pose(&self, joints: &mut Joints, curl: f32) {
        for (i, chain) in self.joints.iter().enumerate() {
            let (spread, bends) = if i == 4 {
                (
                    self.side * (-0.981 + 0.379 * curl),
                    [
                        0.477 + 0.313 * curl,
                        0.172 + 0.313 * curl,
                        0.158 + 0.231 * curl,
                    ],
                )
            } else {
                let fan = [-0.191, -0.039, 0.112, 0.281][i];
                let bend = curl * (0.732 + 0.147 * i as f32);
                (
                    self.side * fan * (1. - 0.83 * curl),
                    [
                        0.046 + 0.493 * bend,
                        0.088 + 0.863 * bend,
                        0.084 + 0.539 * bend,
                    ],
                )
            };
            for (k, id) in chain.iter().enumerate() {
                let fan = if k == 0 { spread } else { 0. };
                joints.get_mut(*id).unwrap().rotation =
                    Quat::from_rotation_y(fan) * Quat::from_rotation_x(bends[k]);
            }
        }
    }
}

pub(in crate::live::host::motion::frostpeak) fn perform(
    glove: &Glove,
    at: Transform,
    curl: f32,
    joints: &mut Joints,
) {
    *joints.get_mut(glove.root).unwrap() = at;
    glove.pose(joints, curl);
}

fn palm(s: f32) -> Batch {
    let mut b = Batch::default();
    oval(&mut b, vec3(0., 0., 0.048), vec3(0.058, 0.032, 0.068), DARK);
    oval(
        &mut b,
        vec3(0., -0.002, 0.083),
        vec3(0.063, 0.027, 0.033),
        DARK,
    );
    oval(
        &mut b,
        vec3(-s * 0.033, -0.01, 0.05),
        vec3(0.029, 0.03, 0.048),
        0x3a211d,
    );
    // Bound cuff, overlapping tab and a brass press stud.
    b.rod(Vec3::NEG_Z * 0.026, Vec3::Z * 0.018, 0.045, 0x301c18);
    b.rod(Vec3::Z * 0.014, Vec3::Z * 0.02, 0.046, 0x6c4531);
    oval(
        &mut b,
        vec3(s * 0.016, 0.042, 0.002),
        vec3(0.028, 0.005, 0.016),
        DARK,
    );
    oval(
        &mut b,
        vec3(s * 0.009, 0.046, 0.002),
        vec3(0.007, 0.003, 0.007),
        0xc1904e,
    );
    // Three raised seams run from the cuff to the interdigital web.
    for x in -1..=1 {
        let k = x as f32;
        let p = vec3(0.022 * k, 0.0318 - 0.0018 * k.abs(), 0.056);
        b.rod(vec3(0.014 * k, 0.03, 0.021), p, 0.0017, 0x76513e);
        b.rod(
            p,
            vec3(0.029 * k, 0.024 - 0.0018 * k.abs(), 0.088),
            0.0015,
            0x67402e,
        );
    }
    b
}

pub(super) fn make(
    s: f32,
    host: Entity,
    attach: &mut impl FnMut(Entity, Mesh, Vec3) -> Entity,
) -> Glove {
    let root = attach(host, palm(s).0.unwrap(), Vec3::ZERO);
    let joints = std::array::from_fn(|i| {
        let mut parent = root;
        let (x, z, radius, lengths) = [
            (-0.042, 0.086, 0.0154, [0.043, 0.026, 0.022]),
            (-0.014, 0.092, 0.0158, [0.046, 0.028, 0.023]),
            (0.014, 0.09, 0.0152, [0.044, 0.026, 0.021]),
            (0.041, 0.078, 0.0142, [0.036, 0.024, 0.019]),
            (-0.036, 0.034, 0.02, [0.028, 0.035, 0.028]),
        ][i];
        let mut offset = vec3(x * s, if i == 4 { -0.015 } else { 0. }, z);
        std::array::from_fn(|k| {
            let r = radius * [1., 0.913, 0.844][k];
            let end = Vec3::Z * lengths[k];
            let mut piece = Batch::default();
            let shade = [0x43271f, 0x452921, 0x40251f][k];
            piece.rod(Vec3::ZERO, end, r, shade);
            oval(&mut piece, Vec3::ZERO, vec3(r, r * 1.09, r), shade);
            if k < 2 {
                oval(&mut piece, end, vec3(r, r, r * 0.89), 0x3e251d);
                piece.rod(
                    end - Vec3::Z * 0.0042,
                    end - Vec3::Z * 0.0024,
                    r * 1.013,
                    0x2b1b18,
                );
            } else {
                oval(&mut piece, end, vec3(r, r, r * 1.23), shade);
            }
            parent = attach(parent, piece.0.unwrap(), offset);
            offset = end;
            parent
        })
    });
    Glove {
        root,
        side: s,
        joints,
    }
}
