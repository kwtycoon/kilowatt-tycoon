//! A local seven-bone lower body for each of the three shop sculptures.
//! Build only on first field appearance. Original GLB buffers are retained
//! for portraits, guests and the pause screen. No vertices change on the CPU
//! during animation.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    ecs::system::SystemParam,
    mesh::{
        VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
};
use body::{ease, elbow};
use std::collections::{HashMap, hash_map::Entry};

#[derive(Clone, Copy)]
enum Part {
    Base(CharacterKind),
    Coat(Vec3),
    Sleeve { joint: Vec3, axis: Vec3 },
}

impl Part {
    fn bind(self, n: usize) -> Vec<Mat4> {
        let mut out = vec![Mat4::IDENTITY; n];
        // The coat is authored relative to the chest, while the hip and
        // thigh joints consume vertices in the lower body's coordinates.
        if let Self::Coat(at) = self {
            out[1..].fill(Mat4::from_translation(at));
        }
        out
    }

    fn weights(self, p: Vec3, top: f32) -> ([u16; 4], [f32; 4]) {
        let side = u16::from(p.x > 0.);
        match self {
            Self::Base(kind) => {
                // Blend through the cloth at the hip and knee. Ant's high
                // boot cuffs and crossed laces move with the sole.
                let [hip, knee, ankle] = match kind {
                    Ant => [(0.730, 0.887), (0.393, 0.560), (0.184, 0.265)],
                    Raccoon => [(0.678, 0.899), (0.408, 0.588), (0.13, 0.217)],
                    Mallard => [(0.691, 0.889), (0.389, 0.578), (0.091, 0.178)],
                };
                let ramp = |(low, high)| ease((p.y - low) / (high - low));
                let center = ease((p.y - 0.737) / 0.080) * (1. - ease((p.x.abs() - 0.031) / 0.061));
                let pelvis = ramp(hip).max(center);
                let calf = ramp(knee);
                let boot = if top < 0.2 { 1. } else { 1. - ramp(ankle) };
                let leg = 1 + 3 * side;
                (
                    [0, leg, leg + 1, leg + 2],
                    [pelvis, (1. - pelvis) * calf, 1. - calf - boot, boot],
                )
            }
            Self::Coat(at) => {
                // Bias each split hem toward the corresponding leg and
                // let the center placket bridge both halves at the waist.
                let q = at + p;
                let skirt = 1. - ease((q.y - 0.779) / 0.231);
                let split = ease((q.x + 0.089) / 0.178);
                let leg = skirt * (1. - ease((q.y - 0.657) / 0.177));
                (
                    [0, 1, 2, 3],
                    [1. - skirt, skirt - leg, leg * (1. - split), leg * split],
                )
            }
            Self::Sleeve { joint, axis } => {
                let lower = ease(0.5 + (p - joint).dot(axis) / 0.147);
                ([0, 1, 0, 0], [1. - lower, lower, 0., 0.])
            }
        }
    }

    fn apply(self, source: &Mesh) -> Option<Mesh> {
        let vertices = source.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?;
        let top = vertices
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max);
        if let Self::Coat(at) = self
            && vertices.iter().all(|p| p[1] + at.y >= 1.01)
        {
            return None;
        }
        let (indices, weights): (Vec<_>, Vec<_>) = vertices
            .iter()
            .map(|&p| self.weights(Vec3::from_array(p), top))
            .unzip();
        let mut mesh = source.clone();
        mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(indices),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_WEIGHT,
            VertexAttributeValues::Float32x4(weights),
        );
        Some(mesh)
    }
}

#[derive(SystemParam)]
pub(super) struct Binder<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    names: Query<'w, 's, &'static Name>,
    positions: Query<'w, 's, &'static Transform>,
    surfaces: Query<'w, 's, &'static Mesh3d>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    images: ResMut<'w, Assets<Image>>,
    matrices: ResMut<'w, Assets<SkinnedMeshInverseBindposes>>,
    derived: Local<'s, HashMap<AssetId<Mesh>, Option<Handle<Mesh>>>>,
}

impl Binder<'_, '_> {
    fn child(&self, p: Entity, name: &str) -> Option<Entity> {
        self.children
            .get(p)
            .ok()?
            .iter()
            .find(|&e| self.names.get(e).is_ok_and(|n| n.as_str() == name))
    }
    fn skin(&mut self, commands: &mut Commands, part: Part, root: Entity, joints: &[Entity]) {
        let skin = SkinnedMesh {
            inverse_bindposes: self
                .matrices
                .add(SkinnedMeshInverseBindposes::from(part.bind(joints.len()))),
            joints: joints.to_vec(),
        };
        for e in self.children.get(root).unwrap().iter() {
            let Ok(surface) = self.surfaces.get(e) else {
                continue;
            };
            let source = surface.0.id();
            let prepared = match self.derived.entry(source) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    let Some(original) = self.meshes.get(source) else {
                        continue;
                    };
                    entry.insert(part.apply(original).map(|mesh| self.meshes.add(mesh)))
                }
            };
            if let Some(mesh) = prepared {
                commands
                    .entity(e)
                    .insert((Mesh3d(mesh.clone()), skin.clone(), NoFrustumCulling));
            }
        }
    }
}

