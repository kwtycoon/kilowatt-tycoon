//! Shared boundaries for in-process consumers. No transport, host clock,
//! credentials, protocol state or policy lives in the simulation.
use crate::{Command, CommandOutcome, EventBatch, HZ, Network, NetworkId, Operation};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Network tick zero expressed in the host's chosen UTC time. Converting
/// the total ticks in one go avoids rounding drift at 30 Hz.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Timeline {
    pub network_id: NetworkId,
    pub cursor: u64,
    pub tick: u64,
    pub epoch: DateTime<Utc>,
}

impl Timeline {
    pub fn new(network: &Network, epoch: DateTime<Utc>) -> Result<Self, String> {
        if epoch != network.epoch() {
            return Err("adapter epoch differs from network clock".into());
        }
        Ok(Self {
            network_id: network.id().clone(),
            cursor: network.event_cursor(),
            tick: network.tick,
            epoch,
        })
    }

    pub fn at(&self, tick: u64) -> DateTime<Utc> {
        crate::clock::at(self.epoch, tick)
    }
    pub fn now(&self) -> DateTime<Utc> {
        self.at(self.tick)
    }

    /// First tick at or after an instant, including starts before epoch.
    /// Pre-existing recurring schedules must retain their original phase.
    pub fn signed_tick_at(&self, timestamp: DateTime<Utc>) -> i64 {
        let whole = (timestamp.timestamp() - self.epoch.timestamp()) * HZ as i64;
        let fraction = u64::from(timestamp.timestamp_subsec_nanos()) * HZ;
        whole + fraction.div_ceil(1_000_000_000) as i64
    }

    pub fn tick_at(&self, timestamp: DateTime<Utc>) -> u64 {
        self.signed_tick_at(timestamp).max(0) as u64
    }

    pub fn read(&self, network: &Network) -> Result<EventBatch, String> {
        if network.id() != &self.network_id || self.epoch != network.epoch() {
            return Err("wrong network or epoch".into());
        }
        network.events_since(self.cursor).map_err(|e| e.to_string())
    }

    /// Accept only the full ordered stream. A station may ignore sibling
    /// events after verifying sequence continuity. Redelivery is harmless.
    pub fn accept(&mut self, batch: &EventBatch, tick: u64) -> Result<bool, String> {
        if batch.network_id != self.network_id || tick < self.tick {
            return Err("wrong network or stale time".into());
        }
        if batch.through == self.cursor && batch.after < self.cursor {
            return Ok(false);
        }
        if batch.after != self.cursor
            || batch.through.checked_sub(batch.after) != Some(batch.events.len() as u64)
        {
            return Err("event gap or filtered stream".into());
        }
        let mut last = self.tick;
        for (i, e) in batch.events.iter().enumerate() {
            if e.sequence != self.cursor + i as u64 + 1
                || e.tick < last
                || e.tick > tick
                || e.event.charger().is_some_and(|c| c.location != e.location)
            {
                return Err("inconsistent event stream".into());
            }
            last = e.tick;
        }
        self.cursor = batch.through;
        self.tick = tick;
        Ok(true)
    }

    pub fn check(&self, network: &Network) -> Result<(), String> {
        if &self.network_id != network.id()
            || self.epoch != network.epoch()
            || self.tick != network.tick
            || self.cursor != network.event_cursor()
        {
            return Err(
                "adapter and simulation must share a network, epoch, tick and event cursor".into(),
            );
        }
        Ok(())
    }
}

/// An adapter-local correlation ID. Only the host can authorize and
/// execute a request. Results go back to the originating adapter.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommandRequest {
    pub id: u64,
    pub command: Command,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Pending<T> {
    #[serde(deserialize_with = "decode_operation")]
    operation: Operation,
    context: T,
    issued: bool,
}

impl<T> Pending<T> {
    fn issue(&mut self, network_id: &NetworkId, id: u64) -> Option<CommandRequest> {
        if self.issued {
            return None;
        }
        self.issued = true;
        Some(CommandRequest {
            id,
            command: Command::Operate {
                network_id: network_id.clone(),
                operation: self.operation.clone(),
            },
        })
    }
}

