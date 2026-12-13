//! Moving equipment and staged traffic use the same seated skin and grips as arriving traffic.
//! Bone transforms are relative to the seat so a slew carries the whole
//! operator. Parenting to the machine handles cleanup on a site switch.
use super::*;
mod work;
use crate::live::traffic::quarry::Action;
pub(in crate::live) use work::{Contact, Headgear, Worker};

#[derive(Component)]
pub(in crate::live) struct PlantDriver(pub VehicleType);

#[derive(Component)]
struct Occupied;

#[derive(Component)]
struct Cushion;

pub(super) fn install(app: &mut App) {
    work::install(app);
    app.add_systems(Update, seat)
        .add_systems(PostUpdate, turn.before(TransformSystems::Propagate));
}

fn seat(
    mut commands: Commands,
    wardrobe: rig::Library,
    machines: Query<(Entity, &PlantDriver, Option<&Action>), Without<Occupied>>,
) {
    for (machine, driver, pose) in &machines {
        let kind = driver.0;
        let look = match kind {
            VehicleType::Suv => 4,
            VehicleType::Excavator => cast::FITTER,
            VehicleType::HaulTruck | VehicleType::Bulldozer => cast::FOREMAN,
            _ => 12,
        };
        let role = Role::Cabin(look);
        let Some((t, seat)) = cabin::driver(kind, machine, Transform::IDENTITY, look) else {
            continue;
        };
        let Some(skin) = wardrobe.spawn(&mut commands, role) else {
            continue;
        };
        let mut person = Motion::new(Vec3::ZERO, 0.);
        person.cabin = Some(seat);
        let mut solved = person.solve(role, &skin.bind);
        hands::articulate(
            &mut solved.joints,
            &skin.bind,
            t,
            None,
            Some(hands::Held::Steering(1.)),
        );
        let pedestal = commands
            .spawn((
                ChildOf(machine),
                pose.map_or(Transform::IDENTITY, |action| action.house()),
                Visibility::Inherited,
                Cushion,
            ))
            .id();
        let root = commands
            .spawn((ChildOf(pedestal), t, Visibility::Inherited))
            .id();
        commands.entity(skin.body).insert(ChildOf(root));
        for (joint, bone) in skin.joints.into_iter().zip(solved.joints) {
            commands.entity(joint).insert((ChildOf(root), bone));
        }
        commands.entity(machine).insert(Occupied);
    }
}

fn turn(
    work: Query<&Action, Changed<Action>>,
    mut seats: Query<(&ChildOf, &mut Transform), With<Cushion>>,
) {
    for (parent, mut t) in &mut seats {
        if let Ok(a) = work.get(parent.parent()) {
            t.set_if_neq(a.house());
        }
    }
}
