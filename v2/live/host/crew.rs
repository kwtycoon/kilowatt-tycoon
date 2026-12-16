//! A service call can end beside an occupied car. Walk on the same dry,
//! obstacle-aware surface as the operator, then report the logical bay to
//! dispatch. No vehicle path, reservation or collision tile changes hands.
use super::{
    orders::{MapCache, Post, stand},
    walk, *,
};
use crate::live::{
    handling::{Handling, Helper},
    traffic,
};
use bevy_northstar::prelude::AgentPos;
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, Driver, Technician, TechnicianMovement, TechnicianPhase},
    helpers::SiteProjection,
    resources::{GameClock, TILE_SIZE},
    systems::{TechnicianWalk, sync_viewed_technician_avatar_system, technician_arrival_detection},
};

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        approach
            .in_set(GameSystemSet::MovementUpdate)
            .after(sync_viewed_technician_avatar_system)
            .before(technician_arrival_detection),
    );
}

// Dispatch has one travelling technician, including across site switches.
#[derive(Default)]
struct Route {
    key: Option<(Entity, Vec2, u64)>,
    corners: Vec<Vec2>,
    next: f32,
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn approach(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<GameClock>,
    build: Res<BuildState>,
    sites: Res<MultiSiteManager>,
    units: Query<&Charger>,
    traffic: Res<traffic::Poses>,
    handling: Res<Handling>,
    mode: Res<ViewMode>,
    drivers: Query<&Driver>,
    mut avatars: Query<(
        Entity,
        &Technician,
        &TechnicianMovement,
        &TechnicianWalk,
        &BelongsToSite,
        &mut Transform,
        &mut AgentPos,
    )>,
    mut map: ResMut<MapCache>,
    mut route: Local<Route>,
) {
    if !build.is_open || clock.is_paused() {
        return;
    }
    let dt = time.delta_secs().min(0.15) * clock.speed.visual_multiplier();
    for (id, tech, movement, dest, belongs, mut pose, mut pos) in &mut avatars {
        let Some(site) = sites.get_site(belongs.site_id) else {
            continue;
        };
        let offset = site.world_offset();
        let scene = Scene {
            active: true,
            site: Some(site.id),
            center: offset + SiteGrid::footprint_center(0, 0, site.grid.width, site.grid.height),
        };
        let from = scene.map(offset + pose.translation.truncate()).xz();
        // Finish opening the hand before the worker turns to leave, even
        // if dispatch has already chained another job onto this visit.
        if handling.rescuer(Helper::Technician(id)).is_some() {
            continue;
        }
        let (x, y) = dest.0;
        let tile = scene.map(offset + SiteGrid::grid_to_world(x, y)).xz();
        let release = units
            .get(tech.target_charger)
            .is_ok_and(|c| c.connectors.jammed)
            && movement.phase == TechnicianPhase::WalkingToCharger;
        let goal = match movement.phase {
            TechnicianPhase::WalkingToCharger if release => {
                let Some(stance) = handling.service_stance(tech.target_charger) else {
                    // The driver is still trying the latch.
                    continue;
                };
                stance.translation.xz()
            }
            TechnicianPhase::WalkingToCharger => units
                .get(tech.target_charger)
                .ok()
                .and_then(|c| stand(&scene, site, c, Post::Work))
                .map_or(tile, |(p, _)| p),
            TechnicianPhase::WalkingToExit => tile,
            _ => continue,
        };
        let key = (id, goal, site.grid.revision);
        route.next -= dt;
        if route.key != Some(key) || route.next <= 0. {
            let mut floor = map.surface(&scene, site).clone();
            if sites.viewed_site_id == Some(site.id) {
                floor.traffic(&traffic, &drivers, &handling);
            }
            route.corners = floor.path(from, goal).unwrap_or_default();
            route.key = Some(key);
            route.next = 0.54;
        }
        if route.corners.is_empty() {
            continue;
        }
        let meters = movement.speed * SiteProjection::TILE_METERS / TILE_SIZE;
        let leaving_inlet = mode
            .follow
            .target
            .and_then(|driver| handling.get(driver)?.rescue)
            .is_some_and(|r| r.helper == Helper::Technician(id) && r.withdrawing());
        let slow = mode.follow.enabled && leaving_inlet;
        let p = walk::step(
            from,
            &mut route.corners,
            if slow { 0.61 * dt } else { meters * dt },
        );
        let local = SiteProjection {
            center: scene.center,
        }
        .world(vec3(p.x, 0., p.y))
            - offset;
        pose.translation.x = local.x;
        pose.translation.y = local.y;
        if route.corners.is_empty() {
            pos.0 = UVec3::new(x as u32, y as u32, 0);
            commands.entity(id).try_remove::<TechnicianWalk>();
            route.key = None;
        }
    }
}
