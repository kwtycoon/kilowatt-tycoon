//! Static, tile-owned planting. Lay out drifts rather than evenly spaced
//! specimens. Keep roots, arching tips and seed heads inside the verge.
use super::*;
use crate::live::scenery::Spray;

const TURN: f32 = 2.3999631;
const MEADOW: [u32; 6] = [0x465528, 0x687835, 0x83903e, 0x93a152, 0xb2a552, 0xc1a264];
const RUSH: [u32; 6] = [0x35472a, 0x475e33, 0x617239, 0x798438, 0x95934a, 0xbba468];
const COPPER: [u32; 6] = [0x572d21, 0x813324, 0xa03e24, 0xc65522, 0xcb7331, 0xe59041];
const JADE: [u32; 6] = [0x123f2c, 0x175532, 0x296738, 0x4c803d, 0x738e34, 0x99ac47];
const DRY: [u32; 6] = [0x785634, 0x967044, 0xab8148, 0xbb9653, 0xd0ad6e, 0xdfc28a];

fn radial(yaw: f32) -> Vec3 {
    let (s, c) = yaw.sin_cos();
    vec3(c, 0., s)
}

// One asymmetrical tapered strap. The tip rolls away from the midrib;
// broad leaves bow out under their weight, fine inner blades stand up.
fn arch(b: &mut Block, root: Vec3, reach: Vec3, height: f32, fall: f32, width: f32, tint: u32) {
    let side = reach.cross(Vec3::Y).normalize_or(Vec3::Z) * width;
    let up = Vec3::Y * height;
    let tip = root + reach + up * (1. - fall);
    b.foliage.ribbon(
        &[
            (root, side * 0.27),
            (root + up * 0.56 + reach * 0.14, side),
            (root + up * (0.88 - fall * 0.24) + reach * 0.53, side * 0.71),
            (tip, (side - up * 0.008) * 0.042),
        ],
        tint,
    );
}

fn panicle(b: &mut Block, base: Vec3, yaw: f32, height: f32, tint: u32) {
    let dir = radial(yaw);
    let side = dir.cross(Vec3::Y);
    let knee = base + (0.039 * dir + 0.55 * Vec3::Y) * height;
    let stem = base + (0.19 * dir + 0.82 * Vec3::Y) * height;
    let plume = (0.14 * dir + 0.18 * Vec3::Y) * height;
    b.foliage.ribbon(
        &[
            (base, side * 0.005),
            (knee, side * 0.003),
            (stem, side * 0.002),
        ],
        0x927946,
    );
    let w = side * height * 0.017;
    b.foliage.ribbon(
        &[
            (stem, w * 0.26),
            (stem + plume * 0.48, w),
            (stem + plume, w * 0.05),
        ],
        tint,
    );
    for i in 0..6 {
        let t = i as f32 / 7.;
        b.foliage.blade(
            stem + plume * t,
            yaw + i as f32 * TURN,
            0.81 + t * 0.37,
            height * (0.087 - t * 0.035),
            0.005,
            tint,
        );
    }
}

pub(super) fn tussock(
    b: &mut Block,
    rng: &mut StdRng,
    at: Vec3,
    scale: f32,
    kind: SiteArchetype,
    seeded: bool,
) {
    let (colors, count, thickness) = match kind {
        SiteArchetype::FleetDepot => (DRY, 16, 0.008),
        SiteArchetype::ScooterHub => (JADE, 15, 0.034),
        SiteArchetype::GasStation => (RUSH, 30, 0.010),
        _ => (MEADOW, 26, 0.009),
    };
    let phase = rng.random_range(0.0..TAU);
    for i in 0..count {
        let angle = phase + i as f32 * TURN + rng.random_range(-0.25..0.25);
        let out = radial(angle);
        let t = (i as f32 / count as f32).sqrt();
        let h = (1.14 - 0.53 * t) * scale * rng.random_range(0.78..1.12);
        let w = thickness * rng.random_range(0.68..1.24);
        arch(
            b,
            at + out * (0.08 * scale * t),
            out * scale * (0.11 + t * 0.51) + vec3(0.021, 0., -0.012),
            h,
            t * t * 0.73,
            w,
            colors[rng.random_range(0..5)],
        );
    }
    if seeded && kind != SiteArchetype::ScooterHub {
        let color = if kind == SiteArchetype::FleetDepot {
            0xdab57a
        } else {
            0xe7c27b
        };
        for k in 0..rng.random_range(4..10) {
            let a = phase + k as f32 * TURN;
            panicle(
                b,
                at + radial(a) * 0.03,
                a,
                scale * rng.random_range(1.02..1.41),
                color,
            );
        }
    }
}

