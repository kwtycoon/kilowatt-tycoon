# Kilowatt Tycoon 2 · The garage

*First playable repair and design notes · December 2026*

## Playable in 3D

Run `cargo v2 --mute` and choose **Service shift** after operator setup for a regular First Street company. **J** or **Manage → Garage** opens the selected bay or offers a job at the current property. Use `cargo v2 --garage --mute` for disposable practice. See the [first work order](v2/README.md#first-street-work-order) for controls.

**Who takes the job?** Enter puts your hero in charge of the repair. You pay for fitted parts and any mistakes. **Call technician** (T) puts a paid visit on the [shared technician queue](src/systems/technician.rs) and returns you to the station. The technician handles the entire visit and your hero stays available. The [estimate](src/systems/garage/settlement/callout.rs) caps travel, labour and parts after warranty. The bill posts once at handback. A shorter trip reduces it.

**Bring the cart.** Drag the cart to the numbered bay or choose **Bring cart**. Each property has [one cart](crates/kwt-company/src/resources/parts_cart.rs) with a cable, module, filter and field repair kit. Fitting a new part empties its bin. To refill, stow the hardware, latch the door and choose **Restock at locker** (**R**). Bring the cart back to continue the same job. The [map controls](v2/README.md#moving-the-parts-cart) also let you park or restock between visits.

**Leaving a repair.** Use **Leave repair** or **P** to see the cabinet, supply and barriers. Choose **Leave unfinished** at a clear site or **Pack up & leave** to have your hero finish the [remaining cleanup](src/systems/garage.rs) in real time. A closed panel can still have a breaker off. If a part is out, **Guide me out** highlights the hands-on steps first. The job stays unresolved and the game keeps any charges already incurred. **Stop packing** returns control to the player.

**Hero rates.** Ant, Mallard and Doc all get the same [rate card](crates/kwt-company/src/resources/technician.rs). If the hero is posted at the charger when you book, the technician charges 1.5× the usual hourly rate. If any hero has already worked on that unit, the rate is 2× even after they leave. Only the higher rate applies. The quote and receipt name the hero. Each installation remembers the last hero to work on it. Cleaning the filter, working on the rack or handling a lead counts, even on a free fix. Checking a quote or opening the door leaves the record unchanged. The rate locks at booking and applies to travel and labour before warranty. Parts keep their usual price.

**While a driver is parked**, choose **Service after visit** for a free hold until closing, or **Book technician** to authorize the job now. Both wait for the customer to finish, pay and pull clear. Only an approved job survives closing. Preventive work reserves the equipment without creating an outage ticket or awarding repair reputation. A damaged cable still uses the original fault, replacement history and repair credit.

The work order tracks the cable and power rack independently. Bay 04 begins with damaged cable A and a worn, tripped P2. Each installed drawer supplies a share of the dispenser’s output. A reset leaves wear intact. A purchased replacement changes the serial, share and conversion loss of that drawer alone. The [rack model](crates/kwt-engine/src/charger/power_rack.rs) feeds [dispatch](src/systems/power_dispatch.rs) and the energy dashboard. The load test consumes spare capacity without generating a sale. Ratings, wear thresholds, costs and hazards are game parameters.

**Intake cleaning.** Try `cargo v2 --garage --dc=350 --task=filter --mute` to take over a secured bay with the tray out. On a normal DC ticket, choose **Inspect cooling** and **Pull filter**. Tap a dark section or its meter to shake the dust loose. Swipe right to brush across all three. You can put the element back with dirt still on it. The game carries the remaining restriction into the next charge. A new element also clears embedded material. The [airflow model](crates/kwt-engine/src/charger/power_rack.rs) links that choice to module temperature, wear and available output. A held job retains the open tray, each section and any parts already paid for.

**Voltage test.** After signing the lockout tag, return to the charger and tap the rear latch or choose **Test for voltage**. The worker opens the rear hatch and checks the fixed, guarded terminals with a portable meter. The front service door stays shut. A live reading stops the test and leaves the lock and tag in place.

**Rear power bay.** The four DC series have different [rear compartments](v2/bevy/charger/garage/distribution.rs). Lift the guard to operate the same modules you can reach in the front drawers. The supply and output assemblies are inspection views. The modeled disconnect, fuse bank, contactors, pump and media board are scenery for diagnosis. See the [DC controls and prices](v2/README.md#dc-cabinets) for details.

The [simulation](src/systems/garage.rs), [on-site controls](v2/live/garage.rs), [precision work](v2/live/garage/tool.rs) and [cabinet rig](v2/bevy/charger/garage.rs) are separate so animation and cancelled gestures cannot settle a bill. The [service desk](src/systems/garage/settlement.rs) owns authorization, the installed hardware and the ledger. It shares the regular repair registry, technician, warranty and driver pipeline. Other cabinet faults still use existing service systems. Additional jobs and inventories below are design proposals.

## Original design and research

**The charger you build is the charger you open.** Choose a cable reel at purchase and it occupies a real mounting point behind the side cover. Months later, a driver reports a lead that won’t reach. Walk over, pull the lead, watch the reel bind, open the same cover and decide whether the problem is the guide, the reel or the lead. The next driver should be able to prove you fixed it.

Two features share one set of parts and one station history.

- **[Build and customize](#customization-that-changes-the-job)** · Pick a cabinet, fit compatible equipment, set the finish and preview the reach, delivered power, service access and cost at that particular bay.
- **[Diagnose and repair](#play-the-first-job)** · Read the complaint, find the right equipment on the lot, control the work area, open the cabinet, handle the parts and demonstrate that the symptom is gone. The site stays live around you.

The proposed player experience allows mistakes, skipped steps and **a complete repair with the power still on, including a risk of character death**. The real safety references below explain why the hazard matters. The fictional hardware, controls and risk model are game design. They are unsuitable as field instructions.

## Play the first job

**First Street Station, bay 04.** Someone cut lead A on a 50 kW cabinet. Lead B was used last and has 43% wear. A driver is approaching. A delivery van is charging at 05. A replacement is in the service cart. The feeder directory says 04 and 05 share a supply group, with individual branches. The numbers, panel assignments and arriving vehicles here describe a proposed test scene.

| Beat | What the player does | What changes on the lot |
| --- | --- | --- |
| Take the call | Select the damaged lead. Choose **Repair as** your hero for the hands-on steps below, or **Call technician** to delegate. | The quote shows the affected head, stock, parts and labour after coverage. A hired worker travels and works while the host manages the lot. |
| Block the station | Tap 04 to suspend assignments. Place a linked pair of barriers across the work area by dragging between two anchors. | The arriving driver joins the queue for another bay. A customer already connected retains their session and space until released. The van at 05 keeps charging. |
| Find the panel | Read the equipment tag on 04. Walk to the distribution panel and open its directory. Select a bay, an amber row switch or the main. | The preview shows the selected bays, active sessions and kW at stake. The main covers all charging bays at that property. On multi-row panels, each occupied row also has a switch. |
| Lock out and tag out | Operate the simulated disconnect. Fit the worker’s personal lock and signed tag. Return to bay 04 and choose **Test for voltage** at the rear hatch. | The lock stays on the selected lever. The worker tests the guarded terminals inside the rear compartment. Only a successful check earns **Verified**. |
| Open it | Operate the latch and swing the service door. Rotate around the hinge. Move the access shield into the parts tray. | The door takes up actual space. The display harness flexes, the seal unseats and the two lead routes become visible. The selected head pulses once. |
| Perform the repair | Follow the damaged lead to its cassette. Release its captive retainers, slide it out, compare the replacement and seat it. Restore the support, guide and shield. | The old unit stays in the tray. The replacement has a new serial. A missed guide can pinch the lead. The healthy head retains its wear. |
| Prove it | Check the tray, close the door and clear the area. Return to the panel with the lock owner for the game’s unlock and power restoration actions. Run the protected self-test and a simulated customer session on the repaired head. | Show the actual latch, power response and release. A failed test leaves the unit unavailable with a specific symptom and a way back in. |
| Reopen | Remove the barriers, restore availability and watch the next eligible driver dock. | The request resolves once. The receipt shows parts, labour, downtime, interrupted sessions and test results. The repaired lead now reaches the inlet. |

Target **45–75 seconds of active play** for a first repair and **20–35 seconds** for a practiced repeat. These are pacing goals for a compressed simulation. Spend most of that time looking, making decisions and manipulating parts. Give direct feedback on each action. Avoid repeated clicks for identical screws.

### What it feels like to open the door

The camera follows the walk from the panel. At the cabinet it moves over the worker’s shoulder, keeping the adjacent bay in view. Drag the latch or tap **Open**. The glove closes around it before the door moves. If a bollard blocks the swing, show the point of contact and how much of the cabinet is accessible. A blocked door cannot pass through a vehicle.

With the door open, show **04 · Lead A** beside the actual part. A short drag slides it to the end of its rails. An animation handles the second hand and the lift into the tray. On touch or keyboard, **Remove** performs the same movement. If a retainer is still holding it, the part rocks at that corner and the camera offers a closer look. No hidden checklist advances the job.

The player can always pull back to the lot. A small status line such as *04 unavailable · Area clear · Power unverified* stays attached to the cabinet. The cutaway below is the art reference. Only the part in focus needs a label during play.

### What the earlier game gets right

A [contemporary review of Gearhead Garage](https://forest.watch.impress.co.jp/article/2000/02/09/game69.html) describes customer complaints of varying precision, rotating the object, checking a part’s condition, taking assemblies apart and choosing what to fix or buy. Those mechanics make the player form and test a hypothesis. Here, the extra decision is **how much of a working business to interrupt**. The van at 05, the panel directory and the cost of a second visit give that decision weight.

## Four states the player can get wrong

Keep the following independent in the simulation. The UI should show a short status strip on the equipment the player is looking at.

| Question | Example state | Evidence in the scene |
| --- | --- | --- |
| Can a driver book it? | Available · draining · unavailable | Queue arrows, app listing and dispenser lamp |
| Can anyone enter the work area? | Open · partial · secured | Actual barriers, pedestrian paths, occupied spaces and door swing |
| What can supply energy? | Live · unknown · isolated, unverified · verified | Panel identity, source list, lock ownership, current verification record |
| Can it serve a customer? | Faulted · open · assembled · test failed · passed | Door, empty slots, seals, witness marks, diagnostic trace and last test |

OCPP has an operational availability command. An operator can take a station out of service through the network. Electrical isolation requires separate controls and verification. A dark display, a remote disable, a door switch and a zero-kW reading each tell the player something different. [Open Charge Alliance uptime guidance](https://openchargealliance.org/wp-content/uploads/2024/09/improving_uptime_with_ocpp_v1_3.pdf#page=18) and [OSHA electrical work practices, §1910.333](https://www.osha.gov/laws-regs/regulations/standardnumber/1910/1910.333) support this distinction.

The safety model should reflect equipment-specific instructions, authorized people, control of hazardous energy, separate verification and a controlled handback. Account for shared supplies, stored energy and any alternate sources the particular installation actually has. Solar or storage on a site alone does not establish a second path to a cabinet. Use labels and boundaries from the installed configuration. [CCOHS lockout guidance](https://www.ccohs.ca/oshanswers/hsprograms/lockout.html) and [OSHA safeguards, §1910.335](https://www.osha.gov/laws-regs/regulations/standardnumber/1910/1910.335) inform the work-area design. Local requirements and manufacturer procedures vary.

### Real time means wall-clock time

The existing [GameClock](src/resources/game_clock.rs) advances **1,440 game seconds per real second** on Normal and **2,880** on Fast. At Normal a 45-second job would consume 18 game hours. The current [connector workshop](v2/live/workshop.rs) pauses the site. The [follow camera](v2/live/handling.rs) can also slow virtual time.

- Starting an on-site job stores the prior speed and enters **Service · real time**. From dispatch through handback, one active real second advances the entire simulated company by one second. Walks, doors, tools, NPCs, charging, arrivals, labour, thermal events and hazards continue together. The time controls show the override.
- Give the simulation one clock owner. Route elapsed seconds, motion and event multipliers through it. [Power dispatch](src/systems/power_dispatch.rs) and [technician travel](src/systems/technician.rs) currently read multipliers directly. The existing drama, hacking and visual multipliers also differ. Test each time source at service speed. Suspend camera slowdown during service. Never apply the normal repair timer in parallel.
- Use active monotonic time and bounded simulation steps. Explicit pause and app suspension freeze everyone. No hidden-tab catch-up injuries. Changing the camera or closing the part tray never accelerates the job. Restore the previous speed when the last active job ends or is safely suspended. Unfinished isolation and barriers remain in the world.
- Over 45 active seconds an unaffected constant 80 kW load should deliver **1.00 kWh**. At $150/hour a billable worker accrues **$1.875** before ledger rounding. Apply existing warranty and dispatch rules once. Those numbers expose an economy issue worth playtesting. Let parts, customer disruption and repeat visits carry the early stakes. Avoid a secret accelerated invoice.

### Choices, shortcuts and death

**A live cabinet opens.** Selecting the latch on live or unverified equipment names the worker and shows what is known about the supply. An unverified state is labelled **Treat as live**. Offer **Go to panel** and a deliberate hold on **Continue live · possibly fatal**, with an accessible two-step equivalent. The warning cannot be accepted by the same click that opened it. The door travels, the same parts respond and the player can finish the job if no incident occurs. Power remains present until the simulation changes it. Automated helpers always choose the safe procedure.

**Surviving a live repair counts.** If the worker finishes with the supply still on, the game offers the same close-up inspection, startup test and handback. It omits any unlock or restoration action that has no corresponding lock or outage. The receipt records *Repaired · live exposure · isolation skipped*. If protection tripped during the job, the actual outage becomes part of the handback. Closing the door cannot reset a trip.

| Choice or error | Consequence the player can observe |
| --- | --- |
| Skip the work zone or forget to suspend assignments | A pedestrian crosses the swing area or a vehicle claims the approach. Stop, redirect them or accept damage, delay and a complaint. |
| Choose the wrong bay, a whole row or the main | The wrong stalls go dark. Interrupted drivers settle only delivered energy. The target may still be live. A lookup by the equipment tag exposes the mistake. |
| Leave out the lock, tag or check | Record exactly what is missing. An unsecured source can be restored by another action. A missing tag obscures ownership. An unverified cabinet never displays a safe badge. |
| Open or work live | Resolve exposure at meaningful actions. Outcomes include an uneventful completion, equipment damage, a protective trip, injury or a fatal incident. A successful previous action confers no immunity. |
| Guess at the diagnosis or fit a part poorly | Fitting a new B still costs money. The cut A fails its test. A missed support can cause accelerated flex wear. A trapped seal can lead to a later weather-related callback. |
| Skip the optional loaded test | The station can pass its basic startup check and still fail under the next customer’s load. Record the skipped evidence on the receipt. A known failed startup keeps the unit out of public service. |

**Risk belongs to the action, never to frame rate.** Keep the actual energy state separate from the worker’s knowledge. An intact lock with missing paperwork is a different situation from a live cabinet. Model exposure when the accessible region changes, a part is handled or energy returns during work. Store a stable action ID and its outcome before playing the animation. Reopening a menu, changing frame rate or replaying a message cannot roll the event again. Use fictional game tuning and forced outcomes in tests. Real injury rates cannot be inferred from these references.

**Proposed fatal outcome.** The exposed hero or technician dies. Cut to a wide view, stop the work, secure the area and show a non-graphic incident report with the causal chain. End the current run for either role and offer a retry from the previous morning. Preserve the company checkpoint. No disposable crew, reward for live work or graphic injury animation. The run-ending consequence is a design recommendation to playtest. [OSHA’s arc-flash overview](https://www.osha.gov/electrical/flash-hazards) documents the potential for fatal injury. Real electrical work belongs to qualified personnel using the applicable procedures.

## What is actually behind the door?

Start with two distinct constructions. A Level 2 AC pedestal supplies controlled AC to the vehicle’s onboard charger. A DC fast charger also needs off-board power conversion. A distributed installation can put that conversion in a separate power cabinet serving several dispensers. Opening a satellite should reveal a much smaller assembly than opening its parent cabinet. See [TI’s AC and DC architecture comparison, pp. 2–5](https://www.ti.com/lit/an/slla497/slla497.pdf#page=2), [TI’s AC Level 2 reference design](https://www.ti.com/tool/TIDA-010239) and [Kempower’s distributed system](https://kempower.com/america/solution/distributed-charging-systems/).

![Proposed open DC cabinet with a hinged door, service slack, rack, access shields and independent cable assemblies](spec/garage/cabinet.svg)

*Original game concept. The diagram shows physical layers and interaction targets. Its layout is fictional. It omits electrical connections and service specifications.*

### Art brief for the first DC cabinet

Use the [ABB Terra family’s illustrated internal views, §§3.3–3.4](https://library.e.abb.com/public/d1b28f938964437b8d7068b8b791f4a1/Terra%20360%20Series%202_60-Operation%20and%20installation%20manual-EN-Rev.009.pdf#page=26) for the density, proportions and variation between ratings. The [ChargePoint Express Plus specifications](https://www.chargepoint.com/en-ca/fleet-charging/stations/express-plus/specs) show how a power block differs from the dispenser at the parking space. Give kW’s cabinets their own silhouette, hardware and layout.

| Physical layer | What to model at arm’s length | What the player sees or touches |
| --- | --- | --- |
| Outer skin | Folded edges, recessed latch, hinge barrels, door stay, compression gasket, rain lip, drainage, serial plate, captive fasteners and scuffed plinth | Latch turns, gasket decompresses, door stops at the stay or an obstruction. The back face exists at every angle. |
| Inside the door | Display backplate, card reader, status-light diffuser, service label, lower trim clips, loom combs and a flexible, sleeved harness | The door harness bows around the pivot with changing slack. Opening a cover exposes its own clips. A missing clip leaves a visible loose loop. |
| Control shelf | Communications module, antenna leads, controller enclosure, auxiliary supply, labelled plug housings, low-voltage trunking and small diagnostic lamps | Compare link status and payment status. A working screen can coexist with a failed reader. The lamps reflect subsystem state. |
| Air path | Removable grille, foam seal, pleated filter, fan guards, impellers, airflow baffle, fin stacks and exhaust slots | Dust builds on the intake side. A stalled fan, choked filter and hot cable produce different evidence. Fan sound and speed track cooling demand. |
| Conversion rack | Repeated metal power cassettes, support rails, individual handles, ID labels, ejector catches, witness marks, blanking plates and a recessed backplane | Pull one cassette along its rails. The vacant slot reveals depth. A failed module reduces the available power pool only on designs that support degraded operation. |
| Metering and protection | Meter windows, protection devices, shrouded conductors, earth bonding, covers, insulated partitions, sensor housings and cable-entry glands | Read the compartment labels. A shield hides the components behind it. Sealed assemblies require a specialist or exchange. |
| Output bays | Distinct A/B circuits, guarded switching assemblies, cable cassettes, serial tags, strain reliefs, guide rollers, support line, holster sensors and latch return | Trace the chosen cable from handle to cassette. Releasing a support changes its sag. The opposite cable stays attached. |
| Optional cooling pack | Only for a compatible cooled lead. Model a pump enclosure, reservoir window, radiator, paired hoses, couplers and separate routing clips. | Animated flow and fault evidence belong to that installed option. A basic air-cooled model has a blank panel in its place. |

**Three levels of detail.** At site distance draw the closed shell and readable lights. At service distance stream in real door, rail, shield, hose, fastener and cassette meshes. At inspection distance reveal embossed markings, mould seams, cable braid, individual connector cavities, gasket compression, dust behind the filter and wear specific to the part. The work light can illuminate a dark cabinet independently of its power state. Avoid permanently glowing internals.

**Motion is part of the assembly.** Store pivot, travel limit, clearance volume, grasp points, disassembly dependencies and rest position on each handled part. Use the same hand solver as the [driver and technician](v2/live/people/hands.rs). A hand reaches the latch before it moves. A second hand supports a heavy cassette. A removed module has weight, casts a shadow and occupies a tray slot. Let players rotate it, compare the label and put the old one back. Small screws stay captive. A tray outline tells you what is still missing.

## Customization that changes the job

Use one **Configure** action on a selected charger and in the purchase preview. Start with three headings, **Appearance**, **Cable** and **Equipment**. Show the chosen part on the live model, highlight the space it consumes and put price, service downtime and the practical effect beside it. Give one reason for a blocked choice, such as *Needs the tall enclosure*. Keep a cosmetic wrap available without a maintenance call.

| Choice | Benefit and cost | Later evidence |
| --- | --- | --- |
| Finish, fascia, station number and lighting | Visual identity. Preserve mandatory status colours, contrast and legible service tags. | Scratches follow the physical panel. A replacement fascia can retain the site’s branding. |
| Lead length, support reel and guide side | Reach an awkward inlet or floating berth. Extra slack can drag or cross a walkway. | Preview a car or boat at the actual bay. Inspect the roller, jacket and strain relief where they carry the load. |
| Reinforced cable | Use the existing anti-theft price and protection. Make the jacket and support visibly different. | Theft, handling damage and contact wear remain distinct causes. No second protection bonus. |
| Reader or communications module | Change supported payment paths or connectivity within the cabinet’s catalogue. | A working network does not prove that the reader accepts a card. Keep the two tests separate. |
| Matched power pack or cooling kit | Add capacity only within the approved cabinet, supply, protection, cooling and connector limits. | A new cassette fills a real slot. A site-wide limit can still restrict delivered kW. Show the limiting component before purchase. |

[ChargePoint’s commercial AC family](https://www.chargepoint.com/en-ca/ev-chargers/cp6000) illustrates the range of mounts, port counts, cable lengths and branding a manufacturer can offer. [Kempower’s power modules](https://kempower.com/solution/power-module-for-dc-fast-chargers/) illustrate incremental DC capacity. Specific dimensions and increments belong to those products. Give the game its own compatibility table. Two cables on an existing kW charger do **not** imply two simultaneous paying customers.

### Fit the parts inside the existing models

Use the [existing exterior selection](v2/live/equipment.rs), [lead count](crates/kwt-engine/src/charger/connector.rs) and [model dimensions](v2/bevy/charger.rs) for the first release. The envelopes below come from the game. The interiors are proposed. Select by electrical family and number of leads before rating.

| Model | Current use | Width × depth × height in mm | Proposed interior |
| --- | --- | --- | --- |
| 01 | AC Level 2 | 460 × 325 × 1,490 | Shallow control and protection compartment, meter, one cable support. No DC rack. |
| **02** | **Two-lead DC through 50 kW** | **605 × 503 × 1,860** | **First playable cabinet.** Hinged front, two output cassettes and a compact conversion rack. |
| 03 | Two-lead DC above 50 through 150 kW | 785 × 620 × 2,035 | Deeper rails, expanded cooling and paired lead supports. |
| 04 | Two-lead DC over 150 kW | 810 × 650 × 2,120 | Tall power stack, larger airflow path and room for a compatible cooling pack. |
| 05 | Single-lead DC, including 100 kW | 785 × 620 × 2,035 | One output bay with its own guide. Suppress the second selectable slot even though the envelope matches 03. |

Start with finishes, labels and one alternative lead/support assembly at the current ratings. Later, share one conversion rack among multiple dispensers at Central Fleet Plaza. Draw that rack as a separate world object with a shared capacity budget and an explicit outage boundary.

## Turn complaints into diagnoses

Start with the [seven existing fault types](crates/kwt-engine/src/charger.rs). Store observed symptoms separately from suspected causes. A log code narrows the search. It cannot identify a part by itself. The [ChargeX minimum required error codes](https://inl.gov/chargex/mrec/) distinguish vehicle locking, incomplete insertion, cabinet heating and cable heating. The CX references below are diagnostic analogies for game content.

| Complaint | Evidence to look for | Job and proof |
| --- | --- | --- |
| “The session finished but I’m stuck.” | The meter closed. The latch stayed engaged. Vehicle-side locking (CX001) and incomplete insertion (CX020) are different conditions. | Use the existing on-site release. Watch the customer stow the same lead and leave. Preserve wear and charge exactly once. |
| “This cable keeps getting hot.” | Compare the A/B wear history, contact damage and load trace. CX018 describes derating and CX019 a stop. | Inspect the affected head and support. Exchange a failed assembly and test that head under simulated load. |
| “Someone cut the cable.” | Severed mesh, missing serial or damaged support. | Block the work area, replace the affected assembly, restore the guide and check its full reach and return. Keep the current theft quote. |
| “Every vehicle here is slow.” | Compare requested and allocated kW across the site. Check the supply limit, cabinet temperature (CX003), filter and installed module count. | A shared site limit may need zero parts. For a local cooling problem, restore the air path and demonstrate recovery at the same requested load. |
| “It won’t take payment.” | Distinguish an authorization timeout, a disconnected station (CX013) and reader self-test failure. | Keep a valid remote fix. Escalate a persistent reader failure to an exchange. Use a test credential and create no customer invoice. |
| “It went offline after an update.” | Compare communications, controller version and the last successful session. | Use existing remote communications or firmware recovery where appropriate. Confirm the station rejoins and accepts a test session. |
| “Protection tripped again.” | The fault may concern the vehicle, cable, cabinet or upstream equipment. A protection trip alone proves none of these causes. | Keep the affected equipment unavailable, escalate to the qualified specialist and require an explicit test result. Never use repeated resets as proof. |

A real component exchange can involve compatibility checks, access restrictions and a commissioning state. ChargePoint publishes separate [smart cable](https://docs.chargepoint.com/cpdocs-sec/content/2-ac/cp6000/svg/01-critical/rplc-the-sevc-cbls-na.htm), [payment reader](https://docs.chargepoint.com/cpdocs-sec/content/2-ac/cp6000/svg/01-critical/rplc-the-crd-rdr-na-only.htm) and [controller](https://docs.chargepoint.com/cpdocs-sec/content/2-ac/cp6000/svg/01-critical/rplc-the-ccom-eu.htm) service references. Some metered configurations involve protected seals. Treat the sealed variant as a specialist exchange. [DOE’s maintenance overview](https://afdc.energy.gov/fuels/electricity-infrastructure-maintenance-and-operation) also supports routine inspections, storing cables properly and explicit maintenance responsibilities.

## How this fits the existing engine

### Existing systems and proposed changes

| Owns | Extend | Key decision |
| --- | --- | --- |
| Installed unit | [Charger](crates/kwt-engine/src/charger.rs) and [Connectors](crates/kwt-engine/src/charger/connector.rs) | Persist an assembly revision, slot IDs, fitted part IDs, condition and cosmetics. Migrate legacy cabinets using electrical type, head count and rating. Preserve all seven contact values, latch, shell and flex per lead. |
| Electrical reach | [Site grid](crates/kwt-engine/src/grid.rs), [power map](v2/live/power_map.rs) and [dispatch](src/systems/power_dispatch.rs) | Add explicit panel, branch and equipment relationships. The drawn route is a visualization. Never infer electrical isolation from its screen position. Recompute affected loads before billing the next tick. |
| Fault and ownership | [Repair requests](crates/kwt-company/src/resources/repair_requests.rs) | Attach the job to site ID, charger ID, request ID and fault occurrence. Capture the chosen head and its part serial once. Reject stale actions if the target changed. Preventive work has a separate job ID. |
| Physical work | [Technician](src/systems/technician.rs), [hero](src/systems/technician/hero.rs) and [ServiceContact](crates/kwt-company/src/resources/technician.rs) | Extend contact from a single panel to named targets. Require the selected worker to be present at each target. A diagnostic touch can reveal evidence. Elapsed time or a second helper cannot complete an unperformed action. |
| Inspection and input | [Live workshop](v2/live/workshop.rs), [charger meshes](v2/bevy/charger.rs) and [equipment](v2/live/equipment.rs) | Keep the paused bench for learning. Open **Work on site** at the real world transform. Pick the visible component under the pointer. Support tap-to-select then tap-to-place, dragging and keyboard focus. |
| Assignment and motion | [Traffic](src/systems/northstar_movement.rs) and [site operations](spec/SPEC_OPERATIONS.md) | Reserve work space before opening a door. Exclude closed bays from new assignments, route around barriers and retain a path out. Keep the work zone separate from electrical outages. |
| Cost and completion | [Quotes and connector replacement](src/systems/charger.rs) and [shared completion](src/systems/technician/hero.rs) | Reuse quotes, warranty coverage and repair accounting. Add a parts inventory keyed by serial and job. A confirmed fitted part can cost money even when the diagnosis was wrong. Post each consumption once and resolve only after the repair passes. |
| Persistence | [Company snapshot](src/save/snapshot.rs) and [save lifecycle](src/save.rs) | The current save is a morning checkpoint. Add an explicit suspended-job record at that boundary before promising mid-job resume. Keep locks, barriers, missing parts, ownership, costs and test evidence. Rebind by stable IDs. |

**Two cases to protect.** A dual-lead charger currently has one operating state. A locked cabinet takes both leads out of service for the first implementation. Also, fault repair currently clears the last used lead on damage or theft. Bind the repair to the actual damaged head. A swap of A must leave B’s history unchanged even if B was the last one used. Route the preventive **Replace connector** action through the same job so it cannot bypass physical work or debit the ledger twice.

**Part data to author.** Each slot needs a stable name, a parent, a compatibility family, an installed transform, pick volume, movement axis, required clearances, prerequisites, hand targets and test evidence. A part carries condition and serial history. Exposed regions reference the applicable source group. Keep this data independent of Bevy entity IDs and triangle indices so mesh changes preserve saves.

**Easy actions, persistent consequences.** Offer one contextual verb at the cursor and a small tray for the selected part. Keep **Inspect**, **Move** and **Fit** reversible until the physical action commits. A missed click costs nothing. A wrong confirmed panel operation affects the addressed branch. Leaving the camera does not undo it. Record a short causal history, for example *Switched off row 2 → 05 interrupted → van left at 62%*. At closing, finish a safe handoff or keep the equipment quarantined. Clear travel and animation state without silently clearing another worker’s lock.

### First playable build

1. **Author one opening cabinet.** Give the 50 kW model a real front and back, door hardware, filter, paired cable cassettes, power rack and service tray. Place its service panel on First Street. Prove the door, harness and hands work from both sides before expanding the catalogue.
2. **Connect one real repair.** Use the existing theft event and affected head. Support taking the call, blocking a bay, selecting a branch, personal lock and tag, verification, live access, replacement, test, handback and a paying customer. Dispatch sends the technician to the same job. Let the AI handle walking and carrying. The player performs the physical repair with either character. Disable automatic completion for that job even when the camera changes sites.
3. **Close the customization loop.** Install a different guide at purchase, verify its physical effect with two inlet locations, wear it through use and service the exact assembly. Repeat at the marina with wave-driven strain.
4. **Expand by operations.** Add the narrow AC pedestal at Scooter Alley, a payment failure at QuickCharge Express and a shared cabinet outage at Central Fleet Plaza. Give every map readable panel locations, clear service paths and enough room to open the selected door.

### Acceptance scenes before calling it done

- **Wrong circuit.** Select the neighbouring branch with a charging customer. Only that branch loses supply. Show the interruption and preserve energy and payment already earned. The target remains live.
- **Safe and unsafe paths.** Replay the same ticket with full verification, missed isolation and deliberately live access. Force clean completion, equipment damage, injury and death in separate fixtures. A verified, unchanged boundary cannot produce an electrical exposure roll. Re-energization invalidates verification immediately.
- **Part identity.** Fit the wrong compatible assembly, fail the relevant test, recover the original and retry. Keep B at 43% after refitting the original. Charge once for each consumed part. Resolve and award reputation once, only after the final pass. A failed part stays in the tray until disposed of.
- **Real time.** Enter from Normal, Fast and a slowed follow shot. Compare delivered energy, labour and queue motion at 30 and 120 fps. Pause, resume, lose focus, switch sites and cross midnight. Nothing can expose a worker or finish a job off a paused frame.
- **Readable at play distance.** Capture the door opening, the cable support taking weight, both thumbs on the pull handles, the empty rails, the tester result and the first real customer. Repeat with a touch viewport and keyboard only. Colour alone cannot communicate danger.
- **End of shift.** Save with a branch locked and one slot empty. Restore into the next morning. The worker, tagged source, outage and removed part must agree. A new fault on the same cabinet must not inherit the old job’s successful test.

**Suggested scope decision.** Prove that one fault is enjoyable twice, once with the standard lead and once with an upgraded guide. Defer board-level repair, a full parts marketplace and random cosmetic fastener chores until that loop works.
