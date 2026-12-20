# Engine and OCPP fixes

These are fixes for `kwt-engine`, from a source review of the engine and the systems around it on 2026-12-20. Background is in [V2_ARCH_ENGINE.md](V2_ARCH_ENGINE.md).

**Engine fixes 1 to 7 and OCPP fixes A to D are applied and tested.** The engine tests are in [refit.rs](../crates/kwt-engine/tests/simulation/refit.rs), [technician.rs](../crates/kwt-engine/tests/simulation/technician.rs) and beside the code they cover. The tests for fixes 1 to 4 were seen to fail before the fixes. The OCPP tests are in [smart_charging.rs](../crates/kwt-ocpp/tests/smart_charging.rs). The solo game's own test suite has not been run with these changes. The [choices](#choices-for-you) are not applied.

## Decisions already made

- **Drivers leave after two minutes without power.** That includes a pause or a 0 kW limit from a CSMS. It is how people behave, so it stays.
- **The engine doesn't share power between cars.** Charger limits and OCPP drive that. The engine applies the limits it is given.

## Summary

| # | Problem | Severity | Size of fix | Changes saves or seeded results |
| --- | --- | --- | --- | --- |
| [1](#1-rebuild-routes-after-an-equipment-change) | Cars can't find a route after equipment is bought or sold | High | 1 line | Yes, after an equipment change |
| [2](#2-dont-sell-a-charger-while-the-technician-is-still-there) | Selling a just-repaired charger can crash every site | High | 1 check | No |
| [3](#3-restore-a-save-after-a-repaired-charger-is-sold) | A save won't restore after a repaired charger is sold | High | A few lines | No. Affected saves load again |
| [4](#4-retry-failed-repairs) | A failed repair is never retried | High | 1 condition | Yes, after a failed repair |
| [5](#5-make-the-battery-respect-the-import-limit) | Battery charging breaks the import limit | High | 3 lines | Yes, with a battery and an import limit |
| [6](#6-treat-a-trickle-as-no-power) | A car at a fraction of a watt waits forever | Medium | 1 constant | Rarely |
| [7](#7-keep-stored-energy-when-a-battery-is-sold) | Selling a battery destroys stored energy | Low | 1 line | Yes, after a battery sale |

Fixes 1 to 4 matter most, because ordinary building and repairs trigger them in connected play. None changes a save format. Solo play is affected by 4, 6 and 7.

## 1. Rebuild routes after an equipment change

**Problem:** buying or selling any equipment updates the navigation grid but never rebuilds it. The route planner then returns nothing. New arrivals, cars called from the queue and departing cars get no route, and are removed after 5 seconds. Only restoring a save clears it.

```diff
--- a/crates/kwt-engine/src/headless/station/installation.rs
+++ b/crates/kwt-engine/src/headless/station/installation.rs
@@ -154,6 +154,8 @@
             .get_mut::<CardinalGrid>(lot.root)
             .ok_or("station navigation unavailable")?;
         sync_grid_nav(&mut nav, &grid);
+        // Northstar refuses every route until an edited grid is rebuilt.
+        nav.build();
         queue.apply(w);
         for id in removed {
             self.periods.previous.remove(&id);
```

**Test:** change equipment on a busy site, then require a new car to arrive, charge and leave. Compare each tick with a restored copy.

## 2. Don't sell a charger while the technician is still there

**Problem:** when a repair finishes, the charger can be sold while the technician is still walking out. The server settles the job after they leave, using the charger's old position in the list. If that was the last charger, the lookup fails and **every site in the network stops**. Otherwise the bill goes to the wrong charger. Saving also fails while the technician is on the way out.

```diff
--- a/crates/kwt-engine/src/headless/station/installation.rs
+++ b/crates/kwt-engine/src/headless/station/installation.rs
@@ -4,6 +4,7 @@
 use crate::{control::OutletControl, equipment::ChargerSetup};
 use crate::{
     driver::Driver, equipment::InstalledPad, grid::TileContent, navigation::sync_grid_nav,
+    technician::Technician,
 };
 use bevy::ecs::world::CommandQueue;
 use bevy_northstar::prelude::CardinalGrid;
@@ -113,6 +114,10 @@
                 || w.query::<&Driver>()
                     .iter(w)
                     .any(|d| d.assigned_charger == Some(id))
+                // The work order settles only once the technician has left.
+                || w.query::<&Technician>()
+                    .iter(w)
+                    .any(|t| t.target_charger == id)
             {
                 return Err("cabinet still in use");
             }
```

The sale is refused with "cabinet still in use" until the technician has left.

**Also worth doing in `kwt-server`:** settle using the order's `charger_id` instead of its position, in [`network.rs`](../crates/kwt-server/src/network.rs). Then one missed check can't stop the network.

**Test:** repair the last charger, then try to sell it on every tick until the technician leaves. It should be refused, then succeed, with the bill on the right charger. Save on each tick too.

## 3. Restore a save after a repaired charger is sold

**Problem:** saves keep finished repairs. Restoring fails with "unknown checkpoint charger" if one of those chargers has since been sold. Saving still reports success, so you find out only when you need the save.

```diff
--- a/crates/kwt-engine/src/headless/station/checkpoint.rs
+++ b/crates/kwt-engine/src/headless/station/checkpoint.rs
@@ -646,7 +646,12 @@
     ) -> Result<(), String> {
         let mut registry = StationRepairs::default();
         for mut request in self.requests {
-            request.charger_entity = cabinet(&request.charger_id)?;
+            request.charger_entity = match cabinet(&request.charger_id) {
+                Ok(id) => id,
+                // A closed repair can outlive a cabinet that was sold.
+                Err(_) if !request.status.is_open() => placeholder(),
+                Err(e) => return Err(e.into()),
+            };
             registry.restore(request);
         }
         use TechnicianMode::*;
```

Open repairs must still match a charger. Saves already affected by this will load.

**Also worth doing:** have the host test that a new save restores before it replaces the last good one.

**Test:** repair, sell, save and restore, with and without buying a replacement.

## 4. Retry failed repairs

**Problem:** repairs fail 5–30% of the time. The failure is marked for a retry, but the next fault check overwrites that mark before the server reads it. The server records the job as cancelled, and then both automatic and manual dispatch refuse that fault. The charger stays broken unless a hero fixes it or a host files a new order under another ID.

```diff
--- a/crates/kwt-engine/src/technician/requests.rs
+++ b/crates/kwt-engine/src/technician/requests.rs
@@ -214,10 +214,8 @@
         if request.discovered_at.is_none() {
             request.discovered_at = Some(discovered_at);
         }
-        if matches!(
-            request.status,
-            RepairRequestStatus::OpenUndiscovered | RepairRequestStatus::NeedsRetry
-        ) {
+        // Detection must not erase a failed attempt. The host retries it.
+        if request.status == RepairRequestStatus::OpenUndiscovered {
             request.status = RepairRequestStatus::OpenDiscovered;
         }
         request.source = source;
```

Each retry is paid labour, as the existing rules intend.

**Test:** force one failed repair on a detected fault with automatic dispatch on. Expect a second visit, two labour charges and one parts charge. Run the solo repair tests too, because they share this code.

## 5. Make the battery respect the import limit

**Problem:** the battery sees the site's service size but not its import limit. It can charge from the grid straight through a utility limit, even one of zero, while cars get nothing. It also sits idle when it could cover what the limit takes away.

```diff
--- a/crates/kwt-engine/src/dispatch/storage.rs
+++ b/crates/kwt-engine/src/dispatch/storage.rs
@@ -31,13 +31,17 @@
         let transition = tariff.hours_to_transition(end).max(hours);
         let peak = tariff.current_tou_period(end) == TouPeriod::OnPeak;
         let event = self.export_multiplier >= 2.;
-        let above_limit = (net - limit * pf).max(0.);
+        // The kW import limit binds the site meter, so it binds storage too.
+        let import = self.import_limit_kw.unwrap_or(f32::INFINITY);
+        let above_limit = (net - (limit * pf).min(import)).max(0.);
         // Only explicit Grid Export may send stored energy past the site meter.
         let desired = match pack.mode {
             BessMode::Manual | BessMode::Backup => return 0.,
             BessMode::GridExport if event => discharge,
             BessMode::PeakShaving => {
-                let target = (limit * pf * pack.peak_shave_threshold).min(meter.peak_demand_kw);
+                let target = (limit * pf * pack.peak_shave_threshold)
+                    .min(meter.peak_demand_kw)
+                    .min(import);
                 (net - target).max(0.)
             }
             BessMode::TouArbitrage if peak => {
@@ -71,7 +75,7 @@
                 _ if meter.peak_without_refill_kw > 0. => under_peak.min(paced),
                 _ => paced,
             };
-            budget.min(headroom)
+            budget.min(headroom).min((import - net).max(0.))
         };
         let input = (solar_fill + grid_fill).min(charge);
         if input <= 0. {
```

From a Python copy of the formulas, not the engine:

| Case, with a 45 kW import limit | | Battery | Cars get | Site imports |
| --- | --- | --- | --- | --- |
| 05:00, cars want 20 kW | Now | Charges at 100 kW | **0 kW** | **100 kW** |
| | Fixed | Charges at 25 kW | 20 kW | 45 kW |
| 18:00, cars want 120 kW, battery nearly full | Now | Idle | 45 kW | 45 kW |
| | Fixed | Supplies 75 kW | 120 kW | 45 kW |

In 200,000 random cases, the site went over its limit in 20,445 before the change and in none after.

The second case is new behaviour, not just a repair: the battery now steps in during a utility event. To fix only the bug, leave out the first two edits to the discharge rules. Manual and Backup batteries still do nothing.

**Test:** every battery mode against limits of none, 0 and 45 kW. Import must never exceed the limit, and cars come before charging the battery. No current test combines a battery with an import limit.

## 6. Treat a trickle as no power

**Problem:** a car at exactly 0 kW leaves after two minutes, but any power above zero resets the timer. A rounding leftover of 0.005 **watts** holds a driver indefinitely, so two nearly identical limits can give opposite results.

```diff
--- a/crates/kwt-engine/src/session.rs
+++ b/crates/kwt-engine/src/session.rs
@@ -9,6 +9,9 @@
 /// an alternative charger or leaving the site. Two game-minutes.
 pub const ZERO_POWER_TOLERANCE_GAME_SECONDS: f32 = 120.0;

+/// Less than this is not charging. A trickle must not hold a driver forever.
+pub const MIN_USEFUL_KW: f32 = 0.1;
+
 /// Final outlet reading shared by protocol queues after the driver departs.
 #[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
 pub struct OutletReceipt {
@@ -95,7 +98,7 @@
         {
             self.retail.record(self.charge_received_kwh, rate);
         }
-        if power_kw > 0. {
+        if power_kw >= MIN_USEFUL_KW {
             self.zero_power_seconds = 0.;
         } else {
             self.zero_power_seconds += step.seconds;
```

This keeps your rule and applies it evenly. 0.1 kW is below the slowest normal charging in the game, including a car that is nearly full.

The applied version also never times out a car in the step that completes its charge. At fast speed, one long step can average the last of a charge below 0.1 kW.

**Test:** a car held at 1 W leaves after two minutes. A car at 0.2 kW stays.

## 7. Keep stored energy when a battery is sold

**Problem:** if the batteries hold more than the remaining capacity, the charge drops to half of what is left. Selling one of two 200 kWh batteries holding 300 kWh leaves 100 kWh, not 200.

```diff
--- a/crates/kwt-engine/src/metering/storage.rs
+++ b/crates/kwt-engine/src/metering/storage.rs
@@ -181,7 +181,7 @@
         self.max_charge_kw = power;
         self.max_discharge_kw = power;
         if self.soc_kwh > capacity {
-            self.soc_kwh = capacity * 0.5;
+            self.soc_kwh = capacity;
             self.carry.stored = 0.;
         }
     }
```

Energy that leaves with the sold battery still needs its own line in the energy balance, or that day won't add up.

**Test:** sell one battery at 300 of 400 kWh and expect 200 kWh to remain.

## Make OCPP the thing that drives power

Since OCPP decides how power is shared, its limits have to be applied and reported correctly. These fixes are in [`kwt-ocpp`](../crates/kwt-ocpp/src/). All four are applied.

| # | Problem | Severity | Fix |
| --- | --- | --- | --- |
| A | **Limits in amps can be three times too high.** `numberPhases: 3` triples the limit, but Level 2 chargers here are single-phase. 16 A becomes 11.5 kW, not 3.84 kW, so the limit does almost nothing | Medium | In `profiles.rs`, convert with voltage alone for Level 2 and DC. `GetCompositeSchedule` already does |
| B | **Meter readings stop when power is zero.** They are sent only when energy changes, so the CSMS's last periodic reading still shows the old power | Medium | Send periodic samples from the adapter's clock |
| C | **The CSMS can't see other limits.** If the utility or operator holds a charger at 40 kW, `GetCompositeSchedule` can still say 150 kW | Medium | Include the other charger limits, as the OCPI adapter does. In 2.0.1, also send `NotifyChargingLimit` and `ClearedChargingLimit` |
| D | **OCPP 1.6 session limits are rejected without a `transactionId`,** which is optional in 1.6 | Low | For 1.6, apply it to the active session on that connector |

**Tell integrators two things:**

- **Limits are measured at the car.** Three DC chargers limited to 50 kW each draw about 163 kW from the grid, because of conversion losses.
- **If the CSMS allows more than the site can supply,** the engine cuts the latest cars first. A CSMS that shares power properly never reaches that point.

## Choices for you

These change how the game plays, so they need your decision.

| Question | What happens now | Suggestion |
| --- | --- | --- |
| **Should slow charging annoy drivers?** | The rule exists, but its input is never connected, so it never applies | **Decided: yes, drivers should drive off.** Built for realistic connected traffic, see [driver plans](#driver-plans-and-car-voltage). Solo play is unchanged |
| **Should a driver move to another charger if theirs can't deliver?** | Not if the charger has no fault but its power modules are offline | **Yes,** if another compatible charger is free |
| **Should peak shaving remember yesterday?** | It starts from zero each midnight, so the battery can be empty before the evening peak. In one test day it saved nothing | **Yes,** but compare a few rules over several days first. Remembering yesterday's peak helped on some days and cost more on others |
| **Can power density exceed the car's own requested limit?** | Yes, by design | **No.** In real life the car decides |
| **Should each site have its own randomness?** | Sites with the same seed share the same fault and traffic sequence | **Yes,** but it changes every seeded run, so do it once, on its own |

## Driver plans and car voltage

Built in [`plan.rs`](../crates/kwt-engine/src/driver/plan.rs), for `realistic` traffic in connected play. Custom, scripted and host-booked visits, and solo play, have no plan and behave as before.

**Voltage.** Each car has a 400 V or 800 V pack. Its fastest DC rate is the smaller of what the pack accepts and voltage × cable current. About 30% of cars in classes sold with both are 800 V.

| Car | 400 V on CCS1 (500 A) | 400 V on NACS (625 A) | 800 V |
| --- | ---: | ---: | ---: |
| Sedan | 200 kW | 200 kW | 270 kW |
| Crossover | 200 kW | 225 kW | 250 kW |
| SUV | 200 kW | 250 kW | 300 kW |
| Pickup | 200 kW | 250 kW | 350 kW |

These are illustrative figures, and every DC cabinet is assumed to reach 1000 V. AC charging does not depend on pack voltage.

**Time budget.** A driver arrives with a target charge and a number of minutes.

| What happens | Driver | Bill | Counted as |
| --- | --- | --- | --- |
| Target reached | Leaves happy | Full | Sale |
| Time runs out | Leaves with what they have | Energy received | Sale |
| Two minutes at under half the charger's usual pace, when that would leave them with under 75% of the energy they could expect | Gives up, angry | Energy received | Interrupted |
| Two minutes below 0.1 kW, or a fault | Leaves angry | Free | Failed |

Neither normal tapering nor a low-power charger counts as slow.

**Effect over one simulated day,** same cars, against the old fixed pace:

| Site | Cars | Sales | Gave up | Income | Hours charging |
| --- | ---: | ---: | ---: | ---: | ---: |
| Express | 35 | 31 → 34 | 0 | $584 → $631 | 16.1 → 10.4 |
| Edison | 35 | 31 → 26 | 8 | $584 → $483 | 16.7 → 8.2 |
| EightBay | 89 | 89 → 89 | 0 | $1,056 → $1,056 | 60.0 → 53.3 |
| First Street | 10 | 6 → 9 | 0 | $72 → $101 | 32.2 → 19.7 |

Edison gets the same cars as Express on a 180 kVA supply, which cannot run two 150 kW chargers at once. The first car takes most of it, and the second leaves. A CSMS that shares the power is the way to keep both.

**Not done yet, outside the engine:**

- OCPP limits in amps and the OCPI listing still use a fixed 500 V for DC.
- Solo play does not use plans.

## Still open

- **Failed repairs in connected play.** Automatic dispatch cannot retry an order the host filed under its own ID or a different priority. It also does not rebook work that ran out of shift. Both are in [`kwt-server`](../crates/kwt-server/src/operations.rs), not the engine.
- **Sold battery energy has no line in the energy balance,** so that day shows a difference equal to the energy that left.
- **One long test** that builds, sells, breaks, repairs, saves and restores under traffic.
