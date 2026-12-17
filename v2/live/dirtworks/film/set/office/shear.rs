//! Rigid parts in the displaced trailer's frame. The drive comes from
//! the cutting edge, so scrubbing or retiming the approach cannot start
//! a collapse before contact. The two roof halves share one seam.
use super::*;

struct Frame {
    depth: f32,
    deck: Transform,
    ankle: f32,
    east: Transform,
    west: Transform,
}

impl Frame {
    fn under_load(t: f32) -> Self {
        let depth = crush_depth(t);
        let ankle = 1.446 * ramp(depth, 0.037, 2.012);
        let slide = -1.236 * ramp(depth, 1.568, 3.742);
        // The bogie catches the chassis after 18 mm of suspension travel.
        let drop = (0.522 * (1. - ankle.cos())).min(0.018);
        let deck = Transform::from_xyz(slide - 0.522 * ankle.sin(), -drop, 0.);
        let side =
            |sign, bend| deck * around(vec3(sign * CORNER, SILL, 0.), Quat::from_rotation_z(bend));
        // The near end takes the first hit. Load reaches the far end as
        // the lintel buckles. No panel is scaled through another panel.
        let east = side(1., 1.526 * ramp(depth, 0., 2.347));
        let west = side(-1., 1.526 * ramp(depth, 0.181, 2.485));
        Self {
            depth,
            deck,
            ankle,
            east,
            west,
        }
    }

    fn lid(&self, s: f32) -> Transform {
        let eave = |sign| vec3(sign * CORNER, ROOF, 0.);
        let a = self.west.transform_point(eave(-1.));
        let b = self.east.transform_point(eave(1.));
        let span = b - a;
        let up = vec3(-span.y, span.x, 0.).normalize();
        let rise = (CORNER * CORNER - span.length_squared() * 0.25)
            .max(0.)
            .sqrt();
        let seam = a.midpoint(b) - up * rise;
        let hinge = if s < 0. { a } else { b };
        let q = Quat::from_rotation_arc(Vec3::X * s, (hinge - seam).normalize());
        Transform::from_translation(seam - q * vec3(0., ROOF, 0.)).with_rotation(q)
    }
}

pub(super) fn panel(piece: Part, t: f32) -> Transform {
    let frame = Frame::under_load(t);
    let d = frame.depth;
    let deck = frame.deck;
    match piece {
        Part::Chassis => deck,
        Part::Wheel(x, s) => running_gear::roll(x, s, t, deck.translation.x),
        Part::Feet => Transform::from_xyz(deck.translation.x + 0.522 * frame.ankle.sin(), 0., 0.),
        Part::Post(x) => {
            panel(Part::Feet, t) * around(vec3(x, 0., 0.), Quat::from_rotation_z(frame.ankle))
        }
        Part::West => frame.west,
        Part::East => frame.east,
        Part::Lid(s) => frame.lid(s),
        Part::Back => {
            deck * around(
                vec3(0., SILL, -FACE),
                Quat::from_rotation_x(-1.538 * ramp(d, 0.192, 2.084)),
            )
        }
        Part::WestDoor => frame.west,
        Part::Door => {
            let opening = ramp(t, 22.003, 22.414);
            let q = Quat::from_rotation_y(
                -1.775 * opening + 0.107 * (PI * ramp(t, 22.396, 22.679)).sin(),
            );
            frame.west * around(vec3(-2.952, 0., 1.646), q)
        }
        Part::Window => {
            deck * around(
                vec3(0., SILL, FACE),
                Quat::from_rotation_x(1.813 * ramp(d, 0.113, 2.067)),
            )
        }
        Part::End => {
            // The number panel tears off at its two back fasteners. It
            // bounces onto the apron and balances on the bottom flange.
            let snap = ramp(d, 0., 1.438);
            let lift = ramp(d, 0.347, 2.917);
            let fall = ramp(t, 28.918, 29.471);
            let settle = 0.067 * (PI * ramp(t, 29.471, 29.69)).sin();
            let q = Quat::from_euler(
                EulerRot::YXZ,
                -0.223 * snap,
                -1.567 * fall + settle,
                -0.064 * snap + 0.131 * (PI * lift).sin(),
            );
            Transform::from_xyz(
                -0.84 * snap,
                -0.635 * lift + 0.099 * (PI * lift).sin(),
                2.379 * snap,
            ) * around(vec3(2.717, SILL, FACE), q)
        }
        Part::Desk => {
            let tip = ramp(d, 0.188, 1.922);
            deck * Transform::from_xyz(-0.274 * tip, 0., -0.954 * tip)
                * around(
                    vec3(0.951, SILL, 0.537),
                    Quat::from_rotation_x(-1.412 * tip),
                )
        }
        Part::Chair | Part::Star | Part::Caster(..) => {
            let boot = Frame::under_load(t.min(HIT + 1.1)).deck.translation;
            chair::rolling(piece, t, boot)
        }
        Part::Stairs | Part::Cooler => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roof_keeps_both_bearings_and_the_shared_fold() {
        for f in 660..896 {
            let t = f as f32 / 30.;
            let frame = Frame::under_load(t);
            for s in SIDES {
                let q = frame.lid(s);
                let side = if s < 0. { frame.west } else { frame.east };
                let pin = vec3(s * CORNER, ROOF, 0.);
                assert!(
                    q.transform_point(pin).distance(side.transform_point(pin)) < 0.001,
                    "eave at {t}"
                );
                let seam = vec3(0., ROOF, 0.);
                assert!(
                    q.transform_point(seam)
                        .distance(frame.lid(-s).transform_point(seam))
                        < 0.001,
                    "seam at {t}"
                );
                assert_eq!(q.scale, Vec3::ONE);
                assert!(q.transform_point(seam).y > 0.);
            }
        }
    }
}
