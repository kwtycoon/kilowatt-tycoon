//! Parts sharing an output bay. Each serialized cartridge carries its
//! own label and tail when it moves. Empty slots retain their hardware.
use super::*;
use Plane::{Front, Left, Side, Top};
use motion::{gauge_angle, side};

const BRASS: u32 = 0xffb52f;
const TEAL: u32 = 0x2ac9b3;

pub(super) fn build(l: Layout, number: usize, revision: [u32; 2], groups: &mut Vec<Group>) {
    groups.push(shield(l));
    let mut fixed = Group::new(Joint::Frame, None);
    for (i, previous) in revision.into_iter().enumerate() {
        if i == 1 && !dual(l.model) {
            blank(l, &mut fixed.parts);
            continue;
        }
        rails(l, &mut fixed.parts, i);
        let mut kit = Group::new(Joint::Frame, None);
        kit.show = Show::Exterior(i);
        kit.parts.steel = roller_guide(l.model, i);
        groups.extend([kit, retainer(i), cam(i), guide(i)]);
        for spare in [false, true] {
            let link = if spare {
                Joint::Spare(i)
            } else {
                Joint::Original(i)
            };
            let part = if spare { Part::Spare(i) } else { Part::Old(i) };
            let mut item = Group::new(link, Some(part));
            cassette(&mut item, i, spare);
            let serial = previous.saturating_add(if spare { 2 } else { 1 });
            serial_plate(&mut item.ink, number, i, serial);
            if spare {
                groups.push(witness_windows(&mut item.parts, i));
                tail(&mut item.parts, false);
            } else {
                for cut in [false, true] {
                    let mut end = Group::new(link, Some(part));
                    end.show = Show::Cut(i, cut);
                    if cut {
                        end.ink.decal(
                            Front,
                            vec3(0., 0.055, 0.0052),
                            0.144,
                            0.051,
                            [i * 256, 640, 256, 96],
                        );
                    }
                    tail(&mut end.parts, cut);
                    groups.push(end);
                }
            }
            let mut swivel = Group::new(link, Some(part));
            swivel.show = Show::Enhanced(i, spare);
            swivel_collar(&mut swivel.parts);
            swivel.ink.decal(
                Top,
                vec3(0., 0.0799, -0.113),
                0.112,
                0.042,
                [768, 288, 256, 96],
            );
            groups.extend([item, swivel]);
        }
    }
    if !l.ac {
        // Returned edges carry the divider and prevent a clear sightline
        // into the rear shell through the two independent bays.
        let center = l.seat(0).with_x(0.);
        fixed.parts.steel.case(
            Front,
            center - Vec3::Z * 0.14,
            vec3(0.012, 0.411, 0.322) * l.k,
            0.003,
            0x546772,
        );
    }
    groups.push(fixed);
}

fn shield(l: Layout) -> Group {
    let mut g = Group::new(Joint::Shield, Some(Part::Shield));
    let k = l.k;
    let w = l.cover_width();
    let p = &mut g.parts;
    let at = |x: f32, y: f32, z: f32| vec3(x * w, y * k, z * k);
    p.steel.case(
        Front,
        Vec3::ZERO,
        vec3(w, 0.147 * k, 0.013),
        0.009,
        0x81909a,
    );
    p.rubber.case(
        Front,
        vec3(0., 0., 0.007),
        vec3(w - 0.009, 0.137 * k, 0.005),
        0.004,
        0x32434c,
    );
    p.enamel.case(
        Front,
        vec3(0., 0., 0.0095 + k * 0.001),
        vec3(0.128, 0.123, 0.006) * k,
        0.005,
        0xb4b8b1,
    );
    g.ink.decal(
        Front,
        vec3(0., 0., 0.0095 + k * 0.005),
        0.109 * k,
        0.109 * k,
        [0, 384, 256, 256],
    );
    for t in [-1., 1.] {
        p.steel.case(
            Top,
            at(t * 0.469, 0., -0.009),
            vec3(0.008, 0.133 * k, 0.022),
            0.004,
            0x666f74,
        );
        p.steel.case(
            Front,
            l.cover_lug(t),
            vec3(0.074, 0.043, 0.011) * k,
            0.004,
            0x536674,
        );
        for row in [-1., 1.] {
            p.steel
                .screw(Front, at(t * 0.464, row * 0.052, 0.012), 0.008 * k);
        }
        for j in 0..4 {
            let s = t * (0.226 + j as f32 * 0.053);
            p.rubber.case(
                Front,
                at(s, 0., 0.011),
                vec3(w * 0.026, 0.081 * k, 0.004),
                0.002,
                0x132029,
            );
            p.steel.case(
                Front,
                at(s + 0.014, 0., 0.011),
                vec3(w * 0.008, 0.082 * k, 0.006),
                0.001,
                0x6c8088,
            );
        }
        g.accent.case(
            Front,
            at(t * 0.298, 0.058, 0.013),
            vec3(0.076, 0.005, 0.002) * k,
            0.001,
            0xffffff,
        );
    }
    g
}

