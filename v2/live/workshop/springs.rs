//! One degree of freedom for the split sleeve in the macro cutaway.
//! The turned shoulder cams the relaxed leaves open. Find the largest
//! contraction that clears the pin, then use that weight on the GPU. The
//! mating profile stays fixed and the bus and crimp never move.
use super::charger::{PIN_BEVEL, PIN_RATIO, PINS, SPRING_ROWS};
use bevy::{
    asset::RenderAssetUsages,
    mesh::morph::{MeshMorphWeights, MorphAttributes, MorphTargetImage},
    prelude::*,
};

#[derive(Component)]
pub(super) struct Sleeve;

// Radial travel as a fraction of nominal radius. The free leaves bow
// inwards between the lead-in chamfer and the rigid band at the rear.
// Repeated use gives the metal a small permanent set.
fn contraction(z: f32, wear: f32) -> (f32, f32) {
    let length = if z < 0.00950 { 0.00670 } else { -0.00530 };
    let x = (1. + (z - 0.00950) / length).clamp(0., 1.);
    let range = 0.071 - 0.044 * wear.clamp(0., 1.);
    (
        range * x * x * (3. - 2. * x),
        range * 6. * x * (1. - x) / length,
    )
}

fn free_at(depth: f32, wear: f32) -> f32 {
    // Even the largest insulating tip fits through a relaxed sleeve.
    // Over each linear segment the minimum clearance must occur at
    // either a spring profile vertex or a bevel vertex.
    let mut free = 1.0_f32;
    for pair in SPRING_ROWS.windows(2) {
        let [(a, r0, _), (b, r1, _)] = [pair[0], pair[1]];
        if depth - PIN_BEVEL[0].0 < a {
            break;
        }
        let f0 = contraction(a, wear).0;
        let f1 = contraction(b, wear).0;
        let mut limit = |u: f32, ratio: f32| {
            let curl = f0 + (f1 - f0) * u;
            if curl > 0.00001 {
                let bore = r0 + (r1 - r0) * u;
                // Keep the same tiny radial clearance as the seated mesh.
                free = free.min((bore - ratio * PIN_RATIO - 0.001) / curl);
            }
        };
        for (z, ratio) in PIN_BEVEL {
            let u = (depth - z - a) / (b - a);
            if (0. ..=1.).contains(&u) {
                limit(u, ratio);
            }
        }
        let d = depth - a;
        let mut ratio = 1.;
        for bevel in PIN_BEVEL.windows(2) {
            let [(start, low), (end, high)] = [bevel[0], bevel[1]];
            if d <= end {
                ratio = low + (high - low) * ((d - start) / (end - start)).clamp(0., 1.);
                break;
            }
        }
        limit(0., ratio);
    }
    free.clamp(0., 1.)
}

fn vertex(p: Vec3, n: Vec3, radius: f32) -> MorphAttributes {
    let (curl, slope) = contraction(p.z, 0.);
    let radial = p.with_z(0.).normalize_or_zero();
    let offset = -radial * (radius * curl);
    // Inverse transpose of the radial displacement. Saw cut walls and
    // the first and last rings keep their normals.
    let normal = (n + Vec3::Z * (radius * slope * n.dot(radial))).normalize_or_zero();
    MorphAttributes::new(offset, normal - n, Vec3::ZERO)
}

