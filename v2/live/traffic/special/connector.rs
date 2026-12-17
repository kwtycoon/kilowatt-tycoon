//! Shared charging hardware. Z=0 is the face of the inlet. The plug shell
//! stops here, its keyed nose enters 19 mm into the 25 mm insulated bore.
use super::super::{
    access,
    marine::{HINGE_RELIEF, OPENING_RADIUS},
};
use super::*;
use crate::live::charger::{MCS_PINS, PIN_BEVEL, PIN_RATIO, PINS, pin_tip_z};
use kilowatt_tycoon::components::ConnectorStandard;

fn socket_index(inlet: ConnectorStandard) -> usize {
    match inlet {
        ConnectorStandard::Ccs1 => 0,
        ConnectorStandard::J1772 => 1,
        ConnectorStandard::Mcs => 2,
        ConnectorStandard::Nacs => 3,
    }
}

pub(super) struct Socket {
    base: Model,
    bench: Model,
    cover: Model,
    indicator: Handle<Mesh>,
    pin: Vec3,
    gunwale: Option<Gunwale>,
}

// The runabout uses the same CCS carrier and terminals behind the skin,
// with a deeper drain surround, a top lamp and a gelcoat-matched lid.
struct Gunwale {
    trim: Model,
    lid: Model,
    lamp: Handle<Mesh>,
}

impl Gunwale {
    fn build(meshes: &mut Assets<Mesh>) -> Self {
        let (trim, lid, lamp) = Self::parts();
        Self {
            trim: trim.bake(meshes),
            lid: lid.bake(meshes),
            lamp: lamp.bake(meshes).remove(0).0,
        }
    }

    fn parts() -> (Kit, Kit, Kit) {
        let size = access::Cover::new(false);
        let mid = Vec3::Y * size.y;
        let mut trim = Kit::default();
        let mut lid = Kit::default();
        let mut lamp = Kit::default();
        let pearl = (3, 0xf4f3e9);
        // The skin is 17 mm proud of the mating face. The dark sealing
        // skirt rolls back down to the shared rubber faceplate inside.
        let r = OPENING_RADIUS;
        trim.bezel(
            RECESS,
            mid + Vec3::Y * (HINGE_RELIEF * 0.5),
            &[
                (-0.046, 0.174, 0.221 + HINGE_RELIEF, r + 0.001),
                (0.014, 0.174, 0.221 + HINGE_RELIEF, r + 0.001),
                (0.0171, 0.175, 0.22 + HINGE_RELIEF, r + 0.002),
                (0.0178, 0.172, 0.218 + HINGE_RELIEF, r + 0.001),
                (0.0178, 0.166, 0.214 + HINGE_RELIEF, r),
                (0.016, 0.163, 0.213 + HINGE_RELIEF, r - 0.001),
                (0.0008, 0.161, 0.211 + HINGE_RELIEF, r - 0.002),
                (0., 0.151, 0.191, 0.032),
                (-0.044, 0.15, 0.19, 0.032),
            ],
            10,
            true,
        );
        // Let the slit shine through the open hatch, between the raised
        // locking tooth and the hinge shaft. Leave both ears unobstructed.
        let light = vec3(0., 0.0605, 0.00023);
        trim.face(INK, light, vec3(0.044, 0.007, 0.001), 0.003);
        lamp.face(
            (0, 0xffffff),
            light + Vec3::Z * 0.00065,
            vec3(0.041, 0.0048, 0.0008),
            0.0023,
        );
        // Thin inner liner and compression gasket, visible when open.
        lid.face(INK, mid + Vec3::Z * 0.0065, vec3(0.15, 0.189, 0.007), 0.032);
        lid.bezel(
            RUBBER,
            mid,
            &[
                (0.004, 0.136, 0.17, 0.021),
                (0.0016, 0.133, 0.168, 0.02),
                (0.0014, 0.129, 0.164, 0.018),
                (0.004, 0.128, 0.161, 0.017),
            ],
            8,
            true,
        );
        lid.face(
            pearl,
            mid + Vec3::Z * 0.012,
            vec3(size.width, size.height, 0.010),
            0.036,
        );
        let tab = size.pull();
        lid.face(INK, tab - Vec3::Z * 0.002, vec3(0.044, 0.007, 0.003), 0.003);
        lid.face(STEEL, tab, vec3(0.038, 0.004, 0.0033), 0.002);
        // Small inlaid double wave matching the transom.
        for dy in [-0.003, 0.003] {
            let points: Vec<_> = (0..=14)
                .map(|i| {
                    let t = i as f32 / 14.;
                    mid + vec3(0.039 * (t - 0.5), dy + 0.0029 * (t * TAU).sin(), 0.017)
                })
                .collect();
            lid.line(if dy < 0. { GRAPHITE } else { STEEL }, &points, 0.0011);
        }
        (trim, lid, lamp)
    }
}

const RECESS: Finish = (0, 0x080b0e);
const NICKEL: Finish = (1, 0xb5bfc7);
const BRASS: Finish = (1, 0xd3a04c);
const INSULATOR: Finish = (0, 0xf6edd4);
const MOULDING: Finish = (0, 0x282c32);
const CAP: Finish = (1, 0x344151);

