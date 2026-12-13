//! One printed schedule on the breaker and at the work point.
//! The atlas holds individual digits, including for partial row loads.
use super::*;

pub(super) fn amps(ink: &mut Batch, center: Vec3, width: f32, value: u16) {
    let text = format!("{value}A");
    let pitch = (width / text.len() as f32).min(width * 0.26);
    for (i, digit) in text.bytes().enumerate() {
        let glyph = if digit == b'A' {
            10
        } else {
            (digit - b'0') as usize
        };
        let x = (i as f32 - (text.len() - 1) as f32 * 0.5) * pitch;
        ink.label(
            center + Vec3::X * x,
            vec2(pitch, width * 0.30),
            false,
            [1024 + glyph * 88, 2048, 88, 128],
        );
    }
}

pub(super) fn supply(ink: &mut Batch, at: Vec3, width: f32, device: Breaker) {
    let voltage = match (device.volts, device.poles) {
        (240, Poles::Two) => 0,
        (220, Poles::PhaseNeutral) => 1,
        (480, Poles::Three) => 2,
        (380, Poles::Three) => 3,
        _ => unreachable!("missing supply legend"),
    };
    amps(ink, at + Vec3::Y * (width * 0.125), width, device.amps);
    ink.label(
        at - Vec3::Y * (width * 0.173),
        vec2(width, width * 0.246),
        false,
        [voltage * 512, 2272, 512, 112],
    );
}

pub(super) fn id(ink: &mut Batch, at: Vec3, width: f32, c: Circuit, number: Option<usize>) {
    let (prefix, n) = match c {
        Circuit::Main => {
            ink.label(
                at + Vec3::Y * (width * 0.158),
                vec2(width, width * 0.32),
                false,
                [1536, 1280, 512, 128],
            );
            ink.label(
                at - Vec3::Y * (width * 0.166),
                vec2(width * 0.93, width * 0.28),
                false,
                [1792, 128, 256, 128],
            );
            return;
        }
        Circuit::Row(i) => ([1216, 256, 384, 128], i + 1),
        _ => ([960, 256, 256, 128], number.expect("installed label")),
    };
    ink.label(
        at - Vec3::X * (width * 0.30),
        vec2(width * 0.405, width * 0.255),
        false,
        prefix,
    );
    ink.number(at + Vec3::X * (width * 0.218), width * 0.575, false, n);
}

pub(in super::super) fn disconnect(
    at: Vec3,
    model: usize,
    number: usize,
    device: Breaker,
) -> Layers {
    let mut m = Layers::default();
    let (width, height) = match model {
        1 => (0.258, 0.036),
        2 => (0.198, 0.087),
        _ => (0.256, 0.103),
    };
    m.enamel.plate(at, vec3(width, height, 0.018), 0.003, SLATE);
    let face = at + Vec3::Z * 0.010;
    if model == 1 {
        m.ink.label(
            face - Vec3::X * 0.067,
            vec2(0.116, 0.028),
            false,
            [1536, 2384, 512, 96],
        );
        id(
            &mut m.ink,
            face + Vec3::X * 0.030,
            0.069,
            Circuit::Bay,
            Some(number),
        );
        supply(&mut m.ink, face + Vec3::X * 0.097, 0.050, device);
    } else {
        let top = face + Vec3::Y * (height * 0.30);
        m.ink.label(
            top - Vec3::X * (width * 0.115),
            vec2(width * 0.72, height * 0.265),
            false,
            [0, 2576, 768, 96],
        );
        m.ink.label(
            top + Vec3::X * (width * 0.359),
            vec2(width * 0.23, height * 0.265),
            false,
            [768, 2576, 256, 96],
        );
        let lower = face - Vec3::Y * (height * 0.158);
        id(
            &mut m.ink,
            lower - Vec3::X * (width * 0.217),
            width * 0.51,
            Circuit::Bay,
            Some(number),
        );
        supply(
            &mut m.ink,
            lower + Vec3::X * (width * 0.278),
            width * 0.393,
            device,
        );
    }
    m
}
