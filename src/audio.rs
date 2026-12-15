//! Two independent loops. Speed changes crossfade between them, retaining
//! each playhead. Pausing holds both and leaving the day releases both.

mod effects;
pub mod pcm;

use crate::{
    resources::{BuildState, GameClock, GameSpeed},
    states::AppState,
};
use bevy::prelude::*;
use pcm::RATE;

const TRACKS: [&str; 2] = [
    "sounds/background-sound.ogg",
    "sounds/background-sound-fast.ogg",
];

/// In ascending priority for simultaneous events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SfxKind {
    Payment,
    Place,
    Repair,
    Fault,
    AlarmTheft,
}

#[derive(Event, Message, Clone, Copy, Debug)]
pub struct PlaySfx(pub SfxKind);

/// Global toggle for music and effects, saved with player preferences.
#[derive(Resource, Debug, Clone)]
pub struct SoundEnabled(pub bool);

impl Default for SoundEnabled {
    fn default() -> Self {
        Self(true)
    }
}

impl SoundEnabled {
    pub fn toggle(&mut self) {
        self.0 = !self.0;
    }

    pub fn label(&self) -> &'static str {
        if self.0 { "Sound On" } else { "Sound Off" }
    }
}

#[derive(Default)]
struct Mix {
    fast: f32,
    volume: f32,
}

impl Mix {
    fn levels(&mut self, speed: GameSpeed, dt: f32) -> [f32; 2] {
        let step = dt / 0.45;
        let fast = if speed == GameSpeed::Fast { 1. } else { 0. };
        // Start directly on the selected arrangement. Never fetch the other
        // track just to fade it out when opening the station in fast mode.
        if self.volume == 0. {
            self.fast = fast;
        }
        self.fast += (fast - self.fast).clamp(-step, step);
        let target = if speed == GameSpeed::Service {
            0.35
        } else {
            1.
        };
        self.volume += (target - self.volume).clamp(-step, step);
        // Equal power through the middle of a speed transition.
        [
            (1. - self.fast).sqrt() * self.volume,
            self.fast.sqrt() * self.volume,
        ]
    }
}

/// None releases both players. A zero gain pauses a player in place.
fn score(
    state: Res<State<AppState>>,
    build: Res<BuildState>,
    clock: Res<GameClock>,
    sound: Res<SoundEnabled>,
    time: Res<Time<Real>>,
    mut mix: Local<Mix>,
) -> Option<[f32; 2]> {
    if !build.is_open || !matches!(state.get(), AppState::Playing | AppState::Paused) {
        *mix = Mix::default();
        return None;
    }
    if !sound.0 || clock.is_paused() || *state.get() == AppState::Paused {
        return Some([0.; 2]);
    }
    Some(mix.levels(clock.speed, time.delta_secs()))
}

#[cfg(target_arch = "wasm32")]
mod platform {
    use super::*;
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen(module = "/src/browser_audio.js")]
    extern "C" {
        #[wasm_bindgen(js_name = silentBrowserLaunch)]
        pub fn silent_browser_launch() -> bool;
        #[wasm_bindgen(js_name = mixMusic)]
        fn mix_music(path: &str, gain: f32);
        #[wasm_bindgen(js_name = stopMusic)]
        fn stop_music();
        #[wasm_bindgen(js_name = playEffect)]
        fn play_effect(samples: &[f32], rate: u32);
        #[wasm_bindgen(js_name = stopEffects)]
        fn stop_effects();
    }

    pub(super) fn music(In(levels): In<Option<[f32; 2]>>, mut last: Local<Option<[f32; 2]>>) {
        if *last == levels {
            return;
        }
        *last = levels;
        if let Some(levels) = levels {
            for (path, gain) in TRACKS.into_iter().zip(levels) {
                mix_music(path, gain);
            }
        } else {
            stop_music();
        }
    }

    pub(super) fn effect(
        In(cue): In<Option<SfxKind>>,
        mut cache: Local<std::collections::HashMap<SfxKind, Vec<f32>>>,
        sound: Res<SoundEnabled>,
        state: Res<State<AppState>>,
    ) {
        if (sound.is_changed() && !sound.0)
            || (state.is_changed() && *state.get() != AppState::Playing)
        {
            stop_effects();
        }
        if let Some(cue) = cue {
            let samples = cache.entry(cue).or_insert_with(|| effects::samples(cue));
            play_effect(samples, RATE as u32);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use platform::silent_browser_launch;

#[cfg(not(target_arch = "wasm32"))]
mod platform {
    use super::*;
    use bevy::audio::Volume;

    #[derive(Component)]
    pub(super) struct Track(usize);

    pub(super) fn music(
        In(levels): In<Option<[f32; 2]>>,
        mut commands: Commands,
        assets: Res<AssetServer>,
        mut tracks: Query<(Entity, &Track, Option<&mut AudioSink>)>,
    ) {
        let mut loaded = [false; 2];
        for (id, track, sink) in &mut tracks {
            let Some(levels) = levels else {
                commands.entity(id).despawn();
                continue;
            };
            loaded[track.0] = true;
            if let Some(mut sink) = sink {
                let gain = levels[track.0];
                if gain == 0. {
                    if !sink.is_paused() {
                        sink.pause();
                    }
                } else {
                    if sink.volume() != Volume::Linear(gain) {
                        sink.set_volume(Volume::Linear(gain));
                    }
                    if sink.is_paused() {
                        sink.play();
                    }
                }
            }
        }
        if let Some(levels) = levels {
            for (index, gain) in levels.into_iter().enumerate() {
                if !loaded[index] && gain > 0. {
                    // A slow asset load must never start playing over a paused menu.
                    commands.spawn((
                        Track(index),
                        AudioPlayer::new(assets.load(TRACKS[index])),
                        PlaybackSettings::LOOP.paused(),
                    ));
                }
            }
        }
    }

    #[derive(Component)]
    pub(super) struct Effect;

    pub(super) fn effect(
        In(cue): In<Option<SfxKind>>,
        mut commands: Commands,
        mut assets: ResMut<Assets<AudioSource>>,
        mut cache: Local<std::collections::HashMap<SfxKind, Handle<AudioSource>>>,
        sound: Res<SoundEnabled>,
        state: Res<State<AppState>>,
        playing: Query<Entity, With<Effect>>,
    ) {
        if !sound.0 || *state.get() != AppState::Playing {
            for id in &playing {
                commands.entity(id).try_despawn();
            }
        }
        if let Some(cue) = cue {
            let handle = cache.entry(cue).or_insert_with(|| {
                assets.add(AudioSource {
                    bytes: pcm::wav(&effects::samples(cue)).into(),
                })
            });
            commands.spawn((
                Effect,
                AudioPlayer::new(handle.clone()),
                PlaybackSettings::DESPAWN,
            ));
        }
    }
}

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SoundEnabled>().add_message::<PlaySfx>();

        // Silent launches have no device, even if the menu toggles sound on.
        if app.is_plugin_added::<bevy::audio::AudioPlugin>() {
            app.add_systems(
                PostUpdate,
                (
                    score.pipe(platform::music),
                    effects::select.pipe(platform::effect),
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests;
