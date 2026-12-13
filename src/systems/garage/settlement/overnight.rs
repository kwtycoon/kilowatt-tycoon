//! A technician can put down the tools only at the game's existing morning
//! boundary. Keep the actual disassembly and its invoice together. A saved
//! job never contains an entity, a gesture in flight or a passing test.
use super::*;
use crate::{
    resources::{BuildState, CharacterKind, PlayerProfile, RepairRequest},
    save::{CompanySaves, SaveStatus},
    states::SetupStep,
    weekly::Weekly,
};

/// The 3D renderer opts into restoring a held order by installing this
/// resource. The classic client must leave such a save alone.
#[derive(Resource, Default)]
pub struct MorningWork {
    pub(crate) record: Option<HeldWork>,
    pub(crate) leave: bool,
}

#[derive(SystemParam)]
pub(super) struct Boundary<'w> {
    held: Option<ResMut<'w, MorningWork>>,
    build: Option<Res<'w, BuildState>>,
    profile: Option<Res<'w, PlayerProfile>>,
    saves: Option<Res<'w, CompanySaves>>,
    weekly: Option<Res<'w, Weekly>>,
    setup: Option<Res<'w, SetupStep>>,
}

impl Boundary<'_> {
    pub(super) fn open_for_load(&self) -> bool {
        self.build.as_deref().is_some_and(|b| b.is_open)
    }

    pub(super) fn has_hold(&self) -> bool {
        self.held.as_deref().is_some_and(|m| m.record.is_some())
    }

    pub(super) fn operator(&self) -> Option<CharacterKind> {
        self.profile.as_deref()?.character
    }

    fn closed(&self, clock: &GameClock) -> bool {
        !clock.day_ending
            && clock.game_time == 0.
            && self.build.as_deref().is_some_and(|b| !b.is_open)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct HeldWork {
    pub(crate) site: SiteId,
    operator: CharacterKind,
    cabinet: Cabinet,
    installed: [u32; 2],
    disabled: bool,
    outages: Vec<(Cabinet, bool)>,
    pub(crate) cut: bool,
    work: Work,
}

impl Work {
    fn ready_to_park(&self) -> bool {
        self.status == Status::Working
            && self.test == Test::Pending
            && self.location == Location::Bay
            && self.walking.is_none()
            && self.remaining == 0.
            && self.suspended
            && self.barriers
            // The worker may have closed the panel after checking the bay.
            && self.off
            && self.lock
            && self.tag
            && self.verified
            && !self.local_trip
            && self.feeds_ticket()
    }
}

impl HeldWork {
    pub(crate) fn owns(&self, site: SiteId, c: &Charger) -> bool {
        self.site == site && self.cabinet.matches(c)
    }

    pub(crate) fn isolated(&self, site: SiteId, c: &Charger) -> bool {
        self.site == site
            && (self.cabinet.matches(c) || self.outages.iter().any(|(unit, _)| unit.matches(c)))
    }

    pub(crate) fn technician(&self) -> bool {
        self.work.tech
    }

    /// Check both the serial that was there at dispatch and the last
    /// accepted installation. An empty slot can have a purchased cassette
    /// in its tray. Putting it back must not trigger another payment.
    fn kit_matches(&self, c: &Charger) -> bool {
        let w = &self.work;
        let q = w.quote;
        if !w.ready_to_park()
            || !self.cabinet.matches(c)
            || !c.is_disabled
            || c.is_charging
            || c.connectors.engaged.is_some()
            || !eligible(c)
            || w.count != c.lead_count()
            || !w.power.valid(c)
            || ((w.power.drawer.is_some() || w.power.filter_out || w.power.rear_open)
                && (!w.door || w.shield_out))
            || w.head >= w.count
            || q.target >= w.count
            || q.fault != c.current_fault
            || q.occurred != c.fault_occurred_at
            || (q.fault.is_some() && q.target != c.service_head())
            || q.request.is_some() != q.fault.is_some()
            || (q.fault.is_none() && (self.cut || q.prepaid))
            || self.installed != c.connectors.revision
            || w.adjustments > w.ticket_step
            || w.adjustments < w.slots.iter().filter(|s| s.proud).count() as u32
            || w.finish > 2
            || w.finish != c.connectors.finish
            || w.shield_out && !w.door
            || w.door && !w.opened
            || !w.elapsed.is_finite()
            || w.elapsed < 0.
            || !w.parts.is_finite()
            || !w.fees.is_finite()
            || w.fees < 0.
            || w.parts + w.fees > c.total_repair_opex + 0.01
        {
            return false;
        }
        let connector = c.connector_price_for((1 - q.target).min(w.count - 1)) as f32;
        let gross = q
            .fault
            .map_or(c.connector_price_for(q.target) as f32, |f| f.parts_price(c));
        let net = if q.prepaid {
            0.
        } else {
            gross * q.fault.map_or(1., |f| q.warranty.parts_cost_multiplier(f))
        };
        if q.hardware != gross || q.net != net || q.connector != connector {
            return false;
        }
        let mut spent = w.power.spec.module_price()
            * w.power.purchased.iter().filter(|&&v| v).count() as f32
            + if w.power.filter_replaced {
                w.power.spec.filter_price()
            } else {
                0.
            };
        for (i, s) in w.slots.iter().enumerate() {
            if (i >= w.count && *s != Slot::default())
                || w.guides[i] && !w.stock[i]
                || (s.proud && (!s.purchased || s.assembly != Assembly::Replacement))
                || (!w.shield_out && (s.loose || s.assembly == Assembly::Empty))
                || (s.assembly == Assembly::Empty && !s.loose)
            {
                return false;
            }
            let changed = self.installed[i] != w.revision[i];
            if changed {
                if !s.purchased
                    || self.installed[i] != w.revision[i].saturating_add(1)
                    || s.assembly == Assembly::Original
                    || c.connectors.heads[i] != LeadWear::default()
                    || c.connectors.reinforced_guide[i] != w.stock[i]
                {
                    return false;
                }
            } else if s.assembly == Assembly::Replacement
                || c.connectors.heads[i] != w.original[i]
                || c.connectors.reinforced_guide[i] != w.guides[i]
            {
                return false;
            }
            if s.purchased {
                spent += if i == q.target { net } else { connector };
                if w.stock[i] && !w.guides[i] {
                    spent += GUIDE_PRICE;
                }
            }
        }
        (w.parts - spent).abs() < 0.01
    }

    /// Validate every affected identity in the same order as the printed
    /// board. Entity IDs are deliberately absent from the checkpoint.
    fn restore_outages(
        &self,
        slots: usize,
        mut units: Vec<&Charger>,
    ) -> Option<Vec<(usize, bool)>> {
        units.sort_unstable_by_key(|c| Cabinet::new(c).key());
        let ticket = units.iter().position(|c| self.cabinet.matches(c))?;
        let board = Board::new(slots, units.len(), ticket);
        if board != self.work.board {
            return None;
        }
        let mut saved = self.outages.iter();
        let mut outages = Vec::new();
        for i in board.range(self.work.circuit)?.filter(|&i| i != ticket) {
            let (cabinet, previous) = saved.next()?;
            if !cabinet.matches(units[i]) || !units[i].is_disabled {
                return None;
            }
            outages.push((i, *previous));
        }
        saved.next().is_none().then_some(outages)
    }

    /// A mismatched generation is rejected by the ordinary two-copy save
    /// reader before it spawns any hardware or takes another payment.
    pub(crate) fn valid(
        &self,
        sites: &MultiSiteManager,
        profile: &PlayerProfile,
        chargers: &[(SiteId, Charger)],
        tickets: &[RepairRequest],
        tech: &TechnicianState,
    ) -> bool {
        if sites.viewed_site_id != Some(self.site) || profile.character != Some(self.operator) {
            return false;
        }
        let get = |cab: &Cabinet| {
            chargers
                .iter()
                .find_map(|(site, c)| (*site == self.site && cab.matches(c)).then_some(c))
        };
        let Some(unit) = get(&self.cabinet) else {
            return false;
        };
        if !self.kit_matches(unit)
            || sites.get_site(self.site).is_none_or(|s| {
                self.restore_outages(
                    s.grid.get_parking_bays().len(),
                    chargers
                        .iter()
                        .filter(|(id, c)| *id == self.site && c.grid_position.is_some())
                        .map(|(_, c)| c)
                        .collect(),
                )
                .is_none()
            })
            || self.technician() && tech.active_charger().is_some()
        {
            return false;
        }
        let mut open = tickets.iter().filter(|r| {
            r.site_id == self.site && r.charger_id == self.cabinet.name && r.status.is_open()
        });
        let q = self.work.quote;
        match (q.request, open.next()) {
            (None, None) => true,
            (Some(id), Some(r)) => {
                r.id == id
                    && r.fault_type == q.fault
                    && Some(r.occurred_at) == q.occurred
                    && r.dispatch_costs_recorded == q.prepaid
                    && open.next().is_none()
            }
            _ => false,
        }
    }
}

impl Desk<'_, '_> {
    pub fn can_suspend(&self, order: &Order) -> bool {
        let boundary = &self.morning;
        !order.closed
            && order.can_park
            && order.work.ready_to_park()
            && self.clock.in_service()
            && (self.clock.day_ending || boundary.closed(&self.clock))
            && boundary.held.is_some()
            && !boundary.has_hold()
            && boundary.operator().is_some()
            && boundary.setup.is_none()
            && !boundary.weekly.as_deref().is_some_and(Weekly::active)
            && boundary
                .saves
                .as_deref()
                .is_some_and(|s| s.status != SaveStatus::Disabled && !s.needs_confirmation_save())
            && self.current(order)
            && !self.busy(order.unit)
    }

    pub fn suspend(&mut self, order: &mut Order) -> Result<(), &'static str> {
        if !self.clock.is_paused() || !self.can_suspend(order) {
            return Err("Pause at the marked bay after verifying isolation between shifts.");
        }
        let (_, c, _) = self.units.get(order.unit).map_err(|_| "Station removed.")?;
        let mut work = order.work.clone();
        work.last = None;
        work.voltage = None;
        if !work.opened {
            work.original = c.connectors.heads;
        }
        let hold = HeldWork {
            site: order.site,
            operator: self.morning.operator().ok_or("Operator unavailable.")?,
            cabinet: order.cabinet.clone(),
            installed: order.installed,
            disabled: order.disabled,
            outages: order
                .outages
                .iter()
                .map(|&(i, previous)| (order.board[i].1.clone(), previous))
                .collect(),
            cut: self.cuts.contains(order.unit),
            work,
        };
        if !hold.kit_matches(c) {
            return Err("The hardware changed. Inspect the bay before leaving.");
        }
        let memory = self
            .morning
            .held
            .as_deref_mut()
            .ok_or("Saving is unavailable.")?;
        memory.record = Some(hold);
        memory.leave = !self.clock.day_ending;
        order.closed = true;
        Ok(())
    }

    /// Returns only after the equipment and site have both been restored.
    /// The renderer waits for its own scene before taking the order.
    pub fn pending(&self) -> Option<Entity> {
        let memory = self.morning.held.as_deref()?;
        let held = memory.record.as_ref()?;
        if memory.leave
            || !self.morning.closed(&self.clock)
            || self.sites.viewed_site_id != Some(held.site)
        {
            return None;
        }
        self.units
            .iter()
            .find_map(|(e, c, b)| held.owns(b.site_id, c).then_some(e))
    }

    pub fn resume(&mut self) -> Result<Order, &'static str> {
        let unit = self.pending().ok_or("Waiting for the morning station.")?;
        let held = self
            .morning
            .held
            .as_deref()
            .and_then(|m| m.record.clone())
            .ok_or("No held order.")?;
        let site = self.sites.get_site(held.site).ok_or("Site unavailable.")?;
        let outages = held
            .restore_outages(
                site.grid.get_parking_bays().len(),
                self.units
                    .iter()
                    .filter(|(_, c, b)| b.site_id == held.site && c.grid_position.is_some())
                    .map(|(_, c, _)| c)
                    .collect(),
            )
            .ok_or("The saved breaker schedule no longer matches this site.")?;
        let (_, c, _) = self.units.get(unit).map_err(|_| "Station removed.")?;
        if self.morning.operator() != Some(held.operator) || !held.kit_matches(c) {
            return Err("The saved hardware changed. The bay remains closed.");
        }
        let mut order = Order {
            unit,
            worker: Worker::new(held.work.tech, Some(held.operator)),
            outages,
            site: held.site,
            board: self.directory(held.site),
            cabinet: held.cabinet,
            installed: held.installed,
            disabled: held.disabled,
            work: Work {
                verified: false,
                recheck: true,
                ..held.work
            },
            can_park: false,
            closed: false,
        };
        if !self.current(&order) {
            return Err("The ticket changed. The bay remains closed.");
        }
        order.work.facts = "Lock and tag retained. Verify isolation again before resuming.";
        if let Some(memory) = self.morning.held.as_deref_mut() {
            memory.record = None;
        }
        Ok(order)
    }
}
