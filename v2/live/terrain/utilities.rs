//! Equipment is drawn once at the anchor, never at its occupied cells.
//! Service access, guard rails and doors all stay inside purchased footprints.
use super::*;
use kilowatt_tycoon::resources::TileContent;

fn apron(b: &mut Block, x: f32, z: f32) {
    b.stone.block([x, 0.068, z], [7.753, 0.153, 7.757], STONE);
    for s in [-1., 1.] {
        b.paint
            .block([x + s * 3.49, 0.145, z], [0.102, 0.012, 6.96], 0xd09730);
        for t in [-1., 1.] {
            let u = x + s * 3.165;
            let v = z + t * 2.92;
            b.fixtures.post(u, v, 0.138, 0.274, 0.18, STEEL);
            b.fixtures.post(u, v, 0.26, 1.171, 0.089, 0xf0ad1b);
            b.paint.post(u, v, 0.91, 1.02, 0.091, STEEL);
        }
    }
}

fn transformer_blocks(kva: f32) -> i32 {
    if kva >= 2500. {
        4
    } else if kva >= 1000. {
        3
    } else if kva >= 500. {
        2
    } else {
        1
    }
}

pub(in super::super) fn transformer_size(kva: f32) -> (f32, f32) {
    let count = transformer_blocks(kva) as f32;
    (1.39 * count + 0.48, 1.91 + count * 0.26)
}

pub(super) fn transformer(b: &mut Block, x: f32, z: f32, kva: f32) {
    apron(b, x, z);
    let count = transformer_blocks(kva);
    let (width, top) = transformer_size(kva);
    b.fixtures
        .block([x, 0.241, z], [width + 0.18, 0.198, 3.45], STEEL);
    b.fixtures.block(
        [x, (top + 0.313) * 0.5, z],
        [width, top - 0.31, 3.08],
        0x4c6457,
    );
    b.fixtures
        .block([x, top, z], [width + 0.182, 0.142, 3.25], 0x748079);
    for col in 0..count {
        let u = x + (col as f32 - (count - 1) as f32 * 0.5) * 1.39;
        for s in [-1., 1.] {
            let v = z + s * 1.569;
            b.fixtures
                .block([u, top * 0.546, v], [1.34, top - 0.502, 0.092], 0x617c69);
            for k in 0..8 {
                b.fixtures.block(
                    [u, 0.59 + 0.075 * k as f32, v + s * 0.061],
                    [0.944, 0.036, 0.041],
                    STEEL,
                );
            }
            b.paint.block(
                [u, top - 0.62, v + s * 0.051],
                [0.39, 0.28, 0.019],
                0xffb82b,
            );
            b.fixtures.block(
                [u + 0.54, 1.376, v + s * 0.095],
                [0.038, 0.226, 0.088],
                STEEL,
            );
        }
        for t in [-1., 0., 1.] {
            let v = z + t * 0.915;
            b.fixtures.post(u, v, top, top + 0.68, 0.087, 0x4a4141);
            for i in 0..4 {
                let y = top + 0.176 + i as f32 * 0.117;
                b.fixtures.post(u, v, y, y + 0.071, 0.163, 0x3e3230);
            }
            b.fixtures
                .post(u, v, top + 0.642, top + 0.73, 0.093, 0xbe8654);
        }
    }
    for s in [-1., 1.] {
        for k in -8..=8 {
            b.fixtures.block(
                [
                    x + s * (width / 2. + 0.151),
                    top * 0.56,
                    z + 0.145 * k as f32,
                ],
                [0.345, top - 0.85, 0.071],
                0x394f44,
            );
        }
    }
}

