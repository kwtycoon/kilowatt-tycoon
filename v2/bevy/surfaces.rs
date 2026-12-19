use bevy::{
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::CascadeShadowConfigBuilder,
    prelude::*,
};
pub(super) fn finish(rgb: u32, roughness: f32, metal: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: color(rgb),
        perceptual_roughness: roughness,
        metallic: metal,
        ..default()
    }
}
pub(super) fn color(rgb: u32) -> Color {
    Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

// All street surfaces share the same UV density. Roughness and tangent
// normals are linear texture data, not display colors.
pub(super) fn wet_asphalt(server: &AssetServer) -> StandardMaterial {
    let load = |path: &'static str, srgb: bool| {
        server
            .load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = srgb;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(path)
    };
    StandardMaterial {
        base_color_texture: Some(load("kw://v2/art/lighting/albedo.jpg", true)),
        normal_map_texture: (!cfg!(target_arch = "wasm32"))
            .then(|| load("kw://v2/art/lighting/normals.jpg", false)),
        metallic_roughness_texture: (!cfg!(target_arch = "wasm32"))
            .then(|| load("kw://v2/art/lighting/rm.jpg", false)),
        reflectance: 0.39,
        ..finish(0xbac6d5, 1.15, 0.29)
    }
}

pub(super) fn prepare(mut commands: Commands) {
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: !cfg!(target_arch = "wasm32"),
            illuminance: 22000.,
            color: color(0xffd7a6),
            ..default()
        },
        Transform::from_xyz(-16., 11., -12.).looking_at(Vec3::ZERO, Vec3::Y),
        CascadeShadowConfigBuilder {
            first_cascade_far_bound: 16.,
            maximum_distance: 165.,
            ..default()
        }
        .build(),
    ));
}

// Follow a filleted perimeter with an extruded profile. Each section gives
// the height, radius and vertical component of its normal. Limiting the
// front run leaves a continuous, unlit patch behind the channel letters.
pub(super) fn fascia(half_width: f32, profile: &[(f32, f32, f32)], sign_gap: f32) -> Mesh {
    use bevy::{
        asset::RenderAssetUsages, mesh::Indices, render::render_resource::PrimitiveTopology,
    };
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    let mut rim = vec![(sign_gap, 1.68, 0., 1.)];
    for (corner, (x, z)) in [
        (half_width, 1.68),
        (half_width, -1.68),
        (-half_width, -1.68),
        (-half_width, 1.68),
    ]
    .into_iter()
    .enumerate()
    {
        for step in 0..=18 {
            let (nx, nz) =
                ((corner as f32 + step as f32 / 18.) * std::f32::consts::FRAC_PI_2).sin_cos();
            rim.push((x, z, nx, nz));
        }
    }
    rim.push((-sign_gap, 1.68, 0., 1.));
    let stride = rim.len() as u32;
    for (row, &(y, r, ny)) in profile.iter().enumerate() {
        let scale = (1. - ny * ny).sqrt();
        for (i, &(x, z, nx, nz)) in rim.iter().enumerate() {
            let k = positions.len() as u32;
            positions.push([x + nx * r, y, z + nz * r]);
            normals.push([nx * scale, ny, nz * scale]);
            if row > 0 && i > 0 {
                indices.extend([k - stride - 1, k - stride, k, k - stride - 1, k, k - 1]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}
