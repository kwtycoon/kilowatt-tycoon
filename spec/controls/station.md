# Manage station and Energy

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

The dock and the classic sidebar reach the same strategy handlers. All prices below are in game dollars. Ranges and increments come from [StrategyControl](../../src/resources/strategy.rs). One press adjusts one setting on the displayed site. Recheck mode and unlock on the host, including commands sent from a shortcut after the menu changed.

## Manage → Pricing

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Open Pricing | View | Local | View | Show the current rate, available modes, idle fee and ad rate. A price attack masks controls in solo. | Tab.StrategyPricing, [Ui.PricePanel](../../src/ui/sidebar/strategy_panels.rs), Panel.Pricing |
| Decrease or increase | Sites | Write | Routed | Send the selected field and direction through the corresponding Pricing, Power or Costs rule. Connected controls currently send relative changes. Prevent duplicate application on retries. | [Ui.MinusButton](../../src/ui/sidebar/panel.rs), [Ui.PlusButton](../../src/ui/sidebar/panel.rs), Game.Strategy, [Fn.handle_strategy_panel_buttons](../../src/ui/sidebar/strategy_panels.rs) |
| Change pricing mode | Pricing | Write | Routed | Unlock Dynamic Pricing Engine. Cycle Flat, TOU-Linked, Cost-Plus and Surge. Keep each mode’s values when switching. | Price.PricingMode |
| Flat price per kWh | Pricing | Write | Routed | Always available in Flat mode, $0.10–2.00 in $0.05 steps. No active price override. | Mode.Flat, Price.EnergyPrice |
| TOU off-peak price | Pricing | Write | Routed | Dynamic pricing, TOU-Linked mode. $0.10–2.00 in $0.05 steps. The site's utility clock selects the period. | Mode.TouLinked, Price.TouOffPeakPrice |
| TOU on-peak price | Pricing | Write | Routed | TOU-Linked mode, $0.10–2.00 in $0.05 steps. Split a metering interval that crosses a tariff boundary. | Price.TouOnPeakPrice |
| Cost-plus markup | Pricing | Write | Routed | Cost-Plus mode, 50–2,000% in steps of 25 percentage points over the utility price. Apply the price bounds. | Mode.CostPlus, Price.CostPlusMarkup |
| Minimum selling price | Pricing | Write | Routed | Cost-Plus, $0.10–1.00 in $0.05 steps. Reject a floor above the ceiling. Equality is valid at the same cent. | Price.CostPlusFloor |
| Maximum selling price | Pricing | Write | Routed | Cost-Plus, $0.30–3.00 in $0.10 steps. Reject a ceiling below the floor before the next price calculation. | Price.CostPlusCeiling |
| Surge base price | Pricing | Write | Routed | Surge mode, $0.10–1.50 in $0.05 steps. Used at or below the utilization threshold. | Mode.DemandResponsive, Price.SurgeBasePrice |
| Surge multiplier | Pricing | Write | Routed | Surge mode, 1.0–3.0× in 0.1 steps. The multiplier ramps with utilization above the threshold. | Price.SurgeMultiplier |
| Surge utilization trigger | Pricing | Write | Routed | Surge mode, 50–90% in steps of five percentage points. Count eligible physical chargers. | Price.SurgeThreshold |
| Current price per kWh | Pricing | Read | Partial | Show the effective price from the same tariff, utilization, override and event inputs as settlement. The network’s `price` field is the flat rate. Apply the company strategy to the actual site context. | [Ui.EffectivePriceLabel](../../src/ui/sidebar/strategy_panels.rs) |
| Idle fee per minute | Pricing | Write | Partial | $0–2 in $0.05 steps. Both modes can store this value. No billing path using it was found in the game. Charging it would be a separate product change. | Price.IdleFee |
| Video ad rate and fill | Pricing | Write | Partial | $0.50–10 per hour in $0.50 steps. Show the fill estimate. Solo accrues ad income for eligible units. Connected settings lack that revenue path. | Price.VideoAdPrice |
| Explain a locked setting | Upgrades | Read | View | Show the required upgrade and the benefit. A link opens the offer without buying it. | [Ui.UpgradeLock](../../src/ui/sidebar/strategy_panels.rs) |

