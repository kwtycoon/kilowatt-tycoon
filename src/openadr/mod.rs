//! OpenADR 3.0 DER message feed module.
//!
//! Generates real-time OpenADR 3.0 messages from the game's DER simulation
//! (solar arrays, battery storage, grid import) and streams them to an
//! in-browser overlay via the JS feed bridge.
//!
//! # Architecture
//!
//! ```text
//! SiteState (solar, BESS, grid)
//!          │
//!          ▼
//!   message_gen systems  (Bevy Update, gated on Playing state)
//!          │
//!          ▼
//!   OpenAdrMessageQueue  (Resource: in-memory log)
//!          │
//!          ▼
//!   openadr_feed_system  (WASM bridge → window.__kwtycoon_openadr_feed)
//!          │
//!          ▼
//!   protocol_feed.js     (tabbed overlay, OpenADR tab)
//! ```

#[cfg(target_arch = "wasm32")]
pub mod feed;
pub mod message_gen;
pub mod queue;
pub mod types;

use bevy::prelude::*;

use crate::states::AppState;
use message_gen::*;
use queue::OpenAdrMessageQueue;

/// Plugin that wires up OpenADR 3.0 message generation + JS feed.
pub struct OpenAdrPlugin;

impl Plugin for OpenAdrPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OpenAdrMessageQueue>();

        // Message generation systems -- run during Playing state.
        // Program registration runs first, then VEN/resource registration,
        // then telemetry (grid last to update shared timestamps), then events.
        // The clock and power dispatch must both finish before the first
        // reporter. Otherwise a tick between the battery and grid reports
        // can advance the shared timestamp before either DER samples it.
        app.add_systems(
            Update,
            (
                openadr_program_system,
                openadr_register_system,
                openadr_solar_telemetry_system,
                openadr_bess_telemetry_system,
                openadr_grid_telemetry_system,
                openadr_event_system,
                openadr_event_response_system,
                openadr_export_event_system,
                openadr_customer_price_system,
                openadr_ghg_signal_system,
                openadr_grid_alert_system,
                openadr_bess_grid_export_system,
                openadr_transformer_fire_system,
                openadr_hacker_event_system,
            )
                .chain()
                .after(crate::systems::GameSystemSet::UtilityBilling)
                .run_if(in_state(AppState::Playing)),
        );

        // WASM-only: live feed bridge to JS overlay
        #[cfg(target_arch = "wasm32")]
        {
            app.init_resource::<feed::OpenAdrFeedState>()
                .add_systems(OnEnter(AppState::Loading), feed::reset)
                .add_systems(PostUpdate, feed::openadr_feed_system);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{HackerAttackEvent, HackerDetectedEvent};
    use crate::resources::{
        GameClock, MultiSiteManager, SiteArchetype, SiteId, SiteState,
        site_energy::CarbonCreditMarket,
    };
    use crate::systems::GameSystemSet;

    #[test]
    fn solar_battery_and_grid_report_the_same_completed_tick() {
        let id = SiteId(1);
        let mut sites = MultiSiteManager::default();
        let site = SiteState::new(
            id,
            SiteArchetype::ParkingLot,
            "Test".into(),
            500.,
            1.,
            1,
            (16, 13),
        );
        sites.owned_sites.insert(id, site);
        sites.viewed_site_id = Some(id);

        let mut app = App::new();
        app.insert_resource(State::new(AppState::Playing))
            .insert_resource(sites)
            .init_resource::<CarbonCreditMarket>()
            .init_resource::<GameClock>()
            .add_message::<HackerAttackEvent>()
            .add_message::<HackerDetectedEvent>()
            .add_plugins(OpenAdrPlugin)
            .configure_sets(
                Update,
                (GameSystemSet::TimeUpdate, GameSystemSet::UtilityBilling).chain(),
            )
            .add_systems(
                Update,
                (
                    (|mut clock: ResMut<GameClock>| {
                        clock.total_game_time += queue::TELEMETRY_INTERVAL_GAME_SECS;
                    })
                    .in_set(GameSystemSet::TimeUpdate),
                    (|mut sites: ResMut<MultiSiteManager>, clock: Res<GameClock>| {
                        let site = sites.active_site_mut().unwrap();
                        site.utility_meter.interval = Some(crate::resources::EnergyInterval {
                            timestamp: clock.total_game_time,
                            limit_kva: 500.,
                            import_multiplier: 1.,
                            export_multiplier: 1.,
                            ..default()
                        });
                        site.solar_state.installed_kw_peak = 40.;
                        site.bess_state.capacity_kwh = 200.;
                    })
                    .in_set(GameSystemSet::UtilityBilling),
                ),
            );
        for tick in 1..=2 {
            app.update();
            let log = app.world().resource::<OpenAdrMessageQueue>();
            let readings: Vec<_> = log
                .event_log
                .iter()
                .filter(|entry| entry.action.ends_with(" Telemetry"))
                .collect();
            assert_eq!(readings.len(), tick * 3);
            let batch = &readings[readings.len() - 3..];
            assert_eq!(batch[0].action, "Solar Telemetry");
            assert_eq!(batch[1].action, "BESS Telemetry");
            assert_eq!(batch[2].action, "Grid Telemetry");
            assert!(batch.iter().all(|e| e.timestamp == batch[0].timestamp));
        }
    }
}
