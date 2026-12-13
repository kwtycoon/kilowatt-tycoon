//! Station colours and the four-bolt mark shared by signs and equipment.
use super::{Block, panel};
use bevy::prelude::*;

pub(super) const NAVY: u32 = 0x0a1624;
pub(super) const GOLD: u32 = 0xffc442;
pub(super) const MINT: u32 = 0x6ce3b2;
pub(super) const TEAL: u32 = 0x08746f;

// Kilowatt Tycoon's four-bolt mark (assets/ui/logo_mark.png), built into
// the same painted mesh as the trim so it needs no extra texture or draw.
pub(super) fn logo(b: &mut Block, center: Vec3, q: Quat, scale: f32) {
    let at = |u, v, f| center + q * (vec3(u, v, f) * scale);
    panel(
        &mut b.paint,
        center,
        vec3(0.94, 0.6, 0.028) * scale,
        q,
        GOLD,
    );
    panel(
        &mut b.paint,
        center,
        vec3(0.6, 0.94, 0.026) * scale,
        q,
        GOLD,
    );
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            b.paint.rod(
                at(x * 0.3, y * 0.3, -0.012),
                at(x * 0.3, y * 0.3, 0.012),
                0.17 * scale,
                GOLD,
            );
            let bolt = at(x * 0.197, y * 0.197, 0.025);
            for t in [-1., 1.] {
                let half = Triangle2d::new(
                    vec2(-0.196, -0.02) * t,
                    vec2(0.02, -0.02) * t,
                    vec2(0.02, 0.196) * t,
                );
                b.paint.add(half.into(), bolt, Vec3::splat(scale), q, NAVY);
            }
        }
    }
}
