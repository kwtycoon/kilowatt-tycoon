//! Slide-out conversion units. Each slot owns one face, chassis and
//! pair of slide rails. Telemetry is read-only from the site simulation.
use super::*;
use Plane::{Front, Left, Rear, Side, Top};
use detail::strip;

/// Width and height are fractions of this slot. Depth is measured from
/// the front flange, scaled with the depth of the cooling compartment.
#[derive(Clone, Copy)]
struct Drawer {
    w: f32,
    h: f32,
    k: f32,
    lid: f32,
}

impl Drawer {
    fn new(l: Layout) -> Self {
        Self {
            w: l.cover_width(),
            h: l.module_pitch(),
            k: l.k,
            lid: l.module_lid(),
        }
    }

    fn at(self, x: f32, y: f32, z: f32) -> Vec3 {
        vec3(self.w * x, self.h * y, self.k * z)
    }

    fn half_width(self) -> f32 {
        self.w * 0.5 - self.k * 0.022
    }
}

pub(super) fn build(l: Layout, groups: &mut Vec<Group>) {
    let d = Drawer::new(l);
    let mut rack = Group::new(Joint::Frame, Some(Part::Rack));
    for slot in 0..l.modules() {
        let part = Some(Part::Module(slot));
        let mut drawer = Group::new(Joint::Module(slot), part);
        let mut slide = Group::new(Joint::Slide(slot), part);
        bay(l, d, slot, &mut rack, &mut slide.parts.steel);
        pocket(d, l.module_core(), &mut drawer.parts);
        chassis(d, &mut drawer.parts);
        fascia(l, d, &mut drawer);
        drawer.ink = Markings::default().print(l, slot);
        drawer.parts.lcd = Meter::default().pixels(l);
        let control = rocker(l, slot, &mut drawer.parts);
        groups.extend([drawer, slide, control, core(l, d, slot)]);
    }
    groups.push(rack);
}

/// A sprung panel control with three visible positions. The mounting
/// plate lives on the chassis. Only the paddle moves against its legends.
fn rocker(l: Layout, slot: usize, p: &mut Parts) -> Group {
    let mut g = Group::new(Joint::Control(slot), Some(Part::ModuleControl(slot)));
    let bed = l.module_control() - Vec3::Y * 0.0055 * l.k;
    p.rubber
        .case(Top, bed, vec3(0.086, 0.003, 0.046) * l.k, 0.004, 0x172832);
    let face = &mut g.parts.steel;
    face.case(Top, Vec3::ZERO, vec3(0.044, 0.003, 0.036), 0.003, 0x859093);
    for j in -2..=2 {
        strip(
            face,
            vec3(0.004 * j as f32, 0.0019, 0.),
            vec3(0.0018, 0.0012, 0.022),
            0x283843,
        );
    }
    for sign in [-1_f32, 1.] {
        detail::stamp(
            face,
            Top,
            vec3(sign * 0.015, 0.0018, 0.),
            0.005,
            0.026,
            if sign > 0. { 0x60d1ae } else { 0xf6b65b },
        );
    }
    g
}