fn rails(l: Layout, p: &mut Parts, i: usize) {
    let a = l.seat(i);
    let k = l.k;
    let at = |x, y, z| a + vec3(x, y, z) * k;
    // Backplane plate, keyed black socket and guide ribs. These only
    // become visible once the part is nearly clear of the rails.
    p.rubber.case(
        Front,
        at(0., 0., -0.284),
        vec3(0.196, 0.361, 0.026) * k,
        0.007,
        0x203041,
    );
    p.steel.case(
        Front,
        at(0., 0., -0.265),
        vec3(0.132, 0.137, 0.021) * k,
        0.004,
        0x727c82,
    );
    p.rubber.case(
        Front,
        at(0., 0., -0.247),
        vec3(0.109, 0.101, 0.017) * k,
        0.006,
        0x141d2a,
    );
    for dx in [-0.028, 0.028] {
        p.steel.bore(
            at(dx, 0.012, -0.239),
            Vec3::Z,
            &[
                (0., 0.021 * k),
                (0.011 * k, 0.021 * k),
                (0.012 * k, 0.016 * k),
                (0., 0.016 * k),
            ],
            0xa3a6a6,
        );
    }
    for j in -4..=4 {
        p.steel.case(
            Front,
            at(j as f32 * 0.009, -0.03, -0.237),
            vec3(0.004, 0.013, 0.006) * k,
            0.001,
            0xcda35e,
        );
    }
    for sign in [-1., 1.] {
        let x = sign * 0.091;
        p.steel.case(
            Top,
            at(x, 0., -0.127),
            vec3(0.007, 0.227, 0.286) * k,
            0.002,
            0x56646d,
        );
        for j in 0..9 {
            p.rubber.case(
                Front,
                at(x - sign * 0.004, 0., -0.221 + j as f32 * 0.024),
                vec3(0.004, 0.154, 0.008) * k,
                0.001,
                0x222e36,
            );
        }
        for y in [-0.092, 0.092] {
            p.steel.case(
                Top,
                at(x * 0.883, y, -0.131),
                vec3(0.031, 0.008, 0.294) * k,
                0.002,
                0xb3b8b8,
            );
        }
        p.steel
            .screw(Front, at(sign * 0.079, -0.095, 0.017), 0.005 * k);
    }
    // Two opposed witness marks sit on the *fixed* lower cross rail.
    // The corresponding marks travel on the front lip of the casting.
    p.steel.case(
        Front,
        at(0., -0.102, 0.009),
        vec3(0.165, 0.018, 0.014) * k,
        0.002,
        0x43545e,
    );
    for sign in [-1., 1.] {
        triangle(
            &mut p.steel,
            at(sign * 0.046, -0.103, 0.0165),
            0.010 * k,
            0.011 * k,
            0xffbf4b,
        );
    }
    // A guarded plenum and the retainer receiver behind the lift-off cover.
    p.rubber.case(
        Front,
        at(0., 0.196, -0.042),
        vec3(0.195, 0.154, 0.167) * k,
        0.005,
        0x162632,
    );
    p.steel.case(
        Front,
        at(0., 0.194, 0.044),
        vec3(0.180, 0.106, 0.018) * k,
        0.004,
        0x465b68,
    );
    for j in 0..3 {
        let x = (j - 1) as f32 * 0.047;
        p.rubber.case(
            Front,
            at(x, 0.196, 0.057),
            vec3(0.038, 0.073, 0.008) * k,
            0.003,
            0x1c2936,
        );
        p.steel.case(
            Front,
            at(x, 0.195, 0.062),
            vec3(0.021, 0.052, 0.002) * k,
            0.001,
            0x996645,
        );
        for y in [0.178, 0.213] {
            p.steel.screw(Front, at(x, y, 0.063), 0.005 * k);
        }
    }
    p.steel.case(
        Front,
        at(0., 0.117, 0.009),
        vec3(0.183, 0.027, 0.059) * k,
        0.003,
        0x71808a,
    );
    p.steel.turned(
        at(side(i) * 0.067, 0.114, 0.038),
        Vec3::Z,
        &[
            (0., 0.014 * k),
            (0.006 * k, 0.014 * k),
            (0.007 * k, 0.010 * k),
            (0.028 * k, 0.010 * k),
        ],
        0x9faead,
    );
    p.steel.case(
        Front,
        at(0., -0.151, -0.043),
        vec3(0.158, 0.074, 0.044) * k,
        0.006,
        0x737f86,
    );
    p.rubber.turned(
        at(0., -0.158, -0.024),
        Vec3::Z,
        &[(0., 0.029 * k), (0.006 * k, 0.029 * k)],
        0x1b2830,
    );
    // Uprights carry the short slides for the captured cable guide.
    for sign in [-1., 1.] {
        p.steel.case(
            Front,
            at(sign * 0.059, -0.168, 0.018),
            vec3(0.016, 0.096, 0.106) * k,
            0.005,
            0x6b7478,
        );
        p.rubber.case(
            Front,
            at(sign * 0.059, -0.171, 0.071),
            vec3(0.008, 0.075, 0.004) * k,
            0.001,
            0x162225,
        );
        p.rubber.turned(
            at(sign * 0.059, -0.140, 0.064),
            Vec3::Z,
            &[(0., 0.013 * k), (0.014 * k, 0.013 * k)],
            0x1b242b,
        );
    }
}

