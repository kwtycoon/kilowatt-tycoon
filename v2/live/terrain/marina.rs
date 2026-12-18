//! Breakwater Marina, Kingston. The playable quay joins the two public
//! waterfronts. Only scenery lives here; moving hulls, water, the six
//! cabinets and their working lines all have separate simulation owners.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use streets::turn_row;

mod frontage;
mod lake;
mod parking;
mod quay;
mod sail;
pub(super) use sail::clubhouse_sloop;
mod shore;

pub(super) fn camper(b: &mut Block, p: Vec3, i: i32) {
    parking::camper(b, p, i);
}

pub(super) fn divider(b: &mut Block, p: Vec3, i: i32) {
    parking::divider(b, p, i);
}

const LAKE: f32 = -0.48;
const BERTHS: [f32; 6] = [-30., -18., -6., 6., 18., 30.];
// Relative to the berth centreline, in quay coordinates.
const BOW_EYE: Vec3 = vec3(-1.20, -0.080, -12.69);
const STERN_CLEAT: Vec3 = vec3(-1.43, 0.10, -18.35);
const MILK: u32 = 0xf4eedc;
const ENAMEL: u32 = 0x16435a;
const PORT: u32 = 0xb33122;
const GOLD: u32 = 0xf6b243;
const IRON: u32 = 0x2a393d;
const ALLOY: u32 = 0xa8b3af;
const OAK: u32 = 0xa16e47;

pub(super) fn district(
    b: &mut Block,
    trees: &mut streets::Trees,
    lamps: &mut Vec<Vec3>,
    rng: &mut StdRng,
) {
    quay::build(b, lamps);
    sail::club(b);
    lake::coast(b, rng);
    shore::town(b, trees, lamps, rng);
}

fn frustum(base: f32, lip: f32, height: f32, sides: u32) -> Mesh {
    bevy::math::primitives::ConicalFrustum {
        radius_top: lip,
        radius_bottom: base,
        height,
    }
    .mesh()
    .resolution(sides)
    .build()
}

fn radial(yaw: f32) -> Vec3 {
    vec3(yaw.cos(), 0., yaw.sin())
}

fn beam(batch: &mut Batch, a: Vec3, end: Vec3, width: f32, height: f32, tint: u32) {
    let v = end - a;
    batch.add(
        Cuboid::default().into(),
        a.midpoint(end),
        vec3(width, height, v.length()),
        Quat::from_rotation_arc(Vec3::Z, v.normalize()),
        tint,
    );
}

/// Rectangular strips through paired points. Keep separate normals at the
/// chines of a hull and at the folds in a sail. The hint picks the visible
/// side and permits winding both sides of a piece of thin fabric.
fn skin(batch: &mut Batch, sections: &[[Vec3; 2]], face: Vec3, color: u32) {
    let mut pos = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    for part in sections.windows(2) {
        let [[a, b], [c, d]] = [part[0], part[1]];
        let n = (d - a).cross(c - b).normalize_or(face);
        let flip = n.dot(face) < 0.;
        let first = pos.len() as u32;
        pos.extend([a, b, c, d].map(|p| p.to_array()));
        let normal = if flip { -n } else { n };
        normals.extend([normal.to_array(); 4]);
        let order = if flip {
            [0, 2, 1, 2, 3, 1]
        } else {
            [0, 1, 2, 2, 1, 3]
        };
        indices.extend(order.map(|i| first + i));
    }
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0., 0.]; pos.len()])
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices));
    batch.add(mesh, Vec3::ZERO, Vec3::ONE, Quat::IDENTITY, color);
}

fn ring(batch: &mut Batch, p: Vec3, axis: Vec3, radius: f32, thickness: f32, color: u32) {
    batch.add(
        Torus::new(radius - thickness, radius + thickness)
            .mesh()
            .major_resolution(18)
            .minor_resolution(6)
            .build(),
        p,
        Vec3::ONE,
        Quat::from_rotation_arc(Vec3::Y, axis),
        color,
    );
}

