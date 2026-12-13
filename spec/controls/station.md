# Manage station and Energy

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

The dock and the classic sidebar reach the same strategy handlers. All prices below are in game dollars. Ranges and increments come from [StrategyControl](../../crates/kwt-company/src/resources/strategy/controls.rs). One press adjusts one setting on the displayed site. Recheck mode and unlock on the host, including commands sent from a shortcut after the menu changed.

## Manage → Pricing

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Open Pricing | View | Local | View | Required | Show the current rate, available modes, idle fee and ad rate. A price attack masks controls in solo. | Tab.StrategyPricing, [Ui.PricePanel](../../src/ui/sidebar/strategy_panels.rs) |
| Decrease or increase | Sites | Write | Routed | Required | Send the selected field and direction through the corresponding Pricing, Power or Costs rule. Prevent duplicate application on retries. | [Ui.MinusButton](../../src/ui/sidebar/panel.rs), [Ui.PlusButton](../../src/ui/sidebar/panel.rs), Game.Strategy, [Fn.handle_strategy_panel_buttons](../../src/ui/sidebar/sliders.rs) |
| Drag a setting or select a pricing mode | Sites | Write | Routed | Required | Preview locally and commit one zero-based step on release or tab selection. Cancel on a site or controller change. The same mode, upgrade, range and price bounds apply to both input methods. | [Ui.SliderHandle](../../src/ui/sidebar/panel.rs), [Ui.PriceTab](../../src/ui/sidebar/strategy_panels.rs), Game.SetStrategy |
| Change pricing mode | Pricing | Write | Routed | Required | Unlock Dynamic Pricing Engine. Select Flat, Time of use, Cost-plus or Surge directly. Keep each mode’s values when switching. | Price.PricingMode |
| Flat price per kWh | Pricing | Write | Routed | Required | Always available in Flat mode, $0.10–2.00 in $0.05 steps. No active price override. | Mode.Flat, Price.EnergyPrice |
| TOU off-peak price | Pricing | Write | Routed | Required | Dynamic pricing, TOU-Linked mode. $0.10–2.00 in $0.05 steps. The site's utility clock selects the period. | Mode.TouLinked, Price.TouOffPeakPrice |
| TOU on-peak price | Pricing | Write | Routed | Required | TOU-Linked mode, $0.10–2.00 in $0.05 steps. Split a metering interval that crosses a tariff boundary. | Price.TouOnPeakPrice |
| Cost-plus markup | Pricing | Write | Routed | Required | Cost-Plus mode, 50–2,000% in steps of 25 percentage points over the utility price. Apply the price bounds. | Mode.CostPlus, Price.CostPlusMarkup |
| Minimum selling price | Pricing | Write | Routed | Required | Cost-Plus, $0.10–1.00 in $0.05 steps. Reject a floor above the ceiling. Equality is valid at the same cent. | Price.CostPlusFloor |
| Maximum selling price | Pricing | Write | Routed | Required | Cost-Plus, $0.30–3.00 in $0.10 steps. Reject a ceiling below the floor before the next price calculation. | Price.CostPlusCeiling |
| Surge base price | Pricing | Write | Routed | Required | Surge mode, $0.10–1.50 in $0.05 steps. Used at or below the utilization threshold. | Mode.DemandResponsive, Price.SurgeBasePrice |
| Surge multiplier | Pricing | Write | Routed | Required | Surge mode, 1.0–3.0× in 0.1 steps. The multiplier ramps with utilization above the threshold. | Price.SurgeMultiplier |
| Surge utilization trigger | Pricing | Write | Routed | Required | Surge mode, 50–90% in steps of five percentage points. Count eligible physical chargers. | Price.SurgeThreshold |
| Current price per kWh | Pricing | Read | Routed | Required | Read the active tariff, utilization, override and event inputs. Show a 30 kWh example at this rate and a separate five-minute idle fee example. | [Ui.EffectivePriceLabel](../../src/ui/sidebar/strategy_panels.rs) |
| Idle fee per minute | Pricing | Write | Routed | Required | Set $0–2 in $0.05 steps. Lock the rate at successful charge completion. Prorate by elapsed plugged-in seconds through release and round once to cents. Post separately against that visit without another sale. | Price.IdleFee |
| Video ad rate and fill | Pricing | Write | Routed | Required | Set $0.50–10 per hour in $0.50 steps. Show the chance of finding an advertiser. Eligible cabinets accrue revenue during actual delivery and post it once at settlement. | Price.VideoAdPrice |
| Explain a locked setting | Upgrades | Read | View | Required | Show the required upgrade and the benefit. A link opens the offer without buying it. | [Ui.UpgradeLock](../../src/ui/sidebar/strategy_panels.rs) |