/// A dark rear plate and two guides remain in the slot. The intermediate
/// runner travels half as far as the drawer, keeping the rails engaged.
fn bay(l: Layout, d: Drawer, slot: usize, rack: &mut Group, slide: &mut Batch) {
    let origin = l.module_slot(slot);
    let v = |x, y, z| origin + d.at(x, y, z);
    let p = &mut rack.parts;
    let k = d.k;
    p.rubber.case(
        Front,
        v(0., 0., -0.300),
        vec3(d.w + 0.008, d.h - 0.002, 0.023 * k),
        0.006,
        0x152533,
    );
    p.steel.case(
        Front,
        v(0., 0., -0.282),
        d.at(0.68, 0.64, 0.015),
        0.005,
        0x54646a,
    );
    p.rubber.case(
        Front,
        v(0., 0., -0.270),
        d.at(0.42, 0.43, 0.015),
        0.004,
        0x121c22,
    );
    rack.ink
        .decal(Front, v(0., 0., -0.261), 0.072 * k, 0.038 * k, plate(slot));
    for sign in [-1_f32, 1.] {
        let axis = if sign > 0. { Side } else { Left };
        let outer = sign * (d.w * 0.5 - 0.003 * k);
        let middle = sign * (d.w * 0.5 - 0.011 * k);
        let socket = v(0.267 * sign, 0., -0.274);
        p.steel.bore(
            socket,
            Vec3::Z,
            &[
                (0., 0.018 * k),
                (0.012 * k, 0.018 * k),
                (0.013 * k, 0.013 * k),
                (0., 0.013 * k),
            ],
            0xb4afa4,
        );
        p.steel.case(
            Front,
            v(0., sign * 0.484, -0.15),
            vec3(d.w, 0.004, 0.264 * k),
            0.001,
            0x495d69,
        );
        p.steel.case(
            axis,
            origin + vec3(outer, -0.157 * d.h, -0.144 * k),
            vec3(0.008 * k, d.h * 0.357, 0.246 * k),
            0.003,
            0x71828c,
        );
        let at = |y, z| vec3(middle, d.h * y, k * z);
        slide.case(
            axis,
            at(-0.157, -0.136),
            vec3(0.007 * k, d.h * 0.272, 0.222 * k),
            0.003,
            0x9fabad,
        );
        // A rolled return and the outer extension stop are visible
        // above the second rail when the slot is open.
        for y in [-0.245, -0.069] {
            detail::stamp(
                slide,
                axis,
                at(y, -0.136) + Vec3::X * (sign * 0.004 * k),
                0.211 * k,
                0.003 * k,
                0x4a5b60,
            );
        }
        slide.screw(
            axis,
            at(-0.157, -0.042) + Vec3::X * (sign * 0.004 * k),
            0.005 * k,
        );
    }
    // Rack overview focus marks the frame, never the movable pull.
    detail::stamp(
        &mut rack.accent,
        Front,
        v(0., -0.49, -0.016),
        d.w * 0.34,
        0.003,
        0xffffff,
    );
}

/// The four top rails frame an open pocket over a continuous base, so
/// taking out a power core exposes the bed and its contact strip.
fn pocket(d: Drawer, origin: Vec3, p: &mut Parts) {
    let k = d.k;
    let half = d.half_width();
    let floor = d.lid - 0.064 * k;
    let left = origin.x - 0.215 * d.w;
    let right = origin.x + 0.215 * d.w;
    p.steel.case(
        Top,
        vec3(0., (floor - d.lid) * 0.5, -0.128 * k),
        vec3(2. * half, floor + d.lid, 0.225 * k),
        0.004,
        0x7c8b91,
    );
    for (x0, x1, z0, z1) in [
        (-half, left, -0.2405, -0.0155),
        (right, half, -0.2405, -0.0155),
        (left, right, -0.2405, -0.149),
        (left, right, -0.037, -0.0155),
    ] {
        p.steel.case(
            Top,
            vec3((x0 + x1) * 0.5, (floor + d.lid) * 0.5, k * (z0 + z1) * 0.5),
            vec3(x1 - x0, d.lid - floor, k * (z1 - z0)),
            0.002,
            0x7c8b91,
        );
    }
    let bed = origin.with_y(floor);
    detail::stamp(
        &mut p.rubber,
        Top,
        bed + Vec3::Y * 0.0006 * k,
        d.w * 0.429,
        0.111 * k,
        0x14252e,
    );
    // The outgoing keyed terminal pads mate against these short fingers.
    // All of the springs lie within the 3 mm clearance under a seated core.
    for j in 0..10 {
        let x = (j as f32 - 4.5) * 0.028 * d.w;
        let tip = bed + vec3(x, 0.0012 * k, -0.026 * k);
        strip(
            &mut p.steel,
            tip,
            vec3(0.012 * d.w, 0.001 * k, 0.034 * k),
            0xbd804b,
        );
        strip(
            &mut p.steel,
            tip + vec3(0., 0.0008, 0.010) * k,
            vec3(0.012 * d.w, 0.0009 * k, 0.008 * k),
            0xf7c683,
        );
        if j < 9 {
            strip(
                &mut p.rubber,
                tip + Vec3::X * 0.014 * d.w,
                vec3(0.007 * d.w, 0.002 * k, 0.040 * k),
                0x334350,
            );
        }
    }
    // Two individual sockets, with a central alignment key.
    for side in [-1_f32, 1.] {
        let at = bed + vec3(0.073 * d.w * side, 0.00115 * k, 0.026 * k);
        strip(
            &mut p.rubber,
            at,
            vec3(0.122 * d.w, 0.001 * k, 0.034 * k),
            0x39515a,
        );
        for pin in -3..=3 {
            strip(
                &mut p.steel,
                at + vec3(pin as f32 * 0.014 * d.w, 0.0008 * k, 0.),
                vec3(0.0045 * d.w, 0.001 * k, 0.019 * k),
                0xebae63,
            );
        }
    }
    for sign in [-1_f32, 1.] {
        detail::stamp(
            &mut p.steel,
            Top,
            bed + vec3(sign * 0.174 * d.w, 0.001 * k, 0.),
            0.007 * k,
            0.091 * k,
            0x607984,
        );
    }
}

