//! The mountain runs before opening, pauses with play, and belongs to
//! the active district. Trail racers are scenery. Customers using the two
//! gates in the plaza are simulated by the normal driver systems.
use super::*;
use crate::live::frostpeak::takeoff::{Cue, Take};
use crate::live::{
    people::Worker,
    response::Dust,
    traffic::{Fork, access::Inlets, quarry::Run, sled},
};
use kilowatt_tycoon::{
    resources::{GameClock, GameSpeed},
    states::AppState,
};
mod cable;
mod gondola;
mod guests;
mod promenade;
pub(in crate::live::terrain::frostpeak) use cable::lift_x;

#[derive(Component, Default)]
struct Shift {
    time: f32,
    ready: bool,
}

#[derive(Component)]
enum Activity {
    Chair(usize),
    Cabin(usize),
    Guests(usize),
    Ski(usize),
    Lap(usize),
    Stroll(usize),
    Skis(usize),
}

impl Activity {
    fn pose(&self, time: f32) -> Transform {
        match *self {
            Self::Chair(i) | Self::Guests(i) => cable::chair(i, time),
            Self::Cabin(i) => gondola::pose(i, time),
            Self::Ski(i) => guests::descent(i, time),
            Self::Lap(i) => lap(i, time).0,
            Self::Stroll(i) => promenade::stroll(i, time).0,
            Self::Skis(i) => promenade::skis(i, time),
        }
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (advance, controls)
            .chain()
            .after(Cue)
            .run_if(in_state(AppState::Playing)),
    );
}

pub(super) fn build(set: &mut Resort, b: &mut Block) {
    cable::build(b);
    gondola::build(b);
    let jacket = set.materials.add(StandardMaterial {
        perceptual_roughness: 0.76,
        ..default()
    });
    let mut add = |mesh: Batch, activities: Vec<Activity>| {
        let shape = set.meshes.add(mesh.0.unwrap());
        for activity in activities {
            set.parent.spawn((
                Mesh3d(shape.clone()),
                MeshMaterial3d(jacket.clone()),
                activity.pose(0.),
                activity,
            ));
        }
    };
    add(
        cable::seat(),
        (0..cable::CHAIRS).map(Activity::Chair).collect(),
    );
    for variant in 0..3 {
        add(
            gondola::car(variant),
            (variant..gondola::COUNT)
                .step_by(3)
                .map(Activity::Cabin)
                .collect(),
        );
    }
    // Skiers board at the lower terminal, then unload at the summit.
    let mut riders = guests::passenger(0);
    for i in 1..3 {
        riders.merge(&guests::passenger(i)).unwrap();
    }
    add(
        Batch(Some(riders)),
        (0..cable::CHAIRS).map(Activity::Guests).collect(),
    );
    for i in 0..6 {
        add(
            guests::skier(i),
            (0..3).map(|j| Activity::Ski(j * 6 + i)).collect(),
        );
    }
    set.parent.spawn((
        Shift::default(),
        Dust::default(),
        Visibility::Inherited,
        Transform::IDENTITY,
    ));
}

pub(in crate::live) fn racer(i: usize, t: f32) -> Transform {
    lap(i, t).0
}

fn lap_coordinates(i: usize, t: f32) -> (f32, f32) {
    let (phase, lane) = [(0.013, 1.14), (-0.048, -1.14), (0.43, -0.78), (0.647, 0.62)][i];
    (phase + t / trail::PERIOD, lane)
}

fn lap(i: usize, t: f32) -> (Transform, f32) {
    let (u, lane) = lap_coordinates(i, t);
    trail::ride(u, lane)
}

#[allow(clippy::type_complexity)]
fn controls(
    shift: Query<&Shift>,
    mounts: Query<&Activity>,
    mut controls: Query<
        (&ChildOf, &mut Transform, Option<&Run>, Option<&mut Worker>),
        Or<(With<Worker>, With<Run>, With<Fork>)>,
    >,
) {
    let Ok(state) = shift.single() else { return };
    let t = state.time;
    let motions: [_; 4] = std::array::from_fn(|i| {
        let (u, lane) = lap_coordinates(i, t);
        trail::steering(u, lane)
    });
    for (parent, mut at, belt, rider) in &mut controls {
        let Ok(&Activity::Lap(index)) = mounts.get(parent.parent()) else {
            continue;
        };
        let (turn, distance, lift) = motions[index];
        if let Some(mut rider) = rider {
            rider.time = t;
            rider.sled = Some((turn, lift));
        } else if let Some(belt) = belt {
            *at = belt.roll(-distance, 0.);
        } else {
            at.rotation = Quat::from_rotation_y(turn);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn advance(
    mut commands: Commands,
    take: Option<Res<Take>>,
    time: Res<Time>,
    clock: Res<GameClock>,
    build: Res<BuildState>,
    mut shift: Query<(Entity, &mut Shift, &mut Dust)>,
    mut guests: Query<(
        &Activity,
        &mut Transform,
        &mut Visibility,
        Option<&mut Worker>,
    )>,
    mut stock: ResMut<sled::Library>,
    parts: Res<Inlets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Ok((root, mut state, mut dust)) = shift.single_mut() else {
        return;
    };
    let factor = match clock.speed {
        GameSpeed::Paused if build.is_open => 0.,
        GameSpeed::Fast => 2.,
        _ => 1.,
    };
    if let Some(take) = take {
        state.time = crate::live::frostpeak::takeoff::mountain_time(take.time);
    } else {
        state.time += time.delta_secs() * factor;
    }
    let t = state.time;
    if !state.ready {
        state.ready = true;
        commands.entity(root).with_children(|parent| {
            promenade::build(parent, &mut stock, &mut meshes, &parts);
            for i in 0..4 {
                let act = Activity::Lap(i);
                let rider = Worker::rider([2, 0, 3, 1][i], t);
                parent
                    .spawn((act.pose(t), act, Visibility::Inherited))
                    .with_children(|mount| {
                        stock.spawn(&mut meshes, &parts, mount, i);
                        mount.spawn((
                            rider,
                            Transform::from_rotation(Quat::from_rotation_y(PI)),
                            Visibility::Inherited,
                        ));
                    });
            }
        });
    }
    for (act, mut pos, mut visible, person) in &mut guests {
        if let (Activity::Stroll(i), Some(mut worker)) = (act, person) {
            *pos = promenade::stride(*i, t, &mut worker);
            continue;
        }
        if let Activity::Guests(i) = act {
            *visible = if cable::ascending(*i, t) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
        *pos = act.pose(t);
    }
    dust.clear();
    for (i, p) in lodge::TUBS.into_iter().chain(lodge::FLUES).enumerate() {
        dust.vapour(p, t, i as u32, i >= 2);
    }
    // Reconstruct the trail from the contact patch at ejection. Neither
    // the ski tips nor the airborne section of a lap produce any spray.
    for i in 0..4 {
        dust.powder(t, i as u32, |past| {
            let (phase, side) = lap_coordinates(i, past);
            trail::line(phase, side)
        });
    }
}
