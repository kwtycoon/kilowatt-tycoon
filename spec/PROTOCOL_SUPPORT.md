# Connected protocol support

These tables describe the Rust adapters and the same bindings in the private [Wasm host](PROTOCOL_INTEGRATION.md). They cover the [1.6J](../crates/kwt-ocpp/src/v16.rs) and [2.0.1](../crates/kwt-ocpp/src/v201.rs) action catalogues and the eight endpoints advertised by the [OCPI 2.3.0 CPO](../crates/kwt-ocpi/src/wire.rs). They describe tested behavior in this repository. Independent CSMS and eMSP results belong in the [release gate](V2_RELEASE_PLAN.md#protocol-interoperability-gate). The [solo game](PROTOCOL_FEED.md) uses the same adapters with a local CSMS and eMSP.

- **Simulated** means the adapter produces an event, answers from its own state or submits a named operation to the company. Only a physical operation can change equipment or deliver energy.
- **Host** means the embedding application supplies the data or action. An inbound device request waits for one explicit `host_reply` or `host_unavailable`. Unavailable means `NotSupported`. Outbound device calls use `send` and `take_host_results`. Passing the typed payload checks does not perform the device operation.
- **Unsupported** means there is no implementation for that operation. There is no automatic fallback to a different protocol, device or cabinet.

## OCPP

Each station represents one cabinet with one EVSE and numbered leads. **Station** and **Central** name the caller. **Both** in the caller column permits either direction. **Both** in the version column contributes one entry to each catalogue. The adapter rejects unknown actions with `NotImplemented`, the wrong direction with `NotSupported` and malformed typed payloads with a protocol error. Registration gates incoming controls. A pending registration permits only the [limited setup calls](../crates/kwt-ocpp/src/station.rs). A successful transport reply is distinct from a physical transition.

Service `take_commands` through the host's authorization policy. Report the original command ID and outcome using `command_result`, then synchronize. A pending start still needs a fitted attempt, approval and actual charging. Stop, unlock and deferred availability finish on the matching physical transition. Read the resulting meter and receipt once. The host supplies network transport, credentials, retry storage and the decision to accept device work. See [authority and outcomes](PROTOCOL_INTEGRATION.md#authority-and-outcomes).

The test column names checks in [roundtrip.rs](../crates/kwt-ocpp/tests/roundtrip.rs). **Wire** checks names, directions and typed fixtures against [independent schemas](../tools/network/protocol_schemas.py). **Boot** covers registration and reconnect. **Visit** covers the physical session, profiles and restore. **Start** covers remote admission. **Control** covers management, **Limit** covers power limits and periodic readings in [smart_charging.rs](../crates/kwt-ocpp/tests/smart_charging.rs), **Config** covers authorization lists, settings, reports and triggers, and **Device** exercises delegation. Wire coverage alone makes no claim about an external device.

| Version | Action | Caller | Handling | Fields and effect | Limits and failure | Test |
| --- | --- | --- | --- | --- | --- | --- |
| Both | Authorize | Station | Simulated | Tag or token for a fitted visit, then an admission decision | Negative approval blocks the attempt. Without a link the station refuses every new driver, even from its local list or cache | Visit |
| Both | BootNotification | Station | Simulated | Cabinet identity, registration result and interval | Pending or rejected registration delays normal activity | Boot |
| Both | CancelReservation | Central | Simulated | Reservation ID scoped to the cabinet, release the hold | Unknown or stale hold rejected | Control |
| 2.0.1 | CertificateSigned | Central | Host | Certificate chain and optional certificate type | Host reply or NotSupported | Wire |
| Both | ChangeAvailability | Central | Simulated | Connector or EVSE and operative state, withdraw or enable cabinet | Invalid scope or conflicting hold rejected, busy withdrawal deferred | Control |
| 1.6J | ChangeConfiguration | Central | Simulated | Key and string value, update station settings | Unknown key NotSupported, invalid or read-only key Rejected | Config |
| Both | ClearCache | Central | Simulated | Clear cached authorization decisions | Local list is retained | Config |
| Both | ClearChargingProfile | Central | Simulated | ID or scope, stack and purpose criteria, remove matching limits | Unknown on no match, other policy ceilings stay active | Visit |
| 2.0.1 | ClearDisplayMessage | Central | Host | Message ID | Host reply or NotSupported | Wire |
| 2.0.1 | ClearVariableMonitoring | Central | Host | Monitor IDs | Host reply or NotSupported | Wire |
| 2.0.1 | ClearedChargingLimit | Station | Simulated | Limit source and EVSE, sent when the last limit set by anyone except the CSMS ends | The host may also send valid data | Limit |
| 2.0.1 | CostUpdated | Central | Host | Transaction ID and total cost | Host reply or NotSupported | Wire |
| 2.0.1 | CustomerInformation | Central | Host | Request ID, report or clear flag and customer selectors | Host reply or NotSupported | Wire |
| Both | DataTransfer | Both | Host | Vendor, optional message ID and data | Host reply or NotSupported, outbound payload checked | Device |
| 2.0.1 | DeleteCertificate | Central | Host | Certificate hash data | Host reply or NotSupported | Wire |
| 1.6J | DiagnosticsStatusNotification | Station | Host | Diagnostics upload status, also triggerable | Host sends valid data or the call is rejected | Config |
| Both | FirmwareStatusNotification | Station | Host | Firmware status and version-specific request ID, also triggerable | Host sends valid data or the call is rejected | Config |
| 2.0.1 | Get15118EVCertificate | Station | Host | ISO 15118 schema, action and EXI request | Host sends valid data or the call is rejected | Wire |
| 2.0.1 | GetBaseReport | Central | Simulated | Request ID and inventory base, emit one NotifyReport | Only exposed variables, EmptyResultSet for no rows | Config |
| 2.0.1 | GetCertificateStatus | Station | Host | OCSP request data | Host sends valid data or the call is rejected | Wire |
| 2.0.1 | GetChargingProfiles | Central | Simulated | Request ID, EVSE, IDs, stack and purpose, emit reports by scope | No profiles if none match | Visit |
| Both | GetCompositeSchedule | Central | Simulated | Scope, duration in seconds and optional unit, projected schedule | Bad scope or duration outside 1–86400 rejected | Visit |
| 1.6J | GetConfiguration | Central | Simulated | Requested keys or all exposed keys | Returns unknownKey for missing entries | Config |
| 1.6J | GetDiagnostics | Central | Host | Upload destination, retry policy and time window | Host reply or NotSupported | Device |
| 2.0.1 | GetDisplayMessages | Central | Host | Request ID and optional message filters | Host reply or NotSupported | Wire |
| 2.0.1 | GetInstalledCertificateIds | Central | Host | Optional certificate types | Host reply or NotSupported | Wire |
| Both | GetLocalListVersion | Central | Simulated | Read local authorization list revision | Does not fetch a remote list | Config |
| 2.0.1 | GetLog | Central | Host | Log type, request ID, destination and time window | Host reply or NotSupported | Wire |
| 2.0.1 | GetMonitoringReport | Central | Host | Request ID, criteria and component selectors | Host reply or NotSupported | Wire |
| 2.0.1 | GetReport | Central | Simulated | Request ID and component and variable selectors | Only exposed variables, EmptyResultSet for no rows | Config |
| 2.0.1 | GetTransactionStatus | Central | Simulated | Optional transaction ID, queued messages and ongoing indicator | No ongoing flag without an ID | Visit |
| 2.0.1 | GetVariables | Central | Simulated | Component, variable and Actual attribute | Per-item errors for unknown names, instances or other attributes | Config |
| Both | Heartbeat | Station | Simulated | Station clock and negotiated interval | Correlate to outstanding call, reject an unknown response ID. Never stored while offline | Boot |
| 2.0.1 | InstallCertificate | Central | Host | Certificate type and certificate | Host reply or NotSupported | Device |
| 2.0.1 | LogStatusNotification | Station | Host | Log transfer status and request ID, also triggerable | Host sends valid data or the call is rejected | Wire |
| Both | MeterValues | Station | Simulated | Selected lead or EVSE, energy register, power and the car's state of charge. During a charge also `Current.Import` and `Voltage`, with `Current.Offered` in A on AC or `Power.Offered` in W on DC. `MeterValuesSampledData` in 1.6 or `SampledDataCtrlr.TxUpdatedMeasurands` in 2.0.1 picks among them | Reporting only, no independent meter writes. [Stored while offline](PROTOCOL_INTEGRATION.md#lost-radio-links), with fewer readings after a long outage | Visit, Limit |
| 2.0.1 | NotifyChargingLimit | Station | Simulated | Source Other and the lowest limit in W set by anyone except the CSMS | Changes while offline are sent once, as the current value. The host may also send valid data | Limit |
| 2.0.1 | NotifyCustomerInformation | Station | Host | Request ID, timestamp, sequence and data | Host sends valid data or the call is rejected | Wire |
| 2.0.1 | NotifyDisplayMessages | Station | Host | Request ID and message list | Host sends valid data or the call is rejected | Wire |
| 2.0.1 | NotifyEVChargingNeeds | Station | Host | EVSE ID and vehicle requirements | Host sends valid data or the call is rejected | Wire |
| 2.0.1 | NotifyEVChargingSchedule | Station | Host | EVSE, timestamp and schedule | Host sends valid data or the call is rejected | Wire |
| 2.0.1 | NotifyEvent | Station | Simulated | An `Alerting` event when a fault or a hardware reason begins and a `cleared` one when it ends: component, variable, `techCode` and `techInfo`. The host may also send valid data | Only the fault as it stands when connected. One that came and went offline is never sent | Visit |
| 2.0.1 | NotifyMonitoringReport | Station | Host | Request ID, timestamp, sequence and monitoring data | Host sends valid data or the call is rejected | Wire |
| 2.0.1 | NotifyReport | Station | Simulated | Request ID, timestamp and Actual values | Generated for nonempty reports, no general device model | Config |
| 2.0.1 | PublishFirmware | Central | Host | Location, checksum, request ID and retry policy | Host reply or NotSupported | Wire |
| 2.0.1 | PublishFirmwareStatusNotification | Station | Host | Publication status and request ID, also triggerable | Host sends valid data or the call is rejected | Wire |
| 1.6J | RemoteStartTransaction | Central | Simulated | Fitted lead, tag and optional transaction profile, request admission | Reject stale or busy attempts and tags bound to another visit | Start |
| 1.6J | RemoteStopTransaction | Central | Simulated | CSMS transaction number, stop that live session | Unknown or finished transaction rejected | Visit |
| 2.0.1 | ReportChargingProfiles | Station | Simulated | Request ID and grouped matching profiles | Only stored schedules are reported | Wire |
| 2.0.1 | RequestStartTransaction | Central | Simulated | Remote start ID, token, optional EVSE and profile, request admission | Reject stale, wrong EVSE or busy attempt | Start |
| 2.0.1 | RequestStopTransaction | Central | Simulated | Station transaction ID, stop that live session | Unknown or finished transaction rejected | Visit |
| 2.0.1 | ReservationStatusUpdate | Station | Simulated | Reservation ID and Expired on hold expiry | No end notification for ordinary use | Wire |
| Both | ReserveNow | Central | Simulated | Bound token, reservation ID, scope and expiry, request a hold | Reject bad binding or expiry, report occupied, unavailable or faulted equipment | Control |
| Both | Reset | Central | Simulated | [Hard, Soft, Immediate and OnIdle](PROTOCOL_INTEGRATION.md#power-loss-and-resets), including EVSE 1 in 2.0.1. Down one game minute soft, three hard, then register again | Reject invalid scope, service holds, an unpowered or restarting cabinet, or a reset on cooldown | Control |
| 2.0.1 | SecurityEventNotification | Station | Host | Event type, timestamp and optional technical data | Host sends valid data or the call is rejected | Wire |
| Both | SendLocalList | Central | Simulated | Full or differential update, version and authorization records | Reject stale version or oversized batch | Config |
| Both | SetChargingProfile | Central | Simulated | Scope, purpose, stack 0–200 and periods, apply one OCPP ceiling | 64 installed profiles. Unsupported schedule, stale transaction or invalid selector rejected | Visit, Limit |
| 2.0.1 | SetDisplayMessage | Central | Host | Message information and content | Host reply or NotSupported | Wire |
| 2.0.1 | SetMonitoringBase | Central | Host | Monitoring base | Host reply or NotSupported | Wire |
| 2.0.1 | SetMonitoringLevel | Central | Host | Severity | Host reply or NotSupported | Wire |
| 2.0.1 | SetNetworkProfile | Central | Host | Slot and connection data | Host reply or NotSupported | Wire |
| 2.0.1 | SetVariableMonitoring | Central | Host | Variable targets, monitor types and thresholds | Host reply or NotSupported | Wire |
| 2.0.1 | SetVariables | Central | Simulated | Component, variable and Actual value, change exposed settings | Per-item errors for unsupported attribute, name or value | Config |
| 2.0.1 | SignCertificate | Station | Host | Certificate signing request and optional type | Host sends valid data or the call is rejected | Wire |
| 1.6J | StartTransaction | Station | Simulated | Lead, tag, opening Wh and time, record returned transaction number | Negative reply cannot create a second visit. Stored while offline | Start |
| Both | StatusNotification | Station | Simulated | Status of installed leads, fault code or connector state. `Unavailable` while restarting. A payment fault leaves the status as it is, such as `Charging` and then `Available`, and adds `ReaderFailure` in 1.6 | Reports observed state only. After an outage only the current one | Visit |
| 1.6J | StopTransaction | Station | Simulated | Original number, closing Wh, time and reason | Close only the associated transaction. Stored while offline | Visit |
| 2.0.1 | TransactionEvent | Station | Simulated | Station ID for the transaction, sequence, reason, meter, timestamps and `offline`. A charge ended by a fault has the trigger `AbnormalCondition` and the reason `GroundFault` for a ground fault, otherwise `Other` | Started, Updated and Ended belong to one physical session. Stored while offline, with fewer Updated events after a long outage | Visit |
| Both | TriggerMessage | Central | Simulated | Boot, status, heartbeat, meter, supported device status or active transaction event | Reject invalid scope or absent transaction, delegate other triggers | Config |
| Both | UnlockConnector | Central | Simulated | Known lead, unlock an idle or fitted connector | Active transaction refuses unlock, unknown lead fails | Control |
| 2.0.1 | UnpublishFirmware | Central | Host | Firmware checksum | Host reply or NotSupported | Wire |
| Both | UpdateFirmware | Central | Host | Firmware location, retrieval time and version-specific metadata | Host reply or NotSupported | Device |

### Tested profile

Faults use these codes. OCPP 2.0.1 sends the same `techCode` in its NotifyEvent, on the named component and variable. ChargeX codes go in 1.6 as `vendorId` `https://chargex.inl.gov` and `vendorErrorCode`.

| Fault | OCPP 1.6 `errorCode` | ChargeX | OCPP 2.0.1 component and variable |
| --- | --- | --- | --- |
| Car communication | `EVCommunicationError` | | `Connector.Problem` |
| Payment terminal | `ReaderFailure` | | `TokenReader.Problem` |
| Firmware | `InternalError` | | `ChargingStation.Problem` |
| Ground fault | `GroundFailure` | `CX002` | `RCD.Tripped` |
| Cable damage | `OtherError` | `CX001` | `Connector.Problem` |
| Stuck connector | `ConnectorLockFailure` | | `ConnectorPlugRetentionLock.Problem` |
| Cable theft | `OtherError` | `CX026` | `Connector.Problem` |
| All power modules off | `OtherError` | | `EVSE.Problem` |

The last row is a [hardware reason](PROTOCOL_INTEGRATION.md#read-the-fault-catalog-and-live-faults), not a fault kind. Neither 1.6 nor ChargeX has a code for it, so the 1.6 `info` and 2.0.1 `techInfo` carry the text. OCPP 1.6 names one reason per status: a fault that stops charging, then the hardware reason, then a payment fault. OCPP 2.0.1 sends an event for each.

The adapter maps the [exposed settings](../crates/kwt-ocpp/src/configuration.rs) to heartbeat, meter sampling, remote authorization, cache, local list and preauthorization controls. Reports describe this subset. The adapter remembers host-reported firmware, log and diagnostic status for a trigger. It cannot perform an upload, a certificate exchange, an ISO 15118 negotiation or a firmware update on its own.

[OCPP schedules](../crates/kwt-ocpp/src/profiles.rs) accept W or A and an absolute, daily, weekly or permitted relative start. Maximum profiles apply at station scope. A transaction profile needs a matching attempt. The adapter sends a named limit to the company. A separate operator or OCPI ceiling can still bind. Synchronize at every tick when testing schedule boundaries. [Profile tests](../crates/kwt-ocpp/tests/roundtrip.rs) cover a daily schedule already running at boot and invalid selectors. Unlisted device features, custom extensions and exact physical hardware emulation are outside this profile.

## OCPI 2.3.0

GET `versions` and GET `2.3.0` advertise the [CPO endpoint roles](../crates/kwt-ocpi/src/wire.rs). Sender and receiver are from the CPO's perspective. **In** is a request to the adapter. **Out** is delivered by the host to an authorized peer. The host owns HTTP, identity, authorization, destination validation, callback transport and retries. A discovery URL alone grants no access.

Set `emsp` to the authenticated partner's country and party ID. It scopes token ownership, reservations, session controls, list counts, individual reads and billing pushes. Local visits stay private even when the operator and provider share a party ID. Omitting `emsp` exposes the full simulation ledger to the host. Reserve that mode for trusted simulation.

List reads support offset, limit, inclusive date_from and exclusive date_to. Invalid parameters return HTTP 400 with OCPI 2001. Missing objects generally return 404 with 2000. Unsupported methods on a known route return 405 with 2000. Supply a peer-scoped request ID for commands, charging profiles and charging preferences. Commands and profiles also need a permitted response URL. A matching retry returns the cached response. Conflicting reuse returns HTTP 409. Return the host decision once. An accepted callback for start, stop or unlock needs the correlated physical transition. See the [adapter tests](../crates/kwt-ocpi/tests/integration.rs), [eMSP regressions](../crates/kwt-ocpi/tests/integration/emsp.rs) and [independent HTTPS peer](../tools/network/interop/README.md#emsp-regressions).

| Module | Role | Operation | Handling | Fields and effect | Limits and failure | Test |
| --- | --- | --- | --- | --- | --- | --- |
| credentials | RECEIVER | In GET, POST, PUT, DELETE | Host | Register, read, rotate or unregister using `credentials` and host-owned registration state | Check role triples and hub_party_id, require the configured EMSP, store secrets outside the adapter | Discovery |
| locations | SENDER | In GET, out PUT and PATCH | Simulated | Location list, ID, EVSE UID, connector number and advertised status, `UNKNOWN` while the charger has no [link](RF.md#what-ocpp-sees), `INOPERATIVE` while it restarts, `OUTOFORDER` only when a fault stops it being used | No remote inventory writes, unknown equipment missing | Projection |
| tariffs | SENDER | In GET, out PUT and DELETE | Simulated | List or tariff ID, publish prices and retire replaced tariffs | No inbound tariff edit, unknown ID missing | Projection |
| sessions | SENDER | In GET, out PUT | Simulated | One ID across RESERVATION, ACTIVE and COMPLETED, including after a move | Unused holds finish with zero cost and no CDR | Projection |
| sessions | SENDER | In PUT charging_preferences | Simulated | REGULAR paces requested kWh to departure, FAST releases the preference ceiling | Reports missing departure or energy and impossible goals. CHEAP and GREEN return PROFILE_TYPE_NOT_SUPPORTED. No discharge | Profile |
| cdrs | SENDER | In GET, out POST | Simulated | List or ID, publish the final charge detail record | No write from peer, unknown ID missing | Command |
| tokens | RECEIVER | In GET, PUT, PATCH | Simulated | Country, party, type and percent-encoded UID, including EMAID. PATCH requires last_updated | Unknown token returns 404 with 2004. Refuse identity changes and older writes | Tokens |
| tokens | RECEIVER | Out GET | Host | Fetch pages from the partner's Tokens Sender, pass each data array to `importOcpiTokens` | Validate the whole page. Older pulls cannot undo newer pushes | Tokens |
| tokens | RECEIVER | Out POST authorize | Simulated | Reader or vehicle, fitted attempt and EVSE, real-time decision or explicit offline fallback | Check owner, contract, EVSE and whitelist policy. Unknown token and location are final denials | Tokens |
| commands | RECEIVER | In POST START_SESSION | Simulated | Start a supervised contact. A bound token can also wait up to 60 simulated seconds for its visit | Reject ambiguous, busy or mismatched contacts. Waiting for a cable does not reserve a bay | Command |
| commands | RECEIVER | In POST STOP_SESSION | Simulated | Active session ID, stop that session | UNKNOWN_SESSION on stale stop | Command |
| commands | RECEIVER | In POST RESERVE_NOW | Simulated | Hold an EVSE for a bound visit. Reuse the reservation ID to extend or move it within the site | Refuse conflicts, expired requests and unsafe moves after bay assignment | Command |
| commands | RECEIVER | In POST CANCEL_RESERVATION | Simulated | Release a named hold. Operator cancellation sends CANCELED_RESERVATION to the latest reservation URL | Unknown reservation reported in callback, overlapping changes rejected | Command |
| commands | RECEIVER | In POST UNLOCK_CONNECTOR | Simulated | Location, EVSE and connector, release the current attempt | Reject missing lead or busy target | Command |
| commands | RECEIVER | Out POST result | Simulated | Command response URL, final result tied to the original target | Timeout once, unsupported commands return NOT_SUPPORTED | Timeout |
| chargingprofiles | RECEIVER | In PUT and DELETE | Simulated | Session-specific W or A ceiling, absolute UTC or relative to charging start, optional duration | Up to 1024 increasing periods starting at zero, reject malformed or overlapping requests | Profile |
| chargingprofiles | RECEIVER | In GET, out POST result | Simulated | Active session and 1–86400 seconds, report composite W schedule | UNKNOWN_SESSION, TOO_OFTEN, or invalid duration or URL | Profile |
| chargingprofiles | RECEIVER | Out PUT | Simulated | After successful SET, publish the effective one-hour schedule on change, including after CLEAR | Stop updates at session end. GET alone does not subscribe | Profile |

See [charge reconciliation](PROTOCOL_INTEGRATION.md#reconcile-a-charge) for price changes, CDR tariff snapshots, receipt rounding, partial charges, zero-energy visits and separate local idle charges.

All other OCPI modules and endpoint roles are unsupported. This covers one CPO network with synthetic locations, tokens and transactions. Reconcile the [projected records](../crates/kwt-ocpi/src/projection.rs) against the company's ledger before relying on tariff or tax totals. Test a real partner independently before asserting compatibility.

## Measurement notes

- **Limits are measured at the car.** Grid draw includes conversion losses, so three DC chargers limited to 50 kW each draw about 163 kW from the grid.
- **Over-allocation cuts the latest cars.** If the CSMS allows more than the site can supply, the engine serves cars in the order they started charging. A CSMS that shares power properly never reaches that point.
- **Current limits use a fixed nominal voltage.** OCPP limits in amps, composite schedules and the OCPI connector's `max_voltage` and `max_amperage` use 1000 V for any charger with an MCS connector, 500 V for other DC chargers and 240 V for AC, single-phase. The car's pack voltage is not used. See `nominal_voltage` in [identity.rs](../crates/kwt-server/src/identity.rs).
- **Meter current follows from power at that voltage.** `Voltage` is the nominal voltage and `Current.Import` is the delivered power divided by it, with no phase. The offer is the charger's rating under the OCPP limit and every other KWT limit, so a profile of N A reads `Current.Offered` N. Wear and heat are not counted in it. Transaction start and end readings carry only the energy register and state of charge. An empty selection stops periodic readings, and a triggered reading then carries only the energy register. See the [measurand names](../crates/kwt-ocpp/src/metering.rs).

## Attack signatures

The solo game's hackers ([GAMEPLAY.md](GAMEPLAY.md#hackers)) leave labelled traces in its protocol logs, so detection methods can be tested against known attacks. A cable cut is an ordinary charger fault, with no label.

- **OCPP.** Every charger at the site sends `DataTransfer` with `vendorId` `KilowattTycoon`. `messageId` is `CYBER_OVERLOAD` with data `CyberAttack: TransformerOverload`, or `CYBER_PRICE_SLASH` with `CyberAttack: PriceManipulation`. When the Agentic SOC ends an attack, `messageId` is `CYBER_MITIGATED` with `CyberAttack: <name> mitigated by Agentic SOC`. See `ocpp_attack_system` in [ocpp.rs](../src/protocols/ocpp.rs).
- **OCPI.** The log viewer shows a row of type `Incident`, which is not an OCPI message. Its action is `CyberAttack`, `PhysicalDamage` for a cable cut, or `CyberAttackMitigated`. The body names `attack_type` (`TransformerOverload`, `PriceManipulation` or `CableCut`), the site and, when mitigated, `"mitigation": "AgenticSOC"`. See [ocpi.rs](../src/protocols/ocpi.rs).
- **OpenADR.** The VTN logs an alert: `AlertGridEmergency` for an overload and `AlertOther` for a price slash, with reason `TransformerOverload` or `PriceManipulation`. A mitigation is a second `AlertOther` named `CyberAttack: Mitigated by Agentic SOC`. See [openadr.rs](../src/openadr.rs).
- **Unlabelled effects.** An overload raises every charger's power at once and can end in a transformer fire and faulted chargers. A price slash makes the session price, CDR cost per kWh and OpenADR price fall to $0.01/kWh.

## Check for drift

Run `cargo test --locked -p kwt-ocpp --test roundtrip` and `cargo test --locked -p kwt-ocpi --test integration`. The checks compare the tables with both action catalogues and live discovery. The [release schema check](../tools/network/verify-release.sh) separately validates each request and response using the pinned Python package. A new action, direction or role needs a documented row and test. Keep deployment credentials, partner traces and private device implementations outside the repository.
