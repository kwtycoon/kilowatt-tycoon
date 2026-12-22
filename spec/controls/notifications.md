# Notifications, shortcuts and achievements

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

The game already has a [priority queue and history](../../src/ui/toast/feed.rs), [card layout](../../src/ui/toast/view.rs) and [collection](../../v2/live/records/awards.rs). Keep them. A fault in a snapshot is a continuing condition. The start of that fault is one event. A tab joining during the fault should see the condition, without treating the join as a new outage.

## Reading and responding

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Bell and unread count | Notices | Read | Routed | Required | Backfill recent company activity in scope at join. Keep up to 48 entries, including local feedback. Reading, dismissing and counting unread records are per tab. | Records.Notifications, [Ui.NoticeHistory](../../src/ui/toast/feed.rs) |
| Show or defer cards | Notices | Local | View | Required | Show one operational card and one achievement when space permits. On compact screens show the highest priority item. Respect day, site, modal, preferences and visible time. | [Fn.present_notices](../../src/ui/toast/feed.rs), [Ui.ToastContainer](../../src/ui/toast.rs) |
| Card timing | Notices | Local | View | Required | Use displayed seconds. Badge 5.5, confirmation and protection 4, save, fire, demand and tips 10, other kinds 8. Hover holds a visible action. Hidden cards should not expire from wall time alone. | [Ui.ToastNotification](../../src/ui/toast.rs), [Fn.mount_notices](../../src/ui/toast/view.rs) |
| Dismiss a card | Notices | Local | View | Required | Remove the local card and mark it read. Do not repair the incident, dismiss a colleague’s card or erase shared history. | Toast.Dismiss |
| Open an earned badge | Awards | Local | View | NET-008 | Navigate to the associated badge, including from history. Never award it again on inspection. | Toast.Collection |
| Activate a shortcut | Notices | Local | View | Required | Resolve the current target again before opening its panel or requesting a change. | Toast.Do, Link.Station, [Fn.follow_notice](../../src/ui/sidebar/operations_panel/shared.rs), [Fn.handle_toast_clicks](../../src/ui/toast/feed.rs), [Fn.hover_controls](../../src/ui/toast/view.rs) |
| Inspect the affected charger | Incident | Local | View | Required | Resolve the cabinet ID and reported fault revision again after a refit. Discard the action when either changes. | Link.Inspect, StationLink.Fault |
| Review visit | Attempt | Read | View | Required | Inspect the waiting contact without automatically starting or refusing the visit. Both roles can inspect. | StationLink.Admission |
| View the recommended upgrade | Upgrades | Local | View | Required | Open the correct offer for this site. A newly owned upgrade should lead to the setting. Never purchase on navigation. | [Ui.UpgradeHint](../../src/ui/toast.rs) |
| Mute station tips | Preferences | Local | View | Required | Suppress tips for this player. Keep urgent alerts and other tabs independent. | Link.MuteTips |
| Review power controls or RF booster | Notices | Local | View | Required | Observers can open the current station’s Power or RF booster panel. Discard any placement draft. Opening the panel does not apply the recommendation or spend anything. | [Ui.ReviewPanel](../../src/ui/toast.rs), Link.Review |
| Reduce charging power | Power | Write | Routed | Required | Check the original alert, active site, unlock and override before reducing the target. Never raise a lower setting. | Link.Limit, Game.PowerOffer |
| Enable grid export | Power | Write | Routed | Required | Recheck that this occurrence is still active. Apply Max Export and storage Grid Export in one change. | Link.Sell |

