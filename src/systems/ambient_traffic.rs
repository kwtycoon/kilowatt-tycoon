//! Ambient road traffic system - cars driving by on the public road
//!
//! Uses PNG assets for all vehicle rendering (generated from SVG source files).
//! Ambient vehicles use bevy_northstar for pathfinding but NOT collision avoidance
//! (no Blocking component). They pathfind around static obstacles and parked drivers.

use bevy::prelude::*;
use bevy_northstar::prelude::*;
use rand::Rng;
use rand::prelude::IteratorRandom;

use crate::components::VehicleFootprint;
use crate::components::driver::{DriverMood, MovementPhase, VehicleMovement, VehicleType};
use crate::resources::{
    EnvironmentState, GameClock, ImageAssets, MultiSiteManager, SiteArchetype, SiteGrid, SiteId,
    TrafficLevel,
};
use crate::systems::sprite::{DriverCharacterSprite, VehicleSprite, get_mood_image, vehicle_body};

/// Marker for ambient (non-customer) traffic
#[derive(Component)]
pub struct AmbientVehicle {
    pub vehicle_type: VehicleType,
    pub direction: TrafficDirection,
    pub mood: DriverMood,
    /// Whether this vehicle is "interested" in the station (slows down to look)
    pub is_interested: bool,
    /// Original speed before slowing down
    pub original_speed: f32,
}

#[derive(Debug, Clone, Copy)]
pub enum TrafficDirection {
    LeftToRight,
    RightToLeft,
}

/// Timer for spawning ambient traffic
#[derive(Resource)]
pub struct AmbientTrafficTimer {
    pub timer: Timer,
    site_day: Option<(SiteId, u32)>,
    pending: bool,
    customers: u8,
}

impl Default for AmbientTrafficTimer {
    fn default() -> Self {
        Self {
            timer: Timer::from_seconds(1.2, TimerMode::Repeating),
            site_day: None,
            pending: false,
            customers: 0,
        }
    }
}

impl AmbientTrafficTimer {
    // The approach has a single lane. Under continuous demand two retail
    // drivers get through before a waiting drive-by takes the next gap.
    const RETAIL_TURNS: u8 = 2;

    fn sync(&mut self, site: SiteId, day: u32) {
        if self.site_day != Some((site, day)) || self.timer.is_paused() {
            self.site_day = Some((site, day));
            self.pending = false;
            self.customers = 0;
        }
    }

    fn tick(&mut self, site: SiteId, day: u32, delta: std::time::Duration) -> bool {
        self.sync(site, day);
        if !self.timer.is_paused() {
            // Multiple missed intervals still represent just one vehicle.
            self.pending |= self.timer.tick(delta).just_finished();
        }
        self.pending
    }

    pub(super) fn retail_arrived(&mut self, site: SiteId, day: u32) {
        self.sync(site, day);
        self.customers = self.customers.saturating_add(1);
    }

    pub(super) fn reserve_entry(&self, site: SiteId, day: u32) -> bool {
        self.site_day == Some((site, day))
            && !self.timer.is_paused()
            && self.pending
            && self.customers >= Self::RETAIL_TURNS
    }

    fn drive_by_arrived(&mut self) {
        self.pending = false;
        self.customers = 0;
    }
}

