# Notifications, shortcuts and achievements

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

The game already has a [priority queue and history](../../src/ui/toast/feed.rs), [card layout](../../src/ui/toast/view.rs) and [collection](../../v2/live/records/awards.rs). Keep them. A fault in a snapshot is a continuing condition. The start of that fault is one event. A tab joining during the fault should see the condition, without treating the join as a new outage.

## Reading and responding

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Bell and unread count | Notices | Read | Partial | Open the game’s recent history. It keeps the newest 48 records with day, time, station, type, title, detail and unread state. Connected frames with transitions feed faults into this log. A complete shared company history and backfill on join are still missing. | Records.Notifications, [Ui.NoticeHistory](../../src/ui/toast/feed.rs) |
| Show or defer cards | Notices | Local | View | Show one operational card and one achievement when space permits. On compact screens show the highest priority item. Respect day, site, modal, preferences and visible time. | [Fn.present_notices](../../src/ui/toast/feed.rs), [Ui.ToastContainer](../../src/ui/toast.rs) |
| Card timing | Notices | Local | View | Use displayed seconds. Badge 5.5, confirmation and protection 4, save, fire, demand and tips 10, other kinds 8. Hover holds a visible action. Hidden cards should not expire from wall time alone. | [Ui.ToastNotification](../../src/ui/toast.rs), [Fn.mount_notices](../../src/ui/toast/view.rs) |
| Dismiss a card | Notices | Local | View | Remove the local card and mark it read. Do not repair the incident, dismiss a colleague’s card or erase shared history. | Toast.Dismiss |
| Open an earned badge | Awards | Local | View | Navigate to the associated badge, including from history. Never award it again on inspection. | Toast.Collection |
| Activate a shortcut | Notices | Local | Partial | Resolve the current target before opening the destination. A mutating shortcut below must pass through its target’s write guard. | Toast.Do, [Fn.handle_toast_clicks](../../src/ui/toast/feed.rs), [Fn.hover_controls](../../src/ui/toast/view.rs) |
| Inspect the affected charger | Incident | Local | Partial | Reuse the fault-row path and current cabinet. Convert the event’s stable site and equipment identity into a fresh local selection. | Link.Inspect |
| View the recommended upgrade | Upgrades | Local | View | Open the correct offer for this site. A newly owned upgrade should lead to the setting. Never purchase on navigation. | [Ui.UpgradeHint](../../src/ui/toast.rs) |
| Mute station tips | Preferences | Local | View | Suppress tips for this player. Keep urgent alerts and other tabs independent. | Link.MuteTips |
| Review power controls | Notices | Local | View | In a shared game both roles can open Power controls from a power alert for the current station and day. Cancel any placement draft and keep the panel open on a repeat click. | [Ui.ReviewPower](../../src/ui/toast.rs) |
| Reduce charging power | Power | Write | Partial | Solo can reduce density to 80% for demand or 50% for overload after checking unlocks, overrides and current target. Connected alerts offer Review power controls for the same site and day. Only an explicit action there can request a shared change. | Link.Limit |
| Enable grid export | Power | Write | Partial | Solo checks the active grid event and power management before applying Max Export and storage Grid Export together. Connected alerts open Power controls. Shared grid events and a combined export action still need support. | Link.Sell |

