# Fault handling: later work

Work we agreed to leave for later. [CHARGER_FAULTS.md](CHARGER_FAULTS.md) describes what is built.

## Simplify fault handling

A fault kind is handled in about 10 to 15 files: engine rules, OCPP 1.6 and 2.0.1 codes, OCPI status, notices, inspector, menus, Garage, O&M, checkpoints and tests. `FaultType` appears about 530 times in about 105 files.

- **One table per fault kind.** Done. The [engine fault table](../crates/kwt-engine/src/faults/spec.rs) holds the game facts and wording, and the [OCPP fault table](../crates/kwt-ocpp/src/faults.rs) the 1.6 and 2.0.1 codes. OCPI follows `stops_charging`. The SDK has `readFaultCatalog()`, `readFaults()` and `restartCharger()`. Still open:
  - Game-only wording (ticket types, "Plug stuck in the vehicle", restore guidance) stays in the games' text modules.
  - Solo Garage books stolen-cable labour as labour. The engine and Company book it as theft.
  - Let the other connector serve new visits after cable damage or theft. Consider allowing new cars after a communication fault until two different vehicles fail. Both conditions currently block the cabinet.
  - A host can book the technician for an open incident, but cannot yet approve a return visit or pick a visit window.
- **Overlapping states.** A fault, a restart, an offline link, an open breaker, a tripped module and a technician visit can overlap on one charger. Write their combinations down in one table, with a test for each pair.
- **Billing.** Bill a charge once, from one place, however it ends: fault, restart, breaker, timeout, or the driver giving up.

## Open behaviour

- The upgrade screen estimates uptime with a fixed number per upgrade. Derive it from measured downtime.
- A technician can only be sent to an open incident. Visits without one, such as an inspection or preventive maintenance, need a new repair request kind, a work-time plan and a new order kind.
- `Current.Offered` and `Power.Offered` leave out connector wear and heat derating, so a derated charger can deliver less than it offers.
- DC `Voltage` and `Current.Import` use the outlet's nominal voltage (500 V, or 1000 V for MCS), not the car's battery voltage at its charge level. Carry the vehicle's architecture into the meter readings.
- The OCPP 2.0.1 `NotifyEvent` component and variable names pass schema validation but have not been checked against a live CSMS.

## Decided against for now

- CharIN Unified Error Codes (draft `urn:uec:0.1`). We keep the OCPP error codes plus the ChargeX codes. CharIN would map only stuck connector, power module trip, power module heat and grid power loss.