/// Spawn a drive-by vehicle (ambient traffic that drives past the station)
///
/// This helper is used both for random ambient traffic spawning and for
/// scheduled drivers when the station is full.
///
/// Uses bevy_northstar for pathfinding and collision avoidance.
pub fn spawn_drive_by_vehicle(
    commands: &mut Commands,
    root_entity: Entity,
    grid: &SiteGrid,
    image_assets: &ImageAssets,
    images: &Assets<Image>,
    vehicle_type: VehicleType,
    direction: TrafficDirection,
    speed: f32,
    mood: DriverMood,
    site_id: crate::resources::SiteId,
) -> Option<Entity> {
    // This helper follows the public road. Boats enter via the fairway.
    if vehicle_type == VehicleType::Speedboat {
        return None;
    }
    // Determine start and end grid positions based on direction
    let road_y = grid.entry_pos.1;
    let (start_grid_x, end_grid_x) = match direction {
        TrafficDirection::LeftToRight => (grid.entry_pos.0, grid.exit_pos.0),
        TrafficDirection::RightToLeft => (grid.exit_pos.0, grid.entry_pos.0),
    };

    // Spawn at grid edge (not off-grid) for proper pathfinding
    let start_world = SiteGrid::grid_to_world(start_grid_x, road_y);

    // Roll once at spawn. Interested vehicles approach more slowly and
    // decide at the first cell boundary, independently of frame rate.
    let interested =
        matches!(direction, TrafficDirection::LeftToRight) && rand::rng().random_bool(0.2);
    let approach = if interested { 0.65 * speed } else { speed };
    // Simple waypoints - just the start position, pathfinding handles the rest
    let waypoints = vec![start_world];

    let movement = VehicleMovement {
        phase: MovementPhase::Arriving, // Reuse for ambient movement
        waypoints,
        current_waypoint: 0,
        progress: 0.0,
        speed: approach,
        rolling_speed: approach,
        ..default()
    };

    let footprint_len = vehicle_type.footprint_length_tiles();
    let footprint = VehicleFootprint {
        length_tiles: footprint_len,
    };

    let mood_image = get_mood_image(image_assets, mood);

    // bevy_northstar components for pathfinding
    let agent_pos = AgentPos(UVec3::new(start_grid_x as u32, road_y as u32, 0));
    let pathfind = Pathfind::new_2d(end_grid_x as u32, road_y as u32).mode(PathfindMode::AStar);

    // Spawn ambient vehicle entity as child of site root, with visual sprites as nested children
    let mut ambient_entity = Entity::PLACEHOLDER;
    commands.entity(root_entity).with_children(|parent| {
        let mut entity_commands = parent.spawn((
            AmbientVehicle {
                vehicle_type,
                direction,
                mood,
                is_interested: interested,
                original_speed: speed,
            },
            movement,
            footprint,
            agent_pos,
            pathfind,
            // NOTE: No Blocking component - ambient vehicles don't participate in collision avoidance.
            // This prevents them from getting stuck with RerouteFailed (which is only handled for drivers).
            // They still pathfind around static obstacles and parked drivers.
            Transform::from_xyz(start_world.x, start_world.y, 2.5),
            GlobalTransform::default(),
            Visibility::Visible,
            InheritedVisibility::default(),
            crate::components::BelongsToSite::new(site_id),
        ));

        if interested {
            entity_commands.insert(InterestedVehicle);
        }
        // Capture entity ID for use in child sprites
        ambient_entity = entity_commands.id();

        // Spawn visual sprites as children within the same spawn block
        entity_commands.with_children(|vehicle_parent| {
            // Spawn vehicle sprite (scale adjusted for PNG)
            // Z = 2.0 to render above parking lines/decals (Z ~1.3)
            // No rotation on child - parent handles rotation in update_ambient_sprite_positions
            vehicle_parent.spawn((
                vehicle_body(image_assets, images, vehicle_type),
                VehicleSprite {
                    driver_entity: ambient_entity,
                },
                Visibility::Inherited,
                crate::components::BelongsToSite::new(site_id),
            ));

            // Spawn mood icon centered on vehicle
            // Z = 3.0 to render just above vehicle sprite (Z = 2.0)
            vehicle_parent.spawn((
                Sprite::from_image(mood_image.clone()),
                Transform::from_xyz(0.0, 0.0, 3.0).with_scale(Vec3::splat(0.3)),
                DriverCharacterSprite {
                    driver_entity: ambient_entity,
                },
                Visibility::Inherited,
                crate::components::BelongsToSite::new(site_id),
            ));
        });
    });

    info!(
        "Spawned drive-by {:?} ({:?}) at ({:.0}, {:.0}) heading {:?}",
        vehicle_type, mood, start_world.x, start_world.y, direction
    );

    Some(ambient_entity)
}

