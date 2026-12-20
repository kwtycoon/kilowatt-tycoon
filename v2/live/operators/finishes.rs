//! Embedded images arrive as single-level textures. Filter them once on load
//! so wool, paint and fur retain their highlights without sparkling as the
//! camera moves between a portrait and a street-scale view.
use super::super::mipmaps::{Map, pyramid};
use super::*;
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use std::collections::HashMap;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(in crate::live) struct Barbules {
    #[uniform(100)]
    response: Vec4,
}

impl MaterialExtension for Barbules {
    fn fragment_shader() -> ShaderRef {
        if cfg!(target_arch = "wasm32") {
            return StandardMaterial::fragment_shader();
        }
        "kw://v2/art/operators/plumage.wesl".into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        Self::fragment_shader()
    }
}

pub(in crate::live) type Vane = ExtendedMaterial<StandardMaterial, Barbules>;
pub(super) type Plumage = HashMap<AssetId<bevy::gltf::GltfMaterial>, Handle<Vane>>;

pub(super) fn prepare(
    mut art: ResMut<Art>,
    surfaces: Res<crate::live::models::Surfaces>,
    mut events: MessageReader<AssetEvent<Gltf>>,
    files: Res<Assets<Gltf>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut feathers: ResMut<Assets<Vane>>,
    mut images: ResMut<Assets<Image>>,
) {
    for event in events.read() {
        let AssetEvent::LoadedWithDependencies { id } = *event else {
            continue;
        };
        if !art.files.iter().any(|h| h.id() == id) {
            continue;
        }
        let Some(model) = files.get(id) else { continue };
        if art.files[index(Ant)].id() == id {
            for (name, handle) in &model.named_materials {
                if let Some(mut material) = materials.get_mut(surfaces.get(handle)) {
                    ant_finish(name.as_ref(), &mut material);
                }
            }
        }
        if art.files[index(Mallard)].id() == id {
            // The portable GLB stores pigment and roughness. The real-time
            // shader can also follow the combed feather and fabric tangents.
            let mut plumage = Plumage::default();
            for (name, handle) in &model.named_materials {
                let Some(mut surface) = materials.get_mut(surfaces.get(handle)) else {
                    continue;
                };
                drake_finish(name.as_ref(), &mut surface);
                // A combed crown changes colour with the angle of view.
                // Keep the white ring, chest and the horn out of the effect.
                let response = match name.as_ref() {
                    "Midnight blue crown" => vec4(0.79, 0.97, 1.23, 0.83),
                    "Bottle green plumage" => vec4(0.78, 1.25, 0.95, 0.93),
                    "Iridescent drake barbs" => vec4(0.96, 1.16, 0.88, 1.),
                    // Use the same distance fade on the matte webs. The
                    // stock deferred shader lacks the dither import.
                    "Ivory neck ring" | "Chestnut mantle" | "Soft cheek down" => Vec4::ZERO,
                    _ => continue,
                };
                let layer = Vane {
                    base: surface.clone(),
                    extension: Barbules { response },
                };
                plumage.insert(handle.id(), feathers.add(layer));
            }
            art.plumage = Some(plumage);
        }
        for m in &model.materials {
            let Some(material) = materials.get(surfaces.get(m)) else {
                continue;
            };
            for (role, texture) in [
                (Map::Pigment, &material.base_color_texture),
                (Map::Normal, &material.normal_map_texture),
                (Map::Roughness, &material.metallic_roughness_texture),
            ] {
                if let Some(h) = texture
                    && images
                        .get(h)
                        .is_some_and(|im| im.texture_descriptor.mip_level_count == 1)
                    && let Some(mut image) = images.get_mut(h)
                {
                    pyramid(&mut image, role);
                }
            }
        }
    }
}

fn ant_finish(name: &str, surface: &mut StandardMaterial) {
    // The web model retains pigment but drops the roughness and normal
    // textures. Approximate their mean here without flattening the native maps.
    let (reflectance, roughness) = match name {
        "Chestnut carapace" | "Chestnut eyelids" | "Mahogany cuticle" | "Dark chitin crease"
        | "Swept brow ridges" | "Amber sensilla" | "Copper tips" => (0.22, 0.74),
        "Amber compound eyes" => (0.26, 0.40),
        "Mouth recess" | "Espresso lash line" => (0.12, 0.89),
        _ => return,
    };
    surface.reflectance = reflectance;
    if surface.metallic_roughness_texture.is_none() {
        surface.perceptual_roughness = roughness;
    }
}

fn drake_finish(name: &str, surface: &mut StandardMaterial) {
    // The WebGL forward shader clips the unlit side of anisotropic feathers
    // and wool to black. Keep the maps and use isotropic highlights there.
    let sheen = |strength| {
        if cfg!(target_arch = "wasm32") {
            0.
        } else {
            strength
        }
    };
    match name {
        "Midnight blue crown" | "Bottle green plumage" | "Iridescent drake barbs" => {
            surface.reflectance = 0.235;
            surface.specular_tint = Color::srgb(0.60, 0.93, 0.84);
            surface.anisotropy_strength = sheen(0.58);
            surface.anisotropy_rotation = std::f32::consts::FRAC_PI_2;
        }
        "Soft cheek down" | "Chestnut mantle" | "Ivory neck ring" => {
            surface.reflectance = 0.24;
            surface.anisotropy_strength = sheen(0.29);
            surface.anisotropy_rotation = std::f32::consts::FRAC_PI_2;
        }
        "Ochre keratin"
        | "Warm lower mandible"
        | "Pale worn horn"
        | "Olive freckles"
        | "Orbital margin" => {
            surface.specular_tint = Color::srgb(1., 0.95, 0.85);
            surface.reflectance = 0.32;
        }
        "Aubergine worsted" | "Plum grosgrain" => {
            surface.anisotropy_strength = sheen(0.27);
            surface.reflectance = 0.37;
        }
        "Espresso nappa" | "Burnished calfskin" | "Chestnut bridle leather" => {
            surface.specular_tint = Color::srgb(1., 0.93, 0.87);
            surface.clearcoat = 0.10;
            surface.clearcoat_perceptual_roughness = 0.39;
        }
        _ => {}
    }
}
