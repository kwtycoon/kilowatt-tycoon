//! Network commitments. IDs are scoped by the host to one network.
//! Sites own repair readiness and the billable outcomes.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, btree_map::Entry};

/// The settlement category of a persisted network posting. Keep the original
/// key as the idempotency token, including installation and receipt numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostingKind<'a> {
    Sale { site: u32 },
    Utility { site: u32 },
    Repair { site: u32 },
    Contract { id: &'a str },
    Company,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Posting<'a> {
    pub key: &'a str,
    pub cents: i64,
    pub kind: PostingKind<'a>,
}

impl<'a> Posting<'a> {
    fn from_entry((key, cents): (&'a String, &i64)) -> Self {
        use PostingKind::*;
        let mut parts = key.split('/');
        let source = parts.next().unwrap_or_default();
        let category = parts.next().unwrap_or_default();
        let kind = match source {
            "company" => Company,
            "contract" if !category.is_empty() => Contract { id: category },
            _ => match (source.parse::<u32>(), category) {
                (Ok(site), "sale") => Sale { site },
                (Ok(site), "utility") => Utility { site },
                (Ok(site), "repair") => Repair { site },
                _ => Other,
            },
        };
        Self {
            key,
            cents: *cents,
            kind,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Accounts {
    pub cash_cents: i64,
    pub postings: BTreeMap<String, i64>,
    /// Posted in this interval only, for hosts with a detailed company ledger.
    #[serde(skip)]
    pub(crate) recent: Vec<(String, i64)>,
}

impl Accounts {
    pub fn new(cash_cents: i64) -> Self {
        Self {
            cash_cents,
            postings: BTreeMap::new(),
            recent: Vec::new(),
        }
    }
    pub fn recent(&self) -> &[(String, i64)] {
        &self.recent
    }

    /// Only the current interval. Restoring a checkpoint cannot repost it.
    pub fn recent_postings(&self) -> impl Iterator<Item = Posting<'_>> {
        self.recent()
            .iter()
            .map(|(key, cents)| Posting::from_entry((key, cents)))
    }

    /// All committed entries, ordered by their stable checkpoint keys.
    pub fn entries(&self) -> impl Iterator<Item = Posting<'_>> {
        self.postings.iter().map(Posting::from_entry)
    }

    pub fn post(&mut self, key: String, cents: i64) -> Result<bool, &'static str> {
        match self.postings.entry(key) {
            Entry::Occupied(entry) if *entry.get() == cents => Ok(false),
            Entry::Occupied(_) => Err("conflicting settlement"),
            Entry::Vacant(entry) => {
                self.cash_cents = self
                    .cash_cents
                    .checked_add(cents)
                    .ok_or("balance overflow")?;
                self.recent.push((entry.key().clone(), cents));
                entry.insert(cents);
                Ok(true)
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Booking {
    pub id: String,
    pub site: u32,
    pub due: u64,
    pub price: f32,
    pub kwh: f32,
    pub contract: Option<String>,
    pub dispatched: bool,
    pub completed: Option<bool>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Status {
    Requested,
    Approved,
    Travelling,
    OnSite,
    Resolved,
    NeedsRetry,
    Cancelled,
    Reschedule,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Order {
    pub id: String,
    pub site: u32,
    pub outlet: usize,
    /// Installation identity survives replacement at the same pad.
    pub charger_id: crate::ChargerId,
    /// Net invoice for this attempt, after coverage. None until settlement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invoice_cents: Option<i64>,
    pub incident: u64,
    pub priority: u8,
    pub trapped: bool,
    pub filed: u64,
    pub revision: u64,
    pub attempt: u32,
    pub status: Status,
    pub earliest: u64,
    pub latest: u64,
    pub eta: Option<u64>,
    pub work: u64,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Calendar {
    pub location: Option<u32>,
    pub orders: BTreeMap<String, Order>,
    pub active: Option<String>,
}

impl Calendar {
    pub fn request(&mut self, order: Order) -> Result<(), &'static str> {
        if let Some(existing) = self.orders.get(&order.id) {
            return if (
                existing.site,
                existing.outlet,
                existing.charger_id,
                existing.incident,
                existing.priority,
            ) == (
                order.site,
                order.outlet,
                order.charger_id,
                order.incident,
                order.priority,
            ) {
                Ok(())
            } else {
                Err("conflicting order")
            };
        }
        if self.orders.values().any(|o| {
            o.site == order.site
                && o.incident == order.incident
                && !matches!(o.status, Status::Resolved | Status::Cancelled)
        }) {
            return Err("incident already assigned");
        }
        self.orders.insert(order.id.clone(), order);
        Ok(())
    }
    pub fn schedule(
        &mut self,
        id: &str,
        revision: u64,
        window: Option<(u64, u64)>,
    ) -> Result<(), &'static str> {
        let order = self.orders.get_mut(id).ok_or("unknown order")?;
        if order.revision != revision
            || !matches!(
                order.status,
                Status::Requested | Status::Approved | Status::NeedsRetry | Status::Reschedule
            )
        {
            return Err("stale or active order");
        }
        if let Some((from, to)) = window {
            if from > to {
                return Err("invalid window");
            }
            order.earliest = from;
            order.latest = to;
            order.status = Status::Approved;
            order.invoice_cents = None;
        } else {
            order.status = Status::Cancelled;
        }
        order.revision += 1;
        order.eta = None;
        Ok(())
    }

    /// Re-evaluate queued windows whenever a visit runs late. Only a single
    /// job can depart. An active job retains the worker through the exit walk.
    pub fn advance(
        &mut self,
        now: u64,
        shift_end: u64,
        travel: impl Fn(Option<u32>, u32) -> u64,
        valid: impl Fn(&Order) -> bool,
    ) -> Option<Order> {
        use Status::*;
        let mut free_at = now;
        let mut location = self.location;
        if let Some(id) = &self.active {
            let o = self.orders.get_mut(id).unwrap();
            if o.status == Travelling && now >= o.eta.unwrap() {
                self.location = Some(o.site);
                o.revision += 1;
                if valid(o) {
                    o.status = OnSite;
                    return Some(o.clone());
                }
                o.status = Cancelled;
                self.active = None;
                return None;
            }
            // A worker who has not walked out is never available. Slide
            // downstream estimates as work overruns its original reservation.
            free_at = o
                .eta
                .unwrap()
                .saturating_add(o.work)
                .max(now.saturating_add(1));
            location = Some(o.site);
        }
        let mut due: Vec<_> = self
            .orders
            .values_mut()
            .filter(|o| o.status == Approved)
            .collect();
        due.sort_by_key(|o| (!o.trapped, std::cmp::Reverse(o.priority), o.filed));
        for order in due {
            if !valid(order) {
                order.status = Cancelled;
                order.revision += 1;
                continue;
            }
            let trip = travel(location, order.site);
            let eta = free_at.saturating_add(trip).max(order.earliest);
            order.eta = Some(eta);
            if eta > order.latest || eta.saturating_add(order.work) > shift_end {
                order.status = Reschedule;
                order.revision += 1;
                continue;
            }
            if self.active.is_none() && free_at == now && eta == now.saturating_add(trip) {
                order.attempt += 1;
                order.invoice_cents = None;
                order.revision += 1;
                self.active = Some(order.id.clone());
                if trip == 0 {
                    self.location = Some(order.site);
                    order.status = OnSite;
                    return Some(order.clone());
                }
                order.status = Travelling;
            }
            // Reserve both the transfer and estimated work in priority order.
            free_at = eta.saturating_add(order.work);
            location = Some(order.site);
        }
        None
    }

    pub fn release(&mut self, id: &str, attempt: u32, result: Status) -> bool {
        self.finish(id, attempt, result, None)
    }

    pub(super) fn finish(
        &mut self,
        id: &str,
        attempt: u32,
        result: Status,
        invoice_cents: Option<i64>,
    ) -> bool {
        if self.active.as_deref() != Some(id)
            || !matches!(
                result,
                Status::Resolved | Status::NeedsRetry | Status::Cancelled
            )
        {
            return false;
        }
        let o = self.orders.get_mut(id).unwrap();
        if o.status != Status::OnSite || o.attempt != attempt {
            return false;
        }
        o.status = result;
        o.invoice_cents = invoice_cents;
        o.revision += 1;
        self.active = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_postings_keep_checkpoint_keys_and_never_replay_a_settled_interval() {
        use PostingKind::*;
        let mut accounts = Accounts::new(0);
        let entries = [
            ("1/sale/0/7", Sale { site: 1 }),
            ("1/sale/new-2-1/1", Sale { site: 1 }),
            ("2/repair/new-4-1/8/2", Repair { site: 2 }),
            ("3/utility/4", Utility { site: 3 }),
            ("contract/local/1/penalty", Contract { id: "local" }),
            ("company/15", Company),
            ("custom/grant", Other),
        ];
        for (i, (key, _)) in entries.iter().enumerate() {
            accounts.post((*key).into(), i as i64).unwrap();
        }
        assert_eq!(
            accounts
                .recent_postings()
                .map(|p| (p.key, p.kind))
                .collect::<Vec<_>>(),
            entries
        );
        let mut restored: Accounts =
            serde_json::from_str(&serde_json::to_string(&accounts).unwrap()).unwrap();
        assert_eq!(
            restored.entries().collect::<Vec<_>>(),
            accounts.entries().collect::<Vec<_>>()
        );
        for posting in accounts.entries() {
            assert!(!restored.post(posting.key.into(), posting.cents).unwrap());
        }
        assert_eq!(restored.recent_postings().count(), 0);
        assert_eq!(restored.cash_cents, accounts.cash_cents);
    }

    #[test]
    fn replays_and_conflicts_never_move_cash_twice() {
        let mut a = Accounts::new(500);
        assert_eq!(a.post("1/sale/1".into(), 42), Ok(true));
        assert_eq!(a.post("1/sale/1".into(), 42), Ok(false));
        assert!(a.post("1/sale/1".into(), 43).is_err());
        assert_eq!(a.cash_cents, 542);
    }
    #[test]
    fn blocked_work_retains_the_worker_and_late_travel_misses_a_window() {
        let mut c = Calendar::default();
        for i in 1..=2 {
            let o = Order {
                id: i.to_string(),
                site: i,
                outlet: 0,
                charger_id: crate::ChargerId {
                    location: crate::LocationId(i),
                    serial: 1,
                },
                invoice_cents: None,
                incident: 1,
                priority: 0,
                trapped: i == 1,
                filed: 0,
                revision: 1,
                attempt: 0,
                status: Status::Requested,
                earliest: 0,
                latest: 0,
                eta: None,
                work: 10,
            };
            c.request(o.clone()).unwrap();
            c.request(o.clone()).unwrap();
            c.schedule(&o.id, 1, Some((0, 50))).unwrap();
            assert!(c.schedule(&o.id, 1, None).is_err());
        }
        let advance = |c: &mut Calendar, t| c.advance(t, 200, |_, _| 10, |_| true);
        assert!(advance(&mut c, 0).is_none());
        assert_eq!(c.orders["2"].eta, Some(30));
        assert_eq!(advance(&mut c, 10).unwrap().site, 1);
        assert!(advance(&mut c, 46).is_none());
        assert!(c.release("1", 1, Status::Resolved));
        advance(&mut c, 47);
        assert_eq!(c.orders["2"].status, Status::Reschedule);
        c.schedule("2", 3, Some((57, 100))).unwrap();
        advance(&mut c, 48);
        assert!(!c.release("1", 1, Status::Resolved));
        assert_eq!(advance(&mut c, 58).unwrap().site, 2);
    }
}