fn core(l: Layout, d: Drawer, i: usize) -> Group {
    let mut g = Group::new(Joint::Core(i), Some(Part::ModuleCore(i)));
    let b = &mut g.parts.steel;
    let w = d.w;
    let k = d.k;
    b.case(
        Top,
        vec3(0., -0.031 * k, 0.),
        vec3(0.418 * w, 0.060 * k, 0.105 * k),
        0.004,
        0x364953,
    );
    b.case(
        Top,
        Vec3::ZERO,
        vec3(0.424 * w, 0.006 * k, 0.109 * k),
        0.002,
        0xb4bcbc,
    );
    for sign in [-1_f32, 1.] {
        for z in [-0.044, 0.040] {
            b.screw(Top, vec3(sign * 0.195 * w, 0.003 * k, z * k), 0.004 * k);
        }
    }
    // Crimped seams catch the light as the old module clears the pocket.
    for side in [-1_f32, 1.] {
        let x = side * 0.187 * w;
        strip(
            b,
            vec3(x, 0.0036 * k, -0.002 * k),
            vec3(0.004 * k, 0.0021 * k, 0.060 * k),
            0x697780,
        );
        for j in 0..6 {
            let center = vec3(side * 0.210 * w, -0.032 * k, (j as f32 - 2.5) * 0.014 * k);
            strip(b, center, vec3(0.003 * w, 0.043 * k, 0.005 * k), 0xa4b2af);
        }
    }
    for j in 0..10 {
        let x = (j as f32 - 4.5) * 0.028 * d.w;
        strip(
            b,
            vec3(x, -0.0617 * k, -0.026 * k),
            vec3(0.012 * w, 0.0014 * k, 0.032 * k),
            0xc89565,
        );
    }
    let grip = l.core_pull();
    b.case(
        Top,
        grip - Vec3::Y * 0.003 * k,
        vec3(0.114, 0.005, 0.022) * k,
        0.002,
        0x24323c,
    );
    for sign in [-1_f32, 1.] {
        detail::stamp(
            b,
            Top,
            grip + Vec3::X * 0.049 * sign * k,
            0.006 * k,
            0.016 * k,
            0xf0b45a,
        );
    }
    for j in -6..=6 {
        strip(
            b,
            grip + Vec3::X * j as f32 * 0.006 * k,
            vec3(0.002, 0.0016, 0.014) * k,
            0x73828b,
        );
    }
    g.ink = Markings::default().core_label(l, i);
    g
}

