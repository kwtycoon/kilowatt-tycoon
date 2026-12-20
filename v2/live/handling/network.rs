//! Sample the existing rig at a confirmed stroke. No advancing the latch,
//! connecting, releasing or applying power in this schedule.
use super::*;
use kilowatt_tycoon::network::{Displayed, NetworkVehicle};

impl Plan {
    fn observed_cursor(&self, visit: &kwt_server::Visit) -> f32 {
        let (a, b) = match visit.stage.as_str() {
            "parked" | "board" => (0., self.exit),
            "approach" | "walk_back" => (self.exit, self.lift),
            "lift" | "dock" => (self.lift, self.take),
            "carry" => (self.take, self.cover),
            "open_cover" => (self.cover, self.align),
            "return_lead" => (self.take, self.align),
            "insert" | "extract" => (self.align, self.seat),
            "check" | "retrieve" => (self.seat, self.end),
            _ => return self.end,
        };
        a + (b - a) * visit.stage_progress.clamp(0., 1.)
    }
}

pub(super) fn sample(
    mut work: ResMut<Handling>,
    vehicles: Res<traffic::Poses>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    display: Option<Res<Displayed>>,
    chargers: Query<&Charger>,
    drivers: Query<(Entity, &Driver, &NetworkVehicle, &ConnectorOperation)>,
) {
    work.poses.clear();
    work.cables.clear();
    let (Some(site), Some(display)) = (sites.active_site(), display) else {
        return;
    };
    for (id, driver, vehicle, op) in &drivers {
        let (Some(body), Some(observed), Ok(unit)) = (
            vehicles.body.get(&id),
            display.0.visits.get(&driver.id),
            chargers.get(op.charger),
        ) else {
            continue;
        };
        let Some(cell) = unit.grid_position else {
            continue;
        };
        let active_lead = unit
            .connectors
            .engaged
            .or_else(|| unit.head_for(driver.port()));
        let visit = work.visits.entry(id).or_insert_with(|| {
            let model = equipment::model_for(unit);
            let variant = traffic::paint(driver.vehicle_type, vehicle.appearance);
            let base = equipment::mounting(&scene, site, cell);
            let plan = Plan::new(
                *body,
                driver.vehicle_type,
                variant,
                model,
                base,
                active_lead,
            );
            Visit {
                charger: op.charger,
                plan,
                cursor: 0.,
                powered: false,
                interrupted: false,
                turn: None,
                latch: default(),
                seen: true,
            }
        });
        visit.seen = true;
        visit.cursor = visit.plan.observed_cursor(observed);
        // A late join can start at the trapped handle without observing
        // insertion or the two unsuccessful pulls. Sample the same pose
        // as solo, driven solely by the reported fault and company clock.
        visit.latch.waiting = (op.phase == PlugPhase::Stuck).then(|| {
            visit.plan.catch_latch(&mut visit.cursor);
            let now = display.0.tick as f32 / kwt_server::HZ as f32;
            (now - unit.fault_occurred_at.unwrap_or(now)).max(latch::CALL)
        });
        let mut pose = visit.frame(matches!(op.phase, PlugPhase::Returning | PlugPhase::Stuck));
        pose.caught = unit.connectors.jammed;
        work.poses.insert(id, pose);
        work.cables.insert(op.charger, id);
    }
    work.visits
        .retain(|_, visit| std::mem::take(&mut visit.seen));
}
