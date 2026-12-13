//! Random outages. Each one is read from a fixed place in a random stream,
//! addressed by site, tile and time. Scanning twice, or restoring a
//! checkpoint, gives the same answer without saving anything.
use crate::site::SiteId;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha12Rng;
use std::f32::consts::{FRAC_PI_2, TAU};

/// How far a charger's signal strays from the calculated level. This covers
/// people, doors and everything else the map leaves out.
const SWING_DB: f32 = 3.;

pub(super) struct Outages {
    pub seed: [u8; 32],
    pub site: SiteId,
    pub columns: i32,
    /// Seconds since the simulation began.
    pub now: f32,
}

// Traffic demand already uses kind 1 (see headless/demand.rs).
const SWING: u64 = 2;
const MOBILE: u64 = 3;

impl Outages {
    fn at(&self, kind: u64, (x, y): (i32, i32), word: u64) -> ChaCha12Rng {
        let mut rng = ChaCha12Rng::from_seed(self.seed);
        rng.set_stream((kind << 32) | u64::from(self.site.0));
        let tile = (y * self.columns + x) as u128;
        rng.set_word_pos((tile << 32) | u128::from(word));
        rng
    }

    /// Normal with the same spread at every moment. It drifts from one
    /// hourly value to the next, so an outage can start at any time.
    pub fn swing_db(&self, pad: (i32, i32)) -> f32 {
        let hours = self.now / 3600.;
        // Two words make one normal value (Box–Muller). Reading four gives
        // this hour's and the next.
        let [a, b, c, d]: [f32; 4] = self.at(SWING, pad, 2 * hours as u64).random();
        let normal = |u: f32, v: f32| (-2. * (1. - u).ln()).sqrt() * (TAU * v).cos();
        let (next, this) = (hours.fract() * FRAC_PI_2).sin_cos();
        SWING_DB * (normal(a, b) * this + normal(c, d) * next)
    }

    /// A long outage of one mobile connection, on `chance` of all days. It
    /// lasts 10 to 110 minutes. Shorter drops reconnect by themselves.
    pub fn mobile(&self, mast: (i32, i32), chance: f32) -> bool {
        let day = self.now / 86_400.;
        let [hit, start, length]: [f32; 3] = self.at(MOBILE, mast, 3 * day as u64).random();
        let length = 10. + 100. * length;
        let start = start * (1440. - length);
        hit < chance && (start..start + length).contains(&(day.fract() * 1440.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outages(site: u32, now: f32) -> Outages {
        Outages {
            seed: [3; 32],
            site: SiteId(site),
            columns: 16,
            now,
        }
    }

    #[test]
    fn swings_keep_their_spread_and_move_smoothly() {
        for minute in [0., 15., 30., 59.] {
            let (mut sum, mut squares, mut below) = (0., 0., 0.);
            let n = 20_000;
            for hour in 0..n / 20 {
                for x in 0..20 {
                    let v = outages(1, (hour * 60) as f32 * 60. + minute * 60.).swing_db((x, 4));
                    assert!(v.is_finite());
                    sum += v;
                    squares += v * v;
                    below += f32::from(u8::from(v < -3.));
                }
            }
            let n = n as f32;
            assert!((sum / n).abs() < 0.08, "mean {}", sum / n);
            assert!(((squares / n).sqrt() - SWING_DB).abs() < 0.08);
            // One spread below the mean leaves Q(1) of a normal distribution.
            assert!((below / n - 0.1587).abs() < 0.012, "share {}", below / n);
        }
        let path = |s: u32| outages(1, s as f32).swing_db((5, 4));
        assert!((0..4 * 3600).all(|s| (path(s + 1) - path(s)).abs() < 0.02));
    }

    #[test]
    fn every_site_and_pad_has_its_own_repeatable_history() {
        let read = |site, pad| outages(site, 12_345.).swing_db(pad);
        assert_eq!(read(1, (3, 2)), read(1, (3, 2)));
        assert_ne!(read(1, (3, 2)), read(2, (3, 2)));
        assert_ne!(read(1, (3, 2)), read(1, (2, 3)));
    }

    /// Separate drops a week for a link this far above the 2 dB a link
    /// needs, sampled every five minutes.
    fn drops_a_week(margin_db: f32) -> f32 {
        const WEEKS: u32 = 20;
        let mut drops = 0;
        for x in 0..10 {
            let mut was_down = false;
            for step in 0..WEEKS * 7 * 288 {
                let down = margin_db + outages(1, step as f32 * 300.).swing_db((x, 4)) < 0.;
                drops += u32::from(down && !was_down);
                was_down = down;
            }
        }
        drops as f32 / (10 * WEEKS) as f32
    }

    // A sound link never drops. A weaker one drops more and more often,
    // until it is down so much that its drops merge.
    #[test]
    fn weaker_links_drop_more_often() {
        assert_eq!(drops_a_week(18.), 0.);
        let weekly = [12., 10., 8., 6., 4.].map(|sinr| drops_a_week(sinr - 2.));
        assert!(weekly.is_sorted(), "{weekly:?}");
        let [twelve, ten, eight, ..] = weekly;
        assert!(twelve < 0.4, "{twelve}");
        assert!((0.8..1.8).contains(&ten), "{ten}");
        assert!((4.5..7.).contains(&eight), "{eight}");
    }

    #[test]
    fn mobile_outages_are_long_rare_and_covered_by_a_second_mast() {
        use crate::site::CampaignLocation::{FirstStreetStation, FrostpeakResort};
        for (site, expected) in [(FirstStreetStation, 0.05), (FrostpeakResort, 0.12)] {
            let chance = site.mobile_outage_chance();
            let (mut days, mut both, mut alone) = (0, 0, 0);
            for day in 0..4000_u32 {
                let down = |mast, minute: u32| {
                    outages(1, (day * 1440 + minute) as f32 * 60.).mobile(mast, chance)
                };
                let minutes = (0..1440).step_by(5).filter(|&m| down((0, 6), m)).count();
                if minutes == 0 {
                    continue;
                }
                days += 1;
                alone += minutes;
                assert!(
                    (2..=22).contains(&minutes),
                    "{minutes} samples of 5 minutes"
                );
                both += (0..1440)
                    .step_by(5)
                    .filter(|&m| down((0, 6), m) && down((9, 2), m))
                    .count();
            }
            let share = days as f32 / 4000.;
            assert!((share - expected).abs() < 0.015, "{share} of days");
            assert!((alone as f32 / days as f32 * 5. - 60.).abs() < 4.);
            assert!(both * 20 < alone, "{both} of {alone}");
        }
    }
}