fn blank(l: Layout, p: &mut Parts) {
    let k = l.k;
    let a = l.seat(1);
    p.steel
        .case(Front, a, vec3(0.176, 0.302, 0.045) * k, 0.006, 0x727f88);
    p.rubber.case(
        Front,
        a + Vec3::Z * 0.023 * k,
        vec3(0.145, 0.273, 0.004) * k,
        0.003,
        0x243038,
    );
    for i in 0..13 {
        p.steel.case(
            Front,
            a + vec3(0., -0.112 + i as f32 * 0.018, 0.024) * k,
            vec3(0.114, 0.005, 0.008) * k,
            0.002,
            0x65757a,
        );
    }
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            p.steel
                .screw(Front, a + vec3(x * 0.077, y * 0.141, 0.023) * k, 0.006 * k);
        }
    }
}

fn retainer(i: usize) -> Group {
    let mut g = Group::new(Joint::Retainer(i), Some(Part::Retainer(i)));
    let s = side(i);
    let p = &mut g.parts;
    p.steel.case(
        Front,
        vec3(-s * 0.055, 0., 0.),
        vec3(0.148, 0.030, 0.013),
        0.009,
        0x919a9a,
    );
    // The return finger catches the top lip on the casting. It swings
    // clear with the visible amber handle as the lever rotates upwards.
    p.steel.case(
        Front,
        vec3(-s * 0.122, -0.015, 0.),
        vec3(0.013, 0.020, 0.010),
        0.004,
        0xadb9be,
    );
    p.enamel.case(
        Front,
        vec3(-s * 0.068, 0., 0.008),
        vec3(0.095, 0.027, 0.012),
        0.004,
        BRASS,
    );
    for j in 0..7 {
        let x = -(0.038 + j as f32 * 0.01) * s;
        p.rubber.case(
            Front,
            vec3(x, 0., 0.015),
            vec3(0.004, 0.016, 0.003),
            0.001,
            0x56391d,
        );
    }
    p.steel.turned(
        Vec3::ZERO,
        Vec3::Z,
        &[
            (0.004, 0.018),
            (0.006, 0.020),
            (0.010, 0.020),
            (0.012, 0.018),
        ],
        0xc4cccd,
    );
    p.rubber.turned(
        Vec3::ZERO,
        Vec3::Z,
        &[(0.012, 0.018), (0.013, 0.018)],
        0x192831,
    );
    witness_arc(&mut p.enamel, 0., 0.58, 0xe9b451);
    witness_arc(&mut p.enamel, 0.58, 0.84, 0x46e3ba);
    witness_arc(&mut p.enamel, 0.84, 1., 0xef5344);
    g.accent.case(
        Front,
        vec3(-s * 0.068, -0.011, 0.015),
        vec3(0.093, 0.004, 0.003),
        0.001,
        0xffffff,
    );
    g
}

