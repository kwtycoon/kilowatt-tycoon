//! The production circuit stays outside the traffic grid. Only customers
//! entering the six marked lanes can use electricity or earn revenue.
use super::*;
use crate::live::{
    people::PlantDriver,
    traffic::{
        access::Inlets,
        quarry::{Action, Library},
    },
};
use kilowatt_tycoon::{
    components::VehicleType::{self, *},
    resources::{GameClock, GameSpeed},
    states::AppState,
};

mod material;
use crate::live::response::Dust;
const PERIOD: f32 = 24.;
const DIG: Vec3 = vec3(-9.21, 0., -30.258);
const LOADING_Z: f32 = -26.327;

#[derive(Component)]
pub(super) struct Shift {
    time: f32,
    pub(super) elapsed: f32,
    ready: bool,
}

#[derive(Component)]
struct Machine(VehicleType);

#[derive(Clone, Copy)]
struct Pose {
    transform: Transform,
    action: Action,
}

impl Pose {
    fn tool(self) -> Vec3 {
        self.transform.transform_point(self.action.tool_tip())
    }
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (advance, material::move_rock, service::work)
            .chain()
            .run_if(in_state(AppState::Playing)),
    );
}

pub(super) fn spawn(yard: &mut Yard) {
    let stone = material::Stone::new(yard.meshes, yard.materials, yard.server);
    yard.parent
        .spawn((
            Transform::IDENTITY,
            Visibility::Inherited,
            Dust::default(),
            Shift {
                time: 0.,
                elapsed: 0.,
                ready: false,
            },
        ))
        .with_children(|parent| material::spawn(&stone, parent));
}

#[allow(clippy::too_many_arguments)]
fn advance(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<GameClock>,
    build: Res<BuildState>,
    stock: Res<Library>,
    parts: Res<Inlets>,
    mut shift: Query<(Entity, &mut Shift, &mut Dust)>,
    mut plant: Query<(&Machine, &mut Action, &mut Transform)>,
    take: Option<Res<crate::live::dirtworks::film::Take>>,
) {
    let Ok((root, mut state, mut dust)) = shift.single_mut() else {
        return;
    };
    if !stock.ready() {
        return;
    }
    let speed = match clock.speed {
        GameSpeed::Paused if build.is_open => 0.,
        GameSpeed::Fast => 2.,
        _ => 1.,
    };
    state.elapsed = take.filter(|take| take.running()).map_or_else(
        || state.elapsed + time.delta_secs() * speed,
        |take| take.time,
    );
    state.time = state.elapsed.rem_euclid(PERIOD);
    let t = state.time;
    dust.clear();
    // Sample the position at release so a cloud hangs in the air behind
    // moving equipment and machinery leaving the frame.
    for (i, stack) in plant::STACKS.iter().enumerate() {
        let age = (t + i as f32 * 0.83).rem_euclid(1.5);
        dust.burst(*stack - Vec3::Y * 2.389, age, 1.681, 0.216, i as u32 + 3);
    }
    for i in 0..6 {
        let age = (t + i as f32 * 0.5).rem_euclid(3.);
        let past = (t - age).rem_euclid(PERIOD);
        let rig = if i % 2 == 0 { HaulTruck } else { WheelLoader };
        let machine = at(past, rig);
        let speed =
            ((at(past + 0.06, rig).action.travel - machine.action.travel).abs() * 3.61).min(1.);
        let hub = crate::live::traffic::quarry::hubs(rig)[1];
        let tyre = machine.transform.transform_point(hub.with_y(0.));
        dust.burst(tyre, age, 1.038, speed * 0.223, i + 23);
        let blade = at(past, Bulldozer).tool();
        if past < 11.7 {
            dust.burst(blade.with_y(0.), age, 1.178, 0.237, i + 38);
        }
    }
    for (key, kind, moment) in [
        (51, Excavator, 5.474),
        (67, HaulTruck, 13.643),
        (83, WheelLoader, 10.382),
    ] {
        let tip = at(moment, kind).tool();
        dust.burst(tip - Vec3::Y * 1.014, t - moment, 1.943, 0.357, key);
    }
    if !state.ready {
        state.ready = true;
        commands.entity(root).with_children(|parent| {
            for kind in VehicleType::QUARRY_FLEET {
                let pose = at(t, kind);
                parent
                    .spawn((
                        pose.transform,
                        pose.action,
                        Machine(kind),
                        PlantDriver(kind),
                        Visibility::Inherited,
                    ))
                    .with_children(|p| stock.spawn(p, &parts, kind, false));
            }
        });
    }
    for (kind, mut arm, mut location) in &mut plant {
        let pose = at(t, kind.0);
        arm.set_if_neq(pose.action);
        location.set_if_neq(pose.transform);
    }
}

fn ease(t: f32, lo: f32, hi: f32) -> f32 {
    let f = ((t - lo) / (hi - lo)).clamp(0., 1.);
    f * f * (3. - 2. * f)
}

