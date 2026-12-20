"""Loopback-only operator console. Run one network per state directory."""

import argparse
import asyncio
import contextlib
import hmac
import json
import os
import secrets
import time
from pathlib import Path
from urllib.parse import urlsplit

import inventory
import work
from aiohttp import ClientError, ClientSession, ClientTimeout, web
from runtime import PADS, Runner
from stations import Station

from openadr import Ven

KEYS = web.AppKey("keys", dict)
STATIONS = web.AppKey("stations", dict)
SESSIONS = web.AppKey("sessions", dict)
PULL_LOCK = web.AppKey("pull_lock", asyncio.Lock)


def authorize(runner, role, command):
    if role == "viewer":
        raise web.HTTPForbidden()
    kind = command.get("type")
    if kind in ("order", "dispatch"):
        if role not in ("dispatcher", "operator", "admin"):
            raise web.HTTPForbidden()
        return
    if role not in ("operator", "admin") or (kind == "drain" and role != "admin"):
        raise web.HTTPForbidden()
    if kind in ("fleet", "drain", "contract"):
        return
    if kind != "site" or not isinstance(command.get("input"), dict):
        raise web.HTTPBadRequest()
    action = command["input"]
    capability = action.get("kind")
    if capability not in ("price", "limit", "availability", "breaker", "main_breaker", "stop", "fault", "jam"):
        raise web.HTTPForbidden()
    delegated = (
        runner.mode == "managed"
        or (command.get("site"), action.get("outlet")) == PADS["AC-03"]
    )
    if runner.mode != "local" and (
        capability in ("limit", "stop") or (capability == "availability" and delegated)
    ):
        raise web.HTTPForbidden(text="owned by CSMS")


def role_of(request):
    token = request.headers.get("Authorization", "").removeprefix("Bearer ")
    if token:
        for name, secret in request.app[KEYS].items():
            if hmac.compare_digest(token.encode(), secret.encode()):
                return name
    session = request.app[SESSIONS].get(request.cookies.get("kw_session"))
    if session and session[1] > time.monotonic():
        return session[0]
    raise web.HTTPUnauthorized()


@web.middleware
async def guard(request, handler):
    if request.host.split(":")[0] not in ("localhost", "127.0.0.1"):
        raise web.HTTPForbidden()
    if request.method != "GET":
        if (
            request.headers.get("Origin", f"http://{request.host}")
            != f"http://{request.host}"
        ):
            raise web.HTTPForbidden()
        if request.content_type != "application/json":
            raise web.HTTPUnsupportedMediaType()
    result = await handler(request)
    result.headers["Cache-Control"] = "no-store"
    result.headers["X-Content-Type-Options"] = "nosniff"
    result.headers["Content-Security-Policy"] = (
        "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'"
    )
    return result


async def login(request):
    try:
        data = await request.json()
    except ValueError:
        raise web.HTTPBadRequest() from None
    key = data.get("key") if isinstance(data, dict) else None
    if isinstance(key, str):
        for role, secret in request.app[KEYS].items():
            if hmac.compare_digest(key.encode(), secret.encode()):
                value = secrets.token_urlsafe(32)
                sessions = request.app[SESSIONS]
                sessions[value] = (role, time.monotonic() + 8 * 3600)
                if len(sessions) > 128:
                    sessions.pop(next(iter(sessions)))
                response = web.json_response({"role": role})
                response.set_cookie(
                    "kw_session",
                    value,
                    httponly=True,
                    samesite="Strict",
                    max_age=8 * 3600,
                )
                return response
    raise web.HTTPUnauthorized()


async def logout(request):
    request.app[SESSIONS].pop(request.cookies.get("kw_session"), None)
    response = web.json_response({})
    response.del_cookie("kw_session")
    return response


async def snapshot(request):
    role = role_of(request)
    r = request.app[inventory.RUNNER]
    try:
        after = int(request.query.get("after", "0"))
    except ValueError:
        raise web.HTTPBadRequest() from None
    return web.json_response(
        {
            "role": role,
            "mode": r.mode,
            "can_import": role == "admin" and bool(os.getenv("KWT_IMPORT_URL")),
            "protocol": next(
                (s.protocol for s in request.app[STATIONS].values()), None
            ),
            "utc": r.utc,
            "sequence": r.seq,
            "epoch": r.epoch,
            "revision": 1,
            "tick": r.tick,
            "state": r.state,
            "lag": r.lag,
            "stale": time.monotonic() - r.last > 1,
            "missed": r.missed,
            "refresh": after > r.seq
            or bool(r.feed and after < r.feed[0]["sequence"] - 1),
            "feed": [event for event in r.feed if event["sequence"] > after],
            "peers": {
                k: {
                    "online": v.online,
                    "state": v.tx.get("state"),
                    "transaction": v.tx.get("transaction"),
                    "driver_token": v.tx.get("token"),
                    "start_call": v.tx.get("start_call"),
                }
                for k, v in request.app[STATIONS].items()
            },
        }
    )


