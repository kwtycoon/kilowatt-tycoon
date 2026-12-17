//! Only the lead in the current close-up makes handling sounds. Key off
//! actual mechanism motion so freezing, opening an inspector, switching
//! customers or scrubbing backwards never replays a stale click.
mod mechanism;
mod scene;
mod service;

use super::{Handling, HandlingPose, VisitStep};
use crate::live::{
    ViewMode,
    workshop::{View, Workshop},
};
use bevy::{
    audio::{AudioPlayer, AudioSource, PlaybackSettings},
    prelude::*,
};
use kilowatt_tycoon::{audio::SoundEnabled, resources::GameClock, states::AppState};
#[cfg(not(target_arch = "wasm32"))]
use std::{io::Write, path::Path};

use kilowatt_tycoon::audio::pcm::{RATE, wav};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum Cue {
    Click,
    Seat,
    Withdraw,
    Bind,
    Reel,
    Cover,
    Contactors,
    Unlock,
    FilterTap,
    Bristles,
    SpinUp,
    Coast,
    Sever,
    Footfall,
}

#[derive(Default, Resource)]
struct Bank {
    sources: std::collections::HashMap<(Cue, bool), Handle<AudioSource>>,
    beds: std::collections::HashMap<scene::Bed, Handle<AudioSource>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Subject {
    Visit(Entity),
    Bench(Entity, usize, View),
}

#[derive(Clone, Copy, PartialEq)]
enum Mechanism {
    Pressed,
    Checking,
    Trapped,
    Releasing,
    Locked,
    Moving,
    Stored,
}

#[derive(Clone, Copy)]
struct Sample {
    subject: Subject,
    state: Mechanism,
    heavy: bool,
    effort: bool,
    lid: bool,
    paying_out: bool,
}

impl Sample {
    fn visit(id: Entity, p: &HandlingPose) -> Self {
        use VisitStep::*;
        Self {
            subject: Subject::Visit(id),
            heavy: p.action.model != 1,
            state: if p.step == Stuck && p.rescue.is_some_and(|r| !r.withdrawing()) {
                if !p.caught {
                    Mechanism::Locked
                } else if p.latch >= 0.89 {
                    Mechanism::Releasing
                } else {
                    Mechanism::Trapped
                }
            } else if p.latch > 0.42 {
                Mechanism::Pressed
            } else if p.step == Stuck && p.caught {
                Mechanism::Trapped
            } else if p.step == Check {
                Mechanism::Checking
            } else if p.stationed() || p.step == Insert {
                // The spring catches in the final part of Insert, before
                // the driver steps away and the station starts metering.
                Mechanism::Locked
            } else if matches!(p.step, Exit | Approach | BackToDoor | Board | Dock | Lift) {
                Mechanism::Stored
            } else {
                Mechanism::Moving
            },
            effort: p.action.effort.abs() > 0.47,
            lid: p.lid > 0.18,
            paying_out: matches!(p.step, Carry | ReturnLead),
        }
    }

    fn bench(w: &Workshop) -> Option<Self> {
        if !w.playing || !w.has_motion() {
            return None;
        }
        let (pressed, seated, ac) = w.mechanism();
        Some(Self {
            subject: Subject::Bench(w.unit, w.head, w.view),
            heavy: !ac,
            state: if pressed {
                Mechanism::Pressed
            } else if seated {
                Mechanism::Locked
            } else {
                Mechanism::Moving
            },
            effort: false,
            lid: false,
            paying_out: false,
        })
    }

