//! A site's data links. Each charger reaches the site's 2.4 GHz network,
//! and masts carry that network to the internet over mobile connections. The
//! charging lead has its own link to the car (see cable.rs). Positions are
//! metres relative to the lot centre, +Y up and +Z south, as in
//! SiteProjection. See spec/RF.md for the link budget, assumptions and checks.
use crate::{
    charger::Charger,
    driver::{Driver, DriverState, MovementPhase, VehicleMovement},
    grid::{
        AmenityType, SiteGrid, StructureSize, TileContent,
        geometry::{
            ROOF_HEIGHT_M, ROOF_OVERHANG_M, SiteProjection, transformer_size_m, wall_size_m,
        },
    },
    site::{BelongsToSite, CampaignLocation, SiteId},
};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use std::collections::BTreeMap;

mod cable;
mod outage;
mod path;
use outage::Outages;
use path::Obstacle;

/// What the host knows about the site at this moment.
pub struct RadioConditions {
    pub location: CampaignLocation,
    pub temperature_f: f32,
    /// Local hour, for background noise.
    pub hour: u32,
    /// Seconds since the simulation began.
    pub now: f32,
    /// Turns on random outages. Without it, only a poor signal takes a
    /// charger offline. Scripted stations rely on that.
    pub seed: Option<[u8; 32]>,
}

/// Find every obstacle and noise source before sampling any receivers.
/// Positions are local to the site's root, even when several lots share one
/// world.
#[derive(SystemParam)]
pub struct RadioSources<'w, 's, O: Send + Sync + 'static> {
    chargers: Query<'w, 's, (&'static mut Charger<O>, &'static BelongsToSite)>,
    drivers: Query<
        'w,
        's,
        (
            &'static Driver,
            Option<&'static VehicleMovement>,
            &'static BelongsToSite,
            &'static Transform,
        ),
    >,
}

impl<O: Send + Sync + 'static> RadioSources<'_, '_, O> {
    /// Returns the number of vehicles still on the lot.
    pub fn scan(
        &mut self,
        site: SiteId,
        grid: &SiteGrid,
        rf: &mut RfEnvironment,
        conditions: RadioConditions,
    ) -> usize {
        let outages = conditions.seed.map(|seed| Outages {
            seed,
            site,
            columns: grid.width,
            now: conditions.now,
        });
        rf.begin(grid, &conditions, outages.as_ref());
        let mut count = 0;
        for (driver, motion, owner, pose) in &self.drivers {
            if owner.site_id != site
                || matches!(driver.state, DriverState::LeftAngry | DriverState::Leaving)
            {
                continue;
            }
            count += 1;
            // A moving vehicle only crosses a link for a second or two.
            if motion.is_some_and(|m| m.phase == MovementPhase::Parked) {
                let at = rf.projection.scene(pose.translation.truncate(), 0.).xz();
                // At a charger it faces the charger, however it drove in.
                // The 3D game draws it that way too.
                let charger = driver.assigned_bay.and_then(|(x, y)| {
                    let (px, py) = grid.get_tile(x, y)?.linked_charger_pad?;
                    Some(vec2((px - x) as f32, (py - y) as f32).normalize())
                });
                let facing = charger
                    .filter(|_| !driver.vehicle_type.pulls_through())
                    .unwrap_or((pose.rotation * Vec3::Y).truncate());
                let body = Obstacle::parked(driver.vehicle_type, at, vec2(facing.x, -facing.y));
                rf.obstacles.extend(body);
            }
        }
        // Entity iteration can change after restoring an installation. The
        // saved snapshot must not.
        rf.obstacles.sort_unstable_by(|a, b| {
            (a.min.x.total_cmp(&b.min.x))
                .then(a.min.y.total_cmp(&b.min.y))
                .then(a.height.total_cmp(&b.height))
        });
        for (mut unit, owner) in &mut self.chargers {
            if owner.site_id == site
                && let Some(pad) = unit.grid_position
            {
                let link = rf.measure(pad, outages.as_ref());
                if unit.link != link {
                    unit.link = link;
                }
            }
        }
        count
    }
}

impl CampaignLocation {
    /// A game day can take just 30 seconds. Keep outages occasional even
    /// when a company is operating all eight sites at once.
    const fn mobile_outage_chance(self) -> f32 {
        match self {
            Self::BreakwaterMarina | Self::DirtworksDepot | Self::FrostpeakResort => 0.12,
            _ => 0.05,
        }
    }
}