## Manage → Power controls

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Open Power controls | View | Local | View | Manage and Energy → Controls open the same panel. Advanced Power Management unlocks these four changes. An overload attack can block changes. | Tab.StrategyPower, [Ui.PowerStrategyPanel](../../src/ui/sidebar/strategy_panels.rs), [Ui.PowerControls](../../v2/live/management.rs), Panel.StrategyPower |
| Charging power target | Power | Write | Partial | 50–200% in five-point steps. Solo dispatch reads the density. The company copies the setting but the headless throttle does not use it. | Price.PowerDensity |
| Battery mode | Power | Write | Routed | Cycle the five storage policies. Use installed power, usable capacity, state of charge and utility conditions for actual dispatch. | Price.BessMode |
| Peak shaving threshold | Power | Write | Routed | In Peak Shaving, use 40–90% of site capacity in five-point steps. Discharge to limit spikes. | Storage.PeakShaving, Price.PeakShaveThreshold |
| TOU arbitrage | Power | Write | Routed | Charge off-peak and discharge on-peak on the site’s utility clock. | Storage.TouArbitrage |
| Grid export | Power | Write | Partial | Export storage during profitable events. Company dispatch currently uses fixed event multipliers. | Storage.GridExport |
| Backup | Power | Write | Routed | Select the existing reserve policy. Verify outage behavior separately from changing the mode. | Storage.Backup |
| Manual | Power | Write | Routed | Select idle storage control. No separate charge or discharge setpoint is offered by this panel. | Storage.Manual |
| Solar exports off | Power | Write | Routed | Cycle the solar policy. The Never setting curtails surplus after local use and battery charging. | Price.SolarExportPolicy, Solar.Never |
| Excess only | Power | Write | Routed | Sell residual solar after local use and charging storage. | Solar.ExcessOnly |
| Max export | Power | Write | Routed | Prioritize sale of surplus solar over storing it. Reflect the measured export and credit. | Solar.MaxExport |

## Manage → Running costs

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Open Running costs | View | Local | View | Review maintenance, warranty, amenities, hourly total and company costs. Keep each site’s plan independent. | Tab.StrategyOpex, [Ui.RecipePanel](../../src/ui/sidebar/strategy_panels.rs), Panel.Opex |
| Maintenance per hour | Costs | Write | Routed | $0–50 in $5 steps. Affects service and wear. Accrue costs once per elapsed interval. | Price.Maintenance |
| Choose warranty or none | Costs | Write | Partial | Cycle four plans. None has no premium or coverage. Company accrues premiums. Check all repair settlements against the same covered quote. | Price.WarrantyTier, Cover.None |
| Standard | Costs | Write | Partial | Covers ground fault and cable damage parts. Theft is excluded. | Cover.Standard |
| Comprehensive | Costs | Write | Partial | Covers all fault parts including stolen cables. | Cover.Comprehensive |
| Premium | Costs | Write | Partial | Also covers 80% of labor. Carry the confirmed parts, labor and recovery entries through restore. | Cover.Premium |
| Read operating costs | Costs | Read | Partial | Show premium per month, included coverage, amenity cost and services, hourly total and company operating expenses to date. Reconcile these with the ledger. | [Fn.update_running_costs](../../src/ui/sidebar/strategy_panels.rs), Running.WarrantyTier, Running.WarrantyPremium, Running.WarrantyCoverage, Running.Amenities, Running.Buildings, Running.HourlyTotal, Running.CompanyExpenses |

## Energy dashboard and power reports

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Open or close Energy | View | Local | View | Use the load indicator, Energy control or classic power panel. Opening and closing cannot affect dispatch. | Camera.Energy, [Ui.EnergyButton](../../v2/live/management.rs), Deck.Demand, [Ui.PowerPanelToggleButton](../../src/ui/hud.rs), [Ui.ClosePowerPanelButton](../../src/ui/power_panel.rs), [Fn.handle_close_power_panel](../../src/ui/power_panel.rs), [Fn.toggle_power_panel](../../src/ui/power_panel.rs) |
| Grid load | Power | Read | Partial | Compare live kVA and service limit. Include limits, overloading and phase or voltage effects where shown. Network dispatch uses simplified environmental inputs. | Energy.Status, Energy.SupplyLabel, Energy.Load, Energy.Percent, Flow.Load, Flow.Charge |
| Consumption breakdown | Power | Read | View | Read total load, charging, other uses and test load. Do not add the charging subtotal twice. | Energy.Total, Energy.Charger, Energy.Use, Flow.Use |
| Supply breakdown | Power | Read | View | Inspect grid import, solar output and rating, battery direction and state of charge, and export. | Energy.Supply, Energy.SolarRating, Energy.Battery, Energy.Charge, Flow.Supply |
| Demand history | Power | Read | Partial | View sampled draw, average, peaks and time labels. Current chart history is local. Backfill authoritative buckets for late joiners. | Energy.Average, Energy.Peak, Energy.Axis, Energy.Time, Energy.Empty, Flow.Column, Flow.TestCell |
| Tariff and live rates | Power | Read | Partial | Display the site’s actual period, import, export and demand rates. Include modifiers and event expiry. | Energy.Tariff, Energy.ImportRate, Energy.ExportRate, Energy.DemandRate |
| Accrued utility bill | Power | Read | Partial | Read import cost, export credits, closing demand charge and net amount. Reconcile a day boundary and a reconnect. | Energy.EnergyCost, Energy.ExportCredit, Energy.DemandCost, Energy.Net |
| Reports → Power | Reports | Read | Partial | Read grid draw, peak, service and installed capacity, transformer, threshold, solar, storage, tariffs and bill. Use the same utility measurements as Energy. | Tab.StatsPower, [Ui.PowerPanel](../../src/ui/sidebar/power_panel_inline.rs), Panel.Power |
| Inspect setting help | View | Local | View | Open or dismiss contextual descriptions without changing any value. | [Ui.InfoButton](../../src/ui/sidebar/panel.rs), [Fn.handle_info_button_clicks](../../src/ui/sidebar/panel.rs) |
