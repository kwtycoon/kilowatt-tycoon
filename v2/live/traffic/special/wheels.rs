//! Tyres and wheels are local to their axle centres. Distinct front/rear
//! revolved profiles keep the reflections continuous as the hub turns.
use super::*;

/// Sweep a block of tread across the crown. The outer edges of tractor
/// tyres roll down onto the sidewall, the road tread has a much lower
/// shoulder and fine transverse cuts between the circumferential grooves.
fn tread_block(k: &mut Kit, farm: bool, index: usize, sign: f32, r: f32, h: f32) {
    let count = if farm { 23. } else { 54. };
    let start = TAU * (index as f32 + 0.16 * sign) / count;
    let span = if farm { 0.105 } else { 0.092 };
    let at = |x: f32, radius: f32, sweep: f32| {
        let rim = |dz: f32, ds: f32| {
            let (s, c) = (start + sweep + sign * dz * span).sin_cos();
            vec3(x * h * sign, s * r * (radius + ds), c * r * (radius + ds))
        };
        let depth = if farm { -0.099 } else { -0.019 };
        [
            rim(-0.54, depth),
            rim(-0.42, 0.),
            rim(0.42, 0.),
            rim(0.54, depth),
        ]
    };
    let mut sweep = |a: [Vec3; 4], b: [Vec3; 4]| {
        for i in 0..3 {
            k.quad(
                if i == 1 { (0, 0x2d2d2c) } else { RUBBER },
                [a[i], b[i], b[i + 1], a[i + 1]],
            );
        }
    };
    if farm {
        let a = at(-0.038, 0.995, 0.113);
        let b = at(0.378, 1., 0.021);
        let c = at(0.782, 0.976, -0.059);
        let d = at(0.951, 0.91, -0.067);
        sweep(a, b);
        sweep(b, c);
        sweep(c, d);
        k.quad((0, 0x222322), [d[3], d[2], d[1], d[0]]);
        k.quad(RUBBER, a);
    } else {
        let a = at(0.551, 1., 0.019);
        let b = at(0.789, 0.988, -0.006);
        let c = at(0.897, 0.957, -0.014);
        sweep(a, b);
        sweep(b, c);
        k.quad(RUBBER, [c[3], c[2], c[1], c[0]]);
    }
}

