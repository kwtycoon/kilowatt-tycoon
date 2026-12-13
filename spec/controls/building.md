# Locations, Build, add-ons and Upgrades

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

The game’s [catalog](../../src/ui/sidebar/mod.rs) has six charger models and 13 placeable add-ons. The [transaction](../../crates/kwt-company/src/systems/build_input/transaction.rs) sets the real quote from the tool, kit, cells and canopy span. Prices here are base prices. The new mode should reuse that calculation for previews and purchases. A preview never reserves money or a tile.

## Locations

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Choose station or close | View | Local | View | Required | The picker lists each saved site. The four fixtures currently reuse two names. Keep a unique visible identifier and the stable site ID when two lots share a template. | Deck.Sites, Drawer.Rent, Tab.RentLocations, Sites.Close, [Fn.choose](../../v2/live/locations.rs) |
| Switch station | Sites | Local | View | Required | Load the selected lot, hero and equipment. Other tabs retain their selections. In solo, site switching can be restricted during a shift. | Sites.Visit, [Fn.handle_site_tab_clicks](../../src/ui/site_tabs.rs), Quote.Station |
| Review another lot | Sites | Read | Gap | NET-008 | Compare rent, available cash, bays, capacity, equipment estimate, remainder or shortfall. Connected picker currently lists owned sites only. | Sites.Review, Lease.Previous, Lease.Next, Quote.Cash, Quote.Rent, Quote.Equipment, Quote.Remaining, Quote.Shortfall, [Fn.handle_carousel_navigation](../../src/ui/sidebar/rent_panel.rs) |
| Back from a rental offer | View | Local | Gap | NET-008 | Dismiss the quote without committing it. Preserve the existing company. | Sites.Back |
| Confirm rent | Sites | Write | Gap | NET-008 | Require a valid unowned listing, allowed time and available funds. Charge once, initialize the lot and hero, and refresh available sites for every tab. | Sites.Confirm, [Ui.RentSiteButton](../../src/ui/sidebar/rent_panel.rs), [Fn.handle_rent_button](../../src/ui/sidebar/rent_panel.rs) |
| Sell a whole site | Internal | Internal | Internal | Required | A handler and tests exist. No ordinary spawn of this button was found. Selling equipment is a separate live tool. | [Ui.SellSiteButton](../../src/ui/site_tabs.rs), [Fn.handle_sell_site_clicks](../../src/ui/site_tabs.rs) |
| QuickCharge Express | Sites | Read | Routed | Required | Read Express or Edison from the station’s installed lot. Preserve layout, edits and physical serials on rejoin. Explore starts with its own expanded eight-cabinet variant. | Map.GasStation |
| First Street Station | Sites | Read | Routed | Required | First Street and Eight Bay share the map. Use the saved or host-provided lot, including edits, transformer and cabinet placements. Explore also offers Canal Street. | Map.ParkingLot |
| Central Fleet Plaza | Sites | Read | Gap | NET-008 | Depot layout, fleet demand, bus access and obligations are outside the current four network fixtures. | Map.FleetDepot |
| Scooter Alley | Sites | Read | Gap | NET-008 | Retain the scooter layout, compatible charging, vehicle scale and traffic. | Map.ScooterHub |
| Breakwater Marina | Sites | Read | Gap | NET-008 | Retain dock positions, water access, boats and moorings. | Map.Marina |
| Dirtworks Depot | Sites | Read | Gap | NET-008 | Retain quarry activity, heavy vehicle routing, MCS positions and site-specific supply. | Map.Dirtworks |
| Frostpeak Resort | Sites | Read | Gap | NET-008 | Retain resort layout, snow, weather, arrival types and scene-specific activity. | Map.Frostpeak |
| Canal Street | Sites | Read | Gap | NET-008 | Preserve the curbside layout, street access and the mix of vehicles on the lot when this location becomes available to a shared company. | Map.Curbside |

