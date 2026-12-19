//! One 2.4 GHz channel per lot. Positions are metres relative to the lot
//! centre, +Y up and +Z south, as in SiteProjection. See spec/RF.md for
//! the link budget, calibration assumptions and numerical checks.
use crate::{
    charger::Charger,
    driver::{Driver, DriverState},
    grid::{
        AmenityType, SiteGrid, TileContent,
        geometry::{ROOF_OVERHANG_M, SiteProjection, wall_size_m},
    },
    site::{BelongsToSite, SiteId},
};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use std::collections::BTreeMap;

mod path;

/// Build all interference sources before sampling any receivers. Positions
/// are local to the site's root, even when several lots share one world.
#[derive(SystemParam)]
pub struct RadioSources<'w, 's, O: Send + Sync + 'static> {
    chargers: Query<'w, 's, (&'static Charger<O>, &'static BelongsToSite)>,
    drivers: Query<'w, 's, (&'static Driver, &'static BelongsToSite, &'static Transform)>,
}

impl<O: Send + Sync + 'static> RadioSources<'_, '_, O> {
    /// Returns the number of vehicles still on the lot.
    pub fn scan(
        &self,
        site: SiteId,
        grid: &SiteGrid,
        rf: &mut RfEnvironment,
        temperature_f: f32,
        hour: u32,
    ) -> usize {
        rf.begin(grid, temperature_f, hour);
        let mut count = 0;
        for (driver, owner, pose) in &self.drivers {
            if owner.site_id == site
                && !matches!(driver.state, DriverState::LeftAngry | DriverState::Leaving)
            {
                count += 1;
                rf.vehicle(pose.translation.truncate());
            }
        }
        for (unit, owner) in &self.chargers {
            if owner.site_id == site && unit.is_operational() {
                rf.charging(unit.grid_position, unit.current_power_kw);
            }
        }
        // Entity iteration can change after restoring an installation. Fix
        // the summation order before computing noise and the site jam risk.
        rf.interference.sort_unstable_by(|a, b| {
            a.position
                .x
                .total_cmp(&b.position.x)
                .then(a.position.z.total_cmp(&b.position.z))
                .then(a.position.y.total_cmp(&b.position.y))
                .then(a.mw_at_one_metre.total_cmp(&b.mw_at_one_metre))
        });
        for (unit, owner) in &self.chargers {
            if owner.site_id == site
                && let Some(pad) = unit.grid_position
            {
                rf.measure(pad);
            }
        }
        rf.finish();
        count
    }
}

const BANDWIDTH_HZ: f32 = 20e6;
const NOISE_FIGURE_DB: f32 = 7.;
const WAVELENGTH_M: f32 = 299_792_458. / 2.4e9;
const RADIO_HEIGHT: f32 = 1.3;
const MAST_HEIGHT: f32 = 5.;
const GATEWAY_EIRP_DBM: f32 = 12.;
const BOOSTER_EIRP_DBM: f32 = 16.;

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
    /// Additional diffraction loss on the selected radio path.
    pub roof_loss_db: f32,
}

