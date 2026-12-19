"""OCPI 2.3.0 Locations projection and separate, read-only import staging."""

import hmac
import uuid
from base64 import b64encode
from datetime import UTC, datetime
from urllib.parse import urljoin, urlsplit

import roaming
from aiohttp import web
from runtime import PADS, ZONES, Runner

RUNNER = web.AppKey("runner", Runner)
PARTNER = web.AppKey("partner", str)

STANDARD = {"Ccs1": "IEC_62196_T1_COMBO", "Nacs": "SAE_J3400", "J1772": "IEC_62196_T1"}
# Synthetic addresses and nominal electrical ratings for the two test sites.
LOCATIONS = [
    ("express", "Edison", "40.518700", "-74.412100"),
    ("first-street", "Santa Clarita", "34.391700", "-118.542600"),
]


def authorization(token):
    return "Token " + b64encode(token.encode()).decode()


def project(runner):
    previous = runner.get("locations", {})
    changed = False
    now = runner.utc
    for i, site in enumerate(runner.state["sites"]):
        key, city, lat, lon = LOCATIONS[i]
        loc = previous.setdefault(
            key,
            {
                "country_code": "US",
                "party_id": "KWT",
                "id": key,
                "publish": False,
                "name": site["name"],
                "address": "Simulation site",
                "city": city,
                "country": "USA",
                "coordinates": {"latitude": lat, "longitude": lon},
                "time_zone": ZONES[i],
                "evses": [],
                "last_updated": now,
            },
        )
        previous_tariff = runner.get("tariffs/" + key)
        rate = roaming.tariff(key, site["price"], now)
        if not previous_tariff or previous_tariff["elements"] != rate["elements"]:
            runner.put("tariffs/" + key, rate)
            runner.event(
                "ocpi",
                site=site["id"],
                action="Tariff changed",
                object_type="Tariff",
                payload=rate,
            )
        evses = {ev["uid"]: ev for ev in loc["evses"]}
        for uid, (site_id, index) in PADS.items():
            if site_id != site["id"]:
                continue
            u = site["outlets"][index]
            if u["active_fault"]:
                status = "OUTOFORDER"
            elif u["disabled"]:
                status = "INOPERATIVE"
            elif u["charging"]:
                status = "CHARGING"
            elif u["engaged"] is not None:
                status = "BLOCKED"
            else:
                status = "AVAILABLE"
            if uid not in evses:
                ac = uid.startswith("AC")
                connectors = [
                    {
                        "id": str(n + 1),
                        "standard": STANDARD[lead],
                        "format": "CABLE",
                        "tariff_ids": [key],
                        "power_type": "AC_1_PHASE" if ac else "DC",
                        "max_voltage": 240 if ac else 1000,
                        "max_amperage": 48 if ac else 375,
                        "max_electric_power": round(u["rating"] * 1000),
                        "last_updated": now,
                    }
                    for n, lead in enumerate(u["leads"])
                ]
                evses[uid] = {
                    "uid": uid,
                    "evse_id": "US*KWT*E" + uid.replace("-", ""),
                    "connectors": connectors,
                    "last_updated": now,
                }
                loc["evses"].append(evses[uid])
            ev = evses[uid]
            if ev.get("status") != status:
                ev.update(status=status, last_updated=now)
                loc["last_updated"] = now
                runner.event(
                    "ocpi",
                    site=site_id,
                    station=uid,
                    action=status,
                    object_type="EVSE",
                    payload={**ev, "evse_uid": uid},
                )
                changed = True
            roaming.project(runner, loc, ev, site, u, now)
    if changed:
        runner.put("locations", previous)


def envelope(request, data, **headers):
    for name in ("X-Request-ID", "X-Correlation-ID"):
        headers[name] = request.headers.get(name, str(uuid.uuid4()))
    return web.json_response(
        {"data": data, "status_code": 1000, "timestamp": request.app[RUNNER].utc}, headers=headers
    )


