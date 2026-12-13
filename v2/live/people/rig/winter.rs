//! Fitted outerwear for the resort. One extra draw per guest, sharing the
//! walk, grip and head joints of the original skinned actor.
use super::*;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use std::sync::OnceLock;

#[derive(Default)]
pub(super) struct Rack {
    fabric: OnceLock<Handle<StandardMaterial>>,
    looks: [OnceLock<Handle<Mesh>>; (cast::FITTER + 1) as usize],
}

impl Rack {
    pub(super) fn outfit(
        &self,
        role: Role,
        bind: &[Vec3; N],
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Option<(Mesh3d, MeshMaterial3d<StandardMaterial>)> {
        // Trail riders already have fitted helmets and a protective suit.
        let (Role::Cabin(look) | Role::Customer(look)) = role else {
            return None;
        };
        use cast::Model::*;
        let model = role.costume().0;
        let shape = match model {
            Motorist | Pilot | Skater | Mechanic => Some(model),
            Sweater | Retiree => None, // Keep the bun and add a wool cowl.
            _ => return None,
        };
        let layer = self.looks[look as usize].get_or_init(|| {
            let (shell, accent) = [
                (0xc33125, 0x272c45),
                (0x178284, 0x142b48),
                (0xe59931, 0x263855),
                (0x224970, 0xc75546),
                (0x884259, 0xe99742),
                (0x245951, 0x212631),
            ][look as usize % 6];
            meshes.add(coat(bind, shape, shell, accent))
        });
        let fabric = self.fabric.get_or_init(|| {
            materials.add(StandardMaterial {
                perceptual_roughness: 0.868,
                reflectance: 0.194,
                ..default()
            })
        });
        Some((Mesh3d(layer.clone()), MeshMaterial3d(fabric.clone())))
    }
}

#[derive(Default)]
struct Cloth {
    vertices: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    bones: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
    indices: Vec<u16>,
}

const WOOL: u32 = 0xf8e8cb;
const ZIP: u32 = 0x172333;
const SIDE: u16 = 28;
type Profile = (f32, f32, u32);

impl Cloth {
    // Turn an ordered pattern around the local axis. The torso follows
    // the four spine joints. Other pieces stay on their individual limb.
    fn sew(
        &mut self,
        origin: Vec3,
        turn: Quat,
        radii: Vec2,
        profile: &[Profile],
        joint: u16,
        bind: &[Vec3; N],
    ) {
        let front = joint == 0;
        for (i, &(height, r, color)) in profile.iter().enumerate() {
            let start = self.vertices.len() as u16;
            let (lo, hi, t) = if front {
                let y = origin.y + height;
                let [a, b] = if y < bind[9].y {
                    [0, 9]
                } else if y < bind[10].y {
                    [9, 10]
                } else {
                    [10, 11]
                };
                (
                    a as u16,
                    b as u16,
                    ((y - bind[a].y) / (bind[b].y - bind[a].y)).clamp(0., 1.),
                )
            } else {
                (joint, joint, 0.)
            };
            for k in 0..SIDE {
                let mut angle = TAU * k as f32 / SIDE as f32;
                let mut shade = color;
                if front && k.min(SIDE - k) <= 2 {
                    angle = [0., 0.041, 0.07][k.min(SIDE - k) as usize]
                        * if k > SIDE / 2 { -1. } else { 1. };
                    if k.min(SIDE - k) < 2 {
                        shade = ZIP
                    }
                }
                let (x, z) = angle.sin_cos();
                let fold = if front && i > 6 {
                    0.045 * z.abs().powi(3)
                } else {
                    0.
                };
                let at = origin + turn * vec3(x * r * radii.x, height - fold, z * r * radii.y);
                self.vertices.push(at.to_array());
                let [_, red, green, blue] = u32::to_be_bytes(shade);
                self.colors
                    .push(Color::srgb_u8(red, green, blue).to_linear().to_f32_array());
                self.bones.push([lo, hi, 0, 0]);
                self.weights.push([1. - t, t, 0., 0.]);
                if i > 0 {
                    let a = start + k;
                    let b = start + (k + 1) % SIDE;
                    self.indices.extend([a - SIDE, b - SIDE, b, a - SIDE, b, a]);
                }
            }
        }
    }

    fn finish(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.vertices)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(self.bones),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, self.weights)
        .with_inserted_indices(Indices::U16(self.indices))
        .with_computed_smooth_normals()
    }
}