/// Spawn ambient vehicles on the road at intervals
pub fn spawn_ambient_traffic(
    mut commands: Commands,
    mut timer: ResMut<AmbientTrafficTimer>,
    time: Res<Time>,
    game_clock: Res<GameClock>,
    mut multi_site: ResMut<MultiSiteManager>,
    image_assets: Res<ImageAssets>,
    images: Res<Assets<Image>>,
    environment: Res<EnvironmentState>,
    blocking_map: Res<BlockingMap>,
    entrance: super::driver::RoadTraffic,
) {
    if game_clock.is_paused() {
        return;
    }

    // Don't spawn new ambient traffic during end-of-day wind-down
    if game_clock.day_ending {
        return;
    }

    // Get active site grid or return early
    let viewed_site_id = multi_site.viewed_site_id;
    let Some(site_id) = viewed_site_id else {
        return;
    };
    let Some(site_state) = multi_site.get_site_mut(site_id) else {
        return;
    };

    let traffic = site_state.demand_state.traffic;
    if traffic == TrafficLevel::Off {
        // Release any reserved gap and start a fresh interval on re-enable.
        timer.drive_by_arrived();
        timer.timer.reset();
        return;
    }
    // Scale timer speed based on demand multipliers
    // Higher demand = more traffic on the road
    let demand_multiplier =
        environment.total_demand_multiplier() * site_state.site_upgrades.demand_multiplier();

    // ScooterHub spawns ambient traffic 3x faster to create the HCMC swarm feel
    let archetype_multiplier = match site_state.archetype {
        SiteArchetype::ScooterHub => 3.0,
        _ => 1.0,
    };

    let scaled_delta = time
        .delta()
        .mul_f32(demand_multiplier * archetype_multiplier * traffic.factor());
    if !timer.tick(site_id, game_clock.day, scaled_delta)
        || super::driver::entry_is_blocked(site_state, &blocking_map, &entrance)
    {
        return;
    }

    let mut rng = rand::rng();

    let roll = rng.random_range(0..100);
    let vehicle_type = match site_state.archetype {
        SiteArchetype::Dirtworks if roll < 74 => VehicleType::HaulTruck,
        SiteArchetype::Dirtworks => VehicleType::WheelLoader,
        SiteArchetype::Frostpeak => VehicleType::Suv,
        SiteArchetype::Marina => VehicleType::CamperVan,
        SiteArchetype::ScooterHub => match roll {
            0..74 => VehicleType::Scooter,
            74..97 => VehicleType::Motorcycle,
            97..98 => VehicleType::Compact,
            98..99 => VehicleType::Sedan,
            _ => VehicleType::Crossover,
        },
        SiteArchetype::FleetDepot => match roll {
            0..25 => VehicleType::Semi,
            25..47 => VehicleType::Bus,
            47..65 => VehicleType::Pickup,
            65..75 => VehicleType::Tractor,
            75..80 => VehicleType::Firetruck,
            80..88 => VehicleType::Suv,
            88..93 => VehicleType::Sedan,
            93..97 => VehicleType::Crossover,
            _ => VehicleType::Compact,
        },
        _ => match roll {
            0..12 => VehicleType::Compact,
            12..37 => VehicleType::Sedan,
            37..55 => VehicleType::Crossover,
            55..73 => VehicleType::Suv,
            73..83 => VehicleType::Pickup,
            83..88 => VehicleType::Scooter,
            88..93 => VehicleType::Motorcycle,
            93..95 => VehicleType::Bus,
            95..97 => VehicleType::Semi,
            _ => VehicleType::Tractor,
        },
    };

    // Drive-through traffic shares the entry lane with customers.
    let direction = TrafficDirection::LeftToRight;

    // Random speed variation
    let speed = if vehicle_type.is_quarry() {
        rng.random_range(75.0..103.0)
    } else {
        140.0 + rng.random_range(-20.0..30.0)
    };

    // Random mood for ambient traffic (mostly neutral, occasionally others)
    let mood = match rng.random_range(0..10) {
        0 => DriverMood::Impatient,
        1 => DriverMood::Happy,
        _ => DriverMood::Neutral,
    };

    let Some(root_entity) = site_state.root_entity else {
        warn!(
            "Site {:?} has no root entity, cannot spawn ambient traffic",
            site_state.id
        );
        return;
    };

    let entity = spawn_drive_by_vehicle(
        &mut commands,
        root_entity,
        &site_state.grid,
        &image_assets,
        &images,
        vehicle_type,
        direction,
        speed,
        mood,
        site_state.id,
    );

    if entity.is_some() {
        timer.drive_by_arrived();
    }
}

/// Marker for vehicles that are interested in the station
#[derive(Component)]
pub struct InterestedVehicle;

