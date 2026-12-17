//! Door, metering and mechanical hardware for a fictional service panel.
use super::*;
use std::f32::consts::PI;

const BODY: u32 = 0x929c9e;
const IVORY: u32 = 0xdad8cb;
const EDGE: u32 = 0x485761;
const SLATE: u32 = 0x22333d;
const SEAL: u32 = 0x151c22;
const CHROME: u32 = 0xd1cfc3;
const RED: u32 = 0xd73522;
const GOLD: u32 = 0xf9b537;

mod breakers;
#[cfg(test)]
pub(super) use breakers::HandleType;
pub(super) use breakers::{branch, drawing, lamp, lever, outline, trace};
mod housing;
mod leaves;
mod loom;
mod meter;
mod ratings;
pub(super) use ratings::disconnect;

pub(super) use housing::enclosure;
pub(super) use leaves::door;
pub(super) use meter::{led, lit, meter, needle, segment};

pub(super) fn spare(m: &mut Layers) {
    let p = &mut m.enamel;
    let plate = vec3(0., 0.006, -0.042);
    p.plate(plate, vec3(0.344, 0.191, 0.016), 0.004, SEAL);
    p.plate(
        plate + Vec3::Z * 0.01,
        vec3(0.335, 0.18, 0.017),
        0.004,
        0x69777c,
    );
    m.ink.label(
        plate + Vec3::Z * 0.019,
        vec2(0.207, 0.052),
        false,
        [1536, 1408, 512, 128],
    );
    for y in [-0.062, 0.062] {
        p.plate(
            plate + vec3(0., y, 0.02),
            vec3(0.245, 0.008, 0.004),
            0.002,
            0x8a9594,
        );
    }
    for x in [-0.147, 0.147] {
        m.steel.screw(plate + vec3(x, 0., 0.019), 0.009);
    }
}

pub(super) fn shackle() -> Layers {
    let mut m = Layers::default();
    let mut path = vec![vec3(-0.021, -0.059, LOCK.z)];
    for i in 0..=18 {
        let angle = i as f32 * PI / 18.;
        path.push(
            LOCK + vec3(
                -0.021 * angle.cos(),
                0.042 + 0.021 * angle.sin(),
                -0.004 * angle.sin(),
            ),
        );
    }
    path.push(vec3(0.021, -0.035, LOCK.z));
    m.steel.tube(&path, 0.0047, CHROME);
    m
}

pub(super) fn padlock() -> Layers {
    let mut m = Layers::default();
    m.enamel.plate(LOCK, vec3(0.078, 0.068, 0.034), 0.009, RED);
    m.steel.plate(
        LOCK + Vec3::Y * 0.027,
        vec3(0.077, 0.009, 0.034),
        0.004,
        CHROME,
    );
    for side in [-1., 1.] {
        let socket = LOCK + vec3(side * 0.021, 0.031, 0.);
        m.enamel
            .rod(socket, socket + Vec3::Y * 0.005, 0.008, 0x292f33);
        m.steel.rod(
            socket + Vec3::Y * 0.005,
            socket + Vec3::Y * 0.006,
            0.006,
            CHROME,
        );
        for j in -2..=2 {
            m.enamel.plate(
                LOCK + vec3(side * 0.038, j as f32 * 0.008, 0.),
                vec3(0.004, 0.004, 0.022),
                0.0018,
                0x8f2018,
            );
        }
    }
    m.enamel.plate(
        LOCK - Vec3::Y * 0.030,
        vec3(0.078, 0.008, 0.033),
        0.003,
        0x8f2118,
    );
    m.ink.label(
        LOCK + Vec3::Z * 0.018,
        vec2(0.061, 0.030),
        false,
        [1792, 640, 256, 128],
    );
    m.steel
        .disc(LOCK + vec3(0., -0.023, 0.016), 0.006, 0.005, 0xd8b86b);
    m.enamel
        .block([0., LOCK.y - 0.023, 0.023], [0.006, 0.0019, 0.002], SEAL);
    m
}

pub(super) fn tag() -> Layers {
    let mut m = Layers::default();
    m.enamel
        .plate(CARD, CARD_SIZE.extend(0.004), 0.002, 0xe2dfc5);
    m.steel.disc(EYELET, 0.008, 0.005, 0xe4ca84);
    m.enamel.disc(EYELET + Vec3::Z * 0.003, 0.004, 0.002, SEAL);
    for s in [-1., 1.] {
        let loop_path = std::array::from_fn::<_, 12, _>(|i| {
            let t = i as f32 / 11.;
            let bend = (PI * t).sin();
            (EYELET + Vec3::Z * 0.004) * t + vec3(0., (0.012 * s - 0.003) * bend, 0.009 * bend)
        });
        m.enamel.tube(&loop_path, 0.00185, 0xe9e3c7);
    }
    m
}

pub(super) fn signature(index: usize) -> Layers {
    let mut m = Layers::default();
    for side in [-1., 1.] {
        m.ink.label(
            CARD + Vec3::Z * (side * 0.0025),
            CARD_SIZE - Vec2::splat(0.001),
            side < 0.,
            [index * 256, 512, 256, 400],
        );
    }
    m
}
