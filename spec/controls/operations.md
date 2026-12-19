# Operations, charging and incident response

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

The same charger can be reached from the scene, a fault row, a live notification, a service job or a follow camera. All entry points should resolve the same physical installation. A visit, a charger and a charging attempt have different lifetimes. The four connected outlet operations use [existing station inputs](../../crates/kwt-server/src/control.rs).

## Manage → Operations

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Open station activity | View | Local | View | Manage → Operations and the bay status open the same panel. On an empty site the status can lead to Build. | Deck.Activity, Gauge.Bays, Tab.StatsOperations, [Ui.OperationsPanel](../../src/ui/sidebar/operations_panel.rs), Panel.Operations |
| Fault and degraded rack list | Incident | Read | Routed | Show reported faults and degraded racks on the current site first. Other subscribed stations use their cabinet readings and station identifiers, including when two lots share a name. | [Fn.update_operations_panel](../../src/ui/sidebar/operations_panel.rs) |
| Inspect fault | Incident | Local | View | Open the same inspector after checking the site, equipment, incident and installation. Switching the viewed site is local to a tab. An open solo shift stays on its operating lot. | [Ui.FaultRow](../../src/ui/sidebar/operations_panel.rs), [Fn.handle_fault_row_clicks](../../src/ui/sidebar/operations_panel.rs), [Fn.follow](../../src/ui/sidebar/operations_panel/shared.rs) |
| Technician status | Incident | Read | Routed | Read availability, assigned station, queue and travel or repair time. Mark the active charger only after resolving the correct site’s cabinet. | [Fn.spawn_technician_section](../../src/ui/sidebar/operations_panel.rs) |
| Walk-in demand by connector | Demand | Read | Routed | Read visits and no matches separately for J1772, CCS1, NACS and MCS. Late joins and restores use the station’s counters. | [Ui.OperationsContent](../../src/ui/sidebar/operations_panel.rs) |
| Station equipment | Cabinet | Read | Routed | Count the chargers and their average health for this lot. Show covered equipment, canopy benefits and automation tier. | [Fn.spawn_equipment_section](../../src/ui/sidebar/operations_panel.rs), Automation.None, Automation.Detect, Automation.Optimize |
| Radio and weak link | Cabinet | Read | Routed | Inspect measured signal, noise and interference, SINR, coverage, fault risk and booster count by station. Use lot centre when there are no pads. | [Fn.spawn_rf_stats_section](../../src/ui/sidebar/operations_panel.rs) |
| Cycle traffic | Demand | Write | Routed | At the selected site, Off, Low, Medium and High scale future realistic and custom arrivals. Accelerated waves, scheduled visits and fleet bookings keep their explicit timetables. | Deck.Traffic, Gauge.Traffic, Game.Traffic |
| Off | Demand | Write | Routed | Stop new unscheduled walk-ins. Keep active visits and explicit schedules. | Usage.Off |
| Low | Demand | Write | Routed | Use 5% of regular walk-in intensity. Confirm on the next eligible arrival. | Usage.Low |
| Medium | Demand | Write | Routed | Use 25% of regular intensity. Keep the current traffic setting on reconnect. | Usage.Medium |
| High | Demand | Write | Routed | Use the full regular walk-in intensity. Apply demand upgrades and site conditions once. | Usage.High |

