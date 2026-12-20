# Reports, business decisions and progression

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

The live [reports](../../v2/live/dashboard.rs), [records](../../v2/live/records.rs) and [day summary](../../v2/live/summary.rs) read data at different scopes. A selected site’s power reading, company cash and a closed reporting day are distinct. Do not synthesize missing facts from a fresh local company or the visible cabinets alone.

## Manage → Reports

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Open Reports → Overview | View | Local | View | Required | Use Manage → Reports, then Overview or Grid & tariffs. Keep the selected report local. Opening it never advances the simulation. | Drawer.Stats, Tab.StatsSummary |
| Today’s activity | Reports | Read | Routed | Required | Show income, completed sessions and unserved departures for the company reporting day. Count a missed exit once, including a station outside the viewer’s subscription. | Stats.Day, Stats.Income, Stats.Visits, Stats.Missed |
| Delivered energy and estimated uptime | Reports | Read | Routed | Required | Read the viewed station’s daily delivery from its utility meter. The uptime estimate uses that station’s installed upgrades. | Stats.Energy, Stats.Uptime |
| Company totals | Reports | Read | Routed | Required | Show the host’s company-wide station count, completed visits, net income and cash even when the viewer subscribes to one property. | Stats.Stations, Stats.Completed, Stats.Revenue, Stats.Cash |
| Latest result and seven-day history | Reports | Read | Routed | Required | Use the last seven closed reporting records, keeping loss signs. A fresh or returning player sees the same completed days regardless of poll frequency. | Stats.Latest, Stats.Tick |
| Open leaderboard | Reports | Read | Gap | NET-008 | Inspect ranking, player identity and scores. Connected reports hide the solo leaderboard. Joining a company disables opening, fetching and submitting a ranking. A host can supply an authorized ranking. | Deck.Leaders, Sheet.Leaders, [Ui.LeaderboardButton](../../src/ui/top_nav.rs), [Fn.handle_leaderboard_button_click](../../src/ui/top_nav.rs) |
| Close rankings | Reports | Local | View | NET-008 | Close the sheet without submitting a score or reloading a company. | [Ui.LeaderboardCloseButton](../../src/ui/leaderboard_modal.rs), [Fn.handle_leaderboard_close_button](../../src/ui/leaderboard_modal.rs) |
| External rankings and submission | Reports | Host | Host | Required | The external leaderboard is available to solo players. Connected Reports omit the action and the connected listener never submits a company result. | [Fn.fetch_leaderboard_on_modal_open](../../src/ui/leaderboard_systems.rs), [Fn.poll_score_submit_tasks](../../src/ui/leaderboard_systems.rs) |

## Ledger and records

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Open the ledger, L | Reports | Read | Routed | Required | Click the cash balance or press L. Use the company ledger after confirmed sales, purchases and service charges across all stations. | Deck.Cash, Gauge.Cash, Sheet.Ledger, [Ui.LedgerButton](../../src/ui/top_nav.rs), [Fn.handle_ledger_button_click](../../src/ui/top_nav.rs), [Fn.handle_ledger_keyboard](../../src/ui/ledger_modal.rs) |
| Change ledger tab | Reports | Local | View | Required | Switch between Journal and Balances. Preserve independent navigation per tab. | Page.Tab, [Ui.LedgerTabButton](../../src/ui/ledger_modal.rs), [Fn.handle_ledger_tab_buttons](../../src/ui/ledger_modal.rs) |
| Read journal | Reports | Read | Routed | Required | Display dated entries, accounts, transaction text, debits, credits and running cash to the cent. Every charge and expense must have an origin. | Journal.Journal, [Fn.journal](../../v2/live/records/ledger.rs) |
| Earlier or later entries | Reports | Local | View | Required | Page through records while preserving the inspected period across incoming updates. | Page.Older, Page.Newer, [Fn.hover](../../v2/live/records.rs), [Fn.render](../../v2/live/records.rs) |
| Read balances | Reports | Read | Routed | Required | Compare accounts, totals and available cash. Transactions must balance across all sites and after restore. | Journal.Balances, [Fn.balances](../../v2/live/records/ledger.rs) |
| Dismiss a records sheet | View | Local | View | Required | Exit by close or Escape. Dismissing the sheet must not also open pause or change time. | Page.Close, [Ui.LedgerCloseButton](../../src/ui/ledger_modal.rs), [Fn.handle_ledger_close_button](../../src/ui/ledger_modal.rs), [Fn.keys](../../v2/live/records.rs) |
| Opening balance, cash and equipment | Reports | Read | Routed | Required | Reconcile starting funds and equipment with debits, resale credits and remaining cash for this company. A host and a saved solo fixture may start with different balances. | Account.Cash, Account.Opening, Account.Equipment |
| Charging receipts | Reports | Read | Routed | Required | Reconcile meter, attempt, price, interrupted payments, completed sessions and the cash ledger. No second receipt on reconnect. | Account.Charging |
| Ad and carbon income | Reports | Read | Routed | Required | Post eligible ad income at sale. Credit the energy delivered during each UTC day at that day’s carbon rate, including the portion of a session still open at midnight. | Account.Ads, Account.CarbonCredits |
| Energy and utility | Reports | Read | Routed | Required | Keep solar and storage credits separate from imports and demand charges. The site closes its utility meter locally. The company closes reporting days in UTC. | Account.SolarExport, Account.BatteryExport, Account.Energy, Account.DemandCharge |
| Service expenses | Reports | Read | Routed | Required | Separate parts, actual labor and any booked theft losses. Pay once for completed work even when a receipt is retried or service changes hands. | Account.RepairParts, Account.RepairLabor, Account.CableTheft |
| Recurring operations | Reports | Read | Routed | Required | Accrue maintenance and installed services with elapsed simulated time. Post once to the correct period. | Account.Maintenance, Account.Amenity |
| Warranty premiums and recoveries | Reports | Read | Routed | Required | Show recurring premiums and recovered costs separately. Use the plan in force when the host accepted the quote. | Account.Warranty, Account.WarrantyRecovery |
| Refunds and penalties | Reports | Read | Routed | Required | Show posted refunds and penalties on their own lines with the journal’s original description and amount. Player campaign decisions remain in NET-008. | Account.Refunds, Account.Penalties |
| Rent and upgrades | Reports | Read | Routed | Required | Report recorded rent and upgrade purchases separately and include them in company totals. Adding a new lease is tracked in NET-008. | Account.Rent, Account.Upgrades |
| Commercial fleet accounts | Reports | Read | Routed | Required | Read retainers, misses and termination fines separately from charging and idle fees. Settle the host’s contracts at UTC day close. Player offers are tracked in NET-008. | Account.FleetContract, Account.FleetPenalty |