// With arbitrary_precision enabled, serde's tagged enum buffer would hand
// decimal kW to the operation as a map during checkpoint restoration.
fn decode_operation<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Operation, D::Error> {
    serde_json::from_value(serde_json::Value::deserialize(input)?).map_err(serde::de::Error::custom)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Commands<T> {
    next: u64,
    pending: BTreeMap<u64, Pending<T>>,
}

impl<T> Default for Commands<T> {
    fn default() -> Self {
        Self {
            next: 1,
            pending: BTreeMap::new(),
        }
    }
}
impl<T> Commands<T> {
    pub fn submit(&mut self, operation: Operation, context: T) -> u64 {
        let id = self.next;
        self.next += 1;
        self.pending.insert(
            id,
            Pending {
                operation,
                context,
                issued: false,
            },
        );
        id
    }
    /// Inspect unissued requests. Leaving them here keeps cancellation,
    /// expiry and recovery under the adapter's control during review.
    pub fn queued(&self) -> impl Iterator<Item = (u64, &Operation)> {
        self.pending
            .iter()
            .filter(|(_, p)| !p.issued)
            .map(|(&id, p)| (id, &p.operation))
    }
    pub fn take_one(&mut self, network_id: &NetworkId, id: u64) -> Option<CommandRequest> {
        self.pending.get_mut(&id)?.issue(network_id, id)
    }
    pub fn take(&mut self, network_id: &NetworkId) -> Vec<CommandRequest> {
        self.pending
            .iter_mut()
            .filter_map(|(&id, pending)| pending.issue(network_id, id))
            .collect()
    }
    pub fn context(&self, id: u64) -> Option<&T> {
        self.pending.get(&id).map(|p| &p.context)
    }
    pub fn contexts(&self) -> impl Iterator<Item = &T> {
        self.pending.values().map(|p| &p.context)
    }
    /// Record correlated station events without altering a handed-off operation.
    pub fn contexts_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.pending.values_mut().map(|p| &mut p.context)
    }
    pub fn in_flight(&self) -> impl Iterator<Item = u64> + '_ {
        self.pending
            .iter()
            .filter_map(|(&id, p)| p.issued.then_some(id))
    }
    pub fn complete(&mut self, id: u64) -> Result<T, String> {
        if !self.pending.get(&id).is_some_and(|p| p.issued) {
            return Err("unknown or unissued command result".into());
        }
        Ok(self.pending.remove(&id).unwrap().context)
    }
    /// Close timed-out correlations, including requests handed to the host.
    /// Late outcomes can no longer produce a second peer callback.
    pub fn expire(&mut self, predicate: impl Fn(&T) -> bool) -> Vec<T> {
        self.pending
            .extract_if(.., |_, p| predicate(&p.context))
            .map(|(_, p)| p.context)
            .collect()
    }

    /// Cancel only operations which have not left the adapter.
    pub fn cancel_queued(&mut self, predicate: impl Fn(&T) -> bool) {
        self.pending
            .retain(|_, p| p.issued || !predicate(&p.context));
    }
}

/// Convenience interface for a host with synchronous authorization.
/// An asynchronous host can take requests and return their results later.
pub trait CommandSource {
    fn take_commands(&mut self) -> Vec<CommandRequest>;
    fn command_result(&mut self, id: u64, result: CommandOutcome) -> Result<(), String>;
    fn dispatch(
        &mut self,
        mut execute: impl FnMut(&Command) -> CommandOutcome,
    ) -> Result<(), String> {
        for request in self.take_commands() {
            self.command_result(request.id, execute(&request.command))?;
        }
        Ok(())
    }
}

/// Review a peer request before taking ownership. A command can expire
/// between calls. Only the original operation can be claimed, exactly once.
pub trait CommandReview: CommandSource {
    fn queued_commands(&self) -> impl Iterator<Item = (u64, &Operation)>;
    fn take_command(&mut self, id: u64) -> Option<CommandRequest>;
}