def routes(app):
    app.router.add_get("/ocpi/versions", discover)
    app.router.add_get("/ocpi/2.3.0", discover)
    app.router.add_get("/ocpi/2.3.0/credentials", discover)
    for suffix in (
        "",
        "/{location}",
        "/{location}/{evse}",
        "/{location}/{evse}/{connector}",
    ):
        app.router.add_get("/ocpi/2.3.0/locations" + suffix, locations)
    for suffix in ("", "/{object}"):
        app.router.add_get(
            "/ocpi/2.3.0/{module:tariffs|sessions|cdrs}" + suffix, objects
        )


def authenticate(request):
    token = request.app[PARTNER]
    if not token or not hmac.compare_digest(
        request.headers.get("Authorization", ""), authorization(token)
    ):
        raise web.HTTPUnauthorized()
    for direction, party in [("to", roaming.OWNER), ("from", roaming.PARTNER)]:
        for field, value in party.items():
            name = f"OCPI-{direction}-" + field.replace("_", "-")
            if request.headers.get(name, value).upper() != value:
                raise web.HTTPForbidden()


async def discover(request):
    authenticate(request)
    base = str(request.url.origin()) + "/ocpi/"
    version = "2.3.0"
    if request.path.endswith("/versions"):
        return envelope(request, [{"version": version, "url": base + version}])
    if request.path.endswith("/credentials"):
        return envelope(
            request,
            {
                "token": request.app[PARTNER],
                "url": base + "versions",
                "roles": [
                    dict(
                        **roaming.OWNER,
                        role="CPO",
                        business_details={"name": "Kilowatt Tycoon"},
                    )
                ],
            },
        )
    endpoints = [
        {"identifier": m, "role": "SENDER", "url": base + version + "/" + m}
        for m in ("credentials", "locations", "tariffs", "sessions", "cdrs")
    ]
    return envelope(request, {"version": version, "endpoints": endpoints})


async def objects(request):
    authenticate(request)
    module = request.match_info["module"]
    items = {s["id"]: s for s in request.app[RUNNER].items(module + "/")}
    if "object" in request.match_info:
        obj = items.get(request.match_info["object"])
        if not obj:
            raise web.HTTPNotFound()
        return envelope(request, obj)
    return page(request, items)


async def locations(request):
    authenticate(request)
    items = request.app[RUNNER].get("locations", {})
    path = request.match_info
    if "location" in path:
        try:
            data = items[path["location"]]
            if "evse" in path:
                data = next(e for e in data["evses"] if e["uid"] == path["evse"])
            if "connector" in path:
                data = next(
                    c for c in data["connectors"] if c["id"] == path["connector"]
                )
        except (KeyError, StopIteration):
            raise web.HTTPNotFound() from None
        return envelope(request, data)
    return page(request, items)


def utc(value):
    dt = datetime.fromisoformat(value)
    if dt.tzinfo is None:
        return dt.replace(tzinfo=UTC)
    if dt.utcoffset().total_seconds():
        raise ValueError("expected UTC")
    return dt


def page(request, items):
    try:
        q = request.query
        offset, limit = int(q.get("offset", 0)), min(int(q.get("limit", 100)), 100)
        if offset < 0 or limit <= 0:
            raise ValueError()
        since = utc(q["date_from"]) if "date_from" in q else None
        end = utc(q["date_to"]) if "date_to" in q else None
        data = []
        for key in sorted(items):
            updated = utc(items[key]["last_updated"])
            if (not since or since <= updated) and (not end or updated < end):
                data.append(items[key])
    except (ValueError, TypeError):
        raise web.HTTPBadRequest(text="invalid cursor or time range") from None
    headers = {"X-Total-Count": str(len(data)), "X-Limit": str(limit)}
    if offset + limit < len(data):
        headers["Link"] = (
            f'<{request.url.update_query(offset=offset + limit, limit=limit)}>; rel="next"'
        )
    return envelope(request, data[offset : offset + limit], **headers)