fn chassis(d: Drawer, p: &mut Parts) {
    let k = d.k;
    let half = d.half_width();
    let height = d.lid;
    let v = |x, y, z| d.at(x, y, z);
    p.rubber.case(
        Rear,
        v(0., 0., -0.242),
        d.at(0.428, 0.465, 0.027),
        0.005,
        0x26343a,
    );
    for sign in [-1_f32, 1.] {
        let axis = if sign > 0. { Side } else { Left };
        p.steel.turned(
            v(0.267 * sign, 0., -0.239),
            Vec3::NEG_Z,
            &[
                (0., 0.011 * k),
                (0.025 * k, 0.011 * k),
                (0.029 * k, 0.009 * k),
            ],
            0xc1b59c,
        );
        let inner = sign * (half + 0.003 * k);
        let runner = vec3(inner, -0.157 * d.h, -0.130 * k);
        p.steel.case(
            axis,
            runner,
            vec3(0.007 * k, 0.178 * d.h, 0.211 * k),
            0.002,
            0xbfc7c5,
        );
        detail::stamp(
            &mut p.steel,
            axis,
            runner + Vec3::X * (0.004 * k * sign),
            0.198 * k,
            0.007 * k,
            0x425258,
        );
        for z in [-0.208, -0.056] {
            let at = vec3(inner + 0.004 * sign * k, -0.157 * d.h, z * k);
            p.steel.screw(axis, at, 0.005 * k);
            p.steel.screw(
                Top,
                vec3(sign * (half - 0.012 * k), height, z * k),
                0.005 * k,
            );
        }
        // Raised ribs on the lid cast changing shadows across the vents.
        p.steel.case(
            Top,
            vec3(sign * (half - 0.031 * k), height, -0.125 * k),
            vec3(0.010 * k, 0.006 * k, 0.185 * k),
            0.003,
            0xabb7b8,
        );
        for j in 0..4 {
            let at = vec3(
                sign * (half - 0.012 * k),
                height + 0.0005 * k,
                (-0.078 - j as f32 * 0.012) * k,
            );
            detail::stamp(
                &mut p.steel,
                Top,
                at,
                0.009 * k,
                0.006 * k,
                if j == 3 { 0xeea950 } else { 0x273740 },
            );
        }
    }
    // Fins behind the lift-out unit leave a visible gap beneath each
    // blade. The row stops short of the actuator and its rating plate.
    let sink = vec3(-0.115 * d.w, height, -0.185 * k);
    strip(
        &mut p.rubber,
        sink,
        vec3(0.428 * d.w, 0.0016 * k, 0.066 * k),
        0x273d47,
    );
    for j in -10..=10 {
        let at = sink + vec3(j as f32 * 0.020 * d.w, 0.003 * k, 0.);
        strip(
            &mut p.steel,
            at,
            vec3(0.003 * k, 0.006 * k, 0.059 * k),
            0xb3bebb,
        );
    }
    // One shallow flange below the faceplate seals against the slot.
    p.rubber.case(
        Front,
        v(0., 0., -0.018),
        vec3(d.w - 0.012, d.h - 0.010, 0.006 * k),
        0.003,
        0x283336,
    );
}

