//! Game-facing messages for one network. The application authenticates
//! connections, assigns the current control revision and remembers replies.
//! Only a checked, authorized game command goes to Company::execute_game.
use crate::GameCommand;
use serde::{Deserialize, Deserializer, Serialize, de::Error};

/// Maximum number of submissions emitted by the game in one batch.
pub const MAX_REQUESTS: usize = 32;

/// The host sends an individual view of network-wide control to each tab.
/// A new revision invalidates pending input, including an old handoff.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Control {
    pub revision: u32,
    pub owner: Option<String>,
    pub yours: bool,
    pub requested_by: Option<String>,
    #[serde(default)]
    pub waiting: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlRequest {
    Request,
    Handoff,
    Release,
}

/// Control changes belong to the host. The command variant accepts only
/// game actions, keeping trusted protocol and scenario operations separate.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    Command(GameCommand),
    Control(ControlRequest),
}

/// Correlate replies and retries by connection and request ID. Check that
/// the revision and intent are unchanged before returning a cached outcome.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
    pub id: u32,
    pub intent: Intent,
}

/// Deserialize the whole output of networkTakeIntents before applying
/// anything. Recheck the grant before each action in case control changed.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    pub revision: u32,
    #[serde(deserialize_with = "requests")]
    pub requests: Vec<Submission>,
}

fn requests<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<Submission>, D::Error> {
    let entries = Vec::<Submission>::deserialize(input)?;
    if entries.len() > MAX_REQUESTS {
        return Err(D::Error::custom("too many game requests"));
    }
    let mut previous = 0;
    for entry in &entries {
        if entry.id <= previous {
            return Err(D::Error::custom(
                "game request IDs must be positive and increasing",
            ));
        }
        previous = entry.id;
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn command() -> Value {
        json!({
            "network_id":"private", "site":23, "installation":0,
            "action":{"kind":"strategy","control":"EnergyPrice","decrease":false}
        })
    }

    #[test]
    fn browser_and_host_share_a_round_trip() {
        let message = json!({"revision":3,"requests":[
            {"id":7,"intent":{"command":command()}},
            {"id":10,"intent":{"control":"release"}}
        ]});
        let batch: Batch = serde_json::from_str(&message.to_string()).unwrap();
        assert_eq!(serde_json::to_value(batch).unwrap(), message);
        let grant =
            json!({"revision":4,"owner":null,"yours":false,"requested_by":null,"waiting":false});
        let control: Control = serde_json::from_value(grant.clone()).unwrap();
        assert_eq!(serde_json::to_value(control).unwrap(), grant);
    }

    #[test]
    fn fractional_limits_survive_the_json_boundary() {
        let mut player = command();
        player["action"] = json!({"kind":"operate","input":{
            "kind":"limit","outlet":0,"kw":17.25,"until":null
        }});
        let message = json!({"revision":2,"requests":[{"id":1,"intent":{"command":player}}]});
        let batch: Batch = serde_json::from_str(&message.to_string()).unwrap();
        assert_eq!(
            serde_json::to_value(batch).unwrap()["requests"][0]["intent"]["command"]["action"]["input"]
                ["kw"],
            17.25
        );
    }

    #[test]
    fn reject_bad_batches_before_a_valid_prefix_can_run() {
        let first = json!({"id":1,"intent":{"command":command()}});
        for bad in [
            json!({"id":0,"intent":{"control":"request"}}),
            first.clone(),
            json!({"id":2,"intent":{"command":command(),"control":"handoff"}}),
            json!({"id":2,"intent":{"command":command()},"role":"owner"}),
            json!({"id":2,"intent":{"control":"grant"}}),
            json!({"id":2,"intent":{"command":{"network_id":"private","site":23,
                "operation":{"kind":"stop"}}}}),
        ] {
            let request = json!({"revision":1,"requests":[first,bad]});
            assert!(serde_json::from_value::<Batch>(request).is_err());
        }
        let mut many: Vec<_> = (1..=MAX_REQUESTS + 1)
            .map(|id| json!({"id":id,"intent":{"control":"request"}}))
            .collect();
        assert!(serde_json::from_value::<Batch>(json!({"revision":1,"requests":many})).is_err());
        many.pop();
        assert!(serde_json::from_value::<Batch>(json!({"revision":1,"requests":many})).is_ok());
    }
}
