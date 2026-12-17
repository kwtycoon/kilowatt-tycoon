//! Quick Charge Express dispensers. Local +Z faces the driver, +Y points up.
//! Parts are batched by finish, so vents and fasteners don't each cost a draw.
use bevy::{
    asset::RenderAssetUsages, math::ops, mesh::Indices, prelude::*,
    render::render_resource::PrimitiveTopology,
};
#[derive(PartialEq, Eq, Hash, Debug, Clone, Copy)]
#[allow(
    dead_code,
    reason = "The showroom uses a subset of live session states"
)]
pub(super) enum Status {
    Available,
    Reserved,
    Connecting,
    Charging,
    Held,
    Returning,
    Servicing,
    Fault,
    Disabled,
}
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

// The independent showroom uses the resting hardware only. The live
// renderer drives the same parts through the charging-session animation.
#[path = "charger/connector.rs"]
#[allow(
    dead_code,
    reason = "The standalone showroom only uses the docked subset"
)]
mod connector;
pub(super) use connector::*;
#[path = "charger/finish.rs"]
pub(super) mod finish;
#[path = "charger/garage.rs"]
#[allow(
    dead_code,
    reason = "The independent showroom keeps its service doors closed"
)]
pub(super) mod garage;
#[path = "charger/industrial.rs"]
mod industrial;
#[path = "charger/instruments.rs"]
#[allow(dead_code, reason = "Only the main game drives the session display")]
pub(super) mod instruments;
#[path = "charger/mcs.rs"]
mod mcs;

pub(crate) const MCS: usize = 6;
const IVORY: u32 = 0xf8edda;
const RED: u32 = 0x971522;
const BLACK: u32 = 0x17191e;
const RUBBER: u32 = 0x26262b;
const ALLOY: u32 = 0xbab9b5;

pub(super) struct Size {
    pub(super) width: f32,
    pub(super) depth: f32,
    pub(super) height: f32,
    pub(super) grip: f32,
}

pub(super) fn size(model: usize) -> Size {
    let (width, depth, height, grip) = match model {
        1 => (0.46, 0.325, 1.49, 1.06),
        2 => (0.605, 0.503, 1.86, 1.08),
        3 | 5 => (0.785, 0.62, 2.035, 1.125),
        _ => (0.81, 0.65, 2.12, 1.15),
    };
    Size {
        width,
        depth,
        height,
        grip,
    }
}

/// Cable origin on the socket ferrule, including its offset above the foundation.
pub(super) fn outlet(model: usize) -> Vec3 {
    let s = size(model);
    vec3(s.width * 0.5 + 0.062, s.grip - 0.072, s.depth * 0.20)
}

fn tint(hex: u32) -> LinearRgba {
    Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8).to_linear()
}

#[derive(Default)]
struct Batch {
    macro_lens: bool,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

#[derive(Clone, Copy)]
enum Plane {
    Top,
    Front,
    Rear,
    Side,
    Left,
}
impl Plane {
    // Right-handed local frame for forming a panel from its cross section.
    fn map(self, x: f32, y: f32, z: f32) -> Vec3 {
        match self {
            Self::Top => vec3(x, z, -y),
            Self::Front => vec3(x, y, z),
            Self::Rear => vec3(-x, y, -z),
            Self::Side => vec3(z, y, -x),
            Self::Left => vec3(-z, y, x),
        }
    }
}

impl Batch {
    fn vertex(&mut self, p: Vec3, n: Vec3, color: LinearRgba) {
        self.positions.push(p.to_array());
        self.normals.push(n.to_array());
        self.colors.push([color.red, color.green, color.blue, 1.]);
    }

    fn offset(&self) -> u32 {
        self.positions.len() as u32
    }

    // Connect two consecutive counterclockwise rings.
    fn join(&mut self, count: u32) {
        let base = self.offset() - 2 * count;
        for i in 0..count {
            let a = base + i;
            let b = base + (i + 1) % count;
            self.indices
                .extend([a, b, b + count, a, b + count, a + count]);
        }
    }

