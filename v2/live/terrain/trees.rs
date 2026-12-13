//! Write the trees to the same depth and material buffers as the street.
//! This also lets the river reflect the near bank and its foliage.
use super::*;
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension, OpaqueRendererMethod},
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

#[derive(Asset, AsBindGroup, Reflect, Clone, Debug)]
pub(super) struct Canopy {}

impl MaterialExtension for Canopy {
    fn deferred_fragment_shader() -> ShaderRef {
        "kw://v2/art/neighborhood/trees.wgsl".into()
    }
}

type Surface = ExtendedMaterial<StandardMaterial, Canopy>;

#[derive(Resource)]
pub(in super::super) struct Materials {
    pub(super) bark: Handle<Surface>,
    pub(super) leaves: Handle<Surface>,
}

impl FromWorld for Materials {
    fn from_world(world: &mut World) -> Self {
        let mut surfaces = world.resource_mut::<Assets<Surface>>();
        let base = StandardMaterial {
            opaque_render_method: OpaqueRendererMethod::Deferred,
            perceptual_roughness: 0.86,
            ..default()
        };
        let mut add = |base| {
            surfaces.add(Surface {
                base,
                extension: Canopy {},
            })
        };
        Self {
            bark: add(base.clone()),
            leaves: add(StandardMaterial {
                double_sided: true,
                cull_mode: None,
                perceptual_roughness: 0.87,
                ..base
            }),
        }
    }
}

pub(in super::super) fn install(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Surface>::default())
        .init_resource::<Materials>();
}
