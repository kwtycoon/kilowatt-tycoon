//! The same hand truck travels around the lot for field calls and Garage.
//! Work orders keep the operator's hands free for the trip to the panel.
use super::{
    Scene,
    charger::garage::tray as cabinet,
    equipment,
    host::{self, walk},
};
use bevy::prelude::*;
use kilowatt_tycoon::resources::{CartStop, PartsCart, SiteArchetype, SiteState, Spare};

mod loading;
mod model;
#[cfg(test)]
mod tests;
pub(super) use loading::Transfer;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use model::Cart;
pub(super) use model::install;

const REACH: f32 = 0.745;
const TURN: f32 = 0.42;

#[derive(Clone, Copy)]
pub(super) struct Stop {
    /// Where the operator stands to collect or park the cart.
    pub feet: Vec2,
    pub cart: Transform,
    pub address: CartStop,
}

impl Stop {
    pub fn bay(pad: (i32, i32), base: Transform) -> Self {
        Self {
            feet: base.transform_point(vec3(0.12, 0., 1.18)).xz(),
            cart: base.mul_transform(Transform::from_translation(cabinet::CART_CENTER)),
            address: CartStop::Bay(pad),
        }
    }

    pub fn locker(scene: &Scene, site: &SiteState) -> Self {
        // Frostpeak's first meeting point is a buildable utility lot.
        // Keep the counter on the paved approach even after construction.
        let at = if site.archetype == SiteArchetype::Frostpeak {
            vec3(0., 0., 10.75)
        } else {
            host::entrance(scene, site) - Vec3::Z * 2.25
        };
        Self {
            feet: at.xz(),
            // Turn the open side toward the worker for loading.
            cart: Transform::from_translation(at + Vec3::Z * 0.78)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
            address: CartStop::Locker,
        }
    }

