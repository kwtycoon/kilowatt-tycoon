//! A channel cut out of the same street datum that carries both bridge decks.
//! The river writes the deferred material buffer, so it receives the ordinary
//! sun, fog, bridge shadows, street lights and screen-space reflections.
use super::*;
use bevy::{
    light::NotShadowCaster,
    pbr::{ExtendedMaterial, MaterialExtension, OpaqueRendererMethod},
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

pub(super) const WIDTH: f32 = 30.;
pub(super) const LEVEL: f32 = -1.15;
pub(super) const LIMIT: f32 = 190.;

#[derive(Asset, AsBindGroup, Reflect, Clone, Debug)]
pub(in super::super) struct Current {
    /// Channel centre Z, half-width, distance to each bridge axis, flow.
    #[uniform(100)]
    reach: Vec4,
}

impl MaterialExtension for Current {
    fn deferred_fragment_shader() -> ShaderRef {
        "kw://v2/art/neighborhood/river.wgsl".into()
    }
}

pub(super) type Surface = ExtendedMaterial<StandardMaterial, Current>;

pub(in super::super) fn install(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Surface>::default());
}

pub(super) fn spawn(
    parent: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<Surface>,
    w: f32,
    d: f32,
) {
    let z = -d - 8. - WIDTH * 0.5;
    let material = Surface {
        base: StandardMaterial {
            base_color: lot::color(0x244e55),
            perceptual_roughness: 0.134,
            reflectance: 0.45,
            opaque_render_method: OpaqueRendererMethod::Deferred,
            ..default()
        },
        extension: Current {
            reach: vec4(z, WIDTH * 0.5, w + 8.35, 0.42),
        },
    };
    parent.spawn((
        Name::new("Mill River"),
        Mesh3d(meshes.add(Plane3d::default().mesh().size(LIMIT * 2., WIDTH + 0.12))),
        MeshMaterial3d(materials.add(material)),
        Transform::from_xyz(0., LEVEL, z),
        NotShadowCaster,
        Pickable::IGNORE,
    ));
}
