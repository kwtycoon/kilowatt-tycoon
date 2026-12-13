# Operations, charging and incident response

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

The same charger can be reached from the scene, a fault row, a live notification, a service job or a follow camera. All entry points should resolve the same physical installation. A visit, a charger and a charging attempt have different lifetimes. The four connected outlet operations use [existing station inputs](../../crates/kwt-server/src/control.rs).

## Manage → Operations

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Open station activity | View | Local | View | Required | Manage → Operations and the bay status open the same panel. On an empty site the status can lead to Build. | Deck.Activity, Gauge.Bays, Tab.StatsOperations, [Ui.OperationsPanel](../../src/ui/sidebar/operations_panel.rs) |
| Fault and degraded rack list | Incident | Read | Routed | Required | Show reported faults and degraded racks on the current site first. Other subscribed stations use their cabinet readings and station identifiers, including when two lots share a name. | [Fn.update_operations_panel](../../src/ui/sidebar/operations_panel.rs) |
| Inspect fault | Incident | Local | View | Required | Open the same inspector after checking the site, equipment, incident and installation. Switching the viewed site is local to a tab. An open solo shift stays on its operating lot. | [Ui.FaultRow](../../src/ui/sidebar/operations_panel.rs), [Fn.handle_fault_row_clicks](../../src/ui/sidebar/operations_panel.rs), [Fn.follow](../../src/ui/sidebar/operations_panel/shared.rs) |
| Technician status | Incident | Read | Routed | Required | Read availability, assigned station, queue and travel or repair time. Mark the active charger only after resolving the correct site’s cabinet. | [Fn.spawn_technician_section](../../src/ui/sidebar/operations_panel.rs) |
| Walk-in demand by connector | Demand | Read | Routed | Required | Read visits and no matches separately for J1772, CCS1, NACS and MCS. Late joins and restores use the station’s counters. | [Ui.OperationsContent](../../src/ui/sidebar/operations_panel.rs) |
| Station equipment | Cabinet | Read | Routed | Required | Count the chargers and their average health for this lot. Show covered equipment, canopy benefits and automation tier. | [Fn.spawn_equipment_section](../../src/ui/sidebar/operations_panel.rs), Automation.None, Automation.Detect, Automation.Optimize |
| Radio and weak link | Cabinet | Read | Routed | Required | Inspect measured signal, noise and interference, SINR, connection state, chargers connected, coverage and booster count by station. Use lot centre when there are no pads. Explain automatic internet recovery and show where to add backup or strengthen a local Wi-Fi link. | [Fn.spawn_rf_stats_section](../../src/ui/sidebar/operations_panel.rs) |
| Cycle traffic | Demand | Write | Routed | Required | At the selected site, Off, Low, Medium and High scale future realistic and custom arrivals. Accelerated waves, scheduled visits and fleet bookings keep their explicit timetables. | Deck.Traffic, Gauge.Traffic, Game.Traffic |
| Off | Demand | Write | Routed | Required | Stop new unscheduled walk-ins. Keep active visits and explicit schedules. | Usage.Off |
| Low | Demand | Write | Routed | Required | Use 5% of regular walk-in intensity. Confirm on the next eligible arrival. | Usage.Low |
| Medium | Demand | Write | Routed | Required | Use 25% of regular intensity. Keep the current traffic setting on reconnect. | Usage.Medium |
| High | Demand | Write | Routed | Required | Use the full regular walk-in intensity. Apply demand upgrades and site conditions once. | Usage.High |