// A ring of older, spreading stems shields the fresh tips in the centre.
// The three-dimensional sprays are in the same foliage batch as the turf.
fn shrub(b: &mut Block, rng: &mut StdRng, root: Vec3, size: f32, colors: [u32; 6]) {
    let rotation = rng.random_range(0.0..TAU);
    for n in 0..12 {
        let angle = rotation + n as f32 * TURN;
        let dir = radial(angle);
        let side = dir.cross(Vec3::Y);
        let t = (n as f32 / 12.).sqrt();
        let axis = (dir * (0.49 * t) + Vec3::Y * (0.82 - 0.42 * t * t))
            * size
            * rng.random_range(0.85..1.06);
        let tip = root + axis;
        b.foliage
            .ribbon(&[(root, side * 0.008), (tip, side * 0.002)], 0x664729);
        for j in 0_usize..5 {
            let f = j as f32 * 0.16 + 0.32;
            let spread =
                dir * rng.random_range(0.18..0.30) + side * (if j % 2 == 0 { 0.15 } else { -0.15 });
            let rise = rng.random_range(0.09..0.36) + f * 0.16;
            let sway = (spread + Vec3::Y * rise) * size;
            let tint = colors[j / 2 + rng.random_range(0..4)];
            b.foliage.spray(
                root + f * axis,
                sway,
                sway.cross(Vec3::Y).normalize() * (0.16 * size),
                (dir + Vec3::Y * 0.81).normalize(),
                tint,
                Spray::Shrub,
                rng.random_range(0..4),
            );
        }
    }
}

// Yellow and rust flower heads face slightly different ways. Keep the
// ray petals and brown centres attached to the same bent, leafy stalk.
fn blooms(b: &mut Block, rng: &mut StdRng, at: Vec3, height: f32, kind: SiteArchetype) {
    let petals = match kind {
        SiteArchetype::ScooterHub => [0xbd3218, 0xf05227, 0xff7027],
        SiteArchetype::GasStation if rng.random_bool(0.52) => [0xc46629, 0xe68b2b, 0xe9ab4e],
        _ => [0xd89821, 0xf1b423, 0xffcc43],
    };
    let n = rng.random_range(7_usize..14);
    let theta = rng.random_range(0.0..TAU);
    for i in 0..n {
        let f = (i as f32 / n as f32).sqrt();
        let angle = theta + i as f32 * TURN;
        let dir = radial(angle);
        let side = dir.cross(Vec3::Y);
        let bottom = at + dir * (0.11 * f);
        let h = height * (1.14 - 0.37 * f * f) * rng.random_range(0.85..1.17);
        let tip = bottom + Vec3::Y * h + dir * (0.12 * f);
        b.foliage
            .ribbon(&[(bottom, side * 0.006), (tip, side * 0.002)], 0x657330);
        let leaf = tip - bottom;
        b.foliage.spray(
            bottom,
            leaf * 0.72,
            side * 0.105,
            dir,
            0x7b8c39,
            Spray::Shrub,
            i % 4,
        );
        let size = rng.random_range(0.029..0.057);
        let tone = petals[rng.random_range(0..3)];
        for j in 0..9 {
            let a = j as f32 * TAU / 9.;
            let elevation = a.cos() * 0.39 + rng.random_range(-0.17..0.15);
            b.foliage
                .blade(tip, a + angle, elevation, size, size * 0.244, tone);
        }
        for side in [-1., 1.] {
            b.foliage.blade(
                tip,
                angle + side * 0.88,
                1.54,
                size * 0.32,
                size * 0.255,
                0x813d12,
            );
        }
    }
}