fn fascia(l: Layout, d: Drawer, g: &mut Group) {
    let k = d.k;
    let p = &mut g.parts;
    let v = |x, y, z| d.at(x, y, z);
    p.steel.case(
        Front,
        v(0., 0., -0.009),
        vec3(d.w, d.h - 0.014, 0.018 * k),
        0.005,
        0xb3bdbb,
    );
    p.rubber.case(
        Front,
        v(-0.205, 0., 0.001),
        v(0.451, 0.700, 0.007),
        0.005,
        0x223039,
    );
    for sign in [-1_f32, 1.] {
        for x in [-0.462, 0.462] {
            p.steel.screw(Front, v(x, sign * 0.345, 0.0003), 0.006 * k);
        }
        let z = 0.005;
        p.rubber.case(
            Front,
            v(0.394, sign * 0.269, z),
            vec3(0.033 * k, d.h * 0.177, 0.016 * k),
            0.004,
            0x25323b,
        );
        // Folded rims protect the intake at the edge of the aperture.
        p.steel.case(
            Front,
            v(-0.205, sign * 0.317, 0.006),
            v(0.417, 0.024, 0.008),
            0.002,
            0x71858a,
        );
    }
    let line = [
        (-0.269, 0.007),
        (-0.269, 0.024),
        (-0.250, 0.033),
        (-0.199, 0.038),
        (0.199, 0.038),
        (0.250, 0.033),
        (0.269, 0.024),
        (0.269, 0.007),
    ]
    .map(|(y, z)| (v(0.394, y, z), 0.008 * k));
    p.steel.tube(&line, 0xc4c8c9);
    let grip = l.module_grip();
    p.rubber.bore(
        grip,
        Vec3::Y,
        &[
            (-d.h * 0.188, 0.008 * k),
            (-d.h * 0.164, 0.011 * k),
            (d.h * 0.164, 0.011 * k),
            (d.h * 0.188, 0.008 * k),
        ],
        0x263843,
    );
    for sign in [-1_f32, 1.] {
        let y = d.h * 0.135 * sign;
        p.steel.bore(
            grip,
            Vec3::Y,
            &[(y - 0.002 * k, 0.0113 * k), (y + 0.002 * k, 0.0113 * k)],
            0x899699,
        );
    }
    g.accent.bore(
        grip,
        Vec3::Y,
        &[(-0.103 * d.h, 0.0116 * k), (0.103 * d.h, 0.0116 * k)],
        0xffffff,
    );

    // Rounded grip rings leave the center of the handle easy to read.
    for j in -2..=2 {
        let y = j as f32 * d.h * 0.039;
        p.rubber.bore(
            grip,
            Vec3::Y,
            &[(y - 0.0009 * k, 0.0122 * k), (y + 0.0009 * k, 0.0122 * k)],
            0x35454d,
        );
    }
    // Signal lens and the separate smoked glass over the load meter.
    let lamp = v(0.307, 0.173, 0.);
    let r = (0.038 * d.w).min(0.10 * d.h);
    p.rubber.turned(
        lamp,
        Vec3::Z,
        &[(0., r), (0.004 * k, r), (0.006 * k, r * 0.87)],
        0x15232c,
    );
    p.led.turned(
        lamp,
        Vec3::Z,
        &[(0.006 * k, r * 0.70), (0.0085 * k, r * 0.60)],
        0xffffff,
    );
    p.rubber.case(
        Front,
        v(0.183, -0.162, 0.003),
        v(0.302, 0.300, 0.010),
        0.004,
        0x0d212e,
    );
    // Ghosted windows behind the ten segments of the unlit display.
    for j in 0..10 {
        let x = 0.183 + (j as f32 - 4.5) * 0.0279;
        detail::stamp(
            &mut p.rubber,
            Front,
            v(x, -0.258, 0.0083),
            d.w * 0.025,
            d.h * 0.052,
            0x243c46,
        );
    }
}

fn plate(slot: usize) -> [usize; 4] {
    [slot * 256, 192, 184, 96]
}

/// The work order supplies the state of each real drawer. A worn module
/// can be cool, and the unpowered cabinet can still contain a tripped one.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Condition {
    #[default]
    Standby,
    Ready,
    Hot,
    Tripped,
    Worn,
}

impl Condition {
    pub(super) fn at(pose: &Pose, i: usize) -> Self {
        match pose.module_status[i] {
            1 => Self::Ready,
            2 => Self::Hot,
            3 => Self::Tripped,
            4 => Self::Worn,
            _ => Self::Standby,
        }
    }
    pub(super) fn live(pose: &Pose, i: usize) -> Self {
        if pose.module_connected(i) {
            Self::at(pose, i)
        } else {
            Self::Standby
        }
    }
    pub(super) fn load(self, measured: f32) -> f32 {
        if matches!(self, Self::Standby | Self::Tripped) || !measured.is_finite() {
            0.
        } else {
            measured.clamp(0., 1.)
        }
    }
    fn flag(self) -> Option<[usize; 4]> {
        match self {
            Self::Standby => Some([470, 264, 42, 24]),
            Self::Hot => Some([440, 192, 72, 44]),
            Self::Tripped => Some([696, 192, 72, 44]),
            Self::Worn => Some([696, 236, 72, 52]),
            Self::Ready => None,
        }
    }
}

