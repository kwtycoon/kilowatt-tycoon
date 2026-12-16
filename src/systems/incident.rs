//! Physical access shared by cable theft, vandalism and on-site repairs.
use crate::{
    components::{BelongsToSite, Charger, ConnectorOperation, Driver, FaultType},
    resources::{
        GRID_HEIGHT, GRID_OFFSET_X, GRID_OFFSET_Y, GRID_WIDTH, HeroAssignment, SiteArchetype,
        SiteGrid, SiteState, TILE_SIZE, TechnicianState,
    },
};
use bevy::{ecs::system::SystemParam, prelude::*};
use rand::Rng;

/// The same perimeter is used for approaching and fleeing. Both actors
/// walk straight to their target. At the marina only the street and its
/// two dry corners lead to the quay without crossing the fairway.
pub(super) fn edge_position(rng: &mut impl Rng, site: Option<&SiteState>) -> Vec2 {
    let (width, height, offset) = site
        .map(|s| (s.grid.width, s.grid.height, s.world_offset()))
        .unwrap_or((GRID_WIDTH, GRID_HEIGHT, Vec2::ZERO));
    let base = offset + vec2(GRID_OFFSET_X, GRID_OFFSET_Y);
    let min = base - Vec2::splat(40.);
    let max = base + vec2(width as f32, height as f32) * TILE_SIZE + Vec2::splat(40.);
    if let Some(s) = site.filter(|s| s.archetype == SiteArchetype::Marina) {
        let street = offset.y + SiteGrid::grid_to_world(0, s.grid.entry_pos.1).y;
        return match rng.random_range(0..3) {
            0 => vec2(min.x, rng.random_range(min.y..street)),
            1 => vec2(max.x, rng.random_range(min.y..street)),
            _ => vec2(rng.random_range(min.x..max.x), min.y),
        };
    }
    match rng.random_range(0..4) {
        0 => vec2(rng.random_range(min.x..max.x), max.y),
        1 => vec2(rng.random_range(min.x..max.x), min.y),
        2 => vec2(min.x, rng.random_range(min.y..max.y)),
        _ => vec2(max.x, rng.random_range(min.y..max.y)),
    }
}

#[derive(SystemParam)]
pub struct IncidentAccess<'w, 's> {
    operator: Option<Res<'w, HeroAssignment>>,
    technician: Option<Res<'w, TechnicianState>>,
    operations: Query<'w, 's, &'static ConnectorOperation>,
    drivers: Query<'w, 's, (&'static Driver, &'static BelongsToSite)>,
}

impl IncidentAccess<'_, '_> {
    /// The physical connector can still be held during fitting and return,
    /// even though the energy session has not begun or is already closed.
    pub(super) fn busy(&self, id: Entity, c: &Charger) -> bool {
        c.is_charging
            || c.connectors.engaged.is_some()
            || c.connectors.jammed
            || self.operations.iter().any(|op| op.charger == id)
    }

    /// Check a reservation as well as the live power channel. An inbound
    /// driver initially has an assigned bay but no assigned charger.
    pub(super) fn exposed(
        &self,
        site: &SiteState,
        id: Entity,
        c: &Charger,
        owner: &BelongsToSite,
    ) -> bool {
        if owner.site_id != site.id
            || c.connectors.service
            || c.connectors.callout.is_some()
            || !c.can_accept_driver()
            || self.busy(id, c)
            || self
                .operator
                .as_ref()
                .is_some_and(|h| h.guards(site.id, id))
            || self
                .technician
                .as_ref()
                .is_some_and(|t| t.active_charger() == Some(id))
        {
            return false;
        }
        let bay = c
            .grid_position
            .and_then(|(x, y)| site.grid.get_tile(x, y)?.linked_parking_bay);
        !self.drivers.iter().any(|(d, b)| {
            b.site_id == site.id
                && d.reserves_bay(false)
                && (d.assigned_charger == Some(id) || (bay.is_some() && d.assigned_bay == bay))
        })
    }
}

/// A physical attack uses cable and camera protection, independently of
/// the site's cybersecurity tier. No protection means a deterministic hit.
pub(super) fn vulnerability(c: &Charger, site: &SiteState) -> f32 {
    let cable = if c.anti_theft_cable { 0.40 } else { 1. };
    (cable * 0.6_f32.powi(site.grid.security_system_count() as i32)).max(0.01)
}

pub(super) fn damage(c: &mut Charger, fault: FaultType, now: f32) {
    super::charger::inject_fault(c, fault, now);
    // Both attack animations target the right holster, independent of the
    // head used by the previous driver.
    c.connectors.damaged_head = Some(0);
    // An observed physical cut is immediately actionable. A theft can
    // still go unnoticed until the usual O&M or customer inspection.
    if fault == FaultType::CableDamage {
        c.fault_detected_at = Some(now);
        c.fault_is_detected = true;
        c.fault_discovered = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::SiteId;
    use rand::{SeedableRng, rngs::StdRng};

    #[test]
    fn marina_incidents_stay_on_the_street_side_at_both_ends_of_a_visit() {
        let mut site = SiteState::new(
            SiteId(5),
            SiteArchetype::Marina,
            "Breakwater".into(),
            1200.,
            85.,
            5,
            (24, 22),
        );
        site.grid = SiteGrid::new(24, 22);
        site.grid.entry_pos = (0, 2);
        let mut rng = StdRng::seed_from_u64(1234);
        let street = SiteGrid::grid_to_world(0, site.grid.entry_pos.1).y;
        let mut edges = [false; 3];
        for _ in 0..128 {
            let p = edge_position(&mut rng, Some(&site)) - site.world_offset();
            assert!(p.y <= street);
            if p.y < GRID_OFFSET_Y {
                edges[0] = true;
            } else if p.x < GRID_OFFSET_X {
                edges[1] = true;
            } else {
                assert!(p.x > GRID_OFFSET_X + TILE_SIZE * site.grid.width as f32);
                edges[2] = true;
            }
        }
        assert!(edges.into_iter().all(|visited| visited));
    }
}
