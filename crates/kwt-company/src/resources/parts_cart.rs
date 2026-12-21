//! One cart per property. A bay address survives reconstruction of the
//! charger entities. Loose parking is in metres on that site's walk grid.
use crate::components::FaultType;
use bevy::prelude::Vec2;
use kwt_engine::faults::Part;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum CartStop {
    #[default]
    Entrance,
    Locker,
    Bay((i32, i32)),
    Parked {
        point: Vec2,
        yaw: f32,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Spare {
    Cable,
    Module,
    Filter,
    Kit,
}

impl From<Part> for Spare {
    fn from(part: Part) -> Self {
        match part {
            Part::Kit => Self::Kit,
            Part::Lead | Part::StolenLead => Self::Cable,
        }
    }
}

impl Spare {
    pub const ALL: [Self; 4] = [Self::Cable, Self::Module, Self::Filter, Self::Kit];

    /// The spare a repair uses. Releases and restarts need none.
    pub fn for_fault(fault: FaultType) -> Option<Self> {
        fault.part().map(Self::from)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Cable => "Cable",
            Self::Module => "Module",
            Self::Filter => "Filter",
            Self::Kit => "Repair kit",
        }
    }

    pub fn missing(self) -> &'static str {
        match self {
            Self::Cable => "No spare cable. Restock at the parts locker.",
            Self::Module => "No spare module. Restock at the parts locker.",
            Self::Filter => "No spare filter. Restock at the parts locker.",
            Self::Kit => "No repair kit. Restock at the parts locker.",
        }
    }
}

/// Loading reserves a spare. Only installation draws inventory and posts
/// the existing parts bill, including any warranty credit.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartsCart {
    pub stop: CartStop,
    stock: [bool; 4],
}

impl Default for PartsCart {
    fn default() -> Self {
        Self {
            stop: CartStop::Entrance,
            stock: [true; 4],
        }
    }
}

impl PartsCart {
    pub fn initial(&self) -> bool {
        *self == Self::default()
    }

    pub fn at(&self, pad: Option<(i32, i32)>) -> bool {
        pad.is_some_and(|p| self.stop == CartStop::Bay(p))
    }

    pub fn has(&self, part: Spare) -> bool {
        self.stock[part as usize]
    }

    pub fn full(&self) -> bool {
        self.stock == [true; 4]
    }

    /// Each case is on board as soon as it reaches its shelf. An
    /// interrupted visit keeps just the cases the operator has loaded.
    pub fn restock(&mut self, part: Spare) -> bool {
        if self.stop != CartStop::Locker || self.has(part) {
            return false;
        }
        self.stock[part as usize] = true;
        true
    }

    pub fn consume(&mut self, part: Spare) {
        debug_assert!(self.has(part));
        self.stock[part as usize] = false;
    }
}

#[test]
fn a_partial_refill_can_leave_the_locker_and_finish_on_a_later_visit() {
    let mut cart = PartsCart::default();
    cart.consume(Spare::Cable);
    cart.consume(Spare::Kit);
    assert!(!cart.restock(Spare::Cable));
    cart.stop = CartStop::Locker;
    assert!(cart.restock(Spare::Cable));
    assert!(!cart.restock(Spare::Cable));
    cart.stop = CartStop::Bay((2, 5));
    assert!(cart.has(Spare::Cable) && !cart.has(Spare::Kit));
    assert!(!cart.restock(Spare::Kit));
    cart.stop = CartStop::Locker;
    assert!(cart.restock(Spare::Kit));
    assert!(cart.full());
}
