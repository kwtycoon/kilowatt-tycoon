//! Buffalo check flannel and a stitched southbound duck. The
//! pattern follows the crown and both flaps through the whole ride.
use super::*;
use crate::live::mipmaps::{Map, pyramid};
use bevy::{
    mesh::VertexAttributeValues,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

fn flannel() -> Image {
    let mut pixels = Vec::with_capacity(128 * 128 * 4);
    let mut rng = StdRng::seed_from_u64(1957);
    for y in 0..128 {
        for x in 0..128 {
            let warp = x < 64;
            let weft = y < 64;
            let diagonal = (x + y) % 8 < 4;
            let thread = if diagonal { warp } else { weft };
            let rgb = if thread {
                [237., 28., 35.]
            } else {
                [24., 14., 22.]
            };
            let yarn = if diagonal {
                (x + y) % 4
            } else {
                (x + 128 - y) % 4
            };
            let k = rng.random_range(0.91..1.12) * [0.64, 0.94, 1., 0.86][yarn];
            pixels.extend(rgb.map(|c| (c * k) as u8));
            pixels.push(255);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: 128,
            height: 128,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    pyramid(&mut image, Map::Pigment);
    image
}

// Draw the check on one uninterrupted shell. Gather the wool at six
// seams. The cap stands a little taller above the rolled fur at the front.
fn cloth(side: f32) -> Mesh {
    let cap = side == 0.;
    let mut mesh = if cap {
        Sphere::new(1.).mesh().uv(120, 44)
    } else {
        Sphere::new(1.).mesh().uv(44, 32)
    };
    if let Some(VertexAttributeValues::Float32x3(vertices)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for vertex in vertices {
            let [x, y, z] = *vertex;
            let angle = x.atan2(z);
            let shape = |x: f32| x.signum() * x.abs().powf(0.787);
            let t = shape(y);
            *vertex = if cap {
                let gather = (3. * angle).cos().abs().powi(28);
                let r = (1.044 - 0.044 * gather) * (1. + 0.107 * y * y);
                let wrinkle = 0.003 * (8. * y + 11. * angle).sin() * (1. - t.abs());
                [
                    x * 0.225 * r,
                    0.381 + 0.178 * t - 0.012 * gather * t * t + wrinkle,
                    z * 0.233 * r - 0.022,
                ]
            } else {
                [
                    side * (0.047 + 0.035 * x),
                    -0.129 + t * 0.149,
                    0.093 * shape(z) - 0.018,
                ]
            };
        }
    }
    if let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        for [u, v] in uvs {
            *u = if cap { *u * 12. + 0.25 } else { *u * 4. + 0.25 };
            *v = if cap {
                *v * 4.985 + 0.011
            } else {
                *v * 3.221 + 0.18
            };
        }
    }
    mesh.with_computed_smooth_normals()
}

pub(super) fn sew(
    commands: &mut Commands,
    root: Entity,
    flaps: [Entity; 2],
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    crest: Handle<Image>,
) {
    let finish = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(flannel())),
        perceptual_roughness: 0.951,
        reflectance: 0.202,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    for (parent, side) in [(root, 0.), (flaps[0], -1.), (flaps[1], 1.)] {
        commands.spawn((
            ChildOf(parent),
            Mesh3d(meshes.add(cloth(side))),
            MeshMaterial3d(finish.clone()),
        ));
    }

    commands.spawn((
        ChildOf(root),
        Mesh3d(meshes.add(embroidery())),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(crest),
            perceptual_roughness: 0.916,
            reflectance: 0.187,
            ..default()
        })),
    ));
}

const CENTRE: Vec3 = vec3(0., 0.346, 0.264);
const RADIUS: f32 = 0.078;

pub(super) fn badge(b: &mut Batch) {
    // A welt behind the pile and two turns of red stitching.
    for (r, z, c) in [
        (0.086, 0., 0x49251f),
        (0.084, 0.006, 0x811821),
        (0.082, 0.01, 0xb71824),
    ] {
        b.add(
            Cylinder::new(r, 0.01).mesh().resolution(96).build(),
            CENTRE + Vec3::Z * z,
            Vec3::ONE,
            Quat::from_rotation_x(TAU * 0.25),
            c,
        );
    }
    for i in 0..117 {
        let q = Quat::from_rotation_z(i as f32 * TAU / 117.);
        b.add(
            Cuboid::default().into(),
            CENTRE + q * vec3(0., 0.08, 0.015),
            vec3(0.00265, 0.005, 0.00235),
            q * Quat::from_rotation_z(0.259),
            if i % 3 == 0 { 0xe43c30 } else { 0xcc2023 },
        );
    }
}

// The graphic is sewn over a slightly convex pad. Keep the lettering
// upright and out of the guard hairs even when his head tilts.
fn embroidery() -> Mesh {
    let mut vertices = Vec::new();
    let mut uv = Vec::new();
    let mut indices = Vec::new();
    let sides = 96;
    vertices.push((CENTRE + Vec3::Z * 0.0225).to_array());
    uv.push([0.5, 0.5]);
    for band in 0..8 {
        let r = (band + 1) as f32 / 8.;
        for k in 0..sides {
            let (s, c) = (TAU * k as f32 / sides as f32).sin_cos();
            let (x, y) = (r * c, r * s);
            vertices
                .push((CENTRE + vec3(x * RADIUS, y * RADIUS, 0.0225 - 0.0065 * r * r)).to_array());
            uv.push([0.5 + 0.5 * x, 0.5 - 0.5 * y]);
            let a = 1 + band * sides + k;
            let b = 1 + band * sides + (k + 1) % sides;
            if band == 0 {
                indices.extend([0, a, b])
            } else {
                indices.extend([a - sides, a, b, b, b - sides, a - sides])
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(bevy::mesh::Indices::U32(indices))
    .with_computed_smooth_normals()
}
