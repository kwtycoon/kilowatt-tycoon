//! An opt-in, single-controller policy for authenticated connections
//! allowed to view all sites. Hosts with different access rules can use
//! the player messages directly. No transport, timer or token generator.
use super::{Batch, Control, ControlRequest, Intent, MAX_REQUESTS, check_requests};
use crate::Company;
use chrono::{DateTime, Utc};
use kwt_server::{CommandOutcome, NetworkId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

const MAX_TABS: usize = 16;
const HISTORY: usize = 64;
const IDLE_MS: i64 = 120_000;

/// A tab reports its last delivered frame, with optional new or retried input.
/// Omit both coordinates to request a full observation.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PollRequest {
    pub tick: Option<u64>,
    pub cursor: Option<u64>,
    pub batch: Option<Batch>,
}

/// Return only to the originating tab. Control transfers update the grant
/// directly. Each command reply uses the tab's original request number.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub request: u32,
    pub outcome: CommandOutcome,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize, Deserialize)]
pub struct PollResponse {
    pub control: Control,
    pub replies: Vec<Reply>,
    /// JSON for networkSnapshot. A poll at the current tick only needs
    /// command replies and a grant unless the cursor has expired.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resync: Option<bool>,
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    id: u32,
    revision: u32,
    intent: Intent,
    outcome: Option<CommandOutcome>,
}

#[derive(Serialize, Deserialize)]
struct Tab {
    number: u32,
    seen: i64,
    history: VecDeque<Receipt>,
}

#[derive(Default, Serialize, Deserialize)]
struct Grants {
    revision: u32,
    issued: u32,
    owner: Option<String>,
    pending: Option<String>,
    tabs: BTreeMap<String, Tab>,
}

#[derive(Serialize, Deserialize)]
struct Record<T> {
    version: u32,
    network: NetworkId,
    epoch: DateTime<Utc>,
    tick: u64,
    cursor: u64,
    grants: T,
}

/// Private player state for one Company. Give each connection an opaque,
/// unique host-issued token. Authenticate it outside this policy. All tabs
/// see the whole company and only the current owner can issue commands.
pub struct PlayerSessions {
    network: NetworkId,
    epoch: DateTime<Utc>,
    grants: Grants,
}

impl PlayerSessions {
    /// Version of the private grants and retry checkpoint.
    pub const CHECKPOINT_VERSION: u32 = 1;

    pub fn new(company: &Company) -> Self {
        Self {
            network: company.network().id().clone(),
            epoch: company.network().epoch(),
            grants: Grants::default(),
        }
    }

    /// True until the first successful join. Leaving a connection never
    /// makes an already-used session table safe to replace in place.
    pub fn is_new(&self) -> bool {
        self.grants.issued == 0
    }

