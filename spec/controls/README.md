# Game controls and connected play

Start here when adding a button, shortcut, status, notification or interaction. **Open the same game surface in both modes. Decide what a player can do from the object, the operation and the current situation.** A different camera, input device or route into a panel cannot change permission. The inventory includes the regular 3D game, shared 2D panels, browser controls and the boundaries with the host.

## Find a control

| Player task | Catalog |
| --- | --- |
| Start, continue, select an operator, learn, save, recover or play a challenge | [Company and onboarding](campaign.md) |
| Navigate the HUD, use the camera and follow mode, change units, sound and time | [HUD and preferences](navigation.md) |
| Choose a site, place or sell equipment, select wiring, buy add-ons or unlock upgrades | [Locations, Build and Upgrades](building.md) |
| Set rates, manage demand, batteries, solar, costs and warranty, inspect energy and tariffs | [Pricing, power and costs](station.md) |
| Read operations, change traffic, inspect a charger, control an attempt, respond to a fault or dispatch | [Operations and equipment](operations.md) |
| Select a contextual action, move the hero, guard, repair, move a cart or restock | [Hero and parts](hero.md) |
| Choose a service job, operate tools, work on equipment and resume or close a job | [Garage](garage.md) |
| Read, dismiss or act on notices, respond to grid events, see tips and achievements | [Notifications and progression](notifications.md) |
| Review the ledger, bookings, fleet, rankings, reporting periods and company outcomes | [Business and reports](business.md) |
| Launch in the browser, use F2, trace a visit, analyze or export | [Browser surfaces](browser.md) |
| Join, inspect ownership, request control, hand off or reconnect | [Connections and authority](network.md) |

[Object policies](objects.md) give the stable target and checks. The [source index](sources.md) resolves prefixes to the original declarations. [Parity checks](../HUD_PARITY.md) describe the expected player experience and what has actually been tested. [Connected play](../CONNECTED_PLAY.md) describes the game integration.

## Who can do what?

One connection controls **the entire network**, including all sites and the hero stationed at each site. Everyone with access can inspect the sites they can see. People can watch different lots at the same tick. A second tab starts as a separate connection even for the same person.

| Access | Solo | Connected controller | Connected observer |
| --- | --- | --- | --- |
| Local | Available in this view | Available in this tab | Available in this tab |
| Read | Local company | Published facts within scope | Same facts within scope |
| Write | Apply if game rules permit | Submit if current grant and game rules permit | Inspect the offer and its reason. Request control to act |
| Auto | Simulation resolves once | Shared company resolves once | Observe the same result |
| Solo | Local lifecycle or time control | No shared equivalent | No shared equivalent |
| Host | No hosted decision | Host validates identity, scope, request and revision | May request control where eligible |
| Internal | No ordinary command | No ordinary command | No ordinary command |