pub(super) fn bed(
    b: &mut Block,
    rng: &mut StdRng,
    face: Vec3,
    out: Vec3,
    along: Vec3,
    kind: SiteArchetype,
) {
    let center = face - out * 0.82 + Vec3::Y * 0.067;
    let span = if along.x == 0. {
        [1.04, 0.034, 3.987]
    } else {
        [3.987, 0.034, 1.04]
    };
    b.mulch
        .block((center - Vec3::Y * 0.012).to_array(), span, 0xc9bbaa);
    for _ in 0..104 {
        let at =
            center + along * rng.random_range(-1.84..1.84) + out * rng.random_range(-0.42..0.42);
        let chips = [0x38251b, 0x4b3028, 0x674736, 0x332317, 0x805031, 0x886036];
        b.foliage.blade(
            at + Vec3::Y * 0.006,
            rng.random_range(0.0..TAU),
            0.072,
            rng.random_range(0.053..0.135),
            0.024,
            chips[rng.random_range(0..chips.len())],
        );
    }
    // Stagger two low borders, then group the taller specimens. Varying
    // the order per bed breaks the four-metre rhythm of the tile grid.
    let axis = if rng.random_bool(0.5) { along } else { -along };
    for n in 0..15 {
        let x = if n < 8 {
            -1.63 + n as f32 * 0.46
        } else {
            -1.39 + (n - 8) as f32 * 0.46
        };
        let at = center
            + axis * (x + rng.random_range(-0.09..0.09))
            + out * (if n < 8 { 0.247 } else { -0.247 } + rng.random_range(-0.056..0.056));
        let h = rng.random_range(0.139..0.277);
        tussock(b, rng, at, h, kind, false);
    }
    let mut x = -1.42_f32;
    let first = rng.random_range(0..4);
    for slot in 0..5 {
        let origin = center + axis * x + out * rng.random_range(-0.055..0.055);
        let size = rng.random_range(0.365..0.513);
        match (slot + first) % 4 {
            0 => blooms(b, rng, origin, size, kind),
            1 | 3 => {
                let palette = match kind {
                    SiteArchetype::ScooterHub => JADE,
                    SiteArchetype::GasStation if slot % 2 == 0 => COPPER,
                    _ if rng.random_bool(0.24) => COPPER,
                    _ => RUSH,
                };
                shrub(b, rng, origin, size, palette);
            }
            _ => tussock(b, rng, origin, size, kind, true),
        }
        x = (x + rng.random_range(0.621..0.81)).min(1.42);
    }
}

