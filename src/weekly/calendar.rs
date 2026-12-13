//! The week fixes the lot, tools, operator, weather and customer manifest.
//! All variations come from the UTC Monday, not the machine or attempt count.

use chrono::{Datelike, Days, NaiveDate};

use crate::{
    components::{PatienceLevel, VehicleType},
    resources::{
        CharacterKind, ChargerPadType, DAY_LENGTH_SECONDS, DriverData, DriverSchedule,
        EnvironmentState, SiteArchetype, SiteState, Weather, WeatherType,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WeeklyChoice {
    #[default]
    Current,
    /// Number of UTC weeks before the current week, starting at one.
    Practice(u8),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Challenge {
    pub choice: WeeklyChoice,
    pub week: String,
    pub title: &'static str,
    pub site: &'static str,
    pub archetype: SiteArchetype,
    pub operator: CharacterKind,
    pub description: &'static str,
    pub starting_cash: i32,
    /// Total departures over all three days.
    pub target: u32,
    pub(super) monday: NaiveDate,
}

struct Station {
    name: &'static str,
    title: &'static str,
    operator: CharacterKind,
    description: &'static str,
    budget: i32,
    kva: f32,
    transformer: Option<(i32, i32)>,
    /// TMX pad coordinates, using the same grid as player placement.
    pads: &'static [(i32, i32)],
    model: ChargerPadType,
    /// Bookings per wave on each game day.
    daily: [u32; 3],
}

fn station(archetype: SiteArchetype) -> Station {
    use CharacterKind::*;
    use ChargerPadType::*;
    use SiteArchetype::*;
    match archetype {
        Curbside => Station {
            name: "Canal Street",
            title: "Café regulars",
            operator: Raccoon,
            description: "Four curbside bays share 50 kVA. Add a Level 2 post on days two and three. Departures at 9 AM, 3 PM and 9 PM.",
            budget: 10_000,
            kva: 50.,
            transformer: None,
            pads: &[(6, 5), (9, 3)],
            model: L2,
            daily: [2, 3, 4],
        },
        Frostpeak => Station {
            name: "Frostpeak Resort",
            title: "First chair",
            operator: Mallard,
            description: "Cars and snowmobiles need separate bays. Add a car charger on day two and a trail charger on day three. Departures at 9 AM, 3 PM and 9 PM.",
            budget: 90_000,
            kva: 180.,
            transformer: Some((1, 7)),
            pads: &[(7, 7), (9, 12)],
            model: DCFC50,
            daily: [2, 3, 4],
        },
        Dirtworks => Station {
            name: "Dirtworks Depot",
            title: "Back to the pit",
            operator: Ant,
            description: "Each shift brings more machines back from the pit. Add a 150 kW dispenser on days two and three. Departures at 9 AM and 9 PM.",
            budget: 175_000,
            kva: 475.,
            transformer: Some((1, 9)),
            pads: &[(8, 10), (12, 10)],
            model: DCFC150,
            daily: [2, 3, 4],
        },
        Marina => Station {
            name: "Breakwater Marina",
            title: "Regatta weekend",
            operator: Mallard,
            description: "Boats and RVs share 150 kVA. Add a 50 kW slip charger for day two and an RV charger for day three. Check cable wear. Departures at 9 AM and 9 PM.",
            budget: 90_000,
            kva: 150.,
            transformer: Some((2, 9)),
            pads: &[(10, 13), (11, 8)],
            model: DCFC50,
            daily: [2, 3, 4],
        },
        ParkingLot => Station {
            name: "First Street Station",
            title: "The commuter rush",
            operator: Raccoon,
            description: "Two cars per wave today, four by day three. Add Level 2 plugs to the 48 kVA lot. Departures at 9 AM, 3 PM and 9 PM.",
            budget: 10_000,
            kva: 48.,
            transformer: None,
            pads: &[(4, 5), (8, 9)],
            model: L2,
            daily: [2, 3, 4],
        },
        GasStation => Station {
            name: "QuickCharge Express",
            title: "Holiday traffic",
            operator: Raccoon,
            description: "One fast charger, two bays and a 125 kVA connection. From day two each SUV brings a pickup. Departures at 9 AM, 3 PM and 9 PM.",
            budget: 65_000,
            kva: 125.,
            transformer: Some((14, 1)),
            pads: &[(2, 1)],
            model: DCFC50,
            daily: [1, 2, 2],
        },
        FleetDepot => Station {
            name: "Central Fleet Plaza",
            title: "Shift change",
            operator: Ant,
            description: "Buses and tractors need up to four fast chargers per wave. Balance their load on a 450 kVA grid. Departures at 9 AM, 3 PM and 9 PM.",
            budget: 175_000,
            kva: 450.,
            transformer: Some((4, 6)),
            pads: &[(2, 16), (4, 16)],
            model: DCFC150,
            daily: [2, 3, 4],
        },
        ScooterHub => Station {
            name: "Scooter Alley",
            title: "The lunch delivery run",
            operator: Ant,
            description: "Three riders per wave today, six by day three. Use Level 2 plugs for every scooter and motorcycle. Departures at 9 AM, 3 PM and 9 PM.",
            budget: 14_000,
            kva: 72.,
            transformer: None,
            pads: &[(3, 7), (5, 7), (9, 7)],
            model: L2,
            daily: [3, 4, 6],
        },
    }
}

#[derive(Clone, Copy)]
pub(super) struct Wave {
    hour: u8,
    pub label: &'static str,
}

impl Wave {
    pub fn cutoff(&self) -> f32 {
        f32::from(self.hour) * 3600.
    }
}

pub(super) const WAVES: [Wave; 3] = [
    Wave {
        hour: 9,
        label: "9 AM",
    },
    Wave {
        hour: 15,
        label: "3 PM",
    },
    Wave {
        hour: 21,
        label: "9 PM",
    },
];

// A boat must also back out of its slip and clear the fairway before
// another boat can claim it. Schedule two heats twelve hours apart.
fn waves(site: SiteArchetype) -> &'static [Wave] {
    const TWO_SHIFTS: [Wave; 2] = [WAVES[0], WAVES[2]];
    if matches!(site, SiteArchetype::Marina | SiteArchetype::Dirtworks) {
        &TWO_SHIFTS
    } else {
        &WAVES
    }
}

#[derive(Debug)]
pub(super) struct Departure {
    pub id: String,
    pub vehicle: VehicleType,
    arrival: f32,
    cutoff: f32,
    promised: f32,
    paid: bool,
}

impl Departure {
    pub fn pending(&self) -> bool {
        !self.paid
    }

    pub fn due(&self, wave: &Wave) -> bool {
        !self.paid && self.cutoff == wave.cutoff()
    }

    pub fn accept(&mut self, now: f32, delivered: f32) -> bool {
        if self.paid
            || !(self.arrival..=self.cutoff).contains(&now)
            || !delivered.is_finite()
            || delivered < self.promised
        {
            return false;
        }
        self.paid = true;
        true
    }
}

impl Challenge {
    pub(super) fn for_date(date: NaiveDate, choice: WeeklyChoice) -> Self {
        let previous = match choice {
            WeeklyChoice::Current => 0,
            WeeklyChoice::Practice(n) => u64::from(n),
        };
        let monday =
            date - Days::new(u64::from(date.weekday().num_days_from_monday()) + 7 * previous);
        let sunday = monday + Days::new(6);
        let start_format = if monday.year() == sunday.year() {
            "%b %-d"
        } else {
            "%b %-d, %Y"
        };
        let end_format = if monday.month() == sunday.month() {
            "%-d, %Y"
        } else {
            "%b %-d, %Y"
        };
        let week = format!(
            "{}–{}",
            monday.format(start_format),
            sunday.format(end_format)
        );
        // Continuous weeks avoid a repeated or missing round at New Year.
        let opening = NaiveDate::from_ymd_opt(2026, 12, 14).expect("calendar anchor");
        let index = (monday - opening).num_weeks();
        let rotation = [
            SiteArchetype::Marina,
            SiteArchetype::ParkingLot,
            SiteArchetype::FleetDepot,
            SiteArchetype::GasStation,
            SiteArchetype::ScooterHub,
            SiteArchetype::Dirtworks,
            SiteArchetype::Frostpeak,
            SiteArchetype::Curbside,
        ];
        // Keep pre-launch practice weeks on their original five-map calendar.
        let period = if index < 0 { 5 } else { rotation.len() as i64 };
        let archetype = rotation[index.rem_euclid(period) as usize];
        let specification = station(archetype);
        Self {
            choice,
            monday,
            week,
            title: specification.title,
            site: specification.name,
            archetype,
            operator: specification.operator,
            description: specification.description,
            starting_cash: specification.budget,
            target: specification.daily.iter().sum::<u32>() * waves(archetype).len() as u32,
        }
    }

    pub(super) fn mode(&self) -> &'static str {
        match self.choice {
            WeeklyChoice::Current => "Weekly",
            WeeklyChoice::Practice(_) => "Practice",
        }
    }

    pub(super) fn equip(&self, site: &mut SiteState) -> Result<(), String> {
        let plan = station(self.archetype);
        if site.archetype != self.archetype || site.name != plan.name {
            return Err("Weekly map does not match its station.".to_owned());
        }
        site.grid_capacity_kva = plan.kva;
        // Leave headroom on the two busiest grids. Full power at all four
        // dispensers can otherwise starve the last arrival under FCFS.
        if matches!(
            self.archetype,
            SiteArchetype::Marina | SiteArchetype::FleetDepot | SiteArchetype::Dirtworks
        ) {
            site.service_strategy.target_power_density = 0.7;
        }
        if let Some((x, y)) = plan.transformer {
            site.grid.place_transformer(x, y, 500.)?;
        }
        for &(x, y) in plan.pads {
            let (bx, by) = site
                .grid
                .charger_bay_for_pad(x, y)
                .ok_or("Weekly charging pad is blocked.")?;
            site.grid.place_charger(bx, by, plan.model)?;
        }
        let validation = site.grid.validate_for_open();
        if !validation.can_open {
            return Err(validation.issues.join(". "));
        }
        Ok(())
    }

    fn seed(&self) -> u32 {
        self.monday.num_days_from_ce().div_euclid(7).unsigned_abs()
    }

    /// A fixed buyer at each screen lets the player adjust the asking price
    /// without rerolling a lottery by rebuilding the same dispenser.
    pub(super) fn ad_bid(&self, x: i32, y: i32) -> f32 {
        let percentile = (self.seed() * 17 + x.unsigned_abs() * 41 + y.unsigned_abs() * 53) % 100;
        (percentile as f32 + 0.5) / 100.
    }

    pub(super) fn forecast(&self, day: u32) -> EnvironmentState {
        use WeatherType::*;
        let options = [(Sunny, 76.), (Overcast, 68.), (Rainy, 62.), (Sunny, 81.)];
        let period = |n| options[((self.seed() + n) as usize) % options.len()];
        let (current_weather, temperature_f) = period(day);
        EnvironmentState {
            weather: Weather {
                current_weather,
                temperature_f,
                forecast: [period(day + 1).0, period(day + 2).0],
            },
            // No weather or news reroll until tomorrow's new forecast.
            last_weather_change: DAY_LENGTH_SECONDS,
            last_news_change: DAY_LENGTH_SECONDS,
            ..Default::default()
        }
    }

    pub(super) fn schedule(&self, day: u32) -> (DriverSchedule, Vec<Departure>) {
        let mut schedule = DriverSchedule {
            scenario_id: format!("weekly-{}-{day}", self.monday),
            name: self.title.to_owned(),
            duration_game_seconds: DAY_LENGTH_SECONDS,
            ..Default::default()
        };
        let mut manifest = Vec::new();
        let count = station(self.archetype).daily[day as usize - 1];
        let lead_hours = if waves(self.archetype).len() == 2 {
            8.5
        } else if self.archetype == SiteArchetype::Curbside && count == 4 {
            // The far curb clears last. Give the full street an extra
            // half hour to park and connect before the departure deadline.
            6.5
        } else if self.archetype == SiteArchetype::ScooterHub && count == 6 {
            // On a full row the last motorcycle waits for the five
            // riders ahead to park and plug in. Start the convoy earlier
            // without shortening the gaps, the charge or the delivery run.
            6.5
        } else {
            6.
        };
        for (wave_index, wave) in waves(self.archetype).iter().enumerate() {
            for slot in 0..count {
                let number = wave_index as u32 * count + slot + 1;
                let id = format!("weekly-{day}-{number:02}");
                let (vehicle, name, kwh) = self.customer(day, slot, number);
                // Let each customer clear the entrance before the next one.
                // The real driver system handles any remaining queuing.
                let arrival = wave.cutoff() - lead_hours * 3600. + slot as f32 * 9. * 60.;
                manifest.push(Departure {
                    id: id.clone(),
                    vehicle,
                    arrival,
                    cutoff: wave.cutoff(),
                    promised: kwh,
                    paid: false,
                });
                // IDs start in (y, x) order, then increment for each new
                // dispenser. The marina starts with an RV and a boat bay.
                // Sold, occupied or incompatible pads trigger normal routing.
                let pad = if self.archetype == SiteArchetype::Marina && slot < 2 {
                    2 - slot
                } else {
                    slot + 1
                };
                schedule.drivers.push(DriverData {
                    max_charge_kw: None,
                    arrival_soc: None,
                    inlet: None,
                    id,
                    evcc_id: Some(format!("02{:06X}{day:02X}{number:02X}", self.seed())),
                    vehicle,
                    vehicle_name: name.to_string(),
                    arrival_time: arrival,
                    target_charger: Some(format!("chg_{pad:02}")),
                    patience: PatienceLevel::High,
                    charge_needed_kwh: kwh,
                    notes: format!("Charged by {:02}:00", wave.hour),
                });
            }
        }
        (schedule, manifest)
    }

    fn customer(&self, day: u32, slot: u32, number: u32) -> (VehicleType, &'static str, f32) {
        use SiteArchetype::*;
        use VehicleType::*;
        let variation = ((self.seed() + number * 3 + day) % 7) as f32;
        let even = slot.is_multiple_of(2);
        match self.archetype {
            Frostpeak if even => (Suv, "Kia EV9", 32. + variation),
            Frostpeak => (Snowmobile, "Taiga Nomad", 10. + variation),
            Dirtworks => match (number - 1) % 4 {
                0 => (HaulTruck, "Volvo A40 Electric", 170. + variation * 5.),
                1 => (WheelLoader, "Volvo L120 Electric", 82. + variation * 4.),
                2 => (Excavator, "Volvo EC230 Electric", 105. + variation * 5.),
                _ => (Bulldozer, "Lumina ML6", 116. + variation * 3.),
            },
            Marina if even => (Speedboat, "Arc Sport", 48. + variation * 2.),
            Marina => (CamperVan, "Volkswagen ID. Buzz", 36. + variation * 2.),
            // Café regulars top up between errands, leaving time to unplug
            // and clear the narrow street before the next group pulls in.
            Curbside if even => (Compact, "Hyundai Kona Electric", 8. + variation),
            Curbside => (Sedan, "Hyundai Ioniq 6", 10. + variation),
            ParkingLot if even => (Compact, "Mini Cooper SE", 14. + variation),
            ParkingLot => (Sedan, "Hyundai Ioniq 6", 18. + variation),
            GasStation if even => (Suv, "Kia EV9", 48. + variation * 3.),
            GasStation => (Pickup, "Ford F-150 Lightning", 68. + variation * 3.),
            FleetDepot if even => (Bus, "New Flyer Xcelsior", 164. + variation * 6.),
            FleetDepot => (Tractor, "Fendt e107 Vario", 46. + variation * 3.),
            ScooterHub if slot % 3 == 2 => (Motorcycle, "Zero SR/F", 5. + variation),
            // A scooter takes about 1 kW, so riders top up a third of the pack.
            ScooterHub => (Scooter, "Vespa Elettrica", 1.2 + variation * 0.1),
        }
    }
}