const BANDWIDTH_HZ: f32 = 20e6;
const NOISE_FIGURE_DB: f32 = 7.;
const WAVELENGTH_M: f32 = 299_792_458. / 2.4e9;
const RADIO_HEIGHT: f32 = 1.3;
const MAST_HEIGHT: f32 = 5.;
const GATEWAY_EIRP_DBM: f32 = 12.;
const BOOSTER_EIRP_DBM: f32 = 16.;
/// The slowest Wi-Fi rate still gets through at this level.
const REQUIRED_SINR_DB: f32 = 2.;

/// Width, height and depth of the container drawn on its 2 × 2 pad.
const BATTERY_M: Vec3 = vec3(6., 2.9, 3.5);

fn mw(dbm: f32) -> f32 {
    10_f32.powf(dbm / 10.)
}

fn dbm(mw: f32) -> f32 {
    10. * mw.log10()
}

// Input-referred kTB noise with a receiver noise figure specified at 290 K.
fn receiver_noise_mw(ambient_k: f32) -> f32 {
    let receiver_k = 290. * (10_f32.powf(NOISE_FIGURE_DB / 10.) - 1.);
    1.380_649e-23 * (ambient_k + receiver_k) * BANDWIDTH_HZ * 1000.
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RfReading {
    /// Power of the strongest usable station radio.
    pub signal_dbm: f32,
    /// Receiver noise plus co-channel interference in the same bandwidth.
    pub noise_dbm: f32,
    /// Loss behind the worst obstacle on the selected radio path.
    pub blocked_db: f32,
}

impl RfReading {
    fn with_radio(mut self, source: Source, at: Vec3, obstacles: &[Obstacle]) -> Self {
        let loss = path::loss_db(source.position, at, obstacles);
        let signal_dbm = dbm(source.received(at)) - loss;
        if signal_dbm > self.signal_dbm {
            self.signal_dbm = signal_dbm;
            self.blocked_db = loss;
        }
        self
    }

    pub fn sinr_db(self) -> f32 {
        self.signal_dbm - self.noise_dbm
    }

    pub fn bars(self) -> u8 {
        [0., 10., 20., 30.]
            .into_iter()
            .filter(|&db| self.sinr_db() > db)
            .count() as u8
    }
}

/// Whether a charger can reach its management system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum LinkState {
    #[default]
    Online,
    /// Connected at one bar or less. It can drop out at any time.
    Weak,
    /// Charging carries on. Fault reports and remote commands do not.
    Offline,
}

impl LinkState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Online => "Online",
            Self::Weak => "Weak",
            Self::Offline => "Offline",
        }
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Link {
    reading: RfReading,
    dropped: bool,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Source {
    position: Vec3,
    mw_at_one_metre: f32,
}

impl Source {
    fn radio(position: Vec3, eirp_dbm: f32) -> Self {
        // Friis, unity receive gain. The link switches to the strongest
        // access point instead of summing copies of the same signal.
        Self {
            position,
            mw_at_one_metre: mw(eirp_dbm) * (WAVELENGTH_M / (4. * std::f32::consts::PI)).powi(2),
        }
    }

    fn received(self, at: Vec3) -> f32 {
        // Avoid extrapolating a point radiator through its own enclosure.
        self.mw_at_one_metre / self.position.distance_squared(at).max(1.)
    }
}

/// The weakest receiver can change when a booster is added.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RfCoverage {
    pub pad: Option<(i32, i32)>,
    pub weakest: RfReading,
    pub above_target: usize,
    pub total: usize,
}

/// One scan of the site, shared by both renderers and the simulation.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RfEnvironment {
    projection: SiteProjection,
    gateway: Source,
    boosters: Vec<Source>,
    interference: Vec<Source>,
    obstacles: Vec<Obstacle>,
    background_mw: f32,
    #[serde(with = "pad_links")]
    links: BTreeMap<(i32, i32), Link>,
    /// No mast has a working mobile connection.
    pub internet_down: bool,
}

// JSON objects cannot use pad coordinates as keys. A stable order also
// keeps two observations of the same RF scan byte-for-byte reproducible.
mod pad_links {
    use super::{BTreeMap, Link};
    use serde::{Deserialize, Deserializer, Serializer};
    type Links = BTreeMap<(i32, i32), Link>;
    pub(super) fn serialize<S: Serializer>(links: &Links, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(links.iter())
    }
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Links, D::Error> {
        let rows = Vec::<((i32, i32), Link)>::deserialize(d)?;
        Ok(rows.into_iter().collect())
    }
}

