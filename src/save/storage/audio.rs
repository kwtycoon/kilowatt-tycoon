//! Audio belongs to the device and takes effect before a company is selected.
//! Keep the plain, tiny record readable by the HTML loader before WASM starts.
use super::Device;
use crate::audio::{MusicVolume, SoundEnabled};
use bevy::prelude::*;

const KEY: &str = "kwtycoon.audio.v1";

// Practice stations disable company saves, but still use the same speakers.
#[derive(Resource)]
struct AudioStore {
    device: Device,
    last: Preference,
}

#[derive(Default, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
struct Preference {
    enabled: bool,
    music: MusicVolume,
}

impl Preference {
    fn read(device: &Device) -> Self {
        device
            .get(KEY)
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn write(self, device: &Device) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        let _lock = device.lock()?;
        device.put(
            KEY,
            &serde_json::to_string(&self).map_err(|e| e.to_string())?,
        )
    }
}

pub(in crate::save) fn install_audio(app: &mut App, device: &Device) {
    let saved = Preference::read(device);
    app.insert_resource(AudioStore {
        device: device.clone(),
        last: saved,
    })
    .insert_resource(SoundEnabled(saved.enabled))
    .insert_resource(saved.music)
    .add_systems(Last, remember);
}

fn remember(sound: Res<SoundEnabled>, volume: Res<MusicVolume>, mut store: ResMut<AudioStore>) {
    let current = Preference {
        enabled: sound.0,
        music: *volume,
    };
    if store.last != current {
        store.last = current;
        if store.device.enabled()
            && let Err(reason) = current.write(&store.device)
        {
            warn!("Could not remember sound settings. {reason}");
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn audio_survives_without_a_company_and_corrupt_preferences_start_quietly() {
    let folder = std::env::temp_dir().join(format!(
        "kwtycoon-sound-{}-{}",
        std::process::id(),
        rand::random::<u64>()
    ));
    let device = Device::Folder(folder.clone());
    assert!(!Preference::read(&device).enabled);
    let stored = Preference {
        enabled: true,
        music: MusicVolume::Soft,
    };
    stored.write(&device).unwrap();
    assert!(Preference::read(&device) == stored);
    assert_eq!(
        device.get(KEY).unwrap().unwrap(),
        r#"{"enabled":true,"music":"soft"}"#
    );
    let mut app = App::new();
    install_audio(&mut app, &device);
    crate::save::temporary_company(&mut app);
    app.world_mut().resource_mut::<SoundEnabled>().toggle();
    app.update();
    assert!(!Preference::read(&device).enabled);
    assert_eq!(Preference::read(&device).music, MusicVolume::Soft);
    device.put(KEY, "broken").unwrap();
    assert!(!Preference::read(&device).enabled);
    std::fs::remove_dir_all(folder).unwrap();
}