## All notification families, highest priority first

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Transformer fire | Notices | Auto | Gap | Show the affected site and failure. Retain the underlying equipment damage even after the card expires. | Notice.Fire, [Fn.spawn_fire_started_toast](../../src/ui/fire_toasts.rs) |
| Transformer overload | Notices | Auto | Gap | Warn on the actual threshold transition. Offer a permitted reduction or link to the upgrade. Avoid one card per hot frame. | Notice.Overload, [Fn.spawn_overload_warning_toast](../../src/ui/fire_toasts.rs) |
| Security breach | Notices | Auto | Gap | Report the attack, target and temporary impact. Offer inspect or the appropriate protection upgrade when applicable. | Notice.Attack, [Fn.spawn_hacker_attack_toast](../../src/ui/fire_toasts.rs) |
| Company save problem | Notices | Auto | Partial | Solo surfaces local save errors. The host must distinguish confirmed durability, failure and retry. A browser observation is not a successful save. | Notice.Save |
| New service fault | Notices | Auto | Partial | Process ordered detection and reported recovery events once, even when both fall between observations. An automatically resolved fault before detection has no player card. On join show the current condition without replaying notices. Shared cards still need grouping and a stable Inspect link. | Notice.Fault, [Fn.spawn_fault_toasts](../../src/ui/toast.rs), [Fn.post_notices](../../src/network.rs) |
| Failed repair | Notices | Auto | Gap | Link the failure to the same incident, attempt and next service option. Do not post a second failure on retry delivery. | [Fn.spawn_repair_failed_toasts](../../src/ui/toast.rs) |
| Demand charge warning | Notices | Auto | Gap | Use the actual demand window, rate, amount and site. Offer reduction when allowed or direct to power management. | Notice.Demand, [Fn.spawn_demand_burden_toast](../../src/ui/demand_toasts.rs) |
| Confirmed change | Notices | Auto | Gap | Confirm a solo shortcut only after a change. Connected power cards never report a local success. Show a shared result once the requested operation takes effect. | Notice.Confirmed |
| Fleet contract ended | Notices | Auto | Gap | Show the affected contract and cause. Reflect the same result in fleet progress, revenue and penalties. | Notice.Contract, [Fn.spawn_fleet_terminated_toasts](../../src/ui/toast.rs) |
| Grid event | Notices | Auto | Gap | Replace the prior active card. Include site, event, expiry and import and export multipliers. Tie the shortcut to this occurrence. | Notice.Grid, [Fn.spawn_grid_event_toast](../../src/ui/toast.rs) |
| Achievement earned | Notices | Auto | Partial | The company stores unlock state. Emit the transition once, with a way to open the same badge. No repeat celebration on resync. | Notice.Badge, [Fn.spawn_achievement_toasts](../../src/ui/toast.rs) |
| Local news | Notices | Auto | Gap | Mirror the scenario effect once. Existing cases include monsoon flooding, brownout, competing battery swaps and demand surge. | Notice.Scenario |
| Threat blocked | Notices | Auto | Gap | Show defense outcome and scope. Reuse the recorded result instead of resampling the attack on each client. | Notice.Protected, [Fn.spawn_hacker_detected_toast](../../src/ui/fire_toasts.rs) |
| Station tip | Notices | Auto | Partial | Show one eligible, unseen tip at a time, with a relevant link. Eligibility needs station and action history. Mute and presentation are local. | Notice.Tip, [Fn.spawn_tip_toast](../../src/ui/toast.rs) |

## Context behind grid and advice cards

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Record demand or heat emergency | Power | Auto | Gap | Use the actual site event and tariff interval. Update rates, output and bill together. | Grid.RecordDemand, Grid.HeatEmergency |
| Generator trip or plant outage | Power | Auto | Gap | Publish the temporary price changes, affected period and any export opportunity. | Grid.GeneratorTrip, Grid.UnexpectedPlantOutage |
| Transmission constraint or grid congestion | Power | Auto | Gap | Identify the event, start and end. Restore active state, not an old action button. | Grid.TransmissionConstraint, Grid.GridCongestion |
| Renewable shortfall | Power | Auto | Gap | Apply matching import and export multipliers until the event ends. | Grid.RenewableShortfall |
| Brownout | Power | Auto | Gap | Show the 40% capacity reduction and resulting limits. Distinguish reduced supply from a player-imposed ceiling. | Grid.Brownout |
| Maintenance advice | Notices | Auto | Gap | At least two faults and maintenance at most $10 per hour. Offer context for the Running costs panel. | Tip.Reliability |
| Detection advice | Notices | Auto | Gap | Multiple manual reboots and faults with no monitoring. Link to Detect. | Tip.OmDetect |
| Dispatch advice | Notices | Auto | Gap | Repeated manual dispatches with the prerequisite tier. Link to Optimize. | Tip.OmOptimize |
| Warranty advice | Notices | Auto | Gap | Repair costs over $2,000 with no coverage. Point to the plan and premium. | Tip.Warranty |
| Price advice | Notices | Auto | Gap | Charging revenue below energy cost when that cost exceeds $10. Show the same report inputs as the Pricing panel. | Tip.PriceLow |
| Traffic advice | Notices | Auto | Gap | Low sessions after the early hours, adequate reputation and no active boost. Respect the game’s suppression for preview shifts. | Tip.DemandBoost |

## Achievement collection

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Open collection and reputation | Awards | Read | Partial | Read company reputation, unlocked count, locked goals, tiers and progress. A default counter must not imply an unearned award. | Deck.Rating, Gauge.Rating, [Ui.AchievementBadgeButton](../../src/ui/hud.rs), Sheet.Badges, Records.Collection, [Fn.handle_achievement_badge_click](../../src/ui/hud.rs) |
| Inspect or close a badge | Awards | Local | View | Open a specific badge, see its requirement and progress and return. No gameplay mutation. | Records.Badge, [Ui.AchievementCloseButton](../../src/ui/achievement_modal.rs), Tier.Bronze, Tier.Silver, Tier.Gold, Progress.Count, Progress.Goal, [Fn.handle_achievement_close_button](../../src/ui/achievement_modal.rs), [Fn.handle_achievement_escape_key](../../src/ui/achievement_modal.rs), [Fn.highlight](../../v2/live/records/awards.rs), [Fn.navigate](../../v2/live/records/awards.rs) |
| Plug & Play | Awards | Auto | Routed | First completed charging session. Count a completed receipt exactly once. | Award.PlugAndPlay |
| Lemonade Stand | Awards | Auto | Partial | Gross revenue reaches $100. Include all revenue sources in the same ledger. | Award.LemonadeStand |
| Dinosaur Tears | Awards | Auto | Partial | Reputation reaches 10 or below. Requires the full set of reputation losses and recoveries. | Award.DinosaurTears |
| The Golden Bean | Awards | Auto | Routed | Open the first amenity. Verify the placement and saved achievement after rejoining. | Award.TheGoldenBean |
| Power Baron | Awards | Auto | Gap | Own every station type at once. Four fixtures currently represent only two archetypes. | Award.PowerBaron |
| 1.21 Gigawatts! | Awards | Auto | Routed | Deliver 1,000 kWh across the company. Metered vehicle energy, not a power reading, drives the goal. | Award.OnePointTwentyOneGigawatts |
| Mad Scientist | Awards | Auto | Routed | Install Optimize O&M at a station. Evaluate on the confirmed upgrade. | Award.MadScientist |
| Fleet Perfection | Awards | Auto | Gap | Complete 50 fleet charges without a charger fault. Carry the streak through restore. | Award.FleetPerfection |
| Oops… Too Many Plugs | Awards | Auto | Gap | Record demand beyond the site grid limit. The company needs the same overload trigger as solo. | Award.OopsTooManyPlugs |
| Hamster Wheel Tech | Awards | Auto | Gap | Complete a day charging without grid power. Evaluate once at the correct day close. | Award.HamsterWheelTech |