pub(super) fn rig(
    mesh: &mut Mesh,
    images: &mut Assets<Image>,
    pin: usize,
) -> (Sleeve, MeshMorphWeights) {
    let positions = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    let normals = mesh
        .attribute(Mesh::ATTRIBUTE_NORMAL)
        .unwrap()
        .as_float3()
        .unwrap();
    let deltas = positions
        .iter()
        .zip(normals)
        .map(|(&p, &n)| vertex(Vec3::from(p), Vec3::from(n), PINS[pin].2));
    let morph = MorphTargetImage::new(
        std::iter::once(deltas),
        positions.len(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .expect("single contact fits a morph texture");
    mesh.set_morph_targets(images.add(morph.0));
    (Sleeve, MeshMorphWeights::new(vec![1.]).unwrap())
}

pub(super) fn deflection(depth: f32, wear: f32) -> f32 {
    1. - free_at(depth, wear)
}

// The morph is the full bow of a factory-new spring. Scale its weight
// continuously so scrubbing cycles does not allocate a texture per visit.
fn weight(depth: f32, wear: f32) -> f32 {
    free_at(depth, wear) * contraction(0.0095, wear).0 / contraction(0.0095, 0.).0
}

pub(super) fn update(
    depth: f32,
    wear: f32,
    sleeves: &mut Query<&mut MeshMorphWeights, With<Sleeve>>,
) {
    for mut morph in sleeves {
        let free = weight(depth, wear);
        if free != morph.weights()[0] {
            morph.weights_mut()[0] = free;
        }
    }
}

pub(super) fn spread_mm(depth: f32, pin: usize, wear: f32) -> f32 {
    PINS[pin].2 * contraction(0.0095, wear).0 * deflection(depth, wear) * 1000.
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::charger::{pin_reach, sample_contact};

    #[test]
    fn leaves_open_progressively_and_do_not_intersect_the_shank() {
        for i in 0..=20 {
            let wear = i as f32 / 20.;
            let mut last = 0.;
            for tick in 0..=1525 {
                let overlap = tick as f32 * 0.00001;
                let load = deflection(overlap, wear);
                let actual = weight(overlap, wear) * contraction(0.0095, 0.).0;
                let expected = (1. - load) * contraction(0.0095, wear).0;
                assert!((actual - expected).abs() < 1e-7);
                assert!((-0.00001..=1.).contains(&load));
                assert!(
                    load >= last - 1e-4,
                    "spring reversed at {overlap}, {wear}, {last}, {load}"
                );
                // Even the largest DC terminal should open the jaws by
                // less than one axial step per step of the shoulder.
                let travel = (load - last).abs() * PINS[6].2 * contraction(0.0095, wear).0;
                assert!(travel < 0.00001, "spring jump of {travel} at {overlap}");
                last = load;
                for &(z, r, _) in SPRING_ROWS {
                    let bore = r - contraction(z, wear).0 * (1. - load);
                    if z <= overlap - 0.00255 {
                        assert!(bore > PIN_RATIO);
                    } else {
                        assert!(bore > 0.824 * PIN_RATIO);
                    }
                }
            }
            assert_eq!(deflection(0.005, wear), 0.);
            assert!(last > 0.999);
        }
        assert!(spread_mm(pin_reach(6), 6, 0.) > 2. * spread_mm(pin_reach(6), 6, 1.));
    }

    #[test]
    fn spring_travel_tracks_each_socket_continuously_across_finish_changes() {
        for index in 0..PINS.len() {
            let mut last = spread_mm(pin_reach(index), index, 0.);
            for tick in 1..=1000 {
                let next = spread_mm(pin_reach(index), index, tick as f32 * 0.001);
                assert!(next < last && last - next < 0.0004);
                last = next;
            }
        }
    }

    #[test]
    fn only_leaves_move_and_the_cut_face_stays_flat() {
        for (pin, &(_, _, radius)) in PINS.iter().enumerate() {
            let mesh = sample_contact(if pin < 2 { 1 } else { 2 }, pin, 2)
                .pop()
                .unwrap();
            let pts = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            let normals = mesh
                .attribute(Mesh::ATTRIBUTE_NORMAL)
                .unwrap()
                .as_float3()
                .unwrap();
            let mut moved = 0;
            for (&point, &normal) in pts.iter().zip(normals) {
                let (p, n) = (Vec3::from(point), Vec3::from(normal));
                let delta = vertex(p, n, radius);
                let free = p + delta.position;
                if p.z >= 0.0148 || p.z <= 0.0028 {
                    assert!(delta.position.length() < 1e-8);
                }
                if p.x.abs() < 1e-7 {
                    assert!(free.x.abs() < 1e-7);
                }
                assert!((n + delta.normal).is_normalized());
                assert_eq!(free.z, p.z);
                if free.distance(p) > 0.00001 {
                    moved += 1;
                }
            }
            assert!(moved > 1000);
        }
    }
}
