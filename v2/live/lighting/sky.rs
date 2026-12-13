//! A view of the sky beyond the district. Render only the pixels not covered
//! by nearer geometry. Both the scattering gradient and the clouds follow
//! the same sun and weather as the forecourt.
use bevy::{
    light::NotShadowCaster, prelude::*, render::render_resource::AsBindGroup, shader::ShaderRef,
};
use kilowatt_tycoon::resources::SiteArchetype;

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default, PartialEq)]
pub(crate) struct Sky {
    #[uniform(0)]
    sun: Vec4,
    #[uniform(1)]
    air: Vec4,
}

impl Material for Sky {
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn fragment_shader() -> ShaderRef {
        "kw://v2/art/lighting/sky.wesl".into()
    }
}

pub(crate) fn install(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Sky>::default())
        .add_systems(Startup, spawn);
}

fn spawn(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut skies: ResMut<Assets<Sky>>) {
    let mut surround = Mesh::from(Cuboid::from_size(Vec3::splat(1180.)));
    surround.invert_winding().expect("interior sky faces");
    commands.spawn((
        Mesh3d(meshes.add(surround)),
        MeshMaterial3d(skies.add(Sky::default())),
        NotShadowCaster,
        Pickable::IGNORE,
        Name::new("Sky"),
    ));
}

impl Sky {
    pub(super) fn new(
        direction: Vec3,
        daylight: f32,
        golden: f32,
        cloud: f32,
        kind: SiteArchetype,
    ) -> Self {
        // A little more moisture and a lower cloud base by the river and
        // in the tropics. Hot inland air leaves the desert sky mostly clear.
        let (cover, moisture) = match kind {
            SiteArchetype::ParkingLot | SiteArchetype::Curbside => (0.27, 0.48),
            SiteArchetype::GasStation => (0.35, 0.71),
            SiteArchetype::Marina => (0.24, 0.62),
            SiteArchetype::Frostpeak => (0.07, 0.22),
            SiteArchetype::Dirtworks => (0.15, 0.33),
            SiteArchetype::FleetDepot => (0.11, 0.13),
            SiteArchetype::ScooterHub => (0.39, 0.91),
        };
        let light = vec3(
            direction.x,
            direction.y * (0.15 + daylight * 0.88),
            direction.z,
        )
        .normalize();
        Self {
            sun: light.extend(daylight),
            air: vec4(golden, cloud, cover + (1. - cover) * cloud, moisture),
        }
    }
}
