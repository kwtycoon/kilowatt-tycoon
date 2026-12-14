//! Incremental OpenADR messages for the browser's nerd curtain.
use bevy::prelude::*;

use super::queue::OpenAdrMessageQueue;
use crate::protocol_feed;

#[derive(Resource, Default)]
pub struct OpenAdrFeedState {
    last_pushed_index: usize,
}

/// Start a fresh log on a new game, keeping history across days and pauses.
pub fn reset(mut queue: ResMut<OpenAdrMessageQueue>, mut state: ResMut<OpenAdrFeedState>) {
    *queue = default();
    *state = default();
}

pub fn openadr_feed_system(queue: Res<OpenAdrMessageQueue>, mut state: ResMut<OpenAdrFeedState>) {
    if queue.event_log_enabled {
        protocol_feed::publish(
            "__kwtycoon_openadr_feed",
            &queue.event_log,
            queue.total_drained,
            &mut state.last_pushed_index,
        );
    }
}