impl Default for RfEnvironment {
    fn default() -> Self {
        Self {
            projection: SiteProjection { center: Vec2::ZERO },
            gateway: Source::radio(Vec3::Y * MAST_HEIGHT, GATEWAY_EIRP_DBM),
            boosters: default(),
            interference: default(),
            obstacles: default(),
            background_mw: receiver_noise_mw(290.) + mw(-92.),
            links: default(),
            internet_down: false,
        }
    }
}

impl RfEnvironment {
    pub fn sample(&self, at: Vec3) -> RfReading {
        // Independent interferers add in linear power, never in dBm.
        let noise = self
            .interference
            .iter()
            .fold(self.background_mw, |sum, source| {
                let loss = path::loss_db(source.position, at, &self.obstacles);
                sum + source.received(at) * if loss > 0. { mw(-loss) } else { 1. }
            });
        let base = RfReading {
            signal_dbm: f32::NEG_INFINITY,
            noise_dbm: dbm(noise),
            blocked_db: 0.,
        };
        self.boosters.iter().fold(
            base.with_radio(self.gateway, at, &self.obstacles),
            |best, &source| best.with_radio(source, at, &self.obstacles),
        )
    }

    fn mast(&self, (x, y): (i32, i32), eirp_dbm: f32) -> Source {
        let ground = SiteGrid::grid_to_world(x, y);
        Source::radio(self.projection.scene(ground, MAST_HEIGHT), eirp_dbm)
    }

    pub fn booster_count(&self) -> usize {
        self.boosters.len()
    }

    pub fn charger(&self, pad: Option<(i32, i32)>) -> RfReading {
        pad.and_then(|p| self.links.get(&p).map(|link| link.reading))
            .unwrap_or_else(|| self.sample(self.receiver(pad)))
    }

    /// A charger without a pad has no radio path to model and stays online.
    pub fn link(&self, pad: Option<(i32, i32)>) -> LinkState {
        match pad.and_then(|p| self.links.get(&p)) {
            Some(link) if link.dropped || self.internet_down => LinkState::Offline,
            Some(link) if link.reading.bars() < 2 => LinkState::Weak,
            _ => LinkState::Online,
        }
    }

    /// Chargers that can reach their management system, weak links included.
    pub fn online(&self) -> usize {
        let pads = self.links.keys().copied();
        pads.filter(|&p| self.link(Some(p)) != LinkState::Offline)
            .count()
    }

    /// With no chargers, show a reference reading at the lot centre.
    pub fn coverage(&self) -> RfCoverage {
        self.summarize(None)
    }

    /// Reuse the parked vehicles and noise of the last scan. Test the new
    /// radio at every pad without changing the site or stacking transmit powers.
    pub fn preview_booster(&self, position: (i32, i32)) -> RfCoverage {
        self.summarize(Some(self.mast(position, BOOSTER_EIRP_DBM)))
    }

    fn summarize(&self, extra: Option<Source>) -> RfCoverage {
        let projected = |pad, reading: RfReading| {
            extra.map_or(reading, |mast| {
                reading.with_radio(mast, self.receiver(pad), &self.obstacles)
            })
        };
        let mut above_target = 0;
        let worst = self
            .links
            .iter()
            .map(|(&p, link)| {
                let reading = projected(Some(p), link.reading);
                above_target += usize::from(reading.bars() >= 3);
                (p, reading)
            })
            .min_by(|(a, x), (b, y)| x.sinr_db().total_cmp(&y.sinr_db()).then(a.cmp(b)));
        let (pad, weakest) = worst.map_or_else(
            || (None, projected(None, self.charger(None))),
            |(p, r)| (Some(p), r),
        );
        RfCoverage {
            pad,
            weakest,
            above_target,
            total: self.links.len(),
        }
    }

    fn receiver(&self, pad: Option<(i32, i32)>) -> Vec3 {
        pad.map_or(Vec3::Y * RADIO_HEIGHT, |(x, y)| {
            self.projection
                .scene(SiteGrid::grid_to_world(x, y), RADIO_HEIGHT)
        })
    }

    /// Forget sold chargers. The next one on a pad starts with its own link.
    #[cfg(feature = "northstar")]
    pub(crate) fn retain(&mut self, pads: &[(i32, i32)]) {
        self.links.retain(|pad, _| pads.contains(pad));
    }

