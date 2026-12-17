use bevy::prelude::*;

/// The vehicle still occupies its bay while the driver handles the lead.
/// A controller that supports physical handoffs owns this component until
/// the driver has stowed the plug and returned to the vehicle.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectorOperation {
    pub charger: Entity,
    pub phase: PlugPhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlugPhase {
    Fitting,
    Seated,
    /// The driver has tried the release and is waiting for on-site help.
    Stuck,
    Returning,
}

/// Waypoints in seconds from leaving the vehicle. The 3D rig supplies
/// measured path durations. A host without a rig supplies walking times.
#[derive(Clone, Copy, Debug)]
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

/// Progress belongs to the occupant, never to the camera or the socket.
#[derive(Component, Debug)]
pub struct Handoff {
    pub timing: Timing,
    pub cursor: f32,
    check: f32,
    pub powered: bool,
}

impl Handoff {
    pub fn new(timing: Timing) -> Self {
        Self {
            timing,
            cursor: 0.,
            check: 0.,
            powered: false,
        }
    }

    /// Return true only once the lead is docked and the driver is back.
    pub fn advance(&mut self, phase: &mut PlugPhase, dt: f32, release: bool, jammed: bool) -> bool {
        use PlugPhase::*;
        let t = self.timing;
        match *phase {
            Fitting if release => *phase = Returning,
            Fitting => {
                let next = self.cursor + dt;
                self.cursor = next.min(t.seat);
                self.check += (next - t.seat).max(0.);
                if self.check >= CONFIRM {
                    *phase = Seated;
                }
            }
            Seated if release && self.cursor >= t.end => *phase = Returning,
            Seated => self.cursor = (self.cursor + dt).min(t.end),
            Returning => {
                self.cursor = (self.cursor - dt).max(0.);
                if jammed && self.cursor <= t.seat {
                    self.cursor = t.seat;
                    *phase = Stuck;
                }
                return self.cursor == 0.;
            }
            Stuck if !jammed => *phase = Returning,
            Stuck => (),
        }
        false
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
