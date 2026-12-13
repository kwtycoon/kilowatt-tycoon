//! Optional host-provided pedestrians and the network's field technician.
//! Vehicle occupants are rendered by the normal people::sync system.
use super::{Role, hands, rig};
use bevy::prelude::*;
use kilowatt_tycoon::{network::Displayed, resources::MultiSiteManager};
use std::collections::BTreeMap;

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        draw.after(crate::live::sync_camera)
            .before(TransformSystems::Propagate),
    );
}

#[derive(Component, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Walker(Option<String>, u8);

fn draw(
    mut commands: Commands,
    library: rig::Library,
    display: Option<Res<Displayed>>,
    scene: Res<super::Scene>,
    sites: Res<MultiSiteManager>,
    roots: Query<(Entity, &Walker, &Body)>,
    mut joints: Query<&mut Transform>,
) {
    let mut poses = BTreeMap::new();
    if let Some(display) = display
        && scene.active
        && let Some(site) = sites.active_site()
    {
        let at = |p| Transform::from_translation(scene.map(site.world_offset() + p));
        for (id, person) in &display.0.people {
            if person.look <= super::FITTER {
                let pose = at(person.position).with_rotation(Quat::from_rotation_y(person.heading));
                poses.insert(Walker(Some(id.clone()), person.look), (pose, person.metres));
            }
        }
        if let Some(p) = display.0.technician.position {
            poses.insert(Walker(None, super::FITTER), (at(p), 0.));
        }
    }
    let pose = |commands: &mut Commands,
                joints: &mut Query<&mut Transform>,
                root,
                look,
                skin: &rig::Skin,
                base,
                metres| {
        let mut bones = rig::pedestrian(look, skin, metres);
        hands::articulate(&mut bones, &skin.bind, base, None, None);
        for (&joint, bone) in skin.joints.iter().zip(bones) {
            if let Ok(mut current) = joints.get_mut(joint) {
                *current = bone;
            } else {
                commands.entity(joint).insert((ChildOf(root), bone));
            }
        }
    };
    for (root, walker, body) in &roots {
        if let Some((base, metres)) = poses.remove(walker) {
            if let Ok(mut t) = joints.get_mut(root) {
                *t = base;
            }
            pose(
                &mut commands,
                &mut joints,
                root,
                walker.1,
                &body.0,
                base,
                metres,
            );
        } else {
            commands.entity(root).despawn();
        }
    }
    for (walker, (base, metres)) in poses {
        if let Some(skin) = library.spawn(&mut commands, Role::Customer(walker.1)) {
            let root = commands.spawn((base, Visibility::Inherited)).id();
            pose(
                &mut commands,
                &mut joints,
                root,
                walker.1,
                &skin,
                base,
                metres,
            );
            commands.entity(skin.body).insert(ChildOf(root));
            commands.entity(root).insert((walker, Body(skin)));
        }
    }
}

#[derive(Component)]
struct Body(rig::Skin);
