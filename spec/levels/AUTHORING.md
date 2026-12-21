# Authoring a map

Each location is one Tiled map in [`assets/maps/`](../../assets/maps). The TMX file is the single source of truth for terrain, zones and the property's settings. Both views and the engine read it: the classic view renders it with `bevy_ecs_tiled`, the 3D view builds terrain from the same grid, and the [map loader](../../crates/kwt-engine/src/grid/map.rs) turns it into a [`SiteGrid`](../../crates/kwt-engine/src/grid.rs) for placement and driving. The [locations guide](README.md) lists the eight maps.

## Open a map

Install [Tiled](https://www.mapeditor.org/), open [kw.tiled-project](../../assets/kw.tiled-project) and choose a map. The tileset is [`kilowatt_tiles.tsx`](../../assets/tilesets/kilowatt_tiles.tsx), with 64 × 64 PNG tiles in `assets/world/tiles/`. Save and restart the game to see a change. Each map has two layers, which must keep these names.

### Map properties

Set these under **Map → Map Properties**:

| Property | Type | Notes |
| --- | --- | --- |
| `archetype` | string | `parking_lot`, `gas_station`, `fleet_depot`, `scooter_hub`, `marina`, `dirtworks`, `frostpeak` or `curbside`. See `parse_archetype` in [tiled_loader.rs](../../src/data/tiled_loader.rs). Required |
| `site_name` | string | Name shown to the player. Required |
| `grid_capacity_kva` | float | Utility connection limit. Default 500 |
| `popularity` | float | Base demand, 0–100. Default 50 |
| `rent_cost` | float | One-time cost. Default 0 |
| `challenge_level` | int | 1–5. Default 1. Also scales hacker odds |
| `description` | string | Site card text |

The climate offset for each location is in [weather.rs](../../crates/kwt-engine/src/weather.rs), not in the map.

### The `tiles` layer

Each tile ID maps to a `TileContent` in `tile_id_to_content` in [map.rs](../../crates/kwt-engine/src/grid/map.rs). An unknown ID becomes grass, with only a warning. Common IDs:

| ID | Content | ID | Content |
| ---: | --- | ---: | --- |
| 0 | Grass, buildable | 7 | Concrete |
| 1 | Road | 36 | Charger pad |
| 2 | Entry | 37 | Transformer pad |
| 3 | Exit | 38 | Solar pad |
| 4 | Lot | 39 | Battery pad |
| 5, 6 | Parking bay, north and south | 41 | Bollard |

`should_tile_be_locked` locks structural tiles, such as road, walls, canopy, bollards and trees, so the player can't sell them. Grass is always buildable. Transformers, batteries and security units take 2 × 2 grass tiles, solar 3 × 2, and amenities 3 × 3 to 5 × 4.

### The `zones` layer

Rectangle objects whose type sets their meaning:

| Type | Meaning |
| --- | --- |
| `entry`, `exit` | Where vehicles enter and leave. Exactly one each |
| `waiting_space` | One tile where a driver queues. Order in Tiled sets priority |
| `parking_area`, `transformer_zone`, `solar_zone`, `battery_zone`, `canopy_zone`, `store_wall` | Recorded as hints. Nothing is placed from them |

Bays, pads and lot surface come from the `tiles` layer, not from zones.

## Coordinates

Tiled counts rows from the top and the game from the bottom: `game_y = map_height - 1 - tiled_y`. Zone objects are in pixels, 64 per tile, and the loader truncates `pixel / 64`.

**Snap entry and exit zones to multiples of 64.** Dragging often gives a position such as `y=1086.32`, which truncates to row 16 instead of 17. If that lands on a tile cars can't drive on, the route to the exit fails and cars vanish in place after 5 seconds instead of driving away.

The loader checks that a road touches the entrance, not that every bay can be reached. See [Maps and driving](../ENGINE.md#maps-and-driving) for lane rules that depend on the road position.

## Test a map

- `cargo v2` and rent the site, or open it from **Explore sites**.
- `cargo v2-check -- placement_guide_matches_the_authored_lots actual_map_anchors_and_docking_space every_bay_clears` for build views and traffic paths.
- `cargo v2-check scooter_alley_clears -- --nocapture` and the [blocked-exit replay](../ARCHITECTURE.md#replaying-a-blocked-exit) for queues and exits.
- `v2/tools/verify-live.sh --logs-only sites` for a rendered tour of every map.

### Screenshot mode

```bash
cargo run --locked --release -- --screenshot
```

This writes a PNG of each map to `target/levels/` with the clock paused. Set `KW_VERIFY_DIR` to choose another parent directory, or add `--3d` for the live renderer.

`KWT_SCENARIO=hcmc_scooters` loads the [HCMC driver schedule and scripted events](../../assets/data/scenarios/hcmc_scooters.scenario.json) instead of the default for content testing.

## Add a location

Search the code for an existing file name, such as `08_canal_street.tmx`, to find every table that lists the maps. They include:

- [ ] The TMX map in `assets/maps/`, with both layers and the map properties.
- [ ] `campaign_locations!` in [site.rs](../../crates/kwt-engine/src/site.rs) and its climate in [weather.rs](../../crates/kwt-engine/src/weather.rs).
- [ ] `SiteArchetype` and `location()` in [multi_site.rs](../../crates/kwt-company/src/resources/multi_site.rs), and `parse_archetype` with its test in [tiled_loader.rs](../../src/data/tiled_loader.rs). The loader then picks the map up from `SiteArchetype::all_variants()`.
- [ ] Per-archetype tables: screenshot names in [screenshot.rs](../../src/systems/screenshot.rs), tab colours in [site_tabs.rs](../../src/ui/site_tabs.rs), travel times in [technician.rs](../../crates/kwt-company/src/resources/technician.rs), passing traffic in [ambient_traffic.rs](../../src/systems/ambient_traffic.rs) and the vehicle mix in [demand.rs](../../crates/kwt-company/src/resources/demand.rs).
- [ ] Tests that list every map with its bay count, such as [northstar_grid.rs](../../src/resources/northstar_grid.rs), [placement.rs](../../src/ui/sidebar/build_panels/placement.rs), [traffic_test.rs](../../src/systems/northstar_movement/traffic_test.rs) and [guides.rs](../../v2/live/terrain/guides.rs).
- [ ] **Explore sites and site handoff:** a record in [layouts.json](../../assets/js/site/layouts.json).
- [ ] **Connected play:** a `Layout` in [layout.rs](../../crates/kwt-engine/src/headless/layout.rs) with its transformer, chargers and traffic. Maps are compiled in and can't be uploaded. Rebuild the host and game together, because the game checks that both have the same map hash.
- [ ] A row in the [locations table](README.md#campaign-maps).

Then run the [small verification loops](../ARCHITECTURE.md#small-verification-loops) and play the new site in both views.
