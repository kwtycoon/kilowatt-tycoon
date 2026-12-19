# The same game in solo and connected play

Use the [control inventory](controls/README.md) to find a player action, the [object rules](controls/objects.md) to decide who may perform it and the [connected game guide](CONNECTED_PLAY.md) for the host boundary. The inventory describes today's coverage. The checks below define what to verify before calling an area complete.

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

* [StationInput](../src/ui/station_input.rs) checks the last displayed grant, connection generation, site and installation for ordinary game writes. A meter update alone keeps the target valid. A new owner, site, subscription or installation requires a fresh presentation. The authoritative game and host still perform their checks.
* [Charger controls](../v2/live/inspect/network.rs) bind to the selected entity, installation and grant. Admit and Decline target a specific fitted contact without an open session. Stop needs the same contact and open session. A ceiling belongs to the equipment and can persist across vehicles. Test an operator cap of 60 kW with a concurrent 40 kW external cap. Both tabs should see the lower ceiling, and clearing the operator cap must leave it in force.
* [Ownership](../v2/live/deck/network.rs) covers the entire network. Taking control, handing it off or releasing it is a host request. A revision change discards stale queued actions. Additional tabs may inspect while a request is outstanding.
* [Menu](../v2/live/menu.rs) keeps device preferences local. [Notification shortcuts](../src/ui/toast/feed.rs) check their subject. Observers can review power settings. Controllers can accept a still-active offer. [Command feedback](../src/network/feedback.rs) tracks each request in the originating tab until the host or the station reports its outcome.

## Acceptance scenarios

Run each applicable row in solo, in the connected controller and from another tab of the same user or a second viewer. Repeat a write after switching sites, changing controller or replacing the subject. A stale action must have no effect on the replacement. Check keyboard, pointer and touch entry where they exist.