    fn begin(&mut self, grid: &SiteGrid, conditions: &RadioConditions, outages: Option<&Outages>) {
        self.projection.center = SiteGrid::footprint_center(0, 0, grid.width, grid.height);
        self.gateway = self.mast(grid.entry_pos, GATEWAY_EIRP_DBM);
        // Tiles come from a hash map, in no particular order.
        let mut masts: Vec<_> = grid
            .iter_tiles()
            .filter(|(_, tile)| tile.content == TileContent::BoosterPad)
            .map(|(at, _)| at)
            .collect();
        masts.sort_unstable();
        self.boosters = (masts.iter())
            .map(|&at| self.mast(at, BOOSTER_EIRP_DBM))
            .collect();
        // Every mast has its own mobile connection. The site loses the
        // internet only while all of them are down.
        masts.push(grid.entry_pos);
        let chance = conditions.location.mobile_outage_chance();
        self.internet_down = outages.is_some_and(|o| masts.iter().all(|&at| o.mobile(at, chance)));
        self.links.clear();
        self.interference.clear();
        self.obstacles.clear();
        let ambient_k = (conditions.temperature_f - 32.) / 1.8 + 273.15;
        let traffic_dbm = match conditions.hour {
            7..=8 | 17..=18 => -86.,
            6 | 9..=16 | 19..=20 => -89.,
            _ => -92.,
        };
        self.background_mw = receiver_noise_mw(ambient_k) + mw(traffic_dbm);

        // Time-averaged, in-band interference levels at 1 m are gameplay
        // parameters. They are not measurements of any particular device.
        for &(x, y, kind) in &grid.amenities {
            let center = SiteGrid::multi_tile_center(x, y, kind.size());
            let position = self.projection.scene(center, 3.);
            self.obstacles.push(Obstacle::centered(
                position.xz(),
                wall_size_m(kind.size().dimensions()) + ROOF_OVERHANG_M,
                ROOF_HEIGHT_M,
            ));
            let level = match kind {
                AmenityType::WifiRestrooms => -61.,
                AmenityType::LoungeSnacks => -59.,
                AmenityType::Restaurant => -57.,
                AmenityType::DriverRestLounge => continue,
            };
            self.interference.push(Source {
                position,
                mw_at_one_metre: mw(level),
            });
        }
        let transformers = (grid.transformers.iter()).map(|t| (t.pos, transformer_size_m(t.kva)));
        let batteries = grid.battery_positions.iter().map(|&p| (p, BATTERY_M));
        for ((x, y), size) in transformers.chain(batteries) {
            let center = SiteGrid::multi_tile_center(x, y, StructureSize::TwoByTwo);
            let at = self.projection.scene(center, 0.).xz();
            self.obstacles
                .push(Obstacle::centered(at, size.xz(), size.y));
        }
    }

