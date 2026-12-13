//! Write the trees to the same depth and material buffers as the street.
//! This also lets the river reflect the near bank and its foliage.
#[cfg(not(target_arch = "wasm32"))]
use super::super::lighting;
use super::*;
#[cfg(not(target_arch = "wasm32"))]
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
#[cfg(not(target_arch = "wasm32"))]
use kilowatt_tycoon::resources::{EnvironmentState, WeatherType};

#[cfg(not(target_arch = "wasm32"))]
#[derive(Asset, AsBindGroup, Reflect, Clone, Debug)]
pub(super) struct Canopy {
    #[uniform(100)]
    climate: Vec4,
    #[uniform(100)]
    sun: Vec4,
}

#[cfg(not(target_arch = "wasm32"))]
impl MaterialExtension for Canopy {
    fn vertex_shader() -> ShaderRef {
        "kw://v2/art/botany/wind.wesl".into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    fn deferred_vertex_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    fn fragment_shader() -> ShaderRef {
        "kw://v2/art/neighborhood/trees.wesl".into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        Self::fragment_shader()
    }
}

#[cfg(not(target_arch = "wasm32"))]
type Surface = ExtendedMaterial<StandardMaterial, Canopy>;

// WebGL can reuse the same program and bind group layout as the
// surrounding meshes. The native extension has its own shader.
#[cfg(target_arch = "wasm32")]
type Surface = StandardMaterial;

#[derive(Resource)]
pub(in super::super) struct Materials {
    pub(super) bark: Handle<Surface>,
    pub(super) leaves: Handle<Surface>,
}

impl FromWorld for Materials {
    fn from_world(world: &mut World) -> Self {
        let server = world.resource::<AssetServer>();
        let crown = leaves(server);
        let base = StandardMaterial {
            // Remove the scan's average hue before multiplying by
            // each stem's painted colour, including the silver birches.
            base_color: Color::linear_rgb(4.55, 6.59, 15.8),
            ..plant_surface(server, "bark")
        };
        let mut surfaces = world.resource_mut::<Assets<Surface>>();
        #[cfg(target_arch = "wasm32")]
        let mut add = |base: StandardMaterial, _: f32| surfaces.add(base);
        #[cfg(not(target_arch = "wasm32"))]
        let mut add = |base, foliage| {
            surfaces.add(Surface {
                base,
                extension: Canopy {
                    climate: vec4(foliage, 1., 0., 0.),
                    sun: Vec4::Y,
                },
            })
        };
        Self {
            bark: add(base, 0.),
            leaves: add(crown, 1.),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn conditions(
    materials: Res<Materials>,
    environment: Res<EnvironmentState>,
    sun: Single<(&DirectionalLight, &Transform), Without<lighting::WorkLight>>,
    mut surfaces: ResMut<Assets<Surface>>,
) {
    // Follow the key light, including the weak overcast sun. Quantizing the
    // direction avoids rebuilding both material bindings on every tick.
    let (light, transform) = *sun;
    let beam = transform
        .back()
        .as_vec3()
        .extend(((light.illuminance - 2200.) / 23500.).clamp(0., 1.));
    let (wind, rain) = match environment.weather.current_weather {
        WeatherType::Rainy => (1.93, 1.),
        WeatherType::Cold => (1.26, 0.),
        WeatherType::Overcast => (1.11, 0.),
        WeatherType::Sunny => (0.88, 0.),
        WeatherType::Heatwave => (0.51, 0.),
    };
    for handle in [&materials.bark, &materials.leaves] {
        let Some(surface) = surfaces.get(handle) else {
            continue;
        };
        let prev = &surface.extension;
        if prev.climate.y != wind || prev.sun.distance_squared(beam) > 0.00026 {
            let mut surface = surfaces.get_mut(handle).unwrap();
            surface.extension.climate.y = wind;
            surface.extension.climate.z = rain;
            surface.extension.sun = beam;
        }
    }
}

pub(in super::super) fn install(app: &mut App) {
    #[cfg(not(target_arch = "wasm32"))]
    app.add_plugins(MaterialPlugin::<Surface>::default())
        .add_systems(
            PostUpdate,
            conditions
                .after(lighting::update)
                .before(TransformSystems::Propagate),
        );
    app.init_resource::<Materials>();
}
