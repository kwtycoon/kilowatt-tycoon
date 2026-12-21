//! Compile the active SiteGrid into batches on placement, sale and site change.
//! Walkability, ownership, footprints and PV coverage remain game data.
use super::{Orbit, Scene, lot, scenery::*};
use bevy::prelude::*;
use bevy_ecs_tiled::prelude::TiledMapAsset;
use kilowatt_tycoon::resources::{BuildState, GameDataAssets, SiteArchetype};
use kilowatt_tycoon::resources::{MultiSiteManager, SiteGrid, SiteId, TileContent::*};
use rand::{Rng, SeedableRng, rngs::StdRng};

mod canopy;
pub(super) use canopy::{CanopyDeck, build as catalog_canopy};
mod forecourt;
pub(super) use forecourt::{LAWN_TOP, lawn_span};
mod frostpeak;
pub(super) use frostpeak::{cornice, racer, shelters, snowbanks, snowpack};
mod surface;
pub(super) use kilowatt_tycoon::helpers::parking::stall_extent;
mod guides;
mod horizon;
mod locations;
mod marina;
pub(super) use marina::label as decal;
mod masts;
use streets::lettering::sign as marina_sign;
mod paving;
mod quarry;
pub(super) use quarry::{aggregate, windrow};
mod sight;
pub(super) use sight::Obstacle;
mod streets;
mod transformers;
mod trees;
mod utilities;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use transformers::Housing;
mod water;
pub(super) const FAR_QUAY: f32 = 8. + water::WIDTH;

/// Reuse the placed equipment at its normal scale, with the footprint
/// centred on the product photographer's turntable instead of a lot cell.
pub(super) fn catalog_block(tile: kilowatt_tycoon::resources::TileContent, kva: f32) -> Block {
    let mut b = Block::default();
    match tile {
        AmenityWifiRestrooms
        | AmenityLoungeSnacks
        | AmenityRestaurant
        | AmenityDriverRestLounge => {
            let (w, h) = tile.structure_size().unwrap().dimensions();
            let corner = vec3(2. - 2. * w as f32, 0., 2. * h as f32 - 2.);
            utilities::amenity(&mut b, corner, tile);
        }
        TransformerPad => utilities::transformer(&mut b, 0., 0., kva),
        BatteryPad => utilities::battery(&mut b, 0., 0.),
        SolarPad => utilities::solar(&mut b, 0., 0.),
        BoosterPad => utilities::booster(&mut b, 0., 0.),
        SecurityPad => utilities::security(&mut b, 0., 0.),
        _ => unreachable!("no catalog equipment at {tile:?}"),
    }
    b
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        transformers::sync.after(super::sync_camera).before(draw),
    );
    water::install(app);
    paving::install(app);
    trees::install(app);
    streets::install(app);
    quarry::install(app);
    frostpeak::install(app);
}

struct District {
    dimensions: (i32, i32, i32, SiteArchetype),
    root: Entity,
    next: DistrictPass,
}

#[derive(Clone, Copy, PartialEq)]
enum DistrictPass {
    Street,
    FarShops,
    NearShops,
    Outskirts,
    Downtown(streets::Downtown),
    Done,
}

