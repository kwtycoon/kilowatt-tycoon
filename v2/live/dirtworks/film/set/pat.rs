//! Pat's two visemes live on his own skinned mesh. The haul truck driver
//! wears the same outfit, but shares neither the expression nor its weights.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{
        morph::{MeshMorphWeights, MorphAttributes, MorphTargetImage},
        skinning::SkinnedMesh,
    },
};

#[derive(Component)]
pub(in crate::live::dirtworks::film) struct Jaw;

// Lip centre in the construction worker's bind pose, in metres.
const LIPS: Vec3 = vec3(-0.0039, 1.5741, 0.1523);

fn displacement(p: Vec3, round: bool) -> Vec3 {
    let v = p - LIPS;
    if v.x.abs() > 0.081 || v.y < -0.079 || v.y > 0.017 || v.z < -0.121 {
        return Vec3::ZERO;
    }
    // The upper lip stays seated. Taper at the cheeks and let the
    // bearded chin follow an arc about the jaw joint behind the teeth.
    let cheeks = 1. - ramp(v.x.abs(), 0.029, 0.081);
    let jaw = cheeks
        * ramp(v.z, -0.121, -0.041)
        * (1. - ramp(v.y, -0.012, 0.002))
        * ramp(v.y, -0.079, -0.046);
    let arm = v - vec3(0., 0.014, -0.128);
    let opened = (Quat::from_rotation_x(0.113) * arm - arm) * jaw;
    let lip = (1. - ramp(v.x.abs(), 0.021, 0.043))
        * (1. - ramp(v.y.abs(), 0.009, 0.017))
        * ramp(v.z, -0.032, -0.014);
    if round {
        opened * 0.52 + vec3(-v.x * 0.182, 0., 0.005) * lip
    } else {
        opened + Vec3::X * (v.x * 0.085 * lip)
    }
}

fn speaking_mesh(source: &Mesh, images: &mut Assets<Image>) -> Mesh {
    let xyz = source
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(|attr| attr.as_float3())
        .expect("foreman positions");
    let targets = [false, true].into_iter().map(|round| {
        xyz.iter().map(move |p| {
            let delta = displacement(Vec3::from_array(*p), round);
            MorphAttributes::new(delta, Vec3::ZERO, Vec3::ZERO)
        })
    });
    let shapes = MorphTargetImage::new(targets, xyz.len(), RenderAssetUsages::RENDER_WORLD)
        .expect("foreman jaw and lips");
    let mut mesh = source.clone().with_morph_targets(images.add(shapes.0));
    mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
    mesh
}

#[derive(Component)]
pub(in crate::live::dirtworks::film) struct LipSeam;

// The worker has a closed, textured smile. As the jaw drops, reveal a
// thin, curved inner surface. Its two morphs share the jaw weights and
// its parent follows the same head joint as the helmet.
fn inner_lip(images: &mut Assets<Image>) -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};
    const N: u32 = 24;
    let position = |index: u32, open: f32, round: f32| {
        let u = (index / 2) as f32 / (N as f32 * 0.5) - 1.;
        let lower = (index % 2) as f32;
        let falloff = 1. - u * u;
        let width = 0.021 + 0.002 * open - 0.0062 * round;
        let x = 0.001 + width * u;
        let y = 0.061 + 0.004 * u * u - falloff * (0.0004 + 0.012 * open + 0.0071 * round) * lower;
        // Leave two millimetres of relief over the irregular beard
        // so a rounded vowel never breaks into isolated dark points.
        let z = 0.2031 - 19. * x * x - 0.0019 * lower * open + 0.0047 * round;
        vec3(x, y, z)
    };
    let points = 0..2 * (N + 1);
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    let neutral: Vec<_> = points
        .clone()
        .map(|i| position(i, 0., 0.).to_array())
        .collect();
    let targets = [(1., 0.), (0., 1.)].into_iter().map(|(open, round)| {
        points.clone().map(move |i| {
            MorphAttributes::new(
                position(i, open, round) - position(i, 0., 0.),
                Vec3::ZERO,
                Vec3::ZERO,
            )
        })
    });
    let shapes = MorphTargetImage::new(targets, neutral.len(), RenderAssetUsages::RENDER_WORLD)
        .expect("inner lip shapes");
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![Vec3::Z.to_array(); neutral.len()],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, neutral);
    let indices = (0..N)
        .flat_map(|i| {
            let j = 2 * i;
            [j, j + 1, j + 2, j + 2, j + 1, j + 3]
        })
        .collect();
    mesh.insert_indices(Indices::U32(indices));
    mesh.with_morph_targets(images.add(shapes.0))
}

type Face<'a> = (
    Entity,
    &'a ChildOf,
    &'a mut Mesh3d,
    Option<&'a mut MeshMorphWeights>,
);
type SpeakingParts = Or<(With<SkinnedMesh>, With<LipSeam>)>;

pub(in crate::live::dirtworks::film) fn animate(
    take: Res<Take>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut finishes: ResMut<Assets<StandardMaterial>>,
    workers: Query<&staff::Mark>,
    mut bodies: Query<Face, SpeakingParts>,
) {
    if !take.running() || take.time >= WALK {
        return;
    }
    let pair = dialogue::reply(take.time);
    for (id, owner, mut mesh, weights) in &mut bodies {
        if !matches!(workers.get(owner.parent()), Ok(staff::Mark::Waiting)) {
            continue;
        }
        if let Some(mut weights) = weights {
            if weights.weights() != pair {
                weights.weights_mut().copy_from_slice(&pair);
            }
        } else if let Some(source) = meshes.get(&mesh.0) {
            let private = speaking_mesh(source, &mut images);
            mesh.0 = meshes.add(private);
            commands.spawn((
                LipSeam,
                crate::live::people::Headgear,
                ChildOf(owner.parent()),
                Mesh3d(meshes.add(inner_lip(&mut images))),
                MeshMaterial3d(finishes.add(StandardMaterial {
                    base_color: Color::srgb_u8(50, 17, 14),
                    perceptual_roughness: 0.94,
                    reflectance: 0.09,
                    ..default()
                })),
                MeshMorphWeights::new(pair.to_vec()).unwrap(),
                Pickable::IGNORE,
            ));
            commands
                .entity(id)
                .insert((Jaw, MeshMorphWeights::new(pair.to_vec()).unwrap()));
        }
    }
}

#[cfg(test)]
#[test]
fn jaw_moves_below_the_lip_and_rounds_at_the_corners() {
    let lower = LIPS - Vec3::Y * 0.018;
    let wide = displacement(lower, false);
    assert!(wide.y < -0.01 && wide.z < 0.);
    assert!(displacement(lower, true).y > wide.y);
    for side in [-1., 1.] {
        let corner = LIPS + Vec3::X * side * 0.021;
        assert!(displacement(corner, true).x * side < 0.);
        assert!(displacement(corner, false).x * side > 0.);
    }
    for fixed in [Vec3::ZERO, LIPS + Vec3::Y * 0.024, LIPS - Vec3::Z * 0.133] {
        assert_eq!(displacement(fixed, true), Vec3::ZERO);
        assert_eq!(displacement(fixed, false), Vec3::ZERO);
    }
}
