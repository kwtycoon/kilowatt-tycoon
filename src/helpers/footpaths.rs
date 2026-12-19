//! A pedestrian can pass between a bumper and a bollard. The vehicle graph
//! uses entire four-metre squares, so resolve those gaps on a finer grid.
//! Routes are only built on an order, a layout change or a blocked step.

use super::SiteProjection;
use crate::{
    components::VehicleType,
    resources::{SiteArchetype, SiteGrid, SiteState, TileContent},
};
use bevy::prelude::*;
use std::{cmp::Reverse, collections::BinaryHeap};

pub const WALK_SPEED: f32 = 1.86;
pub const MEETING_POINT: f32 = 11.1;
pub const PAVEMENT: f32 = 0.13;
pub const RECESS: f32 = 2.28;
pub const LAWN_TOP: f32 = 0.049;

/// Offsets from a sidewalk tile's centre, shared by the street mesh and
/// pedestrian routes on both the campaign map and imported street blocks.
pub mod curb {
    use bevy::prelude::*;

    pub const TOP: f32 = 0.1185;
    pub const PLANTER_X: f32 = 0.37;
    pub const LAMP: Vec2 = vec2(1.26, -1.45);
    pub const POST: Vec2 = vec2(1.36, 1.61);

    pub fn road_side(column: i32) -> f32 {
        if column % 8 == 5 { 1. } else { -1. }
    }
}

pub mod bay {
    use bevy::prelude::*;
    pub const PITCH: f32 = crate::helpers::SiteProjection::TILE_METERS;
    pub use crate::helpers::parking::HALF_WIDTH;
    pub const DECK: f32 = 0.055;
    pub const SLAB: Vec2 = vec2(1.6225, 0.879);
    pub const POST: Vec2 = vec2(1.24, -0.076);
    /// Outboard PV columns, measured from the cabinet in the same frame as the bollards.
    pub const PV_POST: Vec2 = vec2(1.657, -0.14);
    pub const PV_FOOT: f32 = 0.225;
    pub const STOP: f32 = 1.448;
    pub const HALF_SPAN: f32 = 1.148;
}

pub fn projection(grid: &SiteGrid) -> SiteProjection {
    SiteProjection {
        center: SiteGrid::footprint_center(0, 0, grid.width, grid.height),
    }
}

/// Keep the active holster, the customer's route and the camera on the
/// same side of the cabinet. The operator watches from the other corner.
pub fn guard_post(lead: f32) -> Vec3 {
    vec3(-1.04 * lead, 0., 0.635)
}

pub fn passenger_bounds(kind: VehicleType) -> Option<(f32, f32, f32)> {
    use VehicleType::*;
    Some(match kind {
        Compact => (-1.77, 1.75, 1.75),
        Sedan => (-1.84, 1.95, 1.71),
        Suv => (-1.86, 1.93, 1.79),
        Crossover => (-1.82, 1.93, 1.71),
        _ => return None,
    })
}

pub fn mounting(projection: &SiteProjection, grid: &SiteGrid, (x, y): (i32, i32)) -> Transform {
    let base = projection.scene(SiteGrid::grid_to_world(x, y), bay::DECK);
    let rotation = grid
        .get_tile(x, y)
        .and_then(|t| t.linked_parking_bay)
        .or_else(|| grid.charger_bay_for_pad(x, y))
        .map_or(0., |(i, j)| ((i - x) as f32).atan2((y - j) as f32));
    Transform::from_translation(base).with_rotation(Quat::from_rotation_y(rotation))
}

pub fn fleet_gate(grid: &SiteGrid) -> i32 {
    grid.entry_pos.1 - (MEETING_POINT / bay::PITCH - 0.5).round() as i32
}
pub fn setback(grid: &SiteGrid, i: i32, j: i32, dy: i32) -> f32 {
    use TileContent::*;
    let facing = if dy > 0 {
        ParkingBaySouth
    } else {
        ParkingBayNorth
    };
    let next = grid.get_content(i, j + dy);
    if next == facing
        || (next == Lot
            && [-1, 1]
                .iter()
                .any(|dx| grid.get_content(i + dx, j + dy) == facing))
    {
        RECESS
    } else {
        0.
    }
}