## Development controls

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Debug threat, Shift+H | Internal | Internal | Internal | The debug system requests a simulated hacker. Never expose it as an ordinary connected hero command. | [Fn.debug_spawn_hacker](../../src/systems/hacker.rs) |

## Changes between displayed frames

Use the [ordered transitions](../NETWORK_INTERFACE.md) for events that can begin and end between pictures. A snapshot is the current state. The short-lived alert, station reading and financial entry are separate consequences. Only detected service incidents currently feed the connected card queue. Other rows describe the existing observation path and the missing event presentation. Most events should update an existing surface quietly.

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Cabinet added or removed | Cabinet | Read | Partial | Reconcile the lot from the new installation. Drop obsolete selections and cancel interactions for the removed charger. The activity log has no general equipment history. | Event.ChargerInstalled, Event.ChargerRemoved |
| Operating state changed | Cabinet | Read | Partial | Refresh Operations and the inspector. A state change alone never settles a visit. Only the latest state is visible between snapshots today. | Event.ChargerStatusChanged |
| Vehicle fitted or disconnected | Attempt | Read | Partial | Match the visit and fitted head. Clear the matching controls on removal. A short connection between snapshots is absent from the inspector. | Event.VehicleConnected, Event.VehicleDisconnected |
| Admission requested or resolved | Attempt | Read | Partial | Offer a decision only while the same contact awaits it. Close both offers on denial or approval. A decision log is still missing. | Event.AuthorizationRequested, Event.AuthorizationDecided |
| Sale started | Attempt | Read | Partial | Bind the session to the fitted attempt and opening meter. The game reads the current visit. Show the opening register when an audit is required. | Event.ChargingStarted |
| Power suspended or resumed | Attempt | Read | Partial | Keep the visit, session and meter across a suspension. The inspector has a current state but lacks the full interruption history. | Event.ChargingSuspended, Event.ChargingResumed |
| Meter advanced | Attempt | Read | Partial | Update the physical register and the sale’s own energy without generating a card per sample. Use the cumulative readings to recover between frames. | Event.MeterUpdated |
| Sale stopped | Attempt | Read | Partial | Match the final reading, interruption flag and revenue with one receipt. Never create a transaction in response to a repeated final frame. A per-session timeline is still missing. | Event.ChargingStopped |
| Fault begins before discovery | Incident | Auto | Routed | Keep the physical event separate from the operator alert. An immediate automatic repair may precede detection. | Event.FaultRaised |
| Fault detected and reported recovery | Notices | Auto | Routed | Post the detected fault once and a recovery only if it was reported. Keep the correct site even when another tab is elsewhere. | Event.FaultDetected, Event.FaultCleared |
| Outlet or site ceiling changed | Power | Read | Partial | Refresh the matching policy and subsequent measured delivery. An outlet limit and a site import constraint can both be active. The HUD does not expose every expiry. | Event.LimitChanged, Event.ImportLimitChanged |
| Availability or reset changed | Cabinet | Read | Partial | Reconcile equipment state and the incident separately. A reset command does not imply that a fault has cleared. | Event.AvailabilityChanged, Event.ChargerReset |
| Reservation begins | Cabinet | Read | Partial | Show Reserved on the correct charger. A booking detail page for this host operation is absent. | Event.ReservationCreated |
| Reservation ends | Cabinet | Read | Partial | Distinguish cancelled, expired and used. Only release a matching hold. The HUD reflects current availability and lacks the historical reason. | Event.ReservationEnded, Hold.Cancelled, Hold.Expired, Hold.Used |
| Site tariff changed | Pricing | Read | Partial | Repaint open price panels. Confirm the applicable rate on a later metered interval. No general change history is exposed yet. | Event.TariffChanged |
