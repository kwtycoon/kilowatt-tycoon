// Authoritative game modules used when building without graphics. The
// visual client and the headless Wasm guest compile the very same rules.
pub mod components {
    pub mod charger;
    pub mod driver;
    pub mod power;
    pub use charger::*;
    pub use driver::*;
    pub use power::*;
}

pub mod resources {
    pub mod achievements;
    pub use achievements::*;
    pub mod build_state;
    pub use build_state::*;
    pub mod charger_queue;
    pub use charger_queue::*;
    pub mod demand;
    pub use demand::*;
    pub mod game_clock {
        pub use kwt_engine::clock::*;
    }
    pub use game_clock::*;
    pub mod game_state;
    pub use game_state::*;
    pub mod hero;
    pub use hero::*;
    pub mod ledger;
    pub use ledger::*;
    pub mod multi_site;
    pub use multi_site::*;
    pub mod parts_cart;
    pub use parts_cart::*;
    pub mod player_profile;
    pub use player_profile::*;
    pub mod repair_requests;
    pub use repair_requests::*;
    pub mod rf;
    pub use rf::*;
    pub mod site_config;
    pub use site_config::*;
    pub mod site_energy;
    pub use site_energy::*;
    pub mod site_grid;
    pub use site_grid::*;
    pub mod site_upgrades;
    pub use site_upgrades::*;
    pub mod strategy;
    pub use strategy::*;
    pub mod technician;
    pub use technician::*;
}

pub mod helpers {
    pub use kwt_engine::grid::geometry::SiteProjection;
    pub mod footpaths;
    pub mod parking;
}

pub mod systems {
    pub mod build_input {
        use crate::{
            resources::{BuildTool, GameState, SiteGrid},
            systems::garage::Kit,
        };
        pub mod transaction;
    }
    pub mod garage;
    pub mod charger {
        mod protection;
        pub(crate) use protection::toggle_cable_protection;
    }
    pub mod technician {
        pub mod service;
        pub(crate) use service::policy;
        pub(crate) use service as hero;
    }
}