fn coat(bind: &[Vec3; N], body: Option<cast::Model>, shell: u32, accent: u32) -> Mesh {
    use cast::Model::*;
    let mut cloth = Cloth::default();
    let head = bind[17];
    let chest = bind[13].y - bind[0].y;
    let large = matches!(body, Some(Motorist | Mechanic));
    let cowl = if body.is_none() { shell } else { accent };
    let offset = if body == Some(Motorist) { 0.062 } else { 0.019 };
    cloth.sew(
        head + Vec3::Z * offset,
        Quat::IDENTITY,
        vec2(0.147, 0.141),
        &[
            (-0.142, 0.94, cowl),
            (-0.085, 1.11, cowl),
            (-0.066, 0.97, cowl),
            (-0.053, 1.08, cowl),
            (-0.021, 1.04, cowl),
            (-0.018, 1.04, WOOL),
            (-0.012, 1.01, WOOL),
            (-0.01, 1., cowl),
            (0.008, 1.02, cowl),
            (0.02, 0.961, cowl),
            (0.012, 0.48, cowl),
        ],
        11,
        bind,
    );
    let Some(model) = body else {
        return cloth.finish();
    };
    let mut torso = vec![
        (-0.097, 0.82, accent),
        (-0.084, 1.03, accent),
        (-0.06, 1.04, accent),
        (-0.056, 1.0, shell),
        (0., 1.019, shell),
        (0.01, 0.97, shell),
        (0.047, 1.001, shell),
    ];
    for (u, r, c) in [
        (0.28, 0.957, shell),
        (0.38, 1., shell),
        (0.49, 0.964, shell),
        (0.59, 1.026, shell),
        (0.69, 1.022, shell),
        (0.70, 1.022, WOOL),
        (0.76, 1.027, WOOL),
        (0.77, 1.02, accent),
        (0.83, 1.018, accent),
        (0.84, 1.018, shell),
        (0.92, 1.02, shell),
        (1.033, 0.944, shell),
        (1.133, 0.712, shell),
        (1.177, 0.37, shell),
    ] {
        torso.push((u * chest, r, c))
    }
    let radii = if large {
        vec2(0.229, 0.173)
    } else {
        vec2(0.195, 0.159)
    };
    cloth.sew(
        bind[0] + Vec3::Z * 0.012,
        Quat::IDENTITY,
        radii,
        &torso,
        0,
        bind,
    );
    for arm in [13, 21] {
        for (j, profile) in [
            (
                arm,
                &[
                    (-0.349, 0.01, shell),
                    (-0.27, 0.66, shell),
                    (-0.12, 0.963, shell),
                    (0.047, 1.067, shell),
                    (0.216, 1.034, shell),
                    (0.24, 1.017, accent),
                    (0.379, 0.982, accent),
                    (0.398, 0.98, WOOL),
                    (0.492, 0.979, WOOL),
                    (0.508, 0.979, shell),
                    (0.693, 0.98, shell),
                    (0.73, 0.9, shell),
                    (0.876, 0.95, shell),
                    (1.023, 0.904, shell),
                    (1.19, 0.66, shell),
                    (1.28, 0.01, shell),
                ][..],
            ),
            (
                arm + 1,
                &[
                    (-0.175, 0.41, shell),
                    (0., 0.88, shell),
                    (0.156, 0.91, shell),
                    (0.329, 0.816, shell),
                    (0.406, 0.854, shell),
                    (0.763, 0.697, shell),
                    (0.792, 0.677, accent),
                    (0.944, 0.591, accent),
                    (0.947, 0.218, accent),
                ][..],
            ),
        ] {
            let axis = bind[j + 1] - bind[j];
            let pattern: Vec<_> = profile
                .iter()
                .map(|&(u, r, c)| (u * axis.length(), r, c))
                .collect();
            cloth.sew(
                bind[j],
                Quat::from_rotation_arc(Vec3::Y, axis.normalize()),
                Vec2::splat(if large { 0.104 } else { 0.089 }),
                &pattern,
                j as u16,
                bind,
            );
        }
    }
    // A turned-back rib, two woven stripes and a small wool pom.
    let cap = head
        + vec3(
            0.,
            if model == Skater { -0.01 } else { 0. },
            if model == Motorist { 0.081 } else { 0.017 },
        );
    let size = if model == Motorist {
        vec2(0.123, 0.151)
    } else {
        vec2(0.127, 0.138)
    };
    cloth.sew(
        cap,
        Quat::from_rotation_x(-0.073),
        size,
        &[
            (0.137, 0.67, accent),
            (0.137, 1.018, accent),
            (0.146, 1.07, accent),
            (0.18, 1.056, accent),
            (0.184, 1.064, WOOL),
            (0.198, 1.053, WOOL),
            (0.201, 1.04, shell),
            (0.214, 1.02, shell),
            (0.22, 0.958, accent),
            (0.223, 0.934, WOOL),
            (0.235, 0.896, WOOL),
            (0.239, 0.875, shell),
            (0.269, 0.758, shell),
            (0.294, 0.59, shell),
            (0.314, 0.293, shell),
            (0.321, 0.009, shell),
        ],
        17,
        bind,
    );
    cloth.sew(
        cap - Vec3::Z * 0.029,
        Quat::IDENTITY,
        Vec2::splat(0.045),
        &[
            (0.296, 0.38, WOOL),
            (0.324, 0.991, WOOL),
            (0.345, 0.97, WOOL),
            (0.365, 0.704, WOOL),
            (0.377, 0.021, WOOL),
        ],
        17,
        bind,
    );
    cloth.finish()
}
