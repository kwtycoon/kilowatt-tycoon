# Network identity, commands and events

Use one [`Network`](../crates/kwt-server/src/network.rs) per running network. For the full game, create a [`Company`](../crates/kwt-company/src/company.rs) instead. It owns that same network plus company accounts, construction rules, pricing controls, upgrades and one Hero per location. Step and checkpoint the owner only. The game and any adapter read from the **same** simulation.

The host owns access checks, network-wide control grants, scheduling, persistence, retries and transport. None of the identifiers below confer permission. The [game bridge](CONNECTED_PLAY.md) keeps camera movement, interpolation and local inspection on the client.

## Charging protocols

The adapters ([kwt-ocpp](../crates/kwt-ocpp/src/lib.rs), [kwt-ocpi](../crates/kwt-ocpi/src/lib.rs), [kwt-openadr](../crates/kwt-openadr/src/lib.rs)) turn protocol messages into the typed operations below and keep their own checkpoints. Keep one set beside the authoritative Company, whatever the number of tabs. A connected browser only reads game snapshots and sends player actions. The solo game uses the same adapters against a local CSMS, eMSP and feed. [PROTOCOL_SUPPORT](PROTOCOL_SUPPORT.md) lists what each one supports, and [the Company guide](PROTOCOL_INTEGRATION.md) shows how to attach them.

## Who decides

