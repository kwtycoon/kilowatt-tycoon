"""OpenADR 3.1.0 VEN pilot. Single VTN program, two site resources."""

import asyncio
import math
import re
from datetime import datetime

from aiohttp import ClientError, ClientSession, ClientTimeout
from runtime import HZ

RESOURCES = ("express", "first-street")
LIMIT = "IMPORT_CAPACITY_LIMIT"


def duration(value):
    match = re.fullmatch(r"PT(?:(\d+)H)?(?:(\d+)M)?(?:(\d+(?:\.\d+)?)S)?", value)
    if not match:
        raise ValueError("expected an explicit time duration")
    seconds = sum(
        float(v or 0) * factor for v, factor in zip(match.groups(), (3600, 60, 1))
    )
    if not 0 < seconds <= 86400:
        raise ValueError("expected a positive interval of at most one day")
    return seconds


def intervals(event, program):
    """An unrecognized target or unit never becomes a network-wide limit."""
    if event["programID"] != program:
        return
    targets = event.get("targets") or []
    resources = [r for r in RESOURCES if r in targets]
    if not resources:
        return
    units = [
        d["units"]
        for d in event.get("payloadDescriptors") or []
        if d["payloadType"] == LIMIT and d["objectType"] == "EVENT_PAYLOAD_DESCRIPTOR"
    ]
    if len(units) != 1 or units[0] not in ("KW", "W"):
        return
    base = event.get("intervalPeriod") or {}
    previous = None
    for item in event.get("intervals") or []:
        period = item.get("intervalPeriod") or {}
        if any(v.get("randomizeStart") not in (None, "PT0S") for v in (base, period)):
            raise ValueError("randomized schedules are unsupported")
        if "start" in period or previous is None:
            dt = datetime.fromisoformat(period.get("start") or base["start"])
            if dt.tzinfo is None:
                raise ValueError("ambiguous start")
            start = dt.timestamp()
        else:
            start = previous
        previous = start + duration(period.get("duration") or base["duration"])
        for payload in item["payloads"]:
            if payload["type"] != LIMIT:
                continue
            (value,) = payload["values"]
            if type(value) not in (float, int) or value < 0 or not math.isfinite(value):
                raise ValueError("invalid capacity")
            for resource in resources:
                yield {
                    "resource": resource,
                    "event": event["id"],
                    "start": start,
                    "end": previous,
                    "kw": value / (1000 if units[0] == "W" else 1),
                }


def report(event, client, resource, start, steps, total):
    # Demand is the time average of measured real import. Integrate the
    # same samples for usage. Never square the interval or use the cap.
    return {
        "clientName": client,
        "eventID": event,
        "reportName": "Site import",
        "payloadDescriptors": [
            {"objectType": "REPORT_PAYLOAD_DESCRIPTOR", "payloadType": t, "units": u}
            for t, u in (("DEMAND", "KW"), ("USAGE", "KWH"))
        ],
        "resources": [
            {
                "resourceName": resource,
                "intervals": [
                    {
                        "id": 0,
                        "intervalPeriod": {
                            "start": start,
                            "duration": f"PT{steps / HZ:.6f}S",
                        },
                        "payloads": [
                            {"type": "DEMAND", "values": [total / steps]},
                            {"type": "USAGE", "values": [total / (HZ * 3600)]},
                        ],
                    }
                ],
            }
        ],
    }


