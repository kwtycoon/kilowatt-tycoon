# Build your first charging controller in Rust

What happens when a charger delivering 138 kW gets a 20 kW limit? Run one visit at Quick Charge Express. Your application decides whether to admit the driver and how much power to allow. Kilowatt Tycoon (KWT) moves the car, connects the cable and meters what the vehicle actually receives.

![Your application runs KWT and exchanges events and commands with your adapter. The game UI is optional.](../artwork/kwt-own-host.svg)

## Run one visit

The [controller](../crates/kwt-server/examples/controller.rs) and the simulation run in one process. You only need Rust 1.97.1 or newer and a checkout of this branch. From the repository root, run

```sh
cargo run --locked -p kwt-server --example controller
```

```text
visit-00000 plugged in at 0 kW. Authorizing this attempt.
Delivering 138.0 kW. Requesting a 20 kW cap.
Now delivering 20.0 kW. Meter advanced from 1.28 to 1.46 Wh.
At 83.3 s the session ended with 350.00 Wh delivered.
```

**Try changing `CAP_KW` to `40.0` and run it again.** The driver still needs 350 Wh, but the session now ends 51.9 seconds into the simulation. The clock includes the drive to the bay and the time to plug in.

To use your own Rust project, copy [controller.rs](../crates/kwt-server/examples/controller.rs) into `src/main.rs` and add [`kwt-server` as a dependency](../tools/network/README.md#embed-the-simulation-in-rust) from the same revision. Maps are bundled.

## Where your decisions go

The [station example](../crates/kwt-engine/examples/station.rs) advances the physical simulation one step at a time. Wrapping a single site in `kwt_server::Network` gives your application an ordered event stream and a place to submit commands between steps.

```rust
let mut network = Network::new(vec![Config {
    supervised: true,
    arrivals_until: 1,
    ..Config::accelerated(1, Layout::Express)
}])?;
```

This traffic preset generates one arrival at tick zero. Supervision holds the vehicle at zero power until your controller responds. The example runs as fast as possible, with 30 steps per simulated second.

| What KWT reports | What your controller does |
| --- | --- |
| `AuthorizationRequested` | Check the outlet is waiting at zero power. Return `Operation::Authorize` with the same `attempt` and `visit`. |
| `ChargingStarted` | Save the session ID so later readings belong to this charge. |
| `MeterUpdated` above 20 kW | Save the register and apply a named `Operation::Constraint` to the charger. |
| Next `MeterUpdated` for that session | Check that power is at most 20 kW and the register has advanced. |
| `ChargingStopped` | Read `energy_wh` for the session. The cabinet's `meter_wh` carries over to the next driver. |

After each `network.step()`, read `network.events_since(cursor)`. Submit decisions with `network.apply` and advance the cursor to `batch.through`. A command can generate more events at the same tick. The next batch includes them.

**A limit is a ceiling.** If the site can spare only 12 kW, a 20 kW cap still allows at most 12 kW. KWT applies the lowest active ceiling alongside vehicle and site limits. The example's constraint stays on the charger. For more visits, set an expiry tick or clear your own constraint with the same source and `kw: None`.

## Where an external simulator could fit

Suppose you want a real charging station management system (CSMS) to set the limit. Replace the decision in the `MeterUpdated` branch with a limit from the CSMS. An external charge point simulator could handle OCPP for that charger. Your adapter would translate between the simulator and KWT.

![KWT sends measured Wh over Socket.IO. The simulator reports MeterValues over OCPP 1.6J. A CSMS charging profile comes back as a 20 kW limit.](../artwork/kwt-simulator-io.svg)

This proposed pairing of [OCPP CP Simulator's Socket.IO API](https://github.com/shiv3/ocpp-cp-simulator/blob/main/docs/concepts/control-plane.md) and KWT is untested. You could use [csms-drivers](https://github.com/ovarilo/csms-drivers) to send test commands through the CSMS.

| Direction | Adapter action |
| --- | --- |
| KWT → simulator | On contact, call `ev_plug_in`. Have the simulator request authorization and start the transaction. Admit the waiting attempt only after the backend accepts it. |
| CSMS → KWT | After `SetChargingProfile`, read `get_charging_profiles`. For a single active 20,000 W ceiling, supply 20 kW to the controller. Clear the constraint when the profile ends. |
| KWT → CSMS | Pass the cabinet's cumulative `meter_wh` to `set_meter_value` in whole Wh. Call `send_meter_value` to report it to the CSMS. |
| CSMS → KWT | Map a remote stop to `Operation::Stop` for the matching session. Use the closing meter reading to reconcile the transaction. |

The [host API](EMBEDDING.md) represents the same Rust constraint as a JSON operation. Use the installed charger ID from the session. Here it is location 1, serial 1.

```json
{
  "kind": "constraint",
  "charger": { "location": 1, "serial": 1 },
  "source": "controller",
  "kw": 20,
  "until": null
}
```

For a live experiment, [pace the host at 1×](PROTOCOL_INTEGRATION.md#follow-utc-or-replay-the-same-run) and use one OCPP connection per charger. Disable independent energy accumulation in the simulator. Check both the closing register and reported power against KWT. The [simulator calculates power separately](https://github.com/shiv3/ocpp-cp-simulator/blob/main/packages/core/src/cp/domain/connector/MeterValueBuilder.ts#L143-L175), so matching Wh alone cannot establish that the CSMS saw the same kW.

See [commands and events](NETWORK_INTERFACE.md) for targeting, outcomes and recovery. The [protocol host example](../examples/protocol_host.rs) demonstrates KWT's built-in OCPP adapter with local replies. To watch visits in the game, [embed a Company](EMBEDDING.md#embed-directly-in-rust) and step it as the owner of the network.
