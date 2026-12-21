use super::*;
use crate::{charger::ChargerType, technician::TechnicianState};
/// Charger candidate snapshot for [`find_best_alternative_charger`].
pub(super) struct ChargerCandidate {
    pub(super) entity: Entity,
    site_id: SiteId,
    charger_type: ChargerType,
    leads: crate::charger::LeadSet,
    can_accept: bool,
    rated_power_kw: f32,
    grid_position: Option<(i32, i32)>,
}

/// Find the best available alternative charger at a site, excluding an
/// optional entity (typically the driver's current charger).
///
/// Ranks candidates by OCPI-visible power
/// rating (Rule 1). When a driver is physically at the site, they can see
/// which chargers appear operational and which bays are empty (Rule 3).
///
/// Only considers chargers whose linked parking bay is NOT already occupied
/// by another driver, preventing the "ghost bay" problem where a charger is
/// used cross-bay while its physical bay appears free.
///
/// Returns `(charger_entity, linked_bay_position)` so the caller can move
/// the driver to the alternative bay.
pub(super) fn find_best_alternative_charger<'a>(
    candidates: impl IntoIterator<Item = &'a ChargerCandidate>,
    site_id: SiteId,
    vehicle: impl Into<VehiclePort>,
    exclude_entity: Option<Entity>,
    tech_state: &TechnicianState,
    occupied_bays: &[(SiteId, (i32, i32))],
    grid: &SiteGrid,
) -> Option<(Entity, (i32, i32))> {
    let port = vehicle.into();
    let vehicle = port.kind;
    let mut best: Option<(Entity, (i32, i32), f32)> = None;

    for cand in candidates {
        if cand.site_id != site_id {
            continue;
        }
        if Some(cand.entity) == exclude_entity {
            continue;
        }
        if cand.leads.matching(port, cand.charger_type).is_none() {
            continue;
        }
        if !cand.can_accept {
            continue;
        }
        if tech_state.blocks_charger(cand.entity) {
            continue;
        }

        let Some(charger_pos) = cand.grid_position else {
            continue;
        };
        let Some(bay_pos) = grid
            .get_tile(charger_pos.0, charger_pos.1)
            .and_then(|t| t.linked_parking_bay)
        else {
            continue;
        };

        if !grid
            .get_content(bay_pos.0, bay_pos.1)
            .accepts_vehicle(vehicle)
            || occupied_bays.contains(&(site_id, bay_pos))
        {
            continue;
        }

        if best.is_none_or(|(_, _, s)| cand.rated_power_kw > s) {
            best = Some((cand.entity, bay_pos, cand.rated_power_kw));
        }
    }

    best.map(|(e, bay, _)| (e, bay))
}

