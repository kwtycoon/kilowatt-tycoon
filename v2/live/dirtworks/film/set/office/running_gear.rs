//! A towable site office. The jack feet can kick out, but the bogie still
//! supports the deck. Tyres turn during the drag and the later shove.
use super::*;

const TYRE: u32 = 0x292929;
const TREAD: u32 = 0x373636;
const GALV: u32 = 0x9d9c94;
const OXIDE: u32 = 0x8a5230;
const HUBS: [f32; 2] = [0.095, 0.751];
const R: f32 = 0.263;

fn hub(x: f32, s: f32) -> Vec3 {
    vec3(x, R, 1.386 * s)
}

fn wheel(x: f32, s: f32) -> Block {
    let mut b = Block::default();
    let p = hub(x, s);
    let turn = Quat::from_rotation_x(FRAC_PI_2);
    let face = |z| p + Vec3::Z * s * z;
    let disc = |f: &mut Batch, z: f32, d: f32, r: f32, c: u32| {
        let mesh = Cylinder::new(r, d).mesh().resolution(32).build();
        f.add(mesh, face(z), Vec3::ONE, turn, c);
    };
    let ring = |f: &mut Batch, z: f32, r: f32, thick: f32, c: u32| {
        let mesh = Torus::new(r - thick, r + thick)
            .mesh()
            .major_resolution(32)
            .minor_resolution(7)
            .build();
        f.add(mesh, face(z), Vec3::ONE, turn, c);
    };
    let tyre = &mut b.walls;
    disc(tyre, 0., 0.161, R - 0.009, TYRE);
    ring(tyre, 0.062, 0.207, 0.042, TREAD);
    for z in [-0.053, 0., 0.053] {
        disc(tyre, z, 0.046, R, TREAD);
    }
    for j in 0..38 {
        let q = Quat::from_rotation_z(TAU * j as f32 / 38.);
        tyre.add(
            Cuboid::default().into(),
            p + q * Vec3::Y * (R - 0.003),
            vec3(0.009, 0.006, 0.158),
            q * Quat::from_rotation_y(0.27),
            TYRE,
        );
    }
    let f = &mut b.fixtures;
    disc(f, 0.081, 0.017, 0.157, INK);
    ring(f, 0.102, 0.149, 0.014, TIN);
    disc(f, 0.102, 0.018, 0.127, GALV);
    disc(f, 0.118, 0.045, 0.052, STEEL);
    disc(f, 0.148, 0.026, 0.037, TIN);
    for n in 0..6 {
        let q = Quat::from_rotation_z(TAU * n as f32 / 6.) * Vec3::Y;
        for (z, r, d, c) in [(0.112, 0.099, 0.021, INK), (0.124, 0.068, 0.011, 0xd3cbbb)] {
            let a = face(z) + r * q;
            f.rod(a, a + Vec3::Z * s * 0.014, d, c);
        }
    }
    b
}

pub(super) fn roll(x: f32, s: f32, t: f32, slide: f32) -> Transform {
    let arc = drag(t).x + slide + s * 1.386 * angle(t);
    Transform::from_xyz(slide, 0., 0.) * around(hub(x, s), Quat::from_rotation_z(-arc / R))
}

pub(super) fn axle_group(out: &mut Vec<(Part, Block)>, deck: &mut Block) {
    let f = &mut deck.fixtures;
    for x in HUBS {
        f.rod(hub(x, -1.), hub(x, 1.), 0.054, INK);
        for s in SIDES {
            out.push((Part::Wheel(x, s), wheel(x, s)));
            let at = hub(x, s) - s * Vec3::Z * 0.224;
            for i in 0..3 {
                let h = i as f32;
                f.block(
                    (at + Vec3::Y * (0.082 + h * 0.023)).to_array(),
                    [0.384 + 0.087 * h, 0.017, 0.09],
                    STEEL,
                );
            }
            for end in SIDES {
                plank(
                    f,
                    at + vec3(end * 0.258, 0.113, 0.),
                    at + vec3(end * 0.27, 0.264, 0.),
                    0.067,
                    0.085,
                    INK,
                );
            }
        }
    }
    for s in SIDES {
        // Folded fender and the little black rubber flaps either end.
        let p = |x, y| vec3(x, y, s * 1.456);
        let pts = [
            p(-0.377, 0.285),
            p(-0.141, 0.568),
            p(0.987, 0.568),
            p(1.223, 0.285),
        ];
        for w in pts.windows(2) {
            let q = Quat::from_rotation_z((w[1].y - w[0].y).atan2(w[1].x - w[0].x));
            let mid = w[0].midpoint(w[1]);
            let l = w[0].distance(w[1]) + 0.012;
            f.add(
                Cuboid::default().into(),
                mid,
                vec3(l, 0.032, 0.301),
                q,
                STEEL,
            );
            f.add(
                Cuboid::default().into(),
                mid + Vec3::Z * 0.153 * s,
                vec3(l, 0.063, 0.015),
                q,
                GALV,
            );
        }
        for x in [-0.377, 1.223] {
            f.block(p(x, 0.211).to_array(), [0.023, 0.183, 0.254], TYRE);
        }
        // Tongue, tow eye and folding stand on the cold end.
        plank(
            f,
            vec3(-2.833, 0.427, s * 0.971),
            vec3(-4.717, 0.427, 0.),
            0.112,
            0.126,
            STEEL,
        );
        let cable = |u: f32| {
            vec3(
                -4.094 - 0.692 * u,
                0.379 - 0.218 * (PI * u).sin(),
                s * (0.345 - 0.29 * u),
            )
        };
        for i in 0..8 {
            f.rod(
                cable(i as f32 / 8.),
                cable((i + 1) as f32 / 8.),
                0.012,
                OXIDE,
            );
        }
    }
    f.block([-4.713, 0.429, 0.], [0.422, 0.108, 0.132], GALV);
    f.add(
        Torus::new(0.063, 0.109)
            .mesh()
            .major_resolution(20)
            .minor_resolution(7)
            .build(),
        vec3(-4.982, 0.429, 0.),
        Vec3::ONE,
        Quat::IDENTITY,
        TIN,
    );
    f.post(-4.258, 0.375, 0.21, 0.707, 0.051, TIN);
    f.rod(
        vec3(-4.258, 0.651, 0.375),
        vec3(-4.258, 0.651, 0.536),
        0.016,
        STEEL,
    );
    f.block([-4.258, 0.189, 0.375], [0.159, 0.031, 0.139], STEEL);
}