## Manage → Power controls

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Open Power controls | View | Local | View | Required | Manage and Energy → Controls open the same panel. Advanced Power Management unlocks the four strategy settings. The connected [grid import limit](operations.md) is a separate station operation. | Tab.StrategyPower, [Ui.PowerStrategyPanel](../../src/ui/sidebar/strategy_panels.rs), [Ui.PowerControls](../../v2/live/management.rs) |
| Charging power target | Power | Write | Routed | Required | Set 50–200% in five-point steps. Both dispatch paths use the target within physical and site limits. | Price.PowerDensity |
| Battery mode | Power | Write | Routed | Required | Cycle the five storage policies. Use installed power, usable capacity, state of charge and utility conditions for actual dispatch. | Price.BessMode |
| Peak shaving threshold | Power | Write | Routed | Required | In Peak Shaving, use 40–90% of site capacity in five-point steps. Discharge to limit spikes. | Storage.PeakShaving, Price.PeakShaveThreshold |
| TOU arbitrage | Power | Write | Routed | Required | Charge off-peak and discharge on-peak on the site’s utility clock. | Storage.TouArbitrage |
| Grid export | Power | Write | Routed | Required | Export storage during profitable events using the actual site import and export multipliers. | Storage.GridExport |
| Backup | Power | Write | Routed | Required | Select the existing reserve policy. Verify outage behavior separately from changing the mode. | Storage.Backup |
| Manual | Power | Write | Routed | Required | Select idle storage control. No separate charge or discharge setpoint is offered by this panel. | Storage.Manual |
| Solar exports off | Power | Write | Routed | Required | Cycle the solar policy. The Never setting curtails surplus after local use and battery charging. | Price.SolarExportPolicy, Solar.Never |
| Excess only | Power | Write | Routed | Required | Sell residual solar after local use and charging storage. | Solar.ExcessOnly |
| Max export | Power | Write | Routed | Required | Prioritize sale of surplus solar over storing it. Reflect the measured export and credit. | Solar.MaxExport |

## Manage → Running costs

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Open Running costs | View | Local | View | Required | Review maintenance, warranty, amenities, hourly total and company costs. Keep each site’s plan independent. | Tab.StrategyOpex, [Ui.RecipePanel](../../src/ui/sidebar/strategy_panels.rs) |
| Maintenance per hour | Costs | Write | Routed | Required | $0–50 in $5 steps. Affects service and wear. Accrue costs once per elapsed interval. | Price.Maintenance |
| Choose warranty or none | Costs | Write | Routed | Required | Cycle four plans. None has no premium or coverage. Use the same policy for estimating repairs, applying parts and labor charges and recording coverage. | Price.WarrantyTier, Cover.None |
| Standard | Costs | Write | Routed | Required | Covers ground fault and cable damage parts. Theft is excluded. | Cover.Standard |
| Comprehensive | Costs | Write | Routed | Required | Covers all fault parts including stolen cables. | Cover.Comprehensive |
| Premium | Costs | Write | Routed | Required | Also covers 80% of labor. Carry the confirmed parts, labor and recovery entries through restore. | Cover.Premium |
| Read operating costs | Costs | Read | Routed | Required | Show monthly premium, coverage, hourly maintenance, amenities and total cost. Compare accrued operating expenses with the same company ledger. | [Fn.update_running_costs](../../src/ui/sidebar/strategy_panels.rs), Running.WarrantyPremium, Running.WarrantyCoverage, Running.Amenities, Running.Buildings, Running.HourlyTotal, Running.CompanyExpenses |

## Energy dashboard and power reports

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Open or close Energy | View | Local | View | Required | Use the load indicator, Energy control or classic power panel. Opening and closing cannot affect dispatch. | Camera.Energy, [Ui.EnergyButton](../../v2/live/management.rs), Deck.Demand, [Ui.PowerPanelToggleButton](../../src/ui/hud.rs), [Ui.ClosePowerPanelButton](../../src/ui/power_panel.rs), [Fn.handle_close_power_panel](../../src/ui/power_panel.rs), [Fn.toggle_power_panel](../../src/ui/power_panel.rs) |
| Grid load | Power | Read | Routed | Required | Use live phase loads, grid import, effective limits, service rating and overload state for the viewed site. Distinguish real power in kW from apparent power in kVA. | Energy.Status, Energy.SupplyLabel, Energy.Load, Energy.Percent, Flow.Load, Flow.Charge |
| Consumption breakdown | Power | Read | View | Required | Read total load, charging, other uses and test load. Do not add the charging subtotal twice. | Energy.Total, Energy.Charger, Energy.Use, Flow.Use |
| Supply breakdown | Power | Read | View | Required | Inspect grid import, solar output and rating, battery direction and state of charge, and export. | Energy.Supply, Energy.SolarRating, Energy.Battery, Energy.Charge, Flow.Supply |
| Demand history | Power | Read | Routed | Required | Read the site’s last 48 draw samples, average, peak and time labels. Rejoining and restoring use the same history as an uninterrupted session. | Energy.Average, Energy.Peak, Energy.Axis, Energy.Time, Energy.Empty, Flow.Column, Flow.TestCell |
| Tariff and live rates | Power | Read | Routed | Required | Display the active utility period and actual import, export and demand rates, including temporary event modifiers until expiry. | Energy.Tariff, Energy.ImportRate, Energy.ExportRate, Energy.DemandRate |
| Accrued utility bill | Power | Read | Routed | Required | Show imports, export credits, projected closing demand and the net amount. Use the same meter after reconnect and post each closed bill once. | Energy.EnergyCost, Energy.ExportCredit, Energy.DemandCost, Energy.Net |
| Reports → Power | Reports | Read | Routed | Required | Use the same utility meter as Energy for grid draw, peak, capacity, transformer, threshold, solar, storage, tariff and accrued bill. | Tab.StatsPower, PowerReading.GridDraw, PowerReading.PeakDemand, PowerReading.NetBill, [Ui.PowerPanel](../../src/ui/sidebar/power_panel_inline.rs) |
| Inspect setting help | View | Local | View | Required | Open or dismiss contextual descriptions without changing any value. | [Ui.InfoButton](../../src/ui/sidebar/panel.rs), [Fn.handle_info_button_clicks](../../src/ui/sidebar/panel.rs) |
