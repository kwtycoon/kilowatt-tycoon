//! Incremental OCPI messages for the browser's nerd curtain.
use bevy::prelude::*;

use super::queue::OcpiMessageQueue;
use crate::protocol_feed;

#[derive(Resource, Default)]
pub struct OcpiFeedState {
    last_pushed_index: usize,
}

/// Start a fresh log on a new game, keeping history across days and pauses.
pub fn reset(mut queue: ResMut<OcpiMessageQueue>, mut state: ResMut<OcpiFeedState>) {
    *queue = default();
    *state = default();
}

pub fn ocpi_feed_system(queue: Res<OcpiMessageQueue>, mut state: ResMut<OcpiFeedState>) {
    if queue.event_log_enabled {
        protocol_feed::publish(
            "__kwtycoon_ocpi_feed",
            &queue.event_log,
            queue.total_drained,
            &mut state.last_pushed_index,
        );
    }
}
