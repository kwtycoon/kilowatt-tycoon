# Garage and on-site work

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

This is the fictional game’s [Garage](../../v2/live/garage.rs), with its [work state](../../src/systems/garage.rs), [quotes and settlement](../../src/systems/garage/settlement.rs) and [existing prompts](../../v2/live/garage/controls.rs). In connected play, Manage → Garage opens the [service queue and equipment list](../../src/ui/sidebar/operations_panel.rs). Both roles can inspect equipment and the controller can assign a hero or technician. The hands-on workshop stays solo. Its rows below describe the additional work for a shared workshop. The service job owns committed work, while each tab owns its lens, hover, hints and unfinished gesture.

## Choose and authorize the job

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Open Garage, J | Service | Read | Routed | Required | Manage → Garage shows station crew, service queue and chargers to both players. Select a unit for inspection, hero orders and dispatch. J opens the hands-on workshop in solo only. | Deck.Garage, Detail.Garage, Booking.Job, [Fn.control](../../v2/live/garage.rs), [Fn.paint](../../v2/live/garage/overlay.rs), Tab.Garage |
| Open a specific service call | Service | Read | Gap | NET-008 | Resolve the cabinet and optional lead from a notice or workshop. Check the target is still installed before showing the quote. | Job.Open, Booking.Cable |
| Next job | Service | Local | Gap | NET-008 | Move from a receipt to the next eligible task. Re-evaluate its identity and availability without accepting it automatically. | Job.Next |
| Later | Service | Local | Gap | NET-008 | Defer the local prompt. Do not dismiss the fault or clear another operator’s booking. | Job.Later |
| Hide a prompt or receipt | Service | Local | Gap | NET-008 | Close this tab’s job notification without ending the service or dropping its receipt. | Job.Hide, Job.Dismiss |
| Watch a visit | Service | Local | Gap | NET-008 | Follow the occupying vehicle for the same reservation until the bay clears. | Job.Watch |
| Release hold | Service | Write | Gap | NET-008 | Remove only the current matching service reservation. Re-evaluate booking eligibility. | Job.Release |
| Return to service | Service | Write | Gap | NET-008 | Recheck the completed job, cooldown, health and remaining limits before accepting visits. | Job.Enable, Booking.Enable |
| Send away, Y | Service | Write | Gap | NET-008 | Target the actual occupant shown in the brief. Record any interrupted sale and departure once. | Garage.SendAway |
| Service after visit, 1 | Service | Write | Gap | NET-008 | Reserve the unit after its current customer. Keep the existing charging attempt alive. Resume the same hold after reconnect. | Garage.AfterVisit |
| Choose cable service | Service | Local | Gap | NET-008 | Preview repair of the selected head and optional support change. Requote before authorizing. | Work.Plan, Task.Cable |
| Choose power rack | Service | Local | Gap | NET-008 | Compare installed modules, degraded capacity, repair target and parts cost. | Task.Power |
| Choose air filter | Service | Local | Gap | NET-008 | Inspect condition, cleaning and replacement options and pricing. | Task.Filter |
| Choose A or B | Service | Local | Gap | NET-008 | A selects the first head and B the second where fitted. An authorized job cannot transfer a paid replacement to another lead. | Work.Select |
| Choose replacement finish, C | Service | Local | Gap | NET-008 | Cycle Factory, Teal and Orange. Commit the selection with the job, independent of the Build kit. | Work.Finish |
| Choose factory or swivel guide, U | Service | Local | Gap | NET-008 | Show the $85 option and refreshed quote. Charge only when the corresponding work commits. | Work.Upgrade |
| Parts & costs | Service | Local | Gap | NET-008 | Show the installed leads and any cut, missing or worn cable on the service page. Open a separate page for connector selection, cart and itemized estimate. C opens parts from the quote. | Garage.PartsAndCosts |
| Customize cable | Service | Local | Gap | NET-008 | Open finish and swivel options from Parts & costs with the button or C. Keep dispatch and repair shortcuts inactive on both pages. | Garage.CustomizeCable |
| Back to parts or quote | Service | Local | Gap | NET-008 | Go up one level with the button, Escape or Enter without hiring or starting a repair. | Garage.BackToQuote, [Fn.browse](../../v2/live/garage/controls.rs) |
| Repair as the hero | Service | Write | Gap | NET-008 | Authorize the selected task with the site’s hero and a current parts quote. Bind the target, actor, warranty and stocked cart. | Garage.Hero |
| Call, book or queue technician, T | Service | Write | Gap | NET-008 | Check occupancy and worker availability, travel and labor estimate, warranty and existing dispatch. Create one work order. This is distinct from dispatching an ordinary fault. | Garage.Hire |
| Bring cart to job | Cart | Write | Gap | NET-008 | Assign the current site cart to the service target. Show the route and wait for actual arrival. | Garage.BringCart, JobPin.Handle, JobPin.Bay, JobPin.Trail |
| Restock from the job, R | Cart | Write | Gap | NET-008 | Use the same inventory and locker as field orders. Hold the existing job while collecting parts. | Garage.Restock |