## Select a charger

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Select a cabinet | Cabinet | Local | View | Click or tap the physical unit. Inspect the same site, identity, rating and specification in the docked inspector or classic menu. | [Ui.RadialMenu](../../src/ui/radial_menu.rs), [Ui.InspectorButton](../../v2/live/inspect.rs), Detail.Name, Detail.Spec, [Fn.click_to_select_charger](../../src/systems/interaction.rs) |
| Previous or next | Cabinet | Local | View | Use the arrows or bracket keys to cycle through cabinets on this site without sending a command. | Bay.Previous, Bay.Next, [Fn.commands](../../v2/live/management.rs) |
| Focus, Z | View | Local | View | Frame the selected bay. Other observers keep their cameras. | Bay.Focus |
| Meter, M | Cabinet | Local | View | Show the cabinet display and live readings. Camera position is local. | Bay.Meter, Zoom.Meter |
| Cable, K | Cabinet | Local | View | Frame the fitted lead and connection. Do not move the actual connector. | Bay.Cable, Zoom.Cable |
| Close inspector | View | Local | View | Close or use Escape. A changed selection cannot redirect the previous unit’s queued action. | Bay.Close, [Fn.close_radial_menu_on_deselect](../../src/ui/radial_menu.rs), [Fn.handle_dismiss_layer_click](../../src/ui/radial_menu.rs) |
| State and output | Cabinet | Read | View | Read operational state, measured kW and relative power. Show repair and jam states first. A seated visit awaiting permission must never appear available. Distinguish requested and delivered output, faults and withdrawal. | Detail.Status, Detail.Power, MeterBar.Power, [Fn.status](../../v2/live/inspect/network.rs) |
| Condition and protection | Cabinet | Read | Partial | Read health, reliability or online module count, coverage and applicable PV protection. Reflect rack and service changes as well as incidents. | Detail.Health, Detail.Reliability, Detail.Coverage |
| Active visit | Attempt | Read | Partial | Show vehicle, charge progress, delivered energy, rate and session state. Fill vehicle and driver facts from the same visit on both tabs. | Detail.SessionTitle, Detail.Driver, Detail.Progress, Detail.Rate, MeterBar.Charge |
| Unit history | Cabinet | Read | Partial | Read daily and lifetime sessions and revenue. Preserve counters across day rollover. Replacing a unit starts a new physical identity. | Detail.Today, Detail.Lifetime, Detail.Sessions, Detail.Revenue |
| Recommended next action | Incident | Read | Partial | Recompute recommendations from current fault, service eligibility, queued work and operator location. Show a reason when unavailable. | Detail.Tech, Detail.Guidance, [Fn.handle_radial_menu_buttons](../../src/ui/radial_menu.rs) |
| Connector health | Cabinet | Read | View | Show the lead in use, type, wear and recommended inspection. Open the existing workshop for detail. | Detail.Connector |

## Repair and protect

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Reboot | Incident | Write | Partial | Offer on warning or offline units with a remote fault. Check the same incident, cooldown and outcome. Route exists. Verify recovery timing, notifications and remote failures. | [Ui.RadialMenuButton](../../src/ui/radial_menu.rs), Service.Reboot, Game.Reboot |
| Soft reboot | Incident | Write | Partial | For communication or payment faults. Acknowledge the request separately from actual recovery and revenue resumption. | Remote.SoftReboot, Fault.CommunicationError, Fault.PaymentError |
| Hard reboot | Incident | Write | Partial | The same button chooses the firmware recovery path. Repeated clicks must not bypass the cooldown. | Remote.HardReboot, Fault.FirmwareFault |
| Book or dispatch technician | Incident | Write | Partial | Require a physical fault and no queued or active repair. Solo distinguishes booking before opening from dispatch. Company creates and dispatches an order. Return the queue, bill and result to the regular controls. | Service.Dispatch, Game.Dispatch |
| Ground fault | Incident | Auto | Partial | Route to on-site repair. Apply parts, labor and applicable coverage once. | Fault.GroundFault |
| Cable damage | Incident | Auto | Partial | Identify the installed lead, mark service needed and preserve the quote and occupied bay constraints. | Fault.CableDamage |
| Stolen cable | Incident | Auto | Gap | Project the physical theft and missing lead. Use the correct warranty exclusion and repair cost. Threat simulation is absent in the connected company. | Fault.CableTheft |
| Stuck plug and release | Incident | Auto | Partial | A trapped vehicle needs an authorized helper at the cabinet. Show rescue, release and exit. The low-level release is not a free inspector button. | Fault.StuckConnector, Remote.ReleaseConnector |
| Buy or remove cable protection | Cabinet | Write | Partial | Use the unit-specific price, current protection and available cash. State changes are routed. Verify theft prevention and actual refund behavior with incidents. | Service.UpgradeAntiTheft, Game.CableProtection |
| Hacker overload | Incident | Auto | Gap | Show the attacker and target, timed power lock, override, defenses and recovery. Invalidate stale controls when the attack changes. | Attack.TransformerOverload |
| Hacker price change | Incident | Auto | Gap | Display the timed pricing override, disabled edits and restored rate. Apply the actual price to metered intervals. | Attack.PriceSlash |
| Hacker cable cut | Incident | Auto | Gap | Target the same physical cabinet in every tab. Show the attack outcome and subsequent repair without repeating the cost. | Attack.CableCut |
| Theft in progress | Incident | Auto | Gap | Follow an approaching robber, stealing and escape. Include deterrence, interruption, damage and service outcome. | [Ui.DailyRobberyTracker](../../src/systems/robber.rs) |
| Customer ticket types | Internal | Internal | Internal | Ticket data and SLA rules exist. No general player ticket queue was found in the current live UI. Distinguish automatic consequences from player controls. | Issue.AppError, Issue.BillingDispute, Issue.ConnectorStuck, Issue.SessionDidntStart, Issue.SlowCharging |
| Ticket resolution values | Internal | Internal | Internal | The model lists responses, but these are not six live menu buttons. A future ticket screen should have its own authority review. | Answer.Acknowledge, Answer.Apologize, Answer.DispatchTechnician, Answer.FullRefund, Answer.Ignore, Answer.PartialRefund |

