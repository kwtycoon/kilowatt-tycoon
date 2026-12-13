//! Palm-sized equipment, in metres. The lit face points toward local -Z.
//! All pieces share the parent device's material, mesh and joint transform.
use super::*;
use bevy::{asset::RenderAssetUsages, mesh::Indices, render::render_resource::PrimitiveTopology};

impl Part {
    // A rounded case with a narrow bevel around both faces. Flat screen,
    // moulded side and the two rim highlights have separate normals.
    pub(super) fn case(&mut self, center: [f32; 3], size: [f32; 3], radius: f32, color: u32) {
        let [x, y, z] = size.map(|v| v * 0.5);
        let r = radius.min(x).min(y);
        let bevel = (r * 0.32).min(0.0035).min(z * 0.7);
        let mut vertices = Vec::new();
        let mut normals = Vec::new();
        let mut indices = Vec::new();
        const SIDES: u32 = 24;
        for (layer, (height, inset, nz)) in [
            (-z, bevel, -1.),
            (-z + bevel, 0., 0.),
            (z - bevel, 0., 0.),
            (z, bevel, 1.),
        ]
        .into_iter()
        .enumerate()
        {
            for i in 0..SIDES {
                let corner = i / 6;
                let angle = (corner as f32 + (i % 6) as f32 / 5.) * TAU * 0.25;
                let (s, c) = angle.sin_cos();
                let sx = if matches!(corner, 1 | 2) { -1. } else { 1. };
                let sy = if corner >= 2 { -1. } else { 1. };
                vertices.push([
                    sx * (x - r) + (r - inset) * c,
                    sy * (y - r) + (r - inset) * s,
                    height,
                ]);
                normals.push(if nz == 0. { [c, s, 0.] } else { [0., 0., nz] });
                if layer > 0 {
                    let prev = (layer as u32 - 1) * SIDES;
                    let a = prev + i;
                    let b = prev + (i + 1) % SIDES;
                    indices.extend([a, b, b + SIDES, a, b + SIDES, a + SIDES]);
                }
            }
        }
        let top = 3 * SIDES;
        for i in 1..SIDES - 1 {
            indices.extend([0, i + 1, i, top, top + i, top + i + 1]);
        }
        let uv = vec![[0.; 2]; vertices.len()];
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(indices));
        self.add(mesh, center, [1.; 3], color);
    }

    fn disc(&mut self, center: [f32; 3], radius: f32, depth: f32, color: u32) {
        let mut disc = Cylinder::new(radius, depth).mesh().resolution(18).build();
        disc.rotate_by(Quat::from_rotation_x(TAU * 0.25));
        self.add(disc, center, [1.; 3], color);
    }

    pub(super) fn meter(&mut self) {
        self.case([0.; 3], [0.099, 0.194, 0.046], 0.014, 0xf4ac26);
        self.case([0., 0., -0.021], [0.084, 0.171, 0.012], 0.009, 0x2a343a);
        self.case([0., 0.043, -0.027], [0.073, 0.058, 0.004], 0.004, 0x133339);
        self.block([0., 0.043, -0.029], [0.066, 0.051, 0.001], 0x9dcabc);
        // Stepped trace and mode indicators on the recessed LCD.
        for (i, h) in [3., 4., 5., 4., 9., 8., 7., 8., 12., 12., 11., 10.]
            .into_iter()
            .enumerate()
        {
            self.block(
                [-0.025 + i as f32 * 0.0045, 0.024 + h * 0.0008, -0.0298],
                [0.0031, h * 0.0016, 0.0006],
                0x1c5053,
            );
        }
        for i in 0..3 {
            let x = (i as f32 - 1.) * 0.023;
            self.block([x, 0.056, -0.0298], [0.015, 0.003, 0.0006], 0x436a67);
            self.case(
                [x, 0.004, -0.028],
                [0.016, 0.009, 0.006],
                0.003,
                if i == 0 { 0xeb6331 } else { 0x91a1aa },
            );
        }
        // Textured rotary selector with an index and calibration marks.
        self.disc([0., -0.034, -0.029], 0.028, 0.005, 0x0d141a);
        self.disc([0., -0.034, -0.033], 0.022, 0.006, 0x465563);
        self.case([0., -0.034, -0.039], [0.015, 0.046, 0.009], 0.005, DARK);
        self.block([0., -0.018, -0.0435], [0.002, 0.008, 0.001], 0xffd048);
        for i in -4..=4 {
            let (s, c) = (i as f32 * 0.51).sin_cos();
            self.disc(
                [s * 0.032, c * 0.032 - 0.034, -0.0275],
                0.0016,
                0.001,
                STRIPE,
            );
        }
        for s in [-1., 1.] {
            self.case([0., s * 0.087, 0.], [0.103, 0.025, 0.053], 0.011, DARK);
            for i in 0..5 {
                self.block(
                    [s * 0.049, -0.032 + i as f32 * 0.009, 0.],
                    [0.003, 0.004, 0.028],
                    DARK,
                );
            }
        }
        self.case([0., 0., 0.023], [0.069, 0.117, 0.008], 0.009, 0xe0931e);
        self.case([0., 0.019, 0.028], [0.046, 0.062, 0.003], 0.003, DARK);
        for i in 0..5 {
            self.block(
                [0., 0.033 - i as f32 * 0.0065, 0.030],
                [0.032, 0.002, 0.0006],
                0x8a9398,
            );
        }
    }

    pub(super) fn mobile(&mut self, phone: bool) {
        let (w, h, d, r) = if phone {
            (0.077, 0.155, 0.011, 0.011)
        } else {
            (0.268, 0.182, 0.016, 0.015)
        };
        self.case([0.; 3], [w, h, d], r, 0x252f39);
        self.case([0.; 3], [w + 0.0008, h + 0.0008, d * 0.64], r, 0x657482);
        self.case(
            [0., 0., d * 0.5],
            [w - 0.005, h - 0.005, 0.0015],
            r * 0.9,
            if phone { 0x37495d } else { 0x253341 },
        );
        self.case(
            [0., 0., -d * 0.5],
            [w - 0.002, h - 0.002, 0.002],
            r,
            0x0d1016,
        );
        let z = -d * 0.5 - 0.0013;
        let margin = if phone { 0.008 } else { 0.021 };
        let width = w - margin;
        self.case([0., 0., z], [width, h - margin, 0.0008], r * 0.7, 0x132d3e);
        self.case(
            [0., h * 0.29, z - 0.0005],
            [width * 0.83, 0.019, 0.0005],
            0.004,
            0x2cb0a4,
        );
        for (i, line) in [0.51, 0.38, 0.67, 0.46].into_iter().enumerate() {
            let y = 0.013 - i as f32 * 0.016;
            self.block(
                [width * (line - 0.83) * 0.5, y, z - 0.0006],
                [width * line, 0.003, 0.0006],
                0xbad9df,
            );
            self.block(
                [width * 0.37, y, z - 0.0006],
                [0.005, 0.004, 0.0006],
                0x6ee8b1,
            );
        }
        if phone {
            self.case(
                [0., 0.068, z - 0.001],
                [0.022, 0.006, 0.001],
                0.0025,
                0x080b10,
            );
        }
        // Lens stack, flash, side volume rocker and recessed connection.
        let x = -w * 0.5 + 0.018;
        let y = h * 0.5 - 0.022;
        self.case(
            [x, y, d * 0.5 + 0.001],
            [0.026, 0.031, 0.003],
            0.006,
            0x15202c,
        );
        for s in [-1., 1.] {
            self.disc(
                [x - 0.004, y + s * 0.007, d * 0.5 + 0.0035],
                0.0064,
                0.002,
                0x83919a,
            );
            self.disc(
                [x - 0.004, y + s * 0.007, d * 0.5 + 0.0045],
                0.0051,
                0.001,
                0x090d17,
            );
            self.disc(
                [x - 0.004, y + s * 0.007, d * 0.5 + 0.005],
                0.0028,
                0.001,
                0x243b55,
            );
        }
        self.disc(
            [x + 0.007, y + 0.006, d * 0.5 + 0.003],
            0.003,
            0.0014,
            STRIPE,
        );
        self.block([w * 0.5, 0.027, 0.], [0.002, 0.023, 0.003], DARK);
        self.block([0., -h * 0.5, 0.], [0.011, 0.0015, 0.003], 0x060a0f);
    }
}