    fn measure(&mut self, pad: (i32, i32), outages: Option<&Outages>) -> LinkState {
        let reading = self.sample(self.receiver(Some(pad)));
        let swing = outages.map_or(0., |o| o.swing_db(pad));
        let dropped = reading.sinr_db() + swing < REQUIRED_SINR_DB;
        self.links.insert(pad, Link { reading, dropped });
        self.link(Some(pad))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{driver::VehicleType, grid::ChargerPadType};
    use bevy::ecs::system::RunSystemOnce;

    const PAD: (i32, i32) = (12, 6);

    fn near(actual: f32, reference: f32) {
        assert!((actual - reference).abs() < 0.01, "{actual} vs {reference}");
    }

    fn at(hour: u32) -> RadioConditions {
        RadioConditions {
            location: CampaignLocation::FirstStreetStation,
            temperature_f: 75.,
            hour,
            now: 0.,
            seed: None,
        }
    }

    /// The entrance is 48 m west of the pad. A vehicle in the bay between
    /// them faces the charger.
    fn reference(kind: Option<VehicleType>, grid: &SiteGrid) -> RfEnvironment {
        let mut rf = RfEnvironment::default();
        rf.begin(grid, &at(0), None);
        let bay = rf.projection.scene(SiteGrid::grid_to_world(11, 6), 0.).xz();
        rf.obstacles
            .extend(kind.and_then(|k| Obstacle::parked(k, bay, Vec2::X)));
        rf.measure(PAD, None);
        rf
    }

    fn lot() -> SiteGrid {
        let mut grid = SiteGrid::new(16, 12);
        grid.entry_pos = (0, 6);
        grid
    }

    #[test]
    fn power_units_and_free_space_reference_points() {
        near(mw(0.), 1.);
        near(dbm(0.000001), -60.);
        near(dbm(receiver_noise_mw(290.)), -93.965);
        assert!(receiver_noise_mw(320.) > receiver_noise_mw(270.));
        let source = Source::radio(Vec3::ZERO, 0.);
        near(dbm(source.received(Vec3::X)), -40.052);
        near(dbm(source.received(Vec3::X * 2.)), -46.073);
        assert_eq!(source.received(Vec3::ZERO), source.received(Vec3::X));
    }

    #[test]
    fn interference_adds_in_power_while_signal_selects_best_radio() {
        let mut rf = RfEnvironment::default();
        let at = vec3(22., 1.3, 0.);
        let original = rf.sample(at);
        rf.boosters.push(rf.gateway);
        rf.interference.push(Source {
            position: at,
            mw_at_one_metre: rf.background_mw,
        });
        let doubled = rf.sample(at);
        near(doubled.noise_dbm - original.noise_dbm, 3.0103);
        assert_eq!(doubled.signal_dbm, original.signal_dbm);
    }

    #[test]
    fn signed_sinr_sets_the_bars_and_the_link_state() {
        use LinkState::*;
        let mut rf = reference(None, &lot());
        for (sinr, bars, state) in [
            (-5., 0, Offline),
            (1.9, 1, Offline),
            (2., 1, Weak),
            (10., 1, Weak),
            (15., 2, Online),
            (20., 2, Online),
            (30., 3, Online),
            (35., 4, Online),
        ] {
            let mut link = rf.links[&PAD];
            link.reading.noise_dbm = link.reading.signal_dbm - sinr;
            near(link.reading.sinr_db(), sinr);
            link.dropped = link.reading.sinr_db() < REQUIRED_SINR_DB;
            rf.links.insert(PAD, link);
            assert_eq!(link.reading.bars(), bars);
            assert_eq!(rf.link(Some(PAD)), state);
            assert_eq!(rf.online(), usize::from(state != Offline));
        }
        // Losing the internet takes the whole site offline at once.
        rf.internet_down = true;
        assert_eq!((rf.link(Some(PAD)), rf.online()), (Offline, 0));
        assert_eq!(rf.link(None), Online);
    }

    #[test]
    fn a_parked_truck_shadows_the_charger_and_a_booster_gets_round_it() {
        use LinkState::*;
        let mut grid = lot();
        for (kind, blocked, sinr, state) in [
            (None, 0., 28.151, Online),
            (Some(VehicleType::Motorcycle), 0., 28.151, Online),
            (Some(VehicleType::Sedan), 7.182, 20.969, Online),
            (Some(VehicleType::Suv), 15.266, 12.885, Online),
            (Some(VehicleType::Bus), 20., 8.151, Weak),
            (Some(VehicleType::Semi), 20., 8.151, Weak),
        ] {
            let rf = reference(kind, &grid);
            let r = rf.charger(Some(PAD));
            near(r.blocked_db, blocked);
            near(r.signal_dbm, -61.703 - blocked);
            near(r.noise_dbm, -89.854);
            near(r.sinr_db(), sinr);
            assert_eq!(rf.link(Some(PAD)), state, "{kind:?}");
        }
        grid.set_tile_content(13, 6, TileContent::BoosterPad);
        let rf = reference(Some(VehicleType::Bus), &grid);
        let r = rf.charger(Some(PAD));
        near(r.signal_dbm, -38.778);
        assert_eq!((r.blocked_db, r.bars()), (0., 4));
        // Selling it puts the charger back behind the bus.
        grid.set_tile_content(13, 6, TileContent::Lot);
        let rf = reference(Some(VehicleType::Bus), &grid);
        assert_eq!((rf.booster_count(), rf.link(Some(PAD))), (0, Weak));
    }

    #[test]
    fn a_quiet_building_shadows_the_gateway_and_the_booster_preview_matches_purchase() {
        let mut grid = SiteGrid::new(20, 12);
        grid.entry_pos = (0, 6);
        let mut rf = RfEnvironment::default();
        let pad = (14, 6);
        let sync = |rf: &mut RfEnvironment, grid: &SiteGrid| {
            rf.begin(grid, &at(0), None);
            rf.measure(pad, None);
        };
        sync(&mut rf, &grid);
        let clear = rf.charger(Some(pad));
        grid.amenities.push((7, 5, AmenityType::DriverRestLounge));
        sync(&mut rf, &grid);
        let shaded = rf.coverage();
        near(clear.noise_dbm, shaded.weakest.noise_dbm);
        near(clear.signal_dbm, -63.035);
        near(shaded.weakest.blocked_db, 20.);
        near(shaded.weakest.signal_dbm, -83.035);
        assert_eq!(shaded.above_target, 0);
        // A closer mast across the building can lose to a clear path.
        let blocked = rf.preview_booster((6, 6));
        let open = rf.preview_booster((4, 0));
        assert!(open.weakest.signal_dbm > blocked.weakest.signal_dbm);
        let preview = rf.preview_booster((13, 6));
        assert_eq!(rf.coverage(), shaded);
        assert_eq!(rf.booster_count(), 0);
        assert_eq!(preview.above_target, 1);
        near(preview.weakest.blocked_db, 0.);
        grid.set_tile_content(13, 6, TileContent::BoosterPad);
        sync(&mut rf, &grid);
        assert_eq!(preview, rf.coverage());
    }

    #[test]
    fn a_booster_can_move_the_weakest_link_to_another_pad() {
        let mut grid = lot();
        let other = (1, 11);
        let sync = |grid: &SiteGrid| {
            let mut rf = reference(Some(VehicleType::Bus), grid);
            rf.measure(other, None);
            rf
        };
        let before = sync(&grid);
        assert_eq!(before.coverage().pad, Some(PAD));
        let proposal = before.preview_booster((13, 6));
        assert_eq!(proposal.pad, Some(other));
        assert_eq!(
            (before.coverage().above_target, proposal.above_target),
            (1, 2)
        );
        grid.set_tile_content(13, 6, TileContent::BoosterPad);
        let after = sync(&grid);
        assert_eq!(proposal, after.coverage());
        assert_eq!(after.preview_booster((13, 6)), after.coverage());
    }

    #[test]
    fn rush_hour_and_amenities_raise_the_noise() {
        let mut grid = SiteGrid::new(16, 12);
        let mut rf = RfEnvironment::default();
        let mut read = |grid: &SiteGrid, hour| {
            rf.begin(grid, &at(hour), None);
            rf.charger(None)
        };
        let rush = read(&grid, 8);
        for (hour, noise) in [(0, -89.854), (12, -87.793), (8, -85.353)] {
            near(read(&grid, hour).noise_dbm, noise);
        }
        grid.amenities.push((6, 0, AmenityType::DriverRestLounge));
        assert_eq!(read(&grid, 8), rush);
        for (x, amenity) in [
            (1, AmenityType::WifiRestrooms),
            (4, AmenityType::LoungeSnacks),
            (6, AmenityType::Restaurant),
        ] {
            // Isolate each emitter. Additional roofs can also screen
            // earlier sources, so aggregate interference need not increase.
            grid.amenities = vec![(x, 0, amenity)];
            let after = read(&grid, 8);
            assert_eq!(after.signal_dbm, rush.signal_dbm);
            assert!(after.noise_dbm > rush.noise_dbm);
        }
        grid.amenities.clear();
        assert_eq!(read(&grid, 8), rush);
        assert_eq!(rf.coverage().pad, None);
    }

    #[test]
    fn battery_containers_and_transformers_cast_shadows() {
        let mut grid = lot();
        let read = |grid: &SiteGrid| {
            let mut rf = RfEnvironment::default();
            rf.begin(grid, &at(0), None);
            rf.charger(Some((12, 5)))
        };
        let clear = read(&grid);
        assert_eq!(clear.blocked_db, 0.);
        grid.battery_positions.push((8, 5));
        let battery = read(&grid);
        assert!(battery.blocked_db > 10.);
        near(battery.signal_dbm, clear.signal_dbm - battery.blocked_db);
        // The same container beside the path blocks nothing.
        grid.battery_positions = vec![(8, 0)];
        assert_eq!(read(&grid), clear);
        // A transformer is lower, so it costs less in the same place.
        grid.battery_positions.clear();
        grid.place_transformer(8, 5, 500.).unwrap();
        assert!((1.0..battery.blocked_db).contains(&read(&grid).blocked_db));
    }

    fn eastbound_bus(
        site: SiteId,
        at: (i32, i32),
        assigned_bay: Option<(i32, i32)>,
    ) -> impl Bundle {
        (
            Driver {
                vehicle_type: VehicleType::Bus,
                state: DriverState::Charging,
                assigned_bay,
                ..default()
            },
            VehicleMovement {
                phase: MovementPhase::Parked,
                ..default()
            },
            BelongsToSite::new(site),
            Transform::from_translation(SiteGrid::grid_to_world(at.0, at.1).extend(0.))
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, Vec3::X)),
        )
    }

    // First Street's bays are entered from the side.
    #[test]
    fn a_vehicle_at_a_charger_faces_it_however_it_drove_in() {
        let bay = (5, 5);
        let outline = |assigned_bay| {
            let mut grid = lot();
            grid.set_tile_content(bay.0, bay.1, TileContent::ParkingBaySouth);
            grid.set_tile_content(bay.0, bay.1 + 1, TileContent::Lot);
            grid.place_charger(bay.0, bay.1, ChargerPadType::DCFC150)
                .unwrap();
            let mut world = World::new();
            world.spawn(eastbound_bus(SiteId(1), bay, assigned_bay));
            let scan = move |mut sources: RadioSources<()>| {
                let mut rf = RfEnvironment::default();
                sources.scan(SiteId(1), &grid, &mut rf, at(0));
                let center = rf.projection.scene(SiteGrid::grid_to_world(5, 5), 0.).xz();
                let bus = rf.obstacles[0];
                (bus.min - center, bus.max - center)
            };
            world.run_system_once(scan).unwrap()
        };
        let near = |(min, max): (Vec2, Vec2), a, b| {
            assert!(
                min.distance(a) < 1e-4 && max.distance(b) < 1e-4,
                "{min} {max}"
            );
        };
        // The charger is to the north, which is −Z in the scene.
        near(outline(Some(bay)), vec2(-1.3, -2.), vec2(1.3, 5.7));
        near(outline(None), vec2(-5.7, -1.3), vec2(2., 1.3));
    }

    // Whole scans, because that is where the outages meet the signal.
    #[test]
    fn swings_drop_a_weak_link_and_a_booster_backs_up_the_internet() {
        const HOURS: u32 = 4000;
        let site = SiteId(1);
        let mut world = World::new();
        world.spawn((
            Charger::<()> {
                grid_position: Some(PAD),
                ..default()
            },
            BelongsToSite::new(site),
        ));
        // The bus of the reference case.
        world.spawn(eastbound_bus(site, (11, 6), None));
        // Share of time the charger is offline, and the site without internet.
        let mut shares = |grid: SiteGrid, seed| {
            let scans = move |mut sources: RadioSources<()>| {
                let mut rf = RfEnvironment::default();
                let (mut offline, mut down) = (0, 0);
                for hour in 0..HOURS {
                    let now = hour as f32 * 3600.;
                    let conditions = RadioConditions { now, seed, ..at(0) };
                    sources.scan(site, &grid, &mut rf, conditions);
                    offline += u32::from(rf.link(Some(PAD)) == LinkState::Offline);
                    down += u32::from(rf.internet_down);
                }
                (offline as f32 / HOURS as f32, down as f32 / HOURS as f32)
            };
            world.run_system_once(scans).unwrap()
        };
        assert_eq!(shares(lot(), None), (0., 0.));
        // About one hour per 20 days, plus local signal loss at this bay.
        let (offline, down) = shares(lot(), Some([7; 32]));
        assert!((0.0005..0.0045).contains(&down), "{down}");
        assert!((offline - down - 0.0202).abs() < 0.006, "{offline}, {down}");
        let mut grid = lot();
        grid.set_tile_content(13, 6, TileContent::BoosterPad);
        assert_eq!(shares(grid, Some([7; 32])), (0., 0.));
    }

    // Decision 9 in spec/CHARGER_FAULTS.md. A year of First Street with
    // eight chargers and an SUV in every bay, scanned every ten minutes.
    #[cfg(feature = "northstar")]
    #[test]
    fn first_street_keeps_local_links_and_loses_internet_about_once_in_twenty_days() {
        use crate::headless::{Layout, Maps};
        const WEEKS: u32 = 52;
        let site = SiteId(1);
        let plan = Layout::EightBay.installed(Maps::Bundled).unwrap();
        let mut world = World::new();
        for bay in plan.grid.get_parking_bays() {
            let driver = Driver {
                vehicle_type: VehicleType::Suv,
                state: DriverState::Charging,
                assigned_bay: Some(bay),
                ..default()
            };
            let parked = VehicleMovement {
                phase: MovementPhase::Parked,
                ..default()
            };
            let at = SiteGrid::grid_to_world(bay.0, bay.1).extend(0.);
            world.spawn((
                driver,
                parked,
                BelongsToSite::new(site),
                Transform::from_translation(at),
            ));
        }
        for &(pad, _) in &plan.units {
            let grid_position = Some(pad);
            let charger = Charger::<()> {
                grid_position,
                ..default()
            };
            world.spawn((charger, BelongsToSite::new(site)));
        }
        let grid = plan.grid;
        let pads: Vec<_> = plan.units.iter().map(|&(pad, _)| pad).collect();
        let scans = move |mut sources: RadioSources<()>| {
            let mut rf = RfEnvironment::default();
            let (mut drops, mut outage_days, mut weakest) = (0, 0, f32::MAX);
            let mut was_down = vec![false; pads.len()];
            for day in 0..WEEKS * 7 {
                let mut outage = false;
                for step in 0..144 {
                    let conditions = RadioConditions {
                        hour: step / 6,
                        now: (day * 144 + step) as f32 * 600.,
                        seed: Some([7; 32]),
                        ..at(0)
                    };
                    let parked = sources.scan(site, &grid, &mut rf, conditions);
                    assert_eq!(parked, 8);
                    outage |= rf.internet_down;
                    for (&pad, was) in pads.iter().zip(&mut was_down) {
                        weakest = weakest.min(rf.charger(Some(pad)).sinr_db());
                        let down = !rf.internet_down && rf.link(Some(pad)) == LinkState::Offline;
                        drops += u32::from(down && !*was);
                        *was = down;
                    }
                }
                outage_days += u32::from(outage);
            }
            (drops, outage_days as f32 / (WEEKS * 7) as f32, weakest)
        };
        let (drops, outage_days, weakest) = world.run_system_once(scans).unwrap();
        // Every bay stays far above the 2 dB a link needs, so the drift
        // never takes one charger offline on its own.
        assert!(weakest > 20., "{weakest} dB");
        assert_eq!(drops, 0);
        assert!(
            (0.025..0.08).contains(&outage_days),
            "{outage_days} of days"
        );
    }

    // Vehicles and masts come from unordered storage. A restored site has to
    // produce the same snapshot, down to the last byte.
    #[test]
    fn scans_count_every_vehicle_but_only_parked_ones_on_this_site_block() {
        #[derive(Resource)]
        struct Lot(SiteGrid, RfEnvironment, usize);
        let site = SiteId(1);
        let scan = |order: &[usize]| {
            let mut world = World::new();
            let mut grid = lot();
            for i in order {
                let at = [(2, 1), (9, 9), (14, 3), (5, 11)][*i];
                grid.set_tile_content(at.0, at.1, TileContent::BoosterPad);
            }
            world.insert_resource(Lot(grid, default(), 0));
            for i in order {
                let (owner, state, phase) = [
                    (site, DriverState::Charging, MovementPhase::Parked),
                    (site, DriverState::Arriving, MovementPhase::Arriving),
                    (site, DriverState::Leaving, MovementPhase::DepartingHappy),
                    (SiteId(2), DriverState::Charging, MovementPhase::Parked),
                ][*i];
                let bay = SiteGrid::grid_to_world(3 + 2 * *i as i32, 8);
                world.spawn((
                    Driver { state, ..default() },
                    VehicleMovement { phase, ..default() },
                    BelongsToSite::new(owner),
                    Transform::from_translation(bay.extend(0.)),
                ));
                let pad = Some((3 + 2 * *i as i32, 9));
                world.spawn((
                    Charger::<()> {
                        grid_position: pad,
                        ..default()
                    },
                    BelongsToSite::new(owner),
                ));
            }
            world
                .run_system_once(move |mut sources: RadioSources<()>, mut lot: ResMut<Lot>| {
                    let Lot(grid, rf, count) = &mut *lot;
                    let seed = Some([7; 32]);
                    *count = sources.scan(site, grid, rf, RadioConditions { seed, ..at(8) });
                })
                .unwrap();
            let Lot(_, rf, count) = world.remove_resource::<Lot>().unwrap();
            assert_eq!((count, rf.obstacles.len(), rf.links.len()), (2, 1, 3));
            assert_eq!(rf.booster_count(), 4);
            serde_json::to_string(&rf).unwrap()
        };
        let first = scan(&[0, 1, 2, 3]);
        assert_eq!(first, scan(&[3, 1, 0, 2]));
        assert_eq!(first, scan(&[2, 3, 1, 0]));
        let rf: RfEnvironment = serde_json::from_str(&first).unwrap();
        assert_eq!(first, serde_json::to_string(&rf).unwrap());
    }
}
