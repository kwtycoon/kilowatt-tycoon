use super::*;
use crate::live::people::{Contact, FOREMAN, Headgear, Worker};

#[derive(Component, Clone, Copy)]
pub enum Mark {
    Waiting,
    Dispatcher,
}

pub(super) fn cast(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) {
    for stage in [Mark::Waiting, Mark::Dispatcher] {
        let mut person = Worker::new(
            if matches!(stage, Mark::Waiting) {
                FOREMAN
            } else {
                dispatcher::LOOK
            },
            0.,
        );
        person.floor = Some(0.);
        root.spawn((stage, person, Transform::IDENTITY, Visibility::Hidden))
            .with_children(|p| {
                match stage {
                    Mark::Waiting => props::roll_of_paper(p, meshes, materials, server),
                    Mark::Dispatcher => {
                        let mut cup = Block::default();
                        props::cup(&mut cup, Vec3::ZERO);
                        p.spawn((
                            props::Carry::Coffee,
                            Transform::IDENTITY,
                            Visibility::Inherited,
                        ))
                        .with_children(|q| bake(cup, q, meshes, materials, server));
                    }
                }
                if !matches!(stage, Mark::Waiting) {
                    p.spawn((Headgear, Visibility::Inherited, Transform::IDENTITY))
                        .with_children(|p| bake(headset(), p, meshes, materials, server));
                }
            });
    }
}

fn headset() -> Block {
    let mut b = Block::default();
    let f = &mut b.fixtures;
    for s in SIDES {
        let ear = vec3(s * 0.079, 0.049, -0.033);
        f.rod(
            ear - Vec3::X * s * 0.017,
            ear + Vec3::X * s * 0.036,
            0.058,
            INK,
        );
        f.rod(
            ear + Vec3::X * s * 0.036,
            ear + Vec3::X * s * 0.041,
            0.047,
            TIN,
        );
        f.rod(
            ear + Vec3::X * s * 0.041,
            ear + Vec3::X * s * 0.044,
            0.033,
            INK,
        );
    }
    let band = |a: f32| vec3(0.099 * a.cos(), 0.049 + 0.131 * a.sin(), -0.034);
    for i in 0..18 {
        f.rod(
            band(i as f32 * PI / 18.),
            band((i + 1) as f32 * PI / 18.),
            0.012,
            STEEL,
        );
    }
    f.rod(
        vec3(-0.104, 0.049, -0.033),
        vec3(-0.062, -0.003, 0.083),
        0.008,
        STEEL,
    );
    f.rod(
        vec3(-0.062, -0.003, 0.083),
        vec3(-0.021, 0.003, 0.107),
        0.012,
        INK,
    );
    b
}

impl Mark {
    fn sample(self, t: f32) -> Option<(Transform, Worker)> {
        match self {
            Self::Waiting if t < WALK => {
                // Never freeze the skeleton on a mid-stride frame. The
                // foreman shortens two steps then walks on, looking back.
                let dt = t - CONTACT;
                let walked = (dt + 5.874).max(0.) * 1.168 - 0.612 * runout(dt, -0.178, 0.536)
                    + 0.59 * runout(dt, 1.58, 0.964);
                let surprise = ramp(dt, -0.061, 0.307);
                let rock = ramp(dt, 0.187, 0.668) - ramp(dt, 0.69, 1.146);
                let dodge = ramp(dt, 0.11, 1.247);
                let inspect = ramp(dt, 0.515, 0.917) - ramp(dt, 1.041, 1.402);
                let answer = ramp(dt, 0.936, 1.418) - ramp(dt, 2.238, 2.79);
                let called = ramp(t, 6.464, 7.14) - ramp(t, 7.824, CONTACT + 0.138);
                let mut person = Worker::new(FOREMAN, t);
                person.metres = Some(walked + 0.43);
                person.floor = Some(0.);
                person.gaze = vec2(
                    0.536 * called - 0.811 * surprise + 0.904 * inspect + 1.474 * answer,
                    0.148 * surprise - 0.292 * rock + 0.359 * inspect - 0.168 * answer
                        + 0.013 * (t * 7.).sin(),
                );
                let roll = props::roll(t);
                let grip = roll.transform_point(vec3(0.085, 0., -0.017));
                person.hands[0] = Some(Contact {
                    at: grip,
                    along: roll.rotation * Vec3::Z,
                    inside: roll.rotation * Vec3::NEG_X,
                    grip: 1.01,
                });
                let gesture = rock * 0.91 + inspect * 0.42;
                person.hands[1] = Some(Contact {
                    at: vec3(
                        -0.27 - gesture * 0.151,
                        0.894 + gesture * 0.343,
                        0.118
                            + gesture * 0.177
                            + (1. - 0.56 * surprise) * 0.172 * (walked * 4.662).cos(),
                    ),
                    along: vec3(-0.05, -0.89 + gesture * 0.752, 0.521),
                    inside: vec3(0.842, gesture * 0.381, 0.238),
                    grip: 0.327 - 0.27 * gesture,
                });
                let pos = vec3(5.783 - walked, 0., -6.496 - 0.088 * walked + 0.238 * dodge);
                let yaw = -1.659
                    + 0.277 * (ramp(dt, 0.013, 0.528) - ramp(dt, 0.817, 1.4))
                    + 0.085 * answer;
                Some((
                    Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(yaw)),
                    person,
                ))
            }
            Self::Dispatcher if t < CHARGE => Some(dispatcher::sample(t)),
            _ => None,
        }
    }
}

pub(in crate::live::dirtworks::film) fn animate(
    take: Res<Take>,
    mut stage: Query<(&Mark, &mut Worker, &mut Transform, &mut Visibility)>,
) {
    for (&mark, mut cast, mut pose, mut show) in &mut stage {
        if let Some((at, person)) = mark.sample(take.time) {
            show.set_if_neq(Visibility::Inherited);
            pose.set_if_neq(at);
            cast.set_if_neq(person);
        } else {
            show.set_if_neq(Visibility::Hidden);
        }
    }
}

#[cfg(test)]
#[test]
fn pat_looks_up_to_answer_without_losing_his_stride() {
    let sample = |t| Mark::Waiting.sample(t).unwrap();
    // Check every quarter frame from the call to the walking shot.
    let call = 184 * 4;
    let mut previous = sample(call as f32 / 120.).0;
    for i in call + 1..(WALK * 120.) as usize {
        let t = i as f32 / 120.;
        let (at, worker) = sample(t);
        let step = previous.translation.x - at.translation.x;
        assert!((0.004..0.011).contains(&step), "stride at {t}");
        let roll = props::roll(t).transform_point(vec3(0.085, 0., -0.017));
        assert!(worker.hands[0].unwrap().at.distance(roll) < 0.001);
        previous = at;
    }
    let (at, pat) = sample(9.84);
    let glance = at.rotation * Quat::from_rotation_y(pat.gaze.x) * Vec3::Z;
    let toward = (host(9.84).0.translation - at.translation).normalize();
    assert!(glance.dot(toward) > 0.98);
    assert!(sample(9.184).1.gaze.y > pat.gaze.y + 0.28);
}
