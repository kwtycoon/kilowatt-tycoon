//! Shot list. The performance, machinery, lighting and subframe capture
//! all evaluate these same edit marks, including on a backwards seek.
use super::*;
use blocking::{TRAILER, WC, drag};

mod approach;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shot {
    Presenter,
    Wheel,
    Roll,
    Deadpan,
    Walk,
    Window,
    Aside,
    Blade,
    Exit,
    Collapse,
    Clerk,
    Paper,
    Socket,
    Lead,
}

impl Shot {
    fn at(t: f32) -> Self {
        use Shot::*;
        match (t * 30.).floor() as u32 {
            0..=231 => Presenter,
            232..=269 => Wheel,
            270..=309 => Roll,
            310..=329 => Deadpan,
            330..=460 => Walk,
            461..=512 => Window,
            513..=574 => Aside,
            575..=597 => Blade,
            598..=700 => Exit,
            701..=722 => Collapse,
            723..=746 => Clerk,
            747..=805 => Paper,
            806..=842 => Socket,
            _ => Lead,
        }
    }
}

struct Lens {
    eye: Vec3,
    aim: Vec3,
    distance: f32,
    aperture: f32,
}

impl Lens {
    fn new(eye: Vec3, aim: Vec3, focus: Vec3, aperture: f32) -> Self {
        let distance = (focus - eye).dot((aim - eye).normalize()).max(0.45);
        Self {
            eye,
            aim,
            distance,
            aperture,
        }
    }
    #[expect(clippy::approx_constant, reason = "Lens marks in seconds and metres")]
    fn frame(t: f32) -> Self {
        use Shot::*;
        let face = blocking::host(t).0.transform_point(vec3(0., 1.56, 0.141));
        let x = face.x;
        match Shot::at(t) {
            Presenter => {
                // A short dolly back reveals the tail of the incoming
                // hauler. The near eye stays fixed on the left third.
                let dolly = ramp(t, -0.19, 4.736);
                // Move over Ant's shoulder as she turns. We need to see
                // the person she's addressing before we see the wheel.
                let shoulder = ramp(t, 5.243, 7.677);
                let eye = vec3(
                    -8.513 + 0.121 * dolly - 1.086 * shoulder,
                    1.561 - 0.106 * dolly,
                    2.126 + 0.952 * dolly + 0.632 * shoulder,
                );
                let aim = vec3(-8.342 + 0.278 * dolly, 1.426 - 0.093 * dolly, 0.423);
                let aim = aim.lerp(vec3(-7.603, 1.237, 0.393), shoulder);
                let focus = face.lerp(vec3(0.61, 1.42, -6.949), ramp(t, 6.62, 7.518));
                approach::shot(t, eye, aim, focus, 4.86 + 1.94 * dolly + 1.32 * shoulder)
            }
            Wheel => {
                // Both the wheel and the passing pedestrian are visible
                // in this insert. The ground-level view sells the scale.
                let push = ramp(t, 7.68, 10.111);
                let eye = vec3(
                    1.72 - 0.69 * push,
                    0.769 + 0.209 * push,
                    -4.497 - 0.581 * push,
                );
                Self::new(
                    eye,
                    WC + vec3(-0.318 + push * 0.711, 1.22, 1.024),
                    WC + Vec3::Y,
                    4.2,
                )
            }
            Roll => {
                // The operator steps through the foreground on the reverse
                // angle. Hold the reaction for a beat before cutting back.
                let push = ramp(t, 8.915, 10.37);
                Self::new(
                    vec3(-3.782 - 0.341 * push, 1.425, -5.283 - 0.152 * push),
                    vec3(-1.241 - 0.69 * push, 1.33 + 0.085 * push, -7.192),
                    vec3(-1.106 - 0.781 * push, 1.556, -6.992),
                    4.9,
                )
            }
            Deadpan => {
                let dolly = ramp(t, 10.027, 11.487);
                Self::new(
                    vec3(-8.535, 1.558, 2.149 - 0.169 * dolly),
                    vec3(-8.278, 1.458, 0.431),
                    face,
                    3.82,
                )
            }
            Walk => {
                let dolly = ramp(t, 11., 15.966);
                Self::new(
                    vec3(x - 0.179 - 0.373 * dolly, 1.269, 5.172 + 0.802 * dolly),
                    vec3(x + 0.964 + 0.206 * dolly, 1.247, 0.842),
                    face,
                    6.3,
                )
            }
            Window => {
                // Keep a stationary backdrop as the office slips off its
                // footings. The file cabinet and computer move with it.
                let p = TRAILER + drag(t);
                let eye = TRAILER + vec3(3.926, 1.967, 6.064) + 0.492 * drag(t).with_x(0.);
                Self::new(
                    eye,
                    p + vec3(0.733, 1.993, 0.487),
                    p + vec3(0.491, 1.993, -0.041),
                    6.7,
                )
            }
            Aside => {
                let slide = ramp(t, 17.01, 19.34);
                Self::new(
                    vec3(x - 0.204 + 0.228 * slide, 1.547, 2.937 - 0.26 * slide),
                    vec3(x + 0.384, 1.374, 0.86),
                    face,
                    4.6,
                )
            }
            Blade => {
                let p = Rig::Push.tip(t);
                let dolly = ramp(t, 19.18, 22.087);
                Self::new(
                    vec3(
                        p.x - 4.995 + 1.554 * dolly,
                        1.313 - 0.295 * dolly,
                        -3.015 - 0.791 * dolly,
                    ),
                    vec3(p.x + 1.273 - 0.589 * dolly, 1.616, -9.421),
                    p + Vec3::Y,
                    4.5,
                )
            }
            Exit => {
                // One dolly from the coffee to the blade. Follow the rise
                // first, then widen around the window so he crosses screen
                // left into the door as the dozer enters screen right.
                let p = TRAILER + drag(t);
                let rise = ramp(t, 20.113, 20.897);
                let pull = ramp(t, 20.457, 22.047);
                let follow = ramp(t, 20.687, 21.691);
                let eye = p + vec3(
                    0.506 - 2.618 * pull,
                    1.865 + 0.253 * rise - 0.323 * pull,
                    3.814 + 4.104 * pull,
                );
                let clerk = set::clerk(t) + vec3(-0.212, 1.206 + 0.197 * rise, 0.267);
                let reveal = p + vec3(0.642 + 0.037 * ramp(t, 22.56, 23.311), 1.612, 0.369);
                let aim = clerk.lerp(reveal, follow);
                Self::new(eye, aim, aim, 5.1 + 2.78 * pull)
            }
            Collapse => {
                let pull = ramp(t, 22.873, 24.26);
                Self::new(
                    vec3(
                        x - 1.126 + 0.423 * pull,
                        1.441 + 0.181 * pull,
                        5.26 + 0.339 * pull,
                    ),
                    vec3(x + 1.191, 1.305, 0.831),
                    face,
                    10.8,
                )
            }
            Clerk => {
                let pan = ramp(t, 24.021, 25.035);
                let mug = set::clerk(t) + vec3(-0.041, 1.163, 0.305);
                Self::new(
                    vec3(18.209 + 0.832 * pan, 1.427, -0.411 + 0.998 * pan),
                    mug + vec3(0.08, 0.097, 0.),
                    mug,
                    5.,
                )
            }
            Paper => {
                let pan = ramp(t, 24.731, 26.92);
                Self::new(
                    vec3(x + 0.162 + 0.29 * pan, 1.616, 3.166 - 0.365 * pan),
                    vec3(x + 0.297, 1.421, 0.849),
                    face,
                    5.6,
                )
            }
            Socket => {
                // See the barrel line up with the actual recessed inlet.
                // Leave clearance below the boot for the supporting glove.
                let push = ramp(t, CHARGE, 28.19);
                let eye = vec3(23.494 + 0.127 * push, 1.369, 2.562 - 0.224 * push);
                let aim = vec3(23.886 + 0.121 * push, 1.056 + 0.044 * push, 1.366);
                Self::new(eye, aim, aim, 5.76)
            }
            Lead => {
                let sweep = ramp(t, CHARGE, 30.);
                let eye = vec3(23.862 - 0.377 * sweep, 1.568, 4.123 + 0.096 * sweep);
                let aim = vec3(23.318, 1.309, 1.26);
                Self::new(
                    eye,
                    aim,
                    aim.lerp(vec3(19.5, 1.7, -9.85), ramp(t, 28.655, 29.233)),
                    5.29,
                )
            }
        }
    }
}