class Ven:
    def __init__(self, runner, url, token, program, name="kwt-network"):
        self.runner, self.url, self.token, self.program, self.name = (
            runner,
            url.rstrip("/"),
            token,
            program,
            name,
        )
        self.windows = runner.get("adr/windows", [])
        self.active = {}
        self.samples = {}
        self.outbox = asyncio.Queue(64)
        runner.before.append(self.prepare)
        runner.listeners.append(self.observe)

    async def request(self, session, method, path, **kwargs):
        async with session.request(
            method, self.url + path, allow_redirects=False, **kwargs
        ) as response:
            if response.status not in (200, 201):
                raise ValueError("VTN returned HTTP " + str(response.status))
            return await response.json()

    async def register(self, session):
        async def ensure(path, key, body):
            rows = await self.request(
                session,
                "GET",
                path,
                params={
                    field: body[field] for field in (key, "venID") if field in body
                },
            )
            matches = [
                i
                for i in rows
                if i[key] == body[key] and i.get("venID") == body.get("venID")
            ]
            if len(matches) > 1:
                raise ValueError("ambiguous VTN registration")
            return (
                matches[0]
                if matches
                else await self.request(session, "POST", path, json=body)
            )

        ven = await ensure(
            "/vens", "venName", {"objectType": "VEN_VEN_REQUEST", "venName": self.name}
        )
        for resource in RESOURCES:
            await ensure(
                "/resources",
                "resourceName",
                {
                    "objectType": "VEN_RESOURCE_REQUEST",
                    "resourceName": resource,
                    "venID": ven["id"],
                },
            )
        programs = await self.request(
            session, "GET", "/programs", params={"targets": RESOURCES}
        )
        if not any(p["id"] == self.program for p in programs):
            raise ValueError("program not visible to this VEN")
        self.runner.event("openadr", action="Registered", direction="out")

    async def poll(self, session):
        windows = []
        for skip in range(0, 10000, 50):
            events = await self.request(
                session,
                "GET",
                "/events",
                params={
                    "targets": RESOURCES,
                    "programID": self.program,
                    "skip": skip,
                    "limit": 50,
                },
            )
            for event in events:
                windows.extend(intervals(event, self.program))
            if len(events) < 50:
                break
        else:
            raise ValueError("incomplete event list")
        self.windows = windows
        with self.runner.db:
            self.runner.put("adr/windows", windows)

    def flush(self, resource):
        sample = self.samples.pop(resource, None)
        if not sample:
            return
        if self.outbox.full():
            self.runner.event("openadr", action="Report gap", resource=resource)
            return
        self.outbox.put_nowait(
            report(
                sample["event"],
                self.name,
                resource,
                sample["start"],
                sample["n"],
                sample["sum"],
            )
        )

    def observe(self, r):
        for index, resource in enumerate(RESOURCES):
            site = r.state["sites"][index]
            previous = self.active.get(resource)
            if previous:
                sample = self.samples.setdefault(
                    resource,
                    {"start": r.timestamp(r.tick - 1), "event": previous["event"], "n": 0, "sum": 0.0},
                )
                sample["sum"] += site["grid"]["current_kw"]
                sample["n"] += 1
                if sample["n"] >= HZ * 30:
                    self.flush(resource)

    def prepare(self, r):
        now = r.instant
        for index, resource in enumerate(RESOURCES):
            previous = self.active.get(resource)
            current = min(
                (
                    w
                    for w in self.windows
                    if w["resource"] == resource and w["start"] <= now < w["end"]
                ),
                key=lambda w: w["kw"],
                default=None,
            )
            utility = r.state and r.state["sites"][index]["import_limits"]["utility"]
            applied = utility and utility["kw"]
            if (
                previous != current
                or applied != (current["kw"] if current else None)
                and (current is None or applied is None)
            ):
                self.flush(resource)
                self.active[resource] = current
                kw = current["kw"] if current else None
                until = (
                    r.tick_at(current["end"])
                    if current
                    else None
                )
                r.submit(
                    "openadr",
                    f"{resource}-{r.tick}",
                    {
                        "type": "site",
                        "site": index + 1,
                        "input": {"kind": "import", "kw": kw, "until": until},
                    },
                )
                r.event(
                    "openadr",
                    direction="in",
                    action="Import limit" if current else "Limit expired",
                    payload={
                        "targets": [resource],
                        "payloadDescriptors": [{"payloadType": LIMIT, "units": "KW"}],
                        "intervals": [{"payloads": [{"type": LIMIT, "values": [kw]}]}]
                        if current
                        else [],
                    },
                    site=index + 1,
                    kw=kw,
                )

    async def run(self):
        async with ClientSession(
            headers={"Authorization": "Bearer " + self.token},
            timeout=ClientTimeout(total=10),
        ) as session:
            registered = False
            while True:
                try:
                    if not registered:
                        await self.register(session)
                        registered = True
                    await self.poll(session)
                    while not self.outbox.empty():
                        body = self.outbox.get_nowait()
                        resource = body["resources"][0]["resourceName"]
                        site = RESOURCES.index(resource) + 1
                        try:
                            await self.request(session, "POST", "/reports", json=body)
                        except Exception:
                            self.runner.event(
                                "openadr",
                                action="Unconfirmed report",
                                site=site,
                                resource=resource,
                            )
                            raise
                        self.runner.event(
                            "openadr",
                            action="Report",
                            payload=body,
                            direction="out",
                            site=site,
                            resource=resource,
                        )
                except (
                    ClientError,
                    TimeoutError,
                    ValueError,
                    KeyError,
                    TypeError,
                    OverflowError,
                ) as exc:
                    self.runner.event(
                        "openadr", action="VTN unavailable", error=type(exc).__name__
                    )
                await asyncio.sleep(2)