    pub fn counter(&self) -> Transform {
        Transform::from_xyz(self.feet.x - 0.89, self.cart.translation.y, self.feet.y)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))
    }

    pub fn current(scene: &Scene, site: &SiteState, floor: &walk::Floor) -> Self {
        let at = host::entrance(scene, site);
        let address = site.parts_cart.stop;
        match address {
            CartStop::Bay(pad) => Self::bay(pad, equipment::mounting(scene, site, pad)),
            CartStop::Locker => Self::locker(scene, site),
            CartStop::Entrance => Self {
                feet: at.xz(),
                cart: Transform::from_translation(at + Vec3::Z * 0.91)
                    .with_rotation(Quat::from_rotation_y(0.36)),
                address,
            },
            CartStop::Parked { point, yaw } => {
                let cart = Transform::from_xyz(point.x, floor.height(point), point.y)
                    .with_rotation(Quat::from_rotation_y(yaw));
                let feet = [-Vec3::Z, Vec3::X, -Vec3::X, Vec3::Z]
                    .into_iter()
                    .map(|side| cart.transform_point(side * REACH).xz())
                    .find(|&p| floor.clear(p, p))
                    .unwrap_or(point);
                Self {
                    feet,
                    cart,
                    address,
                }
            }
        }
    }

    pub fn held_by(worker: Transform) -> CartStop {
        Self::loose(worker.mul_transform(Transform::from_xyz(0., 0., REACH)))
    }

    pub fn loose(at: Transform) -> CartStop {
        CartStop::Parked {
            point: at.translation.xz(),
            yaw: at.rotation.to_euler(EulerRot::YXZ).0,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Leg {
    Fetch,
    Grip,
    Push,
    Park,
    Load,
}

/// Routing uses the actual pedestrian surface, including service gates
/// and moving vehicles. Changing the camera never advances a delivery.
pub(super) struct Haul {
    pub to: Stop,
    pub path: Vec<Vec2>,
    distance: f32,
    travel: walk::Travel,
    elapsed: f32,
    from: Stop,
    leg: Leg,
    time: f32,
    refresh: f32,
    turn_from: Transform,
    loads: Vec<Spare>,
    loaded: usize,
}

impl Haul {
    pub const LIMIT: f32 = 3.;

    pub fn new(from: Stop, to: Stop, stock: PartsCart) -> Self {
        let loads = Spare::ALL
            .into_iter()
            .filter(|&part| to.address == CartStop::Locker && !stock.has(part))
            .collect();
        Self {
            loads,
            loaded: 0,
            from,
            to,
            leg: Leg::Fetch,
            path: vec![],
            distance: 0.,
            // Reserve the larger share of the trip for pushing the cart.
            travel: walk::Travel::new(0.9),
            elapsed: 0.,
            time: 0.,
            refresh: 0.,
            turn_from: from.cart,
        }
    }

    pub fn goal(&self) -> Vec2 {
        if self.leg == Leg::Fetch {
            self.from.feet
        } else {
            self.to.feet
        }
    }

    pub fn fetching(&self) -> bool {
        self.leg == Leg::Fetch
    }
    pub fn pushing(&self) -> bool {
        self.leg == Leg::Push
    }
    pub fn approaching_bay(&self) -> bool {
        self.pushing()
            && matches!(self.to.address, CartStop::Bay(_))
            && self
                .travel
                .progress(self.distance, self.from.feet.distance(self.to.feet), false)
                >= 0.5
    }
    pub fn parking_at_bay(&self) -> Option<f32> {
        (self.leg == Leg::Park && matches!(self.to.address, CartStop::Bay(_)))
            .then_some(self.time / TURN)
    }
    pub fn loading(&self) -> bool {
        self.leg == Leg::Load
    }
    pub fn moving(&self) -> bool {
        (self.fetching() || self.pushing()) && !self.path.is_empty()
    }
    pub fn cut(&self) -> bool {
        self.travel.cut
    }

    fn case_time(&self) -> f32 {
        // A single refill is a close-up. Use quicker cuts for several bins.
        (2.4 / self.loads.len().max(1) as f32).min(1.55)
    }

    /// Use screen time so the progress bar doesn't jump over the cut.
    pub fn progress(&self) -> f32 {
        let push = walk::Travel::eta(self.from.feet.distance(self.to.feet));
        let walk = walk::Travel::eta(self.distance).min(self.travel.remaining());
        let load = self.loads.len() as f32 * self.case_time();
        let route = match self.leg {
            Leg::Fetch => walk + 2. * TURN + push,
            Leg::Grip => 2. * TURN - self.time + push,
            Leg::Push => walk + TURN,
            Leg::Park => TURN - self.time,
            Leg::Load => 0.,
        };
        let left = if self.loading() {
            load - self.time
        } else {
            route.min(Self::LIMIT - self.elapsed) + load
        };
        self.elapsed / (self.elapsed + left.max(0.)).max(0.001)
    }

    pub fn label(&self) -> &'static str {
        if self.refresh > 0. && self.path.is_empty() && matches!(self.leg, Leg::Fetch | Leg::Push) {
            return "Waiting for a clear path";
        }
        match self.leg {
            Leg::Fetch => "Fetching the cart",
            Leg::Grip => "Taking the handle",
            Leg::Push if self.to.address == CartStop::Locker => "Back to the parts locker",
            Leg::Push => "Bringing the cart",
            Leg::Park => "Parking the cart",
            Leg::Load => "Loading spares",
        }
    }

    fn begin(&mut self, leg: Leg) {
        self.time = 0.;
        self.refresh = 0.;
        self.path.clear();
        self.leg = leg;
    }

    /// Look one handle-length ahead when rounding a bollard. Following
    /// only the worker's last step would drive the case through the corner.
    fn heading(&self, point: Vec2, travel: Vec2) -> Vec2 {
        let mut ahead = point;
        let mut left = REACH;
        for &turn in self.path.iter().rev() {
            let delta = turn - ahead;
            if delta.length() >= left {
                ahead += delta.normalize_or_zero() * left;
                break;
            }
            ahead = turn;
            left -= delta.length();
        }
        (ahead - point).try_normalize().unwrap_or(travel)
    }

    /// At a tight turn keep the cart in a clear neighbouring patch.
    /// The operator pivots with the handle instead of stretching an arm.
    fn clear_heading(worker: &mut Transform, floor: &walk::Floor) {
        let here = worker.translation.xz();
        let clear = |yaw: Quat| {
            let front = (yaw * Vec3::Z * REACH).xz();
            floor.clear(here, here + front)
        };
        if clear(worker.rotation) {
            return;
        }
        for step in 1..=12 {
            let delta = std::f32::consts::PI * step as f32 / 12.;
            for angle in [delta, -delta] {
                let turn = Quat::from_rotation_y(angle) * worker.rotation;
                if clear(turn) {
                    worker.rotation = turn;
                    return;
                }
            }
        }
    }

    /// Return true only after the casters have come to rest. The cart
    /// stays where it was last seen if the trip is cancelled mid-stride.
    pub fn advance(
        &mut self,
        dt: f32,
        view: walk::TravelView,
        worker: &mut Transform,
        cart: &mut PartsCart,
        floor: &walk::Floor,
        traffic: impl FnOnce(&mut walk::Floor),
    ) -> bool {
        if dt <= 0. {
            return false;
        }
        self.travel.cut = false;
        let here = worker.translation.xz();
        let goal = self.goal();
        let rolling = |worker: &Transform| {
            let mut at = worker.mul_transform(Transform::from_xyz(0., 0., REACH));
            at.translation.y = floor.height(at.translation.xz());
            at
        };
        match self.leg {
            Leg::Load => {
                self.time += dt;
                self.elapsed += dt;
                while self.loaded < self.loads.len()
                    && self.time >= (self.loaded + 1) as f32 * self.case_time()
                {
                    cart.restock(self.loads[self.loaded]);
                    self.loaded += 1;
                }
                if let Some(lift) = self.transfer() {
                    let v = lift.hand.xz() - here;
                    let yaw = Quat::from_rotation_y(v.x.atan2(v.y) + 0.26);
                    worker.rotation = worker.rotation.slerp(yaw, 1. - (-18. * dt).exp());
                    return false;
                }
                return true;
            }
            Leg::Park | Leg::Grip => {
                self.time += dt;
                self.elapsed += dt;
                let grip = self.leg == Leg::Grip;
                let target = if grip {
                    let heading = goal - here;
                    if heading.length_squared() > 0.0001 {
                        let face = Quat::from_rotation_y(heading.x.atan2(heading.y));
                        worker.rotation = worker.rotation.slerp(face, 1. - (-14. * dt).exp());
                    }
                    rolling(worker)
                } else {
                    self.to.cart
                };
                let t = if !grip && self.elapsed >= Self::LIMIT - 1e-5 {
                    1.
                } else {
                    (self.time / TURN).min(1.)
                };
                let t = t * t * (3. - 2. * t);
                let from = self.turn_from;
                // Swing around the operator's feet, including when the
                // parked handle faces away from the next destination.
                let a = from.translation.xz() - here;
                let b = target.translation.xz() - here;
                let arc = Rot2::radians(a.angle_to(b) * t) * a.normalize_or_zero();
                let p = here + arc * (a.length() + (b.length() - a.length()) * t);
                let y = from.translation.y + (target.translation.y - from.translation.y) * t;
                let next = Transform::from_xyz(p.x, y, p.y)
                    .with_rotation(from.rotation.slerp(target.rotation, t));
                cart.stop = Stop::loose(next);
                if t >= 1. {
                    if grip {
                        self.travel = walk::Travel::new(Self::LIMIT - self.elapsed - TURN);
                        self.begin(Leg::Push);
                    } else {
                        cart.stop = self.to.address;
                        if self.to.address != CartStop::Locker {
                            return true;
                        }
                        worker.rotation = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
                        self.begin(Leg::Load);
                    }
                }
                return false;
            }
            _ => {}
        }
        self.refresh -= dt;
        if self.refresh <= 0. || self.travel.midpoint(dt) {
            let mut open = floor.clone();
            traffic(&mut open);
            self.path = open.path(here, goal).unwrap_or_default();
            if !self.path.is_empty() {
                self.distance = walk::length(here, &self.path);
            } else if self.distance <= 0. {
                self.distance = here.distance(goal);
            }
            self.refresh = 0.36;
        }
        if self.path.is_empty() {
            return false;
        }
        self.elapsed += dt;
        let speed = walk::service_speed(self.distance);
        let budget = self.travel.budget(dt, self.distance, speed, view);
        let point = walk::step(here, &mut self.path, budget);
        self.distance = (self.distance - budget).max(0.);
        let d = point - here;
        if d.length_squared() > 1e-7 {
            let face = if self.pushing() || self.cut() {
                self.heading(point, d)
            } else {
                d
            };
            let toward = Quat::from_rotation_y(face.x.atan2(face.y));
            worker.rotation = if self.cut() {
                toward
            } else {
                worker.rotation.slerp(toward, 1. - (-15. * dt).exp())
            };
        }
        worker.translation = vec3(point.x, floor.height(point), point.y);
        if self.pushing() {
            Self::clear_heading(worker, floor);
            self.turn_from = rolling(worker);
            cart.stop = Stop::loose(self.turn_from);
        }
        if self.path.is_empty() {
            if self.fetching()
                && self.from.address == CartStop::Locker
                && self.to.address == CartStop::Locker
            {
                // Resuming a load does not require moving the cart.
                self.begin(Leg::Load);
            } else if self.fetching() {
                self.distance = self.from.feet.distance(self.to.feet);
                self.begin(Leg::Grip);
            } else {
                self.begin(Leg::Park);
            }
        }
        false
    }
}