## Select a charger

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Select a cabinet | Cabinet | Local | View | Required | Click or tap the physical unit. Inspect the same site, identity, rating and specification in the docked inspector or classic menu. The inspector, connector bench and Garage show raised buttons before hover. Readings stay flat. Unavailable commands have no press effect. | [Ui.RadialMenu](../../src/ui/radial_menu.rs), [Ui.InspectorButton](../../v2/live/inspect.rs), [Fn.ButtonFace.paint](../../v2/live/control.rs), Detail.Name, Detail.Spec, [Fn.click_to_select_charger](../../src/systems/interaction.rs) |
| Previous or next | Cabinet | Local | View | Required | Use the arrows beside the charger name or the bracket keys to cycle through cabinets on this site without sending a command. | Bay.Previous, Bay.Next, [Fn.commands](../../v2/live/management.rs) |
| Focus, Z | View | Local | View | Required | Use the Focus button beside Meter and Cable to frame the selected bay. Other observers keep their cameras. | Bay.Focus |
| Meter, M | Cabinet | Local | View | Required | Show the cabinet display and live readings. Camera position is local. | Bay.Meter, Zoom.Meter |
| Cable, K | Cabinet | Local | View | Required | Frame the fitted lead and connection. Do not move the actual connector. | Bay.Cable, Zoom.Cable |
| Close inspector | View | Local | View | Required | Close or use Escape. A changed selection cannot redirect the previous unit’s queued action. | Bay.Close, [Fn.close_radial_menu_on_deselect](../../src/ui/radial_menu.rs), [Fn.handle_dismiss_layer_click](../../src/ui/radial_menu.rs) |
| State and output | Cabinet | Read | View | Required | Read operational state, measured kW and relative power. Show repair and jam states first. A seated visit awaiting permission must never appear available. Distinguish requested and delivered output, faults and withdrawal. | Detail.Status, Detail.Power, MeterBar.Power, [Fn.status](../../v2/live/inspect/network.rs) |
| Condition and protection | Cabinet | Read | Routed | Required | Show the selected cabinet’s health, online modules or reliability, coverage and applicable canopy protection. Refresh from the new installation after a refit. | Detail.Health, Detail.Reliability, Detail.Coverage |
| Active visit | Attempt | Read | Routed | Required | Both tabs inspect the current visit, driver, power, energy and charging status. The active attempt identifies the operation. | Detail.SessionTitle, Detail.Driver, Detail.Progress, Detail.Rate, MeterBar.Charge |
| Unit history | Cabinet | Read | Routed | Required | Open Charger details to see today’s and lifetime kWh plus lifetime sessions and revenue for the installed serial. Changing the selection restores the live view. Split the energy of an open visit at midnight. A replacement starts with its own history. | Detail.Today, Detail.Lifetime, Detail.Sessions, Detail.Revenue, [Fn.sections](../../v2/live/inspect.rs) |
| Recommended next action | Incident | Read | Routed | Required | Use the current fault, service assignment, actor location, stock and parts quote. Show the reason a job cannot proceed. Keep confirmed work separate from an offer. | Detail.Tech, Detail.Guidance, [Fn.handle_radial_menu_buttons](../../src/ui/radial_menu.rs) |
| Connector health | Cabinet | Read | View | Required | Show each installed plug and its wear. Flag worn leads at 55%, urgent wear at 80%, and cut, missing or damaged leads on the affected side. | [Fn.connectors](../../v2/live/inspect.rs) |