fn at(seconds: f32, kind: VehicleType) -> Pose {
    let t = seconds.rem_euclid(PERIOD);
    let mut action = Action::new(kind);
    let mut at = Transform::IDENTITY;
    match kind {
        Excavator => {
            // Clear the side of the body before slewing. A second pass
            // into the face packs the bucket while the hauler is tipping.
            let loaded = ease(t, 0.42, 1.31) - ease(t, 5.28, 5.95);
            let pass = ease(t, 1.03, 3.74) - ease(t, 8.54, 11.26);
            let arc = ease(t, 1.98, 4.793) - ease(t, 6.42, 9.222);
            let tip = ease(t, 4.71, 5.79) - ease(t, 6.162, 7.453);
            let cut =
                ease(t, 0., 0.931) - ease(t, 2.9, 4.99) + ease(t, 13., 16.) - ease(t, 17., 20.);
            let idle = ease(t, 11.5, 14.) - ease(t, 18., 22.);
            action.lift = 0.036 + 0.808 * pass + idle * 0.215;
            action.reach = 0.127 + 0.557 * pass - cut * 0.196 + idle * 0.06;
            action.curl = -0.15 + 0.45 * cut - 0.867 * pass - tip * 1.055;
            action.slew = PI * arc + 0.632 * idle;
            action.loaded = loaded;
            at.rotation = Quat::from_rotation_y(-FRAC_PI_2);
            // Author from the turntable, not the front of the three-cell footprint.
            at.translation = DIG - at.rotation * Vec3::Z * 3.915;
        }
        HaulTruck => {
            let reverse = ease(t, 7.12, 11.182) - ease(t, 18.461, 23.643);
            let travel = reverse * 9.687;
            at.translation = vec3(plant::TIP.x, 0., LOADING_Z - travel);
            at.rotation = Quat::from_rotation_y(PI);
            action.travel = travel;
            action.lift = (ease(t, 11.711, 14.253) - ease(t, 15.52, 18.042)) * 0.824;
            // Subside inside the dumped bed before taking the next load.
            action.loaded = 0.083 + 0.917 * (ease(t, 5.451, 6.298) - ease(t, 12.78, 15.39));
        }
        WheelLoader => {
            // Back down a quarter circle from the face, straighten,
            // approach the feeder and leave on the same tyre tracks.
            let leave = ease(t, 1.496, 7.235) - ease(t, 15.633, 22.853);
            let feed = ease(t, 7.29, 9.013) - ease(t, 13.62, 15.66);
            let raise = ease(t, 3.48, 8.922) - ease(t, 13.78, 18.212);
            let crowd = ease(t, 0.282, 1.788) - ease(t, 4.452, 6.57);
            let empty = ease(t, 9.37, 11.081) - ease(t, 12.009, 13.497);
            let travel = 13.673 * leave;
            let angle = FRAC_PI_2 * (1. - leave);
            let radius = 13.673 / FRAC_PI_2;
            let rear = vec3(
                plant::FEED.x + radius * (1. - angle.cos()),
                0.,
                -28.6 - radius * angle.sin() - feed * 8.46,
            );
            at.rotation = Quat::from_rotation_y(-angle);
            at.translation = rear - at.rotation * Vec3::Z * 4.778;
            action.steer = 0.429 * (ease(leave, 0.012, 0.22) - ease(leave, 0.79, 0.993));
            action.travel = travel - feed * 8.46;
            action.loaded = ease(t, 0.189, 1.13) - ease(t, 10.019, 10.919);
            action.lift = -0.035 + 0.161 * crowd + 1.349 * raise;
            action.curl = 0.178 * crowd - 1.193 * raise - 0.537 * empty;
        }
        Bulldozer => {
            let push = ease(t, 0.15, 11.82) - ease(t, 13.618, 23.81);
            at.rotation = Quat::from_rotation_y(FRAC_PI_2);
            at.translation = vec3(12.76 - 29.715 * push, 0., 51.14);
            action.travel = -29.715 * push;
            action.lift = -0.034 + 0.197 * (ease(t, 11.338, 13.052) - ease(t, 22.352, 23.97));
        }
        _ => unreachable!(),
    }
    Pose {
        transform: at,
        action,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pit_cycle_has_no_reset_jump_or_traffic_crossing() {
        for kind in VehicleType::QUARRY_FLEET {
            let mut prior = at(0., kind);
            for frame in 1..=1440 {
                let pose = at(frame as f32 / 60., kind);
                let tool = pose.tool();
                assert!(
                    tool.is_finite() && tool.y >= -0.008,
                    "{kind:?} at {frame}: {tool:?}"
                );
                assert!(
                    tool.distance(prior.tool()) < 0.269,
                    "{kind:?} jumps at {frame}"
                );
                assert!(
                    (tool.z > 44. || tool.z < -24.) && pose.transform.translation.z.abs() > 24.
                );
                prior = pose;
            }
        }
    }

    #[test]
    fn payloads_line_up_over_their_receivers() {
        for t in [5.29, 5.64, 5.92] {
            let bed = at(t, HaulTruck)
                .transform
                .transform_point(vec3(0., 0., 4.455));
            let lip = at(t, Excavator).tool();
            assert!(
                lip.xz().distance(bed.xz()) < 1.468 && lip.y > 4.68,
                "{lip:?}"
            );
        }
        let lip = at(14., HaulTruck).tool();
        assert!(
            lip.xz().distance(plant::TIP.xz()) < 1.74 && lip.y > 1.1,
            "{lip:?}"
        );
        let bucket = at(10.2, WheelLoader).tool();
        assert!(
            bucket.xz().distance(plant::FEED.xz()) < 2.2 && bucket.y > 3.,
            "{bucket:?}"
        );
    }
}
