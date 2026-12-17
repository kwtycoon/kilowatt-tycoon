//! Power bench contact, instrument and test lead all follow the wand tip.
use super::*;
const FEED: Vec3 = vec3(0.078, 1.359, -0.453);
pub(super) const LENGTH: u8 = 14;
const DIVS: f32 = LENGTH as f32;

fn arc(probe: Transform, t: f32) -> Vec3 {
    let from = probe.transform_point(Vec3::Y * 0.204);
    let a = probe.transform_point(Vec3::Y * 0.33);
    let mid = from.lerp(BENCH + FEED, 0.49) + vec3(0.063, 0.064, -0.095);
    let to = BENCH + FEED;
    let f = |a: Vec3, b: Vec3, c: Vec3, u: f32| a.lerp(b, u).lerp(b.lerp(c, u), u);
    let bend = vec3(0.054, -0.093, -0.095);
    if t <= 0.5 {
        let u = t * 2.;
        f(from, a, mid - bend, u).lerp(f(a, mid - bend, mid, u), u)
    } else {
        let u = 2. * t - 1.;
        let b = to - Vec3::X * 0.165;
        f(mid, mid + bend, b, u).lerp(f(mid + bend, b, to, u), u)
    }
}

pub(super) fn flex(i: u8, probe: Transform) -> Transform {
    let p = arc(probe, i as f32 / DIVS);
    let next = arc(probe, (i + 1) as f32 / DIVS);
    let d = next - p;
    Transform::from_translation(p.midpoint(next))
        .with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y)))
        .with_scale(vec3(1., d.length() + 0.002, 1.))
}

pub(super) fn meter(b: &mut Block) {
    let f = &mut b.fixtures;
    let at = |x, y, z| (BENCH + vec3(x, y, z)).to_array();
    // Graduations and divisions behind the two traces.
    for j in 0..9 {
        f.block(
            at(0.0895, 1.531, -0.914 + j as f32 * 0.051),
            [0.0015, 0.322, 0.002],
            0x445467,
        );
        f.block(
            at(0.0895, 1.377 + j as f32 * 0.038, -0.707),
            [0.0015, 0.002, 0.42],
            0x445467,
        );
    }
    for i in 0..6 {
        let z = -0.821 + 0.042 * i as f32;
        f.block(at(0.085, 1.391, z), [0.004, 0.026, 0.036], 0x243e43);
    }
    for side in SIDES {
        let p = BENCH + vec3(0.087, 1.333, -0.689 + side * 0.23);
        f.rod(p - Vec3::X * 0.008, p + Vec3::X * 0.018, 0.008, TIN);
    }
    let port = BENCH + FEED;
    f.rod(port, port + Vec3::X * 0.039, 0.021, RUBBER);
    f.rod(port, port + Vec3::X * 0.012, 0.015, RED);
}

fn contact(t: f32) -> (Vec3, f32) {
    let p = tester(t).translation - BENCH;
    let channel = (p.z / 0.076 + 2.5).round();
    let lit = 1. - ease(p.y, 1.167, 1.177);
    (BENCH + vec3(-0.147, 1.169, (channel - 2.5) * 0.076), lit)
}

pub(super) fn light(t: f32) -> Transform {
    let (p, lit) = contact(t);
    // Retract inside the opaque cassette between readings.
    Transform::from_translation(p - Vec3::Y * (0.037 * (1. - lit)))
}

pub(super) fn cursor(t: f32) -> Transform {
    let (p, lit) = contact(t);
    let col = (p.z - BENCH.z) / 0.076 + 2.5;
    Transform::from_translation(
        BENCH + vec3(0.081 + 0.033 * (1. - lit), 1.392, -0.821 + 0.042 * col),
    )
}

pub(super) fn build(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let red = MeshMaterial3d(materials.add(StandardMaterial {
        base_color: lot::color(0xc91f1c),
        perceptual_roughness: 0.56,
        ..default()
    }));
    let lead = Mesh3d(meshes.add(Cylinder::new(0.005, 1.).mesh().resolution(7)));
    for i in 0..LENGTH {
        root.spawn((Job::Flex(i), lead.clone(), red.clone(), flex(i, tester(0.))));
    }
    let mint = lot::color(0x55ffa6);
    let indicator = MeshMaterial3d(materials.add(StandardMaterial {
        base_color: mint,
        emissive: mint.to_linear() * 3.36,
        ..default()
    }));
    for (job, dimensions) in [
        (Job::Channel, vec3(0.023, 0.016, 0.041)),
        (Job::Readout, vec3(0.006, 0.023, 0.032)),
    ] {
        root.spawn((
            job,
            Mesh3d(meshes.add(Cuboid::from_size(dimensions))),
            indicator.clone(),
            job.prop(0.),
        ));
    }
}

#[cfg(test)]
#[test]
fn lead_stays_connected_and_light_tracks_the_tip() {
    for frame in 0..553 {
        let t = frame as f32 / 30.;
        let tip = tester(t);
        let (p, light) = contact(t);
        if light > 0.98 {
            assert!((tip.translation.z - p.z).abs() < 0.012);
        }
        let mut last = tip.transform_point(Vec3::Y * 0.204);
        for i in 0..LENGTH {
            let segment = flex(i, tip);
            assert!(segment.transform_point(-Vec3::Y * 0.5).distance(last) < 0.0022);
            last = segment.transform_point(Vec3::Y * 0.5);
        }
        assert!(last.distance(BENCH + FEED) < 0.0011);
    }
}
