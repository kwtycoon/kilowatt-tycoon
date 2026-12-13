//! Site switching logic - handle viewing different sites

use bevy::prelude::*;

use super::scene::{ChargerSyncRevision, TransformerSyncRevision};
use crate::components::SiteRoot;
use crate::events::{SiteSoldEvent, SiteSwitchEvent};
use crate::resources::MultiSiteManager;

/// System to handle site switching events (disabled while the day is running)
pub fn handle_site_switch(
    build_state: Res<crate::resources::BuildState>,
    mut switch_events: MessageReader<SiteSwitchEvent>,
    mut multi_site: ResMut<MultiSiteManager>,
) {
    if build_state.is_open {
        switch_events.read().for_each(drop);
        return;
    }
    for event in switch_events.read() {
        info!("Switching to site {:?}", event.target_site_id);

        // Switch active site ID
        if let Err(e) = multi_site.switch_to_site(event.target_site_id) {
            error!("Failed to switch site: {}", e);
            continue;
        }

        info!("Switched to site {:?}", multi_site.viewed_site_id);
    }
}

/// System to clean up entities when a site is sold
///
/// Chargers and transformers are children of the root. Forget the two
/// synchronization records for that lot even if the root is already gone.
pub fn cleanup_sold_site(
    mut commands: Commands,
    mut events: MessageReader<SiteSoldEvent>,
    site_roots: Query<(Entity, &SiteRoot)>,
    mut chargers: ResMut<ChargerSyncRevision>,
    mut transformers: ResMut<TransformerSyncRevision>,
) {
    for event in events.read() {
        info!("Cleaning up site {:?}", event.site_id);
        chargers.0.remove(&event.site_id);
        transformers.0.remove(&event.site_id);

        // Find and despawn the site root (all children despawn automatically)
        for (entity, site_root) in &site_roots {
            if site_root.site_id == event.site_id {
                commands.entity(entity).try_despawn();
                info!(
                    "Despawned site root for {:?} (all children removed)",
                    event.site_id
                );
                break;
            }
        }
    }
}
