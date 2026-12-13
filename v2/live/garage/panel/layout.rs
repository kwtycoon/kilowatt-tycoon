//! A strip of positions is punched to the site's full capacity. A new
//! charger fills a spare. A different work order never rearranges the strip.
use super::*;
use kilowatt_tycoon::resources::SiteArchetype;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::live) struct Layout {
    pub site: SiteArchetype,
    pub schedule: Board,
    pub lineup: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            site: SiteArchetype::GasStation,
            schedule: Board::new(2, 2, 0),
            lineup: false,
        }
    }
}

impl Layout {
    pub(in crate::live) fn new(site: SiteArchetype, schedule: Board, gear: &Electrical) -> Self {
        // A dedicated MCS cell needs a wider enclosure even if the
        // property's managed service is smaller than its branch frame.
        let lineup =
            gear.main.bus_amps >= 3000 || gear.branches.iter().any(|b| b.breaker.amps >= 2000);
        Self {
            site,
            schedule,
            lineup,
        }
    }

    pub(in crate::live) fn columns(self) -> usize {
        self.schedule.columns()
    }

    pub(super) fn rows(self) -> usize {
        self.schedule.rows()
    }

    pub(super) fn gutter(self) -> f32 {
        if self.rows() > 1 { 0.298 } else { 0. }
    }

    /// Outside dimensions, including the stainless corner rails. The
    /// clearances around the hinge pins and the hasps don't scale with size.
    pub(in crate::live) fn width(self) -> f32 {
        match (self.columns(), self.lineup) {
            (2, false) => 1.10,
            (2, true) => 1.56,
            (4, false) => 1.88,
            (4, true) => 2.42,
            (6, false) => 2.18,
            (6, true) => 2.66,
            (_, false) => 2.68,
            (_, true) => 3.02,
        }
    }

    pub(in crate::live) fn height(self) -> f32 {
        let base = if self.schedule.slots <= 2 { 1.84 } else { 2.12 };
        if self.lineup { base + 0.13 } else { base }
    }

    pub(in crate::live) fn center(self) -> f32 {
        (self.height() + 0.39) * 0.5
    }

    pub(super) fn row_pitch(self) -> f32 {
        ((self.height() - 1.10) / self.rows() as f32).min(0.477)
    }

    pub(super) fn accent(self) -> u32 {
        use SiteArchetype::*;
        match self.site {
            ParkingLot => 0xc2432f,
            GasStation => 0x197755,
            FleetDepot => 0xe29a25,
            ScooterHub => 0x278e97,
            Marina => 0x176891,
            Dirtworks => 0xca6714,
            Frostpeak => 0x137fac,
            Curbside => 0x16745f,
        }
    }

    pub(super) fn plate(self) -> usize {
        use SiteArchetype::*;
        match self.site {
            ParkingLot => 0,
            GasStation => 1,
            FleetDepot => 2,
            ScooterHub => 3,
            Marina => 4,
            Dirtworks => 5,
            Frostpeak => 6,
            Curbside => 7,
        }
    }

    pub(super) fn plate_rect(self) -> [usize; 4] {
        // A shorter strip alongside the legends leaves the original six labels in place.
        if self.site == SiteArchetype::Curbside {
            [0, 1984, 1024, 64]
        } else if self.site == SiteArchetype::Frostpeak {
            [1024, 2176, 1024, 96]
        } else {
            [0, 1024 + self.plate() * 160, 1024, 160]
        }
    }

    // Only installed positions are actionable. Blank covers still follow
    // the same pitch and share the same rails.
    pub(super) fn slot(self, i: usize) -> Transform {
        let cols = self.columns();
        let bank = if cols >= 6 { 3 } else { 2 };
        let banks = cols / bank;
        let gap = 0.041;
        let width = (self.width() - self.gutter() - 0.237 - gap * (banks - 1) as f32) / cols as f32;
        let height = self.row_pitch();
        let scale = (height / 0.428).min(width / 0.384).min(1.025);
        let col = i % cols;
        let x = self.gutter() * 0.5
            + (col as f32 - (cols - 1) as f32 * 0.5) * width
            + ((col / bank) as f32 - (banks - 1) as f32 * 0.5) * gap;
        let y = (self.rows() - 1) as f32 * 0.5 - (i / cols) as f32;
        let mid = self.height() * 0.5;
        Self::seat(x, mid + y * height, scale)
    }

    fn seat(x: f32, y: f32, scale: f32) -> Transform {
        Transform::from_xyz(x, y, 0.102 + 0.048 * scale).with_scale(Vec3::splat(scale))
    }

    /// The main occupies the metering compartment. An amber lever at
    /// the left of each populated row controls just that horizontal strip.
    pub(in crate::live) fn mount(self, i: usize) -> Transform {
        match self.schedule.switch(i) {
            Circuit::Main => Self::seat(0.277 - self.width() * 0.5, self.height() - 0.312, 0.76),
            Circuit::Row(r) => {
                let at = self.slot(r * self.columns());
                Self::seat(
                    0.249 - self.width() * 0.5,
                    at.translation.y,
                    at.scale.x.min(0.687),
                )
            }
            _ => self.slot(i),
        }
    }

    pub(in crate::live) fn legend(self, i: usize) -> [Vec3; 4] {
        let at = self.mount(i);
        [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
            .map(|(x, y)| at.transform_point(vec3(0.17 * x, 0.15 + 0.066 * y, -0.028)))
    }

    pub(super) fn gauge(self) -> Vec3 {
        vec3(self.width() * 0.5 - 0.242, self.height() - 0.298, 0.157)
    }

    pub(super) fn hinge(self, side: f32) -> Vec3 {
        vec3((self.width() * 0.5 - 0.032) * side, self.center(), 0.333)
    }

    pub(super) fn handle(self, side: f32) -> Vec3 {
        vec3(side * (0.103 - self.width() * 0.5), 0., 0.057)
    }
}
