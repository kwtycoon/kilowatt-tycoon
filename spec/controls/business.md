# Reports, business decisions and progression

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

The live [reports](../../v2/live/dashboard.rs), [records](../../v2/live/records.rs) and [day summary](../../v2/live/summary.rs) read data at different scopes. A selected site’s power reading, company cash and a closed reporting day are distinct. Do not synthesize missing facts from a fresh local company or the visible cabinets alone.

## Manage → Reports

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Open Reports → Overview | View | Local | View | Use Manage → Reports, then Overview or Grid & tariffs. Keep the selected report local. Opening it never advances the simulation. | Drawer.Stats, Tab.StatsSummary, Panel.Summary |
| Today’s activity | Reports | Read | Partial | Read reporting day, income, completed and failed visits. Company counts some settlements. Reconcile missed and frustrated drivers, including non-viewed stations. | Stats.Day, Stats.Income, Stats.Visits, Stats.Missed |
| Delivered energy and estimated uptime | Reports | Read | Partial | Read the selected station’s daily delivery and the upgrade-based uptime estimate. Keep an estimate distinct from measured availability. | Stats.Energy, Stats.Uptime |
| Company totals | Reports | Read | Partial | Show station count, completed visits, net income and available cash across the same visible company. A filtered list is not a company total. | Stats.Stations, Stats.Completed, Stats.Revenue, Stats.Cash |
| Latest result and seven-day history | Reports | Read | Partial | Preserve loss signs and daily boundaries. Backfill closed periods on join. Do not turn a sparse observation stream into a new daily series. | Stats.Latest, Stats.Tick |
| Open leaderboard | Reports | Read | Gap | Inspect ranking, player identity and scores. Solo fetch and submit systems are disabled in connected play. A host can supply an authorized ranking. | Deck.Leaders, Sheet.Leaders, [Ui.LeaderboardButton](../../src/ui/top_nav.rs), [Fn.handle_leaderboard_button_click](../../src/ui/top_nav.rs) |
| Close rankings | Reports | Local | View | Close the sheet without submitting a score or reloading a company. | [Ui.LeaderboardCloseButton](../../src/ui/leaderboard_modal.rs), [Fn.handle_leaderboard_close_button](../../src/ui/leaderboard_modal.rs) |
| External rankings and submission | Reports | Host | Host | Keep the existing experience where offered. The private service decides identity, eligibility and retries. A second tab never submits the same result. | [Fn.fetch_leaderboard_on_modal_open](../../src/ui/leaderboard_systems.rs), [Fn.poll_score_submit_tasks](../../src/ui/leaderboard_systems.rs) |

## Ledger and records

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Open the ledger, L | Reports | Read | Partial | Click the cash balance or press L. Use the shared ledger’s balance, including authorized purchases. Do not infer it from the current site. | Deck.Cash, Gauge.Cash, Sheet.Ledger, [Ui.LedgerButton](../../src/ui/top_nav.rs), [Fn.handle_ledger_button_click](../../src/ui/top_nav.rs), [Fn.handle_ledger_keyboard](../../src/ui/ledger_modal.rs) |
| Change ledger tab | Reports | Local | View | Switch between Journal and Balances. Preserve independent navigation per tab. | Page.Tab, [Ui.LedgerTabButton](../../src/ui/ledger_modal.rs), [Fn.handle_ledger_tab_buttons](../../src/ui/ledger_modal.rs) |
| Read journal | Reports | Read | Partial | Display dated entries, accounts, transaction text, debits, credits and running cash to the cent. Every charge and expense must have an origin. | Journal.Journal |
| Earlier or later entries | Reports | Local | View | Page through records while preserving the inspected period across incoming updates. | Page.Older, Page.Newer, [Fn.hover](../../v2/live/records.rs), [Fn.render](../../v2/live/records.rs) |
| Read balances | Reports | Read | Partial | Compare accounts, totals and available cash. Transactions must balance across all sites and after restore. | Journal.Balances |
| Dismiss a records sheet | View | Local | View | Exit by close or Escape. Dismissing the sheet must not also open pause or change time. | Page.Close, [Ui.LedgerCloseButton](../../src/ui/ledger_modal.rs), [Fn.handle_ledger_close_button](../../src/ui/ledger_modal.rs), [Fn.keys](../../v2/live/records.rs) |
| Opening balance, cash and equipment | Reports | Read | Partial | Reconcile site purchase basis, sales and starting funds. A server fixture’s opening balance differs from an Explore or saved lot. | Account.Cash, Account.Opening, Account.Equipment |
| Charging receipts | Reports | Read | Routed | Reconcile meter, attempt, price, interrupted payments, completed sessions and the cash ledger. No second receipt on reconnect. | Account.Charging |
| Ad and carbon income | Reports | Read | Gap | Account for the game’s eligible ad yield and credit activity. The physical network’s electricity receipts cannot supply these by themselves. | Account.Ads, Account.CarbonCredits |
| Energy and utility | Reports | Read | Partial | Keep solar and storage exports separate from import cost and demand charges. Reconcile each site’s local close before computing network totals. | Account.SolarExport, Account.BatteryExport, Account.Energy, Account.DemandCharge |
| Service expenses | Reports | Read | Partial | Separate parts, actual labor and stolen assemblies. Suppress duplicate costs across hero, dispatch and manual service routes. | Account.RepairParts, Account.RepairLabor, Account.CableTheft |
| Recurring operations | Reports | Read | Routed | Accrue maintenance and installed services with elapsed simulated time. Post once to the correct period. | Account.Maintenance, Account.Amenity |
| Warranty premiums and recoveries | Reports | Read | Partial | Keep recurring premium and covered claim separate. Coverage must come from the approved quote. | Account.Warranty, Account.WarrantyRecovery |
| Refunds and penalties | Reports | Read | Partial | Include actual game refunds and losses. Preserve the decision and source event that caused them. | Account.Refunds, Account.Penalties |
| Rent and upgrades | Reports | Read | Partial | Separate fixed costs from operating profit. Upgrade charges route to the company. New leases still need a connected action. | Account.Rent, Account.Upgrades |
| Commercial fleet accounts | Reports | Read | Partial | Read earned retainers and penalties separately from retail charging. The base Network supports contracts but the game offer lifecycle is missing. | Account.FleetContract, Account.FleetPenalty |

