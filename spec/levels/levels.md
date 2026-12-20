# Campaign maps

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

## Canal Street

[![Canal Street in autumn](../../v2/live/locations/curbside.jpg)](../../assets/maps/08_canal_street.tmx)

Two parallel parking spaces face each way along the street. The posts sit at opposite ends of the bays so that the leads stay on the curb side. Start with one Level 2 post on each side, then build out all four. The [breaker panel](../BREAKER_PANELS.md#property-schedule) has four branch positions, two row feeds at full build and a main. Row numbers follow the installed charger numbers.

- **Campaign** uses the four-bay map above. Rent and equipment belong to your saved company.
- **Explore sites** starts a separate two-post practice shift. [Imported sites](../BROWSER_VIEWER.md#layout-and-equipment) can extend the street to fit more chargers.
- **Café regulars** is a [weekly test scenario](../RETURN_VISITS.md#weekly-challenge) with its own 50 kVA limit and $10,000 budget. Three groups leave each day at 9 AM, 3 PM and 9 PM. Each group grows from two drivers to four over the three days.

## Editing and verification

Open [kw.tiled-project](../../assets/kw.tiled-project) in Tiled. Use the [map loader](../../crates/kwt-engine/src/grid/map.rs) to check how tile IDs and zones translate to the simulation. [SiteArchetype](../../crates/kwt-company/src/resources/multi_site.rs) maps each saved property type to its file. The [Explore catalog](../../assets/js/site/layouts.json) maps each practice layout to the same property type.

Run `cargo v2-check -- placement_guide_matches_the_authored_lots actual_map_anchors_and_docking_space every_bay_clears` for the two build views and traffic paths. Run `v2/tools/verify-live.sh --quick --logs-only sites` for a rendered tour. To check all four Canal Street visits and settlement on their own, run `cargo v2-dev --verify-3d --verify-bays --canal-only`.

## Original level notes

The first four design briefs and overhead screenshots preserve the earlier layouts. Use the maps above for current dimensions and equipment limits.

| Design brief | Overhead screenshot |
| --- | --- |
| [First Street Station](01_first_street.md) | [View lot](level_01_first_street.png) |
| [QuickCharge Express](02_quick_charge_express.md) | [View lot](level_02_quick_charge_express.png) |
| [Central Fleet Plaza](03_central_fleet_plaza.md) | [View lot](level_03_central_fleet_plaza.png) |
| [Scooter Alley](04_scooter_alley.md) | [View lot](level_04_scooter_alley.png) |