    /// A rounded sheet-metal enclosure. The end fillets have independent normals
    /// from the faces, giving a narrow specular highlight around the rim.
    fn case(&mut self, axis: Plane, center: Vec3, dimensions: Vec3, radius: f32, paint: u32) {
        let half = match axis {
            Plane::Top => vec3(dimensions.x, dimensions.z, dimensions.y),
            Plane::Side | Plane::Left => vec3(dimensions.z, dimensions.y, dimensions.x),
            Plane::Front | Plane::Rear => dimensions,
        } * 0.5;
        let color = tint(paint);
        let r = radius.min(half.x.min(half.y) * 0.995);
        let fillet = (0.60 * r)
            .min(half.z * 0.77)
            .min(if paint == RED { 0.037 } else { 0.024 });
        let samples = if radius < 0.012 {
            1
        } else if radius < 0.03 {
            2
        } else if radius < 0.055 {
            4
        } else {
            6
        };
        let samples = if self.macro_lens {
            samples * 4
        } else {
            samples
        };
        let mut outline = Vec::new();
        for corner in 0..4 {
            let x = if corner == 0 || corner == 3 { 1. } else { -1. };
            let y = if corner < 2 { 1. } else { -1. };
            for j in 0..=samples {
                let angle = (corner as f32 + j as f32 / samples as f32) * FRAC_PI_2;
                let (sin, cos) = ops::sin_cos(angle);
                outline.push((x * (half.x - r), y * (half.y - r), cos, sin));
            }
        }
        let count = outline.len() as u32;
        let profile: &[f32] = if fillet < 0.006 {
            &[-FRAC_PI_2, 0., 0., FRAC_PI_2]
        } else if !self.macro_lens && fillet < 0.014 {
            &[-FRAC_PI_2, -FRAC_PI_4, 0., 0., FRAC_PI_4, FRAC_PI_2]
        } else {
            &[-FRAC_PI_2, -0.94, -0.47, 0., 0., 0.47, 0.94, FRAC_PI_2]
        };
        for (level, &angle) in profile.iter().enumerate() {
            let (nz, radial) = ops::sin_cos(angle);
            let end = if level < profile.len() / 2 { -1. } else { 1. };
            let z = (half.z - fillet) * end + nz * fillet;
            let radius = r - fillet + radial * fillet;
            for &(x, y, dx, dy) in &outline {
                self.vertex(
                    center + axis.map(x + dx * radius, y + dy * radius, z),
                    axis.map(dx * radial, dy * radial, nz),
                    color,
                );
            }
            if level > 0 {
                self.join(count);
            }
            if level == 0 || level == profile.len() - 1 {
                let base = self.offset() - count;
                for i in 1..count - 1 {
                    if level == 0 {
                        self.indices.extend([base, base + i + 1, base + i]);
                    } else {
                        self.indices.extend([base, base + i, base + i + 1]);
                    }
                }
            }
        }
    }

    // Flush screen printing, labels and LCD panels share one pixel atlas.
    fn decal(&mut self, axis: Plane, p: Vec3, w: f32, h: f32, [u, v, du, dv]: [usize; 4]) {
        let i = self.offset();
        for (x, y) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
            self.vertex(
                p + axis.map(x * w * 0.5, y * h * 0.5, 0.),
                axis.map(0., 0., 1.),
                LinearRgba::WHITE,
            );
            self.uvs.push([
                (u as f32 + du as f32 * 0.5 + x * (du as f32 - 1.) * 0.5) / 1024.,
                (v as f32 + dv as f32 * 0.5 - y * (dv as f32 - 1.) * 0.5) / 1024.,
            ]);
        }
        self.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }

    // Countersunk fastener: outer seat, bright shoulder and a dark hex recess.
    fn screw(&mut self, axis: Plane, p: Vec3, r: f32) {
        for (i, (radius, z, shade)) in [
            (1., 0., 0x685f52),
            (0.8, 0.30, ALLOY),
            (0.37, 0.32, 0xf5f1eb),
            (0.31, 0.19, 0x302f2e),
        ]
        .into_iter()
        .enumerate()
        {
            for j in 0..6 {
                let (sn, cs) = ops::sin_cos(TAU * j as f32 / 6.);
                let slope = [0.9, 0.28, 0., -0.65][i];
                self.vertex(
                    p + axis.map(radius * cs, radius * sn, z) * r,
                    axis.map(cs * slope, sn * slope, 1.).normalize(),
                    tint(shade),
                );
            }
            if i > 0 {
                self.join(6)
            }
        }
        self.cap(6);
    }