## Service opportunities, regulars and fleets

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Expand or collapse the briefing | View | Local | Gap | Review today’s work, deadlines and reservations. The connected launch currently skips the normal briefing. | Brief.Toggle, Classic.Toggle, [Fn.respond](../../v2/live/welcome/briefing.rs) |
| Preview a customer booking | Returns | Read | Gap | Show group, vehicle count, requested energy, deadline, capacity and reward. The offer stays with its property. | Return.Booking |
| Take a booking or job | Returns | Write | Gap | Accept only the current invitation before its window closes. Preserve the commitment for all tabs and schedule it once. | Brief.Accept, Classic.Accept |
| Skip today | Returns | Write | Gap | Decline this visit only. Preserve the earned relationship and other bookings. | Brief.Skip, Classic.Skip |
| Show a recovery target | Returns | Local | Gap | Locate the affected cabinet or empty pad after a fault or removal. Focus does not pay for a repair or replacement. | Return.Restore, [Ui.RecoveryFocus](../../src/returns.rs) |
| Reopen or first full charge goal | Returns | Auto | Gap | Evaluate the actual usable bay or completed request. Show result, shortfall, future invitation or earned stand. | Return.Reopen, Return.Welcome |
| Night Owl Cabs | Returns | Auto | Gap | Sedans seeking 28 kWh each. Match car bays and preserve progress at the correct station. | Regular.Cabs |
| Lotus Couriers | Returns | Auto | Gap | Scooters seeking 4 kWh each. Respect compatible equipment and the cutoff. | Regular.Couriers |
| Sunrise Utilities | Returns | Auto | Gap | Pickups seeking 36 kWh each. Check commercial fleet commitments before offering capacity. | Regular.Crew |
| North Shore Campers | Returns | Auto | Gap | Camper vans seeking 32 kWh each. Use compatible road bays. | Regular.Campers |
| Harbour Water Taxi | Returns | Auto | Gap | Speedboats seeking 40 kWh each. Use the appropriate marina slips. | Regular.Launches |
| Pit Six Aggregates | Returns | Auto | Gap | Wheel loaders seeking 86 kWh each. Preserve heavy-vehicle compatibility. | Regular.Quarry |
| Frostpeak Ski Patrol | Returns | Auto | Gap | Snowmobiles seeking 12 kWh each. Preserve resort-specific conditions. | Regular.Patrol |
| Review commercial terms | Fleet | Read | Gap | Show operator, vehicle types, number, arrival windows, equipment fit, negotiated rate, daily payment, misses and termination rules. | [Ui.FleetContractManager](../../src/resources/fleet.rs), [Fn.spawn_fleet_offer_banner](../../src/systems/fleet.rs), [Fn.fleet_offer_interaction_system](../../src/systems/fleet.rs), [Fn.hover](../../v2/live/contracts.rs) |
| Accept fleet offer | Fleet | Write | Gap | Lock the same available contract once. Install its schedule and obligations with the shared company. Separate it from a returning retail group. | [Ui.FleetOfferAcceptButton](../../src/resources/fleet.rs) |
| Decline fleet offer | Fleet | Write | Gap | Suppress the offered contract for the day and preserve other contracts. Revalidate the current offer at commit. | [Ui.FleetOfferDeclineButton](../../src/resources/fleet.rs) |
| Track fleet performance | Fleet | Read | Partial | Identify vehicles, service success, missed visits, penalties and remaining obligations. The host has fleet bookings but the full campaign view is missing. | [Ui.FleetVehicle](../../src/resources/fleet.rs), [Ui.FleetOverlay](../../src/resources/fleet.rs) |
| Watch a stuck customer | Attempt | Read | Gap | Use the jam assistance card to focus that visit and its release progress. The welcome and briefing systems are currently omitted. | Help.Watch, [Fn.respond](../../v2/live/welcome/assistance.rs) |
| Call a technician for a jam | Incident | Write | Gap | Use the same incident as the inspector. Check for an existing responder or competing hero before booking. | Help.Dispatch |