## Repair and protect

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Reboot | Incident | Write | Routed | Required | Bind a reboot to the current installation and fault revision. Reject stale requests after a different fault appears. | [Ui.RadialMenuButton](../../src/ui/radial_menu.rs), Service.Reboot, Game.Reboot |
| Soft reboot | Incident | Write | Routed | Required | A communication or payment fault allows a soft reboot. Pending feedback precedes confirmed recovery. A second click cannot bypass the cooldown. | Remote.SoftReboot, Fault.CommunicationError, Fault.PaymentError |
| Hard reboot | Incident | Write | Routed | Required | The same button chooses hard reboot for firmware faults. The two cooldowns run independently. | Remote.HardReboot, Fault.FirmwareFault |
| Reset modules or book rack service | Incident | Write | Routed | Required | Show available and healthy kW. Reset cooled trips for free, or sign the displayed technician ceiling for worn modules or a dirty filter. Reject a changed quote or rack revision. | Service.Rack, Game.ServiceRack, [Fn.style_buttons](../../v2/live/inspect.rs) |
| Book or dispatch technician | Incident | Write | Routed | Required | Dispatch a reported physical fault once. Both tabs show travel, work remaining and the invoice. A returning observer sees the same job. After a failed visit the same button reads Send again and approves the second visit. | Service.Dispatch, Game.Dispatch, Game.Retry |
| Restart on site with the hero | Incident | Write | Routed | Required | A software fault on a charger with no connection offers Send and the hero's name in place of Reboot. The hero walks over and restarts the cabinet for free. It always clears the software fault and does not bring the network back. In 3D the hero order reads Send and the hero's name to restart for any software fault, and the remote reboot is hidden while the charger has no connection. | Service.HeroRestart, Order.Restart, Offer.Restart |
| Ground fault | Incident | Auto | Routed | Required | Settle parts, labour and coverage once for the repair attempt. Charging resumes after recovery. | Fault.GroundFault |
| Cable damage | Incident | Auto | Routed | Required | Identify the installed lead and spare needed. Show the quote before approval and replace only the damaged lead after service. A busy cabinet retains its current visit. | Fault.CableDamage |
| Stolen cable | Incident | Auto | Gap | NET-010 | Project the physical theft and missing lead. Use the correct warranty exclusion and repair cost. Threat simulation is absent in the connected company. | Fault.CableTheft |
| Stuck plug and release | Incident | Auto | Routed | Required | Recheck the release ticket on arrival. One authorized responder frees the driver. Show release and departure from host readings, including when work spans a restore. | Fault.StuckConnector, Remote.ReleaseConnector |
| Buy or remove cable protection | Cabinet | Write | Guarded | NET-010 | Solo uses the unit-specific price, protection and available cash. Omit both connected actions and reject either request at the host before any change or refund. | Service.UpgradeAntiTheft, Game.CableProtection |
| Hacker overload | Incident | Auto | Gap | NET-010 | Show the attacker and target, timed power lock, override, defenses and recovery. Invalidate stale controls when the attack changes. | Attack.TransformerOverload |
| Hacker price change | Incident | Auto | Gap | NET-010 | Display the timed pricing override, disabled edits and restored rate. Apply the actual price to metered intervals. | Attack.PriceSlash |
| Hacker cable cut | Incident | Auto | Gap | NET-010 | Target the same physical cabinet in every tab. Show the attack outcome and subsequent repair without repeating the cost. | Attack.CableCut |
| Theft in progress | Incident | Auto | Gap | NET-010 | Follow an approaching robber, stealing and escape. Include deterrence, interruption, damage and service outcome. | [Fn.cable_theft_system](../../src/systems/robber.rs) |
| Customer ticket types | Internal | Internal | Internal | Required | Ticket data and SLA rules exist. No general player ticket queue was found in the current live UI. Distinguish automatic consequences from player controls. | Issue.AppError, Issue.BillingDispute, Issue.ConnectorStuck, Issue.SessionDidntStart, Issue.SlowCharging |
| Ticket resolution values | Internal | Internal | Internal | Required | The model lists responses, but these are not six live menu buttons. A future ticket screen should have its own authority review. | Answer.Acknowledge, Answer.Apologize, Answer.DispatchTechnician, Answer.FullRefund, Answer.Ignore, Answer.PartialRefund |