    fn events(self, before: Self, mut emit: impl FnMut(Cue)) {
        use Mechanism::*;
        if self.subject != before.subject {
            return;
        }
        if self.state != before.state {
            match (before.state, self.state) {
                (_, Pressed | Releasing) => emit(Cue::Click),
                (Pressed, Locked | Stored | Checking) => emit(Cue::Seat),
                (Checking, Locked) => emit(Cue::Contactors),
                (Trapped | Releasing, Locked) => emit(Cue::Unlock),
                (Pressed, Moving) => emit(Cue::Withdraw),
                _ => {}
            }
        }
        if self.effort && !before.effort {
            emit(Cue::Bind);
        }
        if self.lid != before.lid {
            emit(Cue::Cover);
        }
        if self.heavy && self.paying_out && !before.paying_out {
            emit(Cue::Reel);
        }
    }
}

pub(super) fn install(app: &mut App) {
    if !app.is_plugin_added::<bevy::audio::AudioPlugin>() {
        // The frame mixer writes directly to the film, without a device.
        if std::env::var_os("KW_CONNECTOR_AUDIO").is_none() {
            return;
        }
    } else {
        app.init_resource::<Bank>();
    }
    app.add_systems(
        PostUpdate,
        (
            play.after(crate::live::people::SkinStage),
            scene::play.after(crate::live::people::SkinStage),
        ),
    );
}

type FollowAudio<'s> = (
    Local<'s, Option<(Entity, Entity)>>,
    Local<'s, Option<(Entity, f32, bool)>>,
);

#[allow(clippy::too_many_arguments)]
fn play(
    mut commands: Commands,
    mut before: Local<Option<Sample>>,
    (mut motor, mut carrying): FollowAudio,
    actors: Res<crate::live::people::Actors>,
    units: Query<&kilowatt_tycoon::components::Charger>,
    mut contact: Local<service::Latch>,
    garage: Res<crate::live::garage::Garage>,
    work: Res<Handling>,
    mode: Res<ViewMode>,
    clock: Res<GameClock>,
    sound: Res<SoundEnabled>,
    state: Res<State<AppState>>,
    inspection: Query<&Workshop>,
    mut bank: Option<ResMut<Bank>>,
    mut assets: Option<ResMut<Assets<AudioSource>>>,
    mut film: Option<ResMut<Track>>,
) {
    if let Some(track) = &mut film {
        track.gap += 1;
        if track.gap > 2 {
            track.voices.clear();
        }
    }
    let now = if !sound.0 || mode.flat || *state.get() != AppState::Playing {
        None
    } else if let Ok(w) = inspection.single() {
        Sample::bench(w)
    } else if mode.follow.enabled && !clock.is_paused() {
        mode.follow
            .target
            .and_then(|id| Some(Sample::visit(id, work.get(id)?)))
    } else {
        None
    };
    let prev = std::mem::replace(&mut *before, now);
    let mut play_cue = |cue, light: bool| {
        if let Some(track) = &mut film {
            track.voices.push((mechanism::samples(cue, light), 0));
        } else if let (Some(bank), Some(assets)) = (&mut bank, &mut assets) {
            let sample = bank.sources.entry((cue, light)).or_insert_with(|| {
                let bytes = wav(&mechanism::samples(cue, light));
                assets.add(AudioSource {
                    bytes: bytes.into(),
                })
            });
            commands.spawn((
                kilowatt_tycoon::audio::TransientSound,
                AudioPlayer::new(sample.clone()),
                PlaybackSettings::DESPAWN,
            ));
        }
    };
    // Compare power only for the same followed actor. Switching cameras
    // or guarding the unit must never sound like a successful cut.
    let followed = mode.follow.target.filter(|_| {
        mode.follow.enabled
            && !mode.flat
            && sound.0
            && *state.get() == AppState::Playing
            && inspection.is_empty()
    });
    if !clock.is_paused() {
        use kilowatt_tycoon::components::FaultType;
        // The plug clicks free before the retractor runs home. Time the
        // loaded footfalls to the actual change of supporting foot.
        let load = followed.and_then(|id| {
            let take = actors.loot.values().find(|t| t.carrier == id)?;
            let legs = take.lead.legs?;
            Some((id, take.elapsed, legs[0][2].y < legs[1][2].y))
        });
        if let (Some((id, t, foot)), Some((prior, last, other))) = (load, *carrying)
            && id == prior
        {
            if last < 0.80 && t >= 0.80 {
                play_cue(Cue::Withdraw, false);
            }
            if last < 0.92 && t >= 0.92 {
                play_cue(Cue::Reel, false);
            }
            if t > kilowatt_tycoon::components::StolenCable::PICKUP && foot != other {
                play_cue(Cue::Footfall, foot);
            }
        }
        *carrying = load;
        let powered = followed.and_then(|id| Some((id, *actors.motors.get(&id)?)));
        if *motor != powered {
            if powered.is_some() {
                play_cue(Cue::SpinUp, false);
            } else if let Some((actor, unit)) = *motor
                && followed == Some(actor)
            {
                let parted = units.get(unit).is_ok_and(|c| {
                    matches!(
                        c.current_fault,
                        Some(FaultType::CableDamage | FaultType::CableTheft)
                    )
                });
                play_cue(if parted { Cue::Sever } else { Cue::Coast }, false);
            }
            *motor = powered;
        }
    }
    if let Some(s) = &garage.active {
        if sound.0 && !clock.is_paused() && *state.get() == AppState::Playing {
            use crate::live::garage::Click;
            let light = s.light_lead();
            if let Some(hit) = s.service_click() {
                play_cue(
                    match hit {
                        Click::PickUp => Cue::Cover,
                        Click::Detent => Cue::Click,
                        Click::Ratchet => Cue::Unlock,
                        Click::Stop => Cue::Withdraw,
                    },
                    light,
                );
            }
            contact.advance(s.unit(), s.work(), s.placed_by_hand(), |cue| {
                play_cue(cue, light)
            });
        }
    } else {
        *contact = default();
        if let Some((current, last)) = now.zip(prev) {
            current.events(last, |cue| play_cue(cue, !current.heavy));
        }
    }
}