## Closing reports and progression

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Switch report or expand KPIs | Reports | Local | Gap | Review the closed period. In connected mode use the same report without blocking any active station or auto-pausing the company. | Close.Tab, [Ui.KpiToggleButton](../../src/states/mod.rs), [Fn.controls](../../v2/live/summary.rs), [Fn.kpi_toggle_system](../../src/states/day_end/interactions.rs) |
| Day overview | Reports | Read | Gap | Show totals, change from the previous day, operator advice, objectives, return visit, save status and applicable challenge score. | Review.Overview |
| Day finances | Reports | Read | Gap | Break down revenue, operating and fixed costs, operating and net profit, equipment purchases and refunds, margins, grid events and export credits. | Review.Finances, Expense.Energy, Expense.Operations, Expense.Fixed |
| Day operations | Reports | Read | Gap | Report service, failures, dispatches, outages, cable work, destroyed transformers, reputation sources and the energy balance including losses, tests and unbilled delivery. | Review.Operations |
| Day fleet results | Reports | Read | Gap | Show obligations, active or terminated status, vehicles charged, missed, remaining breaches, retainers, penalties and payout. | Review.Fleet |
| Continue after close | Clock | Solo | Solo | Solo starts the next build period. A connected dismissal is local. Only the authoritative clock closes each day and opens the next. | Close.Continue, [Ui.DayEndContinueButton](../../src/states/mod.rs), [Fn.day_end_system](../../src/states/day_end/interactions.rs) |
| Try again after game over | Campaign | Solo | Solo | Solo restarts after a terminal outcome. A shared restart or new run requires explicit host policy and must never follow from closing a report. | End.PlayAgain, [Fn.game_over_system](../../src/states/game_over.rs) |
| Return after game over | Session | Local | Gap | Leaving a shared company affects this session. Other viewers keep the same company state and recorded outcome. | End.MainMenu |

## Company outcomes

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Session reputation | Reports | Auto | Partial | Record +2 for a successful charging session, and the game's variable penalty for an angry departure. Report a single cause for each delta. | Reputation.ChargingSession, Reputation.AngryDriver |
| Service reputation | Reports | Auto | Gap | The game defines −4 for an in-session fault, −5 for an escalated ticket and +1 for a repair. Attribute each source once at the time it occurs. | Reputation.ChargerFault, Reputation.TicketEscalation, Reputation.Repair |
| Contract and fire reputation | Reports | Auto | Gap | Apply the contract-defined penalty or −10 for a transformer fire, then update the closing breakdown. | Reputation.FleetBreach, Reputation.TransformerFire |
| Company result | Campaign | Read | Partial | The model supports ongoing, won, out of cash, low reputation and timeout. A result screen does not prove the game actively evaluates every ending. Use the authoritative result. | Result.InProgress, Result.Won, Result.LostBankruptcy, Result.LostReputation, Result.LostTimeout |
| Legacy overlay reset | Campaign | Solo | Solo | Classic Try Again resets game state and clock. This legacy overlay is suppressed by the custom 3D summary. | [Ui.TryAgainButton](../../src/ui/overlay.rs), [Fn.handle_overlay_buttons](../../src/ui/overlay.rs) |
| Legacy sandbox continuation | Campaign | Solo | Solo | Classic Continue resumes after a terminal result in sandbox mode. Keep it separate from starting the next reporting day. | [Ui.ContinueButton](../../src/ui/overlay.rs) |
