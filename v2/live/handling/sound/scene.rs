//! Close-up sound beds. Generate each one on demand and feed exactly the
//! same PCM to the game and to the offline frame recorder.
use super::*;
use crate::live::people::Actors;
use kilowatt_tycoon::components::{Driver, VehicleType};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Bed {
    Wake,
    Lapping,
    Tool,
}

impl Bed {
    fn samples(self) -> Vec<f32> {
        // A short equal-power overlap joins unrelated noise at the boundary.
        let size = RATE * if self == Self::Tool { 2 } else { 4 };
        let blend = RATE / 10;
        let mut pcm = Vec::with_capacity(size + blend);
        let mut seed = 0xaf924710u32;
        let mut noise = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as i32 as f32 / i32::MAX as f32
        };
        let (mut fast, mut mid, mut slow) = (0_f32, 0_f32, 0_f32);
        for i in 0..size + blend {
            let a = TAU * i as f32 / RATE as f32;
            let n = noise();
            fast += 0.72 * (n - fast);
            mid += 0.147 * (n - mid);
            slow += 0.019 * (n - slow);
            let out = match self {
                Self::Tool => {
                    let rev = 171. * a + 0.49 * (3.5 * a).sin() + 0.33 * (5. * a).sin();
                    let load = 0.72 + 0.15 * (4.5 * a).sin() + 0.12 * (7. * a).cos();
                    let motor =
                        rev.sin() * 0.027 + (rev * 5.).sin() * 0.016 + (rev * 9.).sin() * 0.011;
                    motor + (fast - mid) * load * (0.065 + 0.027 * rev.sin()) + (mid - slow) * 0.048
                }
                Self::Wake | Self::Lapping => {
                    let wash = 0.57 + 0.23 * (0.5 * a).sin() + 0.16 * (1.25 * a + 0.67).sin();
                    let wave = (slow * 0.21 + (mid - slow) * 0.062) * wash;
                    if self == Self::Wake {
                        wave * 1.8
                            + (fast - mid) * 0.021 * wash
                            + (a * 83. + (a * 0.5).sin()).sin() * 0.014
                    } else {
                        wave * 0.78
                    }
                }
            };
            pcm.push(out);
        }
        for i in 0..blend {
            let w = i as f32 * std::f32::consts::FRAC_PI_2 / blend as f32;
            pcm[i] = pcm[i + size] * w.cos() + pcm[i] * w.sin();
        }
        pcm.truncate(size);
        pcm
    }
}

#[derive(Default)]
pub(super) struct Loop {
    bed: Option<Bed>,
    source: Option<Entity>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn play(
    mut commands: Commands,
    mut playing: Local<Loop>,
    actors: Res<Actors>,
    mode: Res<ViewMode>,
    work: Res<Handling>,
    state: Res<State<AppState>>,
    sound: Res<SoundEnabled>,
    clock: Res<GameClock>,
    drivers: Query<&Driver>,
    inspection: Query<&Workshop>,
    mut film: Option<ResMut<Track>>,
    mut bank: Option<ResMut<Bank>>,
    mut assets: Option<ResMut<Assets<AudioSource>>>,
) {
    let desired = mode
        .follow
        .target
        .filter(|_| {
            mode.follow.enabled
                && !mode.flat
                && sound.0
                && *state.get() == AppState::Playing
                && !clock.is_paused()
                && inspection.is_empty()
        })
        .and_then(|id| {
            if actors.grinding.contains_key(&id) {
                return Some(Bed::Tool);
            }
            let driver = drivers.get(id).ok()?;
            (driver.vehicle_type == VehicleType::Speedboat).then_some(if work.get(id).is_some() {
                Bed::Lapping
            } else {
                Bed::Wake
            })
        });
    if desired == playing.bed {
        return;
    }
    if let Some(e) = playing.source.take() {
        commands.entity(e).try_despawn();
    }
    playing.bed = desired;
    if let Some(track) = &mut film {
        track.bed = desired.map(|bed| (bed.samples(), 0));
    } else if let (Some(bed), Some(bank), Some(assets)) = (desired, &mut bank, &mut assets) {
        let handle = bank.beds.entry(bed).or_insert_with(|| {
            let pcm = mechanism::wav(&bed.samples());
            assets.add(AudioSource { bytes: pcm.into() })
        });
        playing.source = Some(
            commands
                .spawn((AudioPlayer::new(handle.clone()), PlaybackSettings::LOOP))
                .id(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contact_and_lake_audio_have_no_dc_offset_or_clipping() {
        for bed in [Bed::Tool, Bed::Wake, Bed::Lapping] {
            let pcm = bed.samples();
            assert!(pcm.iter().all(|f| f.is_finite() && f.abs() < 0.4));
            assert!((pcm.iter().sum::<f32>() / pcm.len() as f32).abs() < 0.001);
            let energy = pcm.iter().map(|f| f * f).sum::<f32>() / pcm.len() as f32;
            assert!(energy.sqrt() > 0.006);
        }
    }
}
