use bevy::prelude::*;

/// The vehicle still occupies its bay while the driver handles the lead.
/// A controller that supports physical handoffs owns this component until
/// the driver has stowed the plug and returned to the vehicle.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectorOperation {
    pub charger: Entity,
    pub phase: PlugPhase,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlugPhase {
    Fitting,
    Seated,
    /// The driver has tried the release and is waiting for on-site help.
    Stuck,
    Returning,
}

/// Waypoints in seconds from leaving the vehicle. The 3D rig supplies
/// measured path durations. A host without a rig supplies walking times.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug)]
pub struct Timing {
    pub exit: f32,
    pub lift: f32,
    pub take: f32,
    pub cover: f32,
    pub align: f32,
    pub seat: f32,
    pub end: f32,
}

pub const CONFIRM: f32 = 0.62;

impl Timing {
    pub fn new(exit: f32, approach: f32, carry: f32) -> Self {
        let lift = exit + approach + 0.39;
        let take = lift + 0.52;
        let cover = take + carry;
        let align = cover + 1.64;
        let seat = align + 0.61;
        let end = seat + 1.54;
        Self {
            exit,
            lift,
            take,
            cover,
            align,
            seat,
            end,
        }
    }
}

impl ConnectorOperation {
    /// A customer who has already drawn power must disconnect before
    /// switching chargers, including after a temporary outage.
    pub fn should_release(
        &self,
        driver: &crate::driver::Driver,
        powered: &mut bool,
        accepting: bool,
    ) -> bool {
        use crate::driver::DriverState::*;
        *powered |= driver.state == Charging;
        matches!(driver.state, Leaving | Complete | LeftAngry)
            || matches!(driver.handshake, crate::faults::Handshake::Unplug { .. })
            || driver.seeking_after_fault()
            || driver.assigned_charger != Some(self.charger)
            || (driver.state != Charging && (*powered || !accepting))
    }
}

pub const RETRY: f32 = 1.06;

/// Measured points on the host's path. A jam can lengthen the withdrawal
/// stroke. A worn inlet can require a second attempt before confirmation.
pub struct Stroke {
    pub seat: f32,
    pub end: f32,
    pub hold_at: f32,
    pub retry_mark: Option<f32>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default)]
pub struct Latch {
    pub retry: f32,
    pub check: f32,
}

impl Latch {
    /// Stop at every physical boundary, even on a slow frame. While stuck,
    /// the host keeps the latch blocked until any rescue handover is done.
    pub fn advance(
        &mut self,
        phase: &mut PlugPhase,
        cursor: &mut f32,
        path: Stroke,
        dt: f32,
        release: bool,
        blocked: bool,
    ) -> bool {
        use PlugPhase::*;
        match *phase {
            Fitting if release => {
                *self = Self::default();
                *phase = Returning;
            }
            Fitting => {
                let next = *cursor + dt;
                if let Some(mark) = path.retry_mark
                    && self.retry < RETRY
                    && next >= mark
                {
                    self.retry = (self.retry + (next - mark)).min(RETRY);
                    *cursor = mark;
                    return false;
                }
                *cursor = next.min(path.seat);
                self.check = (self.check + (next - path.seat).max(0.)).min(CONFIRM);
                if self.check >= CONFIRM {
                    *phase = Seated;
                }
            }
            // Even a short charge must give the occupant time to step away.
            Seated if release && *cursor >= path.end => *phase = Returning,
            Seated => *cursor = (*cursor + dt).min(path.end),
            Returning => {
                *cursor = (*cursor - dt).max(0.);
                if blocked && *cursor <= path.hold_at {
                    *cursor = path.hold_at;
                    *phase = Stuck;
                }
                return *phase == Returning && *cursor == 0.;
            }
            Stuck => {
                *cursor = path.hold_at;
                if !blocked {
                    *phase = Returning;
                }
            }
        }
        false
    }
}

/// Progress belongs to the occupant, never to the camera or the socket.
#[derive(serde::Serialize, serde::Deserialize, Clone, Component, Debug)]
pub struct Handoff {
    pub timing: Timing,
    pub cursor: f32,
    latch: Latch,
    pub powered: bool,
}

impl Handoff {
    pub fn new(timing: Timing) -> Self {
        Self {
            timing,
            cursor: 0.,
            latch: Latch::default(),
            powered: false,
        }
    }

    /// Return true only once the lead is docked and the driver is back.
    pub fn advance(&mut self, phase: &mut PlugPhase, dt: f32, release: bool, jammed: bool) -> bool {
        self.latch.advance(
            phase,
            &mut self.cursor,
            Stroke {
                seat: self.timing.seat,
                end: self.timing.end,
                hold_at: self.timing.seat,
                retry_mark: None,
            },
            dt,
            release,
            jammed,
        )
    }

    pub fn stage(&self, phase: PlugPhase) -> &'static str {
        let t = self.timing;
        let c = self.cursor;
        match phase {
            PlugPhase::Stuck => "stuck",
            PlugPhase::Seated => "seated",
            PlugPhase::Returning if c >= t.seat => "retrieve",
            PlugPhase::Returning if c >= t.align => "extract",
            PlugPhase::Returning if c >= t.take => "return_lead",
            PlugPhase::Returning if c >= t.lift => "dock",
            PlugPhase::Returning if c >= t.exit => "walk_back",
            PlugPhase::Returning => "board",
            _ if c < t.exit => "parked",
            _ if c < t.lift => "approach",
            _ if c < t.take => "lift",
            _ if c < t.cover => "carry",
            _ if c < t.align => "open_cover",
            _ if c < t.seat => "insert",
            _ => "check",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_interrupted_walk_never_seats_and_has_to_return() {
        let mut action = Handoff::new(Timing::new(2., 1., 1.));
        let mut phase = PlugPhase::Fitting;
        action.advance(&mut phase, 3., false, false);
        assert!(!action.advance(&mut phase, 1., true, false));
        assert_eq!(phase, PlugPhase::Returning);
        assert!(!action.advance(&mut phase, 2., true, false));
        assert!(action.advance(&mut phase, 1., true, false));
    }
}

#[cfg(test)]
mod release_tests {
    use super::*;
    #[test]
    fn a_large_tick_cannot_skip_confirmation_or_free_a_jammed_plug() {
        let mut action = Handoff::new(Timing::new(2., 1., 1.));
        let mut phase = PlugPhase::Fitting;
        let seat = action.timing.seat;
        assert!(!action.advance(&mut phase, seat, false, false));
        assert_eq!(phase, PlugPhase::Fitting);
        assert!(!action.advance(&mut phase, 5., false, false));
        assert_eq!(phase, PlugPhase::Seated);
        for _ in 0..4 {
            assert!(!action.advance(&mut phase, 50., true, true));
        }
        assert_eq!(phase, PlugPhase::Stuck);
        assert_eq!(action.cursor, seat);
        assert!(!action.advance(&mut phase, 50., true, false));
        assert_eq!(phase, PlugPhase::Returning);
        assert!(action.advance(&mut phase, 50., true, false));
    }
}