    fn cap(&mut self, count: u32) {
        let first = self.offset() - count;
        for i in 1..count - 1 {
            self.indices.extend([first, first + i, first + i + 1]);
        }
    }

    // Folded ventilation blades with a deep shadow beneath each lip.
    fn louvres(&mut self, axis: Plane, p: Vec3, width: f32, count: usize) {
        let pitch = 0.027;
        for row in 0..count {
            let at = p + Vec3::Y * (row as f32 * pitch);
            let base = self.offset();
            for (dy, dz, c) in [
                (0., 0., 0x373435),
                (0.47, 0., 0x18181b),
                (0.51, 0.4, 0x928a7f),
                (0.63, 0.43, IVORY),
                (0.94, 0., 0xb6ada2),
            ] {
                for (dx, offset) in [(-0.5, 0.), (-0.46, 1.), (0.46, 1.), (0.5, 0.)] {
                    self.vertex(
                        at + axis.map(dx * width, dy * pitch, dz * pitch * offset),
                        axis.map(0., if dy > 0.6 { 0.72 } else { 0. }, 1.)
                            .normalize(),
                        tint(c),
                    );
                }
            }
            // The flat shadow below the folded lip has uniform colour
            // across its width. It only needs a single quad per blade.
            self.indices
                .extend([base, base + 3, base + 7, base, base + 7, base + 4]);
            for i in 1..4 {
                for j in 0..3 {
                    let a = base + i * 4 + j;
                    self.indices.extend([a, a + 1, a + 5, a, a + 5, a + 4]);
                }
            }
        }
    }

    /// Sweep a variable-radius cable or connector through the given centerline.
    fn tube(&mut self, path: &[(Vec3, f32)], color: u32) {
        let color = tint(color);
        let mut up = Vec3::Z;
        let sides = if self.macro_lens { 36 } else { 10 };
        for (i, &(p, r)) in path.iter().enumerate() {
            let tangent = (path[(i + 1).min(path.len() - 1)].0 - path[i.saturating_sub(1)].0)
                .normalize_or(Vec3::Y);
            if up.dot(tangent).abs() > 0.999 {
                up = tangent.any_orthonormal_vector();
            }
            let right = up.cross(tangent).normalize();
            up = tangent.cross(right);
            for j in 0..sides {
                let (sin, cos) = ops::sin_cos(j as f32 * TAU / sides as f32);
                let n = right * cos + up * sin;
                self.vertex(p + n * r, n, color);
            }
            if i > 0 {
                self.join(sides)
            }
        }
    }

    fn finish(self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices));
        if !self.uvs.is_empty() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        }
        mesh
    }
}

// Keep geometry grouped by surface even when the cabinet has two complete cable assemblies.
#[derive(Default)]
struct Parts {
    enamel: Batch,
    stripes: Batch,
    steel: Batch,
    rubber: Batch,
    glass: Batch,
    led: Batch,
    labels: Batch,
    lcd: Batch,
    wrap: Batch,
}

