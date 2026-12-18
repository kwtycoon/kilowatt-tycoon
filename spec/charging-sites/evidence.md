# How many charging positions should a scene handle?

[Back to the eight locations](README.md) · Research snapshot, 17 December 2026

Design the small sites carefully. Roughly seven in ten qualifying station records have only one or two ports. But an eight-position limit would miss whole sites containing nearly three in ten US ports. A **32-position section** is a useful first target for everyday scenes. Keep an expansion path for depots and campuses.

## Count fit

Each cell gives **percentage of records that fit / percentage of all ports in those records**. A 33-port record contributes zero at the 32 limit. This tests whether a scene can hold the whole record by count alone.

| Public inventory | Records | Ports | Up to 2 | Up to 8 | Up to 24 | Up to 32 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Canada | 14,459 | 40,258 | 72.8 / 44.2 | 97.0 / 84.0 | 99.8 / 97.9 | 99.9 / 98.6 |
| US | 85,030 | 268,535 | 75.5 / 41.5 | 94.3 / 71.3 | 99.5 / 93.5 | 99.7 / 95.5 |
| France, consistent subset | 33,081 | 97,174 | 69.6 / 38.9 | 96.7 / 81.5 | 99.7 / 94.4 | 99.8 / 95.4 |

**A record can be smaller than a property.** Combining records with the same trimmed, case-insensitive street address, city and state/province brings 32-position fit down to 99.8% of Canadian address groups / 97.2% of ports and 99.3% / 92.5% in the US. This check can also merge unrelated operators. No cross-country pooling or estimate of private fleet market share.

**Why count cannot select a fleet.** Among records over eight ports, 257 of 436 in Canada and 2,170 of 4,851 in the US were AC-only. Facility type was blank in 83% and 79% of all included records respectively. Even power type and address together cannot establish who uses a site. Start with the operator's purpose if supplied.