/// The stamped face does not turn with the cam. The detents follow the
/// same angular curve as the witness so both heads read left to right.
fn witness_arc(batch: &mut Batch, start: f32, end: f32, paint: u32) {
    let pieces = ((end - start) * 32.).ceil() as u32;
    for n in 0..=pieces {
        let at = start + (end - start) * n as f32 / pieces as f32;
        let (s, c) = gauge_angle(at).sin_cos();
        let base = batch.offset();
        for radius in [0.012, 0.017] {
            batch.vertex(vec3(-s * radius, c * radius, 0.0134), Vec3::Z, tint(paint));
        }
        if n != 0 {
            batch
                .indices
                .extend([base - 2, base, base - 1, base - 1, base, base + 1]);
        }
    }
}

/// Positive height points to +Y. Negative height makes a mating mark
/// without reversing the face winding or printing a second decal.
fn triangle(batch: &mut Batch, at: Vec3, half_width: f32, height: f32, paint: u32) {
    let base = batch.offset();
    let width = half_width.copysign(height);
    for (x, y) in [(-width, -0.5), (width, -0.5), (0., 0.5)] {
        batch.vertex(at + vec3(x, y * height, 0.), Vec3::Z, tint(paint));
    }
    batch.indices.extend([base, base + 1, base + 2]);
}

fn cam(i: usize) -> Group {
    let mut g = Group::new(Joint::Cam(i), Some(Part::Retainer(i)));
    let disk = &mut g.parts.steel;
    disk.turned(
        Vec3::ZERO,
        Vec3::Z,
        &[(0.0125, 0.011), (0.015, 0.011), (0.016, 0.010)],
        0x55636d,
    );
    disk.screw(Front, Vec3::Z * 0.016, 0.0053);
    triangle(disk, vec3(0., 0.010, 0.0163), 0.0039, 0.011, 0xfffeeb);
    g
}

fn guide(i: usize) -> Group {
    let mut g = Group::new(Joint::Guide(i), Some(Part::Guide(i)));
    let p = &mut g.parts;
    let s = side(i);
    p.steel.case(
        Front,
        vec3(-s * 0.059, 0., 0.005),
        vec3(0.146, 0.032, 0.013),
        0.009,
        0x84909a,
    );
    p.rubber.case(
        Front,
        vec3(-s * 0.059, 0., 0.014),
        vec3(0.069, 0.037, 0.013),
        0.005,
        0x1f2c37,
    );
    p.enamel.case(
        Front,
        vec3(-s * 0.059, 0., 0.021),
        vec3(0.055, 0.024, 0.005),
        0.001,
        0x69c3e4,
    );
    p.steel.screw(Front, Vec3::Z * 0.012, 0.008);
    p.steel.case(
        Front,
        vec3(-s * 0.119, 0., 0.015),
        vec3(0.016, 0.027, 0.008),
        0.004,
        0xbcc2bd,
    );
    g.accent.case(
        Front,
        vec3(-s * 0.059, 0., 0.024),
        vec3(0.047, 0.006, 0.002),
        0.001,
        0xffffff,
    );
    g
}

