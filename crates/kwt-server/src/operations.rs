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

/// Working hours in network ticks. A scenario can limit them to one shift.
/// The technician is otherwise on call day and night.
#[derive(Clone, Copy, Default, Debug)]
pub struct Shift {
    pub from: u64,
    pub until: Option<u64>,
}

/// When the technician would reach an approved visit, and whether that is
/// within its window and the shift.
struct Visit {
    id: String,
    eta: u64,
    on_time: bool,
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
        if self.assigned(order.site, order.incident) {
            return Err("incident already assigned");
        }
        self.orders.insert(order.id.clone(), order);
        Ok(())
    }

    fn assigned(&self, site: u32, incident: u64) -> bool {
        self.orders.values().any(|o| {
            o.site == site
                && o.incident == incident
                && !matches!(o.status, Status::Resolved | Status::Cancelled)
        })
    }

    pub fn schedule(
        &mut self,
        id: &str,
        revision: u64,
        window: Option<(u64, u64)>,
    ) -> Result<(), &'static str> {
        let order = self.orders.get(id).ok_or("unknown order")?;
        // A cancelled job can be booked again, but not cancelled twice.
        let rebooking = order.status == Status::Cancelled && window.is_some();
        if order.revision != revision
            || !rebooking
                && !matches!(
                    order.status,
                    Status::Requested | Status::Approved | Status::NeedsRetry | Status::Reschedule
                )
        {
            return Err("stale or active order");
        }
        if rebooking && self.assigned(order.site, order.incident) {
            return Err("incident already assigned");
        }
        let order = self.orders.get_mut(id).unwrap();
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

    /// Where and when the technician is next free. A worker who has not
    /// walked out is never available. The estimate slides as work overruns.
    fn next_free(&self, now: u64, shift: Shift) -> (u64, Option<u32>) {
        let (free_at, site) = match &self.active {
            Some(id) => {
                let o = &self.orders[id];
                let done = o.eta.unwrap().saturating_add(o.work);
                (done.max(now.saturating_add(1)), Some(o.site))
            }
            None => (now, self.location),
        };
        (free_at.max(shift.from), site)
    }

    /// Plan every approved visit, most urgent first. Each takes the first gap
    /// it fits, so a booking for tomorrow does not hold up work today.
    fn itinerary(
        &self,
        now: u64,
        shift: Shift,
        travel: impl Fn(Option<u32>, u32) -> u64,
    ) -> Vec<Visit> {
        let mut due: Vec<_> = self
            .orders
            .values()
            .filter(|o| o.status == Status::Approved)
            .collect();
        due.sort_by_key(|o| (!o.trapped, std::cmp::Reverse(o.priority), o.filed));
        // Arrival, end of work and site of each visit that fits, in time order.
        let mut route: Vec<(u64, u64, u32)> = Vec::new();
        let mut plan = Vec::with_capacity(due.len());
        for order in due {
            let (mut free_at, mut site) = self.next_free(now, shift);
            let mut slot = 0;
            let (eta, done) = loop {
                let eta = free_at
                    .saturating_add(travel(site, order.site))
                    .max(order.earliest);
                let done = eta.saturating_add(order.work);
                match route.get(slot) {
                    Some(&(arrival, end, next))
                        if done.saturating_add(travel(Some(order.site), next)) > arrival =>
                    {
                        (free_at, site) = (end, Some(next));
                        slot += 1;
                    }
                    _ => break (eta, done),
                }
            };
            let on_time = eta <= order.latest && shift.until.is_none_or(|end| done <= end);
            if on_time {
                route.insert(slot, (eta, done, order.site));
            }
            plan.push(Visit {
                id: order.id.clone(),
                eta,
                on_time,
            });
        }
        plan
    }

    /// Whether an approved visit can be made in its window, around the
    /// bookings that go first.
    pub(super) fn can_attend(
        &self,
        id: &str,
        now: u64,
        shift: Shift,
        travel: impl Fn(Option<u32>, u32) -> u64,
    ) -> bool {
        self.itinerary(now, shift, travel)
            .iter()
            .any(|visit| visit.id == id && visit.on_time)
    }

    /// Re-evaluate queued windows whenever a visit runs late. Only a single
    /// job can depart. An active job retains the worker through the exit walk.
    pub fn advance(
        &mut self,
        now: u64,
        shift: Shift,
        travel: impl Fn(Option<u32>, u32) -> u64,
        valid: impl Fn(&Order) -> bool,
    ) -> Option<Order> {
        use Status::*;
        if let Some(id) = &self.active {
            let o = self.orders.get_mut(id).unwrap();
            if o.status == Travelling && !valid(o) {
                // Someone else fixed it. Turn back without an invoice.
                o.status = Cancelled;
                o.revision += 1;
                self.active = None;
            } else if o.status == Travelling && now >= o.eta.unwrap() {
                self.location = Some(o.site);
                o.revision += 1;
                o.status = OnSite;
                return Some(o.clone());
            }
        }
        for order in self.orders.values_mut() {
            if order.status == Approved && !valid(order) {
                order.status = Cancelled;
                order.revision += 1;
            }
        }
        let (free_at, location) = self.next_free(now, shift);
        for visit in self.itinerary(now, shift, &travel) {
            let order = self.orders.get_mut(&visit.id).unwrap();
            order.eta = Some(visit.eta);
            if !visit.on_time {
                order.status = Reschedule;
                order.revision += 1;
                continue;
            }
            let trip = travel(location, order.site);
            if self.active.is_none() && free_at == now && visit.eta == now.saturating_add(trip) {
                order.attempt += 1;
                order.invoice_cents = None;
                order.revision += 1;
                self.active = Some(visit.id);
                if trip == 0 {
                    self.location = Some(order.site);
                    order.status = OnSite;
                    return Some(order.clone());
                }
                order.status = Travelling;
            }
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
    fn order(site: u32) -> Order {
        Order {
            id: site.to_string(),
            site,
            outlet: 0,
            charger_id: crate::ChargerId {
                location: crate::LocationId(site),
                serial: 1,
            },
            invoice_cents: None,
            incident: 1,
            priority: 0,
            trapped: site == 1,
            filed: 0,
            revision: 1,
            attempt: 0,
            status: Status::Requested,
            earliest: 0,
            latest: 0,
            eta: None,
            work: 10,
        }
    }

    fn until(end: u64) -> Shift {
        Shift {
            from: 0,
            until: Some(end),
        }
    }

    #[test]
    fn a_later_booking_leaves_the_technician_free_until_then() {
        let mut c = Calendar::default();
        // The more urgent visit is booked for later.
        for (site, window) in [(1, (100, 120)), (2, (0, 50))] {
            c.request(order(site)).unwrap();
            c.schedule(&site.to_string(), 1, Some(window)).unwrap();
        }
        let advance = |c: &mut Calendar, t| c.advance(t, Shift::default(), |_, _| 10, |_| true);
        assert!(advance(&mut c, 0).is_none());
        assert_eq!(c.orders["1"].eta, Some(100));
        assert_eq!(c.orders["1"].status, Status::Approved);
        assert_eq!(advance(&mut c, 10).unwrap().site, 2);
        assert!(c.release("2", 1, Status::Resolved));
        assert!(advance(&mut c, 89).is_none());
        assert_eq!(c.orders["1"].status, Status::Approved);
        advance(&mut c, 90);
        assert_eq!(advance(&mut c, 100).unwrap().site, 1);
    }

    #[test]
    fn a_shift_sets_the_first_departure_and_the_last_finish() {
        for (end, attends) in [(39, false), (40, true)] {
            let shift = Shift {
                from: 20,
                until: Some(end),
            };
            let mut c = Calendar::default();
            c.request(order(1)).unwrap();
            c.schedule("1", 1, Some((0, 100))).unwrap();
            assert_eq!(c.can_attend("1", 0, shift, |_, _| 10), attends);
            for t in 0..=20 {
                assert!(c.advance(t, shift, |_, _| 10, |_| true).is_none());
            }
            assert_eq!(
                c.orders["1"].status,
                if attends {
                    Status::Travelling
                } else {
                    Status::Reschedule
                }
            );
        }
    }

    #[test]
    fn a_trip_ends_at_once_when_the_fault_is_gone() {
        let mut c = Calendar::default();
        for site in 1..=2 {
            c.request(order(site)).unwrap();
            c.schedule(&site.to_string(), 1, Some((0, 100))).unwrap();
        }
        c.advance(0, Shift::default(), |_, _| 10, |_| true);
        assert_eq!(c.orders["1"].status, Status::Travelling);
        // The technician turns to the next job in the same step.
        c.advance(3, Shift::default(), |_, _| 10, |o| o.site != 1);
        assert_eq!(c.orders["1"].status, Status::Cancelled);
        assert_eq!(c.orders["1"].invoice_cents, None);
        assert_eq!(c.location, None);
        assert_eq!(c.active.as_deref(), Some("2"));
        assert_eq!(c.orders["2"].eta, Some(13));
    }

    #[test]
    fn a_cancelled_job_can_be_booked_again_but_never_twice() {
        let mut c = Calendar::default();
        c.request(order(1)).unwrap();
        c.schedule("1", 1, None).unwrap();
        assert!(c.schedule("1", 2, None).is_err());
        c.schedule("1", 2, Some((0, 100))).unwrap();
        assert_eq!(c.orders["1"].status, Status::Approved);
        c.schedule("1", 3, None).unwrap();
        // Another order now holds the incident.
        let other = Order {
            id: "other".into(),
            ..order(1)
        };
        c.request(other).unwrap();
        assert_eq!(
            c.schedule("1", 4, Some((0, 100))),
            Err("incident already assigned")
        );
    }

    #[test]
    fn blocked_work_retains_the_worker_and_late_travel_misses_a_window() {
        let mut c = Calendar::default();
        for i in 1..=2 {
            let o = order(i);
            c.request(o.clone()).unwrap();
            c.request(o.clone()).unwrap();
            c.schedule(&o.id, 1, Some((0, 50))).unwrap();
            assert!(c.schedule(&o.id, 1, None).is_err());
        }
        let advance = |c: &mut Calendar, t| c.advance(t, until(200), |_, _| 10, |_| true);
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
