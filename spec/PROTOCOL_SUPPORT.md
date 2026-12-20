# Connected protocol support

These tables describe the Rust adapters and the same bindings in the private [Wasm host](PROTOCOL_INTEGRATION.md). They cover the [1.6J](../crates/kwt-ocpp/src/v16.rs) and [2.0.1](../crates/kwt-ocpp/src/v201.rs) action catalogues and the eight endpoints advertised by the [OCPI 2.3.0 CPO](../crates/kwt-ocpi/src/wire.rs). They describe tested behavior in this repository. Independent CSMS and eMSP results belong in the [release gate](V2_RELEASE_PLAN.md#protocol-interoperability-gate). The [solo feed](PROTOCOL_FEED.md) and [Python pilot](../tools/network/README.md) follow different paths.

- **Simulated** means the adapter produces an event, answers from its own state or submits a named operation to the company. Only a physical operation can change equipment or deliver energy.
- **Host** means the embedding application supplies the data or action. An inbound device request waits for one explicit `host_reply` or `host_unavailable`. Unavailable means `NotSupported`. Outbound device calls use `send` and `take_host_results`. Passing the typed payload checks does not perform the device operation.
- **Unsupported** means there is no implementation for that operation. There is no automatic fallback to a different protocol, device or cabinet.

## OCPP

Each station represents one cabinet with one EVSE and numbered leads. **Station** and **Central** name the caller. **Both** in the caller column permits either direction. **Both** in the version column contributes one entry to each catalogue. The adapter rejects unknown actions with `NotImplemented`, the wrong direction with `NotSupported` and malformed typed payloads with a protocol error. Registration gates incoming controls. A pending registration permits only the [limited setup calls](../crates/kwt-ocpp/src/station.rs). A successful transport reply is distinct from a physical transition.

Service `take_commands` through the host's authorization policy. Report the original command ID and outcome using `command_result`, then synchronize. A pending start still needs a fitted attempt, approval and actual charging. Stop, unlock and deferred availability finish on the matching physical transition. Read the resulting meter and receipt once. The host supplies network transport, credentials, retry storage and the decision to accept device work. See [authority and outcomes](PROTOCOL_INTEGRATION.md#authority-and-outcomes).

The test column names checks in [roundtrip.rs](../crates/kwt-ocpp/tests/roundtrip.rs). **Wire** checks names, directions and typed fixtures against [independent schemas](../tools/network/protocol_schemas.py). **Boot** covers registration and reconnect. **Visit** covers the physical session, profiles and restore. **Start** covers remote admission. **Control** covers management, **Limit** covers power limits and periodic readings in [smart_charging.rs](../crates/kwt-ocpp/tests/smart_charging.rs), **Config** covers authorization lists, settings, reports and triggers, and **Device** exercises delegation. Wire coverage alone makes no claim about an external device.

| Version | Action | Caller | Handling | Fields and effect | Limits and failure | Test |
| --- | --- | --- | --- | --- | --- | --- |
| Both | Authorize | Station | Simulated | Tag or token for a fitted visit, then an admission decision | Negative approval blocks the attempt | Visit |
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
| Both | Heartbeat | Station | Simulated | Station clock and negotiated interval | Correlate to outstanding call, reject an unknown response ID | Boot |
| 2.0.1 | InstallCertificate | Central | Host | Certificate type and certificate | Host reply or NotSupported | Device |
| 2.0.1 | LogStatusNotification | Station | Host | Log transfer status and request ID, also triggerable | Host sends valid data or the call is rejected | Wire |
| Both | MeterValues | Station | Simulated | Selected lead or EVSE, energy register and power | Reporting only, no independent meter writes | Visit |
| 2.0.1 | NotifyChargingLimit | Station | Simulated | Source Other and the lowest limit in W set by anyone except the CSMS | Changes while offline are sent once, as the current value. The host may also send valid data | Limit |
| 2.0.1 | NotifyCustomerInformation | Station | Host | Request ID, timestamp, sequence and data | Host sends valid data or the call is rejected | Wire |
| 2.0.1 | NotifyDisplayMessages | Station | Host | Request ID and message list | Host sends valid data or the call is rejected | Wire |
| 2.0.1 | NotifyEVChargingNeeds | Station | Host | EVSE ID and vehicle requirements | Host sends valid data or the call is rejected | Wire |
| 2.0.1 | NotifyEVChargingSchedule | Station | Host | EVSE, timestamp and schedule | Host sends valid data or the call is rejected | Wire |
| 2.0.1 | NotifyEvent | Station | Host | Timestamp, sequence and events | Host sends valid data or the call is rejected | Wire |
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
| Both | Reset | Central | Simulated | [Hard, Soft, Immediate and OnIdle](PROTOCOL_INTEGRATION.md#power-loss-and-resets), including EVSE 1 in 2.0.1 | Reject invalid scope, service holds or an unpowered cabinet | Control |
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
| 1.6J | StartTransaction | Station | Simulated | Lead, tag, opening Wh and time, record returned transaction number | Negative reply cannot create a second visit | Start |
| Both | StatusNotification | Station | Simulated | Status of installed leads, fault code or connector state | Reports observed state only | Visit |
| 1.6J | StopTransaction | Station | Simulated | Original number, closing Wh, time and reason | Close only the associated transaction | Visit |
| 2.0.1 | TransactionEvent | Station | Simulated | Station ID for the transaction, sequence, reason, meter and timestamps | Started, Updated and Ended belong to one physical session | Visit |
| Both | TriggerMessage | Central | Simulated | Boot, status, heartbeat, meter, supported device status or active transaction event | Reject invalid scope or absent transaction, delegate other triggers | Config |
| Both | UnlockConnector | Central | Simulated | Known lead, unlock an idle or fitted connector | Active transaction refuses unlock, unknown lead fails | Control |
| 2.0.1 | UnpublishFirmware | Central | Host | Firmware checksum | Host reply or NotSupported | Wire |
| Both | UpdateFirmware | Central | Host | Firmware location, retrieval time and version-specific metadata | Host reply or NotSupported | Device |

### Tested profile

The adapter maps the [exposed settings](../crates/kwt-ocpp/src/configuration.rs) to heartbeat, meter sampling, remote authorization, cache, local list and preauthorization controls. Reports describe this subset. The adapter remembers host-reported firmware, log and diagnostic status for a trigger. It cannot perform an upload, a certificate exchange, an ISO 15118 negotiation or a firmware update on its own.

[OCPP schedules](../crates/kwt-ocpp/src/profiles.rs) accept W or A and an absolute, daily, weekly or permitted relative start. Maximum profiles apply at station scope. A transaction profile needs a matching attempt. The adapter sends a named limit to the company. A separate operator or OCPI ceiling can still bind. Synchronize at every tick when testing schedule boundaries. [Profile tests](../crates/kwt-ocpp/tests/roundtrip.rs) cover a daily schedule already running at boot and invalid selectors. Unlisted device features, custom extensions and exact physical hardware emulation are outside this profile.

## OCPI 2.3.0

GET `versions` and GET `2.3.0` advertise the [CPO endpoint roles](../crates/kwt-ocpi/src/wire.rs). Sender and receiver are from the CPO's perspective. **In** is a request to the adapter. **Out** is delivered by the host to an authorized peer. The host owns HTTP, identity, authorization, destination validation, callback transport and retries. A discovery URL alone grants no access.

List reads support offset, limit, date_from and date_to. Invalid parameters return HTTP 400 with OCPI 2001. Missing objects generally return 404 with 2000. Unsupported methods on a known route return 405 with 2000. Commands and charging profiles need a peer-scoped request ID and a permitted response URL. A matching retry returns the cached response within the retained history. A conflicting body is refused. Send a command result to the adapter once. An accepted callback for start, stop or unlock needs the correlated physical transition. The [integration tests](../crates/kwt-ocpi/tests/integration.rs) cover **Discovery**, **Projection**, **Tokens**, **Command**, **Timeout** and **Profile**.

| Module | Role | Operation | Handling | Fields and effect | Limits and failure | Test |
| --- | --- | --- | --- | --- | --- | --- |
| credentials | RECEIVER | In GET, POST, PUT, DELETE | Host | Use `credentials` with registration state, local token and peer URL and roles | Registration sequence enforced, no credential storage, PATCH unsupported | Discovery |
| locations | SENDER | In GET, out PUT and PATCH | Simulated | Location list, ID, EVSE UID, connector number and advertised status | No remote inventory writes, unknown equipment missing | Projection |
| tariffs | SENDER | In GET, out PUT and DELETE | Simulated | List or tariff ID, publish prices and retire replaced tariffs | No inbound tariff edit, unknown ID missing | Projection |
| sessions | SENDER | In GET, out PUT | Simulated | List or session ID, publish start, progress and completion | Unknown session missing, no inbound session write | Projection |
| sessions | SENDER | In PUT charging_preferences | Unsupported | Session ID and requested preferences | PROFILE_TYPE_NOT_SUPPORTED for an existing session | Command |
| cdrs | SENDER | In GET, out POST | Simulated | List or ID, publish the final charge detail record | No write from peer, unknown ID missing | Command |
| tokens | RECEIVER | In GET, PUT, PATCH | Simulated | Country, party, token UID and type, local token state | Reject invalid or conflicting identities and patches to missing tokens | Tokens |
| tokens | RECEIVER | Out POST authorize | Simulated | Token and fitted attempt, peer decision gates admission | Invalid or denied credentials cannot grant an attempt | Tokens |
| commands | RECEIVER | In POST START_SESSION | Simulated | Location, fitted EVSE or lead and token, start an awaiting attempt | Reject busy, unavailable or mismatched visit | Command |
| commands | RECEIVER | In POST STOP_SESSION | Simulated | Active session ID, stop that session | UNKNOWN_SESSION on stale stop | Command |
| commands | RECEIVER | In POST RESERVE_NOW | Simulated | Location, bound token, expiry and reservation ID, hold a free unit | Reject unavailable unit, missing binding or invalid expiry | Tokens |
| commands | RECEIVER | In POST CANCEL_RESERVATION | Simulated | Reservation ID, release that hold | Unknown reservation reported in callback | Tokens |
| commands | RECEIVER | In POST UNLOCK_CONNECTOR | Simulated | Location, EVSE and connector, release the current attempt | Reject missing lead or busy target | Command |
| commands | RECEIVER | Out POST result | Simulated | Command response URL, final result tied to the original target | Timeout once, unsupported commands return NOT_SUPPORTED | Timeout |
| chargingprofiles | RECEIVER | In PUT and DELETE | Simulated | Active session, W or A limits starting at zero, optional duration, set or remove OCPI ceiling | Up to 1024 increasing periods, reject malformed or overlapping requests | Profile |
| chargingprofiles | RECEIVER | In GET, out POST result | Simulated | Active session and 1–86400 seconds, report composite W schedule | UNKNOWN_SESSION, TOO_OFTEN, or invalid duration or URL | Profile |

See [charge reconciliation](PROTOCOL_INTEGRATION.md#reconcile-a-charge) for price changes, CDR tariff snapshots, receipt rounding, unpaid visits and separate local idle charges.

All other OCPI modules and endpoint roles are unsupported. This covers one CPO network with synthetic locations, tokens and transactions. Reconcile the [projected records](../crates/kwt-ocpi/src/projection.rs) against the company's ledger before relying on tariff or tax totals. Test a real partner independently before asserting compatibility.

## Check for drift

Run `cargo test --locked -p kwt-ocpp --test roundtrip` and `cargo test --locked -p kwt-ocpi --test integration`. The checks compare the tables with both action catalogues and live discovery. The [release schema check](../tools/network/verify-release.sh) separately validates each request and response using the pinned Python package. A new action, direction or role needs a documented row and test. Keep deployment credentials, partner traces and private device implementations outside the repository.
