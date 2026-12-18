//! Time limits for service journeys. Only time spent on a clear route
//! counts. Pausing, waiting for traffic and doing the repair are separate.
use super::{RESPONSE_RUN, WALK_SPEED};

#[derive(Clone, Copy, PartialEq)]
pub(in crate::live) enum TravelView {
    /// Cut from departure to the last few metres of a long walk.
    Garage,
    /// Keep the cart moving continuously under the stationary lot camera.
    Lot(f32),
}

pub(in crate::live) struct Travel {
    limit: f32,
    elapsed: f32,
    pub cut: bool,
}

impl Travel {
    pub const REPAIR: f32 = 2.5;

    pub fn new(limit: f32) -> Self {
        Self {
            limit,
            elapsed: 0.,
            cut: false,
        }
    }

    pub fn remaining(&self) -> f32 {
        (self.limit - self.elapsed).max(0.)
    }

    pub fn midpoint(&self, dt: f32) -> bool {
        let half = self.limit * 0.5;
        self.elapsed < half && self.elapsed + dt >= half
    }

    /// Keep both ends of a long walk at the ordinary gait. The skipped
    /// middle still goes through step() on a freshly checked path, so a
    /// cut cannot take a straight line through a barrier or parked car.
    pub fn budget(&mut self, dt: f32, metres: f32, speed: f32, view: TravelView) -> f32 {
        let remaining = self.remaining();
        let halfway = self.midpoint(dt);
        self.cut = false;
        if dt <= 0. {
            return 0.;
        }
        self.elapsed += dt;
        if remaining <= dt + 1e-5 {
            return metres + 0.001;
        }
        let stride = speed
            * dt
            * match view {
                TravelView::Garage => 1.,
                TravelView::Lot(rate) => rate,
            };
        if view == TravelView::Garage {
            if self.elapsed < self.limit * 0.5 {
                return stride;
            }
            if halfway {
                // Leave time to slow down for the final step.
                let tail = self.remaining();
                let approach = tail.min(0.5) * WALK_SPEED + (tail - 0.5).max(0.) * speed;
                if metres - stride > approach + 1.25 {
                    self.cut = true;
                    return metres - approach;
                }
            }
        }
        // A short detour can change the distance after the cut. Never
        // reset the time allowance when replanning around traffic.
        stride.max(metres * dt / remaining)
    }

    pub fn eta(metres: f32) -> f32 {
        let walk = metres.min(0.5 * WALK_SPEED);
        walk / WALK_SPEED + (metres - walk) / RESPONSE_RUN
    }

    pub fn progress(&self, left: f32, total: f32, technician: bool) -> f32 {
        let normal = if technician {
            total / WALK_SPEED
        } else {
            Self::eta(total)
        };
        if normal > self.limit {
            (self.elapsed / self.limit).min(1.)
        } else if total > 0. {
            (1. - left / total).clamp(0., 1.)
        } else {
            0.
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{length, service_speed, step};
    use super::*;
    use bevy::prelude::*;

    #[test]
    fn a_repair_never_takes_the_long_way_in_screen_time() {
        for fps in [10., 12., 24., 30., 60., 120.] {
            let dt = 1. / fps;
            for view in [TravelView::Garage, TravelView::Lot(1.), TravelView::Lot(3.)] {
                for tech in [false, true] {
                    for size in [0.2, 1.8, 5., 9., 12., 40., 180.] {
                        let end = vec2(0.6, 0.4) * size;
                        for (mut here, goal) in [(Vec2::ZERO, end), (end, Vec2::ZERO)] {
                            let mut route = vec![goal, vec2(here.x, goal.y)];
                            let mut trip = Travel::new(Travel::REPAIR);
                            let mut cuts = 0;
                            let mut elapsed = 0.;
                            while !route.is_empty() {
                                let left = length(here, &route);
                                let speed = if tech {
                                    WALK_SPEED
                                } else {
                                    service_speed(left)
                                };
                                let budget = trip.budget(dt, left, speed, view);
                                if trip.cut {
                                    assert!(elapsed > 0.9 && elapsed < 1.4);
                                    cuts += 1;
                                }
                                if size <= 1.8 && view == TravelView::Garage {
                                    assert_eq!(budget, speed * dt, "short walks keep their gait");
                                }
                                here = step(here, &mut route, budget);
                                // The two aisle segments are still the only legal positions.
                                assert!(
                                    (here.x - (if goal == end { 0. } else { end.x })).abs() < 0.001
                                        || (here.y - goal.y).abs() < 0.001
                                );
                                elapsed += dt;
                                assert!(elapsed < Travel::REPAIR + dt + 0.001);
                            }
                            assert_eq!(here, goal);
                            if view != TravelView::Garage || size <= 1.8 {
                                assert_eq!(cuts, 0);
                            } else if size >= 40. {
                                assert_eq!(cuts, 1);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_detour_after_the_cut_keeps_the_original_deadline() {
        let mut walk = Travel::new(Travel::REPAIR);
        let mut left = 50.;
        let mut cuts = 0;
        for frame in 0..25 {
            if frame == 15 {
                left += 4.;
            }
            let before = walk.remaining();
            assert_eq!(walk.budget(0., left, RESPONSE_RUN, TravelView::Garage), 0.);
            assert_eq!(walk.remaining(), before);
            left -= walk.budget(0.1, left, service_speed(left), TravelView::Garage);
            cuts += u32::from(walk.cut);
            if left <= 0. {
                break;
            }
        }
        assert!(left <= 0.);
        assert_eq!(cuts, 1);
    }
}
