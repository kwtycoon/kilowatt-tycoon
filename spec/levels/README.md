# Locations

The game has eight locations. Each has a campaign map and a practice shift in **Explore sites**. [AUTHORING.md](AUTHORING.md) covers editing the maps.

## Campaign maps

The campaign loads eight [Tiled maps](../../assets/maps) with 102 charging bays. Each file sets the property name, grid limit, rent, entry and exit, equipment areas and bay positions. Start with [First Street](../../v2/README.md#your-first-station) and rent other properties from the station menu. The rent column shows the one-time cost before equipment.

| Property | Grid in tiles | Bays | Supply | Rent | Operating challenge |
| --- | ---: | ---: | ---: | ---: | --- |
| [First Street Station](../../assets/maps/01_first_street.tmx) | 16 × 13 | 8 | 1,500 kVA | Free | Mix local shoppers and longer stays. |
| [QuickCharge Express](../../assets/maps/02_quick_charge_express.tmx) | 16 × 13 | 2 | 500 kVA | $5,000 | Keep the roadside queue short with only two pads. |
| [Central Fleet Plaza](../../assets/maps/03_central_fleet_plaza.tmx) | 30 × 21 | 24 | 3,000 kVA | $35,000 | Schedule buses and trucks around departure times. |
| [Scooter Alley](../../assets/maps/04_scooter_alley.tmx) | 30 × 21 | 36 | 800 kVA | $28,000 | Handle many short charging sessions at once. |
| [Breakwater Marina](../../assets/maps/05_breakwater_marina.tmx) | 24 × 22 | 12 | 1,200 kVA | $26,000 | Share the connection between six boat slips and six RV bays. |
| [Dirtworks Depot](../../assets/maps/06_dirtworks_depot.tmx) | 30 × 21 | 6 | 2,500 kVA | $42,000 | Keep quarry machines moving under a shared power cap. |
| [Frostpeak Resort](../../assets/maps/07_frostpeak_resort.tmx) | 22 × 18 | 10 | 800 kVA | $30,000 | Serve six road bays and four snowmobile lanes. |
| [Canal Street](../../assets/maps/08_canal_street.tmx) | 16 × 14 | 4 | 100 kVA | $8,000 | Place posts along two curbs and keep the lane clear. |

Central Fleet Plaza and Scooter Alley offer [fleet contracts](../GAMEPLAY.md#fleet-contracts). Connected play supports four layouts on First Street and QuickCharge Express (see [EMBEDDING.md](../EMBEDDING.md#campaign-locations-and-installed-layouts)).

## Scooter Alley

Almost all traffic is scooters and motorcycles, which charge only on Level 2. Scooters carry about 4 kWh and take 0.65 to 1 kW, so a charge lasts two to three hours. Motorcycles carry 14 to 19 kWh and take 1.4 to 6.6 kW. Expect long stays and constant queues. Passing traffic is three times as dense as elsewhere.

- **Tariff.** The utility uses a 30-minute demand window, $25/kW and $0.35/kWh on-peak ([`SiteEnergyConfig::scooter_hub`](../../crates/kwt-engine/src/metering/tariff.rs)). Unmanaged peaks are expensive, so batteries in peak-shaving mode pay off.
- **Climate.** The site runs 15 °F hotter than the base forecast, so transformers reach their limits sooner.
- **Driver rest lounge.** A $25,000 amenity that cuts patience loss by 40% and costs $10 an hour to run ([strategy.rs](../../crates/kwt-company/src/resources/strategy.rs)).

## Canal Street

[![Canal Street in autumn](../../v2/live/locations/curbside.jpg)](../../assets/maps/08_canal_street.tmx)

Two parallel parking spaces face each way along the street. The posts sit at opposite ends of the bays so that the leads stay on the curb side. Start with one Level 2 post on each side, then build out all four. The [breaker panel](../BREAKER_PANELS.md#property-schedule) has four branch positions, two row feeds at full build and a main. Row numbers follow the installed charger numbers.

- **Campaign** uses the four-bay map above. Rent and equipment belong to your saved company.
- **Explore sites** starts a separate two-post practice shift. [Imported sites](../../v2/site-import/INTEGRATION.md#pick-the-map) can extend the street to fit more chargers.
- **Café regulars** is a [weekly test scenario](../RETURN_VISITS.md#weekly-challenge) with its own 50 kVA limit and $10,000 budget. Three groups leave each day at 9 AM, 3 PM and 9 PM. Each group grows from two drivers to four over the three days.

## Explore sites

The menu shows two rows of four cards, all available without unlocking or renting anything.

| Everyday charging | What the operator recognizes | What the player does |
| --- | --- | --- |
| [First Street Station](../../v2/live/locations/first-street.jpg) · Parking lot | Grocery, hotel, workplace or apartment parking | Balance long stays against short shopping visits |
| [QuickCharge Express](../../v2/live/locations/quickcharge.jpg) · Fast charging hub | Convenience store, highway services or truck stop | Keep the line moving when cars and trucks share power |
| [Central Fleet Plaza](../../v2/live/locations/fleet.jpg) · Fleet depot | Parcel, municipal, rental, transit or freight yard | Prioritize vehicles due out on the next shift |
| [Canal Street](../../v2/live/locations/curbside.jpg) · Curbside | Residential block, city centre or taxi rank | Keep a short frontage available through long stays |

| Special sites | Scene and vehicles | Why it is distinct |
| --- | --- | --- |
| [Scooter Alley](../../v2/live/locations/scooter.jpg) | Scooters and motorcycles at compact AC docks | Dense rows and rapid turnover |
| [Breakwater Marina](../../v2/live/locations/marina.jpg) | Speedboats at slips and camper vans in through lanes | Water and road approaches share one supply |
| [Dirtworks Depot](../../v2/live/locations/dirtworks.jpg) | Haul trucks, loaders, excavators and dozers | Oversized turning paths and high-power charging |
| [Frostpeak Resort](../../v2/live/locations/frostpeak.jpg) | Cars and snowmobiles at a ski lodge | Separate trail access and winter operations |

Choose **Full menu → Explore sites** on the web, or **Explore sites** on the company screen. Click a card or press 1–8 to start a practice shift with example chargers and connected vehicles. Use **Menu → Company menu → Leave shift** to return. Practice suspends the company save, badges and online account.

### One catalog, two ways in

Both Explore sites and an [imported site](../../v2/site-import/INTEGRATION.md) use [the layout catalog](../../assets/js/site/layouts.json). Each record has a stable ID, a name, a description, the game map, a photo, the practice charger count and whether the grid can grow. An imported snapshot can set `layout` to pin the map. Otherwise the launcher chooses one from the location, vehicle hints and charging inventory.

Both paths use the [same game opening](../../v2/live/preview.rs). After grid sync, the game [resumes the occupied bays](../../v2/live/preview/site/sessions.rs) and runs arrivals, charging, service and departures in real time.

[Placement](../../v2/live/preview/site/layout.rs) keeps the original pad coordinates on First Street, QuickCharge and Fleet Plaza. Larger inventories extend the public road and add paired rows. Canal Street adds a block of parallel bays on opposite curbs for each eight positions. The four specialty layouts reject inventories larger than their authored capacity. An invalid explicit pad leaves a gap. Automatic placement sorts by EVSE UID, so supply pads in physical order.

The four everyday layouts aim for up to 32 positions per section. In December 2026 that held the whole site for over 99% of public station records sampled from the US and Canadian AFDC listings and a consistent subset of the French IRVE file. The data and script are in git history (`spec/charging-sites/`).

## Checks

- `cargo v2-check -- placement_guide_matches_the_authored_lots actual_map_anchors_and_docking_space every_bay_clears` for the two build views and traffic paths.
- `cargo v2-check explore` for routing, the menu and company preservation.
- `v2/tools/verify-live.sh --logs-only sites` for a rendered tour.
- `cargo v2-dev --verify-3d --verify-bays --canal-only` for all four Canal Street visits and settlement.
- With the [mock host](../../v2/site-import/README.md) running, `KWT_GAME_URL=http://127.0.0.1:8795/ node --test v2/tests/explore-3d.mjs` plays all eight samples and opens a nine-charger link.