## Connected operations in the same inspector

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Effective cap and energy meter | Cabinet | Read | Routed | Show measured Wh and the active kW ceiling. Identify an external cap when there is no operator cap. When the operator sets a higher ceiling, show both values. | [Ui.Reading](../../v2/live/inspect/network.rs), [Fn.meter_reading](../../v2/live/inspect/network.rs) |
| 60 kW ceiling | Cabinet | Write | Routed | Use the preset when the rating exceeds 60 kW and the operator has not already set that cap. Observe actual kW and Wh. A separate limit can reduce delivery further. | Input.Limit, Outlet.Limit, [Fn.operator_cap](../../v2/live/inspect/network.rs), [Fn.cap_change](../../v2/live/inspect/network.rs) |
| Lower cap | Cabinet | Write | Routed | Subtract 10 kW from the operator ceiling, down to zero. Without an operator ceiling, start from the lower of the active limit and equipment rating. Recheck authority and installation. | Outlet.Less |
| Raise cap | Cabinet | Write | Routed | Only with an operator ceiling. Add 10 kW, up to the unit rating. Leave unrelated service limits in force. | Outlet.More |
| Clear cap | Cabinet | Write | Routed | Remove only the operator ceiling. An external ceiling has no Clear button. Utility, site, thermal, vehicle and equipment limits remain. | Outlet.Clear |
| Enable or withdraw | Cabinet | Write | Routed | Withdraw an occupied unit without forcing a second stop. Apply disable when idle. Re-enable explicitly. These inspector operations currently appear in connected mode. | Input.Availability, Outlet.Enable, Remote.Enable, Remote.Disable |
| Admit the fitted visit | Attempt | Write | Routed | Only for supervised contact awaiting permission, before a session opens. Use the visit and attempt on the actual contact. Verify the charger, fitted head and availability. An ordinary solo station can admit automatically. | Input.Admission, Outlet.Allow, [Fn.occupant](../../v2/live/inspect/network.rs) |
| Decline the fitted visit | Attempt | Write | Routed | Deny only the selected pending attempt. Never carry the decision into the next visit. | Outlet.Deny |
| Pause charging | Attempt | Write | Routed | Hold this session at zero power. Keep other operator and protocol caps and the open receipt. | Input.SetSuspended, Outlet.Pause |
| Resume charging | Attempt | Write | Routed | Remove the operator pause for the same session. The strictest remaining power policy still applies. | Outlet.Resume |
| Stop charge | Attempt | Write | Routed | Only while charging. Verify the same fitted visit, attempt and open session before submitting. End the sale once, then release the connector through normal gameplay. | Input.Stop, Outlet.Stop |
| Constrain grid import | Power | Write | Partial | Station input supports a real-kW constraint and expiry. The normal power menu exposes charging density instead. A grid request and a cabinet ceiling have independent authority. | Input.Import |
| Apply a player operation | Cabinet | Write | Routed | The company accepts an allowlist of station operations. Preserve the cabinet installation plus attempt identity where required. Enforce external authority in the host. | Game.Operate, [Fn.press](../../v2/live/inspect/network.rs) |

