//! Rehearsal only. Block the existing host, then layer eye contact and a
//! restrained gesture on the ordinary walk. Both gloves use service IK.
use super::*;
use crate::live::dirtworks::film::{CHARGE, Take, WALK, ramp};
use crate::live::operators::{AntMouth, Antenna, Eyelids, blink_weights};
use bevy::mesh::morph::MeshMorphWeights;

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        mark.after(super::super::orders::advance)
            .before(perform)
            .run_if(resource_exists::<Take>),
    )
    .add_systems(
        PostUpdate,
        (gesture, expression)
            .chain()
            .after(perform)
            .before(TransformSystems::Propagate)
            .run_if(resource_exists::<Take>),
    )
    .add_systems(
        PostUpdate,
        clear_expression.run_if(resource_removed::<Take>),
    );
}

fn mark(
    take: Res<Take>,
    mut actors: Query<(&mut Transform, &mut Action, &mut Visibility), With<Host>>,
) {
    if !take.running() {
        return;
    }
    let (at, walk) = take.mark();
    for (mut pose, mut act, mut show) in &mut actors {
        *pose = at;
        *act = if walk { Action::Walk } else { Action::Idle };
        *show = Visibility::Inherited;
    }
}

// Solve the reach in perform so the hips, shoulder joints and both wrists
// follow the same constraints as a live plug release.
pub(super) fn grip(take: &Take, root: Transform) -> Option<release::Stroke> {
    let hand = take.handoff()?;
    Some(release::Stroke::hold(
        Ant,
        root,
        &hand,
        1. - ramp(take.time, 28.531, 29.415),
        hand.latch,
    ))
}

fn gesture(
    take: Res<Take>,
    actors: Query<(&Host, &Rig)>,
    mut joints: Joints,
    mut show: Query<&mut Visibility>,
) {
    if !take.running() {
        return;
    }
    let Ok((host, rig)) = actors.single() else {
        return;
    };
    if host.kind != Ant {
        return;
    }
    let t = take.time;
    let beat = |start, peak, end| ramp(t, start, peak) - ramp(t, peak, end);
    let stress = beat(0.394, 0.716, 1.085)
        + -beat(2.414, 2.935, 3.48)
        + beat(4.398, 4.778, 5.283)
        + beat(12.441, 12.659, 13.096)
        + beat(17.619, 18.094, 18.791)
        + beat(24.928, 25.179, 25.54);
    let calling = ramp(t, 5.72, 6.637) - ramp(t, 9.965, 10.704);
    let nod = beat(10.408, 10.641, 10.934);
    let pitch = 0.013 * (t * 3.76).sin() + 0.071 * stress + 0.094 * nod - 0.024 * calling;
    let walk = ramp(t, WALK, 11.686) - ramp(t, 16.947, 17.8);
    let brush = ramp(t, 25.117, 25.553) - ramp(t, 25.859, 26.349);
    let glance = ramp(t, 28.497, 29.129);
    // Turn toward Pat across the yard, then back to the lens. Share the
    // three-quarter turn while the feet stay aligned with the walkway.
    let (metres, w) = take.walk();
    let step = -(std::f32::consts::TAU * (0.17 + metres / 1.245)).sin() * w;
    let torso = -0.373 * walk + 0.047 * step + 0.034 * brush + 0.671 * calling;
    let chest = Quat::from_euler(
        EulerRot::YXZ,
        torso,
        0.009 * (t * 2.041).cos(),
        -0.013 * brush,
    );
    let head = if t < CHARGE {
        joints.get_mut(rig.chest).unwrap().rotation = chest;
        let look = ramp(t, 5.683, 6.433) - ramp(t, 10.066, 10.606);
        let yaw = (take.eyeline().lerp(2.063, look) - torso).clamp(-1.172, 1.172);
        Quat::from_euler(EulerRot::YXZ, yaw, pitch + 0.047 * brush, 0.029 * brush)
    } else {
        Quat::from_euler(
            EulerRot::YXZ,
            -0.143 - 1.341 * glance,
            0.286 - 0.303 * glance,
            0.,
        )
    };
    joints.get_mut(rig.head).unwrap().rotation = head;
    if t < CHARGE {
        rig.equip(&mut show, true, false);
        let explain = beat(2.129, 2.963, 3.836) * 0.919
            + beat(4.483, 4.931, 5.836) * 0.34
            + beat(17.574, 18.227, 19.284) * 0.984
            + beat(21.09, 21.815, 22.817) * 0.417;
        rig.present(&mut joints, step, brush, ramp(t, 25.52, 25.846), explain);
    }
}

// All close-up motion is a function of the same shutter time. Scrubbing
// backwards or rendering several subframes cannot advance the character
// by an extra blink. Only the live host owns the dialogue.
fn expression(
    take: Res<Take>,
    actor: Query<(&Host, &Rig)>,
    children: Query<&Children>,
    mut morphs: Query<(&mut MeshMorphWeights, Has<AntMouth>, Has<Eyelids>)>,
    mut antennae: Query<(&Antenna, &mut Transform)>,
) {
    if !take.running() {
        return;
    }
    let Ok((host, rig)) = actor.single() else {
        return;
    };
    if host.kind != Ant {
        return;
    }
    let t = take.time;
    let mouth = crate::live::dirtworks::film::speak(t);
    let lids = blink_weights(t + 0.409);
    let walk = take.walk().1;
    let settle = |start: f32| {
        let dt = (t - start).max(0.);
        (dt * 16.2).sin() * (-3.45 * dt).exp()
    };
    for id in children.iter_descendants(rig.head) {
        if let Ok((mut weights, jaw, lashes)) = morphs.get_mut(id) {
            let target = if jaw {
                mouth
            } else if lashes {
                lids
            } else {
                continue;
            };
            if weights.weights() != target {
                weights.weights_mut().copy_from_slice(&target);
            }
        }
        if let Ok((antenna, mut local)) = antennae.get_mut(id) {
            let s = antenna.side;
            let trail = 0.088 * settle(25.678)
                + 0.126 * settle(29.262)
                + 0.036 * settle(3.026)
                + 0.081 * settle(6.541)
                + 0.065 * settle(10.638);
            let flex =
                0.043 * (2.826 * t + 0.67 * s).sin() + 0.071 * walk * (t * 13.012 + 0.4 * s).sin();
            local.rotation = Quat::from_euler(
                EulerRot::YXZ,
                0.044 * s * (t * 1.55 - 1.3 * s).sin() + trail,
                flex + trail,
                0.039 * (t * 3.32 + 1.093 * s).sin() - 0.338 * trail * s,
            );
        }
    }
}

fn clear_expression(mut jaws: Query<&mut MeshMorphWeights, With<AntMouth>>) {
    for mut jaw in &mut jaws {
        jaw.weights_mut().fill(0.);
    }
}