/// Loss of auxiliary power darkens a module without erasing evidence of
/// its last trip, or replacing the identification strip on a new unit.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Markings {
    condition: Condition,
    fresh: bool,
}

impl Markings {
    pub(super) fn from_pose(pose: &Pose, i: usize) -> Self {
        Self {
            condition: Condition::at(pose, i),
            fresh: pose.module_fresh[i],
        }
    }

    pub(super) fn core_label(self, l: Layout, slot: usize) -> Batch {
        let d = Drawer::new(l);
        let k = d.k;
        let mut ink = Batch::default();
        self.vent(
            &mut ink,
            Top,
            vec3(0., 0.0035, -0.013) * k,
            0.357 * d.w,
            0.068 * k,
        );
        let badge = if self.fresh {
            [184, 192, 72, 44]
        } else {
            [352, 384, 160, 96]
        };
        ink.decal(
            Front,
            vec3(0.104 * d.w, -0.029 * k, 0.053 * k),
            0.062 * k,
            0.037 * k,
            badge,
        );
        ink.decal(
            Front,
            vec3(-0.082 * d.w, -0.029 * k, 0.053 * k),
            0.067 * k,
            0.035 * k,
            plate(slot),
        );
        if let Some(rect) = self
            .condition
            .flag()
            .or(self.fresh.then_some([184, 192, 72, 44]))
        {
            ink.decal(
                Top,
                vec3(0., 0.0042, -0.013) * k,
                0.081 * k,
                0.049 * k,
                rect,
            );
        }
        ink
    }

    pub(super) fn print(self, l: Layout, slot: usize) -> Batch {
        let mut ink = Batch::default();
        let d = Drawer::new(l);
        let k = d.k;
        let v = |x, y, z| d.at(x, y, z);
        let lid = |x: f32, z: f32| vec3(x * d.w, d.lid + 0.0006 * k, z * k);
        let serial_w = (0.212 * d.w).min(0.61 * d.h);
        ink.decal(
            Front,
            v(0.144, 0.179, 0.0007),
            serial_w,
            serial_w * 96. / 184.,
            plate(slot),
        );
        ink.decal(
            Top,
            lid(0.233, -0.157),
            0.215 * d.w,
            0.112 * d.w,
            plate(slot),
        );
        for (sign, x) in [(-1., 470), (1., 491)] {
            let index = l.module_control() + vec3(sign * 0.032, -0.0035, 0.) * k;
            ink.decal(Top, index, 0.016 * k, 0.022 * k, [x, 236, 21, 28]);
        }
        self.vent(
            &mut ink,
            Front,
            v(-0.205, 0., 0.005),
            0.428 * d.w,
            0.642 * d.h,
        );
        for sign in [-1_f32, 1.] {
            let plane = if sign > 0. { Side } else { Left };
            let edge = sign * (d.half_width() + 0.0005 * k);
            let at = |z| vec3(edge, 0.163 * d.h, z * k);
            ink.decal(
                plane,
                at(-0.151),
                0.126 * k,
                0.231 * d.h,
                [512, 384, 512, 192],
            );
            ink.decal(plane, at(-0.055), 0.042 * k, 0.025 * k, [352, 384, 160, 96]);
        }
        if self.fresh {
            let w = (0.128 * d.w).min(0.29 * d.h);
            ink.decal(
                Front,
                v(-0.325, 0.167, 0.0065),
                w,
                w * 44. / 72.,
                [184, 192, 72, 44],
            );
        }
        if let Some(rect) = self.condition.flag() {
            let w = (0.212 * d.w).min(0.50 * d.h);
            ink.decal(Front, v(-0.155, -0.074, 0.0069), w, w * 44. / 72., rect);
        }
        ink
    }

