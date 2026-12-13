"""Run the very same SQL as the browser against an OCPP export or kwwhat input ZIP."""

import argparse
import csv
from datetime import datetime, timedelta, timezone
import json
import os
from pathlib import Path
import shutil
import tempfile
import zipfile

import duckdb


ASSETS = Path(__file__).resolve().parent.parent.parent / "assets/analytics"
PORT_HEADER = "charge_point_id,location_id,port_id,connector_id,connector_type,commissioned_ts,decommissioned_ts,max_power_kw\n"
TABLES = {"ocpp_logs": "ocpp_1_6_synthetic_logs_14d.csv", "chargers": "chargers.csv",
          "ports": "ports.csv", "connectors": "connectors.csv"}


def sample():
    # A fault spans midnight with a communications gap inside it. The second
    # site has a successful retry, then a still-open sale to another driver.
    start = datetime(2026, 1, 1, 23, tzinfo=timezone.utc)
    rows = []

    def at(seconds):
        return (start + timedelta(seconds=seconds)).isoformat()

    def send(charger, second, action, payload, reply=None):
        key = str(len(rows))
        rows.append([at(second), charger, action, json.dumps([2, key, action, payload])])
        if reply:
            rows.append([at(second), charger, "", json.dumps([3, key, reply])])

    first, second = "chg_01", "s2-chg_01"
    send(first, 0, "BootNotification", {"chargePointModel": "AC-L2-11.5kW"})
    send(first, 300, "Heartbeat", {})
    send(first, 600, "StatusNotification", {
        "status": "Faulted", "connectorId": 1, "errorCode": "GroundFailure",
        "vendorId": "https://chargex.inl.gov", "vendorErrorCode": "CX002",
        "info": 'Ground fault on "A", user’s charger',
    })
    send(first, 4500, "Heartbeat", {})

    def status(t, state):
        send(second, t, "StatusNotification", {
            "status": state, "timestamp": at(t), "connectorId": 1, "errorCode": "NoError",
        })

    def begin(t, txn, tag):
        status(t, "Preparing")
        send(second, t + 1, "StartTransaction", {
            "connectorId": 1, "idTag": tag, "meterStart": 5000, "timestamp": at(t + 1),
        }, {"transactionId": txn, "idTagInfo": {"status": "Accepted"}})
        status(t + 2, "Charging")

    for t in range(0, 4501, 300):
        send(second, t, "Heartbeat", {})
    for txn, t, wh in [(1, 10, 0), (2, 120, 1800)]:
        begin(t, txn, "O'Brien")
        send(second, t + 80, "StopTransaction", {
            "transactionId": txn, "meterStop": 5000 + wh, "timestamp": at(t + 80), "reason": "Local",
        })
        status(t + 81, "Finishing")
        status(t + 82, "Available")
    begin(4400, 3, "Another driver")
    with open("ocpp_messages.csv", "w", newline="") as dest:
        writer = csv.writer(dest)
        writer.writerow(["timestamp", "id", "action", "msg"])
        writer.writerows(sorted(rows, key=lambda r: r[0]))
    Path("ocpp_ports.csv").write_text(
        PORT_HEADER + f"{first},site-1,1,1,J1772,{at(0)},,\n{second},site-2,1,1,CCS1,{at(0)},,150\n"
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path, nargs="?", help="OCPP messages CSV or kwwhat ZIP")
    parser.add_argument("ports", type=Path, nargs="?", help="Optional flat port registry CSV")
    parser.add_argument("--smoke", type=Path, metavar="COMPILED_SQL")
    args = parser.parse_args()
    if not (args.input or args.smoke):
        parser.error("Pass a messages CSV or kwwhat ZIP")
    for key in ("input", "ports", "smoke"):
        if path := getattr(args, key):
            setattr(args, key, path.resolve())

    with tempfile.TemporaryDirectory() as tmp:
        os.chdir(tmp)
        db = duckdb.connect(config={"threads": 2})
        if args.input and zipfile.is_zipfile(args.input):
            db.execute("CREATE SCHEMA raw")
            with zipfile.ZipFile(args.input) as archive:
                for table, name in TABLES.items():
                    with archive.open(name) as src, open(name, "wb") as dest:
                        shutil.copyfileobj(src, dest)
                    db.execute(f"CREATE TABLE raw.{table} AS FROM read_csv('{name}', header=true, all_varchar=true)")
        else:
            if args.smoke:
                sample()
            else:
                shutil.copyfile(args.input, "ocpp_messages.csv")
                if args.ports:
                    shutil.copyfile(args.ports, "ocpp_ports.csv")
                else:
                    Path("ocpp_ports.csv").write_text(PORT_HEADER)
            db.execute((ASSETS / "game.sql").read_text())
        db.execute((args.smoke or ASSETS / "kwwhat.sql").read_text())
        db.execute((ASSETS / "report.sql").read_text())

        def scalar(sql):
            return db.execute(sql).fetchall()[0][0]

        if args.smoke:
            assert scalar("SELECT count(*) FROM kw_ports") == 2
            assert scalar("SELECT count(*) FROM kw_outages") == 1
            assert scalar("SELECT sum(minutes) FROM kw_outages") == 65
            assert scalar("SELECT reason FROM kw_outages") == "GroundFailure"
            assert scalar("SELECT sum(uptime) FROM kw_ports") == 85
            assert scalar("SELECT sum(kw) FROM kw_ports") == 161.5
            assert scalar("SELECT count(*) FROM kw_attempts WHERE completed") == 2
            assert scalar("SELECT count(*) FROM kw_visits") == 2
            assert scalar("SELECT count(*) FROM kw_visits WHERE outcome='active' AND end_ms IS NULL") == 1
            assert scalar("SELECT driver FROM kw_visits WHERE outcome='retry'") == "O'Brien"
            assert scalar("SELECT kwh FROM kw_visits WHERE outcome='retry'") == 1.8
        print("kwwhat", (args.smoke or ASSETS / "kwwhat.sql").read_text().splitlines()[1][3:])
        for label, sql in [
            ("OCPP messages", "SELECT count(*) FROM raw.ocpp_logs"),
            ("Ports", "SELECT count(*) FROM kw_ports"),
            ("Transactions", "SELECT count(*) FROM int_transactions"),
            ("Charge attempts", "SELECT count(*) FROM fact_charge_attempts"),
            ("First-try successes", "SELECT count(*) FROM kw_visits WHERE outcome='first'"),
            ("Successful retries", "SELECT count(*) FROM kw_visits WHERE outcome='retry'"),
            ("Failed visits", "SELECT count(*) FROM kw_visits WHERE outcome='failed'"),
            ("In progress", "SELECT count(*) FROM kw_visits WHERE outcome='active'"),
            ("Energy (kWh)", "SELECT round(sum(kwh),3) FROM kw_visits WHERE outcome<>'active'"),
            ("Weighted uptime (%)", "SELECT round(100 * sum(uptime)/nullif(sum(minutes),0),2) FROM kw_ports"),
            ("Interruptions", "SELECT count(*) FROM kw_outages"),
            ("Downtime (minutes)", "SELECT sum(downtime) FROM kw_ports"),
        ]:
            result = scalar(sql)
            print(f"{label:23} {result if result is not None else '—'}")
        db.close()


if __name__ == "__main__":
    main()
