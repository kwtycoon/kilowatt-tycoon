# Network control and host operations

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

This catalog covers the game boundary. Host equipment and protocol work belongs to the [network interface](../NETWORK_INTERFACE.md). The game runs in every tab. One shared company advances independently of the camera. [Session](../../src/network.rs) holds each tab’s view and pending input. The [deck](../../v2/live/deck/network.rs) shows ownership where solo speed controls normally sit. The [private host](../CONNECTED_PLAY.md) decides who can see or operate the network. A request to take control is available to an eligible observer and does not grant control by itself.

## One controller across every site

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Check the displayed station before submitting | Sites | Local | View | Required | Bind to the last displayed subscription, authority revision, site and installation. Drop a late click after handoff, reconnect or replacement, but keep clicks across routine meter changes. This check never grants permission. | [Ui.StationInput](../../src/ui/station_input.rs), [Fn.remember](../../src/ui/station_input.rs), [Fn.StationInput.act](../../src/ui/station_input.rs) |
| See the controller | Session | Read | View | Required | Show Connecting, Disconnected, Unclaimed, In control or the current owner's display name. Two tabs belonging to one user are different connections. Only one can have yours set. | [Ui.Session](../../src/network.rs), [Ui.Control](../../crates/kwt-company/src/player.rs), [Fn.readings](../../v2/live/deck/network.rs), Grant.Owner |
| See why a change is unavailable | Session | Read | View | Required | The drawer and purchase preview show View only, Offline or Station only when appropriate. Management settings, prices and quotes remain visible without authority. | [Fn.station_restriction](../../src/ui/station_input.rs) |
| Take control or request it | Session | Host | Host | Required | For an eligible non-owner without a pending request, submit against the displayed revision. Show Requested until the host replies. Simultaneous claims must produce one owner. | Control.Request, Grant.Control |
| Give control to the requester | Session | Host | Host | Required | Only the owner may approve the requester shown at that revision. Invalidate the old grant everywhere. Continue the same visits, work and simulation. | Control.Handoff |
| Release control | Session | Host | Host | Required | Only the owner may give it up. The host chooses the next state. Keep the company running even when no one is in control. | Control.Release, Grant.Release |
| Check grant changes | Session | Host | Host | Required | Bind the request to the state painted on the button. The host checks sender, revision and requester. A different request, handoff or disconnection invalidates outstanding input. | Intent.Control, [Ui.Binding](../../v2/live/deck/network.rs), [Fn.press](../../v2/live/deck/network.rs) |
| Join, resync or accept a tick | Session | Read | Routed | Required | Use a full snapshot on entry, subscription change or restore. Reset interpolation and grants, retain a still-visible site, and require strictly increasing ticks for subsequent pushes. | [Fn.snapshot](../../v2/live/network/web.rs) |
| Receive ownership | Session | Host | Host | Required | Install a fresh per-connection grant after a full snapshot. Reject a stale revision or ownership with no owner. A changed revision clears queued actions. | [Fn.control](../../v2/live/network/web.rs) |
| Interpolate | Session | Local | View | Required | Use the last two snapshots for display. No local tick, extra settlement or additional passenger admission follows from a redraw. | [Fn.present](../../v2/live/network/web.rs) |
| Disconnect | Session | Local | View | Required | Show the last confirmed frame and disable writes. Discard pending input. Rejoin with a full frame and grant before enabling any new writes. | [Fn.disconnect](../../v2/live/network/web.rs) |
| Send player changes | Session | Host | Host | Required | Drain the bounded queue with its revision. Use corresponding request numbers for tab-specific outcomes. The host checks sender, grant and scope, and applies each command once. | [Fn.take_intents](../../v2/live/network/web.rs), Intent.Command |


## Other entry points into the same simulation

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Apply a station input | Integration | Host | Host | Required | The trusted Network API routes to one site. Player operations go through the narrower Game.Operate allowlist and their individual object rules. | Network.Site |
| Change local time offset | Integration | Host | Host | Required | Use the engine's validated offset and preserve tick continuity. A client timezone change has no effect on station time. | Input.ZoneChange |
| Set a direct flat price | Integration | Host | Host | Required | This trusted input accepts $0.10–2.00 and updates the campaign's flat value when applied through Company. The regular Pricing controls have their own rule set. | Input.Price |
| Inject a fault | Integration | Internal | Internal | Required | Scenario setup requires a healthy idle cabinet. The game exposes fault response separately. | Input.Fault |
| Inject a jam | Integration | Internal | Internal | Required | Scenario setup can jam an active connector. The player can only respond through supported service actions. | Input.Jam |
| Create work order | Integration | Host | Host | Required | Use the network order ID, site, outlet, incident and priority. The player entry point is the dispatch action in Operations. | Network.Order |
| Schedule an existing order | Integration | Host | Host | Required | Check order ID, revision and optional window against the shared schedule before booking. A second tab cannot dispatch the same work again. | Network.Dispatch |
| Register a fleet contract | Integration | Host | Host | Required | Define a contract with its energy commitment. The in-game fleet offer, acceptance and reporting flow is tracked separately. | Network.Contract |
| Book fleet work | Integration | Host | Host | Required | Check booking ID, eligible sites, deadline, energy and terms. Do not confuse creating a booking with the player accepting an offer. | Network.Fleet |
| Add a driver | Integration | Host | Host | Required | Check tick, site, visit, energy and the car's battery. A host may ask only for a connector; KWT chooses the rest from its vehicle catalog and reports the driver it sends. KWT drives, parks and charges the car; repeating the same queued arrival applies once. Never offered to players. | Network.Arrive |
| Queue a fault | Integration | Host | Host | Required | Check tick and installed charger. When due it is a normal fault of its type, with OCPP reports, restarts and repairs; repeating the same queued fault applies once, and one that cannot happen is reported as skipped. Never offered to players. | Network.Fault |
| Drain the network | Integration | Host | Host | Required | Trusted lifecycle operation to wind down new traffic. Leaving a tab, failing a login or opening an ordinary menu must never initiate it. | Network.Drain |
| Address equipment from a host | Integration | Host | Host | Required | The server’s [typed operations](../../crates/kwt-server/src/command.rs) apply to a named network and a stable target. The HUD must only expose the actions that the game supports for that target. A host method never grants a player permission. | Network.Operate |