    /// Varnish near the exhaust browns first. Darker falloff on a
    /// tripped unit retains the perforations and their stamped lips.
    fn vent(self, b: &mut Batch, plane: Plane, at: Vec3, w: f32, h: f32) {
        let stain = match self.condition {
            Condition::Hot => tint(0xf69845),
            Condition::Tripped => tint(0x72351f),
            Condition::Worn => tint(0xaf9668),
            _ => {
                b.decal(plane, at, w, h, [512, 384, 512, 192]);
                return;
            }
        };
        let base = b.offset();
        let n = plane.map(0., 0., 1.);
        for y in 0..=4 {
            for x in 0..=8 {
                let u = x as f32 / 8.;
                let v = y as f32 / 4.;
                let r = vec2((u - 0.67) * 1.42, v - 0.81).length();
                let f = 1. - motion::ramp(r, 0.20, 0.88);
                let color = LinearRgba::WHITE.mix(&stain, f);
                b.vertex(at + plane.map((u - 0.5) * w, (v - 0.5) * h, 0.), n, color);
                b.uvs
                    .push([(512.5 + 511. * u) / 1024., (575.5 - 191. * v) / 1024.]);
                if x != 0 && y != 0 {
                    let j = base + 9 * y + x;
                    b.indices.extend([j - 10, j - 9, j, j - 10, j, j - 1]);
                }
            }
        }
    }
}

/// One independently sampled gauge per module. Only a change of displayed
/// percent or state updates its text and lit segments.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Meter {
    condition: Condition,
    percent: u8,
}

impl Meter {
    pub(super) fn from_pose(pose: &Pose, i: usize) -> Self {
        let condition = Condition::live(pose, i);
        let percent = (condition.load(pose.module_load[i]) * 100.).round() as u8;
        Self { condition, percent }
    }

    // Cabinet lamp material order is dark, amber, green, red.
    pub(super) fn lamp(self) -> usize {
        match self.condition {
            Condition::Standby => 0,
            Condition::Hot | Condition::Worn => 1,
            Condition::Ready => 2,
            Condition::Tripped => 3,
        }
    }

    pub(super) fn pixels(self, l: Layout) -> Batch {
        let mut ink = Batch::default();
        let d = Drawer::new(l);
        let a = d.at(0.183, -0.162, 0.0086);
        let w = 0.279 * d.w;
        let h = 0.253 * d.h;
        let mut rect = |x: f32, y: f32, width: f32, height: f32, uv| {
            let pt = a + vec3(
                (x + width * 0.5 - 0.5) * w,
                (y + height * 0.5 - 0.5) * h,
                0.,
            );
            ink.decal(Front, pt, width * w, height * h, uv);
        };
        rect(0., 0.30, 0.311, 0.696, [184, 236, 72, 52]);
        let value = usize::from(self.percent);
        let digits = if value == 100 {
            3
        } else if value >= 10 {
            2
        } else {
            1
        };
        let advance = (0.46 * h / w).min(0.161);
        for i in 0..digits {
            let digit = value / 10_usize.pow(i) % 10;
            rect(
                0.842 - advance * (i + 1) as f32,
                0.339,
                advance,
                0.641,
                [digit * 44, 960, 44, 64],
            );
        }
        rect(0.865, 0.353, 0.126, 0.424, [520, 960, 80, 64]);
        let hot = match self.condition {
            Condition::Hot | Condition::Worn => [460, 250, 8, 24],
            Condition::Tripped => [796, 978, 8, 26],
            _ => [778, 978, 8, 26],
        };
        // Ten cells encode the same capacity fraction as the digits,
        // including a fractional last cell and a true empty state.
        for j in 0..10 {
            let remaining = (self.percent as i32 - j * 10).clamp(0, 10);
            let fill = 0.009 * remaining as f32;
            let x = j as f32 * 0.1 + 0.005;
            if remaining > 0 {
                rect(x, 0.016, fill, 0.208, hot);
            }
            if remaining < 10 {
                rect(x + fill, 0.016, 0.09 - fill, 0.208, [742, 978, 8, 26]);
            }
        }
        ink
    }
}
