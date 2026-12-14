//! Seat contacts are in vehicle-local metres, ahead of the world-space body
//! scale. Passenger anchors follow the imported cushion, wheel and headliner.
//! Specialty vehicles supply the corresponding anchors with the cab geometry.
use super::*;
use traffic::DriverSeat;

fn passenger(body: u32) -> (DriverSeat, f32) {
    let (x, y, z, hub_y, hub_z, pedals, roof, scale) = match body {
        0 => (-0.36, 0.528, 0.153, 0.817, -0.296, 0.237, 1.344, 1.),
        1 => (-0.36, 0.528, 0.218, 0.806, -0.296, 0.266, 1.302, 0.945),
        2 | 5 => (-0.41, 0.786, 0.137, 0.919, -0.354, 0.446, 1.683, 0.915),
        _ => (-0.37, 0.548, 0.158, 0.798, -0.394, 0.266, 1.295, 0.98),
    };
    let sides = [-1., 1.];
    (
        DriverSeat {
            hip: vec3(x, y, z),
            grips: sides.map(|side| vec3(x + 0.154 * side, hub_y + 0.045, hub_z)),
            foot: sides.map(|side| vec3(x + 0.092 * side, pedals, hub_z - 0.226)),
            head_max: roof,
        },
        scale,
    )
}

pub(super) fn driver(
    kind: VehicleType,
    entity: Entity,
    body: Transform,
) -> Option<(Transform, DriverSeat)> {
    let (seat, scale) = if let Some(id) = traffic::passenger(kind, entity) {
        passenger(id)
    } else {
        (traffic::driver_seat(kind)?, 1.)
    };
    Some(fit(body, seat, scale))
}

// One rigid transform changes from vehicle (-Z forward) to anatomy (+Z)
// about the cushion. Contact points remain exact at every chassis scale.
fn fit(body: Transform, seat: DriverSeat, chassis: f32) -> (Transform, DriverSeat) {
    let height = seat.head_max - seat.hip.y;
    let scale = (height / 0.986).min(1.);
    let root = Transform::from_translation(seat.hip * chassis)
        .with_rotation(Quat::from_rotation_y(TAU * 0.5))
        .with_scale(Vec3::splat(scale * chassis));
    let local = |p: Vec3| (p - seat.hip) * vec3(-1., 1., -1.) / scale;
    (
        body.mul_transform(root),
        DriverSeat {
            hip: Vec3::ZERO,
            foot: seat.foot.map(local),
            grips: seat.grips.map(local),
            head_max: height / scale,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seat_fit_preserves_wheel_and_pedal_contacts_through_turns() {
        let cars = (0..6).map(passenger);
        let cabs = [
            VehicleType::Speedboat,
            VehicleType::CamperVan,
            VehicleType::Pickup,
            VehicleType::Tractor,
            VehicleType::Semi,
            VehicleType::Bus,
            VehicleType::Firetruck,
        ]
        .map(|kind| (traffic::driver_seat(kind).unwrap(), 1.));
        for (seat, scale) in cars.chain(cabs) {
            let body = Transform::from_xyz(-5., 0., 3.)
                .with_rotation(Quat::from_rotation_y(1.19))
                .with_scale(Vec3::splat(0.83));
            let (root, local) = fit(body, seat, scale);
            assert!(local.head_max >= 0.984);
            for (before, after) in seat
                .grips
                .into_iter()
                .chain(seat.foot)
                .zip(local.grips.into_iter().chain(local.foot))
            {
                let expected = body.transform_point(before * scale);
                assert!(root.transform_point(after).distance(expected) < 0.0001);
            }
        }
    }
}
