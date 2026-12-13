//! Follow the road with the fifth wheel. Rounding the cab centre instead
//! swings the pin sideways and drags the trailer across the outside kerb.
use super::*;

impl Leg {
    pub(super) fn freight(self, point: Vec3, incoming: Vec3, earlier: Vec3) -> (Vec3, Vec3) {
        let hitch = crate::live::traffic::fit(VehicleType::Semi, None).rear.z;
        let along = self.direction();
        let s = (point - self.start).dot(along);
        let e = (self.end - point).dot(along);
        let mut pin = point - hitch * along;
        let mut velocity = along;

        // A bend begins one tile before the corner and finishes two tiles
        // past it. Superpose the changes of direction in route distance so
        // consecutive bends still agree in position and tangent at the join.
        for (from, to, d, passed) in [
            (along, self.turn().unwrap_or(along), -e, 0.),
            (incoming, along, s, 1.),
            (earlier, incoming, s + TILE, 1.),
        ] {
            if from == Vec3::ZERO || to == Vec3::ZERO || from.dot(to).abs() > EPS {
                continue;
            }
            let (offset, weight) = bend(d, hitch);
            let change = to - from;
            pin += change * (offset - passed * (d - hitch));
            velocity += change * (weight - passed);
        }
        let nose = velocity.normalize_or(along);
        (pin + hitch * nose, nose)
    }
}

// Smoothed positive part of (distance - hitch) and its derivative. The
// skew puts the exit exactly two tiles past the turn, less the hitch offset.
// The symmetric term spreads curvature away from the apex to keep the
// tandem rolling inside the 35° articulation limit on a right-angle turn.
fn bend(distance: f32, hitch: f32) -> (f32, f32) {
    let span = 3. * TILE;
    let t = ((distance + TILE) / span).clamp(0., 1.);
    let skew = 6. * (0.5 * TILE - hitch) / span;
    let shoulder = t * (1. - t);
    const SPREAD: f32 = 0.6;
    let offset =
        span * (t * t * (0.5 + skew * (0.5 - t / 3.)) + 0.5 * SPREAD * shoulder * shoulder);
    let weight = t + shoulder * (skew + SPREAD * (1. - 2. * t));
    (offset, weight)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trailer_keeps_the_tangent_across_adjacent_corners_and_reservation_gaps() {
        let mut guide = Guide::default();
        let mut point = Vec3::ZERO;
        let mut nose = Vec3::X;
        let dirs = [Vec3::X, Vec3::Z, Vec3::X, Vec3::X, Vec3::X];
        let mut last = None;
        for (i, &along) in dirs.iter().enumerate() {
            let end = point + TILE * along;
            let leg = Leg {
                start: point,
                end,
                next: dirs.get(i + 1).map(|&d| end + TILE * d),
            };
            let entry = guide
                .sample(point, nose, Some(leg), None, VehicleType::Semi)
                .unwrap();
            if let Some((body, heading)) = last {
                assert!(entry.0.distance(body) < EPS);
                assert!(entry.1.distance(heading) < EPS);
            }
            // Northstar drops the last reservation before exposing the new leg.
            let exit = guide
                .sample(end, entry.1, None, None, VehicleType::Semi)
                .unwrap();
            assert!(exit.1.is_normalized());
            last = Some(exit);
            point = end;
            nose = exit.1;
        }
        assert!(last.unwrap().0.distance(point) < EPS);
        assert!(nose.distance(Vec3::X) < EPS);
        assert!(
            guide
                .sample(point + nose, nose, None, None, VehicleType::Semi)
                .is_none()
        );
    }
}