/// Update ambient vehicle movement
pub fn update_ambient_traffic(
    mut commands: Commands,
    time: Res<Time>,
    game_clock: Res<GameClock>,
    mut query: Query<(Entity, &mut VehicleMovement, &AmbientVehicle)>,
) {
    if game_clock.is_paused() {
        return;
    }

    let dt = time.delta_secs();

    for (entity, mut movement, _ambient) in &mut query {
        if movement.waypoints.len() < 2 {
            commands.entity(entity).try_despawn();
            continue;
        }

        let from = movement.waypoints[0];
        let to = movement.waypoints[1];
        let distance = (to - from).length();

        if distance < 0.1 {
            commands.entity(entity).try_despawn();
            continue;
        }

        // Move along path - use visual speed (half of simulation speed for readability)
        let speed = movement.speed * game_clock.speed.visual_multiplier();
        let progress_delta = (speed * dt) / distance;
        movement.progress += progress_delta;

        // Despawn if reached end
        if movement.progress >= 1.0 {
            commands.entity(entity).try_despawn();
        }
    }
}

/// Update ambient vehicle sprite rotation based on direction.
///
/// NOTE: Position is now handled by northstar_move_vehicles via bevy_northstar pathfinding.
/// This system only sets rotation based on travel direction.
pub fn update_ambient_sprite_positions(
    mut ambient_vehicles: Query<(&AmbientVehicle, &mut Transform)>,
) {
    for (ambient, mut ambient_transform) in &mut ambient_vehicles {
        // Set rotation based on direction (sprites inherit this)
        // Position is handled by northstar_move_vehicles
        let rotation = match ambient.direction {
            TrafficDirection::LeftToRight => -std::f32::consts::FRAC_PI_2,
            TrafficDirection::RightToLeft => std::f32::consts::FRAC_PI_2,
        };
        ambient_transform.rotation = Quat::from_rotation_z(rotation);
    }
}

// NOTE: cleanup_ambient_sprites was removed - cleanup is now handled by
// cleanup_driver_sprites in sprite.rs which checks for both Driver and AmbientVehicle parents.

fn diversion_bay(
    grid: &SiteGrid,
    bays: &[(i32, i32, crate::resources::ChargerPadType)],
    occupied: &[(i32, i32)],
    vehicle: impl Into<crate::components::VehiclePort>,
    rng: &mut impl Rng,
) -> Option<(i32, i32)> {
    let port = vehicle.into();
    let vehicle = port.kind;
    bays.iter()
        .filter(|(x, y, pad)| {
            grid.get_content(*x, *y).accepts_vehicle(vehicle)
                && pad.accepts_port(port)
                && !occupied.contains(&(*x, *y))
        })
        .choose(rng)
        .map(|&(x, y, _)| (x, y))
}