## Controls inside the service view

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Show or hide hints, G | Service | Local | Gap | NET-008 | Toggle hints beside the repair actions or use G. Reveal actionable highlights and numbered choices. Enter and 1–7 use the currently offered actions. Authorization follows the chosen action. | Garage.Guidance |
| Lot view, V | Service | Local | Gap | NET-008 | Inspect site context without moving the shared worker. | Garage.Overview |
| Panel close-up, Z | Service | Local | Gap | NET-008 | Toggle full panel and detail when the panel is available. Selection follows the displayed circuit. | Garage.BreakerView, Stage.Panel |
| Inspect part | Service | Local | Gap | NET-008 | Inspect rack, cooling, controller, rear bay, supply or outputs. Camera and hit testing remain local. | Garage.Inspect, Stage.Front, Stage.Interior, Stage.Rear, Stage.Barriers |
| Return to job, F | Service | Local | Gap | NET-008 | Return from a detail or lot view to the same job. Drag and scroll affect only this camera. | Garage.Return |
| Move tool left or right | Service | Local | Gap | NET-008 | Adjust a pending tool gesture. Use the current step to decide whether it is still relevant. | Garage.Shift |
| Put down tool | Service | Local | Gap | NET-008 | Drop an uncommitted interaction without advancing work. | Garage.PutDown |
| Press or hold to apply | Service | Write | Gap | NET-008 | A completed press or tightening gesture yields one accepted work action. Interpolation or repeated frames must not repeat it. | Garage.Apply, Stroke.PickUp, Stroke.Detent, Stroke.Ratchet, Stroke.Stop, [Fn.Session.manipulate](../../v2/live/garage/tool.rs), [Fn.Session.tool_input](../../v2/live/garage/tool.rs) |
| Execute offered step | Service | Write | Gap | NET-008 | The host reuses Work.act and the current work order. Confirm one transition per authorized gesture, including its duration and any outcome. | Garage.Do, [Fn.read](../../v2/live/garage/controls.rs), [Fn.scene_pointer](../../v2/live/garage/controls.rs) |

## Work state and cabinet systems

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Stop bookings | Service | Write | Gap | NET-008 | Suspend new use for the current service ticket. Keep the station’s other units running. | Work.Suspend |
| Place or clear barriers | Service | Write | Gap | NET-008 | Reflect the job’s barrier state and any movement restrictions on both tabs. | Work.Barriers |
| Go to panel or bay | Service | Write | Gap | NET-008 | Use actual worker travel between points. A camera cut is never arrival. | Work.Go |
| Open or close directory | Service | Write | Gap | NET-008 | Preserve the job’s panel door and displayed electrical directory. | Work.Directory |
| Select a circuit | Service | Write | Gap | NET-008 | Scope is one bay, a row or the main. Invalidate the target on directory changes. Show the affected units. | Work.SelectCircuit |
| Change circuit state | Service | Write | Gap | NET-008 | Verify the current job and circuit state. Reflect affected bay availability, actual power and restart state, including impacts outside this bay. | Work.Switch |
| Change personal lock | Service | Write | Gap | NET-008 | Keep the game worker’s ownership through tab handoff. Assigning network control does not change the job owner. | Work.Lock |
| Change signed tag | Service | Write | Gap | NET-008 | Show the current tag and owner on every tab. Prevent a stale confirmation from changing a replacement job. | Work.Tag |
| Test or recheck | Service | Write | Gap | NET-008 | Start one in-game check for the current work state. Persist the outcome and in-progress phase. | Work.Check |
| In-game test animation | Service | Auto | Gap | NET-008 | Mirror the timed stages from the existing work state. The apparent movement of a probe cannot authorize the next step. | Check.TryStart, Check.Discharge, Check.OpenHatch, Check.Prove, Check.Measure, Check.Reprove, Check.Withdraw, Check.CloseHatch |
| Test display | Service | Read | Gap | NET-008 | Show the current game instrument mode, terminals, reading, confirmation or failed reference. These are display states, not nine manual controls. | Meter.Ac, Meter.Dc, Probe.A, Probe.B, Probe.C, Probe.Earth, Probe.Negative, Probe.Positive, Probe.RefBlack, Probe.RefRed |
| Secure a superseded job | Service | Write | Gap | NET-008 | Keep the original isolation and parts with their real owner. Never apply the abandoned task to a replacement cabinet. | Work.Secure |
| Front door and cover | Service | Write | Gap | NET-008 | Apply the selected door or cover transition against the current work state. Persist both states. | Work.Door, Work.Shield |
| Rear door and module guard | Service | Write | Gap | NET-008 | Project the current power rack access state to both tabs. Revalidate the offered step. | Work.RearDoor, Work.BranchGuard |
| Retainer and cable guide | Service | Write | Gap | NET-008 | Use the selected head’s own attachment state. Show the confirmed tightening or release once. | Work.Retainer, Work.Guide |
| Remove or refit original assembly | Service | Write | Gap | NET-008 | Track the original assembly versus an empty slot. Preserve any paid replacement on a later retry. | Work.Remove, Work.Refit |
| Fit or reseat replacement | Service | Write | Gap | NET-008 | Validate stock, charge once, update fit and wear for this head only. Show a partially seated part through reconnect. | Work.Fit, Work.Seat |
| Imperfect fit or tool slip | Service | Auto | Gap | NET-008 | Persist the outcome of the original gesture and the recovery offer. Observers must never sample another outcome. | Work.FitProud, Work.Slip |
| Module drawer and switch | Service | Write | Gap | NET-008 | Bind actions to the selected module and current rack state. Recompute available output from the real modules. | Work.Drawer, Work.ModuleSwitch |
| Replace module | Service | Write | Gap | NET-008 | Check module, parts, price and job. Update module condition, cart stock, cost and capacity once. | Work.ReplaceModule |
| Move filter | Service | Write | Gap | NET-008 | Persist the current filter position in the job. | Work.Filter |
| Clean filter | Service | Write | Gap | NET-008 | Apply the selected cleaning interaction to filter condition. Distinguish the completed action from local drag frames. | Work.KnockFilter, Work.CleanFilter |
| Replace filter | Service | Write | Gap | NET-008 | Validate stock and price. Update the filter and charge the approved part once. | Work.ReplaceFilter |
| Risk decision or acknowledgement | Service | Write | Gap | NET-008 | Mirror the fictional game’s warning, choice and consequence. An old warning cannot authorize a different work step. | Work.ContinueLive, Work.Back |
| Service incident outcomes | Service | Auto | Gap | NET-008 | Resolve the in-game outcome once and preserve it, including penalties, recovery or end state. Never reroll on reconnect. | Risk.Trip, Risk.Damage, Risk.Injury, Risk.Fatal |
| Startup and load tests | Service | Write | Gap | NET-008 | Run each available test once. Persist pass or failure and include test load in site energy accounting. | Work.Startup, Work.LoadTest |
| Reopen bay | Service | Write | Gap | NET-008 | Check completion and all outstanding holds. Settle work, publish a receipt and restore availability as permitted. | Work.HandBack |
| Cancel job | Service | Write | Gap | NET-008 | Honor the existing cancellation rules. A closed view alone cannot cancel work or undo parts. | Work.Cancel |

