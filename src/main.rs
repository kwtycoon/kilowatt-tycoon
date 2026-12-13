//! Kilowatt Tycoon - Main entry point
//!
//! A charging network simulation where the player operates
//! an EV charging network.
//!
//! ## Command-line Options
//!
//! - `--3d` with the v2 feature enables the perspective renderer (F6 toggles).
//! - `--verify-3d` exercises placement and charging on the original game.
//! - `--screenshot`: Capture screenshots of all levels to `spec/levels/`

use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;
use bevy::winit::WinitSettings;
use kilowatt_tycoon::ChargeOpsPlugin;
use kilowatt_tycoon::systems::ScreenshotMode;

#[cfg(all(feature = "v2", not(target_arch = "wasm32")))]
#[path = "../v2/live/mod.rs"]
mod live;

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
    #[cfg(all(feature = "v2", not(target_arch = "wasm32")))]
    if live {
        live::register_assets(&mut app);
    }

    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Kilowatt Tycoon".to_string(),
                    resolution: (1600_u32, 900_u32).into(),
                    fit_canvas_to_parent: true,
                    #[cfg(all(feature = "v2", not(target_arch = "wasm32")))]
                    visible: !(live
                        && (screenshot_mode || args.iter().any(|a| a == "--verify-3d"))),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                meta_check: AssetMetaCheck::Never,
                ..default()
            }),
    )
    .add_plugins(ChargeOpsPlugin);
    #[cfg(all(feature = "v2", not(target_arch = "wasm32")))]
    if live {
        live::install(&mut app);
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
