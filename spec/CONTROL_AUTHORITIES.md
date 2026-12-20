# Control authorities for virtual chargers

**Design and local pilot · v2 design baseline `a265a27` · [run the pilot](../tools/network/README.md)**

The game is the first consumer of [`kwt-engine`](SIMULATION_ENGINE.md#crate-boundaries). The same Bevy simulation decides where vehicles are, which bays they occupy and whether contact is ready. Keep decisions local for the [one-site proof](NETWORK_SIMULATOR.md#one-site-proof) and [ten-site benchmark](NETWORK_SIMULATOR.md#ten-site-benchmark). At E7 test limits and admission in memory before connecting a CSMS.

## Current pilot

The [operator service](../tools/network/server.py) checks the role and effective control preset before accepting a command. The [adapter](../tools/network/stations.py) correlates physical attempts, backend IDs and retries. [Site validation](../crates/kwt-server/src/control.rs) runs again at a completed tick boundary. Live sockets are opt-in. The [protocol guide](../tools/network/README.md#authority) lists the exact supported subsets.

| Scope | Current writer | Behavior |
| --- | --- | --- |
| Contact, faults and delivery | Site world | No start or power before successful fitting and admission. |
| Station output | Operator in local mode, CSMS in connected modes | One station-wide ceiling in kW, with a separate expiry. |
| Utility import | [OpenADR VEN](../tools/network/openadr.py) | Targeted real kW at the site meter, constrained independently of station ceilings and service kVA. |
| Inventory and tariffs | Local operator | The [OCPI adapter](../tools/network/inventory.py) publishes a read-only CPO view and stages partner pulls separately. |
| Order and dispatch | Dispatcher, operator or admin | [Service events](../tools/network/work.py) have a durable cursor. The network assigns one worker. The site controls repair and release. |

The simulated driver token is visible to observers and retained in exports. It identifies a vehicle or a remote start. It grants no console permissions. The station associates a remote token with the current physical attempt only. [Examples](../tools/network/README.md#follow-a-driver) show how to correlate the two wire formats.

## What v2 does today

- [`driver_arrival_system`, `queue_assignment_system` and `frustrated_driver_system`](../src/systems/driver.rs) share `Connections::start`. Without an outlet controller they keep the offline decision and original schedule positions.
- [`action_system`](../src/systems/actions.rs) applies cooldowns, success rolls and fault effects. Keep the [player's request and result](../src/events/mod.rs) separate from a protocol acknowledgement.
- [OCPP generation](../src/ocpp/message_gen.rs) simulates both peers and generates transaction IDs. `OCPP_ENDPOINT` streams records. The [native reader](../src/ocpp/connection.rs) discards inbound traffic. [OCPI generation](../src/ocpi/message_gen.rs) also includes synthetic exchanges. Keep these feeds for gameplay and exports.

## Responsibilities by crate

| Owner | First responsibility | Later responsibility |
| --- | --- | --- |
| `kilowatt_tycoon` | Preserve v2 input, schedule and local decisions. Call each extracted rule once. | Render the shared simulation, handle local player input and retain synthetic feeds without requiring an endpoint. |
| `kwt-engine` | Run the [shared site rules and Bevy movement](SIMULATION_ENGINE.md#crate-boundaries), including contact, admission, energy and repair time. | Expose the same physical state and measured outcomes to an independent host. |
| `kwt-server` and its Python adapter | Drive the same schedule without a window at the [proposed fixed step](SIMULATION_ENGINE.md#continuous-time). | Own credentials, OCPP and OCPI messages, backend IDs, retries and deadlines. Route commands and publish snapshots. |

Keep each boundary as small as its caller needs. E2 requires a function call. At E7 an in-memory test can supply a limit or admission result without a protocol stack. Keep wire types, polling and network I/O outside the simulation. Every adapter must use the energy measured by the engine.

## Decision scope

Decide who supplies each input and which part of the [simulation](SIMULATION_ENGINE.md#network-and-site-ownership) validates and applies it. The table describes the eventual choices. Implement each independently.

| Capability | Configurable decision source | Network responsibility | Site responsibility |
| --- | --- | --- | --- |
| Traffic and contact | Local demand or a scenario specifies arrival at the entrance | Route the arrival to a site | Plan and drive the route, queue, park, handle the connector and clear the bay |
| Charging | Local policy or CSMS | Bind the station to a backend and route commands to its installation | Check physical readiness and permission, deliver power and close the meter |
| Energy management | Site strategy, CSMS profile or energy management system (EMS) | Select the allowed source and its scope | Apply the ceiling alongside physical limits and allocate power among bays |
| Pricing | Local strategy or designated CPO | Distribute versioned offers to covered sites | Apply effective retail prices while preserving contracted rates |
| Fleet | Built-in contract policy or a future fleet dispatcher | Allocate each booking once and account for contract performance | Admit the assigned vehicle, meter its visit and report the outcome |
| Maintenance | Local detection rules or work order partner | Correlate orders with reported incidents | Detect the fault, enforce isolation and validate work |
| Dispatch | Local rules or external dispatcher | Approve a trip against an open order | Confirm the incident still needs service |
| Scheduling | Simulated scheduler or workforce management system | Reserve one qualified worker and time window across all sites | Receive the technician, perform the repair and report release |
| Accounting | Simulation | Post each billable result once and reconcile cash | Calculate receipts, utility periods and local costs |

For example, a charging station management system (CSMS) can authorize starts while an EMS supplies limits and a maintenance partner approves dispatches. Reject a profile from a source that does not own limits. No controller can bypass isolation, a breaker trip or a technician hold.

## Operating presets

The [browser handoff](BROWSER_VIEWER.md#ownership) can read a snapshot from any preset that publishes the pilot's OCPI objects. A CSMS can supply the same fields from its own API. The browser plays an independent copy. Its actions have no authority over the source network.

| Preset | Admission and transaction identity | Other decisions |
| --- | --- | --- |
| Standalone | Keep local start rules and synthetic IDs. The campaign always defaults here. | Existing pricing, power allocation, player actions and repair rules. |
| Hybrid with live OCPP | Local policy admits the token. Wait for the CSMS start result and transaction ID before delivery. | Accept external power limits. Availability, reset, pricing and dispatch stay local by default. |
| CSMS-managed | Require external authorization and an accepted start for the pilot. | The CSMS may request limits, availability and reset. Pricing and field service have independent owners. |

A direct controller can supply only a power ceiling with local transactions. That case needs no OCPP connection. Live peers use real time. Recorded decisions can run at scripted speed.

### Configuration rules

- Set defaults for the network. Permit local overrides at site and station level. Show the effective source and offline behavior to operators. Reject unsupported combinations or two writers for the same decision.
- Pin the source and identity mapping for an active outlet transaction. Drain that station before changing its backend or connector mapping. A policy change cannot reassign an active transaction, a technician or a company ledger.
- Keep retail tariff revisions separate from authorization. Price delivered energy under the effective retail offer or the vehicle's [contracted fleet rate](../src/resources/fleet.rs). Designate one charge point operator (CPO) to publish roaming data. Receiving a tariff through OCPI gives a partner no authority to edit it.

## Physical readiness

A scenario can introduce a vehicle at the entrance. The [movement systems](../crates/kwt-engine/src/traffic.rs) determine when it reaches the bay. The [connector operation](../crates/kwt-engine/src/handling.rs) determines when it can draw power and when the driver can leave. The server advances both with zero viewers. A browser can request an action but cannot report that a vehicle has parked, seated a connector or cleared a space.

| Observed state | What the simulation permits | Check with external control |
| --- | --- | --- |
| Driving or waiting | Reserve a destination. Keep the vehicle in traffic. | Reject a start for an absent or unconnected vehicle. A withdrawn bay triggers local reassignment or waiting. |
| Parked and fitting | Hold the bay through approach and insertion. Keep power at zero. | An early approval cannot complete physical contact. If the attempt is cancelled, simulate the return path. |
| Seated | Begin delivery only when the current attempt has permission, the equipment is safe and the site has allocated power. | A delayed approval for the wrong driver, outlet or lead has no effect. |
| Stopping or stuck | Stop energy independently of occupancy. Hold the bay until the connector is released, the driver returns and the vehicle clears it. | A remote stop cannot remove the car. A stuck connector still requires the appropriate intervention. |

At E5 check those physical transitions under local control. At E7 repeat with delayed approval, withdrawal, a denied start and a remote stop. Inspect event order and measured Wh. Later, repeat while a viewer joins, changes camera and disconnects. No viewer action may advance handling or alter a visit's timing.

## Charging admission

At E7 consolidate the three start paths **before accepting external authorization**. Each caller reads the shared [physical state](#physical-readiness). The decision returns permission, a wait or a refusal. Preserve each caller's scheduling phase, movement and queue handling. Apply the result once per attempt.

| Path in [v2](../src/systems/driver.rs) | Local behavior to preserve | Connected test |
| --- | --- | --- |
| Arrival | A ready vehicle can start before dispatch in the same update. | Delay approval. Confirm zero delivery and that other vehicles can use the available power. |
| Queue promotion | A driver at a waiting tile must travel to the bay and finish fitting. A seated driver can start after dispatch. | Repeated updates issue one pending request. Denial starts normal unplugging and departure. |
| Recovery | A driver can resume after repair or move to a compatible replacement with prior energy intact. | A late approval for the old installation cannot start the replacement. |

First route all three through one immediate local decision. Run the [regression checks](SIMULATION_ENGINE.md#regression-checks) before adding a pending state. In connected mode reserve the bay and hold the plug while waiting. Keep `is_charging` false and withhold requested power until admission. Pending time has a deadline separate from the existing zero-power patience timer.

Recheck installation, lead, physical contact, outstanding attempt and authority at application time. A still-valid open transaction on the same outlet may resume once. A closed transaction or changed outlet requires a new attempt and a fresh meter baseline. A remote start must find a compatible connected vehicle and follow these same checks.

## Power limits

Today [`power_dispatch_system`](../src/systems/power_dispatch.rs) derives `Charger::profile_kw` from the cabinet's electrical path. [`ocpp_charging_profile_system`](../src/ocpp/message_gen.rs) represents that ceiling as a synthetic `SetChargingProfile` exchange. Preserve that field and transcript for the game. Store a received profile separately.

1. Start E7 with an optional ceiling in kW supplied in memory. Absence leaves local allocation unchanged. Zero is a real limit on an admitted transaction. Clearing or expiring one limit recomputes any remaining ceiling.
2. Clamp the customer offer after density and weather adjustments and before battery acceptance, the fractional final step and allocation of shared capacity. Keep conversion losses, hardware ratings, grid limits, storage and the separate Garage test load intact.
3. [Charging](../src/systems/driver.rs) meters actual delivery. [Utility billing](../src/systems/utility_billing.rs) consumes the interval. A profile cannot write a meter or overwrite the vehicle's request.
4. After those tests pass, translate the first station-wide profile from watts in the native adapter. Validate scope, validity and units there. A [two-lead cabinet](../src/ocpp/ports_registry.rs) has one shared outlet. Reject ambiguous targeting. A limit for its idle lead cannot throttle the active lead.

First compare the no-limit case against the [v2 traces](../tests/gameplay/energy_trace_test.rs). Then test zero, clearing, expiry, taper, density above 100%, isolation, shared capacity and repeated charger names at different sites. The [final-interval calculation](SIMULATION_ENGINE.md#first-extraction) still limits energy after the cap and battery acceptance.

## Live session lifecycle

The native pilot connects through [OCPP 2.0.1](../tools/network/ocpp201.py) by default, with [OCPP 1.6J](../tools/network/stations.py) available explicitly. The 1.6J exchange below has one counterpart in 2.0.1, an ordered sequence of TransactionEvent messages (Started, Updated and Ended) with a persistent station-generated ID. The CSMS issues the ID in 1.6J. Keep each visit, outlet transaction and settlement distinct.

1. **Register.** Open one connection per station. Wait for accepted boot and track its heartbeat interval.
2. **Start.** Apply [admission](#charging-admission), capture the opening register and send `StartTransaction`. Bind the accepted backend ID to this outlet transaction. Denial, timeout or unplug cannot energize the vehicle.
3. **Meter.** Report the installation's opening register plus energy delivered here. Capture the driver's energy baseline on entry. Preserve both across reconnects. A vehicle arriving with 12 kWh from another cabinet and drawing 18 kWh here increases this register by 18 kWh.
4. **Stop.** On remote stop, fault, outlet change or departure, end delivery as appropriate at the next eligible boundary. Close a terminating transaction once, retaining its reason and final Wh. Send `StopTransaction` for the bound ID. A retry cannot close the next transaction.
5. **Settle and release.** Apply [`settle_meter`](../src/systems/driver.rs) at the customer's billable endpoint. Closing an outlet for transfer leaves the visit open. Preserve unpaid delivery on abandonment. Track transaction closure and physical departure separately. A scheduled withdrawal blocks new admissions and lets the current visit finish. A reset cannot clear an unresolved physical fault.

A [synthetic reporter](../src/protocol_session.rs) can recover short visits from receipts. A live adapter must preserve each outlet's own measurements even if the final receipt covers multiple outlets.

### Failure policy

| Failure | Proposed connected default |
| --- | --- |
| Boot or online authorization unavailable | Retry registration with backoff. Reject or expire new attempts that require an unavailable peer. Never synthesize success. |
| Start sent, result unknown | Keep the visit non-energized. Record an uncertain outcome and reconcile with the backend before retrying a potentially accepted start. |
| Connection lost during a confirmed session | Continue within local constraints and still-valid profiles. Expire schedules at their defined time. Honor a configured fallback ceiling if present. Buffer readings and the terminal record. |
| Physical breaker opens | Cut delivery and reject new attempts immediately. Retain the terminal register and report one `PowerLoss` after registration. A missing telemetry acknowledgment cannot hold up boot. Reconcile outstanding starts and stops by their original IDs. |
| Buffer exhausted | Preserve lifecycle records and final registers. Report sampling gaps. Block new starts if the runtime cannot retain their critical records. |
| Reconnect or restart | Restore bindings and pending operations, reconcile uncertain outcomes, and resume ordered delivery. Never invent a new remote ID or bill the same interval twice. |

If a start confirmation arrives after departure, reconcile any remote transaction without assigning it to the next vehicle. Defer offline starts and mid-transaction backend changes.

## Command and event boundary

Authenticate the sender at the adapter. Route a network commitment to the coordinator and a physical request to the site. Include the network, stable target, source, operation ID and receipt time. Include the expected revision, deadline, attempt and transaction IDs where relevant. Record the input order and applying interval. Keep protocol call IDs and connection details in the adapter. A reply can arrive during a tick. Queue it for the next eligible phase and revalidate the target there. An adapter cannot hold a mutable game world while it waits for a response.

Distinguish receipt, acceptance and observed effect. A profile can be accepted while delivery remains zero. A browser may request a CSMS-owned stop through the backend's administrative API. Only an authorized result can change the site. For repeated operation IDs scoped to tenant, network and sender, return the recorded decision for identical inputs and reject conflicting reuse. Retain this record across recovery.

### Field service authority

In E8 keep [local dispatch](../src/systems/technician/dispatch.rs) as the campaign default. Use the [network calendar](../crates/kwt-server/src/operations.rs) for external commitments and the [local queue and timers](../crates/kwt-engine/src/technician.rs) for site work. Keep partner authentication and delivery in the host's separate work order adapter. Use the [network calendar](NETWORK_SIMULATOR.md#work-orders-and-technician-visits) for reservations.

- **Intake.** The site reports an incident. A partner can request work against it. Filing an order neither creates a fault nor authorizes travel.
- **Approval.** Choose local rules or one external dispatcher per site. Prevent automatic maintenance, closing assistance and queue recovery from bypassing an appointment. Preserve local safety actions for trapped drivers.
- **Scheduling.** Start with one simulated technician. An authorized scheduler may propose a window. The network validates every reservation. During an outage honor confirmed bookings and leave undecided work pending. Audit any takeover and reject late commands from the former owner.
- **Execution.** The [site](SIMULATION_ENGINE.md#technician-visits) verifies arrival, access, work and release. Closing a ticket cannot repair equipment. If local work resolves the fault, withdraw the order and notify the partner.

Test two sites with different approvers competing for the same worker. Confirm one reservation. Replaying a release from the first job cannot free the worker during the second.

## Adapter choices and delivery order

Keep synthetic and live traffic separate by origin and direction. Never forward generated server calls or replies. Only one adapter may connect a station identity at a time.

1. Use `902058f` and `600e3b0` on `jw/ocppclient` as references for parsing, pending calls, profiles and mock tests. Check the prior single-connector assumptions, charger-only keys and unsupported remote start against current site and lead identities.
2. Exercise boot, denied starts, metering, stop, reordered replies and recovery with a loopback peer. Then repeat the [two-site integration test](NETWORK_SIMULATOR.md#two-site-integration-test) against an independent CSMS.
3. A [CSMS driver](https://github.com/ovarilo/csms-drivers) can provision test identities outside the engine. An [external charge point simulator](https://github.com/shiv3/ocpp-cp-simulator/blob/main/docs/concepts/control-plane.md) is an optional alternative if it passes inbound decisions through and uses the engine's measured power and Wh without accumulating energy twice.