## Connected operations in the same inspector

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Effective cap and energy meter | Cabinet | Read | Routed | Required | Show measured Wh and the active kW ceiling. Identify an external cap when there is no operator cap. When the operator sets a higher ceiling, show both values. | [Ui.Reading](../../v2/live/inspect/network.rs), [Fn.meter_reading](../../v2/live/inspect/network.rs) |
| 60 kW ceiling | Cabinet | Write | Routed | Required | Use the preset when the rating exceeds 60 kW and the operator has not already set that cap. Observe actual kW and Wh. A separate limit can reduce delivery further. | Input.Limit, Outlet.Limit, [Fn.operator_cap](../../v2/live/inspect/network.rs), [Fn.cap_change](../../v2/live/inspect/network.rs) |
| Lower cap | Cabinet | Write | Routed | Required | Subtract 10 kW from the operator ceiling, down to zero. Without an operator ceiling, start from the lower of the active limit and equipment rating. Recheck authority and installation. | Outlet.Less |
| Raise cap | Cabinet | Write | Routed | Required | Only with an operator ceiling. Add 10 kW, up to the unit rating. Leave unrelated service limits in force. | Outlet.More |
| Clear cap | Cabinet | Write | Routed | Required | Remove only the operator ceiling. An external ceiling has no Clear button. Utility, site, thermal, vehicle and equipment limits remain. | Outlet.Clear |
| Operate a charger breaker | Cabinet | Write | Routed | Required | Bind to the selected installation. Opening cuts power at once, settles the sale once and leaves a connected lead to release normally. Show both roles the confirmed isolation. | Input.Breaker, Outlet.Breaker |
| Enable or withdraw | Cabinet | Write | Routed | Required | Withdraw an occupied unit without forcing a second stop. Apply disable when idle. Re-enable explicitly. These inspector operations currently appear in connected mode. | Input.Availability, Outlet.Enable, Remote.Enable, Remote.Disable |
| Admit the fitted visit | Attempt | Write | Routed | Required | Only for supervised contact awaiting permission, before a session opens. Use the visit and attempt on the actual contact. Verify the charger, fitted head and availability. An ordinary solo station can admit automatically. | Input.Admission, Outlet.Allow, [Fn.occupant](../../v2/live/inspect/network.rs) |
| Decline the fitted visit | Attempt | Write | Routed | Required | Deny only the selected pending attempt. Never carry the decision into the next visit. | Outlet.Deny |
| Pause charging | Attempt | Write | Routed | Required | Hold this session at zero power and keep other caps. After two game minutes without useful power the driver leaves and pays for energy already received. | Input.SetSuspended, Outlet.Pause |
| Resume charging | Attempt | Write | Routed | Required | Remove the operator pause for the same session. The strictest remaining power policy still applies. | Outlet.Resume |
| Stop charge | Attempt | Write | Routed | Required | Only while charging. Verify the same fitted visit, attempt and open session before submitting. End the sale once, then release the connector through normal gameplay. | Input.Stop, Outlet.Stop |
| Operate the main breaker | Power | Write | Routed | Required | The main cuts every charger at this site. Closing it preserves open branches, withdrawals and tariff limits. The observer sees the handle position. | Input.MainBreaker |
| Constrain grid import | Power | Write | Routed | Required | In Manage → Power controls, limit the selected meter to 25, 50 or 100 kW for 15 minutes. Clear only the operator setting. Both roles see actual import, utility and operator limits and time left. The lower limit applies alongside charging density and cabinet ceilings. | Input.Import, [Fn.update](../../src/ui/sidebar/grid_import.rs) |
| Apply a player operation | Cabinet | Write | Routed | Required | The company accepts an allowlist of station operations. Preserve the cabinet installation plus attempt identity where required. Enforce external authority in the host. | Game.Operate, [Fn.press](../../v2/live/inspect/network.rs) |