// Diffused light pipes on each edge, including an on-site release request.
// One emissive mesh per open port, without any actual point lights.
pub(super) fn indicators(mats: &mut Assets<StandardMaterial>) -> [Handle<StandardMaterial>; 4] {
    [
        (214, 237, 255),
        (255, 191, 83),
        (118, 239, 182),
        (253, 66, 32),
    ]
    .map(|(r, g, b)| {
        let tint = Color::srgb_u8(r, g, b);
        mats.add(StandardMaterial {
            base_color: tint,
            emissive: tint.to_linear() * 3.4,
            perceptual_roughness: 0.29,
            ..default()
        })
    })
}

// Leave the spring contact patch smooth. Tiny variations in tool feed catch
// the strip light as the inspector turns, without changing the fit diameter.
fn turned_shank(k: &mut Kit, center: Vec3, r: f32, pilot: bool, n: usize, tip_z: f32) {
    let mut stock = vec![(-0.0201, r), (-0.01845, r)];
    for i in 1..45 {
        let feed = i as f32;
        let z = -0.01845 + feed * 0.00017;
        let relief = 0.000003 * (1. + (feed * 2.774).sin());
        stock.push((z, r - relief));
    }
    stock.extend([(-0.0108, r), (-0.01065, r - 0.000009)]);
    let finish = if pilot { (1, 0xc98e37) } else { NICKEL };
    k.lathe(finish, center, Vec3::Z, &stock, n, false);
    // Polished contact land, centered on the spring throat at -9.5 mm.
    let bevel = PIN_BEVEL.map(|(z, ratio)| (tip_z - z, r * ratio));
    k.lathe(
        if pilot { (1, 0xe3af57) } else { (1, 0xcdd4d9) },
        center,
        Vec3::Z,
        &[
            (-0.01065, r - 0.000009),
            (-0.01051, r),
            (-0.0095, r),
            bevel[3],
            bevel[2],
            bevel[1],
            bevel[0],
            (tip_z - PIN_BEVEL[0].0, r * 0.8),
        ],
        n,
        false,
    );
}

fn terminal(k: &mut Kit, index: usize, center: Vec3, macro_view: bool) {
    let nominal = PINS[index].2;
    let pilot = index == 3 || index == 4;
    let n = if pilot {
        12
    } else if index >= 5 {
        24
    } else {
        20
    };
    let n = if macro_view { n * 4 } else { n };
    // Spring throats on the mating plug are at 0.837 of the nominal
    // radius, 9.5 mm behind its nose. The grip lands on metal there.
    let r = nominal * PIN_RATIO;
    let seat = nominal + 0.002;
    // The plug face stops at -19 mm. Both the anti-rotation flats and
    // the terminal's individual compression seal sit behind that plane.
    k.lathe(
        MOULDING,
        center,
        Vec3::Z,
        &[
            (-0.0245, seat + 0.0009),
            (-0.022, seat + 0.0007),
            (-0.021, seat),
            (-0.021, seat - 0.0007),
            (-0.022, r),
        ],
        n,
        false,
    );
    let mark = [
        0x456786, 0x805042, 0x42866a, 0x8d8e99, 0x8d8e99, 0x435164, 0xb06140,
    ][index];
    k.lathe(
        (3, mark),
        center,
        Vec3::Z,
        &[
            (-0.0225, seat - 0.0002),
            (-0.0208, seat - 0.0003),
            (-0.0201, seat - 0.0008),
            (-0.0201, r + 0.0006),
            (-0.0205, r),
        ],
        n,
        false,
    );
    k.lathe(
        BRASS,
        center,
        Vec3::Z,
        &[(-0.021, r + 0.00055), (-0.01975, r + 0.0005), (-0.0195, r)],
        n,
        false,
    );
    // The long nickel contact surface and the moulded, finger-safe end cap
    // have different bevels and roughness. Small pilot pins are gold plated.
    let tip_z = pin_tip_z(index);
    let end = tip_z - PIN_BEVEL[0].0;
    if macro_view {
        turned_shank(k, center, r, pilot, n, tip_z);
        // Paired score lines just above the shoulder.
        for z in [-0.0191, -0.0187] {
            k.lathe(
                GRAPHITE,
                center,
                Vec3::Z,
                &[
                    (z - 0.00009, r * 0.997),
                    (z, r * 1.002),
                    (z + 0.00008, r * 0.997),
                ],
                n,
                false,
            );
        }
        // A contrast line at the base of each seal, below the nose.
        k.lathe(
            RECESS,
            center,
            Vec3::Z,
            &[
                (-0.022, seat + 0.00032),
                (-0.02092, seat - 0.00006),
                (-0.0209, seat - 0.00041),
            ],
            n,
            false,
        );
    } else {
        k.lathe(
            if pilot { BRASS } else { NICKEL },
            center,
            Vec3::Z,
            &[
                (-0.0201, r),
                (-0.0095, r),
                (end - 0.00055, r),
                (end, r * 0.937),
                (end, r * 0.80),
            ],
            n,
            false,
        );
    }
    let tip = if pilot { BRASS } else { INSULATOR };
    if macro_view {
        k.lathe(
            tip,
            center,
            Vec3::Z,
            &[
                (end - 0.0004, r * 0.78),
                (end, r * 0.80),
                (tip_z - 0.00176, r * 0.824),
                (tip_z - 0.00130, r * 0.82),
                (tip_z - 0.00084, r * 0.786),
                (tip_z - 0.0004, r * 0.721),
                (tip_z - 0.00012, r * 0.66),
                (tip_z, r * 0.57),
                (tip_z, r * 0.46),
                (tip_z - 0.00004, r * 0.43),
                (tip_z - 0.00012, r * 0.414),
                (tip_z - 0.00012, r * 0.196),
                (tip_z - 0.00004, r * 0.176),
                (tip_z, r * 0.152),
            ],
            n,
            true,
        );
        k.lathe(
            RECESS,
            center,
            Vec3::Z,
            &[
                (end - 0.0002, r * 0.881),
                (end + 0.00005, r * 0.878),
                (end + 0.00018, r * 0.849),
                (end + 0.00021, r * 0.793),
            ],
            n,
            false,
        );
    } else {
        k.lathe(
            tip,
            center,
            Vec3::Z,
            &[
                (end - 0.0004, r * 0.78),
                (tip_z - 0.00176, r * 0.824),
                (tip_z - 0.00084, r * 0.786),
                (tip_z, r * 0.57),
            ],
            n,
            true,
        );
    }
    for side in SIDES {
        k.face(
            RECESS,
            center + vec3(side * (seat + 0.0001), 0., -0.02155),
            vec3(0.0014, 0.002, 0.0014),
            0.0002,
        );
    }
}