**Why AC and street charging matter.** AC-only records made up 80.0% in Canada and 80.9% in the US. The French subset had 17,741 parking, 14,715 street, 517 dedicated rapid station and 108 mixed-label records. The [UK Department for Transport, October 2026, chart 6](https://www.gov.uk/government/statistics/electric-vehicle-charging-infrastructure-statistics-1-october-2026/public-electric-vehicle-charging-infrastructure-statistics-1-july-2026) separately classified 52% of public chargers as destination, 33% on-street, 11% en-route and 4% other. The units differ across these surveys.

## Nordic references

Use these as design tests. They do not imply a common layout across the region.

| Place | Observed feature | Test in Kilowatt Tycoon |
| --- | --- | --- |
| Finland | [Traficom, December 2025, table 6](https://tieto.traficom.fi/files/media/file/Muistio_Tieliikenteen_jakeluinfran_nykytila_2025.pdf#page=13) reports 20,136 public car and van points across 4,276 locations. 15,065 were AC and 4,033 were at least 150 kW. [ABC](https://www.abcasemat.fi/artikkelit/abc-latausasema-on-kaikille-ladattaville-autoille) describes a typical mix of four basic and four fast positions. | Start with a supermarket. Mix Type 2 sockets and DC leads. Keep shoppers when the ninth position appears. |
| Norway | [Byrkjelo](https://kempower.com/news/greenstation-opens-in-norway/) opened with eight simultaneous satellite outputs, each rated up to 150 kW, and battery storage. | Separate the slim units in the foreground from the power equipment. Leave the exact cabinet budget unknown unless supplied. |
| Sweden | [Järna](https://www.circlek.se/laddning/laddnytt/sveriges-storsta-laddstation) has 20 passenger and six heavy positions under cover. | One public hub, two turning paths. A truck should never have to back through the car queue. |
| Denmark | [Aalborg](https://kempower.com/news/nordics-electric-bus-depot-kempower/) uses 124 satellite chargers with 18 power units. [Clever in Galten](https://clever.dk/viden/clever-lynladestationer/) describes 24 simultaneous cars and planters reserving room for 12 additional outlets. | Keep power groups across yard sections. Show planned space without adding installed ports. |
| Iceland | [ON Power](https://www.on.is/en/hradhledsla) serves Ring Road stops. [Hvolsvöllur](https://www.tesla.com/findus/location/supercharger/26511) lists eight chargers and trailer access. | Use the hub with a long lane and a sparse roadside setting. No separate rural card. |

[Helsinki Airport](https://www.finavia.fi/en/airports/helsinki-airport/parking/electric-cars) illustrates why venue labels alone are weak. It has over 300 parking charge points across several areas and a separate eight-point fast station. Use Parking lot for a parking section, Fast charging hub for the quick stop and Fleet depot for an operator-confirmed rental return yard.

## North American and European comparisons

- **Curbside** — [Montréal](https://nouvelles.hydroquebec.com/nouvelles/communiques/montreal/la-ville-de-montreal-et-le-circuit-electrique-facilitent-la-recharge-des-vehicules-electriques-au-centre-ville.html), [New York](https://www.nyc.gov/html/dot/html/motorist/electric-vehicles.shtml) and [Helsinki](https://www.hel.fi/en/urban-environment-and-traffic/move-sustainably) all have municipal street charging.
- **Parking and travel** — [Walmart](https://corporate.walmart.com/news/2026/08/21/walmart-energizes-100th-store-with-ev-fast-charging-in-monument-co) places fast charging at retail. [Revelstoke, BC](https://www.bchydro.com/news/press_centre/news_releases/2026/ev-charging-hub-revelstoke.html) has six units serving twelve vehicles across pull-in and through spaces. [Gentbrugge, Belgium](https://www.fastnedcharging.com/en/stories/welcome-to-fastned-gentbrugge) has 16 car positions on each side of the motorway. Preserve separate access routes.
- **Fleets** — [USPS in Atlanta](https://news.usps.com/2024/01/23/usps-unveils-first-charging-stations-and-electric-delivery-vehicles/) is a sorting and delivery yard. [Toronto's Birchmount Garage](https://www.ttc.ca/news/2023/April/TTC-and-PowerON-unveil-innovative-eBus-charging-system) piloted ten overhead bus pantographs. Shared scenery is possible but overhead contact needs its own movement and connection logic.

## Equipment

- [AFDC definitions](https://afdc.energy.gov/fuels/electricity-stations) and [OCPI Locations](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_locations.asciidoc) distinguish charging positions from connectors. Some legacy feeds expose virtual EVSEs for alternate leads. Only collapse these with a known hardware mapping. [Dual-port AC sharing](https://docs.chargepoint.com/cpdocs-sec/content/2-ac/ct4000/ig/power-sharing.htm) can also limit the total.
- [European Alternative Fuels Observatory](https://alternative-fuels-observatory.ec.europa.eu/general-information/recharging-systems) describes Type 2 and Combo 2. CHAdeMO was listed in 1,773 Canadian and 5,496 US records in this sample. A listed connector does not prove usage.
- [Kempower's distributed systems](https://kempower.com/solution/distributed-charging-systems/) separate conversion and dispensing. [Alfredsson, Sweden](https://investors.kempower.com/releases/kempower-charges-with-mcs-standard-at-the-state-of-the-art-alfredsson-transport-truck-depot-in-sweden/) demonstrated CCS and MCS sharing a power unit. [ChargePoint's fleet example](https://docs.chargepoint.com/cpdocs-sec/content/3-dc/expp/power-hub/intro-ph.htm) can serve 16 vehicles sequentially with only two active at once. The 600 kW arithmetic in the recommendation is illustrative.

## Recalculate

Run `python3 spec/charging-sites/measure.py /path/to/csv-directory` with the following inputs. [The script](measure.py) prints the file hashes, counts and fit thresholds. Live downloads change. Raw data stays outside the repo.

- **CA.csv and US.csv** — [AFDC All Stations API](https://developer.nlr.gov/docs/transportation/alt-fuel-stations-v1/all/) CSV for each country, `fuel_type=ELEC&access=public&status=E`, all records. Sum [numeric Level 1, Level 2 and DC fast ports](https://afdc.energy.gov/data_download/alt_fuel_stations_format) by station ID. Exclude one US record with no numeric ports. Include public listings with access conditions.
- **FR.csv** — [French IRVE national file](https://transport.data.gouv.fr/datasets/base-nationale-des-irve-data-gouv-infrastructures-de-recharge-pour-vehicules-electriques-donnees-statiques?locale=en), [17 December 2026 CSV](https://static.data.gouv.fr/resources/base-nationale-des-irve-data-gouv-infrastructures-de-recharge-pour-vehicules-electriques-donnees-statiques/eb76d20a-8501-400e-b336-d85724de5435/20261217-052907/consolidation-etalab-schema-irve-statique-v-2.3.1-20261217.csv). Of 171,440 raw rows, retain station groups with unrestricted access, usable roaming IDs, unambiguous point ownership and agreement between declared count and distinct point IDs. This favors consistent reporters. French results describe this subset only.

Measure recognition separately on consenting operators' snapshots. Record how often an operator changes the proposed layout, how many supplied ports cannot be placed, and whether active sessions, power groups and vehicle paths survive the handoff. Break results out by region and public vs fleet access.