/// Offset in scene Z and depth of the turf. The ends recessed behind a
/// parking bay are asphalt at road height, even on a buildable tile.
pub fn lawn_span(grid: &SiteGrid, i: i32, j: i32) -> (f32, f32) {
    let north = setback(grid, i, j, 1);
    let south = setback(grid, i, j, -1);
    ((north - south) * 0.5, bay::PITCH - north - south)
}

const STEP: f32 = bay::PITCH / 10.;
const PAD: f32 = 0.31;
pub const RESPONSE_RUN: f32 = 4.2;

/// Respond at a run, easing into a short walking step at the tool position.
/// Measured along the route so an obstacle beside the goal can't slow the
/// entire approach. The rig's foot phase advances by metres travelled.
pub fn service_speed(metres_left: f32) -> f32 {
    let t = ((metres_left - 0.38) / 1.12).clamp(0., 1.);
    WALK_SPEED + (RESPONSE_RUN - WALK_SPEED) * t * t * (3. - 2. * t)
}

pub fn length(from: Vec2, path: &[Vec2]) -> f32 {
    std::iter::once(from)
        .chain(path.iter().rev().copied())
        .zip(path.iter().rev().copied())
        .map(|(a, b)| a.distance(b))
        .sum()
}

/// Spend the frame's travel distance, including any remaining after a turn.
pub fn step(current: Vec2, route: &mut Vec<Vec2>, mut budget: f32) -> Vec2 {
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    Level,
    Lawn,
    Paving,
    Blocked,
}

#[derive(Clone)]
pub struct Footpaths {
    origin: Vec2,
    size: IVec2,
    surface: Vec<Surface>,
    pads: Vec<Transform>,
    west: f32,
    entry: f32,
    quarry: bool,
}

