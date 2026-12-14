//! Write the trees to the same depth and material buffers as the street.
//! This also lets the river reflect the near bank and its foliage.
use super::super::lighting;
use super::*;
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use kilowatt_tycoon::resources::{EnvironmentState, WeatherType};

#[derive(Asset, AsBindGroup, Reflect, Clone, Debug)]
pub(super) struct Canopy {
    #[uniform(100)]
    climate: Vec4,
    #[uniform(100)]
    sun: Vec4,
}

impl MaterialExtension for Canopy {
    fn vertex_shader() -> ShaderRef {
        "kw://v2/art/botany/wind.wgsl".into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    fn deferred_vertex_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    fn fragment_shader() -> ShaderRef {
        "kw://v2/art/neighborhood/trees.wgsl".into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        Self::fragment_shader()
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
        let server = world.resource::<AssetServer>();
        let crown = leaves(server);
        let base = StandardMaterial {
            // Remove the scan's average hue before multiplying by
            // each stem's painted colour, including the silver birches.
            base_color: Color::linear_rgb(4.55, 6.59, 15.8),
            ..plant_surface(server, "bark")
        };
        let mut surfaces = world.resource_mut::<Assets<Surface>>();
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

fn conditions(
    materials: Res<Materials>,
    weather: Res<EnvironmentState>,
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
    let (wind, rain) = match weather.current_weather {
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
            let surface = surfaces.get_mut(handle).unwrap();
            surface.extension.climate.y = wind;
            surface.extension.climate.z = rain;
            surface.extension.sun = beam;
        }
    }
}

pub(in super::super) fn install(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Surface>::default())
        .init_resource::<Materials>()
        .add_systems(
            PostUpdate,
            conditions
                .after(lighting::update)
                .before(TransformSystems::Propagate),
        );
}