pub(super) fn bind(
    mut commands: Commands,
    mut library: Binder,
    hosts: Query<(Entity, &Host, &Transform), Without<Rig>>,
    grounding: Res<Grounding>,
    rehearsal: Option<Res<crate::live::frostpeak::takeoff::Take>>,
    models: Models,
) {
    for (entity, host, world) in &hosts {
        if !models.service_ready() {
            continue;
        }
        let Some(base) = library.child(entity, "Base") else {
            continue;
        };
        let chest = library.child(base, "Chest").unwrap();
        let head = library.child(chest, "Head").unwrap();
        let arms = ["ArmR", "ArmL"].map(|name| library.child(chest, name).unwrap());
        let [right, left] = arms;
        let wrist = |arm, name| {
            library
                .child(arm, name)
                .map(|id| (id, library.positions.get(id).unwrap().translation))
        };
        let wrists = [wrist(right, "WristR"), wrist(left, "WristL")];
        let mut bone = |parent: Entity| commands.spawn((Transform::IDENTITY, ChildOf(parent))).id();
        let bones = [
            [bone(entity), bone(entity), bone(entity)],
            [bone(entity), bone(entity), bone(entity)],
        ];
        let forearm = wrists[0].map(|_| bone(right));
        let mut palette = vec![base];
        palette.extend(bones.into_iter().flatten());
        library.skin(&mut commands, Part::Base(host.kind), base, &palette);
        if host.kind != Ant {
            let waist = library.positions.get(chest).unwrap().translation;
            library.skin(
                &mut commands,
                Part::Coat(waist),
                chest,
                &[chest, base, bones[0][0], bones[1][0]],
            );
        }
        if let (Some(forearm), Some((_, hand))) = (forearm, wrists[0]) {
            let joint = elbow(host.kind);
            let axis = (joint.normalize() + (hand - joint).normalize()).normalize();
            library.skin(
                &mut commands,
                Part::Sleeve { joint, axis },
                right,
                &[right, forearm],
            );
        }
        if host.kind == Mallard
            && let Some(take) = &rehearsal
        {
            let joint = frostpeak::LEFT;
            let forearm = commands.spawn((Transform::IDENTITY, ChildOf(left))).id();
            let rest = wrists[1].unwrap().1;
            let axis = (joint.normalize() + (rest - joint).normalize()).normalize();
            library.skin(
                &mut commands,
                Part::Sleeve { joint, axis },
                left,
                &[left, forearm],
            );
            let winter = frostpeak::dress(
                &mut commands,
                entity,
                head,
                chest,
                forearm,
                &mut library.meshes,
                &mut library.materials,
                &mut library.images,
                take.crest.clone(),
            );
            commands.entity(entity).insert(winter);
        }
        let shadows = library
            .children
            .get(entity)
            .unwrap()
            .iter()
            .filter_map(|e| {
                let mesh = library.surfaces.get(e).ok()?;
                (mesh.0 == grounding.plane).then(|| (e, *library.positions.get(e).unwrap()))
            })
            .collect();
        let scanner = if let (Mallard, Some((hand, _))) = (host.kind, wrists[0]) {
            // The glove primitive alone crosses behind the wrist origin.
            // Keep every finger while exchanging the props in its grip.
            let cup = library
                .children
                .get(hand)
                .unwrap()
                .iter()
                .filter(|&e| {
                    let Ok(mesh) = library.surfaces.get(e) else {
                        return false;
                    };
                    library
                        .meshes
                        .get(&mesh.0)
                        .and_then(|m| m.attribute(Mesh::ATTRIBUTE_POSITION))
                        .and_then(VertexAttributeValues::as_float3)
                        .is_some_and(|v| v.iter().all(|p| p[2] > 0.04))
                })
                .collect();
            let scanner = scanner::spawn(
                &mut commands,
                hand,
                &mut library.meshes,
                &mut library.materials,
            );
            Some((scanner, cup))
        } else {
            None
        };
        let service = release::Glove::new(&mut commands, &models, entity, host.kind);
        commands.entity(entity).insert(Rig {
            service,
            base,
            chest,
            head,
            arms,
            wrists,
            forearm,
            tail: library.child(base, "Tail"),
            bones,
            shadows,
            scanner,
            frozen: Vec::new(),
            cycle: body::Cycle::new(world.translation),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weights_are_convex_and_keep_each_boot_on_its_own_sole() {
        for kind in [Ant, Mallard, Raccoon] {
            let base = Part::Base(kind);
            for x in [-0.25, -0.07, 0., 0.083, 0.219] {
                for i in 0..=300 {
                    let p = vec3(x, i as f32 * 0.004, 0.05);
                    let coat = Part::Coat(Vec3::Y * 0.96);
                    let sleeve = Part::Sleeve {
                        joint: vec3(0.1, -0.23, 0.),
                        axis: Vec3::NEG_Y,
                    };
                    for (part, local) in [
                        (base, p),
                        (coat, p - Vec3::Y * 0.96),
                        (sleeve, p - Vec3::Y * 0.6),
                    ] {
                        let (_, w) = part.weights(local, 1.04);
                        assert!(w.iter().all(|v| (0.0..=1.0).contains(v)));
                        assert!((w.iter().sum::<f32>() - 1.).abs() < 1e-5);
                    }
                }
            }
            for (i, boot) in body::legs(kind).into_iter().enumerate() {
                let (indices, w) = base.weights(boot.sole, 1.);
                assert_eq!(indices[3], if i == 0 { 3 } else { 6 });
                assert_eq!(w, [0., 0., 0., 1.]);
            }
        }
    }
}