## Service opportunities, regulars and fleets

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Expand or collapse the briefing | View | Local | Gap | NET-008 | Review today’s work, deadlines and reservations. The connected launch currently skips the normal briefing. | Brief.Toggle, Classic.Toggle, [Fn.respond](../../v2/live/welcome/briefing.rs) |
| Preview a customer booking | Returns | Read | Gap | NET-008 | Show group, vehicle count, requested energy, deadline, capacity and reward. The offer stays with its property. | Return.Booking |
| Take a booking or job | Returns | Write | Gap | NET-008 | Accept only the current invitation before its window closes. Preserve the commitment for all tabs and schedule it once. | Brief.Accept, Classic.Accept |
| Skip today | Returns | Write | Gap | NET-008 | Decline this visit only. Preserve the earned relationship and other bookings. | Brief.Skip, Classic.Skip |
| Show a recovery target | Returns | Local | Gap | NET-008 | Locate the affected cabinet or empty pad after a fault or removal. Focus does not pay for a repair or replacement. | Return.Restore, [Ui.RecoveryFocus](../../src/returns.rs) |
| Reopen or first full charge goal | Returns | Auto | Gap | NET-008 | Evaluate the actual usable bay or completed request. Show result, shortfall, future invitation or earned stand. | Return.Reopen, Return.Welcome |
| Night Owl Cabs | Returns | Auto | Gap | NET-008 | Sedans seeking 28 kWh each. Match car bays and preserve progress at the correct station. | Regular.Cabs |
| Lotus Couriers | Returns | Auto | Gap | NET-008 | Scooters seeking 4 kWh each. Respect compatible equipment and the cutoff. | Regular.Couriers |
| Sunrise Utilities | Returns | Auto | Gap | NET-008 | Pickups seeking 36 kWh each. Check commercial fleet commitments before offering capacity. | Regular.Crew |
| North Shore Campers | Returns | Auto | Gap | NET-008 | Camper vans seeking 32 kWh each. Use compatible road bays. | Regular.Campers |
| Harbour Water Taxi | Returns | Auto | Gap | NET-008 | Speedboats seeking 40 kWh each. Use the appropriate marina slips. | Regular.Launches |
| Pit Six Aggregates | Returns | Auto | Gap | NET-008 | Wheel loaders seeking 86 kWh each. Preserve heavy-vehicle compatibility. | Regular.Quarry |
| Frostpeak Ski Patrol | Returns | Auto | Gap | NET-008 | Snowmobiles seeking 12 kWh each. Preserve resort-specific conditions. | Regular.Patrol |
| Review commercial terms | Fleet | Read | Gap | NET-008 | Show operator, vehicle types, number, arrival windows, equipment fit, negotiated rate, daily payment, misses and termination rules. | [Ui.FleetContractManager](../../src/resources/fleet.rs), [Fn.spawn_fleet_offer_banner](../../src/systems/fleet.rs), [Fn.fleet_offer_interaction_system](../../src/systems/fleet.rs), [Fn.hover](../../v2/live/contracts.rs) |
| Accept fleet offer | Fleet | Write | Gap | NET-008 | Lock the same available contract once. Install its schedule and obligations with the shared company. Separate it from a returning retail group. | [Ui.FleetOfferAcceptButton](../../src/resources/fleet.rs) |
| Decline fleet offer | Fleet | Write | Gap | NET-008 | Suppress the offered contract for the day and preserve other contracts. Revalidate the current offer at commit. | [Ui.FleetOfferDeclineButton](../../src/resources/fleet.rs) |
| Track fleet performance | Fleet | Read | Partial | NET-008 | Identify vehicles, service success, missed visits, penalties and remaining obligations. The host has fleet bookings but the full campaign view is missing. | [Ui.FleetVehicle](../../src/resources/fleet.rs), [Ui.FleetOverlay](../../src/resources/fleet.rs) |
| Watch a stuck customer | Attempt | Read | Routed | Required | Watch follows the trapped visit in this tab only. Both roles see release progress. Loading the vehicle model must preserve the selected driver. | Help.Watch, [Fn.respond](../../v2/live/welcome/assistance.rs) |
| Call a technician for a jam | Incident | Write | Routed | Required | The controller dispatches for the same charger and incident as the inspector. A hero already helping or a prior booking blocks the request. Settle one invoice. | Help.Dispatch |