## Build and placement

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Build or follow a setup hint | View | Local | View | Required | Open Build and preview placement locally. A hosted company is already in operation. Its players skip the initial solo setup lesson. | Drawer.Build, Deck.Guide |
| Compare charger models | Lot | Local | View | Required | Choose a model to inspect size, compatibility, rating, price, kit and valid locations. A tap on a model is a draft. | Tab.BuildChargers, [Ui.BuildToolButton](../../src/ui/sidebar/build_panels.rs), [Fn.handle_build_tool_buttons](../../src/ui/sidebar/build_panels.rs) |
| Preview placement and resale | Lot | Local | View | Required | Highlight valid anchors and the item under the pointer. Clear stale highlights when site, installation, selected kit or modal changes. | [Ui.PlacementGuide](../../src/ui/sidebar/build_panels/placement.rs), [Fn.update_placement_cursor](../../src/systems/build_input.rs), [Fn.update_sell_cursor](../../src/systems/build_input.rs) |
| Cancel or select | Lot | Local | View | Required | Escape clears the current tool before closing a drawer. Number keys choose tools. Selection and drag progress stay local. | Tool.Select, [Fn.build_keyboard_shortcuts](../../src/systems/build_input.rs), [Fn.build_key](../../v2/live/drawer.rs) |
| Place or drag across cells | Lot | Write | Routed | Required | Submit each distinct anchor once. Wait for the receipt and matching installation before continuing. Recheck equipment, occupancy, stock and cash. Stop on a competing edit or change of tool, site or grant. | [Fn.build_placement_system](../../src/systems/build_input.rs), Game.Build |
| Sell equipment | Lot | Write | Routed | Required | Minus, X or Backspace selects Sell. Remove the linked equipment and refund eligible basis once. Preserve the road, occupied bays, unresolved incidents, active work and unrelated visits. | Tool.Sell |
| Level 2, 11.5 kW | Lot | Write | Routed | Required | 1 selects AC for $3,000. Fit the site’s AC-compatible pad. Original J1772 or optional NACS. | Tool.ChargerL2 |
| DC 50 kW | Lot | Write | Routed | Required | 2 selects the $40,000 CCS1 unit. Check DC supply and compatible pad. | Tool.ChargerDCFC50 |
| DC 100 kW with ads | Lot | Write | Routed | Required | $60,000, CCS1 or NACS. Installation assigns the ad buyer. Credit an eligible sale with delivered energy once, including across a restore. | Tool.ChargerDCFC100 |
| DC 150 kW | Lot | Write | Routed | Required | 3 selects the $80,000 model. Choose CCS1, mixed or NACS. | Tool.ChargerDCFC150 |
| DC 350 kW | Lot | Write | Routed | Required | 4 selects the $150,000 model. Choose CCS1, mixed or NACS. | Tool.ChargerDCFC350 |
| MCS 1 MW | Lot | Write | Routed | Required | $300,000. Use a compatible pad beside a road or quarry. Check the installed connector, available power and a compatible heavy vehicle. This purchase is independent of campaign properties. | Tool.ChargerMCS1000 |
| Select factory wiring | Lot | Local | View | Required | 3D exposes compatible choices on the card. Classic cycles through them. Reset unsupported wiring on a model change. | Kit.Wiring, [Ui.SelectWiring](../../src/ui/sidebar/build_panels.rs), [Fn.choose](../../v2/live/hud/kit.rs) |
| Original lead | Lot | Local | View | Required | Match the installed count and contact layout in the model, preview and inspection. Use the model’s J1772, CCS1 or MCS fit. Include the resulting configuration in the quote and installation. | Lead.Original, Connector.J1772, Connector.Ccs1, Connector.Mcs |
| NACS kit | Lot | Local | View | Required | Offered for L2, 100, 150 and 350 kW models. Add $125 per AC lead or $750 per DC lead. | Lead.Nacs, Connector.Nacs |
| CCS1 and NACS kit | Lot | Local | View | Required | Offered at 150 and 350 kW. Two heads share one cabinet and meter. Do not simulate simultaneous independent sessions. | Lead.Mixed |
| Customize charger and Back to connectors | Lot | Local | View | Required | Show the finish and optional guides separately from connector type and price. Opening or leaving this page preserves the kit without placing equipment. | Kit.Customize |
| Choose a finish | Lot | Local | View | Required | Select one of three finishes. Commit it on this purchase only and preserve it on restore. | Kit.Finish |
| Reinforced lead guides | Lot | Local | View | Required | Toggle the optional kit. Add $85 per applicable lead to the installed quote. Carry the guide on the cabinet. | Kit.Swivel |

