# The same game in solo and connected play

Use the [control inventory](controls/README.md) to find a player action, the [object rules](controls/objects.md) to decide who may perform it and the [connected game guide](CONNECTED_PLAY.md) for the host boundary. The [v2.0 scope](V2_RELEASE_PLAN.md#connected-scope-for-v20) distinguishes required behavior from solo and deferred work. The inventory describes today's coverage. The checks below define what to verify before calling an area complete.

## Compare the same saved station

A different company can make the same HUD look like a different game. For example, an expanded QuickCharge Express in Explore can have eight cabinets, Mallard and a morning grid event. The Express network starter has two cabinets. The browser test starts it at noon. A different lot, operator, incident, demand, sun position or camera changes the picture.

For a visual comparison, record the build, viewport, display scale, graphics quality, map revision, edited lot, installed equipment, hero, clock, weather, traffic, open alerts and camera. Compare the same station and moment in both tabs. For solo, match these conditions where possible. A starter screenshot cannot establish saved-company parity.

| Keep the same | Expected differences |
| --- | --- |
| Game canvas, camera, hero rig, equipment, bottom dock, inspector, Manage, Upgrades, reports, notification history and menu layout | The top bar shows network ownership in place of local time controls. Shared time runs while a tab reads a menu. |
| Station readings, selection, navigation, help, local preferences, previews and prices | A viewer can inspect any permitted site. Only the controlling connection can submit company changes. |
| Stored company and station state after a rejoin | A tab can keep its own camera, selected site and read state. Local save, load, restart and speed controls are solo actions. |

## Route a control once

```mermaid
flowchart LR
    Entry["Button, shortcut, touch or notice"] --> Decision{"What changes?"}
    Decision -->|View or draft| Local["This tab"]
    Decision -->|Reading| Fact["Current company or displayed observation"]
    Decision -->|Company| Target["Object, action, offer and current context"]
    Target -->|Solo| LocalGame["Existing game rule"]
    Target -->|Connected| Bound["Displayed site, equipment and grant"]
    Bound --> Host["Host validates connection and revision"]
    Host --> Company["Company validates and advances"]
    LocalGame --> View["Regular game HUD"]
    Fact --> View
    Local --> View
    Company -->|Observation and ordered events| View
```

Choose the object from the consequence. A notification can navigate locally, request a change to a cabinet or expose an achievement. The bell owns reading and dismissal. The cabinet or award owns the resulting game action. A menu cannot grant control.

* [StationInput](../src/ui/station_input.rs) checks the last displayed grant, connection generation, site and installation for ordinary game writes. A meter update alone keeps the target valid. A new owner, site, subscription or unrelated refit requires a fresh presentation. A [drag](CONNECTED_PLAY.md#concurrent-edits-and-retries) can continue through its own confirmed refits. The authoritative game and host still perform their checks.
* [Charger controls](../v2/live/inspect/network.rs) bind to the selected entity, installation and grant. Admit and Decline target a specific fitted contact without an open session. Stop needs the same contact and open session. A ceiling belongs to the equipment and can persist across vehicles. Test an operator cap of 60 kW with a concurrent 40 kW external cap. Both tabs should see the lower ceiling, and clearing the operator cap must leave it in force.
* [Ownership](../v2/live/deck/network.rs) covers the entire network. Taking control, handing it off or releasing it is a host request. A revision change discards stale queued actions. Additional tabs may inspect while a request is outstanding.
* [Menu](../v2/live/menu.rs) keeps device preferences local. [Notification shortcuts](../src/ui/toast/feed.rs) check their subject. Observers can review power settings. Controllers can accept a still-active offer. [Command feedback](../src/network/feedback.rs) tracks each request in the originating tab until the host or the station reports its outcome.

## Acceptance scenarios

Run each applicable row in solo, in the connected controller and from another tab of the same user or a second viewer. Repeat a write after switching sites, changing controller or replacing the subject. A stale action must have no effect on the replacement. Check keyboard, pointer and touch entry where they exist.

| Area | Exercise | Evidence required |
| --- | --- | --- |
| [Navigation and clock](controls/navigation.md) | Open Manage, reports, Controls, ledger, photo and the site picker. Change units, audio and music. Press Escape with a tool or menu open. | One visible layer handles input. No click reaches the lot underneath. A new reading and control handoff arrive during the menu. Only solo can pause or change speed. |
| [Locations and building](controls/building.md) | Preview, rotate where supported, place, drag, cancel, sell, rebuild on the same pad, then rejoin. Test cabling, barriers, amenities, finish and swivel options. | Per-tab drafts, one cash change per accepted purchase, correct equipment and reachability in both tabs. A prior occupant or held pointer cannot sell the replacement. |
| [Upgrades and add-ons](controls/building.md#upgrades) | Compare a locked offer, open the prerequisite, buy Dynamic Pricing, then repeat from a stale preview and a viewer. Check RF coverage, marketing and timed boosts. Try direct security purchases. | One debit and unlock at the right site. Verify the advertised change in behavior. No observer purchase. Security systems, cable guards, Firewall and SOC are solo offers only.
| [Pricing](controls/station.md) | Change Flat, TOU-Linked, Cost-Plus and Surge. Reach each bound, try crossing minimum and maximum and meter a visit across a tariff boundary. | Price shown in the inspector, price applied to each interval, receipt and ledger agree. Test a price override. Editing one site cannot change another. |
| [Power and costs](controls/station.md) | Test outlet, operator and utility limits. Switch sites across a forecast change. Check battery and solar modes, export, maintenance and warranty. Trigger a power suggestion, then change sites. | Distinguish kW, Wh, kVA and money. Match weather and local daylight to output and storage. Show pending changes until confirmed. Verify measured power, energy balance, bill and separate expiries. |
| [Operations](controls/operations.md) | Inspect a supervised contact. Admit, suspend, resume, stop or decline. Switch views, disconnect, restore mid-charge and fit the next driver. | Stable network, charger, attempt, visit and session where present. One admission and one receipt. No interpolated meter, duplicate settlement or stale Stop on a new visit. |
| [Incidents and hero](controls/hero.md) | Send the selected site's hero, inspect advice, guard, restock, dispatch a technician, repair and rejoin. Repeat on a second lot. | Correct hero, quote, parts, location, route, progress and cost. One controller across all heroes. No independent hero simulation in a tab. |
| [Service](controls/garage.md) | Open Garage and select a unit. Watch a trapped driver, assign the operator or call a technician. Hand off and restore during work. In solo also quote, reserve, replace a component and cancel or return. | Both connected roles see the crew, queue, inspector and release progress. One responder, one release and one applicable charge. A connected inspection cannot start a workshop job or pause time.
| [Notices](controls/notifications.md) | Create and resolve a fault between two observations. Join late. Dismiss in one tab. Follow a link after a refit. | Detected incidents appear once in the right history. Hidden cards wait. Read state is local. No duplicate card from resync, stale action or unreported auto-repair. |
| [Business](controls/business.md) | Compare receipts, idle fees, ad revenue, repair invoices and utility bills. Run a visit across UTC midnight. Exercise fleet and return offers, rewards and day review in solo. | Both tabs see the same confirmed balances. Credit each day’s delivered energy once. Restore cannot repeat a receipt, reward or charge. A report never drives the clock.
| [Company and browser](controls/campaign.md) | Join an existing company, reconnect after a missed update, open browser help and [protocol tools](controls/browser.md). | No local company replacement or hidden gameplay loop. Host-only and solo-only operations have clear availability. Never expose credentials in the game. |

## Manage station

* [Strategy controls](../crates/kwt-company/src/resources/strategy/controls.rs) define the labels, bounds, prerequisites and adjustments for both modes. The station owns pricing, running costs and power policy. A completed charge locks the [idle rate](../crates/kwt-engine/src/charger/idle.rs) until unplugging. At $0.75 per minute, 90 seconds adds $1.13 once, including across a restore.
* [Activity](../crates/kwt-company/src/company/activity.rs) records station events and service transitions. The game [projects them](../src/network/notices.rs) into the ordinary bell and cards. An existing event can populate history on join without announcing it again. Reading, dismissal and rejected commands stay local.
* Connected Garage opens the crew, service queue and equipment list. Selecting a charger uses the regular inspector, hero and technician controls. The hands-on [Garage](controls/garage.md) workshop stays solo. Sharing it would require persistent job steps, tool state, reservations and parts.
* [Notifications](controls/notifications.md) tracks which events the company generates. Solo-only incidents and host storage failures still need an authoritative source. [Business and progression](controls/business.md) lists the remaining work outside Manage.

## Verification and maintenance

* [Pricing and power tests](../v2/tests/pricing-3d.mjs) compare a solar forecast, stored energy, export and earnings through a host restart. They check both weather tooltips and a second site in another time zone. The grid test exercises operator presets, utility limits, handoff and actual AC and DC readings.
* [Placement](../v2/tests/placement-3d.mjs) follows a drag across confirmed installation changes. The [cart test](../v2/tests/service-3d.mjs) covers a miss, parking, a repair and a return to the locker.
* The [inventory check](../tests/control_inventory.rs) verifies bindings, ownership, status and release scope for the catalog. It cannot infer pricing semantics or evaluate visual parity. Run `cargo test --locked --test control_inventory -- --nocapture` to see current counts and find the remaining required gaps by name.
* [Session tests](../src/network/tests.rs) cover authority, interpolation, malformed frames and between-frame alerts. [Company tests](../crates/kwt-company/src/company/tests.rs) cover actual edits, money, hero, pricing and restoration. [Station input tests](../src/ui/station_input.rs) exercise clicks across changes of role, site, equipment and subscription.
* The [service tests](../v2/tests/service-3d.mjs) exercise a trapped customer, local Watch, control transfer, conflicting help requests, restoration during work and a single release and invoice. They also cover Hero view, walking, running, pointer steering and losing control while moving. The [catalog tests](../src/ui/sidebar/mod.rs) compare offers in both modes. The [company tests](../crates/kwt-company/src/company/tests.rs) check security refusals, purchases, resale, marketing, timed demand and midnight credits.
* The [two-tab test](../v2/tests/network-3d.mjs) loads the regular browser game and the real Wasm company. It checks the drawer, inspector and menu at desktop and compact window sizes, sends a price change, purchases Dynamic Pricing, directs a second hero and verifies the current contact through a handoff and a restore. It also exercises all Manage entries, private refusals, idle billing at unplug and a repair on a second lot. Follow [the build and test instructions](CONNECTED_PLAY.md#verification). The browser runner supplies observations, permissions and input. No SaaS code or credentials are needed.
* Use the [solo exploration tests](../v2/tests/explore-3d.mjs) for a baseline. The [Frostpeak tests](../v2/tests/frostpeak-3d.mjs) check mouse and touch entry from a rehearsal into the ordinary HUD, and the [schedule tests](../v2/live/schedule_test.rs) catch ordering conflicts without a GPU. Also compare touch screens, keyboard shortcuts, long company or player names, mixed equipment and multiple sites with the same label before shipping.

For each new command, add a row in the owning catalog, register its source if needed, and cover acceptance, refusal, handoff and restore. Add an alias to the existing row when a new shortcut leads to the same decision. Keep counters and gap totals out of hand-maintained checklists.