fn screw(k: &mut Kit, p: Vec3, n: usize) {
    k.lathe(
        RECESS,
        p,
        Vec3::Z,
        &[
            (-0.003, 0.005),
            (0.0006, 0.005),
            (0.00095, 0.0046),
            (0.00095, 0.0034),
            (0.0006, 0.0031),
        ],
        n,
        false,
    );
    k.lathe(
        STEEL,
        p,
        Vec3::Z,
        &[
            (0.0002, 0.0036),
            (0.00055, 0.0036),
            (0.00085, 0.003),
            (0.00095, 0.00215),
            (0.00075, 0.00198),
        ],
        n,
        false,
    );
    k.lathe(
        RECESS,
        p,
        Vec3::Z,
        &[(0.0001, 0.0023), (0.00057, 0.0022)],
        6,
        true,
    );
}

// Relief on the insulating insert. Lettering sits below the plug nose,
// so it remains visible when inspecting a pin at an oblique angle.
fn legends(k: &mut Kit, bike: bool) {
    let stamp = (0, 0x9c9d9c);
    let mut stroke = |x: f32, y: f32, path: &[(f32, f32)]| {
        let points: Vec<_> = path
            .iter()
            .map(|&(u, v)| vec3((x + u) * 0.001, (y + v) * 0.001, -0.0234))
            .collect();
        k.line(stamp, &points, 0.00029);
    };
    for (x, y, text) in [
        (-13., 23.5, "L2/N"),
        (13., 23.5, "L1"),
        (-18., -19., "CP"),
        (18., -19., "CS"),
    ] {
        for (i, c) in text.chars().enumerate() {
            let x = x - (text.len() as f32 - 1.) * 1.85 + i as f32 * 3.7;
            let outline: &[(f32, f32)] = match c {
                'L' => &[(-1., 1.9), (-1., -1.9), (1.2, -1.9)],
                '1' => &[(-0.9, 1.), (0.2, 1.9), (0.2, -1.9)],
                '2' => &[
                    (-1.1, 1.1),
                    (-0.6, 1.9),
                    (0.65, 1.9),
                    (1.1, 1.4),
                    (1.1, 0.55),
                    (-1.1, -1.9),
                    (1.2, -1.9),
                ],
                '/' => &[(-1.1, -2.), (1.1, 2.)],
                'N' => &[(-1.1, -1.9), (-1.1, 1.9), (1.1, -1.9), (1.1, 1.9)],
                'C' => &[
                    (1.1, 1.45),
                    (0.6, 1.9),
                    (-0.5, 1.9),
                    (-1.1, 1.3),
                    (-1.1, -1.3),
                    (-0.5, -1.9),
                    (0.6, -1.9),
                    (1.1, -1.45),
                ],
                'S' => &[
                    (1.1, 1.35),
                    (0.6, 1.9),
                    (-0.65, 1.9),
                    (-1.1, 1.35),
                    (-1.1, 0.6),
                    (-0.6, 0.1),
                    (0.6, -0.1),
                    (1.1, -0.6),
                    (1.1, -1.35),
                    (0.65, -1.9),
                    (-0.65, -1.9),
                    (-1.1, -1.35),
                ],
                'P' => &[
                    (-1.1, -1.9),
                    (-1.1, 1.9),
                    (0.6, 1.9),
                    (1.1, 1.4),
                    (1.1, 0.45),
                    (0.6, -0.05),
                    (-1.1, -0.05),
                ],
                _ => unreachable!(),
            };
            stroke(x, y, outline);
        }
    }
    stroke(0., 0., &[(0., 4.3), (0., 0.)]);
    for (y, d) in [(0., 3.4), (-1.65, 2.35), (-3.3, 1.3)] {
        stroke(0., y, &[(-d, 0.), (d, 0.)]);
    }
    if !bike {
        for s in SIDES {
            stroke(s * 3.6, -64., &[(-2.1, 0.), (2.1, 0.)]);
        }
        stroke(3.6, -64., &[(0., -2.1), (0., 2.1)]);
    }
}

