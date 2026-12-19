# Explore sites · eight locations for Kilowatt Tycoon

**All eight locations have [campaign maps](../levels/levels.md) and practice shifts.** Four everyday layouts can also grow to fit an imported site. The four specialty locations keep their authored bay limits.

## What goes in the menu

The game shows two rows of four cards. Both rows are visible without unlocking or renting anything.

| Everyday charging | What the operator recognizes | What the player does |
| --- | --- | --- |
| [First Street Station](../../v2/live/locations/first-street.jpg) · Parking lot | Grocery, hotel, workplace, hospital, commuter or apartment parking. A few posts among ordinary spaces, a pedestrian path and a recognizable entrance. | Balance slower charging over a long stay against short shopping visits. |
| [QuickCharge Express](../../v2/live/locations/quickcharge.jpg) · Fast charging hub | Convenience store, urban fast hub, highway services or truck stop. Canopy, queue, power equipment and optional long outside lane. | Keep the line moving when cars and trucks share power. |
| [Central Fleet Plaza](../../v2/live/locations/fleet.jpg) · Fleet depot | Parcel, municipal, rental, transit or freight yard. Gate, numbered rows, loading doors and a departure board. | Prioritize vehicles due out on the next shift. |
| [Canal Street](../../v2/live/locations/curbside.jpg) · Curbside | Residential block, city centre or taxi rank. Parallel spaces, slim posts, pavements and crossing gaps. | Keep a short frontage available through long stays and peak arrivals. |

| Special sites | Existing scene and vehicles | Why keep it distinct |
| --- | --- | --- |
| [Scooter Alley](../../v2/live/locations/scooter.jpg) | Scooters and motorcycles at compact AC docks | Dense rows and rapid turnover |
| [Breakwater Marina](../../v2/live/locations/marina.jpg) | Speedboats at slips and camper vans in through lanes | Water and road approaches share one supply |
| [Dirtworks Depot](../../v2/live/locations/dirtworks.jpg) | Haul trucks, loaders, excavators and dozers | Oversized turning paths and high-power charging |
| [Frostpeak Resort](../../v2/live/locations/frostpeak.jpg) | Cars and snowmobiles at a ski lodge | Separate trail access and winter operations |