/// Interested traffic gets one chance to turn in, at the first cell
/// after entry. Reuse the source entity, heading and rolling speed. Waiting
/// for the cell boundary keeps the old lane reservation and the new path
/// from disagreeing about which tile the car actually occupies.
pub fn ambient_to_customer_system(
    mut commands: Commands,
    build_state: Res<crate::resources::BuildState>,
    mut multi_site: ResMut<MultiSiteManager>,
    mut query: Query<
        (
            Entity,
            &mut AmbientVehicle,
            &mut VehicleMovement,
            &AgentPos,
            &crate::components::BelongsToSite,
        ),
        (With<InterestedVehicle>, Without<NextPos>),
    >,
    existing_drivers: Query<(
        &crate::components::driver::Driver,
        &crate::components::BelongsToSite,
    )>,
    chargers: Query<
        (
            Entity,
            &crate::components::Charger,
            &crate::components::BelongsToSite,
        ),
        Without<crate::components::Driver>,
    >,
    transformers: Query<&crate::components::power::Transformer>,
    game_clock: Res<GameClock>,
) {
    use crate::components::driver::{Driver, DriverState, PatienceLevel};
    if !build_state.is_open || game_clock.day_ending || game_clock.is_paused() || query.is_empty() {
        return;
    }
    let Some(site) = multi_site.active_site_mut() else {
        return;
    };
    if site.demand_state.traffic == TrafficLevel::Off {
        // Vehicles already on the road finish their route past the lot.
        return;
    }
    let online = !transformers
        .iter()
        .any(|t| t.site_id == site.id && (t.on_fire || t.destroyed));
    let mut rng = rand::rng();
    let charger_bays = site.grid.get_charger_bays();
    let mut occupied_bays: Vec<_> = existing_drivers
        .iter()
        .filter(|(_, belongs)| belongs.site_id == site.id)
        .filter_map(|(d, _)| d.assigned_bay)
        .collect();

    super::driver::reserve_service_bays(site, &chargers, &mut occupied_bays);
    for (entity, mut ambient, mut movement, cell, belongs) in &mut query {
        if belongs.site_id != site.id || !matches!(ambient.direction, TrafficDirection::LeftToRight)
        {
            continue;
        }
        if cell.0.x as i32 <= site.grid.entry_pos.0 {
            continue;
        }
        commands.entity(entity).try_remove::<InterestedVehicle>();
        let port = crate::components::VehiclePort::variant(ambient.vehicle_type, entity.index());
        let bay = online
            .then(|| diversion_bay(&site.grid, &charger_bays, &occupied_bays, port, &mut rng))
            .flatten();
        if online {
            // Count missing hardware separately from an occupied bay.
            let matched = charger_bays.iter().any(|&(x, y, pad)| {
                site.grid.get_content(x, y).accepts_vehicle(port.kind) && pad.accepts_port(port)
            });
            site.demand_state.connectors.record(port, matched);
        }
        let Some((bay_x, bay_y)) = bay else {
            ambient.is_interested = false;
            movement.speed = ambient.original_speed;
            ambient.mood = DriverMood::Impatient;
            continue;
        };
        occupied_bays.push((bay_x, bay_y));
        let driver_id = format!("ambient_{}", entity.index());

        let is_roaming = rng.random::<f32>() < 0.25;
        let driver = Driver {
            id: driver_id.clone(),
            evcc_id: crate::resources::generate_evcc_mac(&mut rng),
            vehicle_name: format!("{:?}", ambient.vehicle_type),
            vehicle_type: ambient.vehicle_type,
            patience_level: PatienceLevel::Medium,
            patience: PatienceLevel::Medium.initial_patience(),
            charge_needed_kwh: crate::resources::demand::charge_needed_for_vehicle(
                &mut rng,
                ambient.vehicle_type,
            ),
            charge_received_kwh: 0.0,
            charge_carry_kwh: 0.0,
            opening_reading: None,
            retail: Default::default(),
            target_charger_id: None,
            assigned_charger: None,
            assigned_bay: Some((bay_x, bay_y)),
            waiting_tile: None,
            state: DriverState::Arriving,
            mood: DriverMood::Neutral,
            is_roaming,
            zero_power_seconds: 0.0,
            just_switched_charger: false,
            inlet: Some(port.inlet),
        };

        movement.phase = MovementPhase::Arriving;
        movement.speed = 110.;
        let pathfind = Pathfind::new_2d(bay_x as u32, bay_y as u32).mode(PathfindMode::AStar);
        commands
            .entity(entity)
            .try_remove::<(AmbientVehicle, Path)>()
            .try_insert((driver, pathfind));

        info!(
            "Ambient vehicle {} diverted to bay ({}, {})",
            driver_id, bay_x, bay_y
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::ChargerPadType;
    use std::time::Duration;

    #[test]
    fn pending_traffic_never_bursts_or_crosses_days_sites_or_pauses() {
        let mut timer = AmbientTrafficTimer::default();
        let id = SiteId(1);
        for _ in 0..5 {
            assert!(timer.tick(id, 1, Duration::from_secs(2)));
        }
        assert!(timer.tick(id, 1, Duration::ZERO));
        timer.drive_by_arrived();
        assert!(!timer.tick(id, 1, Duration::ZERO));
        assert!(timer.tick(id, 1, Duration::from_secs(2)));
        assert!(!timer.tick(id, 2, Duration::ZERO));
        assert!(timer.tick(id, 2, Duration::from_secs(2)));
        assert!(!timer.tick(SiteId(2), 2, Duration::ZERO));
        assert!(timer.tick(id, 2, Duration::from_secs(2)));
        timer.retail_arrived(id, 2);
        timer.retail_arrived(id, 2);
        assert!(timer.reserve_entry(id, 2));
        timer.timer.pause();
        assert!(!timer.reserve_entry(id, 2));
        assert!(!timer.tick(id, 2, Duration::from_secs(2)));
    }

    #[test]
    fn busy_entrance_alternates_two_customers_and_one_drive_by() {
        use crate::components::Driver;
        use crate::resources::{BuildState, GameState, PlayerProfile, SiteState, TileContent};
        let mut app = App::new();
        let id = SiteId(1);
        let mut site = SiteState::new(
            id,
            SiteArchetype::ScooterHub,
            "Busy".into(),
            1000.,
            60.,
            1,
            (16, 12),
        );
        site.root_entity = Some(app.world_mut().spawn_empty().id());
        // Test lane priority with a compatible lead for every possible
        // arrival, including the occasional NACS car at Scooter Alley.
        for (x, kind) in [(4, ChargerPadType::L2), (6, ChargerPadType::DCFC150Mixed)] {
            site.grid
                .set_tile_content(x, 5, TileContent::ParkingBaySouth);
            site.grid.set_tile_content(x, 6, TileContent::Lot);
            site.grid.place_charger(x, 5, kind).unwrap();
        }
        let mut sites = MultiSiteManager::default();
        sites.owned_sites.insert(id, site);
        sites.switch_to_site(id).unwrap();
        app.insert_resource(sites)
            .init_resource::<Time>()
            .init_resource::<GameState>()
            .init_resource::<GameClock>()
            .init_resource::<BuildState>()
            .init_resource::<EnvironmentState>()
            .init_resource::<BlockingMap>()
            .init_resource::<PlayerProfile>()
            .init_resource::<crate::hooks::ChargerIndex>()
            .init_resource::<AmbientTrafficTimer>()
            .init_resource::<Assets<Image>>()
            .init_resource::<ImageAssets>()
            .add_message::<crate::events::DriverArrivedEvent>()
            .add_systems(
                Update,
                (crate::systems::driver_spawn_system, spawn_ambient_traffic).chain(),
            );
        app.world_mut().resource_mut::<BuildState>().is_open = true;
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(2));
        // Even with a drive-by pending and a customer due, Off holds
        // both sources and releases the lane. Re-enabling Low should
        // start from a fresh interval, even with Scooter Alley's 3x rate.
        let set = |app: &mut App, traffic, due| {
            let mut sites = app.world_mut().resource_mut::<MultiSiteManager>();
            let demand = &mut sites.active_site_mut().unwrap().demand_state;
            demand.traffic = traffic;
            demand.time_until_next_spawn = due;
        };
        app.world_mut()
            .resource_mut::<AmbientTrafficTimer>()
            .tick(id, 1, Duration::from_secs(2));
        set(&mut app, TrafficLevel::Off, 0.);
        app.update();
        assert!(!app.world().resource::<AmbientTrafficTimer>().pending);
        set(&mut app, TrafficLevel::Low, f32::MAX);
        app.update();
        let w = app.world_mut();
        assert_eq!(w.query::<&AgentPos>().iter(w).count(), 0);
        set(&mut app, TrafficLevel::High, 0.);
        // Keep demand due on every frame. A new arrival gets one clear gap
        // and then blocks the next two attempts while still at the entrance.
        for turn in 0..12 {
            app.world_mut()
                .resource_mut::<MultiSiteManager>()
                .active_site_mut()
                .unwrap()
                .demand_state
                .time_until_next_spawn = 0.;
            for _ in 0..3 {
                app.update();
            }
            let world = app.world_mut();
            let (entity, retail, ambient) = world
                .query_filtered::<(Entity, Has<Driver>, Has<AmbientVehicle>), With<AgentPos>>()
                .single(world)
                .unwrap();
            assert_eq!((retail, ambient), (turn % 3 != 2, turn % 3 == 2));
            world.despawn(entity);
        }
    }

    #[test]
    fn drive_bys_respect_holds_and_known_outages_but_can_discover_a_hidden_fault() {
        use crate::{
            components::{BelongsToSite, Charger, Driver},
            resources::{BuildState, SiteState, TileContent},
        };
        let id = SiteId(1);
        let mut site = SiteState::new(
            id,
            SiteArchetype::ParkingLot,
            "Work".into(),
            500.,
            1.,
            1,
            (16, 12),
        );
        site.grid
            .set_tile_content(4, 5, TileContent::ParkingBaySouth);
        site.grid.set_tile_content(4, 6, TileContent::Lot);
        site.grid
            .place_charger(4, 5, ChargerPadType::DCFC50)
            .unwrap();
        let entry = site.grid.entry_pos;
        let mut sites = MultiSiteManager::default();
        sites.owned_sites.insert(id, site);
        sites.switch_to_site(id).unwrap();
        let mut app = App::new();
        app.insert_resource(sites)
            .init_resource::<BuildState>()
            .init_resource::<GameClock>()
            .add_systems(Update, ambient_to_customer_system);
        app.world_mut().resource_mut::<BuildState>().is_open = true;
        let unit = app
            .world_mut()
            .spawn((
                Charger {
                    grid_position: Some((4, 6)),
                    ..default()
                },
                BelongsToSite::new(id),
            ))
            .id();
        for (condition, bookable) in [
            ("on site", false),
            ("held", false),
            ("disabled", false),
            ("offline", false),
            ("reported", false),
            ("discovered", false),
            ("hidden", true),
            ("restored", true),
        ] {
            let mut c = app.world_mut().get_mut::<Charger>(unit).unwrap();
            c.connectors.service = condition == "on site";
            c.connectors.after_visit =
                (condition == "held").then_some(crate::components::ServiceHold {
                    head: 0,
                    task: crate::components::ServiceTask::Filter,
                });
            c.is_disabled = condition == "disabled";
            for m in &mut c.rack.modules {
                m.isolated = condition == "offline";
            }
            c.current_fault = matches!(condition, "reported" | "discovered" | "hidden")
                .then_some(crate::components::FaultType::CableDamage);
            c.fault_is_detected = condition == "reported";
            c.fault_discovered = condition == "discovered";
            let e = app
                .world_mut()
                .spawn((
                    InterestedVehicle,
                    AmbientVehicle {
                        vehicle_type: VehicleType::Compact,
                        direction: TrafficDirection::LeftToRight,
                        mood: DriverMood::Neutral,
                        is_interested: true,
                        original_speed: 110.,
                    },
                    VehicleMovement::default(),
                    AgentPos(UVec3::new((entry.0 + 1) as u32, entry.1 as u32, 0)),
                    BelongsToSite::new(id),
                ))
                .id();
            app.update();
            assert_eq!(
                app.world().get::<Driver>(e).and_then(|d| d.assigned_bay),
                bookable.then_some((4, 5)),
                "{condition}"
            );
            app.world_mut().despawn(e);
        }
    }

    #[test]
    fn arriving_camper_never_diverts_into_a_charging_slip() {
        use crate::resources::TileContent;
        let bays = [(2, 3, ChargerPadType::L2), (5, 6, ChargerPadType::L2)];
        let mut grid = SiteGrid::new(10, 10);
        grid.set_tile_content(2, 3, TileContent::BoatSlip);
        grid.set_tile_content(5, 6, TileContent::CamperBay);
        let mut rng = rand::rng();
        let mut divert = |taken: &[(i32, i32)]| {
            diversion_bay(&grid, &bays, taken, VehicleType::CamperVan, &mut rng)
        };
        assert_eq!(divert(&[]), Some((5, 6)));
        assert_eq!(divert(&[(5, 6)]), None);
    }

    #[test]
    fn ambient_diversions_require_a_free_compatible_bay() {
        use crate::resources::TileContent;
        let bays = [(2, 3, ChargerPadType::L2), (5, 6, ChargerPadType::DCFC350)];
        let mut grid = SiteGrid::new(10, 10);
        for (x, y, _) in bays {
            grid.set_tile_content(x, y, TileContent::ParkingBayNorth);
        }
        let mut rng = rand::rng();
        for vehicle in [VehicleType::Bus, VehicleType::Semi, VehicleType::Firetruck] {
            assert_eq!(
                diversion_bay(&grid, &bays, &[], vehicle, &mut rng),
                Some((5, 6))
            );
            assert_eq!(
                diversion_bay(&grid, &bays, &[(5, 6)], vehicle, &mut rng),
                None
            );
        }
        for vehicle in [VehicleType::Scooter, VehicleType::Motorcycle] {
            assert_eq!(
                diversion_bay(&grid, &bays, &[], vehicle, &mut rng),
                Some((2, 3))
            );
            assert_eq!(
                diversion_bay(&grid, &bays, &[(2, 3)], vehicle, &mut rng),
                None
            );
        }
    }
}