impl Footpaths {
    pub fn new(site: &SiteState, projection: SiteProjection, locker: Vec2) -> Self {
        use TileContent::*;
        let grid = &site.grid;
        let size = ivec2((grid.width + 1) * 10, grid.height * 10 + 26);
        let half = vec2(grid.width as f32, grid.height as f32) * 2.;
        let position = |x, y| projection.scene(SiteGrid::grid_to_world(x, y), 0.);
        let center = |x, y| position(x, y).xz();
        let mut floor = Self {
            origin: -half - Vec2::X * 4.,
            size,
            surface: vec![Surface::Level; (size.x * size.y) as usize],
            pads: Vec::new(),
            west: -half.x,
            entry: center(0, grid.entry_pos.1).y,
            quarry: site.archetype == SiteArchetype::Dirtworks,
        };
        // The western sidewalk abuts the lot. Let feet cross a clear verge
        // directly, without routing all the way back to the driveway.
        let open_edge = |z: f32| {
            if z.abs() > half.y - PAD {
                return false;
            }
            let row = ((half.y - z) / bay::PITCH).floor() as i32;
            let Some(tile) = grid.get_tile(0, row) else {
                return false;
            };
            match tile.content {
                Grass | Empty if !tile.is_locked => {
                    site.archetype != SiteArchetype::FleetDepot || row == fleet_gate(grid)
                }
                Lot | Concrete | Road | Entry | Exit => true,
                _ => false,
            }
        };
        for id in 0..floor.surface.len() {
            let p = floor.point(id);
            let closed = if p.x < -half.x + PAD {
                let sidewalk = (p.x + half.x + 1.32).abs() <= 0.59;
                let gate = (p.y - floor.entry).abs() < 1.54;
                !sidewalk && !(p.x > -half.x - 1.8 && (gate || open_edge(p.y)))
            } else {
                p.y.abs() > half.y - PAD || p.x > half.x - PAD
            };
            if closed {
                floor.surface[id] = Surface::Blocked;
            }
        }
        for ((x, y), tile) in grid.iter_tiles() {
            let p = center(x, y);
            let r = match tile.content {
                ChargerPad => {
                    let pose = mounting(&projection, grid, (x, y));
                    // Leave the aisle in front of the controls accessible.
                    floor.block(p, Vec2::splat(0.70));
                    if grid
                        .charger_bay_for_pad(x, y)
                        .is_some_and(|(i, j)| grid.get_content(i, j) == SledBay)
                    {
                        for side in [-1., 1.] {
                            floor.block(p + vec2(-1.36, 1.21 * side), Vec2::splat(0.72));
                        }
                    }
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
                Sidewalk | LightPole | StreetTree if site.archetype == SiteArchetype::Curbside => {
                    // Leave a path on the road side of the café tables.
                    // Both zebra crossings run between pairs of short posts.
                    let side = curb::road_side(x);
                    let half = bay::PITCH * 0.5;
                    floor.paint(p, Vec2::splat(half), Surface::Paving);
                    if grid.get_content(x - side as i32, y) == OfficeBackdrop {
                        floor.block(p - Vec2::X * side * 0.65, vec2(1.35, half));
                    }
                    match tile.content {
                        StreetTree => floor.block(
                            p + Vec2::X * side * curb::PLANTER_X,
                            vec2(0.84, 1.66) + Vec2::splat(PAD),
                        ),
                        LightPole => {
                            floor.block(p + curb::LAMP * vec2(side, 1.), Vec2::splat(0.25 + PAD))
                        }
                        _ if y == 1 || y == grid.entry_pos.1 - 1 => {
                            for dz in [-1., 1.] {
                                floor.block(
                                    p + curb::POST * vec2(side, dz),
                                    Vec2::splat(0.12 + PAD),
                                );
                            }
                        }
                        _ => {}
                    }
                    continue;
                }
                Grass | Empty => {
                    // The quarry shoulder and the resort's packed snow sit
                    // flush with the road. Other maps render a raised verge.
                    if !tile.is_locked
                        && !floor.quarry
                        && site.archetype != SiteArchetype::Frostpeak
                    {
                        let (shift, depth) = lawn_span(grid, x, y);
                        floor.paint(
                            p + Vec2::Y * shift,
                            vec2(bay::PITCH, depth) * 0.5,
                            Surface::Lawn,
                        );
                    }
                    continue;
                }
                Dock | BoatSlip | CamperBay | QuarryBay | SledBay | SnowTrail | ParkingBayNorth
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
            for id in 0..floor.surface.len() {
                let p = floor.point(id);
                if p.y < -24.23
                    && p.x > floor.west
                    && !(p.y > -27.46 && (20.32..37.32).contains(&p.x))
                {
                    floor.surface[id] = Surface::Blocked;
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
            for i in 0..floor.surface.len() {
                let p = floor.point(i);
                if p.y < -11.67 {
                    floor.surface[i] =
                        if p.y >= -19.4 && fingers.iter().any(|x| (x - p.x).abs() < 0.51) {
                            Surface::Level
                        } else {
                            Surface::Blocked
                        };
                }
            }
        }
        // The fixed parts locker faces east. Keep its loading spot open,
        // but route operators around the steel box on the way to the gate.
        floor.block(locker, vec2(0.34, 0.78) + Vec2::splat(PAD));
        floor
    }

    pub fn service_pad(&mut self, at: Transform, width: f32) {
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
    pub fn barricade(&mut self, at: Transform, half: Vec2) {
        let x = (at.rotation * Vec3::X).xz().abs();
        let z = (at.rotation * Vec3::Z).xz().abs();
        self.block(
            at.translation.xz(),
            x * half.x + z * half.y + Vec2::splat(PAD + STEP * 0.5),
        );
    }

    pub fn obstacle(&mut self, point: Vec2, half: Vec2) {
        self.block(point, half + Vec2::splat(PAD));
    }

    fn block(&mut self, center: Vec2, half: Vec2) {
        self.paint(center, half, Surface::Blocked);
    }

    fn paint(&mut self, center: Vec2, half: Vec2, surface: Surface) {
        let cell = |p: Vec2| (p - self.origin) / STEP - Vec2::splat(0.5);
        let lo = cell(center - half).ceil().as_ivec2().max(IVec2::ZERO);
        let hi = cell(center + half)
            .floor()
            .as_ivec2()
            .min(self.size - IVec2::ONE);
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                // Tile iteration is unordered. Painting a surface must never
                // clear the safety margin of an adjacent structure.
                let cell = &mut self.surface[(y * self.size.x + x) as usize];
                if *cell != Surface::Blocked {
                    *cell = surface;
                }
            }
        }
    }

    pub fn customer(&mut self, at: Vec2) {
        self.block(at, Vec2::splat(0.51));
    }

    pub fn vehicle(&mut self, pose: &Transform, (front, back, width): (f32, f32, f32)) {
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
        if !self.quarry && at.x < self.west && (at.y - self.entry + 2.).abs() > 4. {
            return PAVEMENT;
        }
        match self.id(self.cell(at)).map(|i| self.surface[i]) {
            Some(Surface::Lawn) => return LAWN_TOP,
            Some(Surface::Paving) => return curb::TOP,
            _ => {}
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
        (self.surface[i] != Surface::Blocked).then_some(i)
    }

    pub fn clear(&self, a: Vec2, b: Vec2) -> bool {
        let n = (a.distance(b) / (STEP * 0.32)).ceil().max(1.) as usize;
        (1..=n).all(|i| self.id(self.cell(a.lerp(b, i as f32 / n as f32))).is_some())
    }

    /// Resolve a stride in small increments, sliding along the walkable
    /// side of an obstruction. Do not cut diagonally between two obstacles.
    pub fn slide(&self, start: Vec2, delta: Vec2) -> Vec2 {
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

    /// A building can appear where the operator was standing. Pick the
    /// closest free footing connected to the entrance, never a pocket
    /// between buildings. Cardinal neighbours suffice here because a
    /// legal diagonal in path() requires both cardinal steps to be clear.
    fn connected(&self, entrance: Vec2) -> Vec<bool> {
        let mut seen = vec![false; self.surface.len()];
        let Some(start) = self.nearest(entrance) else {
            return seen;
        };
        seen[start] = true;
        let mut frontier = vec![start];
        while let Some(i) = frontier.pop() {
            let p = self.cell(self.point(i));
            for delta in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
                if let Some(other) = self.id(p + delta)
                    && !seen[other]
                {
                    seen[other] = true;
                    frontier.push(other);
                }
            }
        }
        seen
    }

    pub fn step_aside(&self, entrance: Vec2, here: Vec2) -> Option<Vec2> {
        self.connected(entrance)
            .into_iter()
            .enumerate()
            .filter(|(_, reachable)| *reachable)
            .map(|(i, _)| self.point(i))
            .min_by(|a, b| {
                a.distance_squared(here)
                    .total_cmp(&b.distance_squared(here))
            })
    }

    pub fn reachable(&self, entrance: Vec2, point: Vec2) -> bool {
        self.id(self.cell(point))
            .is_some_and(|i| self.connected(entrance)[i])
    }

    // Return the string-pulled corners in reverse order for cheap pop().
    pub fn path(&self, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        let start = self.nearest(from)?;
        let goal = self.id(self.cell(to))?;
        if self.clear(from, to) {
            return Some(vec![to]);
        }
        let mut cost = vec![u32::MAX; self.surface.len()];
        let mut parent = vec![0; self.surface.len()];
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