## Connector inspection

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Inspect or exit, I | Cabinet | Local | Partial | Open the connector bench from the inspector or I. Cancel preview or confirmation, then return. Solo pauses here. A connected bench must leave the shared clock running. | Lab.Back, Lab.Cancel, Bench.Title, Bench.Controls, Bench.Mode, Bench.Status, [Fn.control](../../v2/live/workshop.rs) |
| Select the lead | Cabinet | Local | View | Inspect A or B where installed. Rebuild the pin model and compatible inlet when the family changes. | Lab.Head, Bench.Label, Bench.Count |
| Compare an inlet | Cabinet | Local | View | Choose an inlet family or follow the connected driver. This is an inspection choice. | Lab.Inlet, Bench.Summary, Bench.Detail |
| Plug or inlet view | View | Local | View | Rotate and zoom the physical model. Preserve the live connection on the station. | Lab.View, Study.Plug, Study.Inlet, Bench.Callout, Bench.Contacts, [Fn.Input.orbit](../../v2/live/workshop.rs) |
| Pinout | View | Local | View | Select and inspect a labeled contact. Keep pin selection local. | Study.Pinout, Lab.Pin, Timeline.Map, Timeline.Tag |
| Fit or cutaway | View | Local | View | See an insertion and compatibility demonstration independent of the real visit. | Study.Fit, Study.Section, Bench.Housing, Bench.Latch, Bench.Tip |
| Replay, scrub or reset | View | Local | View | Play or pause the illustration, move its timeline or reset the camera. These controls affect the inspection only. | Lab.Playback, Lab.Reset, Bench.Play, Bench.Position, Timeline.Tray, Timeline.Track, Timeline.Sample, Timeline.SampleTrack |
| Wear preview | Cabinet | Local | View | Run a local demonstration with the current wear and maintenance setting. Discard it with no equipment write. | Lab.Preview, Bench.Wear, Bench.Condition, Bench.Impact, [Fn.refresh](../../v2/live/workshop/panel.rs) |
| Quote and hand off to Garage | Service | Write | Gap | Recheck occupancy, funds and quoted head on confirmation. Open the same service job without a local purchase or a second charge. | Lab.Replace, Bench.Pay |

## Technician labor quote

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Standard labor | Incident | Read | Partial | Use the regular rate if there is no prior hero repair and the hero is away. Quote against current coverage, site and task. | Rate.Standard |
| Watching the technician | Incident | Read | Partial | The solo rate is 1.5× when a hero is at the charger without prior work. Show this before accepting a dispatch and verify the settlement uses that basis. | Rate.Watching |
| Prior hero work | Incident | Read | Partial | Earlier hero service takes precedence at 2×. A fresh join must retain the prior work and the applicable quote. | Rate.PriorWork |

## What the reported charger state means

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Available | Cabinet | Read | View | A healthy free cabinet can be selected for inspection. The company checks occupancy again for a sale, reservation, service or refit. | Status.Available |
| Reserved | Cabinet | Read | Routed | Show the hold in the inspector. A hold does not imply that the vehicle has already plugged in. | Status.Reserved |
| Connected or awaiting admission | Attempt | Read | Routed | A physical contact can exist before a sale. Show Awaiting admission when permission is required. Both tabs see the same state. Only the controller can decide. | Status.Connected |
| Charging | Attempt | Read | Routed | An open session has its own identity. Read actual kW and Wh and offer Stop only for a matching active session. | Status.Charging |
| Suspended | Attempt | Read | Routed | Preserve the open session during a zero-power interval. Never count it as a second admission or settlement. | Status.Suspended |
| Unavailable | Cabinet | Read | Routed | Distinguish withdrawal from completed disablement. Recheck availability after the last fitted vehicle clears. | Status.Unavailable |
| Faulted | Incident | Read | Partial | Follow detection, diagnosis and repair. Keep a currently jammed lead or active repair visible. Check that the state and detected-fault notice use the intended audience and detection time. | Status.Faulted |
