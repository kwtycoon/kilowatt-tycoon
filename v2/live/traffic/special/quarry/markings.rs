//! Workshop markings from the same outlined type used on the gantries.
//! These share their parent's finish, so they pick up dust and abrasions.
use super::*;

pub(super) fn tail(k: &mut Kit) {
    k.face(
        (3, 0xb35d0d),
        vec3(0., 3.467, 7.812),
        vec3(3.286, 0.533, 0.058),
        0.04,
    );
    k.face(
        (3, 0xe09523),
        vec3(0., 3.471, 7.839),
        vec3(3.184, 0.469, 0.034),
        0.037,
    );
    k.face(
        INK,
        vec3(0., 3.477, 7.863),
        vec3(1.468, 0.382, 0.035),
        0.021,
    );
    k.stencil(
        crate::live::dirtworks::lettering("KEEP CLEAR", "DANGER"),
        vec3(0., 3.531, 7.887),
        vec2(1.29, 0.153),
        Quat::IDENTITY,
        IVORY,
    );
    k.stencil(
        crate::live::dirtworks::lettering("ELECTRIC HAULAGE", "ANGLE MORT"),
        vec3(0., 3.369, 7.887),
        vec2(1.245, 0.072),
        Quat::IDENTITY,
        LIP,
    );
    for s in SIDES {
        for j in 0..3 {
            let x = (0.778 + 0.251 * j as f32) * s;
            let v = |x, y| vec3(x, y, 7.862);
            for i in SIDES {
                let start = 3.466;
                let end = start + 0.209 * i;
                let x2 = x + 0.175 * s;
                let mut p = [
                    v(x, start),
                    v(x + 0.149 * s, start),
                    v(x2 + 0.149 * s, end),
                    v(x2, end),
                ];
                if s * i < 0. {
                    p.reverse();
                }
                k.quad(if j == 1 { IVORY } else { RED }, p);
            }
        }
        for j in 0..4 {
            let x = (0.226 + 0.393 * j as f32) * s;
            let p = vec3(x, 3.891, 7.834);
            k.tube(PLATE, p, p + Vec3::Z * 0.014, 0.031);
            k.tube(INK, p + Vec3::Z * 0.013, p + Vec3::Z * 0.025, 0.014);
        }
        // Tailgate clevises and retaining pin on the closing edge.
        k.block(
            FRAME,
            vec3(s * 1.729, 3.602, 7.848),
            vec3(0.082, 0.398, 0.093),
        );
        let a = vec3(1.731 * s, 3.482, 7.879);
        k.tube(PLATE, a - Vec3::Y * 0.124, a + Vec3::Y * 0.116, 0.06);
        for dy in [-0.092, 0.061] {
            k.tube(STEEL, a + Vec3::Y * dy, a + Vec3::Y * (dy + 0.037), 0.067);
        }
        let side = Quat::from_rotation_y(s * PI * 0.5);
        let p = vec3(1.896 * s, 3.345, 5.903);
        k.side(INK, p, vec3(0.057, 0.359, 0.759), 0.027);
        k.stencil(
            "DW",
            p + vec3(s * 0.035, 0.041, 0.),
            vec2(0.618, 0.171),
            side,
            LIP,
        );
        k.stencil(
            crate::live::dirtworks::lettering("AGGREGATES", "GRANULATS"),
            p + vec3(s * 0.035, -0.107, 0.),
            vec2(0.636, 0.071),
            side,
            IVORY,
        );
        for j in 0..5 {
            let z = 2.071 + j as f32 * 0.939;
            let v = vec3(s * 1.809, 2.561, z);
            k.block(IVORY, v, vec3(0.031, 0.074, 0.313));
            k.block(RED, v + Vec3::Z * 0.285, vec3(0.032, 0.076, 0.256));
        }
    }
}

pub(super) fn tyre(k: &mut Kit, m: Vec3, h: f32, r: f32) {
    let tint = (0, 0x6d6154);
    let relief = (0, 0x51453e);
    // Moulded haul rating on the outer face of the casing. Stagger
    // the witness marks to show rotation even at very low yard speeds.
    let face = Quat::from_rotation_y(m.x * PI * 0.5);
    for (angle, text) in [(0.0, "DW"), (PI, "E 4")] {
        let q = Quat::from_rotation_x(angle);
        let p = m * h * 1.027 + q * (Vec3::Y * (r * 0.621));
        k.stencil(text, p, vec2(r * 0.316, r * 0.084), q * face, tint);
    }
    for i in 0..15 {
        let theta = (i as f32 + 0.58) * TAU / 15.;
        if theta.sin().abs() < 0.264 {
            continue;
        }
        let q = Quat::from_rotation_x(theta);
        let p = m * h * 1.024 + q * (Vec3::Y * (r * 0.628));
        k.cushion(relief, p, vec3(0.013, 0.016, 0.099) * r, 0., q);
        k.cushion(
            relief,
            p + q * (Vec3::Y * r * 0.031),
            vec3(0.013, 0.009, 0.064) * r,
            0.,
            q,
        );
    }
    // A protected stem with a contrasting dust cap between two studs.
    let at = m * h * 0.838 + vec3(0., 0.221, -0.311) * r;
    k.tube(INK, at - m * 0.098, at, 0.018);
    k.tube(RED, at, at + m * 0.029, 0.017);
}
