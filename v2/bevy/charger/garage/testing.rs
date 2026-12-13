//! Fixed test apertures on the guarded incoming section, behind the rear
//! access hatch. Port axes, probe tips and ink share this distribution frame.
use super::*;

impl Layout {
    pub(in super::super) fn test_center(self) -> Vec3 {
        match self.model {
            // The single cable's backplane occupies the other half of the
            // shallow pedestal. Mount the input behind the blank slot.
            1 => vec3(-self.seat(1).x / self.k, 0.363, 0.054),
            2 => mm(-51., 418., 49.),
            _ => mm(-69., 418., 52.),
        }
    }

    pub(super) fn terminal_pitch(self) -> f32 {
        match self.model {
            1 => 0.050,
            4 | MCS => 0.052,
            _ => 0.043,
        }
    }

    pub(in super::super) fn test_offset(self, i: usize) -> Vec3 {
        assert!(i < if self.ac { 3 } else { 6 });
        let x = ((i % 3) as f32 - 1.) * self.terminal_pitch();
        let y = if self.ac {
            -0.007
        } else if i < 3 {
            0.017
        } else {
            -0.026
        };
        vec3(x, y, 0.)
    }
}

/// The AC pedestal has no converter rack. Its smaller compartment carries
/// the line terminals and protective earth above the bottom cable glands.
pub(super) fn pedestal(l: Layout, p: &mut Parts) {
    let at = l.test_center();
    let h = (l.top - l.bottom) / l.k;
    let width = l.span();
    p.steel.case(
        Front,
        vec3(0., h * 0.5, -0.009),
        vec3(width, h - 0.03, 0.016),
        0.006,
        0x707e84,
    );
    p.rubber.case(
        Front,
        vec3(0., h * 0.5, 0.),
        vec3(width - 0.038, h - 0.075, 0.004),
        0.004,
        0x263540,
    );
    for s in [-1., 1.] {
        let x = s * (width * 0.5 - 0.017);
        p.steel.case(
            Front,
            vec3(x, h * 0.5, 0.016),
            vec3(0.025, h - 0.055, 0.038),
            0.003,
            STEEL,
        );
        for y in [0.052, h * 0.5, h - 0.052] {
            p.steel.screw(Front, vec3(x, y, 0.035), 0.007);
        }
    }
    for y in [0.106, 0.292, 0.447, 0.662] {
        p.steel.case(
            Front,
            vec3(at.x, y, 0.013),
            vec3(0.19, 0.033, 0.017),
            0.002,
            0x98a7a9,
        );
    }
    for (i, color) in [0x473b34, 0x343946, GREEN].into_iter().enumerate() {
        let x = at.x + l.test_offset(i).x;
        let gland = vec3(x, 0.106, 0.036);
        collar(&mut p.rubber, gland, 18., 46., BLACK);
        collar(&mut p.steel, gland, 19., 19., STEEL);
        wire(
            &mut p.rubber,
            &[
                vec3(x, 0.118, 0.036),
                vec3(x, 0.180, 0.035),
                vec3(x, 0.268, 0.033),
                vec3(x, 0.341, 0.028),
            ],
            9.,
            color,
        );
        for y in [0.278, 0.433] {
            let q = vec3(x, y, 0.031);
            p.enamel.case(
                Front,
                q,
                mm(43., 60., 27.),
                0.003,
                if i == 2 { GREEN } else { STONE },
            );
            p.steel.screw(Front, q + Vec3::Z * 0.014, 0.009);
        }
        wire(
            &mut p.rubber,
            &[
                vec3(x, 0.445, 0.030),
                vec3(x, 0.505, 0.033),
                vec3(x, 0.564, 0.020),
                vec3(x, 0.662, 0.018),
            ],
            8.,
            color,
        );
    }
    // Keep the auxiliary supply above the slide rails of the cable module.
    let aux = mm(-114., 612., 24.);
    p.steel
        .case(Front, aux, mm(116., 224., 28.), 0.006, 0x8e9ea4);
    for i in -4..=4 {
        p.rubber.case(
            Front,
            aux + mm(i as f32 * 11., 0., 16.),
            mm(5., 158., 6.),
            0.001,
            GRAPHITE,
        );
    }
}

pub(super) fn barrier(l: Layout, p: &mut Parts) {
    let at = l.test_center();
    let pitch = l.terminal_pitch();
    let height = if l.ac { 0.064 } else { 0.091 };
    let width = 3. * pitch + 0.016;
    p.rubber.case(
        Front,
        at - Vec3::Z * 0.017,
        vec3(width, height, 0.018),
        0.004,
        BLACK,
    );
    // Insulated phase dividers. The narrow lower row on a converter brings
    // the two DC sense connections and PE through the same fixed guard.
    for x in [-1., 0., 1.] {
        let top = if l.ac { 0. } else { 0.020 };
        let q = at + vec3(x * pitch, top, -0.008);
        p.enamel
            .case(Front, q, vec3(pitch - 0.002, 0.047, 0.006), 0.002, 0x314250);
        if !l.ac {
            p.enamel.case(
                Front,
                q - Vec3::Y * 0.044,
                vec3(pitch - 0.002, 0.039, 0.006),
                0.002,
                GRAPHITE,
            );
        }
    }
    for s in [-1., 1.] {
        p.steel.screw(
            Front,
            at + vec3(s * (width * 0.5 - 0.004), 0., -0.008),
            0.003,
        );
    }
    let colors: &[u32] = if l.ac {
        &[AMBER, AMBER, GREEN]
    } else {
        &[AMBER, AMBER, AMBER, 0xc0c8c8, 0xe04439, GREEN]
    };
    for (i, &color) in colors.iter().enumerate() {
        let q = at + l.test_offset(i);
        p.enamel.bore(
            q,
            Vec3::Z,
            &[(-0.006, 0.011), (-0.001, 0.011), (0., 0.010), (0., 0.007)],
            color,
        );
        p.rubber.bore(
            q,
            Vec3::Z,
            &[
                (0., 0.007),
                (-0.003, 0.0055),
                (-0.0045, 0.0055),
                (-0.0045, 0.0001),
            ],
            0x07151c,
        );
        p.steel.bore(
            q,
            Vec3::Z,
            &[(-0.0045, 0.003), (-0.004, 0.0025), (-0.004, 0.0018)],
            0xc9a66e,
        );
    }
}
