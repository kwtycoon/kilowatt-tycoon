# Browser launch, message inspector and analytics

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

These controls are part of the existing web game. The [Nerds panel](../../assets/js/protocol_feed.js) consumes browser data feeds. A connected game snapshot alone does not populate those feeds. Keep local filters local. Only offer traces, payloads, downloadable data or identifiers already authorized for this viewer. An operator grant alone confers no access to private telemetry.

## Entry and recovery

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Landing tour and share | View | Local | View | Required | Use arrows, swipe, Next or a thumbnail to view four sites and the operators. Share uses the public game link. A network invite must never expose a private join token through this control. | Html.next-stop, Html.tour-street, Html.tour-marina, Html.tour-depot, Html.tour-frostpeak, Html.tour-operators, Html.share-game |
| Start playing | View | Local | View | Required | Open the regular game directly or from a landing page button. The network query selects the same 3D bundle and bypasses local setup. | Html.start-street, Html.start-marina, Html.start-depot, Html.start-frostpeak, Html.start-operators, Launch.launchGame |
| Enter a hosted company | Session | Local | View | Required | The network query selects connected mode. The embedding page supplies the actual network identity and authorized state. No client-selected query grants control. | Launch.isNetworkGame |
| Graphics quality | Preferences | Local | View | Required | Use quality=full for detailed art or quality=low for a 1× canvas. Both options leave company data unchanged. | Launch.useFullQuality, Launch.useLowQuality |
| Play in 2D | View | Local | Gap | Solo | The landing tour defaults to 3D. A direct `?view=2d` link uses the classic portraits and starts without requesting 3D assets. A failed solo model download also offers classic mode. A recovery link should preserve the connection or clearly explain a return to solo. | Launch.enableClassicArt |
| Loading audio, F9 | Preferences | Local | View | Required | Toggle local sound before entering the game. Respect the browser's audio permissions and persist the preference. | Html.launch-audio |
| Loading tips | View | Local | View | Required | Read the next or previous tip while the game loads. Tips are independent of operational notices. | Html.launch-prev, Html.launch-next, Launch.showStationTips |
| Quick operator and name | Setup | Local | Solo | Solo | Choose Ant, Mallard or Doc and edit the suggested name before startup finishes. On a saved device show the continue choice. Network entry bypasses this form. | Html.launch-ant, Html.launch-mallard, Html.launch-doc, Html.launch-name, Launch.earlySetup |
| Quick start or continue | Campaign | Solo | Solo | Solo | Send the chosen local setup to the regular game once it is ready. Resume the saved morning when offered. | Html.launch-go, Launch.takeLaunchChoice |
| Full menu | Campaign | Solo | Solo | Solo | Defer quick start and use the operator picker, saved company and Explore choices. | Html.launch-options |
| Try again | View | Local | View | Required | Reload after a startup failure. A network tab must rejoin the existing company and obtain a new grant. | Html.launch-retry |
| Retry models | View | Local | View | Required | Retry failed 3D art requests, independently of any company operation. Artwork belongs to the game bundle. | Html.retry-models, Launch.loadGameModel |
| Open an imported station | Campaign | Solo | Solo | Solo | Existing site and embed links launch a separate imported snapshot. Network entry takes precedence. Never merge an import into the live company on join. | Opening.beginOpening, Opening.readOpening, Entry.Import |

## Inspect and filter

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Open Nerds, F2 or close | View | Local | View | Solo | Toggle the curtain. Escape first closes export, detail, analysis or a search before the curtain. Keep game shortcuts out of focused fields. | Feed.toggle, Web.close |
| Inspect OCPP 1.6J | Integration | Read | Gap | Solo | Read per-charger state, faults, transactions, meter updates, requests and replies from authorized records. | Protocol.ocpp |
| Inspect OpenADR 3.0 | Integration | Read | Gap | Solo | Read site signals, prices, power, solar, storage, events and reports within the permitted scope. | Protocol.openadr |
| Inspect OCPI 2.3.0 | Integration | Read | Gap | Solo | Inspect locations, EVSEs, session status, energy, cost and charge detail records without editing them. | Protocol.ocpi |
| Message history | View | Local | View | Solo | Return from a current-state view to the retained event stream for the active protocol. | Web.messages |
| Chargers, Signals or Sessions | View | Local | View | Solo | Select the protocol’s latest record view. Retain the active filter. | Web.latest |
| Pause or resume feed | View | Local | View | Solo | Hold a window to inspect, scroll or page. Resume live display without pausing any game or other session. | Web.live, Feed.hold |
| Expand or collapse | View | Local | View | Solo | Expand the detail area or return to the list. Keep the current subject in this tab. | Web.expand |
| Message group and equipment filter | View | Local | View | Solo | Choose a message group or a charger, site or EVSE. Changing scope resets the previous transaction, signal, session and period. | Feed.controls |
| Search, / | View | Local | View | Solo | Focus search, filter the current protocol and reset its page. Escape in the search field clears the query when appropriate. | Feed.resetView |
| Clear filters | View | Local | View | Solo | Reset the active protocol’s filters, including an empty result. Retain the authorized feed. | Web.clear |
| Older or newer page | View | Local | View | Solo | Hold the feed and move one page within the retained window. | Web.older, Web.newer |
| Inspect a message | Integration | Read | Gap | Solo | Select one retained sequence. Show metadata, decoded fields, original request and any reply. Missing or expired rows must be explicit. | Feed.messageButton, Feed.moveTo |
| Previous or next message | View | Local | View | Solo | Step within matches by button or left and right arrows. Respect the filtered boundaries. | Web.prev, Web.next |
| Back to stream | View | Local | View | Solo | Close detail or analysis. Retain the user's scope. | Web.back |
| Expand or copy payload | Integration | Read | Gap | Solo | Reveal or copy the authorized raw record on request. Handle clipboard failure without affecting game input. | Feed.payload, Feed.copyRaw |
| Trace across protocols | Integration | Read | Gap | Solo | Follow a visit or transaction, charger, grid peak, target or signal history to its related records. Unavailable correlations stay explicit. | Feed.inspectMessage, Feed.visitPanel |
| Select a metric | Integration | Read | Gap | Solo | Choose charging, power, starts, faults, grid import, solar, battery, rate, active sessions, energy, CDRs or billed totals. Drilling into one subject can change the choices. | Feed.overview, Feed.drawPlot |
| Read a chart and open its source | Integration | Read | Gap | Solo | Hover for time and value. Click a point or activate the peak to find the underlying row. Explain registry changes and history eviction. | Feed.chartPoint |