/// The physical tag uses the same installed revision as the ticket.
/// Print it onto the cartridge mesh once. The number follows its owner
/// through transfers to the cart, including a mistaken swap or refit.
fn serial_plate(ink: &mut Batch, number: usize, i: usize, serial: u32) {
    let head = if i == 0 { 'A' } else { 'B' };
    let id = format!("{number:02}-{head}-{serial:03}");
    let width = 0.081 / id.len() as f32;
    for (j, code) in id.bytes().enumerate() {
        let glyph = match code {
            b'A' => 10,
            b'B' => 11,
            b'-' => 12,
            _ => usize::from(code - b'0'),
        };
        let center = -0.018 + width * (j as f32 + 0.5);
        ink.decal(
            Front,
            vec3(center, 0.0465, 0.0059),
            width,
            0.020,
            [glyph * 64, 864, 64, 96],
        );
    }
}

fn cassette(g: &mut Group, i: usize, spare: bool) {
    let p = &mut g.parts;
    let steel = if spare { 0xaebec3 } else { 0x89989e };
    // The top, back, vents, keyed connector and rails are visible on
    // the cart. Horizontal support bars sit under the same casting.
    p.steel.case(
        Front,
        vec3(0., 0., -0.116),
        vec3(0.163, 0.157, 0.213),
        0.005,
        steel,
    );
    p.rubber.case(
        Front,
        vec3(0., 0., -0.222),
        vec3(0.107, 0.106, 0.012),
        0.003,
        0x23303b,
    );
    for sign in [-1., 1.] {
        p.steel.turned(
            vec3(sign * 0.028, 0.012, -0.226),
            Vec3::NEG_Z,
            &[(0., 0.014), (0.017, 0.014), (0.020, 0.012)],
            0x6c7778,
        );
        p.rubber.case(
            Top,
            vec3(sign * 0.068, 0., -0.113),
            vec3(0.006, 0.161, 0.176),
            0.001,
            0x48535a,
        );
        let axis = if sign < 0. { Left } else { Side };
        p.rubber.case(
            axis,
            vec3(sign * 0.081, 0., -0.114),
            vec3(0.003, 0.081, 0.174),
            0.002,
            0x243038,
        );
        g.ink.decal(
            axis,
            vec3(sign * 0.083, 0., -0.114),
            0.166,
            0.074,
            [512, 384, 512, 192],
        );
        for y in [-0.052, 0.052] {
            p.steel.case(
                axis,
                vec3(sign * 0.082, y, -0.115),
                vec3(0.006, 0.014, 0.187),
                0.002,
                0xb5c1c1,
            );
        }
    }
    // Only an unseated part reveals the amber index bands on the runners.
    // They disappear one by one under the rail as the assembly goes home.
    for sign in [-1., 1.] {
        for n in 0..4 {
            let z = -0.030 - 0.014 * n as f32;
            let c = if n == 0 { 0x65dfc1 } else { 0xffb53b };
            detail::stamp(
                &mut p.steel,
                Top,
                vec3(0.066 * sign, 0.081, z),
                0.019,
                0.008,
                c,
            );
            detail::stamp(
                &mut p.steel,
                if sign > 0. { Side } else { Left },
                vec3(0.082 * sign, 0.067, z),
                0.008,
                0.015,
                c,
            );
        }
    }
    g.ink.decal(
        Top,
        vec3(0., 0.079, -0.113),
        0.112,
        0.042,
        [768, 96, 256, 96],
    );
    for j in 0..5 {
        p.steel.case(
            Top,
            vec3(0., 0.079, -0.197 + j as f32 * 0.009),
            vec3(0.096, 0.004, 0.004),
            0.001,
            0x63727a,
        );
    }
    p.rubber.case(
        Front,
        vec3(0., 0., -0.012),
        vec3(0.172, 0.181, 0.012),
        0.004,
        0x1c2b37,
    );
    p.steel.case(
        Front,
        vec3(0., 0., -0.005),
        vec3(0.168, 0.177, 0.013),
        0.006,
        steel,
    );
    p.rubber.case(
        Front,
        vec3(0., 0.055, 0.002),
        vec3(0.152, 0.054, 0.004),
        0.004,
        0x263841,
    );
    g.ink.decal(
        Front,
        vec3(0., 0.055, 0.0045),
        0.144,
        0.051,
        [(i + usize::from(spare) * 2) * 256, 0, 256, 96],
    );
    p.steel.case(
        Front,
        vec3(0., -0.028, 0.004),
        vec3(0.137, 0.091, 0.005),
        0.014,
        0x556772,
    );
    for sign in [-1., 1.] {
        p.steel
            .screw(Front, vec3(0.067 * sign, -0.070, 0.007), 0.006);
        p.rubber.case(
            Front,
            vec3(0.067 * sign, 0.019, 0.014),
            vec3(0.025, 0.019, 0.029),
            0.004,
            0x20303b,
        );
    }
    for sign in [-1., 1.] {
        triangle(
            &mut p.steel,
            vec3(sign * 0.046, -0.081, 0.002),
            0.009,
            -0.011,
            0xffdd8e,
        );
    }
    // Two feet and a transverse pull handle, reachable while a neighbouring
    // cassette is seated. Its grip centre is also the hand solver target.
    p.steel.tube(
        &[
            (vec3(-0.067, 0.021, 0.019), 0.0065),
            (vec3(-0.067, 0.021, 0.054), 0.0065),
            (vec3(-0.064, 0.021, 0.063), 0.0065),
            (vec3(-0.055, 0.021, 0.067), 0.0065),
            (vec3(0.055, 0.021, 0.067), 0.0065),
            (vec3(0.064, 0.021, 0.063), 0.0065),
            (vec3(0.067, 0.021, 0.054), 0.0065),
            (vec3(0.067, 0.021, 0.019), 0.0065),
        ],
        0xbbc4c8,
    );
    let grip = vec3(0., 0.021, 0.067);
    p.rubber.turned(
        grip,
        Vec3::X,
        &[
            (-0.044, 0.009),
            (-0.041, 0.011),
            (0.041, 0.011),
            (0.044, 0.009),
        ],
        0x222a32,
    );
    g.accent.bore(
        grip,
        Vec3::X,
        &[(-0.025, 0.0114), (0.025, 0.0114)],
        0xffffff,
    );

    let out = vec3(0., -0.029, 0.007);
    p.steel.turned(
        out,
        Vec3::Z,
        &[
            (0., 0.039),
            (0.006, 0.039),
            (0.010, 0.034),
            (0.023, 0.034),
            (0.025, 0.032),
        ],
        0xadb8b8,
    );
    p.rubber.turned(
        out,
        Vec3::Z,
        &[(0.025, 0.03), (0.029, 0.03), (0.033, 0.023)],
        0x17202a,
    );
    if !spare {
        for j in 0..4 {
            p.steel.case(
                Front,
                vec3(-0.050 + j as f32 * 0.004, -0.039, 0.007),
                vec3(0.0014, 0.017 - j as f32 * 0.003, 0.001),
                0.0003,
                0x7c8785,
            );
        }
    }
}

