//! The window is open geometry, including an interior at working height.
//! Each piece is modelled in office space and pivots at its own fastening.
use super::*;
mod chair;
mod exterior;
mod plan;
mod running_gear;
mod shear;
mod trim;
mod workspace;
pub(super) use running_gear::Contacts;
const JACKS: [f32; 3] = [-2.856, -1.037, 2.895];

#[derive(Clone, Copy)]
pub enum Part {
    Chassis,
    Wheel(f32, f32),
    Feet,
    Post(f32),
    West,
    WestDoor,
    Door,
    Window,
    End,
    Back,
    East,
    Lid(f32),
    Stairs,
    Cooler,
    Desk,
    Chair,
    Star,
    Caster(u8, bool),
}

pub(super) const CLERK: Vec3 = vec3(0.954, 0.674, 0.277);
const CORNER: f32 = HALF;
const FACE: f32 = 1.512;
const SILL: f32 = 0.672;
const ROOF: f32 = 3.327;
pub(super) const BAR: Vec3 = vec3(-1.973, 1.864, 1.488);

pub(super) fn parts() -> Vec<(Part, Block)> {
    let mut b = Block::default();
    let f = &mut b.fixtures;
    f.block([0., 0.609, 0.], [6.486, 0.123, 3.053], STEEL);
    f.block([0., 0.666, 0.], [6.442, 0.016, 3.012], 0x8d7258);
    for s in SIDES {
        f.block([0., 0.479, s * 1.207], [6.474, 0.153, 0.117], INK);
        f.block([0., 0.583, s * 1.539], [6.483, 0.147, 0.046], TEAL);
    }
    let mut out = Vec::new();
    exterior::rail(&mut b);
    running_gear::axle_group(&mut out, &mut b);
    out.push((Part::Chassis, b));
    let mut feet = Block::default();
    for x in JACKS {
        let mut posts = Block::default();
        for s in SIDES {
            running_gear::jack(&mut posts, &mut feet, x, s);
        }
        out.push((Part::Post(x), posts));
    }
    out.push((Part::Feet, feet));
    for s in SIDES {
        let mut b = Block::default();
        let f = &mut b.fixtures;
        let x = s * CORNER;
        f.block([x, 2., 0.], [0.074, 2.663, 2.999], WHITE);
        for j in -10..=10 {
            f.block(
                [x + 0.044 * s, 2., j as f32 * 0.143],
                [0.031, 2.622, 0.041],
                0xd7d6c9,
            );
        }
        for y in [0.784, 3.081] {
            f.block([x + s * 0.064, y, 0.], [0.044, 0.181, 2.984], GOLD);
        }
        for z in SIDES {
            f.block([x, 2., z * 1.514], [0.167, 2.712, 0.175], TEAL);
        }
        out.push((if s < 0. { Part::West } else { Part::East }, b));
        let mut lid = Block::default();
        let f = &mut lid.fixtures;
        f.block([1.708 * s, ROOF, 0.], [3.416, 0.14, 3.337], TIN);
        for j in 0..13 {
            f.block(
                [(0.13 + j as f32 * 0.261) * s, ROOF + 0.083, 0.],
                [0.082, 0.056, 3.324],
                WHITE,
            );
        }
        f.block([1.708 * s, ROOF, 1.681], [3.416, 0.189, 0.053], TEAL);
        f.block(
            [1.708 * s, ROOF + 0.068, 1.718],
            [3.416, 0.064, 0.021],
            GOLD,
        );
        f.block([1.718 * s, 3.204, 0.286], [1.438, 0.076, 0.258], TIN);
        lid.lights
            .block([1.718 * s, 3.157, 0.286], [1.351, 0.014, 0.172], IVORY);
        exterior::roof(&mut lid, s);
        out.push((Part::Lid(s), lid));
    }
    let mut back = Block::default();
    back.walls
        .block([0., 2., -FACE], [6.478, 2.665, 0.079], 0xcabc9f);
    plan::board(&mut back);
    exterior::lockers(&mut back);
    out.push((Part::Back, back));
    let mut window = Block::default();
    // Pass-through counter from knee rail to lintel. No painted-on window.
    front(&mut window, -1.436, 2.183, 0.665, 1.397);
    front(&mut window, -1.436, 2.183, 2.761, 3.292);
    front(&mut window, -1.436, -0.792, 1.394, 2.772);
    for y in [1.4, 2.774] {
        window
            .fixtures
            .block([0.684, y, 1.566], [3.059, 0.081, 0.159], TEAL);
    }
    for x in [-0.809, -0.612, 2.144] {
        window
            .fixtures
            .block([x, 2.09, 1.557], [0.079, 1.41, 0.153], TEAL);
    }
    window
        .glass
        .block([-0.705, 2.065, 1.537], [0.178, 1.256, 0.013], 0x8db8c3);
    window
        .fixtures
        .block([0.663, 1.363, 1.633], [3.123, 0.069, 0.351], TIN);
    window
        .fixtures
        .block([0.241, 3.031, 1.595], [3.291, 0.455, 0.106], TEAL);
    decal(
        &mut window,
        crate::live::dirtworks::lettering("SITE OFFICE", "RÉPARTITION"),
        vec3(0.237, 3.032, 1.659),
        vec2(2.942, 0.301),
        Quat::IDENTITY,
        WHITE,
    );
    // Roller blind and pull cord inside the frame.
    let rail = &mut window.fixtures;
    rail.block([0.997, 2.731, 1.397], [2.218, 0.109, 0.103], 0x526469);
    for i in 0..4 {
        rail.add(
            Cuboid::default().into(),
            vec3(0.986, 2.696 - i as f32 * 0.032, 1.348),
            vec3(2.142, 0.009, 0.075),
            Quat::from_rotation_x(-0.421),
            0xe2dfcf,
        );
    }
    for x in [-0.519, 2.039] {
        rail.post(x, 1.389, 2.205, 2.707, 0.005, 0xb6af96);
        rail.post(x, 1.389, 2.163, 2.214, 0.014, 0xffd36c);
    }
    exterior::hatch(&mut window);
    out.push((Part::Window, window));
    let mut end = Block::default();
    front(&mut end, 2.183, 3.232, 0.669, 3.275);
    end.fixtures
        .block([2.682, 2.124, 1.602], [0.782, 0.731, 0.065], INK);
    end.paint
        .block([2.682, 2.391, 1.649], [0.691, 0.084, 0.028], GOLD);
    decal(
        &mut end,
        "06",
        vec3(2.684, 2.047, 1.661),
        vec2(0.548, 0.431),
        Quat::IDENTITY,
        IVORY,
    );
    exterior::plate(&mut end);
    out.push((Part::End, end));
    let mut west = Block::default();
    front(&mut west, -CORNER, -2.961, 0.666, 3.278);
    front(&mut west, -1.772, -1.436, 0.666, 3.278);
    front(&mut west, -2.961, -1.772, 2.969, 3.278);
    for jamb in [-2.993, -1.742] {
        west.fixtures
            .block([jamb, 1.811, 1.565], [0.097, 2.365, 0.124], TEAL);
    }
    let mut door = Block::default();
    let f = &mut door.fixtures;
    f.block([-2.367, 1.813, 1.595], [1.19, 2.31, 0.069], TEAL);
    f.block([-2.367, 1.792, 1.652], [1.046, 2.253, 0.069], 0x2c5c60);
    f.block([-2.365, 2.289, 1.695], [0.747, 0.783, 0.031], 0x273338);
    f.block([-2.365, 2.289, 1.717], [0.665, 0.713, 0.023], 0x406376);
    f.block([-1.951, 1.611, 1.718], [0.054, 0.175, 0.048], TIN);
    f.block([-2.027, 1.629, 1.767], [0.193, 0.039, 0.064], TIN);
    f.block([-2.351, 1.864, 1.532], [0.914, 0.084, 0.083], STEEL);
    f.block([-2.351, 1.864, 1.496], [0.861, 0.069, 0.026], TIN);
    for y in [0.944, 2.713] {
        f.post(-2.889, 1.696, y, y + 0.111, 0.027, INK);
    }
    west.lights
        .block([-2.299, 3.096, 1.634], [0.476, 0.118, 0.119], IVORY);
    exterior::door(&mut door);
    exterior::entrance(&mut west);
    out.extend([
        (Part::WestDoor, west),
        (Part::Door, door),
        (Part::Stairs, trim::stairs()),
        (Part::Cooler, trim::cooler()),
        (Part::Desk, workspace::desk()),
    ]);
    chair::add(&mut out);
    out
}