async def metadata(request):
    role_of(request)
    return web.json_response(request.app[inventory.RUNNER].meta)


async def command(request):
    role = role_of(request)
    r = request.app[inventory.RUNNER]
    if time.monotonic() - r.last > 1:
        raise web.HTTPServiceUnavailable(text="runner stalled")
    try:
        body = await request.json()
        if body["revision"] != 1:
            raise ValueError("stale configuration")
        authorize(r, role, body["command"])
        future = r.submit(role, body["op"], work.normalize(r, body["command"]))
    except (KeyError, TypeError, AttributeError, ValueError) as exc:
        raise web.HTTPBadRequest(text=str(exc)) from None
    try:
        result = await asyncio.wait_for(asyncio.shield(future), 2)
    except TimeoutError:
        return web.json_response({"op": body["op"], "pending": True}, status=202)
    return web.json_response(result, status=409 if result["reason"] else 200)


async def service_changes(request):
    if role_of(request) not in ("dispatcher", "operator", "admin"):
        raise web.HTTPForbidden()
    try:
        after = int(request.query.get("after", 0))
        if not 0 <= after < 2**63:
            raise ValueError()
    except ValueError:
        raise web.HTTPBadRequest() from None
    return web.json_response(work.changes(request.app[inventory.RUNNER], after))


async def reconcile(request):
    if role_of(request) != "admin":
        raise web.HTTPForbidden()
    try:
        data = await request.json()
        station = request.app[STATIONS][data["station"]]
        station.reconcile(data["start_call"], data["transaction"])
    except (ValueError, KeyError, TypeError):
        raise web.HTTPConflict(text="invalid reconciliation") from None
    return web.json_response({"state": station.tx["state"]})


async def import_locations(request):
    if role_of(request) != "admin":
        raise web.HTTPForbidden()
    url = os.getenv("KWT_IMPORT_URL")
    if not url:
        raise web.HTTPConflict(text="no partner configured")
    async with (
        request.app[PULL_LOCK],
        ClientSession(timeout=ClientTimeout(total=15)) as client,
    ):
        r = request.app[inventory.RUNNER]
        token = os.environ["KWT_IMPORT_TOKEN"]
        try:
            catalog = await inventory.pull(r, client, url, token)
            if tariffs := os.getenv("KWT_IMPORT_TARIFFS_URL"):
                if urlsplit(tariffs)[:2] != urlsplit(url)[:2]:
                    raise ValueError("partner origin mismatch")
                rates = await inventory.pull(r, client, tariffs, token, tariffs=True)
                catalog["tariffs"] = rates["rows"]
        except (ClientError, TimeoutError, ValueError, KeyError, TypeError) as exc:
            r.event("ocpi", action="Import incomplete", error=type(exc).__name__)
            raise web.HTTPBadGateway(
                text="Partner import incomplete. Retry to resume."
            ) from None
        r.event("ocpi", action="Staged Locations")
    return web.json_response(catalog)


def application(runner, keys, stations, partner=None):
    app = web.Application(middlewares=[guard], client_max_size=16384)
    app[inventory.RUNNER] = runner
    app[KEYS] = keys
    app[SESSIONS] = {}
    app[STATIONS] = stations
    app[inventory.PARTNER] = partner
    app[PULL_LOCK] = asyncio.Lock()
    app.router.add_post("/login", login)
    app.router.add_post("/logout", logout)
    app.router.add_get("/api/snapshot", snapshot)
    app.router.add_get("/api/maps", metadata)
    app.router.add_post("/api/command", command)
    app.router.add_get("/api/service", service_changes)
    app.router.add_post("/api/import", import_locations)
    app.router.add_post("/api/reconcile", reconcile)
    if partner:
        inventory.routes(app)

    async def files(request):
        path = "dashboard.js" if request.path == "/dashboard.js" else "index.html"
        return web.FileResponse(Path(__file__).with_name(path))

    assets = Path(__file__).resolve().parents[2] / "assets"
    for name in (
        "js/protocol_model.js",
        "js/protocol_feed.js",
        "js/kwwhat_report.js",
        "css/protocol_feed.css",
    ):

        async def static(request, asset=assets / name):
            return web.FileResponse(asset)

        app.router.add_get("/" + name, static)

    app.router.add_get("/", files)
    app.router.add_get("/dashboard.js", files)
    return app