## All notification families, highest priority first

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Transformer fire | Notices | Auto | Routed | Required | A fire supersedes the overheating alert at the affected site. The host trips power, dispatches suppression and retains the damage after the card expires. Remove and replace each failed bank to restore power. | Notice.Fire, [Fn.spawn_fire_started_toast](../../src/ui/fire_toasts.rs) |
| Transformer overload | Notices | Auto | Routed | Required | Warn on the actual threshold transition. Offer a permitted reduction or link to the upgrade. Avoid one card per hot frame. | Notice.Overload, [Fn.spawn_overload_warning_toast](../../src/ui/fire_toasts.rs) |
| Security breach | Notices | Auto | Gap | NET-010 | Report the attack, target and temporary impact. Offer inspect or the appropriate protection upgrade when applicable. | Notice.Attack, [Fn.spawn_hacker_attack_toast](../../src/ui/fire_toasts.rs) |
| Company save problem | Notices | Auto | Routed | Required | Solo surfaces local save errors. In connected play, show a failed save, retry and confirmed recovery once per host state change. Receiving a snapshot alone never confirms durability. | Notice.Save |
| New service fault | Notices | Auto | Routed | Required | Name the charger and the fault, never "offline". Say what happened to the car and offer the next step: restart, send the hero or a technician. Process ordered detection and reported recovery events once, even when both fall between observations. An automatically resolved fault before detection has no player card. On join show the current condition without replaying notices. A live shortcut opens only the original fault. | Notice.Fault, [Fn.spawn_fault_toasts](../../src/ui/toast.rs), [Fn.post_activity](../../src/network/notices.rs) |
| Failed repair | Notices | Auto | Routed | Required | Link the failure to the same incident, attempt and next service option. Do not post a second failure on retry delivery. | [Fn.spawn_repair_failed_toasts](../../src/ui/toast.rs) |
| Approve another visit | Incident | Write | Routed | Required | Show the labour cost of a second technician visit. Nothing is charged and no technician is sent until the player approves, including with O&M Optimize. | Link.Retry, [Ui.RetryButton](../../src/ui/toast.rs), [Fn.approve_retry_clicks](../../src/ui/toast.rs) |
| Site internet lost or restored | Notices | Auto | Routed | Required | A site outage stops new starts. Active sessions finish and the connection retries automatically. Show just the latest status per site. Keep both events in history and offer View RF booster while the site has no backup. Show individual Wi-Fi loss on the charger. | Notice.Network |
| Demand charge warning | Notices | Auto | Routed | Required | The company detects sustained demand burden. Offer a reduction where unlocked or explain the power upgrade. | Notice.Demand, [Fn.spawn_demand_burden_toast](../../src/ui/demand_toasts.rs) |
| Confirmed change | Notices | Auto | Routed | Required | Show success for an applied action. A pending command still awaits its physical result. | Notice.Confirmed |
| Shared activity | Notices | Read | Routed | Required | The company records a bounded history with a stable sequence. Repeated frames do not duplicate cards or resurrect dismissed ones. | Notice.Activity |
| Command rejected | Notices | Read | Routed | Required | Show the reason to the originating tab and keep a local history entry. Other players only receive the resulting company activity. | Notice.Command |
| Fleet contract ended | Notices | Auto | Routed | Required | Show the contract, breach count and fine from the company’s termination event. | Notice.Contract, [Fn.spawn_fleet_terminated_toasts](../../src/ui/toast.rs) |
| Grid event | Notices | Auto | Routed | Required | Show the affected station’s grid conditions and the available response. Expired events cannot authorize a change. | Notice.Grid, [Fn.spawn_grid_event_toast](../../src/ui/toast.rs) |
| Achievement earned | Notices | Auto | Routed | NET-008 | Show a newly earned badge once and open the same award from history. See the collection below for individual triggers. | Notice.Badge, [Fn.spawn_achievement_toasts](../../src/ui/toast.rs) |
| Threat blocked | Notices | Auto | Gap | NET-010 | Show defense outcome and scope. Reuse the recorded result instead of resampling the attack on each client. | Notice.Protected, [Fn.spawn_hacker_detected_toast](../../src/ui/fire_toasts.rs) |
| Station tip | Notices | Auto | Routed | Required | Show one eligible, unseen tip at a time, with a relevant link. Eligibility needs station and action history. Mute and presentation are local. | Notice.Tip, [Fn.spawn_tip_toast](../../src/ui/toast.rs) |

