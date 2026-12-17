//! Adaptive music for the viewed station and short synthesized gameplay cues.
mod effects;
pub mod pcm;
mod score;

use crate::states::AppState;
use bevy::prelude::*;
use pcm::RATE;
use score::{Mix, Program};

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

/// Master switch for the score, station effects and 3D foley. Opt in per device.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundEnabled(pub bool);

impl SoundEnabled {
    pub fn toggle(&mut self) {
        self.0 = !self.0;
    }

    pub fn label(&self) -> &'static str {
        if self.0 { "Sound On" } else { "Sound Off" }
    }
}

/// A quieter score leaves mechanical cues and fault alerts at full volume.
#[derive(
    Resource, Default, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum MusicVolume {
    #[default]
    Full,
    Soft,
    Off,
}

impl MusicVolume {
    fn gain(self) -> f32 {
        match self {
            Self::Full => 1.,
            Self::Soft => 0.4,
            Self::Off => 0.,
        }
    }
    pub fn cycle(&mut self) {
        *self = match self {
            Self::Full => Self::Soft,
            Self::Soft => Self::Off,
            Self::Off => Self::Full,
        };
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "100%",
            Self::Soft => "40%",
            Self::Off => "Off",
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod platform {
    use super::*;
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen(js_namespace = kwAudio)]
    extern "C" {
        #[wasm_bindgen(js_name = silentBrowserLaunch)]
        pub fn silent_browser_launch() -> bool;
        #[wasm_bindgen(js_name = takeLoaderSound)]
        fn take_loader_sound() -> i32;
        #[wasm_bindgen(js_name = claimLoader)]
        fn claim_loader() -> f32;
        #[wasm_bindgen(js_name = loading)]
        fn loading() -> bool;
        #[wasm_bindgen(js_name = prepare)]
        fn prepare(path: &str) -> bool;
        #[wasm_bindgen(js_name = mixMusic)]
        fn mix_music(path: &str, gain: f32);
        #[wasm_bindgen(js_name = release)]
        fn release(path: &str);
        #[wasm_bindgen(js_name = playEffect)]
        fn play_effect(samples: &[f32], rate: u32);
        #[wasm_bindgen(js_name = stopEffects)]
        fn stop_effects();
    }

    pub(super) fn loader_controls(mut sound: ResMut<SoundEnabled>) {
        if let on @ 0..=1 = take_loader_sound() {
            sound.set_if_neq(SoundEnabled(on == 1));
        }
    }

    pub(super) fn music(
        In(mut program): In<Option<Program>>,
        mut mix: Local<Mix>,
        mut attached: Local<bool>,
        sound: Res<SoundEnabled>,
        volume: Res<MusicVolume>,
        time: Res<Time<Real>>,
    ) {
        if !*attached {
            // Adopt the browser's existing player and playhead, even when
            // a fast load hides the overlay before Bevy draws its first frame.
            *attached = true;
            mix.adopt_loader(claim_loader());
        }
        if loading() {
            program = Some(Program::loading(if sound.0 { volume.gain() } else { 0. }));
        }
        let ready = program.is_none_or(|p| p.gain == 0. || prepare(p.path));
        mix.step(program, ready, time.delta_secs(), |path, gain| match gain {
            Some(gain) => mix_music(path, gain),
            None => release(path),
        });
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
    pub(super) struct Track(score::Path);

    pub(super) fn music(
        In(program): In<Option<Program>>,
        mut commands: Commands,
        assets: Res<AssetServer>,
        mut tracks: Query<(Entity, &Track, Option<&mut AudioSink>)>,
        mut mix: Local<Mix>,
        time: Res<Time<Real>>,
    ) {
        let ready = program.filter(|p| p.gain > 0.).is_none_or(|p| {
            if let Some((_, _, sink)) = tracks.iter().find(|(_, key, _)| key.0 == p.path) {
                return sink.is_some();
            }
            // A load completing after a pause must not start playback.
            commands.spawn((
                Track(p.path),
                AudioPlayer::new(assets.load(p.path)),
                PlaybackSettings::LOOP.paused(),
            ));
            false
        });
        mix.step(program, ready, time.delta_secs(), |path, gain| {
            let Some((id, _, sink)) = tracks.iter_mut().find(|(_, key, _)| key.0 == path) else {
                return;
            };
            let Some(gain) = gain else {
                commands.entity(id).despawn();
                return;
            };
            if let Some(mut sink) = sink {
                if gain == 0. {
                    sink.pause();
                } else {
                    sink.set_volume(Volume::Linear(gain));
                    if sink.is_paused() {
                        sink.play();
                    }
                }
            }
        });
    }

    pub(super) fn effect(
        In(cue): In<Option<SfxKind>>,
        mut commands: Commands,
        mut assets: ResMut<Assets<AudioSource>>,
        mut cache: Local<std::collections::HashMap<SfxKind, Handle<AudioSource>>>,
    ) {
        if let Some(cue) = cue {
            let handle = cache.entry(cue).or_insert_with(|| {
                assets.add(AudioSource {
                    bytes: pcm::wav(&effects::samples(cue)).into(),
                })
            });
            commands.spawn((
                TransientSound,
                AudioPlayer::new(handle.clone()),
                PlaybackSettings::DESPAWN,
            ));
        }
    }
}

/// Short effects can still be playing when the player mutes or leaves a
/// repair. Music and continuous ambience manage their own playheads.
#[derive(Component)]
pub struct TransientSound;

fn stop_transients(
    mut commands: Commands,
    sound: Res<SoundEnabled>,
    state: Res<State<AppState>>,
    playing: Query<Entity, With<TransientSound>>,
) {
    if !sound.0 || *state.get() != AppState::Playing {
        for id in &playing {
            commands.entity(id).try_despawn();
        }
    }
}

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SoundEnabled>()
            .init_resource::<MusicVolume>()
            .add_message::<PlaySfx>();

        // Silent launches have no device, even if the menu toggles sound on.
        if app.is_plugin_added::<bevy::audio::AudioPlugin>() {
            #[cfg(target_arch = "wasm32")]
            app.add_systems(PreUpdate, platform::loader_controls);
            app.add_systems(
                PostUpdate,
                (
                    score::select.pipe(platform::music),
                    effects::select.pipe(platform::effect),
                    stop_transients,
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests;