impl Parts {
    fn frame(&mut self, model: usize, hollow: bool) {
        use Plane::{Front, Left, Side, Top};
        let Size {
            width: w,
            depth: d,
            height: h,
            ..
        } = size(model);
        let ac = model == 1;
        let bottom = if ac { 0.827 } else { 0.185 };
        // The high-output cabinet keeps the ivory service door and wears
        // the crown's crimson enamel on its flanks and corner pillars.
        let high_output = model == 4;
        let base = if ac {
            vec3(0.38, 0.056, 0.32)
        } else {
            vec3(w + 0.10, 0.067, d + 0.10)
        };
        self.steel
            .case(Top, vec3(0., base.y * 0.5, 0.), base, 0.038, 0x918b85);
        for sx in [-1., 1.] {
            for sz in [-1., 1.] {
                let p = vec3(
                    sx * (base.x * 0.5 - 0.04),
                    base.y,
                    sz * (base.z * 0.5 - 0.04),
                );
                self.steel.screw(Top, p, 0.028);
            }
        }
        let foot = if ac {
            vec3(0.145, bottom - 0.052, 0.154)
        } else {
            vec3(w - 0.012, bottom - 0.052, d - 0.012)
        };
        self.steel.case(
            Top,
            vec3(0., bottom * 0.5 + 0.027, 0.),
            foot,
            0.046,
            0x262932,
        );
        if !ac {
            for x in [-1., 1.] {
                self.steel.screw(
                    Front,
                    vec3(x * (w * 0.5 - 0.085), 0.123, foot.z * 0.5 + 0.002),
                    0.020,
                );
            }
        }
        let band = if ac { 0.088 } else { 0.168 };
        let cap = h - band;
        let radius = if ac { 0.056 } else { 0.096 };
        let middle = (cap + bottom) * 0.5;
        self.rubber.case(
            Top,
            vec3(0., bottom, 0.),
            vec3(w - 0.007, 0.022, d - 0.007),
            radius,
            BLACK,
        );
        // At arm's length the live garage substitutes folded walls and a
        // hinged door. Distant and closed units keep one solid moulding.
        if !hollow {
            let casing = if high_output {
                &mut self.wrap
            } else {
                &mut self.enamel
            };
            casing.case(
                Top,
                vec3(0., middle, 0.),
                vec3(w, cap - bottom, d),
                radius,
                if high_output { 0xffffff } else { IVORY },
            );
        }
        self.rubber.case(
            Top,
            vec3(0., cap, 0.),
            vec3(w + 0.003, 0.024, d + 0.003),
            radius,
            0x392f2d,
        );
        self.wrap.case(
            Top,
            vec3(0., cap + band * 0.5, 0.),
            vec3(w + 0.019, band, d + 0.019),
            radius,
            0xffffff,
        );
        self.stripes.case(
            Top,
            vec3(0., cap + 0.30 * band, 0.),
            vec3(w + 0.024, band * 0.122, d + 0.024),
            radius,
            0xffedd3,
        );
        if model == MCS {
            self.cooling_tower();
        }
        // The upper light pipe wraps the cabinet. A driver approaching
        // from behind sees the same signal as the person at the console.
        self.led.case(
            Top,
            vec3(0., cap + 0.653 * band, 0.),
            vec3(w + 0.026, band * 0.113, d + 0.026),
            radius,
            0xffffff,
        );
        // Flush stainless lid with a narrow rolled lip above the enamel crown.
        self.steel.case(
            Top,
            vec3(0., h + 0.001, 0.),
            vec3(w - 0.074, 0.011, d - 0.074),
            radius * 0.69,
            0xd9d3ca,
        );
        self.steel.case(
            Top,
            vec3(0., h + 0.007, 0.),
            vec3(w - 0.100, 0.004, d - 0.100),
            radius * 0.57,
            0xbbb8b3,
        );
        if ac {
            return;
        }
        for (sign, side) in [(-1., Left), (1., Side)] {
            let at = |y: f32, z: f32| vec3(sign * w * 0.5, y, z);
            self.rubber.case(
                side,
                at(middle, 0.),
                vec3(0.008, cap - bottom - 0.104, d - 0.181),
                0.020,
                0x4a4644,
            );
            let side_plate = if high_output {
                &mut self.wrap
            } else {
                &mut self.enamel
            };
            side_plate.case(
                side,
                at(middle, 0.) + Vec3::X * sign * 0.004,
                vec3(0.009, cap - bottom - 0.118, d - 0.197),
                0.018,
                if high_output { 0xefefef } else { 0xeee2ce },
            );
            for sy in [cap - 0.105, bottom + 0.103] {
                for sz in [-1., 1.] {
                    self.steel.screw(
                        side,
                        at(sy, sz * (d * 0.5 - 0.135)) + Vec3::X * sign * 0.009,
                        0.013,
                    );
                }
            }
            if model >= 3 {
                let count = if high_output { 10 } else { 6 };
                self.rubber.louvres(
                    side,
                    at(cap - 0.126 - count as f32 * 0.027, 0.) + Vec3::X * sign * 0.010,
                    d * 0.51,
                    count,
                );
                if high_output {
                    self.rubber
                        .louvres(side, at(0.369, 0.) + Vec3::X * sign * 0.010, d * 0.47, 12);
                }
            }
            self.labels.decal(
                side,
                at(0.777, 0.) + Vec3::X * sign * 0.010,
                0.126,
                0.063,
                [128, 384, 256, 128],
            );
        }
    }