## Add-ons

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Infrastructure catalog | View | Local | View | Required | Compare footprint, utility capacity, power requirements, placement rules and cost. | Tab.BuildInfra |
| 100 kVA transformer | Lot | Write | Routed | Required | $25,000. Require a legal foundation. Actual power is subject to the site service limit. | Tool.Transformer100kVA |
| 500 kVA transformer | Lot | Write | Routed | Required | 5 selects this $50,000 transformer. Recompute the transformer bank and DC capacity. | Tool.Transformer500kVA |
| 1,000 kVA transformer | Lot | Write | Routed | Required | 6 selects this $80,000 transformer. Preserve other units’ temperatures and damage. | Tool.Transformer1000kVA |
| 2,500 kVA transformer | Lot | Write | Routed | Required | 7 selects this $175,000 transformer. Confirm capacity, footprint and service constraints. | Tool.Transformer2500kVA |
| Ground solar | Lot | Write | Routed | Required | 8 selects 25 kW for $24,000. Combine local daylight and the [engine’s weather](../../crates/kwt-engine/src/weather.rs) before supplying demand, charging storage, curtailing or exporting. Production is zero at night. | Tool.SolarCanopy |
| PV canopy over chargers | Lot | Write | Routed | Required | 9 selects a canopy. Charge for the actual span. Each protected bay adds 6 kW peak with the same local daylight and weather as ground solar. Apply the 0.85 fault multiplier only under the canopy. | Tool.PhotovoltaicCanopy |
| Battery | Lot | Write | Routed | Required | 0 selects 200 kWh and 100 kW charge or discharge for $50,000. Excess Only charges storage before export. Max Export sends surplus to the meter. Retain charge across a refit and restore. | Tool.BatteryStorage |
| Amenities and help | View | Local | View | Required | Compare footprint, demand effects, running costs and placement. Information icons must never purchase an item. | Tab.BuildAmenities, [Ui.AmenityInfoButton](../../src/ui/sidebar/build_panels.rs), [Fn.handle_amenity_info_clicks](../../src/ui/sidebar/build_panels.rs) |
| Wi-Fi and restrooms | Lot | Write | Routed | Required | $15,000 plus $5/hour. Reduce each waiting driver’s patience loss by 15%. Selling removes the benefit and recurring cost. | Tool.AmenityWifiRestrooms |
| Driver rest | Lot | Write | Routed | Required | $25,000 plus $10/hour. Reduce each waiting driver’s patience loss by 40%. Remove the benefit and recurring cost on sale. | Tool.AmenityDriverRestLounge |
| Lounge and snacks | Lot | Write | Routed | Required | $50,000 plus $15/hour. Reduce each waiting driver’s patience loss by 30%. Benefits compound and hourly costs add up. | Tool.AmenityLoungeSnacks |
| Restaurant | Lot | Write | Routed | Required | $150,000 plus $35/hour. Reduce each waiting driver’s patience loss by 50%. Apply only while installed. | Tool.AmenityRestaurant |
| Security and radio catalog | View | Local | View | Required | View RF booster opens this tab on the current site without purchasing anything. Keep the RF booster available. Connected catalogs omit the site security system and the digital security upgrade group. | Tab.BuildSecurity |
| Site security system | Lot | Write | Guarded | NET-010 | $80,000 in solo. Omit the connected offer and reject direct build commands before placement or debit. | Tool.SecuritySystem |
| RF booster | Lot | Write | Routed | Required | $25,000 for a second internet connection and Wi-Fi mast. Use one free pavement or buildable ground tile away from charger pads and entrances. Restore that surface on sale. Recompute coverage after installation or sale. Check the actual weakest receiver against the preview. An [offline cabinet](../RF.md) keeps charging but loses its OCPP connection and can’t report faults or be rebooted. | Tool.RfBooster |

