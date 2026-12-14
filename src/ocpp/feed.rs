//! Incremental OCPP messages for the browser's nerd curtain.
use bevy::prelude::*;

use super::ports_registry::PortsRegistry;
use super::queue::OcppMessageQueue;
use crate::protocol_feed;

#[derive(Resource, Default)]
pub struct OcppFeedState {
    last_pushed_index: usize,
}

/// Start a fresh log on a new game, keeping history across days and pauses.
pub fn reset(
    mut queue: ResMut<OcppMessageQueue>,
    mut ports: ResMut<PortsRegistry>,
    mut state: ResMut<OcppFeedState>,
) {
    let enabled = queue.enabled;
    let endpoint = std::mem::take(&mut queue.endpoint_url);
    *queue = default();
    queue.enabled = enabled;
    queue.endpoint_url = endpoint;
    ports.entries.clear();
    *state = default();
}

pub fn ocpp_feed_system(
    queue: Res<OcppMessageQueue>,
    ports: Res<PortsRegistry>,
    mut state: ResMut<OcppFeedState>,
) {
    if queue.event_log_enabled {
        protocol_feed::publish(
            "__kwtycoon_ocpp_feed",
            &queue.event_log,
            queue.total_drained,
            &mut state.last_pushed_index,
        );
    }
    if ports.is_changed() {
        protocol_feed::publish_ports(&ports.entries);
    }
}
