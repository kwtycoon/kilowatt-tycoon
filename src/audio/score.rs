//! Music follows the station on screen, independent of the simulation tick.
//! Keep its two playheads through speed changes. Never load the alternate
//! performance until it actually becomes audible.
use super::{MusicVolume, SoundEnabled};
use crate::{
    resources::{BuildState, GameClock, GameSpeed, MultiSiteManager, SiteArchetype},
    states::{AppState, SetupStep},
};
use bevy::prelude::*;
use std::collections::HashMap;

pub(super) type Path = &'static str;
pub(super) const LOADING: Path = "sounds/score/ignition.ogg";
const MENU: Path = "sounds/score/dispatch.ogg";
const REPAIR: Path = "sounds/score/bench.ogg";

fn station(site: SiteArchetype) -> [Path; 2] {
    macro_rules! pair {
        ($name:literal) => {
            [
                concat!("sounds/score/", $name, ".ogg"),
                concat!("sounds/score/", $name, "-fast.ogg"),
            ]
        };
    }
    match site {
        SiteArchetype::ParkingLot => pair!("first-street"),
        SiteArchetype::GasStation => pair!("express"),
        SiteArchetype::FleetDepot => pair!("fleet"),
        SiteArchetype::ScooterHub => pair!("alley"),
        SiteArchetype::Marina => pair!("marina"),
        SiteArchetype::Frostpeak => pair!("frostpeak"),
        SiteArchetype::Curbside => pair!("canal-street"),
        SiteArchetype::Dirtworks => pair!("dirtworks"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Program {
    pub path: Path,
    // The inactive speed can resume in place, even after a trip to the garage.
    station: Option<[Path; 2]>,
    pub gain: f32,
}

impl Program {
    pub fn loading(gain: f32) -> Self {
        Self {
            path: LOADING,
            station: None,
            gain,
        }
    }

    fn choose(
        state: AppState,
        site: Option<SiteArchetype>,
        setup: bool,
        speed: GameSpeed,
        gain: f32,
    ) -> Option<Self> {
        match state {
            AppState::Loading => Some(Self::loading(gain)),
            AppState::DayEnd | AppState::GameOver => None,
            AppState::MainMenu
            | AppState::CharacterSetup
            | AppState::Playing
            | AppState::Paused => {
                let Some(site) = site
                    .filter(|_| !setup && matches!(state, AppState::Playing | AppState::Paused))
                else {
                    return Some(Self {
                        path: MENU,
                        station: None,
                        gain,
                    });
                };
                let pair = station(site);
                let (path, gain) = match speed {
                    GameSpeed::Service => (REPAIR, gain * 0.56),
                    GameSpeed::Fast => (pair[1], gain),
                    _ => (pair[0], gain),
                };
                Some(Self {
                    path,
                    station: Some(pair),
                    gain,
                })
            }
        }
    }
}

pub(super) fn select(
    state: Res<State<AppState>>,
    sites: Res<MultiSiteManager>,
    setup: Option<Res<SetupStep>>,
    build: Res<BuildState>,
    clock: Res<GameClock>,
    sound: Res<SoundEnabled>,
    music: Res<MusicVolume>,
) -> Option<Program> {
    let paused = *state.get() == AppState::Paused
        || (*state.get() == AppState::Playing
            && setup.is_none()
            && (build.is_open || clock.in_service())
            && clock.is_paused());
    Program::choose(
        *state.get(),
        sites.active_site().map(|s| s.archetype),
        setup.is_some(),
        clock.running_speed(),
        if sound.0 && !paused { music.gain() } else { 0. },
    )
}

#[derive(Default)]
pub(super) struct Mix {
    to: Option<(Path, f32)>,
    remaining: f32,
    levels: HashMap<Path, f32>,
}

impl Mix {
    #[cfg(target_arch = "wasm32")]
    pub fn adopt_loader(&mut self, gain: f32) {
        if gain >= 0. {
            self.levels.insert(LOADING, gain);
        }
    }

    /// The platform reports readiness before we let go of the outgoing cue.
    /// A dropped channel gets None. A zero level holds its playback position.
    pub fn step(
        &mut self,
        program: Option<Program>,
        ready: bool,
        dt: f32,
        mut apply: impl FnMut(Path, Option<f32>),
    ) {
        let target = program.filter(|p| p.gain > 0.).map(|p| (p.path, p.gain));
        if self.to != target {
            self.remaining = if self.to.is_none() { 0.36 } else { 1.15 };
            self.to = target;
        }
        if let Some((path, _)) = target {
            self.levels.entry(path).or_default();
        }
        let step = if target.is_none() || self.remaining <= dt && ready {
            1.
        } else if !ready {
            0.
        } else {
            dt / self.remaining
        };
        self.remaining *= 1. - step;
        self.levels.retain(|&path, level| {
            let gain = target
                .filter(|(key, _)| *key == path)
                .map_or(0., |(_, gain)| gain);
            // Interpolate power, including when reversing an unfinished fade.
            let next = if step == 1. {
                gain
            } else if step == 0. || *level == gain {
                *level
            } else {
                (level.powi(2) * (1. - step) + gain.powi(2) * step).sqrt()
            };
            let keep = next > 0.
                || program.is_some_and(|p| {
                    p.path == path || p.station.is_some_and(|pair| pair.contains(&path))
                });
            if !keep || *level != next {
                apply(path, keep.then_some(next));
                *level = next;
            }
            keep
        });
    }
}

#[cfg(test)]
mod tests;