pub(in crate::live) fn label(
    b: &mut Block,
    text: &str,
    center: Vec3,
    size: Vec2,
    angle: Quat,
    tint: u32,
) {
    let mut letters = Block::default();
    marina_sign(&mut letters, text, Vec3::ZERO, size.x, size.y, tint);
    if let Some(mut mesh) = letters.paint.0 {
        mesh.transform_by(Transform::from_translation(center).with_rotation(angle));
        if let Some(ref mut paint) = b.paint.0 {
            paint.merge(&mesh).expect("waterfront lettering");
        } else {
            b.paint.0 = Some(mesh);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harbour_clears_the_active_basin_and_both_road_lanes() {
        let mut b = Block::default();
        let mut lamps = Vec::new();
        let mut trees = streets::Trees::default();
        district(
            &mut b,
            &mut trees,
            &mut lamps,
            &mut StdRng::seed_from_u64(1966 + SiteArchetype::Marina as u64),
        );
        let mut ties = [[false; 2]; 6];
        let mut pier_ends = [false; 6];
        for batch in [
            &b.walls,
            &b.stone,
            &b.brick,
            &b.fixtures,
            &b.lights,
            &b.paint,
            &b.windows,
            &b.glass,
            &b.paving,
            &b.gravel,
            &b.mulch,
        ] {
            let Some(m) = &batch.0 else { continue };
            for (_, values) in m.attributes() {
                assert_eq!(m.count_vertices(), values.len());
            }
            // Test whole triangles, including faces whose vertices straddle
            // the pocket. The fairway at z=-34 needs 7.4 m on both
            // sides for the widest ripples behind a cruising boat.
            for triangle in m.triangles().unwrap() {
                let [a, b, c] = triangle.vertices;
                let lo = a.min(b).min(c);
                let hi = a.max(b).max(c);
                assert!(
                    lo.x > -40.5 || hi.x < -43.5 || lo.z > -19.96 || hi.z < -33.,
                    "waiting pocket {lo:?}..{hi:?}"
                );
                assert!(lo.z > -26.6 || hi.z < -41.4, "fairway wake {lo:?}..{hi:?}");
                assert!(
                    lo.x > 37. || hi.x < -37. || lo.z > -20.2 || hi.z < -45.,
                    "turning basin {lo:?}..{hi:?}"
                );
            }
            for &xyz in m
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
            {
                let p = Vec3::from(xyz);
                assert!(p.is_finite());
                assert!(p.y <= 0.01 || !(28.1..35.9).contains(&p.z), "road {p:?}");
                if p.x.abs() < 46.9 && (59.85..61.65).contains(&p.z) {
                    assert!(p.y < 0.16, "promenade {p:?}");
                }
                if (-51.4..-48.).contains(&p.x) && (39.0..47.).contains(&p.z) {
                    assert!(p.y < 0.16, "host {p:?}");
                }
                if !(-20.18..-12.02).contains(&p.z) {
                    continue;
                }
                for (i, x) in BERTHS.into_iter().enumerate() {
                    let bow = p - Vec3::X * x - BOW_EYE;
                    // Only the recessed bow eye may project into the
                    // tapered nose clearance below the walking surface.
                    let eye = bow.abs().cmple(vec3(0.071, 0.056, 0.044)).all();
                    assert!(eye || (p.x - x).abs() >= 1.269, "slip {i} {p:?}");
                    if (p.x - x + 2.19).abs() < 0.91 && (p.z + 20.12).abs() < 0.002 {
                        pier_ends[i] = true;
                    }
                    let aft = p - Vec3::X * x - STERN_CLEAT;
                    ties[i][0] |=
                        bow.z.abs() < 0.012 && (0.032..0.056).contains(&bow.xy().length());
                    ties[i][1] |= aft.x.abs() < 0.015 && (0.04..0.07).contains(&aft.yz().length());
                }
            }
        }
        assert!(pier_ends.into_iter().all(|s| s));
        assert!(ties.into_iter().flatten().all(|s| s));
    }
}