#[cfg(test)]
fn receptacle(bike: bool, macro_view: bool) -> (Kit, Kit, Vec3) {
    housing(
        if bike {
            ConnectorStandard::J1772
        } else {
            ConnectorStandard::Ccs1
        },
        macro_view,
    )
}

fn housing(inlet: ConnectorStandard, macro_view: bool) -> (Kit, Kit, Vec3) {
    let bike = inlet == ConnectorStandard::J1772;
    let steps = if macro_view { 24 } else { 8 };
    let journal = if macro_view { 40 } else { 16 };
    let mut base = Kit::default();
    let mut lid = Kit::default();
    let dimensions = access::Cover::new(bike);
    let (y, w, h) = (dimensions.y, dimensions.width, dimensions.height);
    let pin = dimensions.pin();
    // The moulded flange extends into the curved fender. No floating gaps
    // at the front or rear of the plate, including on the smaller scooter.
    let mid = vec3(0., y, 0.);
    base.face(
        RECESS,
        mid - Vec3::Z * 0.0255,
        vec3(w - 0.014, h - 0.014, 0.004),
        0.032,
    );
    base.bezel(
        RUBBER,
        mid,
        &[
            (-0.0935, w - 0.033, h - 0.033, 0.019),
            (-0.0924, w - 0.023, h - 0.023, 0.024),
            (-0.0893, w - 0.014, h - 0.014, 0.028),
            (-0.084, w - 0.008, h - 0.008, 0.031),
            (-0.079, w - 0.006, h - 0.006, 0.032),
            (-0.046, w - 0.006, h - 0.006, 0.032),
            (-0.044, w - 0.005, h - 0.005, 0.033),
            (-0.04, w - 0.001, h - 0.001, 0.0355),
            (-0.038, w, h, 0.036),
            (-0.006, w, h, 0.036),
            (-0.002, w - 0.002, h - 0.002, 0.035),
            (0., w - 0.006, h - 0.006, 0.033),
            (0., w - 0.027, h - 0.027, 0.023),
            (-0.002, w - 0.031, h - 0.031, 0.021),
            (-0.0245, w - 0.032, h - 0.032, 0.02),
        ],
        steps,
        true,
    );
    // A compressed lip where the faceplate meets the deeper carrier,
    // and short retention tabs visible in the side-on inspection.
    base.bezel(
        GRAPHITE,
        mid,
        &[
            (-0.0145, w - 0.0005, h - 0.0005, 0.036),
            (-0.0136, w + 0.001, h + 0.001, 0.0365),
            (-0.0124, w + 0.001, h + 0.001, 0.0365),
            (-0.0115, w - 0.0005, h - 0.0005, 0.036),
        ],
        steps,
        false,
    );
    base.bezel(
        MOULDING,
        mid,
        &[
            (-0.0004, w - 0.006, h - 0.006, 0.033),
            (0.0009, w - 0.008, h - 0.008, 0.032),
            (0.0009, w - 0.012, h - 0.012, 0.03),
            (-0.0003, w - 0.013, h - 0.013, 0.0295),
        ],
        steps,
        false,
    );
    for side in SIDES {
        let tab = mid + vec3(side * (w * 0.5 - 0.004), 0., -0.058);
        base.side(MOULDING, tab, vec3(0.005, 0.034, 0.033), 0.003);
        base.side(
            RECESS,
            tab + side * Vec3::X * 0.0024,
            vec3(0.001, 0.019, 0.011),
            0.001,
        );
        base.face(
            RECESS,
            vec3(side * (w * 0.5 - 0.009), 0., 0.00003),
            vec3(0.007, 0.032, 0.00056),
            0.003,
        );
        for sign in SIDES {
            screw(
                &mut base,
                mid + vec3(side * (w * 0.5 - 0.0175), sign * (h * 0.5 - 0.0175), 0.),
                journal,
            );
        }
        let ear = pin + Vec3::X * side * 0.03;
        base.face(
            MOULDING,
            ear - vec3(0., 0.006, 0.006),
            vec3(0.012, 0.023, 0.017),
            0.005,
        );
        let axis = Vec3::X * side;
        base.lathe(
            MOULDING,
            ear,
            axis,
            &[
                (-0.007, 0.00685),
                (-0.0066, 0.0074),
                (0.00525, 0.0074),
                (0.0065, 0.0071),
                (0.007, 0.0062),
                (0.007, 0.0042),
                (0.0058, 0.0035),
            ],
            journal,
            false,
        );
        base.lathe(
            STEEL,
            ear,
            axis,
            &[
                (0.005, 0.00395),
                (0.0072, 0.00365),
                (0.0078, 0.00335),
                (0.008, 0.0026),
                (0.0077, 0.0014),
            ],
            journal,
            true,
        );
        base.lathe(
            RECESS,
            ear,
            axis,
            &[
                (-0.0084, 0.0063),
                (-0.0084, 0.0069),
                (-0.007, 0.0069),
                (-0.0066, 0.0063),
            ],
            journal,
            false,
        );
    }
    if inlet == ConnectorStandard::Nacs {
        use crate::live::charger::{NACS_PINS, nacs_corner};
        let steps = if macro_view { 96 } else { 36 };
        for (r, width, z, material) in [
            (0.019, 0.0025, -0.004, MOULDING),
            (0.023, 0.0016, -0.006, GRAPHITE),
        ] {
            let rim = |j| {
                let normal =
                    Vec2::from_angle(std::f32::consts::TAU * (j % steps) as f32 / steps as f32);
                (nacs_corner(normal) + normal * r).extend(z)
            };
            for j in 0..steps {
                base.tube(material, rim(j), rim(j + 1), width);
            }
        }
        base.face(
            STEEL,
            vec3(0., 0.026, -0.003),
            vec3(0.011, 0.004, 0.005),
            0.001,
        );
        for (i, &(x, y, _)) in NACS_PINS.iter().take(5).enumerate() {
            terminal(&mut base, i, vec3(x, y, 0.), macro_view);
        }
    } else if inlet == ConnectorStandard::Mcs {
        // Three rounded corners around the two current poles and earth.
        let steps = if macro_view { 96 } else { 36 };
        let rim = |j| {
            let normal =
                Vec2::from_angle(std::f32::consts::TAU * (j % steps) as f32 / steps as f32);
            (crate::live::charger::mcs_corner(normal) + normal * 0.026).extend(-0.0035)
        };
        for j in 0..steps {
            base.tube(MOULDING, rim(j), rim(j + 1), 0.0025);
        }
        // The upper opposing tabs carry the inlet-side lock.
        for side in SIDES {
            base.face(
                STEEL,
                vec3(side * 0.041, 0.036, -0.003),
                vec3(0.015, 0.006, 0.005),
                0.002,
            );
            base.face(
                IVORY,
                vec3(side * 0.009, 0.010, -0.021),
                vec3(0.006, 0.0015, 0.002),
                0.0005,
            );
            if side > 0. {
                base.face(
                    IVORY,
                    vec3(side * 0.009, 0.010, -0.021),
                    vec3(0.0015, 0.006, 0.002),
                    0.0005,
                );
            }
        }
        for (i, &(x, y, _)) in MCS_PINS.iter().enumerate() {
            terminal(&mut base, i, vec3(x, y, 0.), macro_view);
        }
    } else {
        combo_face(&mut base, bike, macro_view);
    }
    base.lathe(
        GRAPHITE,
        pin,
        Vec3::X,
        &[
            (-0.0235, 0.0062),
            (-0.0208, 0.0062),
            (-0.0205, 0.0068),
            (-0.0198, 0.007),
            (0.0198, 0.007),
            (0.0205, 0.0068),
            (0.0208, 0.0062),
            (0.0235, 0.0062),
        ],
        journal,
        false,
    );
    lid.face(
        INK,
        vec3(0., y, 0.005),
        vec3(w - 0.002, h - 0.001, 0.007),
        0.031,
    );
    lid.face(CAP, vec3(0., y, 0.011), vec3(w, h, 0.012), 0.033);
    lid.face(STEEL, dimensions.pull(), vec3(0.042, 0.005, 0.004), 0.002);
    // A recessed pull and a small lightning badge read on the closed flap.
    for (a, b) in [
        ((0.006, 0.023), (-0.011, 0.001)),
        ((-0.011, 0.001), (0.011, 0.001)),
        ((0.011, 0.001), (-0.005, -0.022)),
    ] {
        lid.tube(
            STEEL,
            vec3(a.0, y + a.1, 0.017),
            vec3(b.0, y + b.1, 0.017),
            0.0025,
        );
    }
    (base, lid, pin)
}