/// Collect charger candidate data for [`find_best_alternative_charger`].
///
/// Snapshots the charger query into a simple vec so the helper is decoupled
/// from query mutability.
pub(super) fn collect_charger_candidates<O: Send + Sync + 'static>(
    chargers: &Query<(Entity, &mut Charger<O>, &BelongsToSite)>,
    holds: Option<&crate::control::VisitHolds>,
) -> Vec<ChargerCandidate> {
    chargers
        .iter()
        // A held bay is not free for an opportunistic reroute.
        .filter(|(entity, ..)| holds.is_none_or(|h| !h.0.contains_key(entity)))
        .map(|(e, c, b)| ChargerCandidate {
            entity: e,
            site_id: b.site_id,
            charger_type: c.charger_type,
            leads: c.lead_set(),
            can_accept: c.can_book_token(),
            rated_power_kw: c.rated_power_kw,
            grid_position: c.grid_position,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::VehicleType;
    use crate::grid::{SiteGrid, TileContent};

    fn make_grid_with_bay_and_charger(
        grid: &mut SiteGrid,
        bay: (i32, i32),
        charger_pad: (i32, i32),
    ) {
        grid.set_tile_content(bay.0, bay.1, TileContent::ParkingBaySouth);
        if let Some(tile) = grid.get_tile_mut(bay.0, bay.1) {
            tile.linked_charger_pad = Some(charger_pad);
        }
        grid.set_tile_content(charger_pad.0, charger_pad.1, TileContent::ChargerPad);
        if let Some(tile) = grid.get_tile_mut(charger_pad.0, charger_pad.1) {
            tile.linked_parking_bay = Some(bay);
        }
    }

    fn candidate(
        entity_index: u32,
        site_id: SiteId,
        charger_type: ChargerType,
        can_accept: bool,
        power: f32,
        grid_pos: (i32, i32),
    ) -> ChargerCandidate {
        ChargerCandidate {
            entity: Entity::from_bits(entity_index as u64),
            site_id,
            charger_type,
            leads: crate::charger::LeadSet::factory(charger_type, power),
            can_accept,
            rated_power_kw: power,
            grid_position: Some(grid_pos),
        }
    }

    #[test]
    fn rerouting_prefers_fastest_compatible_lead() {
        let site = SiteId(1);
        let mut grid = SiteGrid::default();
        make_grid_with_bay_and_charger(&mut grid, (5, 10), (5, 11));
        make_grid_with_bay_and_charger(&mut grid, (8, 10), (8, 11));
        let mut mcs = candidate(20, site, ChargerType::DcFast, true, 1000., (8, 11));
        mcs.leads = crate::grid::ChargerPadType::MCS1000.lead_set();
        let candidates = [
            candidate(10, site, ChargerType::DcFast, true, 150., (5, 11)),
            mcs,
        ];
        let tech = TechnicianState::default();
        let route = |kind, exclude| {
            let port = VehiclePort::new(kind, Some(crate::charger::ConnectorStandard::Mcs));
            find_best_alternative_charger(&candidates, site, port, exclude, &tech, &[], &grid)
        };
        assert_eq!(route(VehicleType::Semi, None).unwrap().1, (8, 10));
        assert_eq!(route(VehicleType::Sedan, None).unwrap().1, (5, 10));
        assert_eq!(route(VehicleType::Semi, Some(Entity::from_bits(20))), None);
        assert!(route(VehicleType::Bus, Some(Entity::from_bits(10))).is_none());
    }

    #[test]
    fn alternative_charger_skips_occupied_bay() {
        let site = SiteId(1);
        let mut grid = SiteGrid::default();
        make_grid_with_bay_and_charger(&mut grid, (5, 10), (5, 11));
        make_grid_with_bay_and_charger(&mut grid, (8, 10), (8, 11));

        let candidates = vec![
            candidate(10, site, ChargerType::DcFast, true, 150.0, (5, 11)),
            candidate(20, site, ChargerType::DcFast, true, 150.0, (8, 11)),
        ];
        let tech = TechnicianState::default();

        let occupied = vec![(site, (5, 10)), (SiteId(2), (8, 10))];
        let result = find_best_alternative_charger(
            &candidates,
            site,
            VehicleType::Bus,
            None,
            &tech,
            &occupied,
            &grid,
        );
        assert_eq!(result.map(|(e, _)| e), Some(Entity::from_bits(20)));

        let occupied_both = vec![(site, (5, 10)), (site, (8, 10))];
        let result = find_best_alternative_charger(
            &candidates,
            site,
            VehicleType::Bus,
            None,
            &tech,
            &occupied_both,
            &grid,
        );
        assert!(result.is_none());
    }

    #[test]
    fn alternative_charger_returns_bay_position() {
        let site = SiteId(1);
        let mut grid = SiteGrid::default();
        make_grid_with_bay_and_charger(&mut grid, (5, 10), (5, 11));

        let candidates = vec![candidate(
            10,
            site,
            ChargerType::DcFast,
            true,
            150.0,
            (5, 11),
        )];
        let tech = TechnicianState::default();

        let result = find_best_alternative_charger(
            &candidates,
            site,
            VehicleType::Bus,
            None,
            &tech,
            &[],
            &grid,
        );
        assert_eq!(result, Some((Entity::from_bits(10), (5, 10))));
    }

    #[test]
    fn alternative_charger_prefers_higher_power() {
        let site = SiteId(1);
        let mut grid = SiteGrid::default();
        make_grid_with_bay_and_charger(&mut grid, (5, 10), (5, 11));
        make_grid_with_bay_and_charger(&mut grid, (8, 10), (8, 11));

        let candidates = vec![
            candidate(10, site, ChargerType::DcFast, true, 50.0, (5, 11)),
            candidate(20, site, ChargerType::DcFast, true, 150.0, (8, 11)),
        ];
        let tech = TechnicianState::default();

        let result = find_best_alternative_charger(
            &candidates,
            site,
            VehicleType::Bus,
            None,
            &tech,
            &[],
            &grid,
        );
        assert_eq!(result.map(|(e, _)| e), Some(Entity::from_bits(20)));
    }

    #[test]
    fn alternative_charger_skips_cannot_accept() {
        let site = SiteId(1);
        let mut grid = SiteGrid::default();
        make_grid_with_bay_and_charger(&mut grid, (5, 10), (5, 11));

        let candidates = vec![candidate(
            10,
            site,
            ChargerType::DcFast,
            false,
            150.0,
            (5, 11),
        )];
        let tech = TechnicianState::default();

        let result = find_best_alternative_charger(
            &candidates,
            site,
            VehicleType::Bus,
            None,
            &tech,
            &[],
            &grid,
        );
        assert!(result.is_none());
    }
}