    fn service_door(&mut self, model: usize) {
        use Plane::Front;
        if model == 1 {
            return;
        }
        let Size {
            width: w,
            depth: d,
            height: h,
            ..
        } = size(model);
        let (bottom, cap) = (0.185, h - 0.168);
        let middle = (cap + bottom) * 0.5;
        // Two gasketed doors. Keep the reveal visible around the console and the air intake.
        let door = w - 0.17;
        let front = d * 0.5;
        self.rubber.case(
            Front,
            vec3(0., middle, front - 0.004),
            vec3(door + 0.017, cap - bottom - 0.025, 0.016),
            0.013,
            0x463d3b,
        );
        self.enamel.case(
            Front,
            vec3(0., middle, front + 0.005),
            vec3(door, cap - bottom - 0.037, 0.017),
            0.012,
            IVORY,
        );
        for sign in [-1., 1.] {
            for dy in [bottom + 0.065, cap - 0.068, 0.904] {
                self.steel.screw(
                    Front,
                    vec3(sign * (door * 0.5 - 0.026), dy, front + 0.014),
                    0.013,
                );
            }
        }
        let vent = vec3(door * 0.5 - 0.052, bottom + 0.10, front + 0.015);
        if model == 2 {
            self.rubber
                .louvres(Front, vent - Vec3::X * 0.066, 0.132, 10);
        } else {
            // Perforations in flat sheet metal share a single screen print.
            // The raised, folded cooling fins retain their own silhouette.
            self.labels.decal(
                Front,
                vent + vec3(-0.104, 0.182, 0.),
                0.234,
                0.390,
                [840, 800, 72, 120],
            );
        }
    }

    fn console(&mut self, model: usize, id: usize, status: Status) {
        use Plane::Front;
        let h = size(model).height;
        let console = instruments::Console::for_model(model);
        let instruments::Console { k, y, z, ac } = console;
        let panel = if ac { 0.364 } else { 0.515 };
        let at = |x, dy, dz| console.at(x, dy, dz);
        let dim = |x: f32, dy: f32, dz: f32| vec3(x * k, dy * k, dz);
        let header = (h - if ac { 0.088 } else { 0.168 } + y + 0.254 * k) * 0.5;
        let header_scale = if ac { 0.59 } else { k };
        // A zero number requests the shared shell. The live unit adds its
        // own number and electrical rating on top of the common enamel.
        if id > 0 && model == MCS {
            instruments::face_label(&mut self.labels, model, id, 1000.);
        } else if id > 0 {
            self.labels.number(
                Front,
                vec3(0.146 * header_scale, header, z + 0.001),
                &format!("{id:02}"),
                0.219 * header_scale,
                0.157 * header_scale,
                BLACK,
            );
            self.labels.decal(
                Front,
                vec3(-0.128 * header_scale, header, z + 0.001),
                0.234 * header_scale,
                0.092 * header_scale,
                if model == 5 {
                    [768, 0, 256, 96]
                } else {
                    [256 * (model - 1), 96, 256, 96]
                },
            );
        }

        if model == MCS {
            // One continuous black glass instrument panel down to the reader.
            self.glass.case(
                Front,
                at(0., 0.002, 0.003),
                dim(0.548, 0.612, 0.012),
                0.036,
                0x1d242c,
            );
        }
        // Gasket, polished rim, piano-black faceplate and separate optics.
        self.rubber.case(
            Front,
            at(0., 0., 0.003),
            dim(panel + 0.018, 0.519, 0.015),
            0.057 * k,
            0x514942,
        );
        self.steel.case(
            Front,
            at(0., 0., 0.009),
            dim(panel + 0.011, 0.512, 0.012),
            0.055 * k,
            0xacaaa5,
        );
        self.glass.case(
            Front,
            at(0., 0., 0.015),
            dim(panel, 0.503, 0.016),
            0.051 * k,
            0x12151b,
        );
        let bar_y = if ac { 0.174 } else { 0.135 };
        let bar_width = panel * 0.745;
        self.rubber.case(
            Front,
            at(0., bar_y, 0.022),
            dim(bar_width + 0.038, 0.076, 0.011),
            0.032 * k,
            0x08090b,
        );
        self.led.case(
            Front,
            at(0., bar_y, 0.029),
            dim(bar_width, 0.047, 0.012),
            0.023 * k,
            0xffffff,
        );

        let (sx, sy, rx, ry) = instruments::Console::for_model(model).layout();
        self.rubber.case(
            Front,
            at(sx, sy, 0.027),
            dim(0.281, 0.229, 0.023),
            0.023 * k,
            0x101117,
        );
        self.glass.case(
            Front,
            at(sx, sy, 0.037),
            dim(0.262, 0.205, 0.009),
            0.016 * k,
            0x30333a,
        );
        let page = match status {
            Status::Available => 0,
            Status::Charging => 1,
            Status::Fault => 2,
            _ => 3,
        };
        self.lcd.decal(
            Front,
            at(sx, sy, 0.043),
            0.239 * k,
            0.177 * k,
            [256 * page, 192, 256, 192],
        );

        self.rubber.case(
            Front,
            at(rx, ry, 0.029),
            dim(0.113, 0.113, 0.025),
            0.015 * k,
            BLACK,
        );
        self.glass.case(
            Front,
            at(rx, ry, 0.042),
            dim(0.102, 0.102, 0.012),
            0.013 * k,
            0x30323c,
        );
        self.lcd.decal(
            Front,
            at(rx, ry, 0.049),
            0.085 * k,
            0.085 * k,
            [0, 384, 128, 128],
        );
        if !ac {
            self.rubber.case(
                Front,
                at(rx, -0.147, 0.028),
                dim(0.105, 0.075, 0.018),
                0.019 * k,
                BLACK,
            );
            self.glass.case(
                Front,
                at(rx, -0.147, 0.038),
                dim(0.078, 0.042, 0.017),
                0.009 * k,
                0xfa8010,
            );
        }
    }

