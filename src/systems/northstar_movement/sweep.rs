//! Right of way while reversing from a bay. Northstar owns a vehicle's
//! leading cell, but the tail of a bus enters the cross aisle first. A
//! second car must also clear the part of the lane used to straighten up.
use super::*;
use crate::components::VehicleType;

// The haul truck extends 7.95 m behind its leading cell. Allow a 1.98 m
// crossing half-width and the extra swing as it straightens in the aisle.
const PLANT_CLEARANCE: f32 = 2.66;

/// Retain previous crossing cells while the overhang of a rig can still
/// occupy them. The clearance includes the width of a passing truck. The
/// parking stop itself remains owned by the normal occupancy system.
pub(super) fn tail(
    driver: Option<&Driver>,
    motion: &VehicleMovement,
    transform: &Transform,
    cell: UVec3,
    progress: f32,
) -> [Option<UVec3>; 2] {
    let reach = match driver.map(|d| d.vehicle_type) {
        Some(VehicleType::Semi) => 2.32,
        Some(v) if v.is_quarry() => PLANT_CLEARANCE,
        Some(VehicleType::Speedboat | VehicleType::CamperVan) => 1.52,
        Some(VehicleType::Bus | VehicleType::Firetruck) => 1.90,
        _ => return [None; 2],
    };
    if motion.progress == 0. || motion.backing_out || motion.phase == MovementPhase::Parked {
        return [None; 2];
    }
    let forward = (transform.rotation * Vec3::Y).round().as_ivec3();
    [1, 2].map(|n| {
        let past = cell.as_ivec3() - forward * n;
        (progress + (n as f32) < reach && past.cmpge(IVec3::ZERO).all()).then(|| past.as_uvec3())
    })
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Sweep {
    // Number of route steps until the merge. Zero is the forward pull
    // immediately after a gear change, before the vehicle clears the turn.
    at: usize,
    from_bay: f32,
    upstream: f32,
    // Clearance for a long vehicle already crossing this turn.
    rear: f32,
}

impl Sweep {
    pub(super) fn upcoming(
        motion: &VehicleMovement,
        driver: &Driver,
        cells: &[Option<UVec3>],
    ) -> Option<Self> {
        // A boat may reverse out of the holding pocket toward a different
        // slip. At Dirtworks the eastbound merge is five cells beyond the
        // pad. In both cases find the bend directly from the route.
        let plant = driver.vehicle_type.is_quarry();
        if driver.vehicle_type == VehicleType::Speedboat || plant {
            let at = (0..cells.len().saturating_sub(1)).find(|&i| {
                let (Some(p), Some(q)) = (cells[i], cells[i + 1]) else {
                    return false;
                };
                p.x < q.x
                    && p.y == q.y
                    && if i == 0 {
                        motion.backing_out
                    } else {
                        cells[i - 1].is_some_and(|r| r.x == p.x && r.y < p.y)
                    }
            })?;
            return Some(Self {
                at,
                // The plant turns nose first. Give the almost 4 m wide
                // haul truck room on both sides of the junction.
                from_bay: if plant { 1.61 } else { 1.52 },
                upstream: if plant { 2.95 } else { 2.38 },
                rear: if plant { PLANT_CLEARANCE } else { 2.32 },
            });
        }
        if !matches!(
            motion.phase,
            MovementPhase::DepartingHappy | MovementPhase::DepartingAngry
        ) {
            return None;
        }
        let (x, y) = driver.assigned_bay?;
        // The bay ID survives until the exit. After the parking manoeuvre
        // a forward bend needs only normal merge and tail checks. While
        // still reversing (even several cells away), the vehicle swings
        // into the cross aisle before it straightens up.
        let depth = u32::from(driver.vehicle_type.footprint_length_tiles().max(2));
        if !motion.backing_out && (cells.first().copied().flatten()?.y as i32).abs_diff(y) > depth {
            return None;
        }
        let at = (0..cells.len().saturating_sub(1)).find(|&i| {
            let (Some(p), Some(q)) = (cells[i], cells[i + 1]) else {
                return false;
            };
            if p.x == q.x || p.y != q.y || p.y as i32 == y {
                return false;
            }
            // Include a side-entry curbside stall. A driver leaving it
            // crosses to the neighbouring column before reaching the lane.
            let column = (p.x as i32).abs_diff(x);
            column <= 1
                && if i == 0 {
                    motion.backing_out || column == 0 || (p.y as i32).abs_diff(y) == 2
                } else {
                    cells[i - 1].is_some_and(|prev| prev.x == p.x && prev.y != p.y)
                }
        })?;
        // In 4 m tiles. First allow the trailing overhang and half the
        // width of a crossing vehicle. Then allow a turning radius and a
        // car nose on the upstream side while the tail swings round.
        let (from_bay, upstream) = match driver.vehicle_type {
            VehicleType::Semi => (2.32, 3.47),
            VehicleType::CamperVan => (1.52, 2.38),
            VehicleType::Firetruck | VehicleType::Bus => (1.90, 3.08),
            VehicleType::Motorcycle | VehicleType::Scooter => (1., 1.38),
            _ => (1., 1.86),
        };
        Some(Self {
            at,
            from_bay,
            upstream,
            rear: 2.32,
        })
    }
}

impl TrafficPosition {
    /// A truck stopped by traffic further down the same aisle still has
    /// a physical tail. A gap in the flow is usable only after the whole
    /// truck clears it. This occupancy check also applies between plans.
    pub(super) fn occupied_turn(&self, other: &Self) -> Option<f32> {
        let s = self.sweep?;
        if s.at == 0 {
            return None;
        }
        let corner = self.cells[s.at]?;
        let forward = self.cells[s.at + 1]?.x as f32 - corner.x as f32;
        let front = other.cells[0]?;
        if front.y != corner.y {
            return None;
        }
        let next = other.cells[1].unwrap_or(front);
        let x = (front.x as f32).lerp(next.x as f32, other.progress);
        let along = (x - corner.x as f32) * forward;
        // A vehicle waiting exactly on its own stop line is outside.
        let rear = if other.gap >= 3. {
            s.rear
        } else if other.gap >= 2. {
            1.90
        } else {
            1.
        };
        if along <= -s.upstream + 0.001 || along >= rear {
            return None;
        }
        Some((s.at as f32 - self.progress - s.from_bay).max(0.))
    }

    /// Compare the distance to each vehicle's own stop line. Both the
    /// winner and the yielding driver compute the same ordering from a
    /// single snapshot, even when their noses are different distances
    /// from the merge. Once across the line the driver is committed.
    pub(super) fn merge_room(&self, other: &Self, i: usize, j: usize) -> Option<f32> {
        let junction = i > 0 && j > 0 && self.cells[i - 1] != other.cells[j - 1];
        let turn = |c: &Self, n: usize| {
            // At a forward merge the tail sweeps less far upstream than
            // when backing up, but still projects beyond one grid cell.
            if !junction || n + 1 >= c.cells.len() || c.gap < 2. {
                return None;
            }
            let (a, b, d) = (c.cells[n - 1]?, c.cells[n]?, c.cells[n + 1]?);
            ((a.x == b.x) != (b.x == d.x)).then_some(Sweep {
                at: n,
                from_bay: 1.,
                upstream: 1.85,
                rear: 2.32,
            })
        };
        let ours = self
            .sweep
            .filter(|s| s.at == i && j > 0)
            .or_else(|| turn(self, i));
        let theirs = other
            .sweep
            .filter(|s| s.at == j && i > 0)
            .or_else(|| turn(other, j));
        if ours.is_none() && theirs.is_none() {
            return None;
        }
        let line = |car: &Self, n: usize, crossing: Option<Sweep>| {
            let stop = crossing.map_or(1., |s| s.upstream);
            // A second departure may reach the same lane a few metres
            // upstream. Hold it in its own approach instead of asking it
            // to wait halfway through its own reverse turn.
            if let Some(s) = car.sweep
                && s.at <= n
                && ((n - s.at) as f32) < stop
            {
                return s.at as f32 - car.progress - s.from_bay;
            }
            n as f32 - car.progress - stop
        };
        let mine = line(self, i, theirs);
        let peer = line(other, j, ours);
        if i == 0 || (j > 0 && (mine, self.entity) < (peer, other.entity)) {
            Some(f32::INFINITY)
        } else {
            Some(mine.max(0.))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::SiteId;

    fn position(
        id: u32,
        vehicle_type: VehicleType,
        route: &[(u32, u32)],
        progress: f32,
    ) -> TrafficPosition {
        TrafficPosition {
            entity: Entity::from_raw_u32(id).unwrap(),
            site: SiteId(1),
            cells: std::array::from_fn(|n| route.get(n).map(|&(x, y)| UVec3::new(x, y, 0))),
            gap: vehicle_type.following_gap_tiles(),
            progress,
            destination: Destination::Idle,
            backing_from: None,
            sweep: None,
            tail: [None; 2],
        }
    }

    fn departing(vehicle_type: VehicleType, route: &[(u32, u32)]) -> TrafficPosition {
        let mut car = position(2, vehicle_type, route, 0.);
        car.sweep = Sweep::upcoming(
            &VehicleMovement {
                phase: MovementPhase::DepartingHappy,
                ..default()
            },
            &Driver {
                vehicle_type,
                assigned_bay: Some((10, 18)),
                ..default()
            },
            &car.cells,
        );
        car
    }

    #[test]
    fn loader_leaves_room_for_the_passing_hauler_beyond_the_last_bay_cell() {
        let mut loader = departing(
            VehicleType::WheelLoader,
            &[(9, 13), (9, 14), (9, 15), (10, 15)],
        );
        let sweep = loader.sweep.expect("Quarry merge needs a stop line");
        let truck = position(
            1,
            VehicleType::HaulTruck,
            &[(8, 15), (9, 15), (10, 15)],
            0.8,
        );
        let travel = loader.step_limit(&[truck]) / TILE_SIZE;
        assert!(travel > 0. && travel < 0.55);
        loader.progress = travel;
        assert!(loader.step_limit(&[truck]) < 0.001);
        assert!(truck.step_limit(&[loader]) > 0.);
        let tail = position(1, VehicleType::HaulTruck, &[(11, 15), (12, 15)], 0.42);
        assert!(loader.step_limit(&[tail]) < 0.001);
        let past = TrafficPosition {
            progress: 0.78,
            ..tail
        };
        assert!(loader.step_limit(&[past]) > 0.);
        assert_eq!(sweep.at, 2);
    }

    #[test]
    fn quickcharge_exit_turn_is_not_another_reverse_out_of_the_bay() {
        // A QuickCharge bus has driven down the exit lane from bay (4, 2).
        // An arriving SUV in the next aisle has no crossing with this bend.
        let mut bus = position(
            2,
            VehicleType::Bus,
            &[(3, 9), (3, 10), (3, 11), (4, 11), (5, 11)],
            0.86,
        );
        bus.sweep = Sweep::upcoming(
            &VehicleMovement {
                phase: MovementPhase::DepartingHappy,
                progress: 1.,
                ..default()
            },
            &Driver {
                vehicle_type: VehicleType::Bus,
                assigned_bay: Some((4, 2)),
                ..default()
            },
            &bus.cells,
        );
        let arriving = position(1, VehicleType::Suv, &[(1, 11), (1, 10), (1, 9)], 0.86);
        assert!(bus.step_limit(&[arriving]).is_infinite());
        // A real obstruction in the outbound lane must still stop the bus.
        let lead = position(3, VehicleType::Sedan, &[(3, 11), (4, 11)], 0.);
        assert_eq!(bus.step_limit(&[lead]), 0.);
    }

    #[test]
    fn a_leader_blocked_after_a_merge_keeps_its_tail_in_the_aisle() {
        for sign in [-1, 1] {
            let x = |step| (10 + sign * step) as u32;
            let mut bus = departing(
                VehicleType::Bus,
                &[(10, 18), (10, 19), (10, 20), (x(1), 20)],
            );
            let truck = position(1, VehicleType::Semi, &[(x(1), 20), (x(2), 20)], 0.8);
            let left = bus.clearance(&[truck], None) / TILE_SIZE;
            assert!((left - 0.1).abs() < 0.001);
            bus.progress = left;
            assert_eq!(bus.clearance(&[truck], None), 0.);
            let cleared = position(1, VehicleType::Semi, &[(x(2), 20), (x(3), 20)], 0.4);
            assert!(bus.step_limit(&[cleared]).is_infinite());
            assert!(
                bus.step_limit(&[TrafficPosition {
                    site: SiteId(2),
                    ..truck
                }])
                .is_infinite()
            );
        }
    }

    #[test]
    fn a_passenger_stops_outside_the_arc_of_a_reversing_bus() {
        let bus = departing(VehicleType::Bus, &[(10, 18), (10, 19), (10, 20), (11, 20)]);
        let mut car = position(
            1,
            VehicleType::Sedan,
            &[(6, 20), (7, 20), (8, 20), (9, 20), (10, 20), (11, 20)],
            0.,
        );
        let line = car.step_limit(&[bus]) / TILE_SIZE;
        assert!((line - 0.92).abs() < 0.001);
        car.progress = line;
        assert!(bus.occupied_turn(&car).is_none());
        // Once one of the two has committed, the other stays at its line.
        let moving = TrafficPosition {
            progress: 0.16,
            ..bus
        };
        assert_eq!(car.step_limit(&[moving]), 0.);
        assert!(moving.step_limit(&[car]).is_infinite());
    }

    #[test]
    fn riders_keep_their_reverse_swing_until_they_clear_the_crossing() {
        // Scooter Alley, midway out of the bay at (5,6). The turn still
        // requires more than one tile of space three cells from the bay.
        // The live clearance test also checks the actual curved bodies.
        for kind in [VehicleType::Scooter, VehicleType::Motorcycle] {
            let mut rider = position(2, kind, &[(5, 3), (5, 2), (6, 2)], 0.75);
            rider.sweep = Sweep::upcoming(
                &VehicleMovement {
                    phase: MovementPhase::DepartingHappy,
                    progress: 1.,
                    backing_out: true,
                    ..default()
                },
                &Driver {
                    vehicle_type: kind,
                    assigned_bay: Some((5, 6)),
                    ..default()
                },
                &rider.cells,
            );
            let through = position(1, kind, &[(3, 2), (4, 2), (5, 2), (6, 2)], 0.125);
            let advance = through.step_limit(&[rider]) / TILE_SIZE;
            assert!(advance > 0.);
            assert!(through.progress + advance < 1., "{kind:?} entered the turn");
        }
    }

    #[test]
    fn two_wheelers_do_not_reserve_the_same_tile_from_a_standing_start() {
        let scooter = departing(VehicleType::Scooter, &[(10, 19), (10, 20), (11, 20)]);
        let passing = position(
            1,
            VehicleType::Motorcycle,
            &[(9, 20), (10, 20), (11, 20)],
            0.,
        );
        assert_eq!(scooter.step_limit(&[passing]), 0.);
        assert!(passing.step_limit(&[scooter]).is_infinite());
    }

    #[test]
    fn rear_occupancy_ends_after_the_last_axle_clears() {
        let rig = Driver {
            vehicle_type: VehicleType::Semi,
            ..default()
        };
        let mut motion = VehicleMovement {
            progress: 1.,
            ..default()
        };
        let cell = UVec3::new(7, 9, 0);
        let occupied = |m: &VehicleMovement, p| tail(Some(&rig), m, &Transform::IDENTITY, cell, p);
        assert_eq!(
            occupied(&motion, 0.2),
            [Some(cell - UVec3::Y), Some(cell - UVec3::Y * 2)]
        );
        assert_eq!(occupied(&motion, 0.4), [Some(cell - UVec3::Y), None]);
        motion.backing_out = true;
        assert_eq!(occupied(&motion, 0.), [None; 2]);
        motion.backing_out = false;
        motion.phase = MovementPhase::Parked;
        assert_eq!(occupied(&motion, 0.), [None; 2]);
    }
}
