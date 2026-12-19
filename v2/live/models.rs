//! Common access to Bevy's imported PBR surfaces and local morph targets.
use bevy::{gltf::GltfMaterial, mesh::morph::MeshMorphWeights, prelude::*};

/// The game instantiates individual primitives and alternate outfits.
/// A palette entry does not have to occur in any glTF scene, so its
/// scene material may already have been released when an actor spawns.
#[derive(Resource, Default)]
pub(super) struct Surfaces(
    bevy::platform::collections::HashMap<AssetId<GltfMaterial>, Handle<StandardMaterial>>,
);

impl Surfaces {
    pub(super) fn get(&self, material: &Handle<GltfMaterial>) -> &Handle<StandardMaterial> {
        &self.0[&material.id()]
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Surfaces>().add_systems(
        PreUpdate,
        prepare
            .after(bevy::asset::AssetTrackingSystems)
            .run_if(resource_changed::<Assets<GltfMaterial>>),
    );
}

// Prepare before Update can use a newly loaded model. Keep one handle per
// palette entry so mesh instances share the game's paint and mipmap edits.
fn prepare(
    sources: Res<Assets<GltfMaterial>>,
    mut surfaces: ResMut<Surfaces>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    surfaces.0.retain(|id, _| sources.contains(*id));
    for (id, source) in sources.iter() {
        surfaces.0.entry(id).or_insert_with(|| {
            materials.add(bevy::pbr::gltf::standard_material_from_gltf_material(
                source,
            ))
        });
    }
}

/// Our manually instanced meshes own their weights. Imported scenes can
/// instead refer to a separate entity that controls multiple meshes.
pub(super) fn weights(morph: &MeshMorphWeights) -> &[f32] {
    let MeshMorphWeights::Value { weights } = morph else {
        unreachable!("expected local morph weights")
    };
    weights
}

pub(super) fn set_weights(mut morph: Mut<MeshMorphWeights>, target: &[f32]) {
    if weights(&morph) == target {
        return;
    }
    if let MeshMorphWeights::Value { weights } = &mut *morph {
        weights.copy_from_slice(target);
    }
}

#[test]
fn an_uninstanced_palette_entry_survives_other_loads_and_releases_with_its_source() {
    let mut app = App::new();
    app.init_resource::<Assets<GltfMaterial>>()
        .init_resource::<Assets<StandardMaterial>>();
    install(&mut app);
    let color = Color::srgb(0.2, 0.5, 0.1);
    let dye = app
        .world_mut()
        .resource_mut::<Assets<GltfMaterial>>()
        .add(GltfMaterial {
            base_color: color,
            ..default()
        });
    app.update();
    let material = app.world().resource::<Surfaces>().get(&dye).clone();
    assert_eq!(
        app.world()
            .resource::<Assets<StandardMaterial>>()
            .get(&material)
            .unwrap()
            .base_color,
        color
    );
    let _other = app
        .world_mut()
        .resource_mut::<Assets<GltfMaterial>>()
        .add(GltfMaterial::default());
    app.update();
    assert_eq!(app.world().resource::<Surfaces>().get(&dye), &material);
    app.world_mut()
        .resource_mut::<Assets<GltfMaterial>>()
        .remove(dye.id());
    app.update();
    assert!(!app.world().resource::<Surfaces>().0.contains_key(&dye.id()));
}