// During a fixed-rate export, mix one block per *captured* frame. Neither
// GPU readback duration nor the speed of the sound device affects the result.
#[derive(Resource)]
pub(in crate::live) struct Track {
    #[cfg(not(target_arch = "wasm32"))]
    output: std::fs::File,
    voices: Vec<(Vec<f32>, usize)>,
    bed: Option<(Vec<f32>, usize)>,
    gap: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl Track {
    pub(in crate::live) fn open(dir: &Path) -> Self {
        Self {
            output: std::fs::File::create_new(dir.join("lead.pcm")).expect("new audio track"),
            voices: vec![],
            bed: None,
            gap: 0,
        }
    }

    pub(in crate::live) fn frame(world: &mut World) {
        if let Some(mut track) = world.get_resource_mut::<Self>() {
            const BLOCK: usize = RATE / 30;
            let mut mix = [0.; BLOCK];
            if let Some((pcm, pos)) = &mut track.bed {
                for out in &mut mix {
                    *out = pcm[*pos];
                    *pos = (*pos + 1) % pcm.len();
                }
            }
            track.voices.retain_mut(|(samples, pos)| {
                for (dst, src) in mix.iter_mut().zip(&samples[*pos..]) {
                    *dst += *src;
                }
                *pos += BLOCK;
                *pos < samples.len()
            });
            track
                .output
                .write_all(&kilowatt_tycoon::audio::pcm::pcm(&mix))
                .expect("sound export");
            track.gap = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latch_and_reel_are_driven_by_the_pose_without_retriggering_on_a_hold() {
        use crate::live::handling::plan::Plan;
        use kilowatt_tycoon::components::VehicleType;
        for model in [1, 3] {
            let mut plan = Plan::new(
                Transform::from_xyz(0., 0., 4.),
                VehicleType::Compact,
                Some(0),
                model,
                Transform::from_xyz(0., 0.055, 0.),
                None,
            );
            plan.set_condition(1.);
            let mut sound = Vec::new();
            let mut last = Sample::visit(Entity::PLACEHOLDER, &plan.sample(0., false));
            for returning in [false, true] {
                if returning {
                    let mut end = plan.end;
                    plan.catch_latch(&mut end);
                }
                let frames = (plan.end * 60.).ceil() as usize;
                for frame in 0..=frames {
                    let t = if returning { frames - frame } else { frame };
                    let now =
                        Sample::visit(Entity::PLACEHOLDER, &plan.sample(t as f32 / 60., returning));
                    now.events(last, |c| sound.push(c));
                    now.events(now, |_| panic!("duplicate cue on pause"));
                    last = now;
                }
            }
            let count = |c: Cue| sound.iter().filter(|&&k| k == c).count();
            assert_eq!(count(Cue::Seat), 2);
            assert_eq!(count(Cue::Click), 4);
            // One poor fit and two attempts. The handover starts beyond
            // the catch and must not simulate a third failed pull.
            assert_eq!(count(Cue::Bind), 3);
            assert_eq!(count(Cue::Reel), if model == 1 { 0 } else { 2 });
            assert_eq!(count(Cue::Withdraw), 2);
            assert_eq!(count(Cue::Cover), 2);
        }
    }

    #[test]
    fn a_real_retry_has_one_power_confirmation_and_one_unlock() {
        use super::super::{PlugPhase, VisitStep, tests::stuck_visit};
        use kilowatt_tycoon::components::VehicleType;
        let mut visitor = stuck_visit(VehicleType::Compact, Some(0), 4, 0., false);
        let mut phase = PlugPhase::Fitting;
        let id = Entity::PLACEHOLDER;
        let mut last = Sample::visit(id, &visitor.frame(false));
        let mut hold = 0;
        let mut squeezes = 0;
        let mut cues = Vec::new();
        for _ in 0..2000 {
            let leaving = phase != PlugPhase::Fitting;
            if phase == PlugPhase::Stuck {
                hold += 1;
                if hold < 390 {
                    visitor.latch.attend(
                        visitor.plan.service_stance(),
                        Some(super::super::Helper::Operator),
                        1. / 60.,
                    );
                }
            }
            if visitor.handle(&mut phase, 1. / 30., leaving, leaving && hold < 390) {
                break;
            }
            let pose = visitor.frame(matches!(phase, PlugPhase::Returning | PlugPhase::Stuck));
            let now = Sample::visit(id, &pose);
            now.events(last, |cue| {
                if cue == Cue::Contactors {
                    assert_eq!(pose.step, VisitStep::StepAway);
                }
                if cue == Cue::Unlock {
                    assert_eq!(squeezes, 1);
                    assert_eq!(pose.indicator(), 2);
                }
                if cue == Cue::Click && now.state == Mechanism::Releasing {
                    assert!(pose.caught);
                    squeezes += 1;
                }
                cues.push(cue);
            });
            now.events(now, |_| panic!("sound repeated while paused"));
            last = now;
        }
        for cue in [Cue::Unlock, Cue::Contactors] {
            assert_eq!(cues.iter().filter(|&&c| c == cue).count(), 1, "{cues:?}");
        }
    }

    #[test]
    fn all_original_cues_have_bounded_peaks_clean_tails_and_valid_pcm_sizes() {
        for cue in [
            Cue::Click,
            Cue::Seat,
            Cue::Withdraw,
            Cue::Bind,
            Cue::Reel,
            Cue::Cover,
            Cue::Contactors,
            Cue::Unlock,
            Cue::FilterTap,
            Cue::Bristles,
            Cue::SpinUp,
            Cue::Coast,
            Cue::Sever,
            Cue::Footfall,
        ] {
            for light in [true, false] {
                let samples = mechanism::samples(cue, light);
                let peak = samples.iter().fold(0_f32, |p, v| p.max(v.abs()));
                assert!((0.025..0.87).contains(&peak), "{cue:?} {light} {peak}");
                assert_eq!(samples[0], 0.);
                assert!(samples.last().unwrap().abs() < 0.0005);
                let wave = wav(&samples);
                assert_eq!(&wave[..4], b"RIFF");
                assert_eq!(wave.len(), 44 + 2 * samples.len());
            }
        }
    }
}
