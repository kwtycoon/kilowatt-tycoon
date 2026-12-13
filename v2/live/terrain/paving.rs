//! The station and its public streets share a single asphalt surface. Vary
//! its water film with the simulation's weather without rebuilding the lot.
use super::*;
#[cfg(not(target_arch = "wasm32"))]
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use kilowatt_tycoon::resources::{EnvironmentState, WeatherType};

#[cfg(not(target_arch = "wasm32"))]
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct Seal {
    #[uniform(100)]
    film: Vec4,
}

#[cfg(not(target_arch = "wasm32"))]
impl MaterialExtension for Seal {
    fn deferred_fragment_shader() -> ShaderRef {
        Self::fragment_shader()
    }

    fn fragment_shader() -> ShaderRef {
        "kw://v2/art/lighting/asphalt.wesl".into()
    }
}

#[cfg(not(target_arch = "wasm32"))]
type Surface = ExtendedMaterial<StandardMaterial, Seal>;

// WebGL can reuse the same program and bind group layout as the
// surrounding meshes. The native extension has its own shader.
#[cfg(target_arch = "wasm32")]
type Surface = StandardMaterial;

#[derive(Resource)]
pub(in super::super) struct Paving {
    asphalt: Handle<Surface>,
    lawn: Handle<Surface>,
    gravel: Handle<Surface>,
}

impl FromWorld for Paving {
    fn from_world(world: &mut World) -> Self {
        let base = StandardMaterial {
            perceptual_roughness: 1.,
            metallic: 0.,
            ..lot::wet_asphalt(world.resource::<AssetServer>())
        };
        let server = world.resource::<AssetServer>();
        let ground = |name| StandardMaterial {
            perceptual_roughness: 0.94,
            ..masonry(server, name)
        };
        let lawn = ground("lawn");
        let gravel = ground("granite");
        let mut surfaces = world.resource_mut::<Assets<Surface>>();
        #[cfg(target_arch = "wasm32")]
        let mut add = |base: StandardMaterial, _: f32| surfaces.add(base);
        #[cfg(not(target_arch = "wasm32"))]
        let mut add = |base, kind| {
            surfaces.add(Surface {
                base,
                extension: Seal {
                    film: vec4(0., 0., kind, 0.),
                },
            })
        };
        Self {
            asphalt: add(base, 0.),
            lawn: add(lawn, 5.),
            gravel: add(gravel, 4.),
        }
    }
}

impl Paving {
    pub(super) fn ground(
        &self,
        batch: Batch,
        kind: SiteArchetype,
        parent: &mut ChildSpawnerCommands,
        meshes: &mut Assets<Mesh>,
    ) {
        if batch.0.is_none() {
            return;
        }
        let (material, scale) = if kind == SiteArchetype::FleetDepot {
            (&self.gravel, 7.13)
        } else {
            (&self.lawn, 9.8)
        };
        parent.spawn((
            Mesh3d(meshes.add(batch.tiled(scale))),
            MeshMaterial3d(material.clone()),
        ));
    }

    pub(super) fn build(
        &self,
        batch: &mut Batch,
        parent: &mut ChildSpawnerCommands,
        meshes: &mut Assets<Mesh>,
    ) {
        let surface = std::mem::take(batch);
        if surface.0.is_some() {
            parent.spawn((
                Mesh3d(meshes.add(surface.tiled(22.))),
                MeshMaterial3d(self.asphalt.clone()),
            ));
        }
    }
}

fn finish(kind: SiteArchetype, weather: WeatherType) -> Vec4 {
    // Porous darktop at the depots stays legible under a high tropical
    // sun. The same depressions accumulate water when a storm arrives.
    let (retention, dust, finish) = match kind {
        SiteArchetype::Frostpeak => (0.92, 0.16, 0.),
        SiteArchetype::Marina => (0.85, 0.02, 0.),
        SiteArchetype::GasStation => (1., 0.04, 1.),
        SiteArchetype::ParkingLot | SiteArchetype::Curbside => (0.90, 0.06, 0.),
        SiteArchetype::ScooterHub => (0.67, 0.08, 3.),
        SiteArchetype::FleetDepot => (0.46, 0.26, 2.),
        SiteArchetype::Dirtworks => (0.69, 0.36, 2.),
    };
    let moisture = match weather {
        WeatherType::Heatwave => 0.,
        WeatherType::Sunny => 0.13,
        WeatherType::Overcast => 0.28,
        WeatherType::Cold => 0.32,
        WeatherType::Rainy => 1.,
    };
    vec4(moisture * retention, dust, finish, crate::live::bay::STOP)
}

// Keep rain visible without procedural surface noise or extra sample maps.
#[cfg(target_arch = "wasm32")]
fn update(
    streets: Res<Paving>,
    mut surfaces: ResMut<Assets<Surface>>,
    sites: Res<MultiSiteManager>,
    environment: Res<EnvironmentState>,
) {
    let Some(site) = sites.active_site() else {
        return;
    };
    let film = finish(site.archetype, environment.weather.current_weather);
    if let Some(surface) = surfaces.get(&streets.asphalt) {
        let roughness = 0.92 - 0.65 * film.x;
        if surface.perceptual_roughness != roughness {
            let mut asphalt = surfaces.get_mut(&streets.asphalt).unwrap();
            asphalt.perceptual_roughness = roughness;
            let tint = lot::color(0xbac6d5).to_linear().to_vec3() * (1.3 - 0.5 * film.x);
            asphalt.base_color = Color::linear_rgb(tint.x, tint.y, tint.z);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn update(
    streets: Res<Paving>,
    mut surfaces: ResMut<Assets<Surface>>,
    sites: Res<MultiSiteManager>,
    environment: Res<EnvironmentState>,
) {
    let Some(site) = sites.active_site() else {
        return;
    };
    let film = finish(site.archetype, environment.weather.current_weather);
    let (ground, finish) = if site.archetype == SiteArchetype::FleetDepot {
        (&streets.gravel, 4.)
    } else {
        (&streets.lawn, 5.)
    };
    let verge = vec4(
        film.x,
        site.grid.width as f32 * 2.,
        finish,
        site.grid.height as f32 * 2.,
    );
    for (handle, values) in [(&streets.asphalt, film), (ground, verge)] {
        if surfaces
            .get(handle)
            .is_some_and(|m| m.extension.film != values)
        {
            surfaces.get_mut(handle).unwrap().extension.film = values;
        }
    }
}

pub(super) fn install(app: &mut App) {
    #[cfg(not(target_arch = "wasm32"))]
    app.add_plugins(MaterialPlugin::<Surface>::default());
    app.init_resource::<Paving>()
        .add_systems(PostUpdate, update);
}