// Mown patches at the cell interior, longer and denser at the edge.
// A broad wind direction unifies the smaller clumps within each cell.
pub(in crate::live::terrain) fn turf(
    b: &mut Block,
    rng: &mut StdRng,
    center: Vec3,
    depth: f32,
    kind: SiteArchetype,
    fringe: bool,
) {
    let half = depth * 0.5 - 0.17;
    if half < 0.15 {
        return;
    }
    let (count, colors, growth) = match kind {
        SiteArchetype::FleetDepot | SiteArchetype::Dirtworks => {
            let count = if fringe {
                rng.random_range(3..8)
            } else {
                usize::from(rng.random_bool(0.17))
            };
            (count, DRY, 1.13)
        }
        SiteArchetype::Frostpeak => (15, RUSH, 0.7),
        SiteArchetype::ScooterHub => (25, JADE, 1.06),
        SiteArchetype::GasStation => (22, RUSH, 0.86),
        SiteArchetype::Marina | SiteArchetype::ParkingLot | SiteArchetype::Curbside => {
            (24, MEADOW, 0.77)
        }
    };
    let mut patch = Vec3::ZERO;
    let mut tone = 0_usize;
    for i in 0..count {
        if i % 3 == 0 {
            patch = vec3(
                rng.random_range(-1.67..1.67),
                0.049,
                rng.random_range(-half..half),
            );
            tone = rng.random_range(0..3);
        }
        let a = rng.random_range(0.0..TAU);
        let jump = radial(a) * rng.random_range(0.012..0.31);
        let scatter = (patch + jump).clamp(vec3(-1.81, 0., -half), vec3(1.81, 1., half));
        let edge = (scatter.x.abs() / 1.81).max(scatter.z.abs() / half);
        let h = rng.random_range(0.038..0.094) * growth * (0.84 + 0.53 * edge * edge);
        let root = center + scatter;
        // The mower leaves low, spreading broadleaf plants at the margins.
        // Cluster them around some roots, leaving the shorter turf exposed.
        if kind != SiteArchetype::FleetDepot && i % 3 == 0 && edge > 0.58 {
            for j in 0..3 {
                let dir = radial(a + j as f32 * TURN);
                b.foliage.spray(
                    root,
                    dir * 0.091 + Vec3::Y * (0.022 + h * 0.48),
                    dir.cross(Vec3::Y) * 0.047,
                    Vec3::Y,
                    colors[tone + j],
                    Spray::Shrub,
                    (i + j) % 4,
                );
            }
        }
        if i % 7 == 0 && matches!(kind, SiteArchetype::GasStation | SiteArchetype::ParkingLot) {
            let drift = root + radial(a) * 0.055 + Vec3::Y * 0.002;
            b.foliage
                .maple(drift, a, 0.064 + 0.034 * edge, FALL[i % 2][tone + 1]);
        }
        for k in 0..rng.random_range(3..7) {
            let dir = radial(a + k as f32 * TURN);
            let side = dir.cross(Vec3::Y) * rng.random_range(0.004..0.011);
            let base = root + dir * rng.random_range(0.0..0.032);
            let tip = base + (Vec3::Y + dir * 0.672 + Vec3::X * 0.176) * h;
            let mid = base.lerp(tip, 0.44) + (Vec3::Y - dir) * h * 0.186;
            b.foliage.ribbon(
                &[(base, side * 0.55), (mid, side), (tip, side * 0.059)],
                colors[tone + rng.random_range(0..3)],
            );
        }
    }
}

pub(super) fn litter(
    b: &mut Block,
    rng: &mut StdRng,
    face: Vec3,
    along: Vec3,
    span: f32,
    garden: bool,
) {
    let out = vec3(along.z, 0., -along.x);
    let gust = rng.random_range(-1.4..1.4);
    let rows = if garden { 3 } else { 2 };
    for _ in 0..rows {
        let anchor = rng.random_range(-0.38..0.38) * span;
        let swept = garden && rng.random_bool(0.57);
        let tint = rng.random_range(0..2);
        for _ in 0..rng.random_range(5..13) {
            let scatter = rng.random_range(-1_f32..1.);
            let x = (anchor + scatter * scatter.abs() * 0.58).clamp(-span * 0.44, span * 0.44);
            let (z, y) = if swept {
                (rng.random_range(0.12..0.32) + scatter.abs() * 0.21, 0.007)
            } else {
                (
                    -rng.random_range(0.39..0.86),
                    if garden { 0.073 } else { 0.051 },
                )
            };
            let at = face + along * x + out * z + Vec3::Y * (y + rng.random_range(0.0..0.005));
            let shade = FALL[tint][rng.random_range(0..6)];
            let yaw = gust + rng.random_range(-1.26..1.26);
            let size = rng.random_range(0.051..0.134);
            if rng.random_bool(0.64) {
                b.foliage.maple(at, yaw, size, shade);
            } else {
                b.foliage.blade(at, yaw, 0.084, size, size * 0.21, shade);
            }
        }
    }
}