fn front(b: &mut Block, left: f32, right: f32, bottom: f32, top: f32) {
    let y = (bottom + top) * 0.5;
    let x = (left + right) * 0.5;
    b.walls
        .block([x, y, FACE], [right - left, top - bottom, 0.073], WHITE);
    let mut rib = left + 0.057;
    while rib < right - 0.014 {
        b.fixtures.block(
            [rib, y, FACE + 0.043],
            [0.026, top - bottom, 0.025],
            0xd2cfc2,
        );
        rib += 0.129;
    }
    if bottom < 0.72 {
        b.fixtures
            .block([x, 0.834, 1.574], [right - left, 0.187, 0.043], 0xe67727);
    }
}

pub(super) fn origin(t: f32) -> Transform {
    Transform::from_translation(TRAILER + drag(t)).with_rotation(Quat::from_rotation_y(angle(t)))
}

// Parts freed before the collapse stop inheriting office motion. Their
// paths are sampled analytically, including while scrubbing backwards.
fn detach(t: f32, at: f32) -> Transform {
    if t <= at {
        return Transform::IDENTITY;
    }
    let now = origin(t);
    let then = origin(at);
    let q = now.rotation.inverse();
    Transform::from_translation(q * (then.translation - now.translation))
        .with_rotation(q * then.rotation)
}

impl Part {
    pub(super) fn local(self, t: f32) -> Transform {
        match self {
            Self::Stairs => {
                let u = ramp(t, 14.257, 14.95);
                detach(t, 14.257)
                    * Transform::from_xyz(0.989 * u, 0., 3.022 * u)
                    * around(vec3(-2.331, 0., 2.194), Quat::from_rotation_y(-0.686 * u))
            }
            Self::Cooler => {
                let u = ((t - 15.067) / 0.598).clamp(0., 1.);
                let p = trim::AIR;
                let q = Quat::from_euler(EulerRot::YXZ, 0.601 * u, -1.581 * u, -1.456 * u);
                let rise = (PI * ramp(t, 15.665, 16.047)).sin() * 0.178;
                let to = p + vec3(-0.88 * u, -1.768 * u * u + rise, 2.018 * u);
                detach(t, 15.067) * Transform::from_translation(to - q * p).with_rotation(q)
            }
            part => shear::panel(part, t),
        }
    }
}