impl RfReading {
    fn with_radio(mut self, source: Source, at: Vec3, roofs: &[Rect]) -> Self {
        let loss = path::loss_db(source.position, at, roofs);
        let signal_dbm = dbm(source.received(at)) - loss;
        if signal_dbm > self.signal_dbm {
            self.signal_dbm = signal_dbm;
            self.roof_loss_db = loss;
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

    // Keep the original clean / baseline / congested balance points. Only
    // the game probabilities saturate. The physical reading can go negative.
    pub fn comm_fault_multiplier(self) -> f32 {
        (1. - self.sinr_db() / 30.).clamp(0., 1.)
    }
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

/// Transient RF snapshot shared by both renderers and the simulation.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RfEnvironment {
    projection: SiteProjection,
    gateway: Source,
    boosters: Vec<Source>,
    interference: Vec<Source>,
    #[serde(with = "roof_bounds")]
    roofs: Vec<Rect>,
    background_mw: f32,
    #[serde(with = "pad_readings")]
    links: BTreeMap<(i32, i32), RfReading>,
    pub jam_multiplier: f32,
    pub staff_fault_multiplier: f32,
    pub staff_detection_bonus: bool,
}

// The renderer-free host uses Bevy without its optional shape codecs.
// Keep the same pair of opposite corners in native and Wasm snapshots.
mod roof_bounds {
    use bevy::prelude::{Rect, Vec2};
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(roofs: &[Rect], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(roofs.iter().map(|r| [r.min, r.max]))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Rect>, D::Error> {
        Ok(Vec::<[Vec2; 2]>::deserialize(d)?
            .into_iter()
            .map(|[min, max]| Rect { min, max })
            .collect())
    }
}

// JSON objects cannot use pad coordinates as keys. A stable order also
// keeps two observations of the same RF scan byte-for-byte reproducible.
mod pad_readings {
    use super::{BTreeMap, RfReading};
    use serde::{Deserialize, Deserializer, Serializer};
    type Links = BTreeMap<(i32, i32), RfReading>;
    pub(super) fn serialize<S: Serializer>(links: &Links, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(links.iter())
    }
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Links, D::Error> {
        let rows = Vec::<((i32, i32), RfReading)>::deserialize(d)?;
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
            roofs: default(),
            background_mw: receiver_noise_mw(290.) + mw(-92.),
            links: default(),
            jam_multiplier: 0.5,
            staff_fault_multiplier: 1.,
            staff_detection_bonus: false,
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
                let loss = path::loss_db(source.position, at, &self.roofs);
                sum + source.received(at) * if loss > 0. { mw(-loss) } else { 1. }
            });
        let base = RfReading {
            signal_dbm: f32::NEG_INFINITY,
            noise_dbm: dbm(noise),
            roof_loss_db: 0.,
        };
        self.boosters.iter().fold(
            base.with_radio(self.gateway, at, &self.roofs),
            |best, &source| best.with_radio(source, at, &self.roofs),
        )
    }

    fn booster(&self, (x, y): (i32, i32)) -> Source {
        let mast = self
            .projection
            .scene(SiteGrid::grid_to_world(x, y), MAST_HEIGHT);
        Source::radio(mast, BOOSTER_EIRP_DBM)
    }

    pub fn booster_count(&self) -> usize {
        self.boosters.len()
    }

    pub fn charger(&self, pad: Option<(i32, i32)>) -> RfReading {
        pad.and_then(|p| self.links.get(&p).copied())
            .unwrap_or_else(|| self.sample(self.receiver(pad)))
    }

    /// With no chargers, show a reference reading at the lot centre.
    pub fn coverage(&self) -> RfCoverage {
        self.summarize(None)
    }

    /// Reuse the current load and interference. Test the new radio at
    /// every pad without changing the site or stacking transmit powers.
    pub fn preview_booster(&self, position: (i32, i32)) -> RfCoverage {
        self.summarize(Some(self.booster(position)))
    }

    fn summarize(&self, extra: Option<Source>) -> RfCoverage {
        let projected = |pad, reading: RfReading| {
            extra.map_or(reading, |mast| {
                reading.with_radio(mast, self.receiver(pad), &self.roofs)
            })
        };
        let mut above_target = 0;
        let worst = self
            .links
            .iter()
            .map(|(&p, &r)| {
                let link = projected(Some(p), r);
                above_target += usize::from(link.bars() >= 3);
                (p, link)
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

    fn begin(&mut self, grid: &SiteGrid, temperature_f: f32, hour: u32) {
        self.projection.center = SiteGrid::footprint_center(0, 0, grid.width, grid.height);
        let (x, y) = grid.entry_pos;
        let gate = self
            .projection
            .scene(SiteGrid::grid_to_world(x, y), MAST_HEIGHT);
        self.gateway = Source::radio(gate, GATEWAY_EIRP_DBM);
        self.links.clear();
        self.boosters.clear();
        self.interference.clear();
        self.roofs.clear();
        let ambient_k = (temperature_f - 32.) / 1.8 + 273.15;
        let traffic_dbm = match hour {
            7..=8 | 17..=18 => -86.,
            6 | 9..=16 | 19..=20 => -89.,
            _ => -92.,
        };
        self.background_mw = receiver_noise_mw(ambient_k) + mw(traffic_dbm);
        for ((x, y), tile) in grid.iter_tiles() {
            if tile.content == TileContent::BoosterPad {
                self.boosters.push(self.booster((x, y)));
            }
        }

        // Time-averaged, in-band interference levels at 1 m are gameplay
        // parameters. They are not measurements of any particular device.
        self.staff_fault_multiplier = 1.;
        for &(x, y, kind) in &grid.amenities {
            let center = SiteGrid::multi_tile_center(x, y, kind.size());
            let position = self.projection.scene(center, 3.);
            self.roofs.push(Rect::from_center_size(
                position.xz(),
                wall_size_m(kind.size().dimensions()) + ROOF_OVERHANG_M,
            ));
            let level = match kind {
                AmenityType::WifiRestrooms => -61.,
                AmenityType::LoungeSnacks => -59.,
                AmenityType::Restaurant => {
                    self.staff_fault_multiplier *= 0.85;
                    -57.
                }
                AmenityType::DriverRestLounge => continue,
            };
            self.interference.push(Source {
                position,
                mw_at_one_metre: mw(level),
            });
        }
        self.staff_detection_bonus = self.staff_fault_multiplier < 1.;
    }

    fn vehicle(&mut self, position: Vec2) {
        self.interference.push(Source {
            position: self.projection.scene(position, RADIO_HEIGHT),
            mw_at_one_metre: mw(-78.),
        });
    }

    fn charging(&mut self, pad: Option<(i32, i32)>, power_kw: f32) {
        if power_kw > 0. && pad.is_some() {
            self.interference.push(Source {
                position: self.receiver(pad),
                mw_at_one_metre: mw(-69.) * (power_kw / 150.),
            });
        }
    }

    fn measure(&mut self, pad: (i32, i32)) {
        let reading = self.sample(self.receiver(Some(pad)));
        self.links.insert(pad, reading);
    }

    fn finish(&mut self) {
        // The existing connector event is a site-wide game mechanic.
        // Average the bounded risk, so one weak bay cannot penalise every lead.
        let total: f32 = self.links.values().map(|r| r.comm_fault_multiplier()).sum();
        self.jam_multiplier = 0.5 + total / self.links.len().max(1) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(actual: f32, reference: f32) {
        assert!((actual - reference).abs() < 0.01, "{actual} vs {reference}");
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
    fn signed_sinr_drives_warning_bands_and_bounded_game_risk() {
        for (sinr, bars, risk) in [
            (-5., 0, 1.),
            (0., 0, 1.),
            (10., 1, 2. / 3.),
            (15., 2, 0.5),
            (20., 2, 1. / 3.),
            (30., 3, 0.),
            (35., 4, 0.),
        ] {
            let r = RfReading {
                signal_dbm: -75.,
                noise_dbm: -75. - sinr,
                roof_loss_db: 0.,
            };
            near(r.sinr_db(), sinr);
            assert_eq!(r.bars(), bars);
            near(r.comm_fault_multiplier(), risk);
        }
    }

    #[test]
    fn reference_bay_at_48_metres_changes_colour_under_load_and_recovers_with_booster() {
        let mut grid = SiteGrid::new(16, 12);
        grid.entry_pos = (0, 6);
        let pad = (12, 6);
        let mut rf = RfEnvironment::default();
        for (kw, boosted, signal, noise, sinr, bars) in [
            (0., false, -61.703, -89.854, 28.151, 3),
            (50., false, -61.703, -73.665, 11.963, 2),
            (150., false, -61.703, -68.964, 7.262, 1),
            (150., true, -38.778, -68.964, 30.186, 4),
        ] {
            if boosted {
                grid.set_tile_content(11, 6, TileContent::BoosterPad);
            }
            rf.begin(&grid, 75., 0);
            rf.charging(Some(pad), kw);
            rf.measure(pad);
            rf.finish();
            let r = rf.charger(Some(pad));
            near(r.signal_dbm, signal);
            near(r.noise_dbm, noise);
            near(r.sinr_db(), sinr);
            assert_eq!(r.bars(), bars);
            near(rf.jam_multiplier, 0.5 + r.comm_fault_multiplier());
        }
    }

    #[test]
    fn walk_from_a_busy_cabinet_to_an_existing_booster() {
        let mut grid = SiteGrid::new(24, 12);
        grid.entry_pos = (0, 6);
        grid.set_tile_content(1, 6, TileContent::BoosterPad);
        let mut rf = RfEnvironment::default();
        rf.begin(&grid, 75., 0);
        rf.charging(Some((18, 6)), 150.);
        // Hold load, time and antenna height fixed. Move west along the lane.
        let start = rf.receiver(Some((18, 6)));
        for (metres, signal, sinr, bars) in [
            (0., -60.715, 8.249, 1),
            (2., -60.457, 14.424, 2),
            (4., -60.190, 20.315, 3),
            (68., -35.416, 54.325, 4),
        ] {
            let at = start - Vec3::X * metres;
            let r = rf.sample(at);
            near(r.signal_dbm, signal);
            near(r.sinr_db(), sinr);
            assert_eq!(r.bars(), bars);
        }
        // Selling the booster restores the entrance link on the next sync.
        grid.set_tile_content(1, 6, TileContent::Lot);
        rf.begin(&grid, 75., 0);
        assert_eq!(rf.booster_count(), 0);
        assert!(rf.sample(start).signal_dbm < -65.);
    }

    #[test]
    fn a_quiet_building_shadows_the_gateway_and_the_booster_preview_matches_purchase() {
        let mut grid = SiteGrid::new(20, 12);
        grid.entry_pos = (0, 6);
        let mut rf = RfEnvironment::default();
        let pad = (14, 6);
        rf.begin(&grid, 75., 0);
        let clear = rf.charger(Some(pad));
        grid.amenities.push((7, 5, AmenityType::DriverRestLounge));
        rf.begin(&grid, 75., 0);
        rf.measure(pad);
        rf.finish();
        let shaded = rf.coverage();
        near(clear.noise_dbm, shaded.weakest.noise_dbm);
        near(shaded.weakest.roof_loss_db, 22.285);
        near(shaded.weakest.signal_dbm, -85.320);
        near(
            clear.signal_dbm - shaded.weakest.signal_dbm,
            shaded.weakest.roof_loss_db,
        );
        assert_eq!(shaded.above_target, 0);
        // A closer mast across the building can lose to a clear path.
        let blocked = rf.preview_booster((6, 6));
        let open = rf.preview_booster((4, 0));
        assert!(open.weakest.signal_dbm > blocked.weakest.signal_dbm);
        let preview = rf.preview_booster((13, 6));
        assert_eq!(rf.coverage(), shaded);
        assert_eq!(rf.booster_count(), 0);
        assert_eq!(preview.above_target, 1);
        near(preview.weakest.roof_loss_db, 0.);
        grid.set_tile_content(13, 6, TileContent::BoosterPad);
        rf.begin(&grid, 75., 0);
        rf.measure(pad);
        rf.finish();
        assert_eq!(preview, rf.coverage());
    }

    #[test]
    fn a_booster_can_move_the_weakest_link_to_another_pad() {
        let mut grid = SiteGrid::new(18, 14);
        grid.entry_pos = (0, 6);
        let mut rf = RfEnvironment::default();
        let pads = [(12, 6), (1, 13)];
        let sync = |rf: &mut RfEnvironment, grid: &SiteGrid| {
            rf.begin(grid, 75., 0);
            for p in pads {
                rf.charging(Some(p), 150.);
            }
            for p in pads {
                rf.measure(p);
            }
            rf.finish();
        };
        sync(&mut rf, &grid);
        let before = rf.coverage();
        assert_eq!(before.pad, Some(pads[0]));
        let proposal = rf.preview_booster((13, 6));
        assert_eq!(proposal.pad, Some(pads[1]));
        assert_eq!(proposal.above_target, 1);
        assert_eq!(rf.coverage(), before);
        grid.set_tile_content(13, 6, TileContent::BoosterPad);
        sync(&mut rf, &grid);
        assert_eq!(proposal, rf.coverage());
        assert_eq!(rf.preview_booster((13, 6)), rf.coverage());
    }

    #[test]
    fn rush_hour_and_amenities_raise_noise_and_staff_benefits_reset() {
        let mut grid = SiteGrid::new(16, 12);
        let mut rf = RfEnvironment::default();
        rf.begin(&grid, 75., 0);
        let night = rf.charger(None);
        rf.begin(&grid, 75., 8);
        let rush = rf.charger(None);
        assert!(rush.noise_dbm > night.noise_dbm);
        grid.amenities.push((6, 0, AmenityType::DriverRestLounge));
        rf.begin(&grid, 75., 8);
        assert_eq!(rf.charger(None), rush);
        for (x, amenity) in [
            (1, AmenityType::WifiRestrooms),
            (4, AmenityType::LoungeSnacks),
            (6, AmenityType::Restaurant),
            (10, AmenityType::Restaurant),
        ] {
            // Isolate each emitter. Additional roofs can also screen
            // earlier sources, so aggregate interference need not increase.
            grid.amenities.clear();
            grid.amenities.push((x, 0, amenity));
            rf.begin(&grid, 75., 8);
            let after = rf.charger(None);
            assert_eq!(after.signal_dbm, rush.signal_dbm);
            assert!(after.noise_dbm > rush.noise_dbm);
        }
        grid.amenities.push((1, 0, AmenityType::Restaurant));
        rf.begin(&grid, 75., 8);
        assert!(rf.staff_detection_bonus);
        near(rf.staff_fault_multiplier, 0.85 * 0.85);
        grid.amenities.clear();
        rf.begin(&grid, 75., 8);
        assert_eq!(rf.coverage().weakest, rush);
        assert_eq!(rf.coverage().pad, None);
        assert!(!rf.staff_detection_bonus);
        near(rf.staff_fault_multiplier, 1.);
    }
}