    fn into_batches(self) -> [Batch; 9] {
        [
            self.enamel,
            self.stripes,
            self.steel,
            self.rubber,
            self.glass,
            self.led,
            self.labels,
            self.lcd,
            self.wrap,
        ]
    }
}

fn geometry(model: usize, id: usize, status: Status) -> [Batch; 9] {
    let mut parts = Parts::default();
    parts.frame(model, false);
    parts.service_door(model);
    parts.hardware(model);
    parts.rear_hatch(model);
    parts.front_plate(model);
    parts.console(model, id, status);
    parts.socket_at_distance(model);
    if dual(model) {
        parts.dock(model, -1.);
    }
    parts.dock(model, 1.);
    parts.into_batches()
}

// Keep the deployed lead in one mesh with a molded strain relief.
#[allow(
    dead_code,
    reason = "Only the standalone showroom uses a prescribed lead path"
)]
pub(super) fn lead(path: &[(Vec3, f32)]) -> Mesh {
    let mut mesh = Batch::default();
    mesh.tube(path, RUBBER);
    // The last span is the connector barrel. Keep its seals and grip aligned
    // to the inlet, independent of which row the driver pulled into.
    if let Some(barrel) = path.last_chunk::<5>() {
        let p = |t| barrel[0].0.lerp(barrel[4].0, t);
        let mut sleeve = |start: f32, end: f32, radius: f32, color| {
            mesh.tube(
                &[
                    (p(start - 0.015), radius - 0.007),
                    (p(start), radius),
                    (p(end), radius),
                    (p(end + 0.015), radius - 0.007),
                ],
                color,
            );
        };
        for i in 0..4 {
            let t = 0.19 + i as f32 * 0.102;
            sleeve(t, t + 0.036, 0.061, 0x131518);
        }
        sleeve(0.56, 0.65, 0.062, 0x4f5054);
        sleeve(0.81, 0.87, 0.076, 0xb8b2a7);
        sleeve(0.91, 0.97, 0.077, 0x17181c);
    }
    mesh.finish()
}

// The 100 kW variant has a separate display to the left of the dispenser.
// Its stanchion leaves the loop and the protective post unobstructed.
pub(super) const DISPLAY: Vec3 = vec3(-0.826, 1.244, 0.093);

