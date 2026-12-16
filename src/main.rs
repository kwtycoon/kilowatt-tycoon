//! Kilowatt Tycoon - Main entry point
//!
//! A charging network simulation where the player operates
//! an EV charging network.
//!
//! ## Command-line Options
//!
//! - `--3d` with the v2 feature enables the perspective renderer (F6 toggles).
//! - `--verify-3d` exercises placement and charging on the original game.
//! - `--mute` runs without a native audio device. Automatic for tests and captures.
//! - `--screenshot`: Capture screenshots of all levels to `spec/levels/`

use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;
use bevy::winit::WinitSettings;
use kilowatt_tycoon::ChargeOpsPlugin;
use kilowatt_tycoon::systems::ScreenshotMode;

#[cfg(feature = "v2")]
#[path = "../v2/live/mod.rs"]
mod live;

/// A capture can still produce its own PCM track without opening speakers.
/// Keep this separate from the in-game setting, which tests can toggle.
#[cfg(not(target_arch = "wasm32"))]
fn silent_run(args: &[String], env: impl Fn(&str) -> bool) -> bool {
    args.iter().any(|arg| {
        matches!(
            arg.as_str(),
            "--screenshot" | "--mute" | "--silent" | "--no-audio"
        ) || arg.starts_with("--verify-")
            || arg.starts_with("--catalog-")
            || arg.starts_with("--record-")
    }) || [
        "KW_MUTE",
        "KW_ROUTE_FRAMES",
        "KW_TOUR_FRAMES",
        "KW_VIDEO_PIPE",
        "CODEX_THREAD_ID",
        "CODEX_CI",
    ]
    .into_iter()
    .any(env)
}

#[cfg(all(feature = "v2", target_arch = "wasm32"))]
fn start_in_3d() -> bool {
    // The classic launch skips the 3D asset downloads entirely. F6 in a
    // regular 3D game instead switches cameras on the same simulation.
    let query = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default();
    !query
        .trim_start_matches('?')
        .split('&')
        .any(|s| s == "view=2d")
}

fn main() {
    // WASM: install panic hook so panics show in the browser console
    #[cfg(target_arch = "wasm32")]
    console_error_panic_hook::set_once();

    // Parse command-line arguments
    let args: Vec<String> = std::env::args().collect();
    let screenshot_mode = args.iter().any(|arg| arg == "--screenshot");

    if screenshot_mode {
        println!("Screenshot mode enabled - will capture all levels");
    }

    let mut app = App::new();
    #[cfg(all(feature = "v2", not(target_arch = "wasm32")))]
    let live = args.iter().any(|a| a == "--3d" || a == "--verify-3d");
    #[cfg(all(feature = "v2", target_arch = "wasm32"))]
    let live = start_in_3d();
    #[cfg(not(feature = "v2"))]
    let live = false;
    #[cfg(feature = "v2")]
    if live {
        live::register_assets(&mut app);
    }

    let plugins = DefaultPlugins
        .set(WindowPlugin {
            primary_window: Some(Window {
                title: "Kilowatt Tycoon".to_string(),
                resolution: (1600_u32, 900_u32).into(),
                fit_canvas_to_parent: true,
                #[cfg(all(feature = "v2", not(target_arch = "wasm32")))]
                visible: !(live && (screenshot_mode || args.iter().any(|a| a == "--verify-3d"))),
                ..default()
            }),
            ..default()
        })
        .set(AssetPlugin {
            meta_check: AssetMetaCheck::Never,
            ..default()
        });
    #[cfg(not(target_arch = "wasm32"))]
    let silent = silent_run(&args, |key| std::env::var_os(key).is_some());
    #[cfg(target_arch = "wasm32")]
    let silent = kilowatt_tycoon::audio::silent_browser_launch();
    let plugins = if silent {
        println!("Silent run. Speaker output disabled.");
        plugins.disable::<bevy::audio::AudioPlugin>()
    } else {
        plugins
    };
    app.add_plugins(plugins);
    if silent {
        // Normal asset loading and sound controls still work during
        // verification, but no mixer, device or playback systems exist.
        app.init_asset::<bevy::audio::AudioSource>()
            .init_asset_loader::<bevy::audio::AudioLoader>();
        if std::env::var_os("KW_CONNECTOR_AUDIO").is_none() {
            app.insert_resource(kilowatt_tycoon::audio::SoundEnabled(false));
        }
    }
    app.add_plugins(ChargeOpsPlugin);
    if !live {
        kilowatt_tycoon::ui::build_catalog::install_classic(&mut app);
    }
    #[cfg(feature = "v2")]
    if live {
        app.add_plugins(live::LivePlugin);
    }

    // WASM: use reactive update mode to avoid spinning the event loop far beyond
    // the browser's ~60 Hz refresh rate, which wastes CPU for no visual benefit.
    // Native: use the default game() preset (continuous when focused, reactive when not).
    #[cfg(target_arch = "wasm32")]
    app.insert_resource(WinitSettings {
        focused_mode: bevy::winit::UpdateMode::reactive(std::time::Duration::from_secs_f32(
            1.0 / 60.0,
        )),
        unfocused_mode: bevy::winit::UpdateMode::reactive(std::time::Duration::from_secs_f32(
            1.0 / 30.0,
        )),
    });
    #[cfg(not(target_arch = "wasm32"))]
    app.insert_resource(WinitSettings::game());

    // Enable screenshot mode if requested
    if screenshot_mode {
        app.insert_resource(ScreenshotMode {
            enabled: true,
            ..default()
        });
    }

    app.run();
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn silent_launch_stays_quiet_when_a_test_toggles_sound_and_raises_an_alarm() {
    use kilowatt_tycoon::audio::{AudioPlugin, PlaySfx, SfxKind, SoundEnabled};
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(SoundEnabled(false))
        .add_plugins(AudioPlugin);
    app.world_mut().resource_mut::<SoundEnabled>().toggle();
    app.world_mut().write_message(PlaySfx(SfxKind::AlarmTheft));
    app.update();
    let world = app.world_mut();
    assert!(world.resource::<SoundEnabled>().0);
    assert_eq!(world.query::<&AudioPlayer>().iter(world).count(), 0);
    assert_eq!(world.query::<&AudioSink>().iter(world).count(), 0);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn native_launch_audio_is_isolated_from_play_and_recording() {
    assert!(!silent_run(&["--3d".into()], |_| false));
    assert!(!silent_run(&[], |_| false));
    for flag in [
        "--verify-3d",
        "--verify-hero",
        "--screenshot",
        "--catalog-addons",
        "--record-neighborhoods",
        "--mute",
    ] {
        assert!(silent_run(&[flag.into()], |_| false), "{flag}");
    }
    for key in [
        "KW_MUTE",
        "KW_TOUR_FRAMES",
        "KW_ROUTE_FRAMES",
        "KW_VIDEO_PIPE",
        "CODEX_THREAD_ID",
        "CODEX_CI",
    ] {
        assert!(silent_run(&["--3d".into()], |k| k == key), "{key}");
    }
}