## Reports and downloads

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Run or retry kwwhat | Integration | Read | Gap | Solo | Run the existing local analysis on an authorized OCPP window. Report jumps to OCPP. Show failures and retry without changing the simulation. | Web.analyze, Web.report, Feed.analyze |
| Summary, site filter and methods | Reports | Read | Gap | Solo | Filter by site. Show visit success, port uptime, delivered energy, capacity used, counting notes and revision. These metrics use a bounded message history. | Analysis.renderReport |
| Explore analyzed visits | Reports | Read | Gap | Solo | Choose end date or outcome, show more visits and follow a specific visit to its source records. | Analysis.visitList |
| Inspect faults and offline gaps | Reports | Read | Gap | Solo | Toggle the longest five or all interruptions and follow each to its source record. | Analysis.interruptions |
| Check a port | Reports | Read | Gap | Solo | Compare uptime and rated power and open the relevant charger log. | Analysis.portHealth |
| Open or dismiss export | View | Local | View | Solo | Open the existing download menu. Clicking outside or Escape closes it. | Web.export |
| All messages, CSV | Integration | Read | Gap | Solo | Export retained records for the selected protocol within the viewer's authorization. | Web.csv |
| Matching messages, CSV | Integration | Read | Gap | Solo | Include the filtered requests and associated replies from this window. | Web.matching |
| Matching messages, JSONL | Integration | Read | Gap | Solo | Export the corresponding retained entries in JSON Lines format. | Web.jsonl |
| Port registry, CSV | Integration | Read | Gap | Solo | Export authorized physical port identities, commissioning intervals, types and power. | Web.ports |
| kwwhat inputs, ZIP | Integration | Read | Gap | Solo | Export the authorized analysis inputs from either report or menu. No credentials or additional host data should enter this archive. | Web.inputs, Web.bundle |

## Special presentations and diagnostics

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Resume Frostpeak tour | View | Local | Solo | Solo | Pause or resume the prepared take with Space or the overlay. It is separate from a live network's time. | Tour.Resume, [Fn.Pointer.read](../../v2/live/frostpeak/takeoff/controls.rs), [Fn.transport](../../v2/live/frostpeak/takeoff.rs) |
| Replay Frostpeak tour | View | Local | Solo | Solo | Replay with R or the overlay. Arrows seek and Shift changes the step. | Tour.Replay |
| Play Frostpeak | Campaign | Solo | Solo | Solo | Leave the take with Escape or Play Frostpeak. Continue the local showcase. | Tour.Play |
| Dirtworks rehearsal | Internal | Internal | Internal | Required | The dedicated film path handles pause, replay, seeking, modified step and exit. Those keys belong to playback while that mode is active. | [Fn.transport](../../v2/live/dirtworks/film.rs) |
| Debug overlay, F3 | Internal | Internal | Internal | Required | When the debug plugin is present, inspect the grid, paths and diagnostics. Keep these out of ordinary permissions. | [Fn.toggle_debug_overlay](../../src/helpers/debug_overlay.rs) |
| Traffic dump, F4 | Internal | Internal | Internal | Required | Developer diagnostic for the current world. Do not use debug output as a player data channel. | [Fn.print_traffic_debug](../../src/helpers/debug_overlay.rs) |
| Fleet debug, F5 | Internal | Internal | Internal | Required | Where installed, toggle the fleet vehicle diagnostic labels. Viewing the count does not accept new contracts. | [Fn.toggle_fleet_debug](../../src/systems/fleet.rs) |
| Scripted capture inputs | Internal | Internal | Internal | Required | Screenshot and verification harnesses can drive the same input paths as players. Keep their synthetic inputs isolated from a connected session. | [Fn.drive](../../v2/live/verify.rs), [Fn.light_study](../../v2/live/verify.rs), [Fn.stage](../../v2/live/people/portraits.rs), [Fn.instrument](../../v2/live/frostpeak/takeoff/capture.rs) |
| Automated open days | Internal | Internal | Internal | Required | The native open-days harness issues real local actions for testing. It has no player control grant. | [Fn.continue_trial](../../v2/live/open_days.rs), [Fn.drive](../../v2/live/open_days.rs) |