// Standalone ground array (3x2), separate from purchased parking roofs.
pub(super) fn solar(b: &mut Block, x: f32, z: f32) {
    let (w, d, h) = (11.45_f32, 7.5, 2.55);
    b.fixtures.block([x, h, z], [w, 0.26, d], 0x90232a);
    b.fixtures.block([x, h + 0.142, z], [w, 0.032, d], 0x989e9f);
    b.lights
        .block([x, h - 0.06, z + d / 2.], [w, 0.055, 0.04], IVORY);
    for s in [-1., 1.] {
        let u = x + s * (w / 2. - 0.15);
        b.stone.block([u, 0.064, z], [0.719, 0.137, 1.07], STONE);
        b.fixtures.post(u, z, 0.131, h, 0.10, STEEL);
        b.fixtures.post(u, z, 0., 0.38, 0.146, 0x393939);
        b.paint.post(u, z, 0.34, 0.398, 0.149, 0xe7a637);
        b.fixtures
            .block([u, h - 0.199, z], [0.17, 0.154, d - 0.24], 0x858586);
        for dz in [-1., 1.] {
            b.fixtures.rod(
                vec3(u, h - 0.81, z),
                vec3(u, h - 0.215, z + dz * 1.14),
                0.061,
                STEEL,
            );
        }
    }
    // Power conversion enclosure, weather hood and an enclosed raceway.
    let u = x - w / 2. + 0.603;
    b.fixtures
        .block([u, 1.171, z], [0.703, 1.193, 0.904], 0xf0eee6);
    b.fixtures
        .block([u, 1.78, z], [0.754, 0.073, 1.061], 0x59696e);
    b.fixtures.post(u, z, 1.802, h - 0.17, 0.059, STEEL);
    for sign in [-1., 1.] {
        let v = z + 0.461 * sign;
        b.fixtures
            .block([u, 1.317, v], [0.477, 0.305, 0.026], STEEL);
        b.windows.block(
            [u, 1.332, v + sign * 0.016],
            [0.283, 0.094, 0.029],
            0xa9cdb4,
        );
        for i in 0..4 {
            b.fixtures.block(
                [u, 0.738 + i as f32 * 0.062, v],
                [0.447, 0.029, 0.036],
                0x77746f,
            );
        }
        b.fixtures
            .post(u + sign * 0.105, z, 0., 0.591, 0.047, 0x615850);
    }
    b.fixtures
        .block([x, h - 0.181, z], [w - 0.16, 0.129, 0.128], 0x878381);
    for k in -8..=8 {
        b.fixtures.block(
            [x, h + 0.184, z + d * (k as f32 / 18.)],
            [w - 0.046, 0.008, 0.012],
            0x788694,
        );
    }
    let n = (w / 0.87).floor();
    for k in 0..n as i32 {
        for side in [-1., 1.] {
            let u = x - w / 2. + (k as f32 + 0.5) * w / n;
            b.fixtures.block(
                [u, h + 0.184, z + side * d / 4.],
                [0.013, 0.008, d / 2. - 0.091],
                0x526776,
            );
            b.fixtures.block(
                [
                    x - w / 2. + (k as f32 + 0.5) * w / n,
                    h + 0.15,
                    z + side * d / 4.,
                ],
                [w / n - 0.04, 0.06, d / 2. - 0.05],
                0x172c42,
            );
        }
    }
}

mod amenities;
mod equipment;
pub(super) use amenities::amenity;
pub(super) use equipment::{battery, booster, security};

fn facing(side: f32) -> Quat {
    if side > 0. {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_y(std::f32::consts::PI)
    }
}

fn panel(batch: &mut Batch, at: Vec3, size: Vec3, rotation: Quat, tint: u32) {
    batch.add(Cuboid::default().into(), at, size, rotation, tint);
}

// The same storefront font on a tilted roof, a reverse frontage or a
// cabinet end. Move the triangulated letters into the existing surface.
fn label(batch: &mut Batch, text: &str, at: Vec3, size: Vec2, rotation: Quat) {
    let mut sign = Block::default();
    streets::lettering::sign(&mut sign, text, Vec3::ZERO, size.x, size.y, IVORY);
    if let Some(letters) = sign.paint.0 {
        batch.add(letters, at, Vec3::ONE, rotation, IVORY);
    }
}

