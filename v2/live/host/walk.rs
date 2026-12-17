//! A pedestrian can pass between a bumper and a bollard. The vehicle graph
//! uses entire four-metre squares, so resolve those gaps on a finer grid.
//! Routes are only built on an order, a layout change or a blocked step.
use super::*;
use crate::live::{bay, equipment, traffic};
use kilowatt_tycoon::{
    components::{Driver, VehicleType},
    resources::{SiteArchetype, TileContent},
};
use std::{cmp::Reverse, collections::BinaryHeap};

const STEP: f32 = bay::PITCH / 10.;
const PAD: f32 = 0.31;

/// Respond at a run, easing into a short walking step at the tool position.
/// Measured along the route so an obstacle beside the goal can't slow the
/// entire approach. The rig's foot phase advances by metres travelled.
pub(in crate::live) fn service_speed(metres_left: f32) -> f32 {
    const RESPONSE_RUN: f32 = 4.2;
    let t = ((metres_left - 0.38) / 1.12).clamp(0., 1.);
    WALK_SPEED + (RESPONSE_RUN - WALK_SPEED) * t * t * (3. - 2. * t)
}

pub(in crate::live) fn length(from: Vec2, path: &[Vec2]) -> f32 {
    std::iter::once(from)
        .chain(path.iter().rev().copied())
        .zip(path.iter().rev().copied())
        .map(|(a, b)| a.distance(b))
        .sum()
}

/// Spend the frame's travel distance, including any remaining after a turn.
pub(in crate::live) fn step(current: Vec2, route: &mut Vec<Vec2>, mut budget: f32) -> Vec2 {
    let mut p = current;
    while let Some(&waypoint) = route.last() {
        let delta = waypoint - p;
        if delta.length() > budget {
            p += delta.normalize_or_zero() * budget;
            break;
        }
        budget -= delta.length();
        p = waypoint;
        route.pop();
    }
    p
}

#[derive(Clone)]
pub(in crate::live) struct Floor {
    origin: Vec2,
    size: IVec2,
    solid: Vec<bool>,
    pads: Vec<Transform>,
    west: f32,
    entry: f32,
    quarry: bool,
}

impl Floor {
    pub fn new(scene: &Scene, site: &SiteState) -> Self {
        use TileContent::*;
        let grid = &site.grid;
        let size = ivec2((grid.width + 1) * 10, grid.height * 10 + 26);
        let half = vec2(grid.width as f32, grid.height as f32) * 2.;
        let center = |x, y| {
            scene
                .map(site.world_offset() + SiteGrid::grid_to_world(x, y))
                .xz()
        };
        let mut floor = Self {
            origin: -half - Vec2::X * 4.,
            size,
            solid: vec![false; (size.x * size.y) as usize],
            pads: Vec::new(),
            west: -half.x,
            entry: center(0, grid.entry_pos.1).y,
            quarry: site.archetype == SiteArchetype::Dirtworks,
        };
        // The operator starts on the public sidewalk. The perimeter
        // landscaping has one walk-through at the real entrance crossing.
        for id in 0..floor.solid.len() {
            let p = floor.point(id);
            let gate = (p.y - floor.entry).abs() < 1.54;
            let sidewalk = (p.x + half.x + 1.32).abs() <= 0.59;
            floor.solid[id] = if p.x < -half.x + PAD {
                !sidewalk && !(gate && p.x > -half.x - 1.8)
            } else {
                p.y.abs() > half.y - PAD || p.x > half.x - PAD
            };
        }
        for ((x, y), tile) in grid.iter_tiles() {
            let p = center(x, y);
            let r = match tile.content {
                ChargerPad => {
                    let pose = equipment::mounting(scene, site, (x, y));
                    // Leave the aisle in front of the controls accessible.
                    floor.block(p, Vec2::splat(0.70));
                    if floor.quarry {
                        // The rear pair of guards and the twin gantry
                        // uprights remain in place even with the unit sold.
                        floor.block(p - Vec2::X * 1.49, vec2(0.841, 2.049));
                    }
                    let covered = grid.canopy_at_charger_pad(x, y).is_some();
                    for side in [-1., 1.] {
                        floor.block(
                            pose.transform_point(vec3(bay::POST.x * side, 0., bay::POST.y))
                                .xz(),
                            Vec2::splat(0.45),
                        );
                        if covered {
                            // Round out to the next cell so a smoothed route
                            // cannot graze the column foot or its downpipe.
                            let post = vec3(bay::PV_POST.x * side, 0., bay::PV_POST.y);
                            floor.block(
                                pose.transform_point(post).xz(),
                                Vec2::splat(bay::PV_FOOT + PAD + STEP * 0.5),
                            );
                        }
                    }
                    if grid.charger_bay_for_pad(x, y).is_some_and(|(i, j)| {
                        matches!(grid.get_content(i, j), ParkingBayNorth | ParkingBaySouth)
                    }) {
                        let z = pose.transform_point(Vec3::Z * (bay::PITCH - bay::STOP));
                        floor.block(z.xz(), vec2(bay::HALF_SPAN + 0.27, 0.38));
                    }
                    floor.pads.push(pose);
                    continue;
                }
                Grass | Empty | Dock | BoatSlip | CamperBay | QuarryBay | ParkingBayNorth
                | ParkingBaySouth => {
                    continue;
                }
                t if t.is_driveable() => continue,
                StreetTree | LightPole | CanopyColumn | Bollard | GaragePillar | BoosterPad => 0.98,
                PumpIsland | GasStationSign | Planter | WheelStop => 1.6,
                _ => bay::PITCH * 0.5 + PAD,
            };
            floor.block(p, Vec2::splat(r));
        }
        if floor.quarry {
            // Walk out to the visitor stripe in front of Fleet Service.
            // Keep the operator out of the dig face and crusher traffic.
            for id in 0..floor.solid.len() {
                let p = floor.point(id);
                if p.y < -24.23
                    && p.x > floor.west
                    && !(p.y > -27.46 && (20.32..37.32).contains(&p.x))
                {
                    floor.solid[id] = true;
                }
            }
        }
        if site.archetype == SiteArchetype::Marina {
            // A finger is narrower than the tile it occupies. Only its
            // walking surface, never the fairway or slip, supports a hero.
            let fingers: Vec<_> = grid
                .iter_tiles()
                .filter(|(_, t)| t.content == BoatSlip)
                .map(|((x, y), _)| center(x, y).x - 2.19)
                .collect();
            for i in 0..floor.solid.len() {
                let p = floor.point(i);
                if p.y < -11.67 {
                    floor.solid[i] = p.y < -19.4 || !fingers.iter().any(|x| (x - p.x).abs() < 0.51);
                }
            }
        }
        floor
    }