**Why a street?** A hotel can use the same parking geometry as a supermarket. Vans can use shorter bays in a bus yard. Curbside needs parallel manoeuvring, a safe side for the lead and an unblocked footpath. On-street charging accounted for [33% of UK public chargers in October 2026](https://www.gov.uk/government/statistics/electric-vehicle-charging-infrastructure-statistics-1-october-2026/public-electric-vehicle-charging-infrastructure-statistics-1-july-2026). [Montréal, New York and Helsinki](evidence.md#north-american-and-european-comparisons) all have local examples.

## One catalog, two ways in

Both entry points use [the layout catalog](../../assets/js/site/layouts.json). Each record supplies a stable ID, a name, a description, the underlying game map, a photo, the practice charger count and whether the grid can grow.

- **From a network** — The existing [link or iframe](../BROWSER_PLUGIN.md) supplies one location. Set `layout` on the snapshot to pin the map. Otherwise the launcher chooses a layout from the location, active vehicle hints and charging inventory. The game starts directly. An operator's own list may contain many locations with the same layout.
- **From the game** — Choose **Full menu → Explore sites** on the web, or **Explore sites** on either the first-time or returning company screen. Click a card or press 1–8 to start a practice shift with example chargers and connected vehicles. Use **Menu → Company menu → Leave shift** to return.
- **Campaign** — Practice suspends the company save, badges and online account. Leaving reloads the company menu. The [station menu](../../v2/live/locations/panel.rs) lets a company rent [Canal Street](../../assets/maps/08_canal_street.tmx) for $8,000. Its campaign map has four parallel bays and a 100 kVA connection. The practice shift starts with two posts.

Both paths use the [same game opening](../../v2/live/preview.rs). After grid sync, the game [resumes the occupied bays](../../v2/live/preview/site/sessions.rs) and controls arrivals, charging, service and departures in real time. Reopening from the host starts a fresh game with a new snapshot.

## Current layout behaviour

[Placement](../../v2/live/preview/site/layout.rs) keeps the original pad coordinates on First Street, QuickCharge and Fleet Plaza. Larger inventories extend the public road and add paired rows. Canal Street has pairs of parallel bays on opposite curbs, with a new block for each additional eight positions. The four specialty layouts reject inventories larger than their authored capacity. An invalid explicit pad leaves a gap. Keep assigned EVSEs in physical order when supplying a layout or pads. Automatic placement sorts by UID.

Run `cargo v2-check explore` for routing, menu and company preservation tests. Run `node --test v2/site-import/tests/*.test.mjs` for snapshots. With the [mock host](../../v2/site-import/README.md) running, use `KWT_GAME_URL=http://127.0.0.1:8795/ node --test v2/tests/explore-3d.mjs` to play all eight samples and open a nine-charger Helsinki link.

## Design targets for further work

### What adapts to the snapshot

**Choose by use, then size by count.** An explicit layout wins. Prefer stable site information over the vehicles present at one instant. Use curbside for street parking, depot for a known fleet base, hub for a travel stop or all-fast public site, and parking lot for mixed or unknown public use. A public truck stop stays public. Pick special sites from evidence such as boat slips or quarry lanes. One visiting camper should not turn a highway stop into a marina.

**Count installed charging positions, including occupied and broken units.** Start from EVSE IDs, excluding removed units and known virtual duplicates. Keep empty spaces available as ordinary parking. With cabinet counts alone, show an estimated layout and let the host specify ports per unit. An active session count cannot supply the site size.

| Preset | Starting example for Explore sites | Growth rule for imported sites |
| --- | --- | --- |
| Parking lot | Finnish market · 4 AC + 4 DC | Light up one or two positions, complete a row of four, mirror across the aisle, then repeat the eight-bay block. |
| Fast charging hub | Norwegian roadside stop · 8 DC satellites | Add two-position islands under a canopy. Leave a single end position for odd counts. Place shared cabinets away from the bays. Add a straight outside lane for trailers or trucks when indicated. |
| Fleet depot | Danish bus yard · 24 plug-in positions | Repeat six-bay rows along the service lane. Change bay length and departure order for vans, buses or freight. Preserve an exit for early departures. |
| Curbside | City block · 2 AC positions | Add single posts or pairs along the sidewalk. Start another block at a crossing or driveway. Keep cables out of the walking route. |

Start with **1–32 positions per visible section** for the four everyday layouts. That accommodates the full count in over 99% of the qualifying Canadian, US and French public station records sampled. Those records hold 95–99% of sampled ports. This measures **count fit only**. For large sites, show linked sections with a shared power budget and the whole site's totals. Keep the special maps at their [authored capacities](../../v2/live/sites_test.rs) initially. Show any unmapped units and why they did not fit. [Method, limitations and real examples](evidence.md)

### Reuse the same scenery and vehicle kit

| Region | Local details | Charging and vehicles |
| --- | --- | --- |
| Canada | Québec storefronts and French signage, highway rest areas, camper access, snow storage where appropriate | J1772 and CCS1 alongside J3400/NACS. Cars, crossovers, pickups, campers and transit buses. |
| US | Cart returns at big-box stores, interstate price pylons, sorting depots and marked fleet rows | Same North American connector families. Pickups, passenger cars, taxis, parcel vans and semis. |
| Nordic Europe | Finnish supermarket cart shelters, Norwegian hillsides, Swedish covered long lanes, Danish depot lighting, Icelandic roadside wind screens | Type 2 AC sockets with driver cables or tethered leads, CCS2 DC. Compacts, crossovers, plug-in hybrids, delivery vans, buses and heavy trucks. |

Treat these as art and traffic defaults. Use the site's actual country and equipment when supplied. Keep season independent, reuse Frostpeak winter assets and allow other European languages, road markings and traffic direction. Use ordinary car bodies for guests, commuters and taxis. Give plug-in hybrids their own inlet and charge limits. **Add one high-roof panel van** with parcel, trade and city liveries before adding another passenger body. The [18 existing vehicle types](../../crates/kwt-engine/src/driver.rs) already cover most other silhouettes. Reserve the farm tractor for agricultural sites.

## Charger choices inside a layout

Reuse the [game's current models](../../crates/kwt-engine/src/grid.rs) for 11.5 kW AC, 50/100/150/350 kW DC and 1 MW MCS. Add configurable AC examples at 7, 11 and 22 kW. Keep imported ratings exact even when the nearest visual model differs. A [site with 180 and 400 kW units](https://www.bchydro.com/news/press_centre/news_releases/2026/ev-charging-hub-revelstoke.html) should still show those ratings.

- **AC wall box or post** — one or two usable ports, possibly on a shared circuit. First priority for Europe is Type 2 and CCS2 support through import, vehicle compatibility, cable handling and inspection. Preserve phase, socket vs tethered format and actual ratings.
- **Integrated DC unit** — distinguish two alternative leads serving one vehicle from two outputs serving two vehicles. Preserve older CHAdeMO equipment when present. Use regional CCS or confirmed MCS for heavy lanes. Power alone cannot identify a connector.
- **Shared DC cabinet with satellites** — the cabinet converts power and slim dispensers reach the vehicles. Give each group one [power rack](../../crates/kwt-engine/src/rack.rs), a list of outputs, a total kW limit and a concurrency rule. Meter the input once. A broken lead affects one position. A failed module reduces the group's capacity.

For example, one 600 kW cabinet feeding eight 150 kW outputs could supply four demanding cars at 150 kW each or eight at 75 kW each under equal sharing, before other limits. A sequential depot can have more plugged vehicles than active outputs. Preserve supplied group membership. When unknown, label the simulation assumption. Do not infer a cabinet from adjacent posts or sum every cable rating. [Equipment references](evidence.md#equipment)

## Remaining work

The first release uses existing charger models. The regional scenery, panel van, Type 2 and CCS2 equipment artwork, dedicated truck lanes, section navigation for very large sites and shared satellite power groups above are follow-up work. Keep the same eight layout IDs when adding them.
