//! Station cues, resynthesized from the timing and partials of five ElevenLabs
//! reference takes. Keep them short enough to leave room for connector foley.

use super::{PlaySfx, SfxKind, SoundEnabled};
use crate::{
    components::BelongsToSite,
    events::{ChargerFaultEvent, ChargingCompleteEvent, RepairCompleteEvent},
    resources::{GameClock, MultiSiteManager},
    states::AppState,
};
use bevy::prelude::*;
use std::f32::consts::TAU;

#[derive(Default)]
pub(super) struct Limiter {
    last: Option<(SfxKind, f64)>,
}

impl Limiter {
    /// Wall time keeps a busy station from turning into a stream of chimes
    /// on fast forward. An alarm can always interrupt a lesser notification.
    fn admit(&mut self, cue: SfxKind, now: f64) -> Option<SfxKind> {
        if let Some((previous, at)) = self.last {
            let hold = match previous {
                SfxKind::Payment => 1.3,
                SfxKind::Place => 0.13,
                SfxKind::Repair => 0.72,
                SfxKind::Fault => 0.95,
                SfxKind::AlarmTheft => 1.4,
            };
            if cue <= previous && now - at < hold {
                return None;
            }
        }
        self.last = Some((cue, now));
        Some(cue)
    }
}

pub(super) fn select(
    mut explicit: MessageReader<PlaySfx>,
    mut faults: MessageReader<ChargerFaultEvent>,
    mut repairs: MessageReader<RepairCompleteEvent>,
    mut payments: MessageReader<ChargingCompleteEvent>,
    sites: Res<MultiSiteManager>,
    locations: Query<&BelongsToSite>,
    sound: Res<SoundEnabled>,
    state: Res<State<AppState>>,
    clock: Res<GameClock>,
    time: Res<Time<Real>>,
    mut limiter: Local<Limiter>,
) -> Option<SfxKind> {
    // Drain every stream even when paused or muted. Never queue catch-up audio.
    let requested = explicit.read().map(|event| event.0).max();
    let fault = faults.read().filter(|event| !event.auto_remediated).count() > 0;
    let repaired = repairs.read().count() > 0;
    let paid = payments
        .read()
        .filter(|event| {
            event.revenue > 0.
                && locations
                    .get(event.charger_entity)
                    .is_ok_and(|site| Some(site.site_id) == sites.viewed_site_id)
        })
        .count()
        > 0;
    if !sound.0 || *state.get() != AppState::Playing {
        limiter.last = None;
        return None;
    }
    // Players can still build while the simulation clock is stopped.
    let cue = if clock.is_paused() {
        requested.filter(|cue| *cue == SfxKind::Place)
    } else {
        requested
            .max(fault.then_some(SfxKind::Fault))
            .max(repaired.then_some(SfxKind::Repair))
            .max(paid.then_some(SfxKind::Payment))
    }?;
    limiter.admit(cue, time.elapsed_secs_f64())
}

const fn frames(ms: usize) -> usize {
    ms * super::RATE / 1000
}

/// A struck resonator. Attack and decay are in milliseconds. A very short
/// downward pitch sweep gives the case and latch some weight.
struct Voice(Vec<f32>);

impl Voice {
    fn ring(&mut self, ms: usize, hz: f32, gain: f32, decay: f32, bend: f32) {
        let tail = frames((decay * 8.).ceil() as usize);
        for (i, sample) in self.0[frames(ms)..].iter_mut().take(tail).enumerate() {
            let t = i as f32 / super::RATE as f32;
            let phase = TAU * (hz * t + bend * 0.014 * (1. - (-t / 0.014).exp()));
            let env = (t * 640.).min(1.) * (-1000. * t / decay).exp();
            *sample += gain * phase.sin() * env;
        }
    }

    fn knock(&mut self, ms: usize, gain: f32) {
        self.ring(ms, 153., gain, 20., 53.);
        self.ring(ms, 583., gain * 0.52, 12., 17.);
        self.ring(ms + 1, 3294., gain * 0.2, 6., 0.);
        let mut seed = 0xcafebabe_u32;
        for (i, out) in self.0[frames(ms)..].iter_mut().take(frames(22)).enumerate() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let t = i as f32 / super::RATE as f32;
            let noise = seed as i32 as f32 / i32::MAX as f32;
            *out += noise * gain * 0.65 * (t * 4500.).min(1.) * (-t * 200.).exp();
        }
    }
}

pub(super) fn samples(cue: SfxKind) -> Vec<f32> {
    use SfxKind::*;
    let (duration, peak) = match cue {
        Place => (230, 0.36),
        Payment => (500, 0.155),
        Repair => (960, 0.226),
        Fault => (390, 0.19),
        AlarmTheft => (1280, 0.29),
    };
    let mut voice = Voice(vec![0.; frames(duration)]);
    match cue {
        Place => {
            voice.knock(0, 1.);
            voice.knock(65, 0.65);
            voice.ring(68, 1567., 0.22, 16., 0.);
        }
        Payment => {
            // Glass mallets. Taper the upper notes for frequent payouts.
            for (ms, hz, gain) in [
                (0, 587., 1.),
                (60, 784., 0.85),
                (115, 988., 0.67),
                (160, 1319., 0.42),
                (205, 1568., 0.22),
            ] {
                voice.ring(ms, hz, gain, 54., 2.);
                voice.ring(ms, hz * 4.01, gain * 0.11, 17., 0.);
            }
        }
        Repair => {
            voice.knock(0, 0.46);
            voice.ring(34, 330., 0.82, 102., 8.);
            voice.ring(34, 1710., 0.14, 80., 0.);
            voice.ring(115, 495., 1., 133., 4.);
            voice.ring(115, 2404., 0.21, 95., -12.);
        }
        Fault => {
            for (ms, hz) in [(0, 554.), (51, 738.), (114, 644.)] {
                voice.ring(ms, hz, 0.9, 38., 0.);
                voice.ring(ms, hz * 3., 0.18, 29., 0.);
                voice.ring(ms, hz * 5., 0.09, 24., 0.);
            }
        }
        AlarmTheft => {
            // Drop the piercing 2.5 kHz chirp an octave and omit the 9.6 kHz whistle.
            for ms in [0, 520, 1040] {
                voice.ring(ms, 625., 0.58, 49., 70.);
                voice.ring(ms + 32, 1250., 0.95, 42., 142.);
                voice.ring(ms + 32, 2500., 0.14, 25., 284.);
            }
        }
    }
    let scale = peak / voice.0.iter().fold(0_f32, |p, s| p.max(s.abs()));
    for (i, value) in voice.0.iter_mut().rev().enumerate() {
        *value *= scale * (i as f32 / frames(12) as f32).min(1.);
    }
    voice.0
}