## Trusted operations and in-game equivalents

These are the server's stable operations. The embedding page forwards player commands through the game's checked path. A matching verb here never authorizes a browser to issue a trusted operation directly.

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Authorize a contact | Integration | Host | Host | Required | Match the visit and connector attempt. The regular inspector offers Admit and Decline for supervised contact. | Operation.Authorize |
| Start a connected visit | Integration | Host | Host | Required | The named visit must be physically connected. Admission remains part of the simulation. Do not spawn another visit. | Operation.Start |
| Pause or resume a session | Integration | Host | Host | Required | Match the session before changing its power hold. Drop the hold on meter close. | Operation.SetSuspended |
| Stop a session | Integration | Host | Host | Required | Target the specific open session. An old Stop cannot affect the next vehicle. | Operation.Stop |
| Set or clear an outlet ceiling | Integration | Host | Host | Required | Address a stable charger with optional kW and expiry. The regular inspector supports limited presets and adjustments. | Operation.Limit |
| Set or clear an external ceiling | Integration | Host | Host | Required | Bind the stable charger and a named source. Reserve operator for the game. Changing or clearing a source leaves the other ceilings in place. The lowest active limit applies. | Operation.Constraint |
| Set or clear a session ceiling | Integration | Host | Host | Required | Bind the source and limit to the open sale. Refuse a late change after the driver leaves, including a clear targeting the next driver. | Operation.SessionConstraint |
| Set availability | Integration | Host | Host | Required | Target the equipment, preserving any in-progress withdrawal until complete. | Operation.Availability |
| Isolate equipment | Integration | Host | Host | Required | Open or close a single cabinet or a site main. Enforce service holds and keep all operator and protocol constraints. | Operation.Breaker, Operation.MainBreaker |
| Cycle station or EVSE power | Integration | Host | Host | Required | Restart a named cabinet immediately or when idle. A physical disconnect overrides a pending restart. Indexed power cycles are private to the host. | Operation.PowerCycle, Input.PowerCycle |
| Reset the charger | Integration | Host | Host | Required | Match installed equipment. The regular inspector also validates fault context and current incident. | Operation.Reset |
| Unlock a connector | Integration | Host | Host | Required | Name the actual attempt. Confirm physical release. A successful request alone does not prove the lead is free. | Operation.Unlock |
| Hold a charger | Integration | Host | Host | Required | Bind a reservation ID, eligible visit and expiry tick to a physical charger. Fleet scheduling has its own business rules. | Operation.Reserve |
| Move or extend a hold | Integration | Host | Host | Required | Match the live reservation and both charger IDs at the same site. Change the hold atomically. A stale request cannot recreate a cancelled hold or reserve a replacement charger. | Operation.ReplaceReservation |
| Cancel the hold | Integration | Host | Host | Required | Check charger and reservation ID. A replacement reservation must survive an older cancellation. | Operation.CancelReservation |
| Set or clear a site import limit | Integration | Host | Host | Required | Preserve the utility and operator ceilings and their expiries separately. Binding a player input selects only the operator limit. A zero limit prevents purchases from the grid. | Operation.Import, Operation.OperatorImport |
| Replace a tariff | Integration | Host | Host | Required | Change the named site's tariff. In the game use the current mode, field and direction through Pricing. | Operation.SetTariff |

## Request outcomes

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Applied | Session | Read | Routed | Required | Match the tab-local request. Confirm the command, then show values from the company observation. | Outcome.Applied |
| Pending | Session | Read | Routed | Required | Keep the original contact, session, withdrawal or service attempt bound until its observed physical result or a terminal reply. | Outcome.Pending |
| Rejected | Session | Read | Routed | Required | Keep the last confirmed state. Show the reason to the originating tab and record the refusal locally. Ignore late results after handoff, resync or disconnection. | Outcome.Rejected |
