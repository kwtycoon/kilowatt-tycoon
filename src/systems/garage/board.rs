//! Shared between the work order, the load settlement and the cabinet.
//! Positions are sorted by the numbers on the installed chargers. Spare
//! ways at the end of the panel are never part of a switching operation.
use serde::{Deserialize, Serialize};
use std::ops::Range;
pub mod electrical;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Circuit {
    Bay,
    Branch(usize),
    Row(usize),
    // Old held jobs used "Both". The save reader migrates the old
    // two-unit outage separately and never extends it to the site.
    #[serde(alias = "Both")]
    Main,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Board {
    pub slots: usize,
    pub count: usize,
    pub ticket: usize,
}

impl Default for Board {
    fn default() -> Self {
        Self::new(1, 1, 0)
    }
}

impl Board {
    pub fn new(slots: usize, count: usize, ticket: usize) -> Self {
        Self {
            slots: slots.max(count),
            count,
            ticket,
        }
    }
    pub fn columns(self) -> usize {
        match self.slots {
            0..=4 => 2,
            5..=12 => 4,
            13..=24 => 6,
            _ => 9,
        }
    }
    pub fn rows(self) -> usize {
        self.slots.div_ceil(self.columns())
    }
    /// A single-strip cabinet has no duplicate disconnect beside the main.
    pub fn row_switches(self) -> usize {
        if self.rows() > 1 {
            self.count.div_ceil(self.columns())
        } else {
            0
        }
    }
    pub fn branch(self, i: usize) -> Circuit {
        if i == self.ticket {
            Circuit::Bay
        } else {
            Circuit::Branch(i)
        }
    }
    pub fn range(self, circuit: Circuit) -> Option<Range<usize>> {
        if self.count == 0 || self.ticket >= self.count || self.count > self.slots {
            return None;
        }
        match circuit {
            Circuit::Bay => Some(self.ticket..self.ticket + 1),
            Circuit::Branch(i) if i < self.count && i != self.ticket => Some(i..i + 1),
            Circuit::Main => Some(0..self.count),
            Circuit::Row(r) if r < self.row_switches() => {
                let start = r * self.columns();
                Some(start..start.saturating_add(self.columns()).min(self.count))
            }
            _ => None,
        }
    }
    pub fn feeds(self, circuit: Circuit, index: usize) -> bool {
        self.range(circuit).is_some_and(|r| r.contains(&index))
    }
    /// Indexed handles are the numbered switches, then the main, then the
    /// non-empty rows. The same order is used by 3D hit testing and lights.
    pub fn switch_count(self) -> usize {
        self.count + 1 + self.row_switches()
    }
    pub fn switch(self, index: usize) -> Circuit {
        if index < self.count {
            self.branch(index)
        } else if index == self.count {
            Circuit::Main
        } else {
            Circuit::Row(index - self.count - 1)
        }
    }
    pub fn index(self, circuit: Circuit) -> usize {
        match circuit {
            Circuit::Bay => self.ticket,
            Circuit::Branch(i) => i,
            Circuit::Main => self.count,
            Circuit::Row(i) => self.count + 1 + i,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_the_switches_match_the_installed_directory() {
        for slots in [2, 6, 8, 12, 24, 36] {
            for count in 1..=slots {
                for ticket in 0..count {
                    let b = Board::new(slots, count, ticket);
                    assert_eq!(b.range(Circuit::Main), Some(0..count));
                    assert_eq!(b.range(Circuit::Branch(ticket)), None);
                    assert_eq!(b.range(Circuit::Branch(count)), None);
                    assert_eq!(b.range(Circuit::Row(b.row_switches())), None);
                    for i in 0..b.switch_count() {
                        let c = b.switch(i);
                        assert_eq!(b.index(c), i);
                        assert!(b.range(c).is_some());
                    }
                    if b.rows() > 1 {
                        let all =
                            (0..b.row_switches()).flat_map(|r| b.range(Circuit::Row(r)).unwrap());
                        assert!(all.eq(0..count));
                    }
                }
            }
        }
    }
}