pub(super) fn wheel(kind: VehicleType, a: &Axle) -> Kit {
    let mut k = Kit::default();
    let r = a.radius;
    let h = a.width * 0.5;
    let farm = kind == Tractor;
    let alloy = kind == Pickup;
    let axle = Vec3::X;
    let bead = if farm {
        0.475
    } else if alloy {
        0.613
    } else {
        0.562
    };
    let tread = if farm { 0.922 } else { 1. };
    let mut profile = vec![
        (-0.853, bead - 0.033),
        (-0.896, bead),
        (-0.938, bead + 0.029),
        (-0.966, bead + 0.092),
        (-1., (bead + tread) * 0.5),
        (-0.987, tread - 0.139),
        (-0.945, tread - 0.086),
        (-0.872, tread - 0.046),
        (-0.771, tread - 0.016),
        (-0.657, tread - 0.004),
    ];
    if !farm {
        // Distinct rain channels in the tread, rather than painted lines.
        for x in [-0.48, 0., 0.48] {
            profile.extend([
                (x - 0.056, 1.),
                (x - 0.04, 0.998),
                (x - 0.026, 0.982),
                (x + 0.026, 0.982),
                (x + 0.04, 0.998),
                (x + 0.056, 1.),
            ]);
        }
    } else {
        profile.push((0., tread))
    }
    for i in (0..10).rev() {
        let (x, y) = profile[i];
        profile.push((-x, y));
    }
    let profile: Vec<_> = profile.into_iter().map(|(x, y)| (x * h, y * r)).collect();
    k.lathe((0, 0x1f2021), Vec3::ZERO, axle, &profile, 64, false);
    let rim = bead * r;
    let tire = (0, 0x303132);
    let disc = (1, 0x82868a);
    let chrome = (1, 0xe9eaeb);
    // A recessed barrel makes the spaces between spokes read as depth.
    k.tube(INK, -axle * 0.275 * h, axle * 0.275 * h, rim * 0.98);
    for sign in SIDES {
        let out = axle * sign;
        let c = out * h;
        let lip = h * 0.928;
        for i in 0..if farm { 23 } else { 54 } {
            tread_block(&mut k, farm, i, sign, r, h);
        }
        // Moulded bead and a double raised line around the shoulder.
        for (x, y) in [
            (0.967, bead + 0.085),
            (1., (bead + tread) * 0.5),
            (0.987, tread - 0.147),
        ] {
            k.lathe(
                tire,
                Vec3::ZERO,
                out,
                &[
                    (h * x - 0.004, r * y + 0.004),
                    (h * x + 0.002, r * y + 0.002),
                    (h * x + 0.002, r * y - 0.002),
                    (h * x - 0.004, r * y - 0.004),
                ],
                48,
                false,
            );
        }
        let lip_finish = if farm { GOLD } else { STEEL };
        k.lathe(
            lip_finish,
            Vec3::ZERO,
            out,
            &[
                (-0.002, rim * 0.988),
                (lip * 0.818, rim * 0.988),
                (lip * 0.961, rim * 1.012),
                (lip, rim * 1.002),
                (lip + 0.004, rim * 0.969),
                (lip, rim * 0.922),
                (lip * 0.873, rim * 0.909),
                (-0.002, rim * 0.898),
            ],
            48,
            false,
        );
        k.hoop(
            if farm { GOLD } else { chrome },
            out * lip,
            out,
            rim * 0.964,
            0.004,
        );
        let recessed = a.z > 0. && !alloy && !farm;
        let cover = if recessed { 0.356 } else { 0.881 };
        if alloy {
            // Split-spoke road alloys and a vented brake rotor.
            let rotor = 0.766;
            k.lathe(
                disc,
                Vec3::ZERO,
                out,
                &[
                    (h * 0.38, rim * rotor),
                    (h * 0.482, rim * rotor),
                    (h * 0.5, rim * 0.735),
                    (h * 0.5, rim * 0.416),
                    (h * 0.512, rim * 0.39),
                ],
                48,
                true,
            );
            k.hoop(GRAPHITE, c * 0.504, out, rim * (rotor - 0.123), 0.004);
            for i in 0..24 {
                let (s, c) = (TAU * i as f32 / 24.).sin_cos();
                let p = vec3(0., s, c) * rim * 0.677 + out * h * 0.495;
                k.tube(GRAPHITE, p, p + out * 0.002, 0.005);
            }
            let count = 6;
            for i in 0..count {
                let angle = TAU * i as f32 / count as f32;
                let (s, t) = angle.sin_cos();
                let d = vec3(0., s, t) * rim;
                let across = vec3(0., t, -s) * rim;
                let thickness = rim * 0.119;
                k.tube(
                    GRAPHITE,
                    c * 0.826 + d * 0.165,
                    c * 0.677 + d * 0.922,
                    thickness * 0.88,
                );
                for split in SIDES {
                    k.beam(
                        chrome,
                        c * 0.968 + d * 0.221,
                        c * 0.84 + d * 0.911 + across * 0.17 * split,
                        thickness * 0.74,
                        thickness * 0.68,
                    );
                }
            }
        } else {
            // Dished steel discs. Front heavy hubs protrude, driven hubs
            // sit inside the rim. The tractor has a deep yellow centre.
            let f = if farm { GOLD } else { (1, 0xb6bbc2) };
            let collar = h * cover;
            k.lathe(
                f,
                Vec3::ZERO,
                out,
                &[
                    (h * 0.6, rim * 0.929),
                    (h * 0.581, rim * 0.869),
                    (h * 0.589, rim * 0.805),
                    (collar * 0.968, rim * 0.594),
                    (collar, rim * 0.54),
                    (collar, rim * 0.262),
                ],
                48,
                false,
            );
            let recess = h * 0.589 + (collar * 0.968 - h * 0.589) * 0.45;
            for i in 0..10 {
                let (s, t) = (TAU * i as f32 / 10.).sin_cos();
                let pos = vec3(0., s, t) * rim * 0.704;
                let pocket = out * recess + pos;
                k.tube(
                    GRAPHITE,
                    pocket - out * 0.015,
                    pocket + out * 0.005,
                    rim * 0.111,
                );
                k.tube(INK, pocket + out * 0.003, pocket + out * 0.006, rim * 0.089);
            }
        }
        let cap = c * cover;
        k.tube(
            if farm { GOLD } else { GRAPHITE },
            Vec3::ZERO,
            cap + out * 0.012,
            rim * 0.286,
        );
        k.tube(STEEL, cap + out * 0.011, cap + out * 0.023, rim * 0.209);
        k.tube(
            if farm { GOLD } else { GRAPHITE },
            cap + out * 0.019,
            cap + out * 0.026,
            rim * 0.158,
        );
        let n = if kind == Pickup { 6 } else { 10 };
        for i in 0..n {
            let (s, t) = (TAU * i as f32 / n as f32).sin_cos();
            let p = cap + vec3(0., s, t) * rim * if alloy { 0.227 } else { 0.384 };
            let height = if alloy { 0.023 } else { 0.016 };
            k.tube(
                GRAPHITE,
                p - out * 0.003,
                p + out * (height - 0.009),
                rim * 0.073,
            );
            k.lathe(
                if alloy { GRAPHITE } else { chrome },
                p,
                out,
                &[
                    (height - 0.011, rim * 0.056),
                    (height, rim * 0.056),
                    (height + 0.002, rim * 0.043),
                ],
                6,
                true,
            );
            k.tube(
                if alloy { STEEL } else { GRAPHITE },
                p + out * height,
                p + out * (height + 0.003),
                rim * 0.027,
            );
        }
        // A stem at the inner lip breaks up the perfect radial repetition.
        let base = c * 0.819 + Vec3::Z * rim * 0.832;
        k.tube(INK, base + Vec3::Z * 0.031, base + out * 0.023, 0.01);
        k.tube(STEEL, base + out * 0.021, base + out * 0.028, 0.007);
    }
    k
}
