//! The caption editor also bakes a frame of bill movement per frame of
//! dialogue. Sample in picture time so stepping backwards, looping and
//! taking multiple shutter samples all land on the same syllable.
use super::*;

#[derive(serde::Deserialize)]
struct Line(usize, usize, String, Vec<u8>);

pub(super) struct PerformanceKeys([u8; 900]);

impl Default for PerformanceKeys {
    fn default() -> Self {
        Self::load(option("lang=fr-CA"))
    }
}

impl PerformanceKeys {
    pub(super) fn load(french: bool) -> Self {
        let json = if french {
            include_str!("dialogue.fr-CA.json")
        } else {
            include_str!("dialogue.en.json")
        };
        let cues: Vec<Line> = serde_json::from_str(json).expect("Frostpeak dialogue");
        let mut track = [0; 900];
        let mut last = 0;
        for Line(start, end, caption, values) in cues {
            assert!(start >= last && start < end && end <= 843);
            assert!(!caption.trim().is_empty() && values.iter().all(|&x| x <= 100));
            track[start..end].copy_from_slice(&values);
            last = end;
        }
        Self(track)
    }

    pub(super) fn sample(&self, t: f32) -> f32 {
        let frame = t * 30.;
        let index = frame as usize;
        let key = |i: usize| f32::from(self.0.get(i).copied().unwrap_or(0)) * 0.01;
        let w = if t >= 25. { 0.74 } else { 1. };
        key(index).lerp(key(index + 1), frame.fract()) * w
    }
}

#[cfg(test)]
#[test]
fn the_announcement_flock_and_cut_have_different_beats() {
    let en = PerformanceKeys::load(false);
    let fr = PerformanceKeys::load(true);
    assert_ne!(en.0[..120], fr.0[..120]);
    for track in [en, fr] {
        for span in [
            0..110,
            116..155,
            161..350,
            362..396,
            422..461,
            481..550,
            771..843,
        ] {
            assert!(track.0[span].iter().any(|&x| x >= 50));
        }
        for frame in (570..769).chain(843..900) {
            assert_eq!(track.sample((frame as f32 + 0.43) / 30.), 0.);
        }
        assert_eq!(track.sample(CUT), 0.);
    }
}