## Connector inspection

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Inspect or exit, I | Cabinet | Local | View | Required | Select a specific plug to open it. I follows the active plug, known fault or most worn lead. Discard temporary wear, scrub position and fitting previews on exit. Solo pauses for inspection. The host and other players continue in connected play. | Lab.Back, Lab.Cancel, Bench.Title, Bench.Controls, Bench.Mode, Bench.Status, [Fn.control](../../v2/live/workshop.rs) |
| Select the lead | Cabinet | Local | View | Required | Inspect A or B where installed. Rebuild the pin model and compatible inlet when the family changes. | Lab.Head, Bench.Label, Bench.Count |
| Compare an inlet | Cabinet | Local | View | Required | Choose an inlet family or follow the connected driver. This is an inspection choice. | Lab.Inlet, Bench.Summary, Bench.Detail |
| Plug & pinout | View | Local | View | Required | Open with the installed plug and matching vehicle inlet side by side. Show exactly two tabs, Plug & pinout and Fit test. | Lab.View, Study.Pinout, Bench.Tab, Bench.Callout, Bench.Contacts, Timeline.Map |
| Select a contact | View | Local | View | Required | Select a label, pin, socket or contact row to highlight the matching positions. Select it again to clear. Keep the selection local. | Lab.Pin, Bench.Tip, [Fn.Workshop.select_pin](../../v2/live/workshop.rs) |
| Fit test | View | Local | View | Required | Rotate and zoom the fit demonstration. A selected contact shows the mating detail at the same paused depth. Reset returns to the full plug. The actual connection stays unchanged. | Study.Fit, Bench.Housing, Bench.Latch, Timeline.Tag, [Fn.Input.orbit](../../v2/live/workshop.rs) |
| Replay, scrub or reset | View | Local | View | Required | Play or pause the illustration, move its timeline or reset the camera. These controls affect the inspection only. | Lab.Playback, Lab.Reset, Bench.Play, Bench.Position, Timeline.Tray, Timeline.Track, Timeline.Sample, Timeline.SampleTrack |
| Wear preview | Cabinet | Local | View | Required | Run a local demonstration with the current wear and maintenance setting. Discard it with no equipment write. | Lab.Preview, Bench.Wear, Bench.Condition, Bench.Impact, [Fn.refresh](../../v2/live/workshop/panel.rs) |
| Quote and hand off to Garage | Service | Write | Gap | NET-008 | Keep the cable inspection available. Only solo can quote and replace a head in the workshop. A connected inspection leaves the host clock running. | Lab.Replace, Bench.Pay |

## Technician labor quote

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Standard labor | Incident | Read | Routed | Required | Quote $150/h for a cabinet with no prior hero repair and no guard. Apply the selected plan to the accepted quote. | Rate.Standard |
| Watching the technician | Incident | Read | Routed | Required | A guard on a cabinet without prior hero work raises labor to 1.5×. Keep the accepted rate through travel, service and restart. | Rate.Watching |
| Prior hero work | Incident | Read | Routed | Required | Prior hero repair of the same serial takes precedence at 2×. A rejoin shows the same quote and a neighboring or replacement cabinet has independent history. | Rate.PriorWork |

## What the reported charger state means

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Available | Cabinet | Read | View | Required | A healthy free cabinet can be selected for inspection. The company checks occupancy again for a sale, reservation, service or refit. | Status.Available |
| Reserved | Cabinet | Read | Routed | Required | Show the hold in the inspector. A hold does not imply that the vehicle has already plugged in. | Status.Reserved |
| Connected or awaiting admission | Attempt | Read | Routed | Required | A physical contact can exist before a sale. Show Awaiting admission when permission is required. Both tabs see the same state. Only the controller can decide. | Status.Connected |
| Charging | Attempt | Read | Routed | Required | An open session has its own identity. Read actual kW and Wh and offer Stop only for a matching active session. | Status.Charging |
| Suspended | Attempt | Read | Routed | Required | Preserve the open session during a zero-power interval. Never count it as a second admission or settlement. | Status.Suspended |
| Unavailable | Cabinet | Read | Routed | Required | Distinguish withdrawal from completed disablement. Recheck availability after the last fitted vehicle clears. | Status.Unavailable |
| Faulted | Incident | Read | Routed | Required | Show active faults and work on the affected hardware. Post a fault card only on reported detection and preserve subsequent recovery in activity, even between polls. | Status.Faulted |