// Clear the foreground MCS gantry while revealing the landing. Ease
// the focal length out with the dolly, then hold through first contact.
pub(super) fn widen(t: f32) -> f32 {
    match Shot::at(t) {
        Shot::Presenter => approach::zoom(t),
        Shot::Exit => 0.214 * ramp(t, 20.782, 22.069),
        _ => 0.,
    }
}

pub(super) fn lens(t: f32) -> Transform {
    let Lens { eye, aim, .. } = Lens::frame(t);
    Transform::from_translation(eye).looking_at(aim, Vec3::Y)
}

pub(super) fn focus(t: f32) -> (f32, f32) {
    let lens = Lens::frame(t);
    (lens.distance, lens.aperture)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn cut(t: f32, before: f32) -> bool {
    Shot::at(t) != Shot::at(before) || (t - before).abs() > 0.18
}

#[cfg(test)]
#[test]
fn dolly_and_focus_are_continuous_within_a_shot() {
    for i in 1..3600 {
        let t = i as f32 / 120.;
        let last = t - 1. / 120.;
        if cut(t, last) {
            continue;
        }
        let (a, b) = (lens(t), lens(last));
        let max_step = if t < 2.96 { 0.427 } else { 0.128 };
        assert!(
            a.translation.distance(b.translation) < max_step,
            "position at {t}"
        );
        assert!(
            a.rotation.angle_between(b.rotation) < 0.036,
            "heading at {t}"
        );
        assert!(focus(t).0 > 0.66);
    }
}

#[cfg(test)]
#[test]
fn the_first_aerial_includes_the_yard_and_the_cast() {
    use crate::live::navigation::FOV;
    // Project real opening marks into the recorded 16:9 gate. A camera
    // move can be smooth even while clipping the outside lanes.
    let project = |t, p| {
        let cam = lens(t);
        let local: Vec3 = cam.rotation.inverse() * (p - cam.translation);
        assert!(local.z < 0.);
        local.truncate() * vec2(9. / 16., 1.) / (-local.z * (0.5 * (FOV + widen(t))).tan())
    };
    for t in [0., 0.23, 0.5] {
        for p in [
            vec3(-82., 10., 10.),  // switchyard
            vec3(-45., 0., 12.),   // bay 01
            vec3(49., 0., 12.),    // bay 06
            vec3(-28., 18., -50.), // conveyors
            vec3(30., 8., -31.),   // service hall
            TRAILER,
            WC,
            blocking::host(t).0.translation,
        ] {
            assert!(project(t, p).abs().max_element() < 0.98, "{p} at {t}");
        }
        for rig in [Rig::Loader, Rig::Pass, Rig::Scoop, Rig::Push, Rig::Plug] {
            assert!(rig.visible(t));
            assert!(project(t, rig.pose(t).0.translation).abs().max_element() < 0.94);
        }
    }
    let presenter = |t| {
        project(
            t,
            blocking::host(t).0.transform_point(vec3(0., 1.56, 0.141)),
        )
    };
    for i in 0..232 {
        let t = i as f32 / 30.;
        assert!(presenter(t).abs().max_element() < 0.92, "presenter at {t}");
        if i > 0 {
            assert!(
                presenter(t).distance(presenter(t - 1. / 30.)) < 0.04,
                "snap at {t}"
            );
        }
    }
    assert!(presenter(6.94).x < -0.23);
    assert!(project(6.94, vec3(0.41, 1.55, -6.94)).x > 0.34);
}