## Context behind grid and advice cards

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Record demand or heat emergency | Power | Auto | Routed | Required | Use the actual site event and tariff interval. Update rates, output and bill together. | Grid.RecordDemand, Grid.HeatEmergency |
| Generator trip or plant outage | Power | Auto | Routed | Required | Publish the temporary price changes, affected period and any export opportunity. | Grid.GeneratorTrip, Grid.UnexpectedPlantOutage |
| Transmission constraint or grid congestion | Power | Auto | Routed | Required | Identify the event, start and end. Restore active state, not an old action button. | Grid.TransmissionConstraint, Grid.GridCongestion |
| Renewable shortfall | Power | Auto | Routed | Required | Apply matching import and export multipliers until the event ends. | Grid.RenewableShortfall |
| Brownout | Power | Auto | Routed | Required | Show the 40% capacity reduction and resulting limits. Distinguish reduced supply from a player-imposed ceiling. | Grid.Brownout |
| Maintenance advice | Notices | Auto | Routed | Required | At least two faults and maintenance at most $10 per hour. Offer context for the Running costs panel. | Tip.Reliability |
| Detection advice | Notices | Auto | Routed | Required | Multiple manual reboots and faults with no monitoring. Link to Detect. | Tip.OmDetect |
| Dispatch advice | Notices | Auto | Routed | Required | Repeated manual dispatches with the prerequisite tier. Link to Optimize. | Tip.OmOptimize |
| Warranty advice | Notices | Auto | Routed | Required | Repair costs over $2,000 with no coverage. Point to the plan and premium. | Tip.Warranty |
| Price advice | Notices | Auto | Routed | Required | Charging revenue below energy cost when that cost exceeds $10. Show the same report inputs as the Pricing panel. | Tip.PriceLow |
| Traffic advice | Notices | Auto | Routed | Required | Low sessions after the early hours, adequate reputation and no active boost. Respect the game’s suppression for preview shifts. | Tip.DemandBoost |

## Achievement collection

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Open collection and reputation | Awards | Read | Partial | NET-008 | Read company reputation, unlocked count, locked goals, tiers and progress. A default counter must not imply an unearned award. | Deck.Rating, Gauge.Rating, [Ui.AchievementBadgeButton](../../src/ui/hud.rs), Sheet.Badges, Records.Collection, [Fn.handle_achievement_badge_click](../../src/ui/hud.rs) |
| Inspect or close a badge | Awards | Local | View | NET-008 | Open a specific badge, see its requirement and progress and return. No gameplay mutation. | Records.Badge, [Ui.AchievementCloseButton](../../src/ui/achievement_modal.rs), Tier.Bronze, Tier.Silver, Tier.Gold, Progress.Count, Progress.Goal, [Fn.handle_achievement_close_button](../../src/ui/achievement_modal.rs), [Fn.handle_achievement_escape_key](../../src/ui/achievement_modal.rs), [Fn.highlight](../../v2/live/records/awards.rs), [Fn.navigate](../../v2/live/records/awards.rs) |
| Plug & Play | Awards | Auto | Routed | NET-008 | First completed charging session. Count a completed receipt exactly once. | Award.PlugAndPlay |
| Lemonade Stand | Awards | Auto | Partial | NET-008 | Gross revenue reaches $100. Include all revenue sources in the same ledger. | Award.LemonadeStand |
| Dinosaur Tears | Awards | Auto | Partial | NET-008 | Reputation reaches 10 or below. Requires the full set of reputation losses and recoveries. | Award.DinosaurTears |
| The Golden Bean | Awards | Auto | Routed | NET-008 | Open the first amenity. Verify the placement and saved achievement after rejoining. | Award.TheGoldenBean |
| Power Baron | Awards | Auto | Gap | NET-008 | Own every station type at once. Four fixtures currently represent only two archetypes. | Award.PowerBaron |
| 1.21 Gigawatts! | Awards | Auto | Routed | NET-008 | Deliver 1,000 kWh across the company. Metered vehicle energy, not a power reading, drives the goal. | Award.OnePointTwentyOneGigawatts |
| Mad Scientist | Awards | Auto | Routed | NET-008 | Install Optimize O&M at a station. Evaluate on the confirmed upgrade. | Award.MadScientist |
| Fleet Perfection | Awards | Auto | Gap | NET-008 | Complete 50 fleet charges without a charger fault. Carry the streak through restore. | Award.FleetPerfection |
| Oops… Too Many Plugs | Awards | Auto | Gap | NET-008 | Record demand beyond the site grid limit. The company needs the same overload trigger as solo. | Award.OopsTooManyPlugs |
| Hamster Wheel Tech | Awards | Auto | Gap | NET-008 | Complete a day charging without grid power. Evaluate once at the correct day close. | Award.HamsterWheelTech |

## Development controls

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Debug threat, Shift+H | Internal | Internal | Internal | Required | The debug system requests a simulated hacker. Never expose it as an ordinary connected hero command. | [Fn.debug_spawn_hacker](../../src/systems/hacker.rs) |

