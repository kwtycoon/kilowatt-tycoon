//! The crate and glove share the same path. Pull out of the locker first,
//! turn around the body, then slide through the open side of the tray.
use super::*;

#[derive(Clone, Copy)]
pub(in crate::live) struct Transfer {
    pub part: Spare,
    pub hand: Vec3,
    pub grip: f32,
    pub local: Transform,
}

impl Haul {
    pub fn transfer(&self) -> Option<Transfer> {
        if !self.loading() {
            return None;
        }
        let part = *self.loads.get(self.loaded)?;
        Some(Transfer::at(
            self.to,
            part,
            self.time / self.case_time() - self.loaded as f32,
        ))
    }
}

impl Transfer {
    fn at(stop: Stop, part: Spare, t: f32) -> Self {
        let ease = |from: f32, to: f32| {
            let q = ((t - from) / (to - from)).clamp(0., 1.);
            q * q * (3. - 2. * q)
        };
        let shelf = stop.counter();
        let cart = stop.cart;
        let seat = cabinet::case_seat(part as usize);
        let pickup = shelf.transform_point(cabinet::locker_slot(part as usize));
        let parked = cart.transform_point(seat);
        let pull = ease(0.12, 0.36);
        let turn = ease(0.31, 0.70);
        let insert = ease(0.65, 0.90);
        let out = pickup + Vec3::X * (0.35 * pull);
        let into = parked - Vec3::Z * (0.4 * (1. - insert));
        // A quarter turn leaves room for the knees even at the low shelf.
        let swing = 4. * turn * (1. - turn);
        let at = out.lerp(into, turn) + vec3(-0.16, 0.13, 0.14) * swing;
        let rotation = shelf.rotation.slerp(cart.rotation, turn);
        let relative = cart.rotation.inverse() * rotation;
        let offset = cart.rotation.inverse() * (at - cart.translation) - relative * seat;
        Self {
            part,
            hand: at + Vec3::Y * 0.135,
            grip: ease(0., 0.12) * (1. - ease(0.90, 1.)),
            local: Transform::from_translation(offset).with_rotation(relative),
        }
    }
}

#[test]
fn each_case_finishes_on_its_own_shelf_and_the_glove_follows_its_handle() {
    let stop = Stop {
        feet: vec2(4., 12.),
        cart: Transform::from_xyz(4., 0.13, 12.78)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
        address: CartStop::Locker,
    };
    for part in Spare::ALL {
        let seat = cabinet::case_seat(part as usize);
        for frame in 0..=60 {
            let transfer = Transfer::at(stop, part, frame as f32 / 60.);
            let case = stop.cart.mul_transform(transfer.local);
            assert!(
                case.transform_point(seat + Vec3::Y * 0.135)
                    .distance(transfer.hand)
                    < 0.001
            );
            if frame == 60 {
                assert!(transfer.local.translation.length() < 0.001);
                assert!(transfer.local.rotation.angle_between(Quat::IDENTITY) < 0.001);
            }
        }
    }
}
