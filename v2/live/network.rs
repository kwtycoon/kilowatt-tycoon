//! Select a source of confirmed game state at startup. Both paths use the
//! same LivePlugin, asset pipeline, scene, input and character rigs.
use super::deck;
use bevy::prelude::*;
use kilowatt_tycoon::{network::Session, resources::*};

#[cfg(not(target_arch = "wasm32"))]
mod demo;
#[cfg(target_arch = "wasm32")]
mod web;

pub fn requested() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        super::preview::option("network-demo")
    }
    #[cfg(target_arch = "wasm32")]
    {
        web::requested()
    }
}

pub fn connect(app: &mut App, screenshot: bool) -> Result<(), String> {
    app.init_resource::<Session>();
    #[cfg(not(target_arch = "wasm32"))]
    demo::install(app, screenshot)?;
    #[cfg(target_arch = "wasm32")]
    {
        let _ = screenshot;
        web::install(app);
    }
    Ok(())
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<ServiceContact>();
    app.world_mut().resource_mut::<super::ViewMode>().connected = true;
    app.world_mut().resource_mut::<TutorialState>().skip();
    deck::network::install(app);
}
