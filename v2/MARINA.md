# Breakwater Marina

A fictional summer stop on Lake Ontario in Kingston, Ontario. Rent it from the station name at the top left before opening for the day. Select **Build** and put a charger on a dock pad and a second one beside an RV lane. Either the pad or the associated slip or stall is a construction target. Start the day and select a visitor to watch a session.

## What happens at the waterfront

A speedboat enters the marked channel, slows to turn, then comes alongside a finger pier. The hull stays in the water. Mooring lines secure it during the visit. The skipper steps over the starboard gunwale onto the finger, walks to the cabinet, brings the lead back and opens the inlet. The station can deliver energy once the connector is seated. The skipper returns the lead before the boat backs clear and turns into the outbound channel.

A high-roof electric camper takes the shore road. The charger is by the driver's side. The camper drives straight through the stall on departure. The two vehicle types can use the same connector families, but they cannot swap places. Their waiting spaces, entrances and exits belong to different routes.

The six slips and six RV lanes share one station meter. A pair of Level 2 units is a low-cost opening. Faster sessions require more capacity. Watch the afternoon demand peak before equipping every pad with a large DC unit. Charging, tariffs, maintenance, contact wear, utility costs and payments use the existing game systems.

## Watch a live connection

Press **F** on the speedboat. The hull follows the same waves as the rendered surface, even alongside the pier. It pitches, rolls and heaves around its buoyancy centre. The insert and release motions follow the moving inlet while the skipper's shoes stay on the dock. The flexible jacket follows the grip, with the other end attached to the fixed charger.

Press **I** while charging to inspect the active lead. **Wave flex** counts additional wear from vertical travel at the strain relief. Rougher weather, a heavier cable and time connected all matter. The spare lead, land vehicles and unplugged equipment accumulate none. Pausing freezes motion and fatigue. The close-up slow motion is corrected for time spent watching.

The wear rates are tuning values for the game. They do not predict a real connector's service life. Normal maintenance and replacement work here just as at a road site.

## Field references

| Observation | In-game choice |
| --- | --- |
| [Voltari in Kingston](https://voltarielectric.com/en-ca/pages/chargers) describes charging a tied-up boat at Confederation Basin. [Aqua superPower at Tahoe City Marina](https://www.aqua-superpower.com/article/tahoe-city-marina-switches-on-the-first-marine-fast-charger-in-the-us) shows another example of waterfront fast charging. | A dock-mounted dispenser serves a vessel in its slip. The boat arrives by water and stays afloat through the entire session. |
| [Arc Sport charging](https://arcboats.com/faq/article/arc-sport-charging) locates the inlet on the starboard side. [Arc’s photo](https://arcboats.com/stories/how-does-charging-an-electric-boat-work) shows the recessed face and hinged cover. [Voltari’s charging port](https://voltarielectric.com/en-ca/blogs/charging/voltaris-charging-wand-charging-port) uses CCS1. | The fictional boat has a recessed starboard inlet with a black bezel, raised lid and status light. The upper section accepts a J1772 AC plug. The full opening takes the two additional DC contacts of a CCS1 plug. |
| [Winnebago’s electric RV prototype](https://www.winnebago.com/all-electric) illustrates a compact camper with a high roof and onboard living space. | A two-tile van with a raised roof, camping fittings and side access uses drive-through lanes. |

The models, location, operating hours, tariffs, charger choices and electrical capacities are gameplay abstractions. The fictional site does not represent a real marina's electrical design or operating procedures.

## Reproduce the checks

- `cargo test --locked --features v2 --test marina_test` exercises the authored [map](../assets/maps/05_breakwater_marina.tmx), charger placement, routing and paid visits.
- `v2/tools/verify-live.sh marina` runs the 3D game from station selection through a boat and a camper session. Captures go in `v2/captures/marina/`.
- `v2/tools/verify-live.sh sites bays` checks the five-station campaign and a separate opening in which every pad serves a customer.
- `v2/tools/record-route.sh marina` renders the visits from the running game at 30 fps.

