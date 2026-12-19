# Kilowatt Tycoon 2

**Start with an existing site.** After the [WASM setup](../README.md#wasm), run `npm --prefix v2 run viewer:mock` from the repository root and pick a [location](http://127.0.0.1:8794/). Each click starts a temporary company in the regular 3D game, with its own real-time clock and local F2 feed. [Connect a CSMS](../spec/CSMS_INTEGRATION.md) or see the [code map and tests](site-import/README.md).

From the repository root, run `cargo v2` on desktop or [`trunk serve`](../README.md#wasm) for the browser. Both launch the main game with its existing `ChargeOpsPlugin`, [3D renderer](live/mod.rs), TMX maps and company ledger. The browser uses WebGL 2 forward rendering and FXAA. Regular `cargo run` and the browser's **Play in 2D** link start the classic game.

Sound starts off on a new device. Switch it on during loading, tap the speaker beside the notification bell or press **F9**. In the garage, the speaker moves to the bay controls. **Menu → Music** cycles through 100%, 40% and off. You can keep the alerts and mechanical sounds with the music off. Both settings stay with the device, including in practice. Each station has a [distinct score](../assets/sounds/README.md) at 1× and 2×.

Run `cargo v2 --mute` for a silent session or open [the local game without sound](http://127.0.0.1:8080/?mute=1#play). Verification, screenshot and recording runs start without speaker output. Codex launches and WebDriver sessions do the same. The offline mixer can still write game effects into a video.

## Your first station

1. Pick Antonia Watts, Mallard McCharge or Doc Volt Raccoon. **Rotate models** pulls back to show the three full figures. Scroll over a detail to zoom in, drag to turn or reframe the model and right-click to reset. Use the arrow keys or click a card, then press Enter. Keep the suggested name or type a new one. Esc returns to the operator picker.
2. Choose **Service shift** to buy an equipped lot and start with a repair, or start the tutorial or skip it to build from scratch. First Street Station has a $1,000,000 starting budget. Choose **Build → Chargers → Level 2** and click a marked pad. Level 2 can run without a transformer here. For a DC charger, follow the in-game power requirements and place a transformer under **Build → Power**.
3. Press Esc to put down the tool. **Start day** lets drivers in. If the station is missing something, the prompt opens the relevant build tools. You can keep building during service.
4. Click a customer, charger or person to inspect them. Choose **Hero** to send your operator to a spot or charger. Click the operator or press **O** to meet them. Press **F8** to hide the interface for a portrait.
5. At closing, review **Overview**, **Income & costs**, **Operations** and **Fleet contracts**. Continue to the next day to change stations. The shared game is an open-ended sandbox.

### Come back tomorrow

The game saves each morning locally. During build mode, **Menu → Save now** checks that your changes are safe. **Start day** captures your final layout and any bookings. If you quit during service, **Continue company** reopens that morning. Finish the shift to keep its sales and repairs. Once the report says **Saved on this device**, you can exit directly or choose **Company menu**.

Your next job appears on the report and the welcome screen. At the station, choose **Take booking** before opening or skip the morning. Meet the energy target for every arrival by the deadline to earn a stop at the station and regular customers. A struggling station may get a repair goal instead. The job stays with that property if you switch sites.

Choose **Weekly challenge** to take on three shifts with a fixed budget, weather and departures. The best on-time count wins, with operating profit breaking ties. **Previous week** lets you practice the last four events. Your company stays saved separately and the clock stops while you're away. See [return visits](../spec/RETURN_VISITS.md) for the rules and save locations.

### Controls

| Control | Action |
| --- | --- |
| Drag on the map, WASD or arrow keys | Pan. Hold Shift to move faster with the keyboard |
| Wheel or pinch | Zoom toward the pointer or pinch center. Move two fingers together to pan |
| Right drag on the map, middle drag or Option/Alt + drag | Orbit and tilt. Use Q/E or twist two fingers to rotate |
| Home or Camera → Fit station | Frame the station |
| V or Camera → Charging row | Frame the busiest group of chargers, then cycle through the rows. Preview empty bays before you build |
| C or Camera → Neighborhood | Cycle through three views around the station. C also works in photo mode with the camera free |
| Click your hero or their name, press O or choose Camera → Hero view | Follow the hero. Use O, Esc or Back to map to return to the previous view |
| WASD in Hero view | Walk relative to the screen. Hold Shift to run. Drag to look around. Arrow keys return to the map and pan |
| Hold right-click in Hero view or with the Hero tool | Run toward the pointer, steer by moving it and release to stop. On the map, Shift + hold right-click works without the tool |
| Drag **Cart** in the Hero tool | Park the cart at a charger. Drop it on the parts locker to refill the bins. |
| R | Take a partly empty cart to the parts locker. In Garage, latch the service door first. |
| Shift + click on the map | Send the hero to a spot or a charger without opening the Hero tool |
| H or Hero | Choose a spot to walk to or a charger to guard. With a charger selected, take the action shown beside H. During an attack, follow the intruder and press H to send help. |
| U or Upgrades | Open the four upgrade categories. Choose a card for its effect, price and requirements. |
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
| Esc | Close the current panel or put down the active tool. Press again with the map clear to pause. |
| J or Manage → Garage | Service the selected charger or open the highest-priority available job at this site. |
| F8 or Camera → Photo mode | Hide the interface. In a solo portrait, C cycles through the face, hands, equipment, shoes and full figure. Click, press Esc or press F8 to return |
| F9 | Mute or unmute all sound |
| F6 | Toggle the 3D and overhead views during play |
| F2 or Nerds (browser) | Open the [nerd curtain](../README.md#nerd-curtain) to trace a visit across OCPP, OCPI and OpenADR |

The **Menu** pauses the game. Drag or zoom the selected operator just as in the picker. You can also review controls, change audio or units, return to the company menu or start a new game. Confirming **New game** opens setup. You can still go back until the first successful save of the new company. Preferences, account identity and achievements survive the restart.

### Managing a station

- **Build** contains four tabs. Choose **Chargers** for a bay, **Power** for transformers, solar and storage, **Amenities** for driver services, or **Security & RF** for theft deterrence and signal boosters. Changing tabs puts the current tool away.
- **Power** shows the station’s grid limit and installed transformer capacity. Select a transformer to check how much of its rating the grid connection can use. Ground solar takes a 3×2 area.
- **PV canopies** fit over installed chargers. Each covered bay adds 6 kW of peak solar capacity and reduces the chance of random hardware and communication faults by 15%. Existing damage, connector wear, theft and service prices are unchanged. Select a roof panel in either view to inspect the charger below. In 3D, the crew walks around the posts and the camera hides roof sections that block the repair.
- **Amenities** compares floor space, construction cost and hourly expense. Select a building to preview its effect on the whole station. Two Wi-Fi buildings cost $10/hr and slow patience loss by about 28%. Open the help icon on each card to check radio interference and staffing benefits.
- **Upgrades** or **U** opens a separate catalog. Cards show prices, prerequisites and time remaining on a promotion. In 3D, choose a card to preview it and use **Install** or **Activate** to confirm. The classic sidebar buys an available upgrade when you select its card.
- **Manage** groups settings and station activity. Select **Pricing** to set rates, **Power controls** to adjust charging and battery policies, or **Running costs** to review maintenance, amenities and warranty premiums. Use the back arrow or **Esc** to return to Manage. The close button returns to the map.
- **Operations** lists faults, connector wear, technician status and radio conditions. Use **Inspect** or click a warning marker to see output, reliability, health, the current session, prices and earnings. Choose **Garage** to service a charger.
- **Reports** has two tabs. **Overview** shows the current day, recent profit history and company totals. **Grid & tariffs** shows demand, equipment and utility rates. Open **Energy** for the live power map and bill estimate.
- **Sites** opens from the station name. Check bay counts, connections, rent and equipment costs before confirming. Only the active station takes new drivers. Rent during the day and switch after closing, or rent between days to visit immediately. Each property retains its equipment.
- **Follow** can track a charging customer or an intruder. It waits if the lot is empty. The caption shows the current activity. Zoom and orbit while tracking. Panning releases the camera.

| Station | Charger bays | Service | Neighborhood |
| --- | ---: | --- | --- |
| First Street Station | 8 | Cars and two-wheelers | Brick storefronts, leafy streets and a town centre |
| QuickCharge Express | 2 | Roadside charging | A riverwalk with bridges, docks, a cinema and shops |
| Central Fleet Plaza | 24 | Heavy vehicles and Metro Transit buses | A Phoenix freight yard with a gantry, containers and loading docks |
| Scooter Alley | 36 | Two-wheelers and delivery fleets | Ho Chi Minh City shop houses, sidewalk markets and cafés |
| [Breakwater Marina](MARINA.md) | 12 | Six water slips for speedboats and six pull-through RV pads | Kingston waterfront, finger piers and a marked channel |
| [Dirtworks Depot](DIRTWORKS.md) | 6 | Pull-through charging for quarry machinery | Aggregate plant, excavation terraces and haul roads |
| [Frostpeak Resort](FROSTPEAK.md) | 10 | Six car bays and four dedicated snowmobile lanes | Laurentian ski lodge, chairlift, ski slopes and a banked forest circuit |
| [Canal Street](../assets/maps/08_canal_street.tmx) | 4 | Parallel curbside parking on a 100 kVA connection | Ottawa canal, bridges and cafés |

Fleet offers appear at qualifying locations at 80 reputation or higher. Review the scheduled vehicles, fixed price, retainer and penalties, then accept or decline for the day. See [fleet contract rules](../spec/FLEET.md).

### Moving and assigning a hero

After placing a charger, press **Esc** once to put down the build tool. Select the new charger and choose **Send to guard** or press **H**. This closes the Build panel and keeps the charger inspector open so you can see when the guard arrives.

Click your hero’s name on the map, even when the arrow points offscreen. In **Hero view**, use **WASD** to walk or **Shift + WASD** to run. A quick click or tap sends the hero to a destination. Tap a charger to guard it.

**Hold the right mouse button** to run. Move the pointer to steer and release to stop. In Hero view, aim away from the center of the screen. With the **Hero** tool on the map, the hero runs up to the pointer. You can also press and hold a finger or the left mouse button briefly before moving it. Drag immediately with a finger or left button to move the camera. Steering past a charger never orders a repair.

You can cross level grass, gravel and packed snow on foot, including empty utility sites. A new transformer or building closes its footprint to walkers. If your hero is standing there, they step clear. Selling it opens the shortcut again. Fences, snowbanks and service barriers still block movement.

The camera looks for a clear angle past cabinets and traffic. Drag to orbit, or scroll to change the distance. The camera rises over obstacles when you turn and settles back down when the view clears.

From the map, choose **Hero** or press **H** and pick a destination. **Shift + click** sends a single order. The dots mark the route and the assignment shows the remaining walk. **Stop here** leaves your hero where they are. **Recall** sends them back to the entrance. **View** or **O** follows the walk, guard shift or repair. That camera control never changes the technician’s rate.

Press **F8** and then **C** to follow a detail in motion. Protection begins when your operator reaches that cabinet and ends when you send them elsewhere. A guard can turn back thieves or charger-targeted hackers. Other chargers and site-wide attacks still need their own defenses.

Open **Manage → Operations** or select the charger counts in the 3D top bar. The radio section shows the charger with the lowest signal quality, or the lot centre before you install a charger. Buildings can block the signal. Select a booster under **Build → Security & RF** and point at a free paved tile to preview the weakest link and how many chargers would clear 20 dB.

With Doc Volt, press **C** twice in a solo portrait to see his multimeter. The digits show local received signal power in **dBm**. Closer to zero means stronger reception. The bars show how far the signal rises above interference and noise. The backlight turns amber at 20 dB and red at 10 dB. Doc samples the signal at his wrist, so his reading can differ from the one in Operations. See the [RF model and test results](../spec/RF.md).

Press **F** to follow an intruder. Choose **Send hero** or press **H** to send the operator to that charger. Follow widens as your hero approaches. If they arrive before the cut, the thief leaves without the cable and the charger stays online. Your hero stays on guard.

For protection while your hero is elsewhere, open **Build → Security & RF**. One **Security System** reduces the chance of a random theft attempt by 75% across the site. You can also select a charger and choose **Install anti-theft cable**. If a thief reaches an unguarded charger, their chance of success is 60% with one security system, 40% with the upgraded cable, or 24% with both.

If the thief finishes the cut and takes the cable, the charger goes out of service. The thief pulls the plug from its holster and runs off with the copper cable. Follow them with **F** to watch the cut end trail behind them. The charger keeps a short stub until repaired.

Select a charger with a damaged or missing cable and open [Garage](#garage). Repair it yourself to save labour or book the technician and keep running the station. When your operator reopens the bay, they stay to guard it.

For other hardware faults, select the equipment and choose **Bring cart** if needed. Approve the price when the cart arrives. When your hero does the job, the tester touches the reader and the cabinet light turns amber. The screen and the wrench above it show progress. When service returns, the light turns green.

If a technician takes the job, a hero posted there steps aside to watch or can leave to work elsewhere. Only one person handles a repair or frees a stuck plug.

### Connectors and wear

Choose the cables on the charger card before placing it. The total includes the selected leads and any swivel guides. Dual heads share one charging channel. A mixed dispenser has CCS1 on A (right) and NACS on B (left). The heads age separately.

| Cabinet | Cable choices | Added cost |
| --- | --- | --- |
| Level 2 · 11.5 kW | J1772 or NACS | $125 for NACS |
| DC 50 kW | Two CCS1 | Included |
| DC 100 kW | CCS1 or NACS | $750 for NACS |
| DC 150 or 350 kW | Two CCS1, mixed or two NACS | $750 per NACS lead |
| MCS 1 MW | One cooled MCS | Included in $300,000 |

**Operations** counts scheduled and walk-in visits by vehicle inlet. Dedicated fleet contracts and return bookings have their own reports. **No match** counts arrivals without a compatible cable and bay. A customer who can queue for a busy charger has a match. A CCS1 car can use a J1772 lead. NACS cars use NACS for both AC and DC. A reroute keeps the vehicle's original inlet.

At Dirtworks, leave room for both CCS1 and MCS equipment. The preview opens with six pull-through bays and a 2,500 kVA connection. MCS haul trucks and semis can request 1,000 kW. The excavator, loader and bulldozer peak at 600, 500 and 450 kW respectively. The CCS1 versions top out at 350 kW. Conversion losses also draw on the grid connection.

Press **F** to follow a customer. During handling, the whole simulation slows to walking pace. Watch the driver step out or dismount, walk to the cabinet, release the plug, pull out the cable, open the flap and connect. The reel and overhead support respond to the grip. Watch the driver's thumb press the release as the other hand steadies a heavy plug. The driver checks the latch with a short pull before the station can supply power. The amber lights on the plug and inlet turn green together. During charging, time returns to the chosen speed. After disconnection the bay stays reserved until the customer stows the lead and gets back in. **Space** freezes the action, including hand position and cable motion.

Drivers with a free hand can wave to a nearby hero. Ant nods over her tools, Doc lifts the meter and Mallard tips his cup. Follow briefly frames both people before the camera returns to the plug. A call for help takes priority over a greeting.

#### When a connector sticks

A worn head can catch on the way in. The driver backs it out and tries again. Only the confirmed connection starts a wear cycle. At the end of a charge, a lock can also refuse to open. The driver tries twice, steps away and raises a hand. Both lights turn red. The car or boat stays in its bay with the cable attached and power off. The station charges once for the energy delivered.

* Click the **lock** pointing at the handle or choose **Watch** on the **Connector stuck** card for a close view. Choose **Send** with your operator's name or press **H** to have them help for free. A hero guarding that charger responds automatically.
* **Call tech** adds a service visit at the displayed hourly rate. No parts are needed to free the latch. O&M Optimize can dispatch automatically. The visit continues if you switch views with **F6**. At closing, the crew responds to unanswered calls.
* In 3D the helper walks to the vehicle inlet, takes the weight of the handle and presses the release paddle. The ring around the lock fills only while the helper is pressing the paddle. **Recall** pulls your operator away and stops the work.
* When the latch clears, the lock changes to a check mark, the inlet turns green and the handle springs back a centimetre. The card confirms who freed the plug.
* Once the helper lets go, the driver takes the handle back, withdraws the plug, closes the flap and returns the lead. A hero on duty steps clear of the active holster. The customer gives them a nod of thanks on the walk back to the vehicle. The bay stays reserved until boarding, and the lead keeps its existing wear.

#### Inspect a lead

Press **I** during the visit to inspect that lead. Alternatively, select a dispenser and click **Inspect** or open a worn lead from **Operations**. Facing a dual dispenser, **A** is on the right and **B** on the left. The inspector pauses the game. Close it with **I** or **Esc** to restore the previous speed and camera.

* Select a contact in the model or the list. **Plug** and **Vehicle inlet** show opposite ends of the same connection. Select again to pull back. Drag to turn the part, scroll to zoom, and right-click to reset.
* **Pinout** puts both mating faces side by side. Hover over or select a label, socket or pin to see its counterpart. The wear bars always describe the station's lead, even when examining a vehicle pin.
* At a J1772 unit the inspector starts with the visitor's inlet, or a round inlet if the bay is empty. Choose **J1772 inlet** or **CCS1 inlet** to compare the same AC cable on both vehicles. When you select one of the two lower DC pins, only the vehicle side lights up. Changing the sample inlet leaves the actual visit and lead untouched.
* **Fit test** shows alignment, insertion, latching and removal. Green rows show which contacts touch. Pause or drag the timeline, then select a contact to see its **Cutaway**. The cutaway shows the last 18 mm of travel. Watch the bevel open the split spring, then compare the overlap and spring travel on different contacts or leads at the same point in the stroke. Inspection never adds cycles or energy.
* To inspect an unused position, select it in **Pinout**, then choose **Cutaway**. At a CCS1 dispenser the AC pin enters an empty plastic well. The readout gives the distance to its closed end. On a J1772 cable paired with a CCS1 inlet, selecting either DC pin isolates the vehicle pin. There is no corresponding cable part to animate.
* **Wear test** runs an isolated sample of the same charger type, rating, tier and maintenance level. Drag **Test cycles** to compare a fresh lead and a worn one. The sample delivers 12 kWh per AC cycle, 40 kWh per conventional DC cycle or 240 kWh per MCS cycle at the available power after wear, without other grid loads. **End test** or **Esc** returns to the installed lead. The sample cannot be purchased and never changes the station's condition, energy or cash.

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

The NACS inspector labels its upper poles L1 and L2/N on AC, and DC+ and DC− on DC. The faces mirror each other. See the [NACS interface drawings](https://www.ag-elec.com/uploads/file/20250429/nacs-tesla.pdf#page=12) and [AC/DC pin sharing](https://digitalassets.tesla.com/tesla-contents/image/upload/North-American-Charging-Standard-AC-DC-Pin-Sharing-Appendix#page=3). MCS uses two DC poles, earth, two Ethernet contacts, insertion detection and charge enable.

In the J1772 and CCS1 simulations, protective earth touches first and separates last. The control pilot touches last and separates first. This follows the [J1772 contact sequence](https://www.nyserda.ny.gov/-/media/Project/Nyserda/Files/Programs/ChargeNY/Workshop-Materials/EVSE-Considerations.pdf#page=4) and the [DC sequence in IEC 62196-3](https://cdn.standards.iteh.ai/sist-preview/100328/a2a7173f588046bdad7086b7b7739e24/IEC-62196-3-2022.pdf#page=14). The model uses staggered pin lengths and spring travel to show this order. The measurements are illustrative. Green indicates mechanical contact, and the test delivers no power.

#### Wear and replacement

Each insertion wears the active sockets, latch and housing. Delivered kWh and power relative to the cabinet rating add wear to the loaded pair. Charger tier and maintenance spending affect the rate. The most worn functional part sets the base wear. On MCS a long high-power session wears the cooling circuit, while frequent short visits wear the Ethernet contacts. Cooling wear above 55% can cut available power by up to 55%. A failed circuit or data pair requires cable service after release. At the marina, wave motion adds flex wear to the connected cable. Housing marks are cosmetic. After three cycles the inspector estimates remaining cycles using that lead's average wear per visit. The estimate changes with the mix of sessions.

| Wear in this game | Effect |
| --- | --- |
| Above 36% | Increasing resistance on insertion and release. The jam multiplier rises to 4× the base risk |
| 55% | Operations lists the three most worn leads at this site. Wear on power contacts starts reducing available kW, up to 28% |
| 80% | The lead is marked **Replace soon**. The driver has to seat the plug a second time before charging |
| 100% | The final session settles once. After the contacts clear the inlet, a separate cable fault requires service |

To replace a lead before it fails, wait for the driver to return it to the holster. Choose **Replace connector**, check the quote and choose **Go to garage**. **Esc** cancels the quote. A J1772 head costs $55. CCS1 costs $145 through 150 kW and $220 at 350 kW. NACS adds $25 on AC or $50 on DC. An MCS head costs $600. Damaged cables cost $350 for J1772 or CCS1, $400 for NACS and $1,200 for MCS before warranty and labour. Stolen assemblies have separate prices.

The dimensions, wear rates and service costs are tuned for the game. [Physical handling](live/handling.rs) and [wear](../crates/kwt-engine/src/charger/connector.rs) stay active when you use **F6** or change sites in a 3D run. Standalone 2D counts the same wear with instantaneous handoffs.

### Garage

**Before opening.** For a fault such as Ground Fault, select the charger. Choose **Bring cart** or press **H** if the cart is elsewhere. Once it arrives, choose **Repair with** your operator to approve the cost. Your operator can finish before the day starts. Parts are charged once at completion. If you're short, the button shows the gap. Start the day, earn the difference and approve the repair again. **Book tech** reserves a technician at the quoted rate for opening.

**New company.** Run `cargo v2 --mute`, pick an operator and confirm your name. On the welcome card, choose **Service shift**. First Street buys four 50 kW bays and a transformer for $240,000 from your starting cash. You start a few steps from bay 04 while a pickup uses bay 03. On later jobs, the operator walks from their current position. The regular company save and ledger apply.

**During a shift.** A wrench above a charger and a card under the site name point to the same job. Tap either the wrench or **Garage** to see the quote. **Later** quiets that issue for the shift. A driver with a stuck plug gets priority. You can also choose **Manage → Garage** or press **J**. A selected charger takes priority over the suggested job. Opening the quote costs nothing.

**Choose a job.** DC cabinets offer **Cable**, **Power rack** and **Air filter**. A cable fault takes priority. First Street starts with a damaged cable at 04 and a restricted filter at 03. The quote previews airflow after a free cleaning and the cost of a fresh filter. Select the cable and any optional swivel guide before accepting the price.

| Choice | Who does the work | What you pay |
| --- | --- | --- |
| **Repair as your operator** (Enter) | Walk your hero to the equipment, work the controls and return the bay. Use **G** for hints. | No labour. You decide whether to clean, reset or fit parts. The receipt lists parts, penalties and labour saved. |
| **Call technician** (T) | Keep managing the station. The worker travels, walks to the bay and completes the job. **Queue technician** puts it behind other work. | The displayed maximum covers the specified parts, travel and labour after warranty. Charges post on completion. A technician already on site saves the trip. |

#### Moving the parts cart

Each property starts with one cart beside the hero. It holds one **cable**, one **power module**, one **air filter** and one **repair kit** for field jobs. The cart stays where you leave it, even if your hero walks away. The bins and parking spot carry over to the next day.

- In **Garage**, choose your hero. Drag the gold **Drag cart** handle to the numbered bay. You can also tap the bay or choose **Bring cart**. The hero collects the cart and wheels it over. Leave it there for the walk to the panel.
- A clear walk to the panel or back takes at most **2.5 seconds**. A cart trip takes at most **3 seconds** including pickup and parking. Long routes cut to the last few steps. A pause or blocked aisle stops the travel timer. Loading at the locker takes up to **2.4 seconds** extra.
- To plan ahead on the map, deselect the charger and press **H** or choose **Hero**. Drag **Cart** to a charger to park it there. This costs nothing. **Stop here** parks the cart along the route.
- Running low? Drag the cart to the **parts locker** on the map or press **R**. In Garage, stow the parts and latch the service door, then choose **Restock at locker**. The hero loads all empty bins at the locker. Bring the cart back to the bay to continue the same job.
- Loading is free. A new installation uses one spare, even on the wrong head or under warranty. Cleaning, resetting, refitting an original and reseating a paid part use no spares. A hired technician brings separate supplies. Freeing a stuck plug needs no cart.

Close the technician card to keep the lot clear. Select that charger and choose **View job** or press **J** to bring the card back. The same booking continues, and your hero is free to work elsewhere.

On a new First Street shift with Mallard, the cable costs $350. Calling out a technician for that job costs up to $475. The technician completes it alone, including checks and handback. The technician resets a cool tripped drawer during commissioning. A **Power rack** quote also covers replacing worn modules.

**Air filter** cleaning is free when you do it yourself. A technician bills a minimum of 30 minutes for the job, even though the work normally takes 10 minutes. At the standard rate before warranty, that costs $75 if the technician is already on site or $150 with the first 30-minute trip. A new filter costs extra and is included only if cleaning would leave the filter due for service.

**The technician’s rates** apply to all three heroes. Post Ant at the charger and the quote says **Ant is watching**. Have Mallard service that charger and the next quote says **Mallard worked here**, even if he has left. Each installed charger remembers the last hero who worked on it. A free filter clean counts. Opening a quote or looking inside the cabinet does not.

| First Street cable job | Technician rate | Ant | Mallard or Doc |
| --- | ---: | ---: | ---: |
| Standard | $150/h | $460 | $475 |
| Hero watching | $225/h | $515 | $537.50 |
| Hero worked here | $300/h | $570 | $600 |

The example includes $350 in parts and a 30-minute trip before warranty. Ant's efficiency perk shortens the repair from 20 to 14 minutes. Only the higher rate applies. Booking locks the hourly rate for travel and work. A shorter trip or service coverage can reduce the bill.

**Occupied bay.** Choose **Book technician** (T) to send the worker automatically once the car and plug are clear. An approved job reserves its bay through closing and resumes from the next morning’s checkpoint. For DIY, choose **Service after visit** (1) to keep managing the lot at your previous speed. The driver can finish and pay normally. Once the connector and vehicle are clear, **Ready for service** takes you back to that bay. Looking at the quote and backing out keeps the hold. Use **Release bay** to allow new bookings. Holds expire at closing, on a site change or on switching to 2D. To interrupt the visit instead, choose **Send driver away** (Y) for −3 reputation. They pay for energy already delivered.

**During DIY work.** The clock runs in real time and other bays keep charging. **Lot view** (V) shows live grid load, waiting drivers, payments during the job and company cash. Press **V** again to return to the same part. Your hints preference carries over to the next job in the session.

**After handback.** Choose **Return to station** to resume at the previous speed, including pause. If the bay was disabled before the repair, **Enable bay** lets you reopen it once the station is open. **Watch** follows the first customer who actually uses the repaired bay. Their receipt shows the energy and payment recorded by the charger. A load test or interrupted visit doesn't count as a completed sale.

**Practice.** Run `cargo v2 --garage --mute` or open [Garage practice](http://127.0.0.1:8080/?garage=1&mute=1#play) under `trunk serve`. Practice uses the same equipment and controls with saves and scores disabled. Do the repair yourself or call a technician. Both routes bring a paying customer to the repaired bay. Practice pauses unrelated failures and stuck plugs until that customer pays or you cancel the job. Reload to compare the other route.

Try [Ant watching](http://127.0.0.1:8080/?garage=1&dc=350&hero=ant&watch=1&mute=1#play), [a return visit after Mallard](http://127.0.0.1:8080/?garage=1&dc=350&hero=mallard&revisit=1&mute=1#play) or [a standard call as Doc](http://127.0.0.1:8080/?garage=1&dc=350&hero=doc&mute=1#play). In practice, set `hero` to `ant`, `mallard` or `doc` (default). Add `watch=1` to post the hero at the bay or `revisit=1` to start with a prior repair on record. Native practice accepts the same options, e.g. `cargo v2 --garage --dc=350 --hero=ant --watch=1 --mute`.

#### Power panel

Each charger comes with its own numbered breaker. The game sizes the hardware automatically, including one circuit for a two-lead charger. The white main controls the property’s charging bays. The amber handle at the left of each occupied row controls just that row. A single strip has no extra row switch. Spare covers stay in place until you install a charger.

| Property | Bay positions | Rows at full build | Main |
| --- | ---: | --- | ---: |
| First Street Station | 8 | 01–04, 05–08 | 2,500 A |
| QuickCharge Express | 2 | Single strip | 800 A |
| Central Fleet Plaza | 24 | 01–06, 07–12, 13–18, 19–24 | 5,000 A |
| Scooter Alley | 36 | 01–09, 10–18, 19–27, 28–36 | 1,600 A |
| Breakwater Marina | 12 | 01–04, 05–08, 09–12 | 2,000 A |
| Dirtworks Depot | 6 | 01–04, 05–06 | 4,000 A |
| Frostpeak Resort | 10 | 01–04, 05–08, 09–10 | 1,600 A |
| Canal Street | 4 | 01–02, 03–04 | 175 A |

The breaker and charger both show the bay number, amps, voltage and pole count. Look for **DP-01** at the service pad. Level 2 has a narrow teal handle. DC cabinets use progressively larger cases, and each megawatt charger gets a dedicated compartment. Breakwater labels identify shore and pier ground-fault protection. See the [game’s electrical schedule](../spec/BREAKER_PANELS.md) for the simulated ratings.

Chargers share available input automatically. The power view shows the active limit. Level 2 can run from the built-in supply. DC charging needs transformer capacity. Solar and storage can reduce your utility bill, while the distribution board still limits the total charging load. Power density can recover unused capacity up to the equipment limits.

**Transformer fires.** Sustained DC charging can overheat a transformer even at its rated load. At 90 °C the fire countdown starts. Reduce demand or add capacity to cool the transformer. A fire trips the whole site. Level 2 and DC charging stop, new customers stay away, and the lot lights, signs and charger screens go dark. The power view shows **Supply off**. The company pays a $5,000 fine and loses 10 reputation per burning transformer. A firetruck arrives automatically, sprays the fire out and returns to base.

Steam and smoke fade over 16 seconds of unpaused play. The blackened cabinet, exposed wiring and scorched concrete stay visible until you remove the wreck. The whole site stays dark after you remove the wreck, including Level 2 chargers. Install a replacement for each failed transformer under **Build → Power**. You can use a different pad or rating.

An amber lamp means a bay has power. A green bar means a customer is drawing power. The kW display adds the power delivered to vehicles. The dial reflects the entire station's grid load, including other equipment.

Select a printed label or its button below the cabinet. A mint outline shows which bays share the selected supply. Check how many sessions would stop and their current load before switching. Selecting a label twice keeps the selection.

Press **Z** or tap **Close-up** to see the selected lever, lock and signed tag. Tap the lever, use **Switch off**, or pull the lever down and release. Slide it back before letting go to cancel. Pull up to restore power. **Full panel** returns to the entire board. Restoring a circuit preserves pre-existing closures.

At the charger, tap the rear latch or choose **Test for voltage**. The worker checks for restart, opens the rear hatch and tests the labelled points in the fixed terminal guard. The worker checks the portable meter on a separate proving source before and after the readings. The front service door stays closed. A pedestal gets an AC check. Fast chargers also show a compressed discharge wait and a DC bus check. The display goes blank between contacts. **Verified** appears only when the test finishes. These are fictional service procedures and timings for play.

A signed tag on the wrong feed leaves the work bay live. Return to the panel to correct it. Remote commands and load tests cannot energize a locked circuit. Only the worker who applied the lock can release it. If the work order or equipment changes, follow **Owner release** to secure the work area and return to the original switch.

In the game's live-work scenario, a completed repair with uninterrupted power goes straight to **Run startup test** at the charger. Skipping isolation still carries the incident risk and never earns **Verified**. If protection trips or a breaker remains off, the panel still needs attention.

#### DC cabinets

Open the service door to inspect the controller, cooling assembly and power rack. The AC pedestal has a smaller control shelf. To rehearse on a particular DC model, add `--dc=350` to the practice command or `&dc=350` before `#play` in the practice URL. The 50 kW unit is the default. To go straight to a dirty tray with the bay secured, open [Filter practice](http://127.0.0.1:8080/?garage=1&dc=350&task=filter&mute=1#play) or run `cargo v2 --garage --dc=350 --task=filter --mute`. You can hand back the bay and serve a customer after cleaning.

| DC model | Drawers | Outlets | Rear equipment | Fresh filter |
| --- | ---: | --- | --- | ---: |
| 50 kW Compact | 2 | A and B | Twin contactors | $18 |
| 100 kW Media | 3 | A | Display controller and one output | $26 |
| 150 kW Stack | 3 | A and B | Paired copper links | $26 |
| 350 kW Flow | 3 | A and B | Pump, radiator and coolant lines | $38 |

Choose **Inspect cooling** and **Pull filter**. Tap any dirty third of the filter or its **Left**, **Center** or **Right** meter to knock off loose dust. Darker spots may need another hit. **Knock dust off** targets the dirtiest section. Swipe right across the fabric or choose **Sweep filter** to brush all three. The section meters show how much is left. Both methods are free. On the extended tray, **1** knocks, **2** sweeps, **3** stows and **4** buys a replacement. With hints on, **Enter** can perform the highlighted action. **New filter** buys a fresh element and clears the embedded dirt as well. Choose **Stow filter** or push the handle back to resume work.

A restricted intake appears in the station service queue. Filter load builds up with delivered power. Restricted airflow makes the modules run hotter and wear faster. Cleaning restores airflow immediately. Hot modules still need time to cool. The game tracks dust, heat and permanent wear separately.

Choose **Rear power bay** and **Open rear door** for the supply and output views. **Lift module guard** exposes one switch per drawer. Each switch operates the same module as the front control. Resetting a trip leaves any wear in place. A standby module contributes no output. Lower the guard and close the rear door to return to the front.

#### First Street work order

Bay 04 has **two separate problems**. The cut cable A blocks handback. The tripped P2 module limits output. You can leave the rack at reduced power and return to it later. Use **Show hints** or **G** for the next suggested action. With hints on, **Enter** takes that action. The other choices stay available. The clock runs in real time during service.

1. Choose **Repair as** your operator and drag the parts cart to **Bay 04**. Stop bookings, place barriers, choose **Walk to panel** and **Open panel door**. Select breaker **04**, switch off the bay, fit the personal lock and attach the signed tag. Choose **Close panel door** and **Walk to bay 04**.
2. At the charger, choose **Test for voltage** or tap the rear latch. A live reading sends you back to the panel. Once the card shows **Verified**, open the service door. In the power rack, P2 can be reset for free or replaced for $220. The displayed capacity goes from 22.0 kW to 31.2 kW after a reset or 44.0 kW with a new module. The difference comes from the equipment tier and wear. Stow the drawer to return to the cabinet.
3. **Cable A is under the lower cover.** Click the gold labels attached to the parts or use the buttons below the cabinet. Lift the cover. Unclip the cable guide and release the retainer. Slide out A, then choose **Fit new A** on the cart. Use the arrows or drag to align the marks. Press the part home. An amber stripe means it stopped short. Clip the cable into the guide and hold the retainer control until the indicator enters the green band, then release. Refit the cover and latch the cabinet. The ticket shows the state of the target cable throughout.
4. Return to the panel, open its door, collect the tag, remove the lock and restore the supply. Close the panel door and walk back to the bay. Run startup and the load test on the charger display. The live LCD shows the measured kW left for the test after paying customers. The upper bar shows the share of requested power delivered, and the lower bar shows elapsed time. The station pays for test energy and earns no revenue from it. A closed site shows **SIM** for the bench check. Clear the barriers and reopen the bay. The next driver receives the capacity you left installed.

**Camera and tools.** Drag empty space to orbit, scroll to zoom, press **F** to reset and **V** for the lot. Use **A** or **B** to select a cable. **C** changes the fascia. **U** switches the replacement guide. A swivel guide costs $85 per cable, reduces latch wear by 30% and reduces wave flex wear by 45%. A previously paid part can be reseated without a second charge. **Esc** puts the tool down.

**Leaving a repair.** Choose **Leave repair** in the top left or press **P** to pause. If the site is clear, **Leave unfinished** returns to the station. If the game still shows the supply off or barriers in place, **Pack up & leave** sends your operator to restore the selected circuit, shut the panel and clear the bay in real time. **Stop packing** gives you control again. The fault stays open and previous charges stand.

If hardware is out, choose **Guide me out**. Follow the highlighted actions to secure the original cables, stow open equipment and latch the cabinet. You can then pack up and leave. The game never buys a part or accepts a warning for you.

**Save for later.** Between shifts a secured, verified job can be saved at the bay after physical work, once the worker puts the tool down. Paid parts, removed originals, extended drawers and the original signed lock and tag survive the handover. Choose **Recheck voltage** at the charger to resume. The worker uses the rear test points even when the front door is already open. A rear hatch left open overnight stays open. Weekly challenges and practice have no overnight handover.

The hardware and risks are fictional. Opening an unverified unit requires a separate warning. **Enter** and **Esc** back out of that warning. Deliberately working live can cause a trip, equipment damage, injury or a fatal incident. A fatality ends the shift and leaves the previous company checkpoint intact. See [the design notes](../GARAGE.md) for the research and remaining ideas.

### Energy and simulation

The top bar shows active-site load in kVA. Open [Energy](live/energy.rs) to trace the [power map](live/power_map.rs) in kW. The grid is blue, solar gold, storage violet and chargers green. With the selection tool active, click a charger's kW label to focus its bay. With a build tool active, placement clicks pass through the labels.

The utility view compares apparent grid import against the site's dispatch limit. The chart tracks the rolling meter average. The estimate combines energy and demand charges less export credits. **Controls** opens **Manage → Power controls**. Resume time to see the next dispatch.

**Reading a visit.** Select a bay to see the vehicle’s battery percentage and target. The progress bar tracks this visit’s requested kWh. The [battery model](../crates/kwt-engine/src/driver/battery.rs) uses illustrative pack sizes and charging curves by vehicle class. Power falls as the pack fills. The vehicle keeps its pack and target when it changes bays. L2, CCS1, NACS and MCS all use the same settlement path.

**Reading the bill.** The chart shows the running average. The billed peak uses complete 15-minute windows, or 30 minutes at Scooter Hub. Until the first window fills, the estimate treats its remaining minutes as zero load. An import spanning a rate change is split across the two prices. A retail rate change applies to new delivery. A fleet visit keeps its contract price.

**Using storage.** Automatic modes keep a 10% reserve. Peak Shaving uses the peak excluding battery refill to limit off-peak charging. TOU Arbitrage spreads the available energy across the peak period. Grid Export can sell stored energy during a qualifying grid event. The solar setting **Never** curtails excess solar and leaves battery sales enabled.

**Checking a shift.** In the day-end **Operations** view, compare grid imports and solar generation with vehicle deliveries, service tests, losses, exports and the change in stored energy. Revenue per delivered kWh uses settled visits. Revenue per imported kWh shows how much charging revenue the station earned for every kWh purchased from the grid. The [end-to-end tests](../tests/energy_trace_test.rs) also check OCPP meter readings, OCPI receipts and OpenADR signals against the simulated station.

- [SiteGrid](../crates/kwt-engine/src/grid.rs) and the TMX maps drive the [terrain](live/terrain.rs). [Projection](../src/helpers/projection.rs) accounts for UI scale, the site offset and four metres per tile.
- [Vehicles](live/traffic.rs), [people](live/people.rs) and [chargers](live/equipment.rs) follow game entities. Northstar handles paths and [traffic spacing](../src/systems/northstar_movement.rs) in both views. The renderer handles bends, wheels, articulated trailers, driver poses and cable attachment.
- [Power dispatch](../src/systems/power_dispatch.rs), [charging](../src/systems/driver.rs), [utility billing](../src/systems/utility_billing.rs) and the [ledger](../src/resources/ledger.rs) share one simulation.
- The [operator models](art/operators/README.md) use articulated glTF meshes in the picker, menus and street scenes. See also [vehicle assets](art/vehicles/README.md) and [lighting maps](art/lighting/README.md).
- [The cast](art/people/README.md) includes 20 people with articulated hands and fitted footwear. Drivers keep their looks in and out of the vehicle. Local visitors, six riding outfits and a dedicated fire engine driver give each site a different mix.
- [Sidewalk pedestrians](live/people/sidewalk.rs) walk through the [neighborhoods](art/neighborhood/README.md) outside the lot. They have no effect on charging demand or reservations.

## Verification and footage

[Frostpeak Resort](FROSTPEAK.md) includes an equipped preview and controls for [Mallard’s 30-second short](FROSTPEAK-SCRIPT.md). Use `cargo v2-dev --frostpeak=takeoff` to start at the duck call. Press Esc to play.

[Dirtworks Depot](DIRTWORKS.md) covers the playable quarry, the MCS charging shot and how to record and review the English and Québec French trailers.

See the [runtime map and change guide](../spec/ARCHITECTURE.md) for the shared simulation, 3D client, opening checkpoints and where to add a system. The quick checks run without a window or audio device. Use the first command while changing phase order and the second for the engine and live client suites.

```sh
cargo v2-check schedule
cargo v2-check --no-fail-fast
```

For a focused test use a filter such as `cargo v2-check hero_incidents`. Run `cargo v2-check -- --ignored` for extended traffic, weekly and cable coverage.

For visual iteration, run `cargo v2-dev` from the repository root. This launches the game muted with the same lightweight build settings. Use `v2/tools/verify-live.sh --quick smoke sites` to replay those scenarios. Use the standard commands below for performance checks and debug symbols.

```sh
cargo test --locked --features v2 --tests --example v2
cargo clippy --locked --features v2 --all-targets --no-deps -- -D warnings
cargo test --locked --features v2 --lib -- systems::northstar_movement::queue_test::every_single_bay_and_mixed_installation --ignored --nocapture --test-threads=1
node v2/tools/operators/check.mjs
node v2/tools/vehicles.mjs
v2/tools/verify-live.sh
```

Run `v2/tools/verify-live.sh garage-exit` to replay Ant leaving Bay 03 at Breakwater Marina before opening. It checks the closed panel, the exit and pause defaults, and the automatic return to the lot. Use `KW_PANEL_TOUCH=portrait` or `KW_PANEL_TOUCH=landscape` for phone layouts.

The [native checks](tools/verify-live.sh) use a hidden window and require a working GPU and display session. The runner builds the game once. Score submission and random incidents are disabled during verification. Use `v2/tools/verify-live.sh --list` to see every stage without building. Pass one or more names to narrow a run, or use `--all` for the standard tour plus every variant.

Logs and stills normally go to `v2/captures/`. For a separate comparison run, set `KW_VERIFY_DIR`. The runner writes logs under `checks/` and puts each stage's screenshots in its own folder. This preserves images with the same names across cabinet sizes, operators and builds.

Use `--logs-only` before the stage names or `--all` for a smaller run on disk. The game still renders, reads back frames and runs the same assertions. It skips saving image files and leaves existing stills alone. To review a failure visually, rerun its stage without that option.

```sh
KW_VERIFY_DIR="$PWD/target/compare-a" v2/tools/verify-live.sh --quick smoke garage-50 garage-350
KW_VERIFY_DIR="$PWD/target/preflight" v2/tools/verify-live.sh --quick --logs-only --all
```

| Stages | Coverage |
| --- | --- |
| mallard | Verify the station hides individual feather meshes from a distance, then inspect the live materials and bill at seven angles |
| operators, host | Portrait cameras, rotation, close-ups of faces, hands and shoes, all station entrances, meeting the host and taking portraits |
| onboarding, guided, menus | Profile input, tutorial, placement, first customer, repairs, shortcuts, pricing, records, settings, pause, restart and a simulated game-over transition |
| return | Two separate launches in a disposable save folder. Review the day-two offer, cancel replacement, resume an interrupted trial, earn a taxi stand, leave a challenge, complete a three-day event and verify the saved company and weekly result. |
| smoke, traffic, management | Projected input, 2D switching, two routed customers, service actions, storage, tariffs, metering and ledger settlement |
| panels | Builds all eight sites using the six charger sizes, including the 1 MW cabinets. Exercises 102 bay breakers, 20 occupied row feeds and eight mains. Verifies outages, lock and tag placement, signatures, live-feed rejection, AC and DC meter readings, restoration, travel, meter and lamp behaviour, label selection and lever pulls. Set `KW_PANEL_TOUCH=portrait` or `KW_PANEL_TOUCH=landscape` for a phone. |
| parts-cart | Drag a cart to a charger on the live map. Check free parking, field approval, kit consumption and a drag back to the locker. |
| garage-cart | Complete two cable jobs at different bays. Bring the empty cart to the second job, fetch a spare at the locker and return for handback. |
| garage-50, garage-100, garage-150, garage-350, garage-350-touch | Model-specific front and rear hardware, filter taps, reversible slides, module controls and a metered customer after handback. The 50 kW run uses taps alone. The 100 kW run also tests the paid alternative. |
| garage-filter | A secured 350 kW rehearsal that uses the original element, restores service and completes a customer visit with saves disabled |
| shift, garage-rack, garage-clear, garage-flow | Paid First Street opening, live session and outage preview, 15 part-label clicks, station overview during repair, module replacement, first visit and receipt, deliberate dismissal, booking hold through departure and explicit release |
| garage, garage-ac, garage-touch, garage-practice | Customer payment after a real repair, keyboard and touch, isolated practice |
| booked | Booking a technician during charging, waiting for the full sale and a clear bay, then completing the scheduled service |
| maintenance | A full pickup visit followed by a reserved filter job, free cleaning, measured airflow and a return to the cable ticket |
| garage-rates, garage-rates-ant, garage-rates-mallard | Compare the standard and watching prices, complete a repair as the selected hero, serve a customer and pay the 2× rate on the next call for the same fault. |
| garage-hire | Hire a technician in 350 kW practice. Check the paid customer at the repaired bay and confirm that the company slot stays disabled. |
| garage-tech | A technician completes a $475 cable repair and a $75 on-site filter cleaning. Checks both bills, sales, changed hardware and that the hero stays available. |
| garage-canopy, garage-canopy-ac, garage-canopy-tech | Select covered bays by their roof panels, check close-up access, and complete AC, DC and hired service under installed canopies. |
| garage-fit, garage-rework, garage-live, garage-fatal | Incomplete fit, over-tightening, reversible movement, loose guides, rework, exposure and incident recovery |
| wear, service | 42 inspection views, three cable and inlet pairings, projected contact selection, clearance wells, unmated pins, mating order, spring motion, sample wear, lead replacement, the last paid session, interrupted release, technician repair and journal reconciliation |
| jam, jam-tech, jam-guard, jam-close, jam-overview | Worn insertion, latch check, stuck lock, calls to a walking hero or technician, posted guard, closing response, overhead progress, one payment, stowing and departure |
| connectors | Follow visits through all 16 regular stages on eight sites, checking the physical connection, bay reservation, metered kWh and wear on the correct lead |
| marina | In-water charging, a camper visit, cable alignment, paused inspection, wave wear and payment |
| marina-rescue | Release a stuck plug on a moving speedboat and then on a camper, checking alignment, contact, wear, departure and payment |
| navigation | Cursor-anchored pan and zoom, orbit, Home, hero selection, walking, held running, reversal, stopping on release, map return, orders and a full orbit past a guarded charger. Use `KW_HERO=ant` or `KW_HERO=mallard` to change the operator |
| hero | Walking orders, guarding, incident response, cable damage, solo repair, watching the technician and recall. Use `KW_HERO=ant` or `KW_HERO=mallard` to switch from Doc. |
| people | Six groups of four at the station, with hand and shoe close-ups covering all 20 character models |
| lighting, cast, incidents | Weather, time of day, all eleven road vehicle classes, people, staged theft, hacking, transformer ignition, the fine and notification, fire suppression, the truck’s return, site blackout and power restoration |
| frostpeak, frostpeak-film, frostpeak-takeoff | Four paid visits, both vehicle routes, connector contacts, the full rehearsal, Mallard’s getaway and return to normal play |
| sites, open-days | Eight days with scheduled customers, vehicle, driver and row cameras, 24 neighborhood views and a separate eight-day run with procedural demand |
| fleet, bays | Qualifying reputation for both fleet contracts and a separate high-budget fixture serving every one of the 102 charger bays |

The separate `kilowatt-tycoon-video` repository holds the finished films, scripts, camera takes and offline edits. Open its `index.html` to watch the films or `CLIPS.md` to rebuild them. Doc interrupts a theft at bay 03 in `projects/work-order` (*Bon de travail*). The AI calls Doc back to bay 04 in `projects/service-shift` (*My Replacement*).

With FFmpeg installed, use these scripts to capture the native game at 1080p and 30 fps. Temporary frames are removed after encoding.

| Script | Output under `v2/captures/` | Footage |
| --- | --- | --- |
| `v2/tools/record-operators.sh` | `operators.mp4` | The picker, turntables, twelve detail views and station visits |
| `v2/tools/record-frostpeak.sh --film` | `frostpeak/frostpeak-film-en.mp4` | The Off-Season with captions and stereo sound. Add `--locale fr-CA` for Québec French |
| `v2/tools/record-neighborhoods.sh` | `neighborhoods.mp4` | Twenty-one moving photo-mode shots, three per site |
| `v2/tools/record-route.sh people` | `people.mp4` | Silent close-ups of gestures, grips, rolling shoes and the station crowd |
| `v2/tools/record-route.sh` | `driver.mp4` | A complete customer visit |
| `v2/tools/record-route.sh connectors` | `connectors.mp4` | Handling clips for cars, trucks, two-wheelers, boats, heavy equipment and snowmobiles |
| `v2/tools/record-route.sh marina` | `marina.mp4` | A speedboat approach, docking, connection, rocking at berth and departure, followed by a camper visit |
| `v2/tools/record-route.sh marina-rescue` | `marina-rescue.mp4` | Two stuck plugs, first on a moving boat and then on a camper. Follow both from the initial tug to the return of the lead. |
| `v2/tools/record-route.sh mallard` | `mallard.mp4` | A continuous camera move past the bill, crown, cheeks and full suit |
| `v2/tools/record-route.sh garage` | `garage.mp4` | From the work order through the first customer, with mechanical sound |
| `v2/tools/record-route.sh garage-cart` | `garage-cart.mp4` | Two cable repairs, one spare and a trip back to the locker |
| `v2/tools/record-route.sh garage-rack` | `garage-rack.mp4` | Reset and replace P2, change cable A, check the live meter and hand the bay back to a paying customer |
| `v2/tools/record-route.sh hero` | `hero.mp4` | Guard duty, an interrupted attack, cable damage, DIY repairs and dispatch |
| `v2/tools/record-route.sh theft` | `theft.mp4` | Follow Copper Jack from the first sparks through the pickup and escape, then inspect the empty holster and the exposed copper left behind. |
| `v2/tools/record-route.sh prevention` | `prevention.mp4` | Send the hero during a theft, watch the thief flee without the cable and check the intact lead and green Ready light. |
| `v2/tools/record-route.sh work-order` | `work-order.mp4` | Render the silent 15-second scene for *Bon de travail*. Doc interrupts a theft, the cutters fall and the thief takes off. This staged shoot uses its own camera and props. |
| `v2/tools/record-route.sh cut` | `cut.mp4` | Follow the grinder through the cut, then see the hanger take up slack and inspect both exposed ends. |
| `v2/tools/record-route.sh inspection` | `inspection.mp4` | AC and DC pinouts, a J1772 plug on a combo inlet, contact sequence, cutaway, sample wear and paid replacement using a dispenser with prior cycles |
| `v2/tools/record-route.sh jam` | `jam.mp4` | A worn plug sticks on removal. The driver signals for help, the player sends a hero, and the driver returns the lead. |
| `v2/tools/record-route.sh jam-guard` | `jam-guard.mp4` | The driver greets a hero on guard, then needs that hero’s help to get going again. |
| `v2/tools/record-route.sh jam-tech` | `jam-tech.mp4` | A technician takes the handle, presses the latch and steps aside for the driver. |
| `v2/tools/record-route.sh jam-overview` | `jam-overview.mp4` | Watch the operator respond and the lock fill and open from the station view. |
| `KW_HERO=ant v2/tools/record-route.sh jam` | `jam-ant.mp4` | Ant receives a request for help, walks to the vehicle and frees the latch. Use `KW_HERO=mallard` for Mallard. |
| `v2/tools/record-tour.sh` | `tour.mp4` | Four stops followed by incidents and emergency response |

The Mallard portrait is silent. The route recordings include the same mechanical cues as the close-up view. The recorder mixes them at 48 kHz against the captured frames without recording the desktop or microphone. The wear and repair fixtures seed service history in disposable test stations. The jam fixtures also force a stuck lock at the end of their one paid visit.

To regenerate transparent charger icons, run `cargo v2 --verify-3d --catalog-assets`. Run `cargo v2 --verify-3d --catalog-addons` to render the power equipment, amenities, security and RF models. The full images go to [v2/art/addons](art/addons). Both menus use the smaller [catalog images](../assets/ui/catalog).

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