#[derive(Default)]
pub(super) struct Cache {
    site: Option<(SiteId, u64, Entity)>,
    district: Option<District>,
    survey: guides::Survey,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    data: Res<GameDataAssets>,
    guide: Res<kilowatt_tycoon::ui::PlacementGuide>,
    build: Res<BuildState>,
    maps: Res<Assets<TiledMapAsset>>,
    mut commands: Commands,
    scene: Res<Scene>,
    camera: Single<(&Transform, &Orbit), With<Camera3d>>,
    mut obstacles: Query<(&sight::Obstacle, &mut Visibility, Has<frostpeak::Roof>)>,
    sites: Res<MultiSiteManager>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cache: Local<Cache>,
    mut rivers: ResMut<Assets<water::Surface>>,
    (pavement, tree_materials): (Res<paving::Paving>, Res<trees::Materials>),
) {
    if cfg!(target_arch = "wasm32") && !scene.active {
        return;
    }
    let site = sites.active_site();
    let (camera, orbit) = *camera;
    for (obstacle, mut visibility, shelter) in &mut obstacles {
        let hidden = obstacle.obscures(camera.translation, orbit.focus)
            || (shelter
                && (orbit.pitch > 0.36
                    || (orbit.distance < 29. && orbit.pitch > 0.19)
                    || build.selected_tool != kilowatt_tycoon::resources::BuildTool::Select));
        visibility.set_if_neq(if hidden {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
    cache.survey.update(
        &scene,
        site,
        build.selected_tool,
        &guide,
        &mut commands,
        &mut meshes,
        &mut materials,
    );
    let redraw = !cache
        .site
        .is_some_and(|(id, rev, _)| site.is_some_and(|s| s.id == id && s.grid.revision == rev));
    if redraw {
        if let Some((_, _, root)) = cache.site.take() {
            commands.entity(root).try_despawn();
        }
    } else if cache
        .district
        .as_ref()
        .is_some_and(|d| d.next == DistrictPass::Done)
    {
        return;
    }
    let Some(site) = site else { return };
    let grid = &site.grid;
    let center = |x, y| scene.map(site.world_offset() + SiteGrid::grid_to_world(x, y));
    let mut b = Block::default();
    let mut rng = StdRng::seed_from_u64(1267);
    let w = grid.width as f32 * 2.;
    let d = grid.height as f32 * 2.;
    let road = center(0, grid.entry_pos.1).z - 2.;
    let curbside = site.archetype == SiteArchetype::Curbside;
    let dimensions = (grid.width, grid.height, grid.entry_pos.1, site.archetype);
    if cache
        .district
        .as_ref()
        .is_none_or(|district| district.dimensions != dimensions)
    {
        if let Some(old) = cache.district.take() {
            commands.entity(old.root).try_despawn();
        }
        let root = commands
            .spawn((Transform::default(), Visibility::default()))
            .id();
        #[cfg(target_arch = "wasm32")]
        if site.archetype == SiteArchetype::Frostpeak {
            commands.entity(root).with_children(|parent| {
                frostpeak::snow_base(parent, &mut meshes, &mut materials);
            });
        }
        cache.district = Some(District {
            dimensions,
            root,
            next: DistrictPass::Street,
        });
    }
    // On WebGL, always give changes to the playable lot priority over the
    // backdrop. A purchase can interrupt the work without restarting it.
    let web = cfg!(target_arch = "wasm32");
    let job = cache.district.as_mut().unwrap();
    loop {
        if web && redraw {
            break;
        }
        use DistrictPass::*;
        job.next = match job.next {
            Done => break,
            Street if site.archetype == SiteArchetype::Frostpeak => {
                commands.entity(job.root).with_children(|parent| {
                    frostpeak::build(parent, &mut meshes, &mut materials, &server, grid, center);
                });
                Done
            }
            Street => {
                let mut district = Block::default();
                let mut lamps = Vec::new();
                let mut trees =
                    streets::layout(&mut district, &mut lamps, w, d, road, site.archetype);
                commands.entity(job.root).with_children(|parent| {
                    // The channel runs out to the same valley as Mill River.
                    let landscape = if curbside {
                        SiteArchetype::GasStation
                    } else {
                        site.archetype
                    };
                    horizon::spawn(parent, &mut meshes, &mut materials, landscape, w, d);
                    if site.archetype == SiteArchetype::Dirtworks {
                        let mut yard = quarry::Yard {
                            parent,
                            meshes: &mut meshes,
                            materials: &mut materials,
                            server: &server,
                        };
                        yard.build(&mut district, &mut trees, &mut lamps, grid, center);
                    }
                    if site.archetype == SiteArchetype::Marina {
                        water::lake(parent, &mut meshes, &mut rivers);
                    } else if curbside || site.archetype == SiteArchetype::GasStation {
                        water::spawn(parent, &mut meshes, &mut rivers, w, d, curbside);
                    }
                    if site.archetype == SiteArchetype::ScooterHub {
                        let mut towers = Block::default();
                        streets::towers(&mut towers, w, d);
                        parent
                            .spawn((
                                Transform::default(),
                                Visibility::Inherited,
                                Obstacle::from_block(&towers),
                            ))
                            .with_children(|row| {
                                bake(towers, row, &mut meshes, &mut materials, &server)
                            });
                    }
                    if curbside {
                        let mut parks = streets::Gardens::default();
                        parks.district(&mut district, w, d);
                        parks.draw(parent, &mut meshes, &mut materials, &server);
                    }
                    pavement.build(&mut district.paving, parent, &mut meshes);
                    bake(district, parent, &mut meshes, &mut materials, &server);
                    trees.spawn(parent, &mut meshes, &tree_materials);
                    if site.archetype != SiteArchetype::Dirtworks {
                        streets::lamps(parent, &lamps, &mut meshes, &mut materials);
                    }
                    for p in lamps {
                        parent.spawn((
                            PointLight {
                                intensity: 416000.,
                                range: 12.3,
                                radius: 0.32,
                                color: lot::color(0xffc58c),
                                ..default()
                            },
                            Transform::from_translation(p),
                        ));
                    }
                });
                FarShops
            }
            FarShops | NearShops => {
                let (side, setback, angle) = if job.next == FarShops {
                    (-1., if curbside { FAR_QUAY + 5.1 } else { 8. }, 0.)
                } else {
                    (1., 20.7, std::f32::consts::PI)
                };
                if !(matches!(
                    site.archetype,
                    SiteArchetype::Marina | SiteArchetype::Dirtworks
                ) || (side < 0. && site.archetype == SiteArchetype::GasStation))
                {
                    commands.entity(job.root).with_children(|parent| {
                        let mut shops = Block::default();
                        let depth = d + setback;
                        let clock = if curbside && side < 0. {
                            streets::canal_bank(&mut shops, w, -depth)
                        } else {
                            streets::frontage(&mut shops, w, -depth, site.archetype, side > 0.)
                        };
                        parent
                            .spawn((
                                Transform::from_rotation(Quat::from_rotation_y(angle)),
                                Visibility::Inherited,
                                Obstacle::new(
                                    vec3(0., 8., side * (depth + 8.)),
                                    (w + 48.) * 2.,
                                    16.,
                                    19.,
                                ),
                            ))
                            .with_children(|row| {
                                clock.spawn(row, &mut meshes, &mut materials);
                                bake(shops, row, &mut meshes, &mut materials, &server)
                            });
                    });
                }
                if job.next == FarShops {
                    NearShops
                } else if site.archetype == SiteArchetype::Dirtworks {
                    Done
                } else {
                    Outskirts
                }
            }
            Outskirts => {
                let mut block = Block::default();
                let ground = streets::outskirts::ground(&mut block, site.archetype, w, d, road);
                commands.entity(job.root).with_children(|parent| {
                    pavement.ground(ground, site.archetype, parent, &mut meshes);
                    bake(block, parent, &mut meshes, &mut materials, &server);
                });
                streets::Downtown::start(site.archetype).map_or(Done, Downtown)
            }
            // One batch per frame on WebGL. Buildings behind the camera
            // can also be culled independently of the opposite skyline.
            Downtown(pass) => {
                let mut block = Block::default();
                let next = pass.build(&mut block, w, d, road);
                commands.entity(job.root).with_children(|parent| {
                    bake(block, parent, &mut meshes, &mut materials, &server);
                });
                next.map_or(Done, Downtown)
            }
        };
        if web {
            break;
        }
    }
    if !redraw {
        return;
    }
    let mut lawn = Batch::default();
    let mut courtyards = streets::Gardens::default();
    let mut berths = Batch::default();
    let mut tileset = Batch::default();
    let mut service_lights = Vec::new();
    // The shore ends one tile inland from the quay edge. The water below
    // the fingers must stay open all the way to the boats' keels.
    let back = if site.archetype == SiteArchetype::Marina {
        -8.
    } else {
        -d
    };
    if !matches!(
        site.archetype,
        SiteArchetype::Dirtworks | SiteArchetype::Frostpeak
    ) {
        b.paving.block(
            [0., -0.11, (d + back) * 0.5],
            [2. * w, 0.22, d - back],
            if curbside { 0xbed1e5 } else { 0xffffff },
        );
    }
    // Fixed artwork has no collision semantics beyond its underlying grass.
    // Read the original tile IDs for the visual layer without changing play.
    let map = data
        .tiled_maps
        .get(&site.archetype)
        .and_then(|m| maps.get(m));
    let tiles = map
        .filter(|_| !curbside)
        .and_then(|m| m.map.layers().find(|l| l.name == "tiles"))
        .and_then(|l| l.as_tile_layer());
    let mut separate = Vec::new();
    let mut trees = streets::Trees::default();
    let mut market = None;
    let mut canopy = None;
    for i in 0..grid.width {
        for j in 0..grid.height {
            let p = center(i, j);
            let (x, z) = (p.x, p.z);
            let t = grid.get_content(i, j);
            if curbside {
                streets::curbside(&mut b, &mut separate, grid, i, j, p);
            }
            let id = tiles
                .as_ref()
                .and_then(|l| l.get_tile(i, grid.height - 1 - j))
                .map(|v| v.id())
                .unwrap_or(u32::MAX);
            if t == Grass
                && let Some(fixed) = locations::fixed(id)
            {
                use locations::Fixed;
                match fixed {
                    Fixed::Bin => locations::bin(sight::separate(&mut separate), x + 2., z - 2.),
                    Fixed::Market => {
                        let at = p + vec3(6., 0., 4.);
                        market = Some(at);
                        b.stone
                            .block([at.x, 0.034, at.z], [15.814, 0.079, 11.914], 0x918573);
                        service_lights
                            .extend([at + vec3(-5.83, 2.97, 0.), at + vec3(0., 3.12, 4.68)]);
                    }
                    Fixed::Gas => canopy = Some(p + vec3(14., 0., 6.)),
                    Fixed::Tent => {
                        locations::tent(sight::separate(&mut separate), x + 2., z + 2.);
                        for side in [-1., 1.] {
                            service_lights.push(vec3(x + 2. + side * 2.12, 2.84, z + 2.));
                        }
                    }
                    Fixed::Cover => locations::cover(&mut b, x, z),
                    Fixed::Part => {}
                }
                continue;
            }
            let waiting = matches!(t, Lot | Concrete) && grid.waiting_spaces.contains(&(i, j));
            if waiting {
                forecourt::waiting_space(&mut b.paint, p);
            } else if site.archetype == SiteArchetype::FleetDepot {
                locations::fleet(&mut b, grid, i, j, p);
            }
            match t {
                SledBay | SnowTrail => {}
                Empty | Grass if site.archetype == SiteArchetype::Frostpeak => {}
                QuarryBay => {} // Permanent striping and gantries belong to the district.
                Empty | Grass | Road | Entry | Exit | LoadingZone
                    if site.archetype == SiteArchetype::Dirtworks => {}
                Empty | Grass if curbside => courtyards.tile(&mut b, grid, i, j, p),
                Empty | Grass => forecourt::verge(&mut b, &mut lawn, grid, i, j, p, site.archetype),
                Road | Entry | Exit => {
                    if j == grid.entry_pos.1 {
                        b.paint
                            .block([x, 0.008, z - 2.], [2.32, 0.012, 0.127], 0xf0be4d);
                    }
                    if t != Road {
                        b.paint
                            .block([x - 0.31, 0.011, z], [1.53, 0.013, 0.17], IVORY);
                        for sign in [-1., 1.] {
                            b.paint.add(
                                Cuboid::default().into(),
                                vec3(x + 0.44, 0.012, z + 0.288 * sign),
                                vec3(1.14, 0.014, 0.169),
                                Quat::from_rotation_y(0.57 * sign),
                                IVORY,
                            );
                        }
                    }
                }
                CamperBay => marina::camper(&mut b, p, i),
                Planter if site.archetype == SiteArchetype::Marina => marina::divider(&mut b, p, i),
                ParkingBayNorth | ParkingBaySouth | ReservedSpot | LoadingZone => {
                    forecourt::stall(&mut b, &mut berths, grid, i, j, p, site.archetype);
                }
                ChargerPad => forecourt::island(&mut b, grid, i, j, p),
                WheelStop => forecourt::wheel_stop(&mut b, p),
                TransformerPad => {} // The housing can burn out without a grid edit.
                BatteryPad => utilities::battery(sight::separate(&mut separate), x + 2., z - 2.),
                SecurityPad => utilities::security(sight::separate(&mut separate), x + 2., z - 2.),
                DumpsterPad => locations::bin(sight::separate(&mut separate), x + 2., z - 2.),
                BoosterPad => utilities::booster(&mut b, x, z),
                Lot if site.archetype == SiteArchetype::ScooterHub => {
                    // Two utility-ready patches within the decorative paving.
                    // Keep every part flush for a rider crossing the patch.
                    locations::paving(&mut tileset, p, 171, false);
                    b.fixtures
                        .block([x, 0.004, z], [1.36, 0.005, 1.36], 0x545a5c);
                    b.fixtures
                        .block([x, 0.007, z], [1.22, 0.004, 1.22], 0x8f8c81);
                    for i in -3..=3 {
                        b.paint.block(
                            [x + i as f32 * 0.144, 0.011, z],
                            [0.056, 0.004, 0.94],
                            0x49494a,
                        );
                    }
                }
                Concrete if site.archetype == SiteArchetype::Frostpeak => {}
                Concrete if site.archetype == SiteArchetype::ScooterHub => {
                    locations::paving(
                        &mut tileset,
                        p,
                        id,
                        waiting || j == grid.entry_pos.1 || j == grid.entry_pos.1 + 1,
                    );
                    if j == grid.entry_pos.1 {
                        b.paint
                            .block([x, 0.009, z - 2.], [2.32, 0.012, 0.127], 0xf0be4d);
                    }
                }
                Planter if matches!(id, 154 | 158 | 162) => locations::produce(&mut b, x, z, id),
                SolarPad => utilities::solar(sight::separate(&mut separate), x + 4., z - 2.),
                OfficeBackdrop if curbside => {}
                StoreWall | Storefront | StoreEntrance | OfficeBackdrop | MallFacade => {
                    let height = if t == OfficeBackdrop { 7.6 } else { 3.9 };
                    b.brick
                        .block([x, height * 0.5, z], [4., height, 4.], 0xd79a74);
                    b.fixtures.block([x, height, z], [4., 0.32, 4.16], STEEL);
                    b.fixtures
                        .block([x, height - 0.39, z + 2.01], [4., 0.54, 0.21], 0xb53429);
                    b.lights
                        .block([x, height - 0.60, z + 2.13], [4., 0.065, 0.04], IVORY);
                    for k in [-1., 0., 1.] {
                        b.windows
                            .block([x + k * 1.24, 1.54, z + 2.02], [1.13, 2.14, 0.08], NAVY);
                    }
                }
                AmenityWifiRestrooms
                | AmenityLoungeSnacks
                | AmenityRestaurant
                | AmenityDriverRestLounge => {
                    utilities::amenity(sight::separate(&mut separate), p, t);
                    let (sx, sz) = t.structure_size().unwrap().dimensions();
                    let front = p + vec3(sx as f32 * 2. - 2., 2.896, 1.519);
                    service_lights.push(front);
                    service_lights.push(front - Vec3::Z * (sz as f32 * 4. - 0.962));
                }
                LightPole if curbside => service_lights.push(streets::lantern(&mut b, i, p)),
                LightPole | GasStationSign => {
                    b.fixtures.post(x, z, 0., 5., 0.1, STEEL);
                    for k in 0..3 {
                        b.lights.block(
                            [x, 4.94 - k as f32 * 0.44, z],
                            [if t == GasStationSign { 2.4 } else { 0.68 }, 0.32, 0.34],
                            IVORY,
                        );
                    }
                }
                CanopyColumn | StreetTree if site.archetype == SiteArchetype::Frostpeak => {}
                CanopyColumn | GaragePillar | Bollard => {
                    b.stone
                        .post(x, z, 0., if t == Bollard { 1. } else { 4. }, 0.26, STONE)
                }
                PumpIsland => {
                    b.stone.block([x, 0.13, z], [3.6, 0.26, 2.1], STONE);
                    b.fixtures.block([x, 1., z], [1.4, 1.85, 0.75], 0xb54132);
                }
                StreetTree | Planter => {
                    trees.plant(p, &mut rng, site.archetype, i as usize);
                }
                _ => {}
            }
            if t.is_driveable()
                && matches!(
                    site.archetype,
                    SiteArchetype::ParkingLot | SiteArchetype::GasStation
                )
            {
                for _ in 0..rng.random_range(0..5) {
                    let pos = p + vec3(
                        rng.random_range(-2.0..2.),
                        0.023,
                        rng.random_range(-2.0..2.),
                    );
                    b.foliage.maple(
                        pos,
                        rng.random_range(0.0..std::f32::consts::TAU),
                        rng.random_range(0.084..0.173),
                        FALL[rng.random_range(0..2)][rng.random_range(1..6)],
                    );
                }
            }
        }
    }
    let root = commands
        .spawn((
            super::lighting::SiteLighting,
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|parent| {
            if site.archetype == SiteArchetype::Frostpeak {
                frostpeak::plough(
                    grid,
                    center,
                    &mut b,
                    parent,
                    &mut meshes,
                    &mut materials,
                    &server,
                );
            }
            canopy::build(grid, center, parent, &mut meshes, &mut materials, &server);
            masts::build(
                grid,
                site.archetype,
                center,
                parent,
                &mut meshes,
                &mut materials,
                &server,
            );
            if curbside {
                courtyards.draw(parent, &mut meshes, &mut materials, &server);
            }
            pavement.build(&mut b.paving, parent, &mut meshes);
            pavement.build(&mut berths, parent, &mut meshes);
            bake(b, parent, &mut meshes, &mut materials, &server);
            trees.spawn(parent, &mut meshes, &tree_materials);
            for feature in separate {
                parent
                    .spawn((
                        Transform::default(),
                        Visibility::Inherited,
                        Obstacle::from_block(&feature),
                    ))
                    .with_children(|root| {
                        bake(feature, root, &mut meshes, &mut materials, &server)
                    });
            }
            for p in service_lights {
                parent.spawn((
                    PointLight {
                        intensity: 254000.,
                        range: 6.6,
                        radius: 0.47,
                        color: lot::color(0xffcb8c),
                        ..default()
                    },
                    Transform::from_translation(p),
                ));
            }
            if tileset.0.is_some() {
                parent.spawn((
                    Mesh3d(meshes.add(tileset.tiled(2.67))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        perceptual_roughness: 0.676,
                        reflectance: 0.265,
                        clearcoat: 0.08,
                        clearcoat_perceptual_roughness: 0.48,
                        ..masonry(&server, "stone")
                    })),
                ));
            }
            pavement.ground(lawn, site.archetype, parent, &mut meshes);
            if let Some(at) = market {
                let mut store = Block::default();
                shop(&mut store, &mut rng);
                let scale = vec3(1.4, 1.22, 1.14);
                let t =
                    Transform::from_translation(at - scale * vec3(16., 0., -7.)).with_scale(scale);
                parent
                    .spawn((
                        t,
                        Visibility::default(),
                        sight::Obstacle::new(at + Vec3::Y * 2.49, 11.86, 4.98, 9.48),
                    ))
                    .with_children(|root| bake(store, root, &mut meshes, &mut materials, &server));
            }
            if let Some(at) = canopy {
                station_canopy(parent, at, &mut meshes, &mut materials, &server);
            }
        })
        .id();
    cache.site = Some((site.id, grid.revision, root));
    #[cfg(target_arch = "wasm32")]
    super::web_assets::lot_built();
}

// The original gas-station image has fuel islands below the fascia. They
// stay scenery and never register as working chargers or solar capacity.
fn station_canopy(
    root: &mut ChildSpawnerCommands,
    p: Vec3,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) {
    let mut b = Block::default();
    let red = 0x9c171e;
    let mut roof = Block::default();
    for sign in [-1., 1.] {
        for side in [-1., 1.] {
            let x = sign * 12.1;
            b.fixtures.post(x, side * 3.35, 0., 5., 0.24, STEEL);
            b.stone.post(x, side * 3.35, 0., 0.72, 0.45, STONE);
            roof.lights
                .block([sign * 6., 4.51, side * 3.2], [8.8, 0.06, 0.15], IVORY);
        }
    }
    for x in [-8.35_f32, 2.95, 6.65] {
        b.stone.block([x, 0.12, 3.6], [2.6, 0.24, 4.65], STONE);
        b.fixtures.block([x, 1.35, 3.6], [1.48, 2.32, 0.89], IVORY);
        b.fixtures.block([x, 2.42, 3.6], [1.56, 0.19, 0.95], red);
        for sign in [-1., 1.] {
            b.fixtures
                .block([x, 0.695, 3.6 + sign * 0.456], [1.355, 0.837, 0.029], red);
            b.fixtures
                .block([x, 1.65, 3.6 + sign * 0.459], [1.259, 0.803, 0.039], STEEL);
            b.windows.block(
                [x, 1.738, 3.6 + sign * 0.483],
                [0.729, 0.253, 0.015],
                0x72aba4,
            );
            for i in -1..=1 {
                b.lights.block(
                    [x + i as f32 * 0.187, 1.427, 3.6 + sign * 0.484],
                    [0.096, 0.051, 0.019],
                    IVORY,
                );
            }
            let mut point = vec3(x + sign * 0.66, 2.28, 3.6);
            for (dx, y) in [
                (1.046, 2.12),
                (1.162, 0.767),
                (1.011, 0.479),
                (0.842, 0.608),
                (0.809, 1.471),
            ] {
                let next = vec3(x + sign * dx, y, 3.6);
                b.fixtures.rod(point, next, 0.041, 0x282733);
                point = next;
            }
            b.fixtures.block(
                [x + sign * 0.827, 1.587, 3.6],
                [0.145, 0.331, 0.216],
                0x315f4d,
            );
        }
        for n in 0..5 {
            b.paint.block(
                [x - 1.664, 0.012, 1.2 + n as f32 * 1.3],
                [0.10, 0.018, 1.15],
                IVORY,
            );
        }
    }
    root.spawn((Transform::from_translation(p), Visibility::default()))
        .with_children(|parent| bake(b, parent, meshes, mats, server));
    roof.walls.block([0., 5.04, 0.], [26.25, 0.90, 9.38], red);
    roof.fixtures
        .block([0., 4.563, 0.], [26.19, 0.081, 9.348], 0xe7dfd2);
    // A painted metal cap with perimeter flashing and raised standing seams.
    for side in [-1., 1.] {
        roof.fixtures
            .block([0., 5.536, side * 4.614], [26.242, 0.084, 0.145], 0x741f1c);
        roof.fixtures
            .block([side * 13.109, 5.536, 0.], [0.134, 0.084, 9.238], 0x741f1c);
    }
    for i in -18..=18 {
        roof.walls.block(
            [i as f32 * 0.707, 5.526, 0.],
            [0.061, 0.078, 9.114],
            0xa92826,
        );
    }
    for z in -6..=6 {
        roof.fixtures.block(
            [0., 4.515, z as f32 * 0.686],
            [26.02, 0.034, 0.019],
            0xa39f96,
        );
    }
    root.spawn((
        Transform::from_translation(p),
        Visibility::default(),
        sight::Obstacle::new(p + Vec3::Y * 5.05, 26.86, 1.095, 9.63),
    ))
    .with_children(|parent| {
        bake(roof, parent, meshes, mats, server);
        let enamel = mats.add(lot::finish(red, 0.25, 0.22));
        let light = mats.add(StandardMaterial {
            emissive: LinearRgba::rgb(5., 3., 1.5),
            ..lot::finish(0xffebcc, 0.38, 0.)
        });
        for (bottom, top, radius, gap, material) in [
            (4.52, 5.57, 0.52, 0., enamel),
            (4.94, 5.006, 0.527, 4.7, light.clone()),
            (5.12, 5.18, 0.527, 4.7, light),
        ] {
            parent.spawn((
                Mesh3d(meshes.add(lot::fascia(
                    12.98,
                    &[(bottom, radius, 0.), (top, radius, 0.)],
                    gap,
                ))),
                MeshMaterial3d(material),
                Transform::from_scale(vec3(1., 1., 2.18)),
            ));
        }
        let sign = meshes.add(Rectangle::new(8.6, 0.74));
        let sign_material = mats.add(StandardMaterial {
            base_color_texture: Some(server.load("kw://v2/art/sign.png")),
            alpha_mode: AlphaMode::Mask(0.5),
            emissive: LinearRgba::rgb(4., 2.8, 1.6),
            ..default()
        });
        for (z, yaw) in [(4.83, 0.), (-4.83, std::f32::consts::PI)] {
            parent.spawn((
                Mesh3d(sign.clone()),
                MeshMaterial3d(sign_material.clone()),
                Transform::from_xyz(0., 5.05, z).with_rotation(Quat::from_rotation_y(yaw)),
            ));
        }
        for x in [-8.35, 2.95, 6.65] {
            parent.spawn((
                PointLight {
                    intensity: 330000.,
                    range: 8.,
                    color: lot::color(0xffcf8f),
                    ..default()
                },
                Transform::from_xyz(x, 4.34, 3.5),
            ));
        }
    });
}