fn combo_face(base: &mut Kit, bike: bool, macro_view: bool) {
    let steps = if macro_view { 24 } else { 8 };
    let ring = if macro_view { 140 } else { 48 };
    // Mating ring. The metal trim is backed by a dark, continuous bore.
    base.lathe(
        MOULDING,
        Vec3::ZERO,
        Vec3::Z,
        &[
            (-0.025, 0.04275),
            (-0.0018, 0.04275),
            (0., 0.0417),
            (0., 0.0365),
            (-0.0015, 0.035),
            (-0.025, 0.035),
        ],
        ring,
        false,
    );
    base.lathe(
        GRAPHITE,
        Vec3::ZERO,
        Vec3::Z,
        &[
            (-0.0003, 0.0414),
            (0.00035, 0.0409),
            (0.00035, 0.0391),
            (-0.0003, 0.0386),
        ],
        ring,
        false,
    );
    // The angled steel catch tops the ring between the hook and the
    // outside face. Leave room behind it for the lowered tooth.
    base.face(
        MOULDING,
        vec3(0., 0.043, -0.003),
        vec3(0.018, 0.005, 0.0046),
        0.0013,
    );
    base.face(
        STEEL,
        vec3(0., 0.0453, -0.003),
        vec3(0.016, 0.0018, 0.0045),
        0.0007,
    );
    // Twelve o'clock key and alignment tick around the 33 mm plug nose.
    base.face(
        INK,
        vec3(0., 0.0348, -0.0126),
        vec3(0.005, 0.0024, 0.021),
        0.0008,
    );
    base.face(
        IVORY,
        vec3(0., 0.0387, 0.00042),
        vec3(0.0018, 0.0046, 0.00045),
        0.0004,
    );
    if !bike {
        // Stadium-shaped lower well, sized for the 77 x 39 mm DC extension.
        let dc = vec3(0., PINS[5].1, 0.);
        base.bezel(
            MOULDING,
            dc - 0.0008 * Vec3::Z,
            &[
                (-0.025, 0.091, 0.051, 0.025),
                (-0.002, 0.091, 0.051, 0.025),
                (0., 0.088, 0.048, 0.0235),
                (0., 0.083, 0.043, 0.021),
                (-0.0015, 0.081, 0.041, 0.0203),
                (-0.025, 0.081, 0.041, 0.0203),
            ],
            steps,
            false,
        );
        for side in SIDES {
            let p = dc + vec3(side * 0.067, 0., 0.00018);
            base.block(IVORY, p, vec3(0.008, 0.0016, 0.00055));
            if side > 0. {
                base.block(IVORY, p + Vec3::Z * 0.00008, vec3(0.0016, 0.008, 0.00055));
            }
        }
    }
    if macro_view {
        legends(base, bike);
    }
    for (i, &(x, y, _)) in PINS.iter().enumerate().take(if bike { 5 } else { 7 }) {
        terminal(base, i, vec3(x, y, 0.), macro_view);
    }
}