**Access** describes who acts. **Today** describes the current connected path. **Release** records the [v2.0 decision](../V2_RELEASE_PLAN.md#connected-scope-for-v20). A row can group aliases or alternatives sharing one decision. The count includes individual fields, outcomes and internal controls.

| Release | What to verify |
| --- | --- |
| Required | Prove the connected behavior on the supported lots. For Host and Internal rows verify the boundary, including refusal of player input. A Partial or Gap here needs work even when other controls in the panel pass. |
| Solo | Keep the local behavior in solo play. Joining a network must skip local startup, saves and speed controls. Private telemetry stays with the host. |
| [NET-008](../V2_RELEASE_PLAN.md#deferred-work) | Full campaign, additional properties and hands-on workshop. Keep the connected service queue, inspector, field work, dispatch and actual financial effects of all supported actions. |
| [NET-010](../V2_RELEASE_PLAN.md#deferred-work) | Theft, attacks and their defenses. Preserve connected radio and maintenance controls. |

Test the absence or explained restriction of deferred and solo actions in connected play. An old button, key, gesture or notification must never update a local copy or spend shared cash. Use [the acceptance scenarios](../HUD_PARITY.md#acceptance-scenarios) for each applicable role. Count a behavior as verified only after checking its confirmed outcome.

| Today | How to read it |
| --- | --- |
| View | The surface or local behavior is shared. See the individual reading or write for its own support. |
| Routed | The game has an authoritative path for this action or reading. Verify the applicable scenarios before relying on full parity. |
| Partial | Some data, checks, effects or presentation are missing. The row identifies what to verify. |
| Gap | The connected build lacks the relevant path. A solo-only producer, a disabled subsystem or an empty page can cause this. |
| Guarded | A deferred purchase is excluded from connected offers and the company explicitly rejects a direct command. |
| Local risk | A handler or confirmation could imply a change to the shared company after modifying only this tab. Prioritize these paths. |
| Solo, Host, Internal | Intentional ownership or visibility boundary. |

## A change has one owner

1. **Resolve the object.** A tap, shortcut or notification selects the same operation. For instance, Manage → Pricing opens locally. The + beside price per kWh targets the displayed site's pricing policy. The same + beside maintenance targets costs.
2. **Build the offer from current facts.** Show visibility, current value, permitted range, prerequisites, cost and the reason if disabled. The hero's H prompt resolves to a particular task and subject. The physical charger contact also matters. A seated visit awaiting permission, an active sale and a disconnected driver have different valid operations.
3. **Check again at execution.** Solo uses the game rule immediately. In connected play, bind to the displayed target and grant. The host checks the sender. The authoritative game rechecks ownership of the equipment, current mode, funds, actor, occupancy and expiry as applicable.
4. **Show the confirmed result.** Open panels can react instantly to local input. Prices, cash, progress, power, inventory and settlements come from the owning simulation. A pending request is never a completed operation. Recompute or dismiss stale offers after handoff, site change or reconnect.

Keep the game UI in the game crate and `v2/live`. Leave renderer details, input bindings, preferences, locks and host routing out of `kwt-engine`.

## Maintaining the inventory

1. Change the original control or typed action first. Prefer an existing handler. Add an enum family to [sources.md](sources.md) only when a new family appears. A prefix denotes one enum in one file.
2. Update the relevant seven-column table. Assign each source binding once. Group entry points only if they share the same decision. Use a second row if reading and changing, or choosing and buying, require different access. Record release scope separately from implementation and cite a deferred task ID for deferred work.
3. Record the actual guard and consequence, including unlock, alternative input, cancellation and stale state when applicable. Document unexposed branches as Internal. Add a scenario to [parity checks](../HUD_PARITY.md) or extend a linked test.
4. Link each required title once in the [evidence index](../HUD_EVIDENCE.md). Group titles with ` · ` when they share a check. Include the relevant roles, the result to verify and a link to the browser test, native test or harness.
5. Run the inventory check from the repository root, then run the affected checks. The inventory also runs with the workspace tests in `make verify-release`.

```sh
cargo test --locked --test control_inventory -- --nocapture
```

The [check](../../tests/inventory/control_inventory.rs) reads the actual source files across build configurations. It checks registered enum variants, common new control-family names, button components, direct Rust input handlers, the web message dispatcher, protocol choices and static HTML buttons and form fields. It rejects duplicate assignments, stale direct links, missing bindings, invalid objects and incompatible access/status combinations. Each required control must have an implementation and evidence entry. Removing a link, leaving a required control partial or orphaning an old title fails this check. The check verifies links and scope. Run the linked tests to verify the results.

Give static buttons and form fields in `index.html` unique IDs and reference them as `Html.id`. Link each catalog from this page. Use the same seven-column header, unique control names within a file, one physical line per table row and commas between source bindings. The check also rejects an unlisted or empty catalog. Keep the inventory in these files. Any visual summary is a snapshot.

**Review still matters.** A renamed label, a changed price step, a new branch in an existing handler, a macro-generated input, a dynamically inserted browser control or a change to activation conditions may leave the same source identifiers. Review those changes against the table and exercise the behavior in the game. A passing inventory test checks coverage and consistency. Only a behavior test can establish that a specific player action works.
