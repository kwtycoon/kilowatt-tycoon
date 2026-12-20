//! Incremental OCPP messages for the browser's nerd curtain.
use bevy::prelude::*;

use super::ports_registry::PortsRegistry;
use super::queue::OcppMessageQueue;
use crate::protocol_feed;

#[derive(Resource, Default)]
pub struct OcppFeedState {
    last_pushed_index: usize,
}

/// A new game starts a new log.
pub fn reset(mut state: ResMut<OcppFeedState>) {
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