impl Socket {
    pub(super) fn new(meshes: &mut Assets<Mesh>, inlet: ConnectorStandard) -> Self {
        let bike = inlet == ConnectorStandard::J1772;
        let (base, cover, pin) = housing(inlet, false);
        let dimensions = access::Cover::new(bike);
        let mut lens = Kit::default();
        for side in SIDES {
            lens.face(
                (0, 0xffffff),
                vec3(side * (dimensions.width * 0.5 - 0.009), 0., 0.0005),
                vec3(0.005, 0.03, 0.0016),
                0.002,
            );
        }
        Self {
            base: base.bake(meshes),
            bench: housing(inlet, true).0.bake(meshes),
            cover: cover.bake(meshes),
            indicator: lens.bake(meshes).remove(0).0,
            pin,
            gunwale: (inlet == ConnectorStandard::Ccs1).then(|| Gunwale::build(meshes)),
        }
    }
}

fn cutaway(index: usize) -> Kit {
    let mut pin = Kit::default();
    terminal(&mut pin, index, Vec3::ZERO, true);
    let r = PINS[index].2;
    // Rear retainer and machined crimp end, exposed on the cutaway only.
    pin.lathe(
        GRAPHITE,
        Vec3::ZERO,
        Vec3::Z,
        &[
            (-0.0263, r + 0.001),
            (-0.026, r + 0.0026),
            (-0.0256, r + 0.00285),
            (-0.0245, r + 0.00285),
            (-0.0242, r + 0.00255),
        ],
        80,
        true,
    );
    // The rear wire cup is open. Roll the lip into the bore and
    // terminate that bore at the base of the brass shoulder.
    pin.lathe(
        RECESS,
        Vec3::ZERO,
        Vec3::Z,
        &[(-0.029, r * 0.48), (-0.0288, r * 0.48)],
        80,
        true,
    );
    pin.lathe(
        BRASS,
        Vec3::ZERO,
        Vec3::Z,
        &[
            (-0.02885, r * 0.42),
            (-0.0355, r * 0.42),
            (-0.03586, r * 0.48),
            (-0.036, r * 0.52),
            (-0.036, r * 0.65),
            (-0.03589, r * 0.706),
            (-0.03575, r * 0.73),
            (-0.03048, r * 0.73),
            (-0.03035, r * 0.703),
            (-0.03010, r * 0.703),
            (-0.02997, r * 0.73),
            (-0.029, r * 0.73),
            (-0.02865, r * 0.99),
            (-0.02795, r * 1.05),
            (-0.0259, r * 1.05),
        ],
        80,
        false,
    );
    for z in [-0.0337, -0.0326, -0.0315] {
        pin.lathe(
            NICKEL,
            Vec3::ZERO,
            Vec3::Z,
            &[
                (z - 0.0004, r * 0.72),
                (z - 0.00018, r * 0.8),
                (z + 0.00018, r * 0.8),
                (z + 0.0004, r * 0.72),
            ],
            80,
            false,
        );
    }
    pin
}

pub(super) fn samples(meshes: &mut Assets<Mesh>) -> [Model; 7] {
    std::array::from_fn(|index| cutaway(index).bake(meshes))
}

impl Parts {
    pub(in crate::live::traffic) fn sample_pin(
        &self,
        parent: &mut ChildSpawnerCommands,
        index: usize,
    ) {
        self.sample(parent, &self.pin_samples[index]);
    }