## Closing reports and progression

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Switch report or expand KPIs | Reports | Local | Gap | NET-008 | Review the closed period. In connected mode use the same report without blocking any active station or auto-pausing the company. | Close.Tab, [Ui.KpiToggleButton](../../src/states/mod.rs), [Fn.controls](../../v2/live/summary.rs), [Fn.kpi_toggle_system](../../src/states/day_end/interactions.rs) |
| Day overview | Reports | Read | Gap | NET-008 | Show totals, change from the previous day, operator advice, objectives, return visit, save status and applicable challenge score. | Review.Overview |
| Day finances | Reports | Read | Gap | NET-008 | Break down revenue, operating and fixed costs, operating and net profit, equipment purchases and refunds, margins, grid events and export credits. | Review.Finances, Expense.Energy, Expense.Operations, Expense.Fixed |
| Day operations | Reports | Read | Gap | NET-008 | Report service, failures, dispatches, outages, cable work, destroyed transformers, reputation sources and the energy balance including losses, tests and unbilled delivery. | Review.Operations |
| Day fleet results | Reports | Read | Gap | NET-008 | Show obligations, active or terminated status, vehicles charged, missed, remaining breaches, retainers, penalties and payout. | Review.Fleet |
| Continue after close | Clock | Solo | Solo | Solo | Solo starts the next build period. A connected dismissal is local. Only the authoritative clock closes each day and opens the next. | Close.Continue, [Ui.DayEndContinueButton](../../src/states/mod.rs), [Fn.day_end_system](../../src/states/day_end/interactions.rs) |
| Try again after game over | Campaign | Solo | Solo | Solo | Solo restarts after a terminal outcome. A shared restart or new run requires explicit host policy and must never follow from closing a report. | End.PlayAgain, [Fn.game_over_system](../../src/states/game_over.rs) |
| Return after game over | Session | Local | Gap | NET-008 | Leaving a shared company affects this session. Other viewers keep the same company state and recorded outcome. | End.MainMenu |

## Company outcomes

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Session reputation | Reports | Auto | Partial | NET-008 | Record +2 for a successful charging session, and the game's variable penalty for an angry departure. Report a single cause for each delta. | Reputation.ChargingSession, Reputation.AngryDriver |
| Service reputation | Reports | Auto | Gap | NET-008 | The game defines −4 for an in-session fault, −5 for an escalated ticket and +1 for a repair. Attribute each source once at the time it occurs. | Reputation.ChargerFault, Reputation.TicketEscalation, Reputation.Repair |
| Contract reputation | Reports | Auto | Gap | NET-008 | Apply the player contract’s breach penalty and update the closing breakdown. | Reputation.FleetBreach |
| Fire reputation | Reports | Auto | Routed | Required | Charge $5,000 and apply −10 reputation once per transformer fire, including across a restore. | Reputation.TransformerFire |
| Company result | Campaign | Read | Partial | NET-008 | The model supports ongoing, won, out of cash, low reputation and timeout. A result screen does not prove the game actively evaluates every ending. Use the authoritative result. | Result.InProgress, Result.Won, Result.LostBankruptcy, Result.LostReputation, Result.LostTimeout |
| Legacy overlay reset | Campaign | Solo | Solo | Solo | Classic Try Again resets game state and clock. This legacy overlay is suppressed by the custom 3D summary. | [Ui.TryAgainButton](../../src/ui/overlay.rs), [Fn.handle_overlay_buttons](../../src/ui/overlay.rs) |
| Legacy sandbox continuation | Campaign | Solo | Solo | Solo | Classic Continue resumes after a terminal result in sandbox mode. Keep it separate from starting the next reporting day. | [Ui.ContinueButton](../../src/ui/overlay.rs) |