## Upgrades

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Open upgrades and expand a group | Upgrades | Local | View | Required | U opens the gallery. Groups retain the focused offer for the current site. Compare Available, Unaffordable, Locked, Owned and Active. | Drawer.Upgrades, Tab.Upgrades, Gallery.Expand, Group.Demand, Group.Power, Group.Maintenance, Group.Security, [Fn.choose](../../v2/live/upgrades.rs), [Fn.shortcuts](../../src/ui/sidebar/build_catalog.rs) |
| Preview an offer | Upgrades | Read | View | Required | Show cost, prerequisite, benefit, term, available cash and countdown. A viewer can compare prices. Only the controller sees an active purchase button. Refresh on handoff. | Gallery.Preview, Availability.Available, Availability.Unaffordable, Availability.Locked, Availability.Owned, Availability.Active, OfferInfo.Balance, OfferInfo.Shortfall, OfferInfo.Remaining, [Fn.advice_visibility](../../v2/live/upgrades/panel.rs) |
| Close or return to list | View | Local | View | Required | Back and Escape leave the preview or close the gallery without a charge. | Gallery.Close, Gallery.Back, [Fn.back](../../v2/live/upgrades.rs) |
| Open the affected setting | View | Local | View | Required | Navigate to the corresponding panel for the owned upgrade. Apply the same destination to a lock hint or deep link. | Gallery.Page |
| Confirm purchase | Upgrades | Write | Routed | Required | Recheck prerequisites, cash, site, active timers and ownership. Change the ledger and unlock the related controls on both clients. | Gallery.Install, [Ui.UpgradeButton](../../src/ui/sidebar/upgrades_panel.rs), Game.Upgrade, [Fn.handle_upgrade_purchases](../../src/ui/sidebar/upgrades_panel.rs) |
| Demand Blitz | Upgrades | Write | Routed | Required | $500. Double ordinary demand for four game hours, then permit a repeat. The host counts exact ticks across restore. Timed scenario arrivals remain scripted. | Upgrade.DemandBoost |
| Marketing Campaign | Upgrades | Write | Routed | Required | $3,000. Increase regular demand by 10%. Verify actual new visits with the same seed and traffic level. | Upgrade.Marketing |
| Dynamic Pricing Engine | Upgrades | Write | Routed | Required | $15,000. Unlock three additional pricing modes and expose their controls in the existing panel. | Upgrade.DynamicPricing |
| Smart Load Shedding | Upgrades | Write | Routed | Required | $8,000. Allow automatic throttling as transformer temperature rises. Verify the same thermal response in both modes. | Upgrade.SmartLoadShedding |
| Advanced Power Management | Upgrades | Write | Routed | Required | $25,000. Unlock charging power, battery mode, peak threshold and solar exports. Verify the change in delivered kW, stored kWh and export revenue on the target site. | Upgrade.AdvancedPowerManagement |
| O&M Detect | Upgrades | Write | Routed | Required | $5,000. Enable faster fault detection and automatic software recovery attempts. Show fault and recovery notices. | Upgrade.OemDetect |
| O&M Optimize | Upgrades | Write | Routed | Required | $20,000 after Detect. Improve repair and recovery. Automatic dispatch uses the same calendar, eligibility checks and locked labor rate as a manual request. | Upgrade.OemOptimize |
| Cyber Firewall | Upgrades | Write | Guarded | NET-010 | $12,000 in solo. Omit the connected offer and reject direct purchases before debit. | Upgrade.CyberFirewall |
| Agentic SOC | Upgrades | Write | Guarded | NET-010 | $35,000 after Firewall in solo. Omit the connected offer and reject direct purchases before debit. | Upgrade.AgenticSoc |