fn monitor(batches: &mut [Batch; 9]) {
    use Plane::{Front, Top};
    let [shell, _, steel, rubber, glass, _, labels, ..] = batches;
    let at = |y, z| vec3(DISPLAY.x, y, z);
    steel.case(Top, at(0.035, 0.), vec3(0.38, 0.07, 0.30), 0.031, 0x666464);
    steel.case(Top, at(0.50, 0.), vec3(0.13, 0.88, 0.11), 0.021, 0x393c41);
    shell.case(Front, at(1.245, 0.), vec3(0.478, 0.78, 0.14), 0.048, IVORY);
    rubber.case(
        Front,
        at(1.245, 0.070),
        vec3(0.449, 0.570, 0.02),
        0.030,
        BLACK,
    );
    glass.case(
        Front,
        at(1.245, 0.080),
        vec3(0.433, 0.552, 0.02),
        0.026,
        0x10131d,
    );
    labels.decal(Front, at(1.579, 0.071), 0.202, 0.076, [768, 0, 256, 96]);
    for side in [-1., 1.] {
        steel.screw(Top, at(0.070, 0.09) + Vec3::X * side * 0.141, 0.021);
        steel.screw(Front, at(0.911, 0.071) + Vec3::X * side * 0.18, 0.013);
    }
}

