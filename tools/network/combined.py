"""Wall-clock test of one native network with all three sandbox protocols."""

import argparse
import asyncio
import contextlib
import os
import secrets
import signal
import sys
import tempfile
from pathlib import Path

from aiohttp import ClientSession, web
from aiohttp.test_utils import TestServer
from inventory import authorization
from loopback import Peer, until
from runtime import stamp

from openadr import LIMIT


async def apply_limits(peer, events, duration):
    events.append(
        {
            "programID": "pilot",
            "id": "event-1",
            "targets": ["express"],
            "payloadDescriptors": [
                {
                    "objectType": "EVENT_PAYLOAD_DESCRIPTOR",
                    "payloadType": LIMIT,
                    "units": "KW",
                }
            ],
            "intervalPeriod": {"start": stamp(), "duration": f"PT{duration}S"},
            "intervals": [{"id": 0, "payloads": [{"type": LIMIT, "values": [50]}]}],
        }
    )
    profile = {
        "evseId": 0,
        "chargingProfile": {
            "id": 17,
            "stackLevel": 100,
            "chargingProfilePurpose": "ChargingStationMaxProfile",
            "chargingProfileKind": "Absolute",
            "chargingSchedule": [
                {
                    "id": 1,
                    "chargingRateUnit": "W",
                    "chargingSchedulePeriod": [{"startPeriod": 0, "limit": 20000}],
                }
            ],
        },
    }
    await peer.request("DC-01", "SetChargingProfile", profile)


async def demo(host, directory, url, peer, events, reports):
    """Repeat the paired limit exercise without draining the network."""
    print(f"{url}  Disposable demo. Press Ctrl+C to stop.", flush=True)
    print(f"Sign in with the contents of {directory}/operator.key", flush=True)
    while host.returncode is None:
        await asyncio.sleep(35)
        if "DC-01" in peer.active:
            await apply_limits(peer, events, 30)
            await asyncio.sleep(30)
            if host.returncode is not None:
                break
            await peer.request(
                "DC-01", "ClearChargingProfile", {"chargingProfileId": 17}
            )
            events.clear()
            reports.clear()
            await asyncio.sleep(235)
        else:
            await asyncio.sleep(265)


async def exercise(path, peer, events, reports, url):
    auth = {"Authorization": "Bearer " + (path / "admin.key").read_text().strip()}
    async with ClientSession() as client:

        async def read(module):
            async with client.get(
                url + "/ocpi/2.3.0/" + module,
                headers={"Authorization": authorization("roaming")},
            ) as resp:
                resp.raise_for_status()
                return (await resp.json())["data"]

        async def state():
            async with client.get(url + "/api/snapshot", headers=auth) as resp:
                resp.raise_for_status()
                return await resp.json()

        await until(lambda: len(peer.active) == 4)
        await asyncio.sleep(1)
        assert len(await read("sessions")) == 4
        loc = await read("locations")
        assert sum(len(ev["connectors"]) for l in loc for ev in l["evses"]) == 7
        print(
            "Four confirmed OCPP 2.0.1 transactions and four active OCPI sessions",
            flush=True,
        )
        await apply_limits(peer, events, 10)
        await asyncio.sleep(4)
        edison, first = (await state())["state"]["sites"]
        assert edison["outlets"][0]["kw"] == 20 and edison["import_limit_kw"] == 50
        assert abs(edison["grid"]["current_kw"] - 50) < 0.001
        assert first["grid"]["vehicle_kw"] == 23
        await until(lambda: bool(reports), 15)
        sample = reports[0]["resources"][0]["intervals"][0]["payloads"][0]
        assert sample["type"] == "DEMAND" and abs(sample["values"][0] - 50) < 0.001
        await peer.request("DC-01", "ClearChargingProfile", {"chargingProfileId": 17})
        print(
            "50 kW site import and 20 kW outlet limit verified, untouched second site at 23 kW",
            flush=True,
        )
        # Prevent a second round of arrivals while letting plugs and cars clear.
        async with client.post(
            url + "/api/command",
            headers=auth,
            json={"revision": 1, "op": "drain", "command": {"type": "drain"}},
        ) as resp:
            resp.raise_for_status()
        await until(lambda: len(peer.finished) == 4, 290)
        records = await read("cdrs")
        assert len(records) == 4
        for cdr in records:
            uid = cdr["cdr_location"]["evse_uid"]
            assert peer.tokens[uid] == "VID:" + cdr["cdr_token"]["uid"]
            assert round(cdr["total_energy"] * 1000) == peer.finished[uid]
        snapshot = await state()
        assert snapshot["state"]["postings"] >= 4
        print(
            "Four CDRs agree with the driver tokens and terminal registers",
            peer.finished,
            "missed",
            snapshot["missed"],
            flush=True,
        )


async def run(args):
    peer = Peer("ocpp2.0.1")
    events, reports = [], []

    async def vtn(request):
        if request.headers.get("Authorization") != "Bearer utility":
            raise web.HTTPUnauthorized()
        if request.method == "POST":
            data = await request.json()
            if request.path == "/reports":
                reports.append(data)
            return web.json_response({**data, "id": "local"}, status=201)
        return web.json_response(
            {"/programs": [{"id": "pilot"}], "/events": events}.get(request.path, [])
        )

    app = web.Application()
    app.router.add_get("/ocpp/{name}", peer.handle)
    app.router.add_route("*", "/{resource}", vtn)
    async with TestServer(app) as server:
        with tempfile.TemporaryDirectory() as directory:
            env = {k: v for k, v in os.environ.items() if not k.startswith("KWT_")}
            env.update(
                KWT_CSMS_URL=str(server.make_url("/ocpp").with_scheme("ws")),
                KWT_OCPI_TOKEN="roaming",
                KWT_VTN_TOKEN="utility",
                KWT_PROGRAM_ID="pilot",
                KWT_VTN_URL=str(server.make_url("/")),
            )
            if args.demo:
                token = secrets.token_urlsafe()
                env["KWT_OCPI_TOKEN"] = token
                (Path(directory) / "ocpi.key").write_text(token + "\n")
            host = await asyncio.create_subprocess_exec(
                sys.executable,
                str(Path(__file__).with_name("server.py")),
                "--binary",
                args.binary,
                "--port",
                str(args.port if args.demo else 0),
                "--state",
                directory,
                "--mode",
                "managed",
                "--traffic-profile",
                "accelerated",
                env=env,
                stdout=asyncio.subprocess.PIPE,
            )
            try:
                line = await host.stdout.readline()
                if not line:
                    raise RuntimeError("demo server failed to start")
                url = line.decode().split()[0]
                if args.demo:
                    async with asyncio.TaskGroup() as group:
                        controller = group.create_task(
                            demo(host, directory, url, peer, events, reports)
                        )
                        status = await host.wait()
                        controller.cancel()
                    if status:
                        raise RuntimeError(f"demo server stopped with status {status}")
                    return
                await exercise(Path(directory), peer, events, reports, url)
                assert await asyncio.wait_for(host.wait(), 90) == 0
            finally:
                if host.returncode is None:
                    host.send_signal(signal.SIGINT)
                    await host.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--demo",
        action="store_true",
        help="Keep the disposable network running for browser use",
    )
    parser.add_argument("--binary", default="target/release/kwt-server")
    parser.add_argument("--port", type=int, default=8765)
    with contextlib.suppress(KeyboardInterrupt):
        asyncio.run(run(parser.parse_args()))