The host authorizes every player command and every [adapter request](PROTOCOL_INTEGRATION.md#authority-and-outcomes). The site simulation checks it again at the next completed tick. A browser can request an action but cannot report that a car has parked, seated a connector or left a bay.

| Decision | Who writes it | Rule |
| --- | --- | --- |
| Contact, faults and delivery | The site simulation | No power before the connector is seated and the visit is admitted. No command bypasses isolation, an open breaker or a technician hold. A remote stop ends energy but can't move the car; the bay stays held until the lead is released and the car drives out. |
| Admission on a `supervised` site | One authority: the CSMS over OCPP, the eMSP over OCPI, or the host's own `authorize` | Only a driver who is already plugged in can be admitted. A late or mismatched approval has no effect. See [choosing the admission authority](PROTOCOL_INTEGRATION.md#ocpi-230-per-network). |
| Charger output | Player or host, a CSMS profile, OCPI profiles and driver preferences | Each source owns one named ceiling. The lowest active ceiling applies. Clearing one leaves the others. |
| Site import | The utility over OpenADR (`import`) and the operator or player (`operator_import`) | The lower active ceiling applies at the site meter. |
| Inventory and tariffs | Player or host | The OCPI adapter publishes them. A partner that receives a tariff cannot edit it. |
| Repairs and dispatch | Player or host | The network assigns one technician across sites. The site performs the repair and releases the bay. |

The simulated driver token (`VID:<vehicle>`) is visible to observers and kept in exports. It identifies a car or a remote start and grants no console permission.

## Names and lifetimes

Supply a durable, unique `NetworkId` to `Network::with_id` or `Company::with_id`. The `new` constructors use `"local"` for reproducible single-network tools. Store IDs together with the network ID. They are scoped to that network.

| [Type](../crates/kwt-server/src/identity.rs) | Lifetime |
| --- | --- |
| `LocationId` | The configured nonzero site number, also used by the engine and game. |
| `ChargerId` | A location and increasing installation serial. Selling a unit retires its ID permanently, even if the same model goes back on the same pad. |
| `EvseId` | One independently metered EVSE per current cabinet, numbered 1. |
| `ConnectorId` | A one-based physical lead number within the EVSE. Multiple leads can share one EVSE. |
| `AttemptId` | A connector and the cabinet's fitting counter. A refused contact can end without a charging session. |
| `SessionId` | A charger and a serial allocated when the engine starts charging. Suspension, resumption, a power limit or restoring a checkpoint keeps the same session. |

Use `network.locations()` for named locations, tariffs and live outlets, `network.equipment()` for typed inventory and `network.outlet(charger_id)` for current status, register, limits, reservations and physical contact. A `Contact` binds a site-local visit to its attempt, `connected_tick` and optional session. It remains available during physical release. Check `charging` to distinguish a live session from a closed one whose connector is still seated. The zero-based outlet index, game entity, vehicle name and display label are local implementation details.

A `supervised` site can expire unanswered contacts with [`admission_timeout_ticks`](PROTOCOL_INTEGRATION.md#start-a-company).

## Submit commands between fixed steps

The trusted Rust entry point is `network.execute(&command)` or `company.execute(&command)`. Use `Command::Operate` for [operations](../crates/kwt-server/src/command.rs). For JSON, `Command::from_json` also handles fractional limits and tariffs. For example, a trusted host can submit this command to the named network after the first step has installed equipment.

```json
{
  "type": "operate",
  "network_id": "fleet-west",
  "operation": {
    "kind": "limit",
    "charger": { "location": 1, "serial": 1 },
    "kw": 60,
    "until": null
  }
}
```

`CommandOutcome` contains `tick`, `event_cursor`, `status` and an optional rejection `reason`. An `applied` setting is committed. Delivery follows the next physical step. A `pending` operation was accepted and its physical result follows in the event stream. A `rejected` operation did not commit. Invalid JSON or an unknown command shape fails decoding. The host correlates requests and responses. Existing local `apply` callers still receive success or a rejection reason.

| Operation | Physical effect |
| --- | --- |
| `authorize` | Approve or decline a supervised, seated visit by attempt and visit. A decline sends the driver through normal release. |
| `start` | Request admission of that same named, connected visit. Starting never creates a vehicle or bypasses service holds. Unsupervised sites already start automatically. |
| `set_suspended` | Set `suspended` to true or false for the exact `session`. A pause holds power at zero and keeps the meter open. After 120 consecutive game seconds below 0.1 kW the driver leaves and pays for energy already delivered. Resume preserves other ceilings, which can still prevent delivery. Duplicate settings and commands for retired sessions are rejected. |
| `stop` | Interrupt the matching active session using the engine's settlement and release path. |
| `limit` | Set an outlet ceiling. Zero is a cap. Null clears it. Optional `until` is an exclusive tick boundary. |
| `import`, `operator_import` | Set the utility or operator ceiling at a site's AC meter in kW. The lower active ceiling applies. Each source has an independent optional `until` tick. Zero blocks purchases and null clears only the named source. A player’s `Input::Import` always binds to `operator_import`. |
| `availability` | Withdraw or enable a charger. Withdrawal lets an active visit release before the cabinet becomes disabled. |
| `breaker` | Set `open` on one installed `charger`. Opening cuts its supply immediately, including during a charge. |
| `main_breaker` | Set `open` at a `location`. The main feeds every charger at that site, including new installations. Each branch keeps its own handle setting. |
| `power_cycle` | Trusted host only. Request a reset by `charger` and `mode`. See [reset timing](PROTOCOL_INTEGRATION.md#power-loss-and-resets). |
| `reset` | Reboot an idle charger subject to its [link](RF.md), service holds, fault eligibility and cooldown. |
| `unlock` | Release an unpowered seated attempt through the normal connector stroke. An energized, jammed or isolated lead cannot be forcibly freed. |
| `reserve`, `cancel_reservation` | Hold an available charger for a named visit until contact, cancellation or expiry. A hold uses a host-supplied reservation ID and an exclusive tick. It affects actual bay selection and queue promotion. |
| `replace_reservation` | Renew or move a hold within a site. Supply the original `charger`, the full `expected` reservation, the `target` charger and the new `until` tick. The original survives a stale request, an unavailable target or a conflicting bay assignment. |
| `constraint` | Apply or clear a named outlet ceiling. The effective limit is the lowest active ceiling across sources. The `operator` name and `session:` prefix have dedicated operations. |
| `session_constraint` | Apply or clear a ceiling for one active `session`. The server prefixes the source with `session:` and removes it at settlement. OCPI uses `ocpi` for profiles and `ocpi-preferences` for driver preferences. |
| `set_tariff` | Validate and commit the site's full pricing configuration. Existing game pricing adjustments use this path too. |

A player's command goes to `company.execute_game` or `company.execute_json` after the host verifies the authenticated connection and current control revision. The game binds the visible network ID, site, installation revision and equipment ID to its existing action. The company validates all targets again, applies game rules and routes shared operations to the network. Player input cannot issue scenario commands or arbitrary trusted operations. Preserve the envelope when forwarding it.

## Consume a consistent stream

Each site publishes the [engine forecast](CONNECTED_PLAY.md#weather-and-power) in `weather`, including `current_weather`, the base `temperature_f` and two upcoming conditions in `forecast`. The same frame carries both `import_limits.utility` and `import_limits.operator`. Each is null or a kW ceiling with an optional expiry tick. Read `import_limit_kw` for the effective ceiling and `grid.current_kw` for measured purchases.

Read `main_breaker_open` on the site and `breaker_open` on each outlet for the handle positions. Read `isolated` for actual loss of supply, including a timed reset. Read `offline` for a [lost radio link](RF.md), which leaves the power on. An outlet's `restart` is null, waiting for release or cycling until a simulation tick. A manual opening cancels any scheduled return. Repeating the same handle setting has no effect. Closing the main checks all affected branches for service holds before restoring any of them.

A `breaker_changed` transition identifies the handle by charger ID, or null for the main. A `charger_power_changed` transition carries the affected installation, `powered` and optional reset mode. If a breaker opens during a reset, a second one without a mode follows. Loss of supply zeros delivery immediately and revokes pending admission. The next physical step settles an interrupted sale once, even if the breaker closed again in the same tick. A close preserves withdrawal and power limits. The site's upstream solar and battery controls remain independent.

A `charger_link_changed` transition carries the charger ID and `online`. The sale goes on, but the charger's [OCPP connection](PROTOCOL_INTEGRATION.md#lost-radio-links) closes. A site outage sends one for every charger.

1. Read `snapshot_for(include)` at join time and record `network_id` and `event_cursor`. A subscriber that needs the initial installation events can read from cursor zero while it is retained.
2. Advance the owner with `step()` at 30 ticks per simulated second. Each step runs every site, even if a subscriber sees just one. Commands between steps can emit multiple events at the same tick.
3. Call `events_since(after)` or `events_for(after, include)` on the network, available as `company.network()` for the game. An [`EventBatch`](../crates/kwt-server/src/events.rs) covers `(after, through]` and names the network. Each event has a sequence, completed simulation tick, location and typed transition. Use sequence for order. Advance to `through` even when filtering leaves an empty batch.
4. For a game client use `snapshot_since(after, include)` on its owner to attach the matching batch to a complete frame. Alternatively attach the corresponding batch as `transitions` on the host. Use that client's last **delivered** cursor if intermediate frames were skipped. Deliver advancing ticks with `networkSnapshot(json, false)`. A snapshot without the batch still updates the view but cannot show transient service notifications.
5. Persist each consumer's cursor only after handling the batch. Readers do not consume one another's events. Re-reading the same cursor is safe. Deduplicate external effects by network ID and sequence.

The journal retains the latest 4,096 events including meter updates. A future or expired cursor returns `CursorError` with the requested, oldest available and current cursors. On a gap, subscription change or reconnect, replace the game view with a full snapshot via `networkSnapshot(json, true)` and renew the control grant. Joining does not replay stale notifications. A consumer needing longer retention must copy the events to its own durable storage.

Transitions include equipment installation and removal, status, radio links, physical contact and disconnect, authorization, session start, suspension, resume and stop, meter changes, faults raised, detected and cleared, resets, limits, availability, reservations and tariffs. Meter readings carry both cumulative installation Wh and delivered session Wh. They and the session start also carry `soc_percent`, the battery level the car reports to the charger in whole percent. An automatic repair can raise and clear a fault in the same tick. The game shows alarms on detection and only announces a repair if the fault was reported. The legacy site-local `events` array is a vehicle trace for the last step only.

Each `meter_updated` transition carries the applied interval `rate.price_per_kwh` and `rate.mode`. A contracted price has no retail mode. A standalone closing observation can have no new rate. [Charge reconciliation](PROTOCOL_INTEGRATION.md#reconcile-a-charge) covers unit conversions, precision, separate idle charges and the difference between a zero-price CDR and a paid receipt.

## Restore and verify

Every full or filtered frame carries the same [UTC clock](PROTOCOL_INTEGRATION.md#follow-utc-or-replay-the-same-run). Use `Network::with_epoch` or `Company::with_epoch` for explicit origins. Derive the next wake from `clock().next_tick_ms` and service `ticks_due(unix_ms)` in bounded batches. Each site exposes `utc_offset_seconds` and `local_seconds`. Client frame validation rejects inconsistent local time, a mismatched UTC day or an epoch change without resync. New networks use [realistic demand](PROTOCOL_INTEGRATION.md#configure-demand). Use `Config::accelerated` for the short test waves.

Checkpoint the owner between completed ticks. Restore with the matching `Network::restore` or `Company::restore`. Persist the checkpoint and the host's corresponding consumer state together. The network-level `delivered_wh` field always sums the lifetime meter readings of every installation, including retired equipment and sites outside the current view. The checkpoint includes the namespace, installation and session counters, active attempts and permits, meter registers, holds, ordered history and cursor. Restore validates the saved layout revision, equipment, occupants and history before returning the replacement world. It emits no synthetic installation, admission or sale.

Only the current format, [`Network::CHECKPOINT_VERSION`](../crates/kwt-server/src/checkpoint.rs), restores. It keeps breaker positions, pending restarts, tick zero in UTC, each site's offset, traffic profile, demand settings, session pauses and separate power limits. A work order names the exact installed charger. Each station checkpoint ([`StationCheckpoint::VERSION`](../crates/kwt-engine/src/headless/station/checkpoint.rs)) keeps its own forecast and operating policy. The game also needs the Company checkpoint, which includes the response schedule for transformer fires. [Compatibility and upgrades](PROTOCOL_INTEGRATION.md#compatibility-and-upgrades) lists the current numbers. Restore a complete group with its matching runtime.

Run these from the workspace root with the [matching Wasm tools](../tools/network/README.md#run-the-network-without-a-filesystem).

```sh
cargo test --locked -p kwt-server
cargo test --locked --features v2,headless --lib network::
sh tools/network/test-wasm.sh
sh tools/network/test-company.sh
```

The [public API test](../crates/kwt-server/tests/network/network_api.rs) follows two drivers through one charger, restores the world and checks that a late command cannot affect the next visit.

The [network guest](../crates/kwt-server/examples/wasm_network.rs) and [company guest](../examples/wasm_company.rs) are test consumers. Both expose `events_since(BigInt(cursor))` and return JSON. The company guest's `execute` takes a player action. Its separate `operate` entry point is for trusted host operations only. Keep it private to the host.

### Try a command across a Wasm restart

Given the initialized `GameCompany` binding, this example checkpoints immediately after a command. The restored company retains the change and its event even though no physical step has elapsed since the command.

```js
const sites = [{
  site: 1, layout: "Express", seed: 42, utc_offset_seconds: 0,
  supervised: false, random_faults: false
}]
const company = GameCompany.live("fleet-west", Date.now(), JSON.stringify(sites))
const before = JSON.parse(company.advance(1))
const charger = before.sites[0].outlets[0].charger_id
const result = JSON.parse(company.operate(JSON.stringify({
  type: "operate", network_id: before.network_id,
  operation: { kind: "limit", charger, kw: 60 }
})))
if (result.status === "rejected") throw new Error(result.reason)
const saved = company.checkpoint()
company.free()

const restored = GameCompany.restore(saved)
const baseline = JSON.parse(restored.advance(0))
const batch = JSON.parse(restored.events_since(BigInt(before.event_cursor)))
console.log(baseline.tick, baseline.sites[0].outlets[0].limit, batch.events)
restored.free()
```

Expect tick 1, a 60 kW limit and a single `limit_changed` event. A host can read the same saved cursor independently for every consumer. The [company test](../tools/network/company.mjs) also compares a continuously running company against repeated restores in fresh Wasm instances.
