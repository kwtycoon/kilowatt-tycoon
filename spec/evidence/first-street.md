# First Street walkthrough

On 2026-12-20, a fresh solo company reached day three using the public 3D interface in Chromium 149 on Linux, at 1280 × 720 with Mesa software rendering. This covers parts of [QA-001](../V2_RELEASE_PLAN.md#qa-001-play-a-solo-company-through-multiple-days) and [QA-002](../V2_RELEASE_PLAN.md#qa-002-verify-repairs-and-persistence). It doesn't establish frame rates on a physical GPU.

The production game archive had SHA-256 `135e3f4699203117cff66885d3927d81867acfc1ab5dbf5960beb3f081c78fdb`. This run used a clean browser profile, the `#play` route, mouse, keyboard and emulated touch. Playwright captured the screen and read the regular game bridge. All orders came from the player controls. Faults, weather and customers will vary on a new playthrough.

## Day one

1. Pick Antonia Watts by touch, name the operator Alex Wells and choose Start tutorial at First Street. Use Q to orbit, then Home to fit the lot.
2. Choose Level 2 with NACS and swivel guides. Check the $3,210 quote, press Escape and confirm the full $1,000,000 remains.
3. Buy the stock Level 2 at (6, 5) by touch for $3,000. Press X and click the unit to sell it. The refund was $1,500 and the lesson returned to placement.
4. Rebuild on that pad with the quoted $3,210 configuration. Place two $81,670 DC 150 units at (8, 9) and (4, 5). Add a $50,000 transformer at (13, 1). Cash at opening was $781,950.
5. Start the day and select the marked charger. Reboot it and finish the tutorial. Later a cable was stolen from bay 02. A crossover arrived and departed without a sale. The $240 site maintenance posting left $781,710. No repair was billed.

## Day two

Choose Show charger for the recovery job. The missing NACS lead on bay 02 was quoted at $1,750 plus up to $110 travel and labour. Book the crew through Garage. Booking left cash unchanged. Before opening, add a dual CCS1 and NACS 150 kW cabinet at (10, 9).

Use Follow to track the blue pickup through traffic. It parked at bay 04 and the driver got out, retrieved CCS1 A and opened the inlet. The display reached 138 kW. After charging, the driver unplugged, returned the lead and drove out. The game recorded one 216.62599 kWh sale at $0.45/kWh. The general ledger separated post-charge idle time from energy sales.

| Journal entry | Cash change | Balance |
| --- | ---: | ---: |
| Opening | | $781,710.00 |
| Dual cabinet | −$80,750.00 | $700,960.00 |
| Lead replacement | −$1,750.00 | $699,210.00 |
| Travel and labour | −$110.00 | $699,100.00 |
| Charge | +$97.48 | $699,197.48 |
| Idle time | +$2.50 | $699,199.98 |
| Grid electricity | −$43.02 | $699,156.96 |
| Peak demand | −$75.00 | $699,081.96 |
| Site maintenance | −$240.00 | $698,841.96 |
| Carbon credits | +$42.89 | $698,884.85 |

At the end of service, the Balances tab showed $1,000,099.98 on each side. The closing report showed $142.87 income and $2,218.02 operating costs for a $2,075.15 loss. The equipment purchase reduced cash and increased the value of equipment. It did not count toward the loss.

## Day three and recovery

Rent Canal Street for $8,000. The journal showed $690,884.85. Choose Save now from the pause menu and return to the company menu. Choose New game, then Keep company. Continue restored Canal Street on day three with two sites, one rent posting and the same balance. The original run needed a mouse to dismiss the confirmation after a missed touchscreen press.

## Findings and repeat checks

- The day-one report applied a flat $2,000 estimate for the missing lead. The [day-end tests](../../src/states/day_end/report.rs) compare six real cabinet models, exclude unrelated faults and check that the estimate leaves cash untouched.
- At the second close, two warning states prevented charging, yet the report counted all four cabinets online. The day-end tests also cover communication, payment and firmware faults, disabled and isolated cabinets, charging and available states. The [3D statement](../../v2/live/summary.rs) now reads closing cash to the cent from the ledger.
- Switching from mouse to touch on the company confirmation left a tap aimed at the old mouse position. The [navigation test](../../v2/live/navigation/tests.rs) and the [browser picker and repair flows](../../tests/e2e/specs/gameplay-flow.spec.ts) cover this transition. Both browser tests failed on the original archive. On game archive `fee5a3d7c4c44a2406489e4f5269ce3186495e0d16212c037d619cb584a432fe` they passed with the cursor parked on a different action. The first tap on Keep company left both stored company copies unchanged. Continue returned to Ant’s saved Marina job and its $200 invoice was paid once.