## Leaving, pausing and recovery

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Pause or resume the service view | Service | Local | Gap | NET-008 | Escape or P opens the job menu. Solo can suspend local time. In a network only the local view changes, and continued work must be reconciled on return. | Garage.Pause, Garage.Resume |
| Leave or return to station | Service | Local | Gap | NET-008 | Distinguish closing a brief, leaving a held job and viewing a receipt. Ask before any operation that changes the job. | Garage.Leave, Garage.Exit |
| Save unfinished work | Service | Write | Gap | NET-008 | Keep quoted parts, worker, circuit, reservations and remaining work in a recoverable hold. A reconnect must find that same job. | Garage.Hold |
| Guided exit or resume repair | Service | Local | Gap | NET-008 | Guide the player to the next available exit action. Only an accepted action changes the job. | Garage.Pack, Pack.Repair, Pack.Guided, Pack.Leaving |
| Pack up and leave | Service | Write | Gap | NET-008 | Use the game’s exit state machine and settle once. Show any remaining obligation to a new controller. | Garage.PackAndLeave |
| Retry from morning | Campaign | Solo | Solo | Solo | Solo restores the morning save. A browser cannot roll a shared network back for other viewers. | Garage.Retry |
| Company menu or retry practice | Campaign | Solo | Solo | Solo | Solo leaves the incident or restarts the practice lot. A connected return to the host must preserve the company. | Garage.Menu |

## Service displays

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Station and lot readings during work | Service | Read | Gap | NET-008 | Show the affected station, lot, load, output and in-game voltage while the rest of the network continues. | Repair.Station, Repair.Lot, Repair.Load, Repair.Output, Repair.Voltage |
| Breaker selection and affected sessions | Service | Read | Gap | NET-008 | Show whether the selected circuit powers the work bay. Update the number of sessions at risk as chargers start and stop. Keep the current selection and any press in progress. | Repair.CircuitPreview, Repair.Impact |
| Payments and available cash | Service | Read | Gap | NET-008 | Refresh from the company ledger as visits settle and parts are consumed. Keep other sites' receipts separate from the current task. | Repair.Payments, Repair.Cash |
| Exit checks and resume | Service | Read | Gap | NET-008 | Show remaining activity, cabinet state, supply, barriers and the correct resume prompt from the same job. | Repair.ExitActivity, Repair.ExitCabinet, Repair.ExitSupply, Repair.ExitBarriers, Repair.Resume |
| Garage practice | Campaign | Solo | Solo | Solo | The garage=1 practice route opens a temporary First Street company. Its practice shortcuts serve local rehearsal. | [Fn.rehearse](../../v2/live/garage/practice.rs) |
