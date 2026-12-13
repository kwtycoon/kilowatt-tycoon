# Following a charging session in the browser

In either browser view, press **F2** or tap **Nerds** on the right edge. The tab moves to the left while you inspect a charger. Build a charger, open the station and watch the messages arrive. Times use the simulated UTC clock.

Select a number above the chart to plot it, then click or tap a point to open the message behind that reading. To investigate a spike, select **Peak** or focus the chart and press **Enter**. The display pauses on the original message, even if it’s several pages back.

| Protocol | What to explore |
| --- | --- |
| OCPP 1.6J | **Chargers** shows each charge point’s latest status and reading. Inspect a transaction to see its meter samples, paired replies and errors. |
| OpenADR 3.1 | **Signals** shows the latest prices, grid requests and reports for each site. Choose **Signal history** to chart the grid rate, retail price, carbon intensity or meter readings. Add solar and storage to see generation, dispatch and battery charge. |
| OCPI 2.3.0 | **Sessions** shows one row per visit. Open a charge detail record to see the published tariff, average rate and final bill. Trace the visit to inspect authorization and running energy totals. An interrupted visit can show delivered energy with no charge. |

Open an OCPI receipt or an OCPP `StopTransaction` to compare the bill’s energy with the change in the charger’s meter. OCPP 1.6 rounds each register reading to whole Wh. The panel shows **Meter and receipt agree within OCPP rounding** when those two rounding steps can explain the difference. An exact 1 Wh discrepancy still triggers a warning. A match requires the same charger, driver token and start time. Select **OCPP · Txn** for the meter readings or the **OpenADR** site peak for grid reports during that visit. Site demand includes other vehicles, solar and storage.

Each site numbers its own chargers. The network keeps the original IDs at the first site and prefixes later ones with the site number. For example, `chg_01` and `s2-chg_01` identify two different chargers. The port registry records sales and keeps the original commissioning date across reboots.

Press **/** to search decoded fields and raw payloads. Filter by source, message type or **Issues**. Open an OCPI incident to see the site and check its chargers for OCPP faults. Opening a record or scrolling back holds the display while the simulation continues. **Resume** catches up, **←** and **→** step between records, and **Esc** backs out. Press **F2** to return to the game.

Each protocol retains a rolling history in this browser tab, roughly 16 MiB per protocol. **Export** saves all retained messages as CSV or the matching rows as CSV or JSONL, including both halves of paired calls. OCPP also offers the port registry. A new game or reload clears the history.

A charger that [loses its radio link](RF.md#what-ocpp-sees) or its power goes silent. After a power cut it registers again. Its stored transaction messages arrive together when the link returns. The stream shows when each one arrived, and charts show when it happened.

## Charging overview with kwwhat

Open **F2 → OCPP → kwwhat** to analyze all retained OCPP messages. The game keeps running. The report holds a snapshot so you can move between the numbers and their source messages. **Resume** returns to live data.

- Select a site to compare visit success, minute-weighted uptime, energy delivered and the share of rated capacity used. An active visit stays out of the completed totals.
- Filter visits by end date or outcome. Select a visit to inspect its transaction and follow the links to the OCPI receipt and OpenADR grid readings. **Return to kwwhat overview** restores your filters.
- Select an interruption to see the fault or the last message before a communications gap. Choose a port to open its status history.
- **Inputs · ZIP** exports the entire snapshot as four CSVs for the [upstream kwwhat demo](https://github.com/appspace/kwwhat/tree/main/demo). You can also use **OCPP → Export → kwwhat inputs · ZIP** directly.

Analysis runs in the browser. The first report downloads DuckDB-Wasm and its JSON extension. ZIP export loads a compression library. The game sends no logs to these providers. See [kwwhat tools](../tools/kwwhat/README.md) for offline checks, definitions and upstream refresh instructions.