def stage(rows, locations):
    """Merge partial pages by owner, Location, EVSE and connector identity."""
    for loc in locations:
        for ev in loc.get("evses", []):
            for c in ev["connectors"]:
                ids = [
                    loc["country_code"],
                    loc["party_id"],
                    loc["id"],
                    ev["uid"],
                    c["id"],
                ]
                if not all(isinstance(s, str) and s and "/" not in s for s in ids):
                    raise ValueError("ambiguous identifier")
                key = "/".join(ids).upper()
                existing = rows.get(key, {})
                stamp_at = max(utc(x["last_updated"]) for x in (loc, ev, c))
                if existing and stamp_at < utc(existing["updated"]):
                    continue
                power = c.get("max_electric_power")
                standard = c["standard"]
                model = {
                    ("IEC_62196_T1", 11500): "L2",
                    ("SAE_J3400", 11500): "L2Nacs",
                    ("IEC_62196_T1_COMBO", 150000): "DCFC150",
                    ("SAE_J3400", 150000): "DCFC150Nacs",
                }.get((standard, power))
                conflict = existing.get("conflict", False) or bool(
                    existing and existing["model"] != model
                )
                rows[key] = {
                    "ids": ids,
                    "model": model,
                    "updated": stamp_at.isoformat(),
                    "status": ev["status"],
                    "connector": c,
                    "tariffs": c.get("tariff_ids", []),
                    "assumptions": existing.get("assumptions", {}),
                    "conflict": conflict,
                }


def stage_tariffs(rows, items):
    for item in items:
        key = "/".join([item["country_code"], item["party_id"], item["id"]]).upper()
        if key in rows and utc(rows[key]["last_updated"]) > utc(item["last_updated"]):
            continue
        rows[key] = item


async def pull(runner, session, url, token, *, tariffs=False):
    """An explicitly configured partner only. Never forward auth to another origin."""
    source = urlsplit(url)
    if source.scheme != "https" and not (
        source.scheme == "http" and source.hostname in ("127.0.0.1", "localhost")
    ):
        raise ValueError("use HTTPS or loopback")
    if not source.hostname or source.username or source.password or source.fragment:
        raise ValueError("partner URL must not contain credentials")
    key = ("rates/" if tariffs else "import/") + url
    catalog = runner.get(key, {"rows": {}, "cursor": None})
    pending = catalog.get("pending")
    if not pending:
        from yarl import URL

        end = runner.utc
        start = URL(url).update_query(date_to=end)
        if catalog["cursor"]:
            start = start.update_query(date_from=catalog["cursor"])
        pending = {"next": str(start), "end": end, "rows": dict(catalog["rows"])}
    seen = set()
    while pending["next"]:
        page = pending["next"]
        if urlsplit(page)[:2] != source[:2] or page in seen or len(seen) >= 1000:
            raise ValueError("untrusted or looping pagination link")
        seen.add(page)
        headers = {
            "Authorization": authorization(token),
            "X-Request-ID": str(uuid.uuid4()),
            "X-Correlation-ID": str(uuid.uuid4()),
        }
        async with session.get(
            page, headers=headers, allow_redirects=False
        ) as response:
            if response.status != 200:
                raise ValueError(f"partner returned HTTP {response.status}")
            body = await response.json()
            if body["status_code"] != 1000:
                raise ValueError("partner rejected pull")
            (stage_tariffs if tariffs else stage)(pending["rows"], body["data"])
            link = response.links.get("next")
            next_page = urljoin(page, str(link["url"])) if link else None
            if next_page and (
                urlsplit(next_page)[:2] != source[:2] or next_page in seen
            ):
                raise ValueError("untrusted pagination link")
            pending["next"] = next_page
        with runner.db:
            if pending["next"]:
                catalog["pending"] = pending
            else:
                catalog = {"rows": pending["rows"], "cursor": pending["end"]}
            runner.put(key, catalog)
    return catalog