/// Spring flags flank the ferrule, where they remain visible from
/// directly ahead even when the top runner markings are edge-on.
fn witness_windows(p: &mut Parts, head: usize) -> Group {
    let mut flags = Group::new(Joint::Spare(head), Some(Part::Spare(head)));
    flags.show = Show::Proud(head);
    let amber = &mut flags.parts.enamel;
    for sign in [-1_f32, 1.] {
        let x = 0.056 * sign;
        let base = vec3(x, -0.031, 0.007);
        p.rubber
            .case(Front, base, vec3(0.023, 0.065, 0.004), 0.003, 0x202c37);
        detail::stamp(
            amber,
            Front,
            base + Vec3::Z * 0.0025,
            0.019,
            0.059,
            0xffb126,
        );
        for n in -1..=1 {
            let start = amber.offset();
            let y = n as f32 * 0.017;
            for (dx, dy) in [
                (-0.0095, -0.003),
                (0.0095, -0.003),
                (0.0095, 0.003),
                (-0.0095, 0.003),
            ] {
                amber.vertex(
                    base + vec3(dx, y + sign * dx * 0.52 + dy, 0.003),
                    Vec3::Z,
                    tint(0x4c3218),
                );
            }
            amber
                .indices
                .extend([start, start + 1, start + 2, start, start + 2, start + 3]);
        }
    }
    flags
}