| Area | Exercise | Evidence required |
| --- | --- | --- |
| [Navigation and clock](controls/navigation.md) | Open Manage, reports, Controls, ledger, photo and the site picker. Change units, audio and music. Press Escape with a tool or menu open. | One visible layer handles input. No click reaches the lot underneath. A new reading and control handoff arrive during the menu. Only solo can pause or change speed. |
| [Locations and building](controls/building.md) | Preview, rotate where supported, place, drag, cancel, sell, rebuild on the same pad, then rejoin. Test cabling, barriers, amenities, finish and swivel options. | Per-tab drafts, one cash change per accepted purchase, correct equipment and reachability in both tabs. A prior occupant or held pointer cannot sell the replacement. |
| [Upgrades and add-ons](controls/building.md#upgrades) | Compare a locked offer, open the prerequisite, purchase Dynamic Pricing, then repeat from a stale preview and a viewer. | Current balance and price are visible to both. One debit, one unlock, no observer purchase and no change at a different station. Verify the effect as well as the flag. |
| [Pricing](controls/station.md) | Change Flat, TOU-Linked, Cost-Plus and Surge. Reach each bound, try crossing minimum and maximum and meter a visit across a tariff boundary. | Price shown in the inspector, price applied to each interval, receipt and ledger agree. Test a price override. Editing one site cannot change another. |
| [Power and costs](controls/station.md) | Test a real outlet cap, import limit, battery and solar modes, export, maintenance and warranty. Trigger a power suggestion, then change sites. | Distinguish kW, Wh, kVA and money. Show a pending change until there is a physical outcome. Verify measured power, storage, energy balance, bill and expiry. |
| [Operations](controls/operations.md) | Inspect a supervised contact. Admit, suspend, resume, stop or decline. Switch views, disconnect, restore mid-charge and fit the next driver. | Stable network, charger, attempt, visit and session where present. One admission and one receipt. No interpolated meter, duplicate settlement or stale Stop on a new visit. |
| [Incidents and hero](controls/hero.md) | Send the selected site's hero, inspect advice, guard, restock, dispatch a technician, repair and rejoin. Repeat on a second lot. | Correct hero, quote, parts, location, route, progress and cost. One controller across all heroes. No independent hero simulation in a tab. |
| [Service](controls/garage.md) | Open a quote, reserve, work on a lead, replace a component, cancel or return and transfer control mid-job. | One job with a stable subject, stage, tool, reservation, inventory and final charge. Until supported, explain the solo limitation and omit the dead shortcut. |
| [Notices](controls/notifications.md) | Create and resolve a fault between two observations. Join late. Dismiss in one tab. Follow a link after a refit. | Detected incidents appear once in the right history. Hidden cards wait. Read state is local. No duplicate card from resync, stale action or unreported auto-repair. |
| [Business](controls/business.md) | Compare station and company totals, bills, fleet and return offers, rewards, day close and a visit crossing midnight. | Posts, commitments, progress and report periods survive restore once. A report never drives the clock. |
| [Company and browser](controls/campaign.md) | Join an existing company, reconnect after a missed update, open browser help and [protocol tools](controls/browser.md). | No local company replacement or hidden gameplay loop. Host-only and solo-only operations have clear availability. Never expose credentials in the game. |

## Manage station

* [Strategy controls](../crates/kwt-company/src/resources/strategy/controls.rs) define the labels, bounds, prerequisites and adjustments for both modes. The station owns pricing, running costs and power policy. A completed charge locks the [idle rate](../crates/kwt-engine/src/charger/idle.rs) until unplugging. At $0.75 per minute, 90 seconds adds $1.13 once, including across a restore.
* [Activity](../crates/kwt-company/src/company/activity.rs) records station events and service transitions. The game [projects them](../src/network/notices.rs) into the ordinary bell and cards. An existing event can populate history on join without announcing it again. Reading, dismissal and rejected commands stay local.
* Connected Garage opens the crew, service queue and equipment list. Selecting a charger uses the regular inspector, hero and technician controls. The hands-on [Garage](controls/garage.md) workshop stays solo. Sharing it would require persistent job steps, tool state, reservations and parts.
* [Notifications](controls/notifications.md) tracks which events the company generates. Solo-only incidents and host storage failures still need an authoritative source. [Business and progression](controls/business.md) lists the remaining work outside Manage.

## Verification and maintenance

* [Inventory check](../tests/control_inventory.rs) verifies bindings, ownership and status for the catalog. It cannot infer pricing semantics or evaluate visual parity. Run `cargo test --locked --test control_inventory -- --nocapture` to see current counts.
* [Session tests](../src/network/tests.rs) cover authority, interpolation, malformed frames and between-frame alerts. [Company tests](../crates/kwt-company/src/company/tests.rs) cover actual edits, money, hero, pricing and restoration. [Station input tests](../src/ui/station_input.rs) exercise clicks across changes of role, site, equipment and subscription.
* The [two-tab test](../v2/tests/network-3d.mjs) loads the regular browser game and the real Wasm company. It checks the drawer, inspector and menu at desktop and compact window sizes, sends a price change, purchases Dynamic Pricing, directs a second hero and verifies the current contact through a handoff and a restore. It also exercises all Manage entries, private refusals, idle billing at unplug and a repair on a second lot. Follow [the build and test instructions](CONNECTED_PLAY.md#verification). The browser runner supplies observations, permissions and input. No SaaS code or credentials are needed.
* Use the [solo exploration tests](../v2/tests/explore-3d.mjs) for a baseline. The [Frostpeak tests](../v2/tests/frostpeak-3d.mjs) check mouse and touch entry from a rehearsal into the ordinary HUD, and the [schedule tests](../v2/live/schedule_test.rs) catch ordering conflicts without a GPU. Also compare touch screens, keyboard shortcuts, long company or player names, mixed equipment and multiple sites with the same label before shipping.

For each new command, add a row in the owning catalog, register its source if needed, and cover acceptance, refusal, handoff and restore. Add an alias to the existing row when a new shortcut leads to the same decision. Keep counters and gap totals out of hand-maintained checklists.