## Changes between displayed frames

The [company](../../crates/kwt-company/src/company/activity.rs) records [ordered transitions](../NETWORK_INTERFACE.md) between frames. The [game](../../src/network/notices.rs) adds them to recent history and shows cards for events that need attention. Routine meter samples, repeated status changes and undiscovered faults stay out of the bell. The latest snapshot supplies current readings.

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Cabinet added or removed | Cabinet | Read | Routed | Required | Record installation and removal in recent activity. Reconcile the lot and drop stale selections when equipment changes. | Event.ChargerInstalled, Event.ChargerRemoved |
| Operating state changed | Cabinet | Read | Routed | Required | Refresh Operations and the inspector from the latest state. A status edge does not generate its own card or settle a visit. Session activity records the associated physical events. | Event.ChargerStatusChanged |
| Vehicle fitted or disconnected | Attempt | Read | Routed | Required | Record connection and release between frames. The inspector follows the current attempt. | Event.VehicleConnected, Event.VehicleDisconnected |
| Admission requested or resolved | Attempt | Read | Routed | Required | Read the decision in recent activity. Open the inspector only while the exact same attempt awaits authorization. | Event.AuthorizationRequested, Event.AuthorizationDecided |
| Sale started | Attempt | Read | Routed | Required | Record the opening register, exact session and fitted attempt in activity. Keep the current visit on the selected cabinet. | Event.ChargingStarted |
| Power suspended or resumed | Attempt | Read | Routed | Required | Record each suspension and resumption while keeping the same visit and meter. | Event.ChargingSuspended, Event.ChargingResumed |
| Meter advanced | Attempt | Read | Routed | Required | Update the physical register and the session’s energy from cumulative readings. Individual samples do not generate cards or journal postings. | Event.MeterUpdated |
| Sale stopped | Attempt | Read | Routed | Required | Show the final energy, cumulative register, interruption status and revenue for that session in activity. Repeated frames and late replies cannot create a second receipt. | Event.ChargingStopped |
| Fault begins before discovery | Incident | Auto | Routed | Required | Keep the physical event separate from the operator alert. An immediate automatic repair may precede detection. | Event.FaultRaised |
| Queued fault skipped | Incident | Auto | Routed | Required | Tell the host why a queued fault did not happen: the charger already had a fault, was removed, or had no charge to jam. Never an operator alert. | Event.FaultSkipped |
| Hardware reason begins or ends | Incident | Auto | Routed | Required | Give hosts and OCPP the reason a charger is out of order without a fault kind, and its end. Never an operator alert. | Event.HardwareChanged |
| Fault detected and reported recovery | Notices | Auto | Routed | Required | Post the detected fault once and a recovery only if it was reported. Keep the correct site even when another tab is elsewhere. | Event.FaultDetected, Event.FaultCleared |
| Outlet or site ceiling changed | Power | Read | Routed | Required | Show player and utility import deadlines separately. The inspector shows applied cabinet and session caps, remaining time, effective ceiling and measured delivery. Preserve the other sources when one expires. | Event.LimitChanged, Event.ImportLimitChanged |
| Breaker or supply changed | Cabinet | Read | Routed | Required | Show main and branch handle changes once, and distinguish controller restarts from operator withdrawal. Show a lost or restored link in Operations and the inspector only. A site outage reaches every cabinet at once. | Event.BreakerChanged, Event.ChargerPowerChanged, Event.ChargerLinkChanged |
| Availability or reset changed | Cabinet | Read | Routed | Required | Record availability changes and reboots. Only a reported recovery closes the incident. | Event.AvailabilityChanged, Event.ChargerReset |
| Reservation begins | Cabinet | Read | Routed | Required | Show Reserved in both inspectors and record the hold on the correct charger. Only the host can book a charger. | Event.ReservationCreated |
| Reservation ends | Cabinet | Read | Routed | Required | Distinguish cancelled, expired and used in recent activity. Only release a matching hold and keep its reason through a reload. | Event.ReservationEnded, Hold.Cancelled, Hold.Expired, Hold.Used |
| Site tariff changed | Pricing | Read | Routed | Required | Show the pricing mode in recent history and update open panels from the station. Apply the new price on the next metered interval. | Event.TariffChanged |
