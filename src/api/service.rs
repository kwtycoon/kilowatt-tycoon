//! Where the online leaderboard lives

use bevy::prelude::*;

/// The leaderboard endpoint. Absent when this copy of the game has none.
#[derive(Resource, Clone, Debug)]
pub struct LeaderboardService {
    pub url: String,
}

impl LeaderboardService {
    pub fn new(url: impl Into<String>) -> Self {
        Self { url: url.into() }
    }

    /// The site that serves the page names its own leaderboard, so a
    /// downloaded or embedded copy of the same build stays offline.
    #[cfg(target_arch = "wasm32")]
    pub fn discover() -> Option<Self> {
        let window = web_sys::window()?;
        let path = window
            .document()?
            .get_element_by_id("game-launch")?
            .get_attribute("data-leaderboard")?;
        let origin = window.location().origin().ok()?;
        Some(Self::new(format!("{origin}{path}")))
    }

    /// Native builds opt in with a full URL.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn discover() -> Option<Self> {
        std::env::var("KWT_LEADERBOARD_URL").ok().map(Self::new)
    }
}