fn fan(b: &mut Block, center: Vec3, radius: f32) {
    let Vec3 { x, y, z } = center;
    b.fixtures.block(
        [x, y + 0.036, z],
        [2.12 * radius, 0.106, 2.12 * radius],
        0x627375,
    );
    b.fixtures
        .post(x, z, y + 0.081, y + 0.116, radius, 0xa1a8a5);
    b.fixtures
        .post(x, z, y + 0.11, y + 0.13, radius * 0.929, 0x192630);
    for i in 0..7 {
        let rot = Quat::from_rotation_y(i as f32 * std::f32::consts::TAU / 7.);
        panel(
            &mut b.fixtures,
            center + rot * vec3(0., 0.147, 0.471 * radius),
            vec3(0.234 * radius, 0.048, 0.744 * radius),
            rot * Quat::from_rotation_y(0.283),
            0x52656a,
        );
    }
    b.fixtures
        .post(x, z, y + 0.12, y + 0.189, radius * 0.177, 0x909993);
    for j in -4..=4 {
        let t = j as f32 * 0.191;
        b.fixtures.block(
            [x + t * radius, y + 0.208, z],
            [0.024, 0.035, radius * 1.972 * (1. - t * t).sqrt()],
            0x889194,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transformer_ratings_have_distinct_silhouettes_inside_two_tiles() {
        let counts = [100., 500., 1000., 2500.].map(transformer_blocks);
        assert_eq!(counts, [1, 2, 3, 4]);
        for kva in [100., 500., 1000., 2500.] {
            let mut b = Block::default();
            transformer(&mut b, 0., 0., kva);
            let m = b.fixtures.0.unwrap();
            let verts = m
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            assert!(
                verts
                    .iter()
                    .all(|p| p[0].abs() < 4. && p[2].abs() < 4. && p[1] < 4.3)
            );
        }
    }

    #[test]
    fn equipment_and_doors_stay_inside_purchased_footprints() {
        for kind in [
            BatteryPad,
            SecurityPad,
            SolarPad,
            BoosterPad,
            DumpsterPad,
            AmenityWifiRestrooms,
            AmenityLoungeSnacks,
            AmenityRestaurant,
            AmenityDriverRestLounge,
        ] {
            let (w, d) = kind.structure_size().map_or((1, 1), |s| s.dimensions());
            let (x, z) = (w as f32 * 2., d as f32 * 2.);
            let mut b = Block::default();
            match kind {
                BatteryPad => battery(&mut b, 0., 0.),
                SecurityPad => security(&mut b, 0., 0.),
                SolarPad => solar(&mut b, 0., 0.),
                BoosterPad => booster(&mut b, 0., 0.),
                DumpsterPad => locations::bin(&mut b, 0., 0.),
                _ => amenity(&mut b, vec3(2. - x, 0., z - 2.), kind),
            }
            if kind.is_amenity() {
                // Both eaves carry solid type facing the elevated camera.
                let normals = b
                    .windows
                    .0
                    .as_ref()
                    .unwrap()
                    .attribute(Mesh::ATTRIBUTE_NORMAL)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                for side in [-1., 1.] {
                    assert!(
                        normals
                            .iter()
                            .filter(|n| n[1] > 0.76 && side * n[2] > 0.55)
                            .count()
                            > 32,
                        "{kind:?} missing tilted entrance sign on side {side}"
                    );
                }
            }
            for batch in [
                b.stone,
                b.brick,
                b.walls,
                b.fixtures,
                b.paint,
                b.windows,
                b.glass,
                b.lights,
                Batch(Some(b.foliage.mesh())),
            ] {
                if let Some(m) = batch.0 {
                    let verts = m
                        .attribute(Mesh::ATTRIBUTE_POSITION)
                        .unwrap()
                        .as_float3()
                        .unwrap();
                    for p in verts {
                        assert!(
                            p[0].abs() < x && p[2].abs() < z,
                            "{kind:?} at {p:?} outside {x}x{z} half-extents"
                        );
                        if kind.is_amenity() {
                            assert!(
                                p[0].abs() >= 0.78
                                    || p[2].abs() <= z - 1.79
                                    || !(0.13..2.18).contains(&p[1]),
                                "{kind:?} fixture at {p:?} blocks the entrance"
                            );
                        }
                    }
                }
            }
        }
    }
}