fn swivel_collar(p: &mut Parts) {
    let c = vec3(0., -0.029, 0.);
    // Matching colour at the neck and the lower jacket makes the kit
    // visible from the shelf top and from straight ahead.
    p.enamel.bore(
        vec3(0., -0.054, 0.059),
        Vec3::NEG_Y,
        &[(0., 0.022), (0.002, 0.024), (0.014, 0.024), (0.016, 0.021)],
        TEAL,
    );
    p.enamel.bore(
        c,
        Vec3::Z,
        &[
            (0.017, 0.034),
            (0.018, 0.038),
            (0.027, 0.038),
            (0.031, 0.033),
            (0.031, 0.030),
        ],
        TEAL,
    );
    for side in [-1., 1.] {
        p.enamel.case(
            Front,
            vec3(0.035 * side, -0.038, 0.026),
            vec3(0.019, 0.039, 0.018),
            0.005,
            TEAL,
        );
        p.steel
            .screw(Front, vec3(0.035 * side, -0.042, 0.035), 0.006);
    }
}

/// The cut belongs to the original cartridge, including when it is put
/// back. On an intact unit the moulded jacket returns under its guide.
fn tail(p: &mut Parts, cut: bool) {
    p.rubber.tube(
        &[
            (vec3(0., -0.029, 0.039), 0.023),
            (vec3(0., -0.031, 0.047), 0.023),
            (vec3(0., -0.037, 0.054), 0.023),
            (vec3(0., -0.043, 0.058), 0.022),
            (vec3(0., -0.053, 0.059), 0.021),
            (vec3(0., -0.092, 0.059), 0.016),
        ],
        0x18232a,
    );
    for j in 0..4 {
        let r = 0.023 - j as f32 * 0.001;
        let b = vec3(0., -0.054 - 0.009 * j as f32, 0.059);
        p.rubber.bore(
            b,
            Vec3::NEG_Y,
            &[(0., r - 0.005), (0.001, r), (0.005, r), (0.006, r - 0.005)],
            0x30383e,
        );
    }
    let base = vec3(0., -0.09, 0.059);
    if cut {
        let d = vec3(0.38, -0.22, 0.90).normalize();
        let point = base + vec3(0.018, -0.02, 0.026);
        p.rubber.tube(
            &[
                (base, 0.016),
                (base + vec3(0.003, -0.014, 0.006), 0.016),
                (point - d * 0.01, 0.015),
                (point, 0.015),
            ],
            0x241f1d,
        );
        p.enamel.turned(
            point,
            d,
            &[(0., 0.015), (0.003, 0.015), (0.004, 0.013)],
            0xd56b33,
        );
        p.rubber
            .turned(point, d, &[(0.004, 0.012), (0.005, 0.012)], 0x141a20);
        let x = d.cross(Vec3::Y).normalize();
        let y = d.cross(x);
        for i in 0..5 {
            let (u, v) = (TAU * i as f32 / 5.).sin_cos();
            p.steel.turned(
                point + (x * u + y * v) * 0.006,
                d,
                &[(0.005, 0.003), (0.007 + (i % 3) as f32 * 0.002, 0.0027)],
                0xfbad6a,
            );
        }
    } else {
        let line = [
            base,
            vec3(0., -0.119, 0.059),
            vec3(0., -0.135, 0.055),
            vec3(0., -0.149, 0.043),
            vec3(0., -0.156, 0.029),
            vec3(0., -0.158, 0.012),
            vec3(0., -0.158, -0.018),
        ];
        p.rubber.tube(&line.map(|q| (q, 0.015)), 0x121a24);
        p.steel.turned(
            line[6],
            Vec3::NEG_Z,
            &[
                (-0.012, 0.018),
                (-0.009, 0.021),
                (0., 0.021),
                (0.002, 0.018),
            ],
            0xa5a199,
        );
    }
}