    fn check_company(&self, company: &Company) -> Result<(), &'static str> {
        if company.network().id() != &self.network || company.network().epoch() != self.epoch {
            return Err("Player sessions belong to a different network or epoch");
        }
        Ok(())
    }

    /// Only the first connected tab automatically receives control.
    pub fn join(&mut self, token: &str, now_ms: i64) -> Result<(), &'static str> {
        self.expire(now_ms);
        let grants = &mut self.grants;
        if !valid_token(token) || grants.tabs.contains_key(token) {
            return Err("Expected a fresh connection token");
        }
        if grants.tabs.len() >= MAX_TABS {
            return Err("Player limit reached");
        }
        grants.issued = grants
            .issued
            .checked_add(1)
            .ok_or("Player number exhausted")?;
        if grants.tabs.is_empty() {
            grants.change(Some(token.to_owned()), None);
        }
        grants.tabs.insert(
            token.to_owned(),
            Tab {
                number: grants.issued,
                seen: now_ms,
                history: VecDeque::new(),
            },
        );
        Ok(())
    }

    pub fn leave(&mut self, token: &str) {
        let grants = &mut self.grants;
        if grants.tabs.remove(token).is_none() {
            return;
        }
        if grants.owner.as_deref() == Some(token) {
            grants.change(None, None);
        } else if grants.pending.as_deref() == Some(token) {
            grants.change(grants.owner.clone(), None);
        }
    }

    pub fn expire(&mut self, now_ms: i64) {
        let expired: Vec<_> = self
            .grants
            .tabs
            .iter()
            .filter(|(_, tab)| now_ms.saturating_sub(tab.seen) > IDLE_MS)
            .map(|(token, _)| token.clone())
            .collect();
        for token in expired {
            self.leave(&token);
        }
    }

    /// Apply authorized commands between steps. Polling never steps the
    /// company. An expired journal or future frame cannot authorize a write.
    /// A retry still gets its original result, even after a grant change.
    pub fn poll(
        &mut self,
        company: &mut Company,
        token: &str,
        now_ms: i64,
        request: PollRequest,
    ) -> Result<PollResponse, &'static str> {
        self.check_company(company)?;
        self.expire(now_ms);
        let grants = &mut self.grants;
        let tab = grants.tabs.get_mut(token).ok_or("Join again")?;
        tab.seen = now_ms;
        let network = company.network();
        let fresh = match (request.tick, request.cursor) {
            (None, None) => true,
            (Some(tick), Some(cursor)) => {
                tick <= company.tick()
                    && (network.oldest_cursor()..=network.event_cursor()).contains(&cursor)
            }
            _ => false,
        };
        let replies = if let Some(batch) = request.batch {
            grants.submit(company, token, batch, fresh)?
        } else {
            Vec::new()
        };
        let mut response = PollResponse {
            control: grants.view(token),
            replies,
            snapshot: None,
            resync: None,
        };
        if fresh && request.tick == Some(company.tick()) {
            return Ok(response);
        }
        let delta = request
            .cursor
            .filter(|_| fresh)
            .and_then(|after| company.snapshot_since(after, |_| true).ok());
        response.resync = Some(delta.is_none());
        response.snapshot = Some(
            delta
                .unwrap_or_else(|| company.snapshot_for(|_| true))
                .to_string(),
        );
        Ok(response)
    }

    /// Save privately alongside the company and adapters at one tick boundary.
    /// Includes connection tokens, outstanding grants and the retry window.
    pub fn checkpoint(&self, company: &Company) -> Result<String, String> {
        self.check_company(company)?;
        let record = Record {
            version: Self::CHECKPOINT_VERSION,
            network: self.network.clone(),
            epoch: self.epoch,
            tick: company.tick(),
            cursor: company.network().event_cursor(),
            grants: &self.grants,
        };
        serde_json::to_string(&record).map_err(|e| e.to_string())
    }

    pub fn restore(company: &Company, saved: &str) -> Result<Self, String> {
        let record: Record<Grants> = serde_json::from_str(saved).map_err(|e| e.to_string())?;
        if record.version != Self::CHECKPOINT_VERSION {
            return Err(format!(
                "Incompatible player checkpoint version {} (expected {})",
                record.version,
                Self::CHECKPOINT_VERSION
            ));
        }
        if &record.network != company.network().id()
            || record.epoch != company.network().epoch()
            || record.tick != company.tick()
            || record.cursor != company.network().event_cursor()
        {
            return Err(
                "Player state belongs to a different network or tick, epoch or stale journal"
                    .into(),
            );
        }
        record.grants.validate(company)?;
        Ok(Self {
            network: record.network,
            epoch: record.epoch,
            grants: record.grants,
        })
    }
}

fn valid_token(token: &str) -> bool {
    !token.is_empty() && token.len() <= 256 && !token.chars().any(char::is_control)
}

impl Grants {
    fn change(&mut self, owner: Option<String>, pending: Option<String>) {
        self.owner = owner;
        self.pending = pending;
        self.revision = self.revision.saturating_add(1);
    }

    fn view(&self, token: &str) -> Control {
        let name = |key: &String| format!("Player {}", self.tabs[key].number);
        let yours = self.owner.as_deref() == Some(token);
        Control {
            revision: self.revision,
            owner: self.owner.as_ref().map(name),
            yours,
            requested_by: if yours {
                self.pending.as_ref().map(name)
            } else {
                None
            },
            waiting: self.pending.as_deref() == Some(token),
        }
    }

