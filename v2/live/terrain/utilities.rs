//! Equipment is drawn once at the anchor, never at its occupied cells.
//! Service access, guard rails and doors all stay inside purchased footprints.
use super::*;
use kilowatt_tycoon::resources::TileContent;
use kwt_engine::grid::geometry::{transformer_blocks, transformer_size_m};

fn apron(b: &mut Block, x: f32, z: f32) {
    b.stone.block([x, 0.068, z], [7.753, 0.153, 7.757], STONE);
    markings(b, x, z);
}

fn markings(b: &mut Block, x: f32, z: f32) {
    for s in [-1., 1.] {
        b.paint
            .block([x + s * 3.49, 0.145, z], [0.102, 0.012, 6.96], 0xd09730);
        for t in [-1., 1.] {
            let u = x + s * 3.165;
            let v = z + t * 2.92;
            b.fixtures.post(u, v, 0.138, 0.274, 0.18, STEEL);
            b.fixtures.post(u, v, 0.26, 1.171, 0.089, 0xf0ad1b);
            b.paint.post(u, v, 0.91, 1.02, 0.091, STEEL);
            b.paint.post(u, v, 0.762, 0.829, 0.091, IVORY);
            b.fixtures.post(u, v, 1.165, 1.195, 0.092, STEEL);
            for i in 0..5 {
                panel(
                    &mut b.paint,
                    vec3(x + s * (2.088 + i as f32 * 0.267), 0.152, z + t * 3.473),
                    vec3(0.127, 0.01, 0.514),
                    Quat::from_rotation_y(0.688 * s * t),
                    0xe3a42a,
                );
            }
        }
    }
}

mod burnout;
mod power;
pub(super) use burnout::wreck;
pub(super) use power::{laminate, solar, transformer};

mod amenities;
mod booster;
mod brand;
mod equipment;
pub(super) use amenities::amenity;
pub(super) use booster::booster;
pub(super) use equipment::{battery, security};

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
    fn burned_transformers_are_unlit_and_stay_on_their_pads() {
        for kva in [100., 500., 1000., 2500.] {
            let mut b = Block::default();
            wreck(&mut b, 0., 0., kva);
            assert!(b.lights.0.is_none() && b.windows.0.is_none());
            for batch in [b.stone, b.fixtures, b.walls, b.paint] {
                let mesh = batch.0.unwrap();
                let positions = mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                assert!(
                    positions
                        .iter()
                        .all(|p| p[0].abs() < 4. && p[2].abs() < 4. && p[1] < 4.3)
                );
            }
        }
    }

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