def credentials(path):
    keys = {}
    for role in ("admin", "operator", "dispatcher", "viewer"):
        key = os.getenv("KWT_" + role.upper() + "_KEY")
        if not key:
            file = path / (role + ".key")
            if not file.exists():
                with open(
                    file, "x", opener=lambda name, flags: os.open(name, flags, 0o600)
                ) as f:
                    f.write(secrets.token_urlsafe(32) + "\n")
            key = file.read_text().strip()
        if len(key) < 16 or key in keys.values():
            raise ValueError("use distinct access keys at least 16 characters long")
        keys[role] = key
    return keys


async def serve(args):
    backend = os.getenv("KWT_CSMS_URL") if args.mode != "local" else None
    if bool(os.getenv("KWT_IMPORT_URL")) != bool(os.getenv("KWT_IMPORT_TOKEN")):
        raise ValueError("set both KWT_IMPORT_URL and KWT_IMPORT_TOKEN")
    if args.remote_start and not backend:
        raise ValueError("--remote-start requires a connected mode")
    if args.mode != "local":
        u = urlsplit(backend or "")
        if u.scheme != "wss" and not (
            u.scheme == "ws" and u.hostname in ("localhost", "127.0.0.1")
        ):
            raise ValueError("configure KWT_CSMS_URL for WSS or a loopback WebSocket")
        if not u.hostname or u.username or u.password or u.query or u.fragment:
            raise ValueError("use a server-side token, never credentials in the URL")
    vtn = os.getenv("KWT_VTN_URL")
    if vtn:
        endpoint = urlsplit(vtn)
        if (
            not endpoint.hostname
            or endpoint.username
            or endpoint.password
            or endpoint.query
            or endpoint.fragment
        ):
            raise ValueError("invalid VTN endpoint")
        if endpoint.scheme != "https" and not (
            endpoint.scheme == "http"
            and endpoint.hostname in ("127.0.0.1", "localhost")
        ):
            raise ValueError("configure KWT_VTN_URL for HTTPS or loopback")
    identity = [
        backend,
        args.remote_start,
        args.protocol if backend else None,
        vtn,
        os.getenv("KWT_PROGRAM_ID"),
        bool(os.getenv("KWT_OCPI_TOKEN")),
    ]
    runner = Runner(args.binary, args.state, args.mode, json.dumps(identity))
    tasks = []
    try:
        await runner.start(traffic_profile=args.traffic_profile)
        runner.listeners.append(work.project)
        stations = (
            {n: Station(runner, n, args.protocol, args.remote_start) for n in PADS}
            if backend
            else {}
        )
        ven = (
            Ven(runner, vtn, os.environ["KWT_VTN_TOKEN"], os.environ["KWT_PROGRAM_ID"])
            if vtn
            else None
        )
        if os.getenv("KWT_OCPI_TOKEN"):
            runner.listeners.append(inventory.project)
        await runner.step()
        token = os.getenv("KWT_CSMS_BEARER")
        async with ClientSession(
            headers={"Authorization": "Bearer " + token} if token else {}
        ) as client:
            app = application(
                runner, credentials(args.state), stations, os.getenv("KWT_OCPI_TOKEN")
            )
            http = web.AppRunner(app, access_log=None)
            await http.setup()
            await web.TCPSite(http, "127.0.0.1", args.port).start()
            print(
                f"http://127.0.0.1:{http.addresses[0][1]}  Access keys in {args.state}",
                flush=True,
            )
            tasks = [
                asyncio.create_task(s.connect(client, backend))
                for s in stations.values()
            ]
            if ven:
                tasks.append(asyncio.create_task(ven.run()))

            def drained():
                return (
                    runner.state["draining"]
                    and not runner.pending
                    and not runner.state["calendar"]["active"]
                    and all(not site["visits"] for site in runner.state["sites"])
                    and all(not station.tx for station in stations.values())
                )

            try:
                await runner.drive(drained)
            finally:
                await http.cleanup()
                for task in tasks:
                    task.cancel()
                await asyncio.gather(*tasks, return_exceptions=True)
    finally:
        await runner.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--binary", type=Path, default=Path("target/release/kwt-server")
    )
    parser.add_argument("--state", type=Path, default=Path.home() / ".kwt-network")
    parser.add_argument(
        "--mode", choices=["local", "hybrid", "managed"], default="local"
    )
    parser.add_argument(
        "--protocol", choices=["ocpp2.0.1", "ocpp1.6"], default="ocpp2.0.1"
    )
    parser.add_argument(
        "--remote-start",
        action="store_true",
        help="wait for a CSMS start request after fitting",
    )
    parser.add_argument(
        "--traffic-profile", choices=["realistic", "accelerated"], default="realistic",
        help="arrival profile for a new state directory",
    )
    parser.add_argument("--port", type=int, default=8765)
    with contextlib.suppress(KeyboardInterrupt):
        asyncio.run(serve(parser.parse_args()))
