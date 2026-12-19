//! Game-facing messages for one network. The application authenticates
//! connections, assigns the current control revision and remembers replies.
//! Only a checked, authorized game command goes to Company::execute_game.
mod sessions;
pub use sessions::{PlayerSessions, PollRequest, PollResponse, Reply};

use crate::GameCommand;
use serde::{Deserialize, Deserializer, Serialize, de::Error};

/// Maximum number of submissions emitted by the game in one batch.
pub const MAX_REQUESTS: usize = 32;

/// The host sends an individual view of network-wide control to each tab.
/// A new revision invalidates pending input, including an old handoff.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "Grant"))]
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Control {
    pub revision: u32,
    pub owner: Option<String>,
    pub yours: bool,
    pub requested_by: Option<String>,
    #[serde(default)]
    pub waiting: bool,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlRequest {
    Request,
    Handoff,
    Release,
}

/// Control changes belong to the host. The command variant accepts only
/// game actions, keeping trusted protocol and scenario operations separate.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    Command(GameCommand),
    Control(ControlRequest),
}

/// Correlate replies and retries by connection and request ID. Check that
/// the revision and intent are unchanged before returning a cached outcome.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
    #[cfg_attr(feature = "schema", schemars(range(min = 1)))]
    pub id: u32,
    pub intent: Intent,
}

/// Deserialize the whole output of networkTakeIntents before applying
/// anything. Recheck the grant before each action in case control changed.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    pub revision: u32,
    #[serde(deserialize_with = "requests")]
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_REQUESTS)))]
    pub requests: Vec<Submission>,
}

fn requests<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<Submission>, D::Error> {
    let entries = Vec::<Submission>::deserialize(input)?;
    check_requests(&entries).map_err(D::Error::custom)?;
    Ok(entries)
}

fn check_requests(entries: &[Submission]) -> Result<(), &'static str> {
    if entries.len() > MAX_REQUESTS {
        return Err("too many game requests");
    }
    let mut previous = 0;
    for entry in entries {
        if entry.id <= previous {
            return Err("game request IDs must be positive and increasing");
        }
        previous = entry.id;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