    fn sample(&self, parent: &mut ChildSpawnerCommands, model: &Model) {
        for (mesh, slot) in model {
            parent.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(self.finishes[*slot].clone()),
                bevy::camera::visibility::RenderLayers::layer(access::INSPECTION_LAYER),
            ));
        }
    }
    pub(in crate::live::traffic) fn sample_inlet(
        &self,
        parent: &mut ChildSpawnerCommands,
        inlet: ConnectorStandard,
    ) -> Entity {
        let socket = &self.sockets[socket_index(inlet)];
        self.sample(parent, &socket.bench);
        parent
            .spawn((
                Mesh3d(socket.indicator.clone()),
                MeshMaterial3d(self.indicators[0].clone()),
                bevy::camera::visibility::RenderLayers::layer(access::INSPECTION_LAYER),
                NotShadowCaster,
            ))
            .id()
    }

    pub(in crate::live::traffic) fn access(
        &self,
        parent: &mut ChildSpawnerCommands,
        kind: VehicleType,
        variant: Option<u32>,
        inlet: ConnectorStandard,
    ) {
        let socket = &self.sockets[socket_index(inlet)];
        let mut pose = access::inlet(kind, variant);
        if variant.is_some() {
            // Mobility hardware stays full-size even in a compressed grid car.
            pose.scale = Vec3::splat(super::super::CAR_SCALE.recip());
        }
        let paint = &self.finishes[INK.0];
        let fitted = socket.gunwale.as_ref().filter(|_| kind == Speedboat);
        parent
            .spawn((pose, Visibility::Inherited))
            .with_children(|p| {
                self.draw(p, &socket.base, paint);
                if let Some(fit) = fitted {
                    self.draw(p, &fit.trim, paint);
                }
            });
        parent.spawn((
            access::Indicator,
            Mesh3d(fitted.map_or(&socket.indicator, |f| &f.lamp).clone()),
            MeshMaterial3d(self.indicators[0].clone()),
            pose,
            Visibility::Hidden,
            NotShadowCaster,
        ));
        parent
            .spawn((
                access::Motion::Cover(pose, socket.pin),
                pose,
                Visibility::Inherited,
            ))
            .with_children(|p| self.draw(p, fitted.map_or(&socket.cover, |f| &f.lid), paint));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolled_hatch_corners_swing_inside_the_marine_gasket() {
        let (_, lid, lamp) = Gunwale::parts();
        let dimensions = access::Cover::new(false);
        let hinge = access::Motion::Cover(Transform::IDENTITY, dimensions.pin());
        let center = Vec2::Y * (dimensions.y + HINGE_RELIEF * 0.5);
        let radius = OPENING_RADIUS - 0.002;
        let half = vec2(0.161, 0.211 + HINGE_RELIEF) * 0.5;
        for step in 0..=96 {
            let pose = hinge.pose(step as f32 / 96.);
            for p in lid.vertices().map(|p| pose.transform_point(p)) {
                if p.z <= 0.0178 {
                    // Use the narrowest part of the rubber surround
                    // through its full depth, including the hinge sweep.
                    let corner =
                        ((p.xy() - center).abs() - half + Vec2::splat(radius)).max(Vec2::ZERO);
                    assert!(corner.length() < radius, "hatch rub at {step}: {p:?}");
                }
                if step == 96 {
                    assert!(p.y > 0.054, "hatch interferes with the plug at {p:?}");
                }
            }
        }
        for p in lamp.vertices() {
            assert!(p.y > 0.056 && p.y < dimensions.pin().y - 0.007);
            assert!(p.z < 0.0014, "LED hits the door seal at {p:?}");
        }
    }

    #[test]
    fn cutaway_keeps_the_mating_surface_and_opens_the_wire_cup() {
        for (index, (_, _, radius)) in PINS.into_iter().enumerate() {
            let pin = cutaway(index);
            let contact = radius * 0.836;
            let touches = |point: Vec3| pin.vertices().any(|p| p.distance_squared(point) < 1e-10);
            assert!(touches(vec3(0., 0., pin_tip_z(index))));
            assert!(touches(vec3(contact, 0., -0.0095)));
            assert!(touches(vec3(0., 0., -0.029)));
            for p in pin.vertices() {
                assert!(p.is_finite());
                assert!(p.z <= pin_tip_z(index) + 1e-6);
                if p.z > -0.019 {
                    assert!(p.xy().length() < radius * 0.84);
                }
                if p.z < -0.02901 {
                    assert!(p.xy().length() > radius * 0.4);
                }
            }
        }
    }

    // Shoot rays through the top recess and, on cars, both DC shoulders.
    // The first body hit must be behind the 25 mm bore and in front of
    // the back of the 93.5 mm flange. Use actual glTF and cab triangles.
    #[test]
    fn sockets_have_solid_backing_and_clear_bores() {
        for (kind, variant, file, scale) in [
            (Compact, Some(0), "hot-hatchback", 1.),
            (Sedan, Some(1), "sport-sedan", 0.945),
            (Suv, Some(2), "luxury-suv", 0.915),
            (Crossover, Some(3), "electric-fastback", 0.98),
            (Motorcycle, None, "street-motorcycle", 1.),
            (Scooter, None, "scooter", 1.),
            (Pickup, None, "", 1.),
            (Tractor, None, "", 1.),
            (Semi, None, "", 1.),
            (Firetruck, None, "", 1.),
            (Bus, None, "", 1.),
        ] {
            let frame = access::inlet(kind, variant);
            let car_scale = if variant.is_some() {
                super::super::super::CAR_SCALE
            } else {
                1.
            };
            let mut probes = vec![Vec2::ZERO, vec2(0., 0.037), vec2(0., -0.037)];
            for side in SIDES {
                probes.push(vec2(side * 0.038, 0.));
                if !matches!(kind, Scooter | Motorcycle) {
                    probes.push(vec2(side * 0.035, -0.073));
                }
            }
            let mut depth = vec![f32::NEG_INFINITY; probes.len()];
            let mut raycast = |tri: [Vec3; 3]| {
                let [a, b, c] = tri.map(|p| {
                    frame.rotation.inverse() * (p * scale - frame.translation) * car_scale
                });
                let (e, f) = (b - a, c - a);
                let det = e.xy().perp_dot(f.xy());
                if det.abs() < 1e-10 {
                    return;
                }
                for (&q, z) in probes.iter().zip(&mut depth) {
                    let d = q - a.xy();
                    let (u, v) = (d.perp_dot(f.xy()) / det, e.xy().perp_dot(d) / det);
                    if u >= 0. && v >= 0. && u + v <= 1. {
                        *z = z.max(a.z + u * e.z + v * f.z);
                    }
                }
            };
            if file.is_empty() {
                coachwork(kind).triangles().for_each(&mut raycast);
            } else {
                vehicle::tests::inspect_mesh(file, "Body", |_, points, indices| {
                    for tri in indices.as_chunks::<3>().0 {
                        raycast([points[tri[0]], points[tri[1]], points[tri[2]]]);
                    }
                });
            }
            for (p, d) in probes.into_iter().zip(depth) {
                assert!(
                    (-0.0935..-0.025).contains(&d),
                    "{kind:?} at {p:?} depth {d}"
                );
            }
        }
    }

    #[test]
    fn the_hook_drops_behind_the_catch_and_clears_it_on_release() {
        use crate::live::charger;
        // The AC handle latches on a two-wheeler and on the upper part
        // of a car's combo inlet. DC handles only fit the combo inlet.
        for (model, bike) in [
            (1, true),
            (1, false),
            (2, false),
            (3, false),
            (4, false),
            (5, false),
        ] {
            let (socket, _, hinge) = receptacle(bike, true);
            let height = socket
                .vertices()
                .filter(|p| p.x.abs() < 0.009 && p.z > -0.0055 && p.z < -0.0006 && p.y < 0.05)
                .map(|p| p.y)
                .fold(f32::NEG_INFINITY, f32::max);
            assert!((height - 0.0462).abs() < 0.0001);
            let arm = charger::rocker(model);
            let vertices = arm
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            let seat = charger::seated(Transform::IDENTITY);
            for tick in 0..=20 {
                let pose = seat.mul_transform(charger::latch(model, tick as f32 / 20.));
                let mut low = f32::INFINITY;
                for p in vertices {
                    let q = pose.transform_point(Vec3::from_array(*p));
                    if q.z > 0. {
                        continue;
                    }
                    low = low.min(q.y);
                    assert!(
                        q.y > 0.04275 && q.y < hinge.y - 0.017,
                        "hook outside the keyway, model {model}, {q:?}"
                    );
                    assert!(q.y > height || q.z < -0.0053, "hook crossing catch {q:?}");
                }
                assert!(low.is_finite());
                if tick == 0 {
                    assert!(low < height - 0.002);
                }
                if tick == 20 {
                    assert!(low > height + 0.001);
                }
            }
        }
    }

    #[test]
    fn cover_opens_clear_of_both_plug_shoulders() {
        for (bike, close) in [(false, false), (true, false), (false, true), (true, true)] {
            let (socket, cover, pin) = receptacle(bike, close);
            let hinge = access::Motion::Cover(Transform::IDENTITY, pin);
            let closed = hinge.pose(0.);
            let open = hinge.pose(1.);
            assert!(open.transform_point(pin).distance(pin) < 1e-6);
            let kind = if bike { Scooter } else { Sedan };
            let socket_frame = access::inlet(kind, None);
            for step in 0..=24 {
                let amount = step as f32 / 24.;
                let finger = access::hatch(socket_frame, amount, kind);
                let frame = socket_frame.mul_transform(hinge.pose(amount));
                let local = frame.rotation.inverse() * (finger - frame.translation);
                assert!(
                    cover.vertices().any(|p| {
                        (p.z - local.z).abs() < 0.0001 && (p.y - local.y).abs() < 0.003
                    })
                );
                assert!(local.x.abs() < 0.0001 && local.y < -0.05);
            }
            for p in cover.vertices() {
                assert!(closed.transform_point(p).z > 0.);
                let top = if bike { 0.045 } else { 0.054 };
                assert!(open.transform_point(p).y > top, "lid in plug at {p:?}");
            }
            // The first 19 mm are open except for the male terminals.
            // Check the exact mating pattern shared with the leads.
            for (i, (x, y, r)) in PINS.into_iter().enumerate() {
                let tip = vec3(x, y, pin_tip_z(i));
                let present = socket.vertices().any(|p| p.distance_squared(tip) < 1e-10);
                assert_eq!(present, !bike || i < 5);
                if present {
                    let spring = vec3(x + r * 0.836, y, -0.0095);
                    assert!(
                        socket
                            .vertices()
                            .any(|p| p.distance_squared(spring) < 1e-10)
                    );
                }
            }
            for p in socket.vertices().filter(|p| (-0.019..=0.).contains(&p.z)) {
                let upper = p.xy().length() <= 0.033;
                let offset = vec2(p.x.clamp(-0.019, 0.019), PINS[5].1);
                let lower = !bike && p.xy().distance(offset) <= 0.0195;
                if upper || lower {
                    assert!(
                        PINS.iter()
                            .any(|&(x, y, r)| p.xy().distance(vec2(x, y)) < 0.84 * r),
                        "inlet touches seated nose outside a channel: {p:?}"
                    );
                }
            }
        }
    }
}
