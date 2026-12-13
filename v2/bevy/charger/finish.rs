//! The inspection light falls across the same enamel and brushed stock
//! on the power panel and the service cabinet. Share the texture handles.
use bevy::{
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
};

pub(crate) fn coated(server: &AssetServer, base: StandardMaterial) -> StandardMaterial {
    let map = |path: &'static str, srgb| {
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
        base_color_texture: Some(map("kw://v2/art/charger/panel-grain.jpg", true)),
        metallic_roughness_texture: Some(map("kw://v2/art/charger/panel-rm.jpg", false)),
        normal_map_texture: Some(map("kw://v2/art/charger/panel-normal.jpg", false)),
        ..base
    }
}

// Local planar axes supply the tangent frame, including along folded rims.
// No per-frame UV work or tangent generation at the moment a job opens.
pub(crate) fn grain(mesh: &mut Mesh, brushed: bool) {
    let read = |attr| mesh.attribute(attr).unwrap().as_float3().unwrap();
    let positions = read(Mesh::ATTRIBUTE_POSITION);
    let normals = read(Mesh::ATTRIBUTE_NORMAL);
    let mut uv = Vec::with_capacity(positions.len());
    let mut tangents = Vec::with_capacity(positions.len());
    let scale = if brushed {
        vec2(1.9, 14.)
    } else {
        Vec2::splat(2.95)
    };
    for (&point, &normal) in positions.iter().zip(normals) {
        let n = Vec3::from(normal);
        let (axis, down) = if n.y.abs() > 0.65 {
            (Vec3::X, n.y.signum() * Vec3::Z)
        } else if n.x.abs() > 0.67 {
            (-n.x.signum() * Vec3::Z, Vec3::NEG_Y)
        } else {
            (n.z.signum() * Vec3::X, Vec3::NEG_Y)
        };
        let p = Vec3::from(point);
        let tangent = (axis - n * n.dot(axis)).normalize_or_zero();
        tangents.push(tangent.extend(-1.).to_array());
        uv.push((vec2(p.dot(axis), p.dot(down)) * scale).to_array());
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
}