    fn transfer(&mut self, token: &str, control: ControlRequest) {
        let yours = self.owner.as_deref() == Some(token);
        match control {
            ControlRequest::Request if !yours && self.pending.is_none() => {
                if self.owner.is_none() {
                    self.change(Some(token.to_owned()), None);
                } else {
                    self.change(self.owner.clone(), Some(token.to_owned()));
                }
            }
            ControlRequest::Handoff if yours && self.pending.is_some() => {
                self.change(self.pending.clone(), None);
            }
            ControlRequest::Release if yours => self.change(None, None),
            _ => {}
        }
    }

    fn submit(
        &mut self,
        company: &mut Company,
        token: &str,
        batch: Batch,
        fresh: bool,
    ) -> Result<Vec<Reply>, &'static str> {
        check_requests(&batch.requests)?;
        if self.revision > u32::MAX - MAX_REQUESTS as u32 {
            return Err("Control revision exhausted");
        }
        // Requests are ordered, so any retries form a prefix. Resolve the
        // entire prefix before mutating the company or evicting old replies.
        let history = &self.tabs[token].history;
        let last = history.back().map_or(0, |r| r.id);
        let mut replies = Vec::new();
        for entry in batch.requests.iter().take_while(|entry| entry.id <= last) {
            let Some(old) = history.iter().find(|r| r.id == entry.id) else {
                return Err("Expired request");
            };
            if old.revision != batch.revision
                || serde_json::to_value(&old.intent).map_err(|_| "Invalid retry")?
                    != serde_json::to_value(&entry.intent).map_err(|_| "Invalid request")?
            {
                return Err("Expired or conflicting request");
            }
            if let Some(outcome) = &old.outcome {
                replies.push(Reply {
                    request: entry.id,
                    outcome: outcome.clone(),
                });
            }
        }
        for entry in batch.requests.into_iter().filter(|e| e.id > last) {
            let current = batch.revision == self.revision;
            let outcome = match &entry.intent {
                Intent::Control(control) => {
                    if fresh && current {
                        self.transfer(token, *control);
                    }
                    None
                }
                Intent::Command(command) => {
                    let result = if !fresh {
                        company.network().outcome(Err("Station view expired"))
                    } else if !current || self.owner.as_deref() != Some(token) {
                        company.network().outcome(Err("Network control changed"))
                    } else {
                        company.execute_game(command)
                    };
                    replies.push(Reply {
                        request: entry.id,
                        outcome: result.clone(),
                    });
                    Some(result)
                }
            };
            let history = &mut self.tabs.get_mut(token).unwrap().history;
            if history.len() == HISTORY {
                history.pop_front();
            }
            history.push_back(Receipt {
                id: entry.id,
                revision: batch.revision,
                intent: entry.intent,
                outcome,
            });
        }
        Ok(replies)
    }

    fn validate(&self, company: &Company) -> Result<(), &'static str> {
        let known = |token: &String| self.tabs.contains_key(token);
        if self.tabs.len() > MAX_TABS
            || self.owner.as_ref().is_some_and(|id| !known(id))
            || self.pending.as_ref().is_some_and(|id| {
                !known(id) || self.owner.is_none() || self.owner.as_ref() == Some(id)
            })
            || (!self.tabs.is_empty() && self.revision == 0)
        {
            return Err("Invalid player grant");
        }
        let mut numbers = Vec::new();
        for (token, tab) in &self.tabs {
            if !valid_token(token)
                || tab.number == 0
                || tab.number > self.issued
                || numbers.contains(&tab.number)
                || tab.history.len() > HISTORY
            {
                return Err("Invalid player record");
            }
            numbers.push(tab.number);
            let mut previous = 0;
            for receipt in &tab.history {
                if receipt.id <= previous
                    || matches!(receipt.intent, Intent::Command(_)) != receipt.outcome.is_some()
                    || receipt.outcome.as_ref().is_some_and(|o| {
                        o.tick > company.tick() || o.event_cursor > company.network().event_cursor()
                    })
                {
                    return Err("Invalid player retry record");
                }
                previous = receipt.id;
            }
        }
        Ok(())
    }
}
