//! Folding frames occupy the edge of one parking approach. Origin at ground level.
use super::*;
use std::f32::consts::FRAC_PI_2;

fn cone_anchor(berth: bool) -> Vec3 {
    if berth {
        vec3(0.688, 0., 0.128)
    } else {
        vec3(1.097, 0., 0.303)
    }
}

/// Cones sit outside the frames. Include the furthest corner of the rotated
/// rubber foot, and the back legs when the smaller dock barrier is used.
pub(in crate::live) fn barrier_half_size(berth: bool) -> Vec2 {
    let extent = cone_anchor(berth).xz() + Vec2::splat(0.17);
    extent.max(vec2(0.5, 0.32))
}

pub(in crate::live) fn barriers(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
    berth: bool,
) {
    let mut m = Layers::default();
    if berth {
        frame(&mut m, 0., 1.);
    } else {
        for s in [-1., 1.] {
            frame(&mut m, s * 0.515, s);
        }
    }
    for s in [-1., 1.] {
        cone(&mut m.enamel, cone_anchor(berth) * vec3(s, 1., 1.));
    }
    m.draw(parent, meshes, &Finish::new(materials, server), None);
}

fn frame(m: &mut Layers, x: f32, side: f32) {
    let p = &mut m.enamel;
    let colour = 0xf48421;
    let iron = 0x646759;
    for u in [-1., 1.] {
        let leg = x + u * 0.37;
        let joint = vec3(leg, 0.884, 0.);
        m.steel.rod(
            joint - Vec3::X * 0.058,
            joint + Vec3::X * 0.058,
            0.032,
            iron,
        );
        for s in [-1., 1.] {
            // Offset the front and back legs across the thickness of the hinge.
            let head = joint + Vec3::X * (s * 0.024);
            let foot = vec3(head.x, 0.038, 0.242 * s);
            let r = Quat::from_rotation_arc(Vec3::Y, (head - foot).normalize());
            p.add(
                paint::bevel(vec3(0.043, 0.886, 0.061), 0.004),
                (head + foot) * 0.5,
                Vec3::ONE,
                r,
                colour,
            );
            p.plate(foot, vec3(0.112, 0.075, 0.145), 0.012, 0x262827);
            p.plate(
                foot + Vec3::Y * 0.037,
                vec3(0.078, 0.032, 0.108),
                0.008,
                0x494947,
            );
            m.steel.rod(
                joint + vec3(0., -0.51, 0.),
                head + vec3(0., -0.515, s * 0.147),
                0.012,
                iron,
            );
        }
    }
    for s in [-1., 1.] {
        let y = 0.84;
        let top = vec3(x, y, 0.067 * s);
        p.plate(top, vec3(0.98, 0.203, 0.046), 0.012, 0xefeadd);
        m.ink.label(
            top + Vec3::Z * (s * 0.024),
            vec2(0.942, 0.173),
            s < 0.,
            [1536, 768, 322, 60],
        );
        // Stamped strap over the reflective board.
        let badge = top + Vec3::Z * (s * 0.03);
        p.plate(badge, vec3(0.506, 0.156, 0.013), 0.004, 0x363c3b);
        m.ink.label(
            badge + Vec3::Z * (s * 0.007),
            vec2(0.493, 0.146),
            s < 0.,
            [1152, 0, 640, 192],
        );
        let board = vec3(x, 0.394, s * 0.188);
        p.plate(board, vec3(0.969, 0.144, 0.033), 0.01, 0xe5e2ce);
        m.ink.label(
            board + Vec3::Z * (s * 0.017),
            vec2(0.944, 0.119),
            s < 0.,
            [1536, 768, 354, 46],
        );
        for u in [-1., 1.] {
            let at = vec3(x + 0.398 * u, 0., 0.);
            for (y, z) in [(0.866, 0.092), (0.798, 0.092), (0.394, 0.205)] {
                m.steel
                    .disc(at + vec3(0., y, z * s), 0.011, 0.008, 0xb5aea4);
            }
        }
    }
    // Amber lens with a protective black lip and concentric ribs.
    let lamp = vec3(x + 0.378 * side, 1.06, 0.);
    p.plate(
        lamp - Vec3::Y * 0.084,
        vec3(0.118, 0.079, 0.098),
        0.009,
        0x303532,
    );
    p.disc(lamp, 0.086, 0.058, 0x3e423a);
    p.disc(lamp, 0.077, 0.07, 0xea8015);
    for j in 0..5 {
        p.disc(
            lamp,
            0.068 - 0.01 * j as f32,
            0.075 + 0.004 * j as f32,
            if j % 2 == 0 { 0xffb71a } else { 0xfa991d },
        );
    }
    m.lit.disc(lamp, 0.034, 0.094, 0xffaf24);
    m.lit.disc(lamp, 0.023, 0.097, 0xffe868);
}

fn cone(p: &mut Batch, center: Vec3) {
    p.add(
        paint::bevel(vec3(0.279, 0.032, 0.279), 0.012),
        center + Vec3::Y * 0.016,
        Vec3::ONE,
        Quat::from_rotation_y(-FRAC_PI_2 * 0.12),
        0x20252c,
    );
    let orange = 0xf24c16;
    p.post(center.x, center.z, 0.031, 0.048, 0.125, 0x972d12);
    let radius = |y| 0.12 - 0.181 * y;
    for (low, high, tint) in [
        (0.048, 0.15, orange),
        (0.15, 0.226, 0xfff9df),
        (0.226, 0.292, orange),
        (0.292, 0.351, 0xfff9df),
        (0.351, 0.466, orange),
    ] {
        let shape = ConicalFrustum {
            radius_top: radius(high),
            radius_bottom: radius(low),
            height: high - low,
        };
        p.add(
            shape.mesh().resolution(24).build(),
            center + Vec3::Y * ((low + high) * 0.5),
            Vec3::ONE,
            Quat::IDENTITY,
            tint,
        );
    }
    p.post(center.x, center.z, 0.466, 0.467, 0.032, 0x401907);
    p.add(
        Torus::new(0.026, 0.042)
            .mesh()
            .major_resolution(24)
            .minor_resolution(6)
            .build(),
        center + Vec3::Y * 0.467,
        Vec3::ONE,
        Quat::IDENTITY,
        orange,
    );
}