    pub(in crate::live) fn service_pad(&mut self, at: Transform, width: f32) {
        let side = (at.rotation * Vec3::X).xz().abs();
        let front = (at.rotation * Vec3::Z).xz().abs();
        self.block(
            at.translation.xz(),
            side * (width * 0.5 + PAD) + front * (0.38 + PAD),
        );
    }

    /// Temporary service equipment in the same local X/Z frame as its mesh.
    /// Account for the worker's radius and the distance from a cell's centre
    /// to its edge so a shortcut cannot clip the ends of the folding gates.
    pub(in crate::live) fn barricade(&mut self, at: Transform, half: Vec2) {
        let x = (at.rotation * Vec3::X).xz().abs();
        let z = (at.rotation * Vec3::Z).xz().abs();
        self.block(
            at.translation.xz(),
            x * half.x + z * half.y + Vec2::splat(PAD + STEP * 0.5),
        );
    }

    fn block(&mut self, center: Vec2, half: Vec2) {
        let cell = |p: Vec2| (p - self.origin) / STEP - Vec2::splat(0.5);
        let lo = cell(center - half).ceil().as_ivec2().max(IVec2::ZERO);
        let hi = cell(center + half)
            .floor()
            .as_ivec2()
            .min(self.size - IVec2::ONE);
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                self.solid[(y * self.size.x + x) as usize] = true;
            }
        }
    }

    pub fn traffic(
        &mut self,
        poses: &traffic::Poses,
        drivers: &Query<&Driver>,
        handling: &crate::live::handling::Handling,
    ) {
        for (id, pose) in &poses.body {
            let Ok(driver) = drivers.get(*id) else {
                continue;
            };
            self.vehicle(driver.vehicle_type, pose);
        }
        for person in handling.waiting_drivers() {
            self.customer(person);
        }
    }

    pub(super) fn customer(&mut self, at: Vec2) {
        self.block(at, Vec2::splat(0.51));
    }

    pub(super) fn vehicle(&mut self, kind: VehicleType, pose: &Transform) {
        // The pier mask already excludes the full berthing envelope.
        if kind == VehicleType::Speedboat {
            return;
        }
        let (front, back, width) = traffic::bounds(kind);
        let along = (pose.rotation * Vec3::Z).xz();
        let half = along.abs() * ((back - front) * 0.5) + along.perp().abs() * (width * 0.5);
        self.block(
            pose.translation.xz() + along * (0.5 * (front + back)),
            half + Vec2::splat(PAD),
        );
    }

    pub fn height(&self, at: Vec2) -> f32 {
        if self.quarry && (16.1..39.91).contains(&at.x) && at.y < -25.15 {
            return 0.083 * ((-at.y - 25.15) / 0.912).clamp(0., 1.);
        }
        if !self.quarry && at.x < self.west && (at.y - self.entry).abs() > 1.9 {
            return PAVEMENT;
        }
        for b in &self.pads {
            let p = b.rotation.inverse() * (vec3(at.x, 0., at.y) - b.translation);
            if p.xz().abs().cmplt(bay::SLAB).all() {
                return bay::DECK;
            }
        }
        0.
    }

    fn cell(&self, p: Vec2) -> IVec2 {
        ((p - self.origin) / STEP).floor().as_ivec2()
    }
    fn point(&self, i: usize) -> Vec2 {
        let n = self.size.x as usize;
        self.origin + (vec2((i % n) as f32, (i / n) as f32) + 0.5) * STEP
    }
    fn id(&self, xy: IVec2) -> Option<usize> {
        if xy.cmplt(IVec2::ZERO).any() || xy.cmpge(self.size).any() {
            return None;
        }
        let i = (xy.y * self.size.x + xy.x) as usize;
        (!self.solid[i]).then_some(i)
    }

    pub fn clear(&self, a: Vec2, b: Vec2) -> bool {
        let n = (a.distance(b) / (STEP * 0.32)).ceil().max(1.) as usize;
        (1..=n).all(|i| self.id(self.cell(a.lerp(b, i as f32 / n as f32))).is_some())
    }

    /// Resolve a stride in small increments, sliding along the walkable
    /// side of an obstruction. Do not cut diagonally between two obstacles.
    pub(super) fn slide(&self, start: Vec2, delta: Vec2) -> Vec2 {
        let steps = (delta.length() / (STEP * 0.3)).ceil().max(1.) as usize;
        let step = delta / steps as f32;
        let mut p = start;
        let free = |v| self.id(self.cell(v)).is_some();
        for _ in 0..steps {
            let x = p + Vec2::X * step.x;
            let z = p + Vec2::Y * step.y;
            let along_x = free(x);
            let along_z = free(z);
            if free(p + step) && (along_x || along_z) {
                p += step;
            } else if along_x && (!along_z || step.x.abs() > step.y.abs()) {
                p = x;
            } else if along_z {
                p = z;
            } else {
                break;
            }
        }
        p
    }

    fn nearest(&self, p: Vec2) -> Option<usize> {
        let xy = self.cell(p);
        (-2..=2)
            .flat_map(|i| (-2..=2).map(move |j| xy + ivec2(i, j)))
            .filter_map(|k| self.id(k))
            .min_by(|&a, &b| {
                self.point(a)
                    .distance_squared(p)
                    .total_cmp(&self.point(b).distance_squared(p))
            })
    }

    // Return the string-pulled corners in reverse order for cheap pop().
    pub fn path(&self, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        let start = self.nearest(from)?;
        let goal = self.id(self.cell(to))?;
        if self.clear(from, to) {
            return Some(vec![to]);
        }
        let mut cost = vec![u32::MAX; self.solid.len()];
        let mut parent = vec![0; self.solid.len()];
        let mut open = BinaryHeap::new();
        let dest = self.cell(to);
        cost[start] = 0;
        open.push(Reverse((0, 0, start)));
        while let Some(Reverse((_, distance, at))) = open.pop() {
            if distance != cost[at] {
                continue;
            }
            if at == goal {
                let mut corners = vec![to];
                let mut i = at;
                // Reconstruct backwards, but sample each shortcut in the
                // direction the operator will walk. At a column corner the
                // opposite lerp can round onto the other side of a cell.
                while i != start {
                    let prev = parent[i];
                    if !self.clear(self.point(prev), *corners.last().unwrap()) {
                        corners.push(self.point(i));
                    }
                    i = prev;
                }
                if !self.clear(from, *corners.last().unwrap()) {
                    corners.push(self.point(start));
                }
                return Some(corners);
            }
            let p = self.cell(self.point(at));
            for delta in [
                IVec2::X,
                IVec2::Y,
                IVec2::NEG_X,
                IVec2::NEG_Y,
                ivec2(1, 1),
                ivec2(1, -1),
                ivec2(-1, 1),
                ivec2(-1, -1),
            ] {
                let next = p + delta;
                let Some(i) = self.id(next) else { continue };
                let diagonal = delta.x != 0 && delta.y != 0;
                if diagonal
                    && (self.id(ivec2(next.x, p.y)).is_none()
                        || self.id(ivec2(p.x, next.y)).is_none())
                {
                    continue;
                }
                let d = distance + if diagonal { 14 } else { 10 };
                if d < cost[i] {
                    cost[i] = d;
                    parent[i] = at;
                    let left = (next - dest).abs();
                    let estimate = (10 * left.max_element() + 4 * left.min_element()) as u32;
                    open.push(Reverse((d + estimate, d, i)));
                }
            }
        }
        None
    }
}