// The native catalog and the showcase use the stock configuration.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(super) fn spawn(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    model: usize,
    id: usize,
    status: Status,
    atlas: Handle<Image>,
) {
    spawn_configured(
        parent,
        meshes,
        materials,
        model,
        id,
        status,
        atlas,
        (0, false),
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_configured(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    model: usize,
    id: usize,
    status: Status,
    atlas: Handle<Image>,
    (finish, swivel): (u8, bool),
) {
    let mut surfaces = finishes_for_unit(status, atlas);
    surfaces[8].1 = coating(finish);
    let mut batches = geometry(model, id, status);
    if model == 5 {
        monitor(&mut batches);
    }
    if swivel {
        let material = MeshMaterial3d(materials.add(surfaces[2].1.clone()));
        for i in 0..if dual(model) { 2 } else { 1 } {
            parent.spawn((
                Name::new("Roller guide"),
                Mesh3d(meshes.add(roller_guide(model, i).finish())),
                material.clone(),
            ));
        }
    }
    for (batch, (name, material)) in batches.into_iter().zip(surfaces) {
        parent.spawn((
            Name::new(name),
            Mesh3d(meshes.add(batch.finish())),
            MeshMaterial3d(materials.add(material)),
        ));
    }
    let parts = plug(model).map(|mesh| Mesh3d(meshes.add(mesh)));
    let paints = finishes().map(|m| MeshMaterial3d(materials.add(m)));
    let trigger = Mesh3d(meshes.add(rocker(model)));
    let band = Mesh3d(meshes.add(lamp(model)));
    let [idle, ..] = lamps();
    let ready = MeshMaterial3d(materials.add(idle));
    for side in [1., -1.] {
        if (side < 0. && !dual(model)) || (side > 0. && status == Status::Charging) {
            continue;
        }
        let mount = holster(model, side);
        for (part, paint) in parts.iter().zip(&paints) {
            parent.spawn((part.clone(), paint.clone(), mount));
        }
        parent.spawn((
            trigger.clone(),
            paints[1].clone(),
            mount.mul_transform(latch(model, 0.)),
        ));
        parent.spawn((band.clone(), ready.clone(), mount));
        let line = wire(model, side, &retracted(model, side));
        parent.spawn((Mesh3d(meshes.add(line)), paints[0].clone()));
    }
}

fn signal(status: Status) -> StandardMaterial {
    let light = tint(match status {
        Status::Charging => 0x178cff,
        Status::Available => 0x00e58d,
        Status::Reserved => 0x59cbbc,
        Status::Connecting | Status::Returning => 0x7cc7ff,
        Status::Fault => 0xff280b,
        Status::Held | Status::Disabled | Status::Servicing => 0xffa300,
    });
    StandardMaterial {
        base_color: Color::LinearRgba(light),
        emissive: light * if status == Status::Disabled { 1.7 } else { 8.4 },
        perceptual_roughness: 0.23,
        clearcoat: 0.35,
        clearcoat_perceptual_roughness: 0.18,
        ..default()
    }
}

/// Optional roller guide. Fits over the existing cast payout elbow and
/// leaves its cable and handling datum unchanged on every cabinet.
fn roller_guide(model: usize, head: usize) -> Batch {
    let mut b = Batch::default();
    let sign = if head == 0 { 1. } else { -1. };
    let p = outlet(model) * vec3(sign, 1., 1.);
    let side = if head == 0 { Plane::Side } else { Plane::Left };
    b.case(
        side,
        p + vec3(-sign * 0.044, -0.012, 0.),
        vec3(0.026, 0.097, 0.109),
        0.012,
        0x2a3841,
    );
    let accent = 0x32bdb5;
    for sz in [-1., 1.] {
        b.case(
            side,
            p + vec3(0., -0.011, sz * 0.053),
            vec3(0.105, 0.069, 0.013),
            0.011,
            accent,
        );
        for dx in [-0.038, 0.038] {
            let center = p + vec3(dx, -0.025, sz * 0.050);
            b.turned(
                center,
                Vec3::Z * sz,
                &[(0., 0.011), (0.011, 0.011), (0.014, 0.008)],
                ALLOY,
            );
        }
    }
    for dx in [-0.038, 0.038] {
        b.turned(
            p + vec3(dx, -0.025, 0.),
            Vec3::Z,
            &[
                (-0.048, 0.017),
                (-0.024, 0.017),
                (-0.012, 0.012),
                (0.012, 0.012),
                (0.024, 0.017),
                (0.048, 0.017),
            ],
            0x233342,
        );
    }
    b
}

pub(crate) fn finish_color(finish: u8) -> Color {
    Color::LinearRgba(tint(match finish {
        1 => 0x00656b,
        2 => 0xe66620,
        _ => RED,
    }))
}

fn coating(finish: u8) -> StandardMaterial {
    StandardMaterial {
        base_color: finish_color(finish),
        metallic: 0.13,
        perceptual_roughness: 0.29,
        clearcoat: 0.88,
        clearcoat_perceptual_roughness: 0.135,
        ..default()
    }
}

fn finishes_for_unit(
    status: Status,
    atlas: Handle<Image>,
) -> [(&'static str, StandardMaterial); 9] {
    let finish = |metallic, perceptual_roughness, clearcoat, clearcoat_perceptual_roughness| {
        StandardMaterial {
            metallic,
            perceptual_roughness,
            clearcoat,
            clearcoat_perceptual_roughness,
            ..default()
        }
    };
    [
        ("Clear-coated enamel", finish(0.13, 0.29, 0.88, 0.135)),
        (
            "Reflective pinstripes",
            StandardMaterial {
                emissive: tint(0xffead7) * 0.64,
                ..finish(0.06, 0.39, 0.36, 0.22)
            },
        ),
        ("Brushed steel", finish(0.68, 0.295, 0., 0.)),
        ("Gaskets and leads", finish(0., 0.49, 0., 0.)),
        ("Smoked console glass", finish(0.10, 0.255, 0.77, 0.14)),
        ("Status light", signal(status)),
        (
            "Panel graphics",
            StandardMaterial {
                base_color_texture: Some(atlas.clone()),
                alpha_mode: AlphaMode::Blend,
                ..finish(0., 0.44, 0.04, 0.22)
            },
        ),
        (
            "LCD and contactless reader",
            StandardMaterial {
                base_color_texture: Some(atlas.clone()),
                emissive_texture: Some(atlas),
                emissive: LinearRgba::WHITE * 1.82,
                ..finish(0., 0.23, 0.58, 0.16)
            },
        ),
        ("Cabinet finish", coating(0)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn station_meshes_stay_in_their_footing_and_have_valid_normals() {
        for model in 1..=MCS {
            // The MCS intake and roof grille extend the common shell only
            // on the left and above. Keep the cable side clear.
            let left = if model == MCS { -0.824 } else { -0.561 };
            let roof = if model == MCS { 0.029 } else { 0.01 };
            for status in [Status::Charging, Status::Available] {
                let mut triangles = 0;
                for part in geometry(model, 8, status) {
                    triangles += part.indices.len() / 3;
                    assert!(part.indices.iter().all(|i| *i < part.offset()));
                    assert!(part.uvs.is_empty() || part.uvs.len() == part.positions.len());
                    assert!(part.uvs.iter().flatten().all(|x| (0.0..=1.0).contains(x)));
                    for p in part.positions {
                        let p = Vec3::from_array(p);
                        assert!(p.is_finite() && (left..=0.561).contains(&p.x) && p.z.abs() < 0.4);
                        assert!(p.y >= -0.001 && p.y < size(model).height + roof);
                    }
                    assert!(
                        part.normals
                            .iter()
                            .all(|n| Vec3::from_array(*n).is_normalized())
                    );
                }
                assert!(
                    triangles < 15_000,
                    "model {model} has {triangles} fixed triangles"
                );
            }
        }
    }
}
