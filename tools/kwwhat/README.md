# kwwhat analytics

**F2 → OCPP → kwwhat** runs the [upstream charging models](https://github.com/appspace/kwwhat) against one held game snapshot. [REVISION](REVISION) pins the exact Git commit. The browser and command-line checker run the same SQL in an in-memory DuckDB database. The ordinary game and message monitor do not load DuckDB.

## Check a game export

Use **Inputs · ZIP** in the report or **Export → kwwhat inputs · ZIP** in OCPP. From the game repository root, run one of these commands.

```sh
tools/kwwhat/test_export.sh ~/Downloads/kwwhat.zip
tools/kwwhat/test_export.sh ~/Downloads/ocpp_messages.csv ~/Downloads/ocpp_ports.csv
```

The checker uses Python with `duckdb` installed, falling back to Docker. A local check works offline with just `python3 -m pip install duckdb==1.4.3` in a virtual environment. Use **All messages · CSV** and **Port registry · CSV** from the same paused feed for the second command. With only a messages CSV, the adapter infers chargers, connectors and ratings where possible from IDs and boot messages. Missing ratings leave capacity unknown.

The ZIP contains `chargers.csv`, `ports.csv`, `connectors.csv` and `ocpp_1_6_synthetic_logs_14d.csv`. The last filename is required by the [demo initializer](https://github.com/appspace/kwwhat/blob/main/demo/duckdb-init/init.py). It holds the retained game log, which can cover any number of days. JSON frames keep their original quoting and driver tags.

For the upstream demo, unpack the four files into a separate seed directory and mount that directory at `/seeds` for the initializer. Use a fresh database and pass dbt a `start_processing_date` before your first simulated day and an `incremental_window` long enough to cover the export. The demo defaults start in October 2025. For example, the following covers December 2026.

```sh
dbt run --full-refresh --vars '{"start_processing_date":"2026-12-01","incremental_window":{"unit":"month","length":2}}'
```

The adapter maps the game’s `CCS1` and `J1772` connector labels to the upstream source values `CCS` and `Type 1`. At `47ce795` the upstream staging and intermediate checks require `Type 1`, while the dimension check expects `Type1` for the same unchanged value. That final accepted-values check can fail for AC data even when the models build successfully. Older game logs can also contain game-specific vendor codes missing from the two upstream code tables.

## What the report measures

- The report covers the retained OCPP window through its last simulated UTC message. Charger lifetimes are clipped to this window. A sale ends a port’s contribution and a reboot keeps its original commissioning date.
- A visit can span attempts on multiple chargers at one site. The final attempt determines success. The upstream threshold is more than 0.1 kWh with a qualifying stop and no following fault. A transaction still charging remains in progress even after its preparation interval ends. The report excludes active visits from completed totals.
- Uptime divides the sum of available port minutes by the sum of commissioned port minutes. A charger without a radio link sends nothing, so an outage of more than five minutes can count as offline even if a car was charging. The upstream cleanup hook removes offline gaps starting within faulted periods. Rows split at midnight retain one interruption ID.
- **Capacity used** is a game calculation. It divides energy delivered on completed visits, including partial deliveries, by rated kW times commissioned hours. It includes downtime and uses the recorded port rating, independent of transformer limits.
- The site selector applies to the overview. Date and outcome filters narrow the visit list. ZIP export always includes the full snapshot. Return from a message to restore filters or select **Resume** for a fresh snapshot.

## Rebuild or update the models

```sh
tools/kwwhat/compile_kwwhat.sh                # pinned revision
tools/kwwhat/compile_kwwhat.sh --latest       # fetch appspace/kwwhat main
tools/kwwhat/compile_kwwhat.sh ../kwwhat      # a local checkout’s committed HEAD
```

The builder uses an isolated source archive and leaves the checkout and any uncommitted changes alone. It uses local dbt and DuckDB if installed, otherwise [Dockerfile.dbt](Dockerfile.dbt). That file lists the tested Python package versions. Building requires access to the dbt dependencies. The script writes the new pin and SQL after its smoke test passes. Review both changes together.

1. [game.sql](../../assets/analytics/game.sql) adapts the two game CSVs to the four upstream raw tables. ZIP inputs already have that shape.
2. [generate.py](generate.py) packages dbt’s full-refresh models, both error-code seeds and rendered hooks in dependency order into [kwwhat.sql](../../assets/analytics/kwwhat.sql). It replaces the active charger’s wall-clock end with the last ingested game timestamp. The current upstream date dimension spans 2020–2050.
3. [report.sql](../../assets/analytics/report.sql) projects ports, completed attempts, visits and interruptions for the UI. The [browser adapter](../../assets/js/kwwhat_analyze.js) downloads a pinned DuckDB-Wasm module from esm.sh or jsDelivr on demand, a worker and WASM binary from jsDelivr, and the JSON extension from DuckDB. ZIP export uses fflate. Queries and game data stay on the device.

Run the pipeline regression check with `python3 tools/kwwhat/validate.py --smoke assets/analytics/kwwhat.sql`. It checks quoted driver IDs, cross-site equipment, a retry, an unfinished transaction and a fault with overlapping silence across midnight. The generated SQL includes the upstream MIT license.
