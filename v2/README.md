# Kilowatt Tycoon 2

From the repository root, run `cargo v2` on desktop or [`trunk serve`](../README.md#wasm) for the browser. Both launch the main game with its existing `ChargeOpsPlugin`, [3D renderer](live/mod.rs), TMX maps and company ledger. The browser uses WebGL 2 forward rendering and FXAA. Regular `cargo run` and the browser's **Play in 2D** link start the classic game.

Run `cargo v2 --mute` for a silent session or open [the local game without sound](http://127.0.0.1:8080/?mute=1#play). Verification, screenshot and recording runs start without speaker output. Codex launches and WebDriver sessions do the same. The offline mixer can still write game effects into a video.

## Your first station

1. Pick Optimus Ant, Mallard McCharge or Doc Volt Raccoon. **Rotate models** pulls back to show the three full figures. Scroll over a detail to zoom in, drag to turn or reframe the model and right-click to reset. Use the arrow keys or click a card, then press Enter. Keep the suggested name or type a new one. Esc returns to the operator picker.
2. Start the tutorial or skip it. You begin with First Street Station and $1,000,000. Choose **Build → Chargers → Level 2** and click a marked pad. Level 2 can run without a transformer here. For a DC charger, follow the in-game power requirements and place a transformer under **Build → Power**.
3. Press Esc to put down the tool. **Start day** lets drivers in. If the station is missing something, the prompt opens the relevant build tools. You can keep building during service.
4. Click a customer, charger or person to inspect them. Choose **Hero** to send your operator to a spot or charger. Click the operator or press **O** to meet them. Use **G** for a group photo with all three operators, or **F8** to hide the interface for a solo portrait.
5. At closing, review **Overview**, **Income & costs**, **Operations** and **Fleet contracts**. Continue to the next day to change stations. The shared game is an open-ended sandbox.

### Controls

| Control | Action |
| --- | --- |
| WASD, arrow keys or two-finger drag | Pan |
| Wheel or pinch | Zoom |
| Middle drag, Q or E | Orbit, with tilt on middle drag |
| Home or Camera → Fit | Frame the station |
| V or Camera → Charging row | Frame the busiest group of chargers, then cycle through the rows. Preview empty bays before you build |
| C or Camera → Neighborhood | Cycle through three views around the station. C also works in photo mode with the camera free |
| O or Camera → Meet operator | Follow your operator on foot or at work. Press again to return to the previous view |
| H or Hero | Choose a spot to walk to or a charger to guard. With a charger selected, take the action shown beside H. During an attack, follow the intruder and press H to send help. |
| U or Upgrades | Open the four upgrade categories. Choose a card for its effect, price and requirements. |
| G or Group photo | During a visit, bring all three operators together. Press G or Esc to return to your host |
| F or Follow | Follow a customer or release the camera |
| N or Next | Switch customers while following |
| I or Inspect connector | Inspect the selected charger or the lead a followed customer is handling |
| P, Energy or the kVA reading | Toggle power flow and the utility bill |
| [ and ] | Inspect the previous or next local charger |
| Z or Focus | Frame the selected charger |
| M or K | Inspect the selected charger’s meter or cable |
| L or the cash balance | Open the company ledger |
| 1–4 | Select Level 2 or 50, 150 or 350 kW DC |
| 5–7 | Select a 500, 1,000 or 2,500 kVA transformer |
| 8, 9 or 0 | Select ground solar, a photovoltaic canopy or storage |
| X, Backspace or minus | Sell equipment |
| Space | Pause or resume the open day |
| Esc | Cancel a tool, back out of the current panel or pause the game |
| F8 or Camera → Photo mode | Hide the interface. In a solo portrait, C cycles through the face, hands, equipment, shoes and full figure. Click, press Esc or press F8 to return |
| F6 | Toggle the 3D and overhead views during play |
| F2 or Nerds (browser) | Open the [nerd curtain](../README.md#nerd-curtain) to trace a visit across OCPP, OCPI and OpenADR |

The **Menu** pauses the game. Drag or zoom the selected operator just as in the picker. You can also review controls, change audio or units, or start a new game. Restart asks for confirmation and clears the current run. Preferences, account identity and achievements survive the restart.

### Managing a station

- **Build** contains chargers, power equipment and amenities. The catalog shows the equipment you can place on the lot. Changing tabs drops an incompatible tool.
- **Upgrades** groups nine investments by demand and pricing, power, maintenance and security. Open one group and select a card to see what changes. A linked prerequisite shows how to unlock the upgrade.
- **Manage** opens pricing, operations, reports and sites.
- **Pricing** contains prices, power policies and running costs. Advanced Power Management unlocks battery strategy, peak shaving and sellback controls.
- **Operations** lists faults with local ones first. Use **Inspect** or click a warning marker to see output, reliability, health, the current session, prices and earnings. The [inspector](live/inspect.rs) uses the original reboot, technician, cable purchase and refund actions.
- **Reports** shows the current day, recent profit history and company totals. Open the leaderboard here. Click your rating for achievements, the weather to change units or the balance for transactions.
- **Sites** shows bay counts, connections, rent and equipment costs before confirmation. Only the active station takes new drivers. Rent during the day and switch after closing, or rent between days to visit immediately. Each property retains its equipment.
- **Follow** can track a charging customer or an intruder. It waits if the lot is empty. The caption shows the current activity. Zoom and orbit while tracking. Panning releases the camera.

| Station | Charger bays | Service | Neighborhood |
| --- | ---: | --- | --- |
| First Street Station | 8 | Cars and two-wheelers | Brick storefronts, leafy streets and a town centre |
| QuickCharge Express | 2 | Roadside charging | A riverwalk with bridges, docks, a cinema and shops |
| Central Fleet Plaza | 24 | Heavy vehicles and Metro Transit buses | A Phoenix freight yard with a gantry, containers and loading docks |
| Scooter Alley | 36 | Two-wheelers and delivery fleets | Ho Chi Minh City shop houses, sidewalk markets and cafés |
| [Breakwater Marina](MARINA.md) | 12 | Six water slips for speedboats and six pull-through RV pads | Kingston waterfront, finger piers and a marked channel |

Fleet offers appear at qualifying locations at 80 reputation or higher. Review the scheduled vehicles, fixed price, retainer and penalties, then accept or decline for the day. See [fleet contract rules](../spec/FLEET.md).

### Moving and assigning a hero

Choose **Hero** and click the pavement to walk there, or pick a charger to guard it. The dots mark the route. Choose **Watch** on the assignment or press **O** to see the walk, guard shift or repair up close. Press **F8** and then **C** to follow a detail in motion. A group photo with **G** holds the walker in place until you leave the photo. Protection begins when your operator reaches that cabinet and ends when you send them elsewhere. A guard can turn back thieves or charger-targeted hackers. Other chargers and site-wide attacks still need their own defenses.

Press **F** to follow an intruder. Use **Send hero** or press **H** while following to send the operator to that charger. If the hero arrives before the damage occurs, the intruder leaves. An uninterrupted grinder attack can sever the cable and put the charger out of service. Cable theft takes the loose section and plug as well.

Select damaged equipment to see the parts price. **Repair with Ant**, **Repair with Mallard** or **Repair with Doc** authorizes one repair. Payment occurs on completion. A different fault or a higher quote during the walk needs fresh approval. If a technician was dispatched, work runs twice as fast once both arrive at that charger. **Recall** returns the operator to the entrance.

### Connectors and wear

Press **F** to follow a customer. During handling, the whole simulation slows to walking pace. Watch the driver step out or dismount, walk to the cabinet, release the plug, pull out the cable, open the flap and connect. The reel and overhead support respond to the grip. Power starts once the plug is seated. During charging, time returns to the chosen speed. After disconnection the bay stays reserved until the customer stows the lead and gets back in. **Space** freezes the action, including hand position and cable motion.

Press **I** during the visit to inspect that lead. Alternatively, select a dispenser and click **Inspect** or open a worn lead from **Operations**. Facing a dual dispenser, **A** is on the right and **B** on the left. The inspector pauses the game. Close it with **I** or **Esc** to restore the previous speed and camera.

* Select a contact in the model or the list. **Plug** and **Vehicle inlet** show opposite ends of the same connection. Select again to pull back. Drag to turn the part, scroll to zoom, and right-click to reset.
* **Pinout** puts both mating faces side by side. Hover over or select a label, socket or pin to see its counterpart. The wear bars always describe the station's lead, even when examining a vehicle pin.
* At a Level 2 unit the inspector starts with the visitor's inlet, or a round inlet if the bay is empty. Choose **J1772 inlet** or **CCS1 inlet** to compare the same AC cable on both vehicles. When you select one of the two lower DC pins, only the vehicle side lights up. Changing the sample inlet leaves the actual visit and lead untouched.
* **Fit test** shows alignment, insertion, latching and removal. Green rows show which contacts touch. Pause or drag the timeline, then select a contact to see its **Cutaway**. The cutaway shows the last 18 mm of travel. Watch the bevel open the split spring, then compare the overlap and spring travel on different contacts or leads at the same point in the stroke. Inspection never adds cycles or energy.
* To inspect an unused position, select it in **Pinout**, then choose **Cutaway**. At a CCS1 dispenser the AC pin enters an empty plastic well. The readout gives the distance to its closed end. On a J1772 cable paired with a CCS1 inlet, selecting either DC pin isolates the vehicle pin. There is no corresponding cable part to animate.
* **Wear test** runs an isolated sample of the same charger type, rating, tier and maintenance level. Drag **Test cycles** to compare a fresh lead and a worn one. The sample delivers 12 kWh per AC cycle or 40 kWh per DC cycle at the available power after wear, without other grid loads. **End test** or **Esc** returns to the installed lead. The sample cannot be purchased and never changes the station's condition, energy or cash.

#### Reading the pinout

Look straight into each mating face with the latch at the top. The handle's plastic nose fits inside the vehicle inlet. The metal contacts mate the other way around. The car's [male pins enter female sockets on the cable](https://www.farnell.com/datasheets/2787446.pdf#page=22). Turning the handle around to face you reverses left and right.

| Left to right | [Vehicle inlet](https://www.phoenixcontact.com/en-gb/products/vehicle-charging-inlet-charx-t1hbi12-1ac80dc250-20m1-1162163?type=pdf#page=8) | [J1772 AC handle](https://www.phoenixcontact.com/gb/products/1488548/pdf#page=5) | [CCS1 DC handle](https://www.phoenixcontact.com/en-us/products/dc-charging-cable-charx-t1c-dc125-250fasbk011-1432352?type=pdf#page=6) |
| --- | --- | --- | --- |
| Top pair | L2/N, L1 | L1, L2/N | Two empty clearance wells |
| Signal pair | CP, CS | CS, CP | CS, CP |
| Lower centre of round insert | PE | PE | PE |
| DC pair | DC−, DC+ on the combo inlet | Absent | DC+, DC− |

PE is protective earth and CP is the control pilot. [IEC 62196-3, Table 302](https://cdn.standards.iteh.ai/sist-preview/100328/a2a7173f588046bdad7086b7b7739e24/IEC-62196-3-2022.pdf#page=12) lists PP (proximity detection) and CS (connection switch) as alternatives for the same position. The game uses [Phoenix Contact's Type 1 marking CS](https://www.phoenixcontact.com/en-fr/industries/e-mobility/principles-of-e-mobility-charging-technology). Pressing the latch changes the proximity signal.

In the game, two-wheelers have the round J1772 inlet. A J1772 handle also fits the round upper half of a car's combo inlet, leaving the lower DC pins exposed. On the CCS1 handle the upper AC wells allow the car's AC pins to enter without making electrical contact. Only the five sockets with terminals accrue wear.

Protective earth touches first and separates last. The control pilot touches last and separates first. This follows the [J1772 contact sequence](https://www.nyserda.ny.gov/-/media/Project/Nyserda/Files/Programs/ChargeNY/Workshop-Materials/EVSE-Considerations.pdf#page=4) and the [DC sequence in IEC 62196-3](https://cdn.standards.iteh.ai/sist-preview/100328/a2a7173f588046bdad7086b7b7739e24/IEC-62196-3-2022.pdf#page=14). The model uses staggered pin lengths and spring travel to show this order. The measurements are illustrative. Green indicates mechanical contact, and the test delivers no power.

#### Wear and replacement

Each insertion wears the active sockets, latch and housing. Delivered kWh and power relative to the cabinet rating add wear to the loaded pair. Charger tier and maintenance spending affect the rate. The worse of the latch and functional contacts sets the base wear. At the marina, wave motion adds flex wear to the connected cable. Housing marks are cosmetic. After three cycles the inspector estimates remaining cycles using that lead's average wear per visit. The estimate changes with the mix of sessions.

| Wear in this game | Effect |
| --- | --- |
| Above 36% | Increasing resistance on insertion and release. The jam multiplier rises to 4× the base risk |
| 55% | Operations lists the three most worn leads at this site. Wear on power contacts starts reducing available kW, up to 28% |
| 80% | The lead is marked **Replace soon** |
| 100% | A normal last session settles before withdrawal triggers a cable fault. A jam uses the existing failed-session rule, with no customer payment |

To replace a lead before it fails, wait for the driver to leave it in the holster. Choose **Replace connector**, check the price and confirm. **Esc** cancels the quote. The journal books repair parts once, and only the selected lead resets. Prices are $55 for AC, $145 for DC through 150 kW and $220 for higher power. A failed unit needs technician service through the regular dispatch queue.

The dimensions, wear rates and service costs are tuned for the game. [Physical handling](live/handling.rs) and [wear](../src/components/charger/connector.rs) stay active when you use **F6** or change sites in a 3D run. The standalone 2D game retains its original handoffs.

### Energy and simulation

The top bar shows active-site load in kVA. Open [Energy](live/energy.rs) to trace the [power map](live/power_map.rs) in kW. The grid is blue, solar gold, storage violet and chargers green. With the selection tool active, click a charger's kW label to focus its bay. With a build tool active, placement clicks pass through the labels.

The utility view compares apparent grid import against the site's dispatch limit. The chart tracks the rolling meter average. The estimate combines energy and demand charges less export credits. **Controls** opens **Pricing → Power**. Resume time to see the next dispatch.

- [SiteGrid](../src/resources/site_grid.rs) and the TMX maps drive the [terrain](live/terrain.rs). [Projection](../src/helpers/projection.rs) accounts for UI scale, the site offset and four metres per tile.
- [Vehicles](live/traffic.rs), [people](live/people.rs) and [chargers](live/equipment.rs) follow game entities. Northstar handles paths and [traffic spacing](../src/systems/northstar_movement.rs) in both views. The renderer handles bends, wheels, articulated trailers, driver poses and cable attachment.
- [Power dispatch](../src/systems/power_dispatch.rs), [charging](../src/systems/driver.rs), [utility billing](../src/systems/utility_billing.rs) and the [ledger](../src/resources/ledger.rs) share one simulation.
- The [operator models](art/operators/README.md) use articulated glTF meshes in the picker, menus and street scenes. See also [vehicle assets](art/vehicles/README.md) and [lighting maps](art/lighting/README.md).
- [Sidewalk pedestrians](live/people/sidewalk.rs) walk through the [neighborhoods](art/neighborhood/README.md) outside the lot. They have no effect on charging demand or reservations.

## Verification and footage

```sh
cargo test --locked --features v2 --tests --example v2
cargo clippy --locked --features v2 --all-targets --no-deps -- -D warnings
cargo test --locked --features v2 --lib -- systems::northstar_movement::queue_test::every_single_bay_and_mixed_installation --ignored --nocapture --test-threads=1
node v2/tools/operators/check.mjs
node v2/tools/vehicles.mjs
v2/tools/verify-live.sh
```

The [native checks](tools/verify-live.sh) use a hidden window and require a working GPU and display session. The runner builds the game once. Pass one or more stage names to narrow the run, for example `v2/tools/verify-live.sh operators host menus`. Logs and stills go to `v2/captures/`. Score submission and random incidents are disabled during verification.

| Stages | Coverage |
| --- | --- |
| mallard | Verify the station hides individual feather meshes from a distance, then inspect the live materials and bill at seven angles |
| operators, host | Portrait cameras, rotation, close-ups of faces, hands and shoes, all station entrances, meeting the host and solo and group photos |
| onboarding, guided, menus | Profile input, tutorial, placement, first customer, repairs, shortcuts, pricing, records, settings, pause, restart and a simulated game-over transition |
| smoke, traffic, management | Projected input, 2D switching, two routed customers, service actions, storage, tariffs, metering and ledger settlement |
| wear, service, jam | 42 inspection views, three cable and inlet pairings, projected contact selection, clearance wells, unmated pins, mating order, spring motion, sample wear, lead replacement, the last paid session, interrupted release, technician repair and journal reconciliation |
| connectors | Follow visits through all 15 stages on five sites, checking the physical connection, bay reservation, metered kWh and wear on the correct lead |
| marina | In-water charging, a camper visit, cable alignment, paused inspection, wave wear and payment |
| hero | Walking orders, guarding, incident response, cable damage, solo repair, technician assistance and recall. Use `KW_HERO=ant` or `KW_HERO=mallard` to switch from Doc. |
| lighting, cast, incidents | Weather, time of day, all eleven road vehicle classes, people, staged theft, hacking, overload and emergency response |
| sites, open-days | Five days with scheduled customers, vehicle, driver and row cameras, fifteen neighborhood views and a separate five-day run with procedural demand |
| fleet, bays | Qualifying reputation for both fleet contracts and a separate high-budget fixture serving every one of the 82 charger bays |

With FFmpeg installed, use these scripts to capture the native game at 1080p and 30 fps. Temporary frames are removed after encoding.

| Script | Output under `v2/captures/` | Footage |
| --- | --- | --- |
| `v2/tools/record-operators.sh` | `operators.mp4` | The picker, turntables, twelve detail views and station visits |
| `v2/tools/record-neighborhoods.sh` | `neighborhoods.mp4` | Fifteen moving photo-mode shots, three per site |
| `v2/tools/record-route.sh` | `driver.mp4` | A complete customer visit |
| `v2/tools/record-route.sh connectors` | `connectors.mp4` | Handling clips from all thirteen vehicle classes |
| `v2/tools/record-route.sh marina` | `marina.mp4` | A speedboat approach, docking, connection, rocking at berth and departure, followed by a camper visit |
| `v2/tools/record-route.sh mallard` | `mallard.mp4` | A continuous camera move past the bill, crown, cheeks and full suit |
| `v2/tools/record-route.sh hero` | `hero.mp4` | Guard duty, an interrupted attack, cable damage, repairs and assistance |
| `v2/tools/record-route.sh inspection` | `inspection.mp4` | AC and DC pinouts, a J1772 plug on a combo inlet, contact sequence, cutaway, sample wear and paid replacement using a dispenser with prior cycles |
| `v2/tools/record-route.sh jam` | `jam.mp4` | A worn plug sticks on removal. The driver frees it, stows the lead and returns to the car. |
| `v2/tools/record-tour.sh` | `tour.mp4` | Four stops followed by incidents and emergency response |

The Mallard portrait is silent. The route recordings include the same mechanical cues as the close-up view. The recorder mixes them at 48 kHz against the captured frames without recording the desktop or microphone. The wear and repair fixtures seed service history only in their disposable test stations.

To regenerate transparent charger icons, run `cargo v2 --verify-3d --catalog-assets`.

To capture the four original maps while keeping the existing 2D screenshots intact, use a separate capture directory.

```sh
cargo build --locked --features v2 --bin kilowatt_tycoon
mkdir -p v2/captures/spec/levels
(export BEVY_ASSET_ROOT="$PWD" && cd v2/captures && "$BEVY_ASSET_ROOT/target/debug/kilowatt_tycoon" --3d --screenshot)
```

---

The remaining sections describe development tools. The isolated `cargo v2-showcase` and browser prototypes use a small scenario simulator for staging art, independent of the main game and its ledger. Their scenario saves remain separate.

## Quick Charge Express art showcase

Day 18 opens with 32 sessions complete. Reboot charger 04 to get a waiting driver back online. Build a charger in bay 01, watch the load climb and use Power to manage the tradeoff between turnover and demand fees. The goal pays $2,500 at 40 sessions. Operations locates faults, including cable damage requiring a paid repair. Pricing changes affect new drivers. Reports tracks today's performance.

| Input | Action |
| --- | --- |
| Left click | Inspect a charger, parked car or bay. Click the ground to dismiss. |
| Right drag, Q or E | Orbit the station |
| Wheel or trackpad scroll | Zoom |
| Middle drag or WASD | Pan |
| F / 0 | Focus on the selected bay / restore the site view |
| Space / 1 / 2 | Pause or resume / normal speed / 4× |
| Escape | Dismiss the current selection |
| Site name | View the objective, camera help and restart option |
| F5 | Reload [site.json](bevy/site.json) and reset camera and traffic positions |

The art showcase saves locally to `v2/saves/station.json` after actions and every five seconds. Reloading places assigned drivers at their bays. Use `cargo v2-showcase --sandbox` to play without loading or writing a save. Add `--paused` to start with the clock stopped.

This showcase has one site and its own economy and fault simulation. Use `cargo v2` for the full game with the multi-site campaign, protocol integrations, pedestrian animation and technician travel.

### Showcase captures

Run from the repository root. Captures use an invisible window and fresh station state. The playtest feeds mouse events through Bevy and checks reboot, installation, power limit and 3D selection.

```sh
cargo v2-showcase --capture v2/captures/station.png
cargo v2-showcase --capture v2/captures/charger-04.png --detail --overview --at 8
cargo v2-showcase --capture v2/captures/lineup.png --lineup --overview
cargo v2-showcase --capture v2/captures/evening.png --overview --at 48
cargo v2-showcase --capture v2/captures/playtest.png --playtest
v2/tools/record.sh --orbit

cargo test --locked --features v2 --lib --example v2
cargo clippy --locked --features v2 --example v2 --no-deps -- -D warnings
cargo test --manifest-path v2/sim/Cargo.toml --locked
```

`--at` fast-forwards the simulation in seconds and places assigned drivers in their bays. `--overview` dismisses the initial card. `--detail` moves the camera to charger 04. To capture actual driving, pass `--frames 540 --capture v2/captures/frames` for a numbered sequence at 30 fps. The recording script encodes 18 seconds to `v2/captures/motion.mp4` with FFmpeg and removes its temporary frames. Omit `--orbit` for a fixed camera. Allow about 1.3 GB of temporary space.

### How the showcase fits together

- [plaza.rs](bevy/plaza.rs) reads dimensions in metres from [site.json](bevy/site.json). It positions each stop, cabinet, selection target and cable. Y points up. Positive Z is the near row. The camera parameters use radians.
- [lot.rs](bevy/lot.rs) and [environment.rs](bevy/environment.rs) build the station, neighborhood, materials and lighting. [charger.rs](bevy/charger.rs) generates the four original cabinet models, including the consoles and molded leads. [vehicle.rs](bevy/vehicle.rs) instances GLB meshes at their wheel pivots and adds paint, lamp and glass materials and charging sockets.
- The four car models are by [vinish.dev](https://vinish.dev/free-3d-models/realistic-cars) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Keep the [vehicle credits and adaptation notes](art/vehicles/README.md) with any distribution. The [HDR lighting and asphalt maps](art/lighting/README.md) derive from Poly Haven CC0 assets.
- After `npm ci` in `v2`, run `node tools/vehicles.mjs` for an offline integrity check. The other asset scripts in `tools` are `charger.mjs` for the printed panels, `neighborhood.mjs` for masonry, `lighting.mjs` for the environment maps and wet surface, `decals.mjs` for the lettering and contact shadows, and `icons.mjs` for the HUD.
- [traffic.rs](bevy/traffic.rs) moves the rear axle along a one-way lane, reserves crossing routes and derives steering from path curvature. It uses kinematic paths and approximate vehicle envelopes. The [station simulation](sim/src/lib.rs) checks driver IDs against the parked cars before delivering power. The station clock advances two game minutes per real second at 1×.
- [hud.rs](bevy/hud.rs) draws screen-space UI. [playtest.rs](bevy/playtest.rs) projects the 3D bay positions to exercise the corresponding controls.

## Earlier browser prototype

The earlier prototype in this directory retains the original fixed-view art, has its own browser save and assigns drivers immediately. For the full browser game, run [Trunk at the repository root](../README.md#wasm).

With Node 22.12+ and Rust installed, run these commands from `v2/`.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.108 --locked
npm ci
npx playwright install --only-shell chromium
npm test
npm run capture -- browser-day
npm run capture -- repeat --compare browser-day --strict
npm run dev
```

The development URL supports `?tune=1` to adjust sprite positions and `?capture=1&at=48` to freeze the station. The browser art layout lives in [layout.json](src/layout.json). [Art notes](art/prompts.md) include the concept prompts and font and icon licenses.
