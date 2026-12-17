"""Partner repair and dispatch timeline. Entries commit with the network tick."""

import json
from datetime import UTC, datetime
from math import ceil, floor

from runtime import HZ, encode, stamp


def instant(runner, tick):
    return (
        datetime.fromtimestamp(runner.epoch + tick / HZ, UTC)
        .isoformat()
        .replace("+00:00", "Z")
    )


def normalize(runner, command):
    """Partners can send ISO 8601 instants. In-engine scheduling uses elapsed ticks."""
    if command.get("type") != "dispatch" or "window_utc" not in command:
        return command
    if "window" in command:
        raise ValueError("choose one arrival window")
    data = dict(command)
    start, end = (datetime.fromisoformat(text) for text in data.pop("window_utc"))
    if not start.tzinfo or not end.tzinfo or start > end:
        raise ValueError("expected ordered arrival instants with explicit zones")
    data["window"] = [
        max(0, ceil((start.timestamp() - runner.epoch) * HZ)),
        floor((end.timestamp() - runner.epoch) * HZ),
    ]
    if data["window"][1] < 0:
        raise ValueError("window ends before the network epoch")
    return data


def project(r):
    for order in r.state["calendar"]["orders"].values():
        key = order["id"]
        worker = r.state["sites"][order["site"] - 1]["technician"]
        phase = worker["state"] if order["status"] == "OnSite" else order["status"]
        marker = [order["revision"], phase]
        if r.get("work/last/" + key) == marker:
            continue
        r.put("work/last/" + key, marker)
        seq = r.get("work/sequence", 0) + 1
        event = {
            "sequence": seq,
            "utc": stamp(),
            "tick": r.tick,
            "order": order,
            "phase": phase,
            "eta_utc": instant(r, order["eta"]) if order["eta"] is not None else None,
        }
        r.db.execute("INSERT INTO work_log VALUES(?,?)", (seq, encode(event)))
        r.put("work/sequence", seq)
        r.event("service", action=phase, op=key, site=order["site"])


def changes(r, after):
    return [
        json.loads(row[0])
        for row in r.db.execute(
            "SELECT data FROM work_log WHERE sequence>? ORDER BY sequence LIMIT 100",
            (after,),
        )
    ]