#[expect(clippy::approx_constant, reason = "Model dimensions in metres")]
pub(super) fn jack(posts: &mut Block, feet: &mut Block, x: f32, s: f32) {
    let z = s * 1.318;
    let f = &mut posts.fixtures;
    // Sliding zinc inner tube, locking pin and diagonally braced socket.
    f.block([x, 0.211, z], [0.093, 0.284, 0.093], GALV);
    f.block([x, 0.401, z], [0.147, 0.282, 0.142], STEEL);
    f.block([x, 0.281, z], [0.171, 0.036, 0.158], OXIDE);
    f.block([x, 0.518, z], [0.268, 0.039, 0.204], INK);
    f.rod(
        vec3(x, 0.345, z),
        vec3(x, 0.345, z + 0.106 * s),
        0.029,
        GOLD,
    );
    for i in 0..3 {
        let y = 0.149 + i as f32 * 0.042;
        f.rod(vec3(x, y, z), vec3(x, y, z + 0.049 * s), 0.011, INK);
    }
    for side in SIDES {
        plank(
            f,
            vec3(x, 0.348, z),
            vec3(x + side * 0.181, 0.503, z),
            0.047,
            0.041,
            STEEL,
        );
    }
    let base = &mut feet.fixtures;
    base.block([x, 0.027, z], [0.479, 0.054, 0.363], 0x725139);
    base.block([x, 0.063, z], [0.318, 0.018, 0.256], TIN);
    base.block([x, 0.078, z], [0.231, 0.025, 0.183], INK);
}

pub(in crate::live::dirtworks::film::set) struct Contacts {
    plane: Mesh3d,
    ink: MeshMaterial3d<StandardMaterial>,
}

impl Contacts {
    pub(in crate::live::dirtworks::film::set) fn new(
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        server: &AssetServer,
    ) -> Self {
        Self {
            plane: Mesh3d(meshes.add(Plane3d::default().mesh().size(1., 1.))),
            ink: MeshMaterial3d(materials.add(StandardMaterial {
                base_color_texture: Some(server.load("kw://v2/art/contact.png")),
                base_color: Color::WHITE.with_alpha(0.63),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            })),
        }
    }
    pub(in crate::live::dirtworks::film::set) fn add(
        &self,
        root: &mut ChildSpawnerCommands,
        part: Part,
    ) {
        let mut patch = |p, w, d| {
            root.spawn((
                self.plane.clone(),
                self.ink.clone(),
                bevy::light::NotShadowCaster,
                Pickable::IGNORE,
                Transform::from_translation(p).with_scale(vec3(w, 1., d)),
            ));
        };
        match part {
            Part::Chassis => {
                patch(vec3(0., 0.026, 0.), 9.6, 4.721);
                for x in HUBS {
                    for s in SIDES {
                        patch(hub(x, s).with_y(0.023), 0.678, 0.437);
                    }
                }
            }
            Part::Feet => {
                for x in JACKS {
                    for s in SIDES {
                        patch(vec3(x, 0.008, s * 1.318), 0.872, 0.719);
                    }
                }
            }
            Part::Star => patch(CLERK + Vec3::Y * 0.008, 1.133, 0.955),
            _ => {}
        }
    }
}

#[cfg(test)]
#[test]
fn tyres_remain_on_the_ground_during_both_impacts() {
    for frame in 404..900 {
        let t = frame as f32 / 30.;
        let deck = Part::Chassis.local(t);
        for s in SIDES {
            for x in HUBS {
                let wheel = Part::Wheel(x, s).local(t);
                let p = wheel.transform_point(hub(x, s));
                assert!((p.y - R).abs() < 0.0001);
                assert!(p.distance(deck.transform_point(hub(x, s))) < 0.019);
            }
        }
    }
}