// The leaflet ribs follow the same curved midline as their parent stem.
pub(super) fn frond(b: &mut Block, base: Vec3, yaw: f32, height: f32, spread: f32) {
    let out = radial(yaw);
    let side = out.cross(Vec3::Y);
    let crown = base + height * Vec3::Y + out * 0.074;
    let mut spine = [(crown, side * 0.011); 10];
    spine[0] = (base, side * 0.012);
    for (i, joint) in spine.iter_mut().enumerate().skip(2) {
        let t = (i - 1) as f32 / 8.;
        let stem = crown + out * (t * spread) + Vec3::Y * (0.18 * t - 0.297 * t * t);
        *joint = (stem, side * (0.011 - 0.010 * t));
        for s in [-1., 1.] {
            let reach = (s * side + out * (0.15 + t * 1.05)) * (0.23 - 0.14 * t);
            let tint = JADE[(i % 3) + if s > 0. { 2 } else { 1 }];
            let border = (out - side * s * 0.23) * (0.041 - 0.024 * t);
            b.foliage.ribbon(
                &[
                    (stem, border * 0.44),
                    (stem + 0.47 * reach + Vec3::Y * 0.039, border),
                    (stem + 0.81 * reach - Vec3::Y * 0.024, border * 0.68),
                    (stem + reach - Vec3::Y * (0.066 + 0.042 * t), border * 0.02),
                ],
                tint,
            );
        }
    }
    b.foliage.ribbon(&spine, 0x748239);
}

// Pale, upright rosettes in the sheltered cracks beside the desert scrub.
pub(super) fn rosette(b: &mut Block, root: Vec3, yaw: f32) {
    for i in 0..23 {
        let t = i as f32 / 23.;
        let shade = [0x546845, 0x6d8057, 0x85986c, 0x9fa87a][i % 4];
        let reach = radial(yaw + i as f32 * TURN) * (0.054 + t * 0.279);
        arch(
            b,
            root,
            reach,
            0.49 - 0.33 * t,
            0.26 * t,
            0.044 - 0.01 * t,
            shade,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turf_respects_the_recess_behind_parking_bays() {
        let depth = 4. - RECESS;
        for kind in SiteArchetype::all_variants() {
            let mut block = Block::default();
            turf(&mut block, &mut seed(2, 3), Vec3::ZERO, depth, *kind, true);
            let mesh = block.foliage.mesh();
            assert!(mesh.count_vertices() <= 1_700);
            for &v in mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
            {
                let p = Vec3::from_array(v);
                assert!(p.z.abs() < depth * 0.5 && p.x.abs() < 2.);
                assert!(p.y < 0.2);
            }
        }
    }

    #[test]
    fn planted_borders_stay_inside_their_tile_and_behind_the_curb() {
        for kind in [
            SiteArchetype::ParkingLot,
            SiteArchetype::GasStation,
            SiteArchetype::ScooterHub,
        ] {
            for i in 0..12 {
                let out = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z][i % 4];
                let along = out.cross(Vec3::Y);
                let mut block = Block::default();
                let mut rng = seed(i as i32, 2);
                bed(&mut block, &mut rng, Vec3::ZERO, out, along, kind);
                let mesh = block.foliage.mesh();
                assert!(mesh.count_vertices() < 14_000);
                for &v in mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap()
                {
                    let p = Vec3::from_array(v);
                    assert!(p.is_finite());
                    assert!(
                        p.dot(out) < -0.1 && p.dot(along).abs() <= 2.,
                        "{kind:?} {p:?}"
                    );
                    assert!(p.y < 0.96);
                }
            }
        }
    }
}
