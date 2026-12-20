"""Exercise the private network over five real OCPP sockets on localhost."""

import asyncio
import json
import sys
import tempfile
import uuid
from pathlib import Path

from aiohttp import ClientSession, web
from runtime import PADS, Runner, stamp
from stations import Station


class Peer:
    def __init__(self, protocol):
        self.protocol = protocol
        self.sequence = {}
        self.authorized = True
        self.connections = {}
        self.active = {}
        self.meters = {}
        self.finished = {}
        self.tokens = {}
        self.pending = {}
        self.actions = []
        self.replies = {}
        self.unanswered = ()

    async def exchange(self, station, action, data):
        uid = str(uuid.uuid4())
        future = self.pending[uid] = asyncio.get_running_loop().create_future()
        await self.connections[station].send_json([2, uid, action, data])
        return await asyncio.wait_for(future, 10)

    async def request(self, station, action, data):
        response = await self.exchange(station, action, data)
        if response != {"status": "Accepted"}:
            raise AssertionError((action, response))

    async def handle(self, request):
        name = request.match_info["name"]
        socket = web.WebSocketResponse(protocols=(self.protocol,))
        await socket.prepare(request)
        self.connections[name] = socket
        try:
            async for message in socket:
                data = json.loads(message.data)
                code, uid = data[:2]
                if code != 2:
                    self.pending.pop(uid).set_result(data[2])
                    continue
                if uid in self.replies:
                    # Its answer was lost with the connection.
                    await socket.send_json([3, uid, self.replies[uid]])
                    continue
                action, payload = data[2:]
                self.actions.append((name, action))
                reply = {}
                if action == "BootNotification":
                    reply = {
                        "status": "Accepted",
                        "currentTime": stamp(),
                        "interval": 30,
                    }
                elif action == "Heartbeat":
                    reply = {"currentTime": stamp()}
                elif action == "Authorize":
                    reply = {
                        "idTokenInfo"
                        if self.protocol == "ocpp2.0.1"
                        else "idTagInfo": {
                            "status": "Accepted" if self.authorized else "Blocked"
                        }
                    }
                elif action == "TransactionEvent":
                    tx = payload["transactionInfo"]["transactionId"]
                    assert payload["evse"]["id"] == 1
                    if payload["eventType"] == "Started":
                        assert name not in self.active
                        self.tokens[name] = payload["idToken"]["idToken"]
                        self.active[name] = tx
                        self.meters[name] = []
                        self.sequence[name] = 0
                        reply = {"idTokenInfo": {"status": "Accepted"}}
                    assert (
                        self.active[name] == tx
                        and self.sequence[name] == payload["seqNo"]
                    )
                    self.sequence[name] += 1
                    self.meters[name].append(
                        payload["meterValue"][0]["sampledValue"][0]["value"]
                    )
                    if payload["eventType"] == "Ended":
                        self.active.pop(name)
                        self.finished[name] = self.meters[name][-1]
                elif action == "StartTransaction":
                    assert name not in self.active
                    self.tokens[name] = payload["idTag"]
                    tx = len(self.actions)
                    self.active[name] = tx
                    self.meters[name] = [payload["meterStart"]]
                    reply = {"transactionId": tx, "idTagInfo": {"status": "Accepted"}}
                elif action == "MeterValues":
                    assert self.active[name] == payload["transactionId"]
                    self.meters[name].append(
                        int(payload["meterValue"][0]["sampledValue"][0]["value"])
                    )
                elif action == "StopTransaction":
                    assert self.active.pop(name) == payload["transactionId"]
                    self.finished[name] = payload["meterStop"]
                    self.meters[name].append(payload["meterStop"])
                else:
                    assert action == "StatusNotification", action
                self.replies[uid] = reply
                if action not in self.unanswered:
                    await socket.send_json([3, uid, reply])
        finally:
            self.connections.pop(name, None)
        return socket


async def until(test, seconds=60):
    async with asyncio.timeout(seconds):
        while not test():
            await asyncio.sleep(0.05)


async def exercise(runner, peer, stations):
    await until(lambda: all(s.online for s in stations.values()))
    print("All five stations registered", flush=True)
    await until(
        lambda: (
            len(peer.active) == 4
            and all(stations[n].unit["kw"] > 0 for n in peer.active)
        )
    )
    print("Four simultaneous transactions", flush=True)
    await asyncio.sleep(60)

    async def switch(value):
        data = (
            {"operationalStatus": value}
            if modern
            else {"connectorId": 0, "type": value}
        )
        await peer.request("AC-03", "ChangeAvailability", data)

    def readings():
        assert sum(stations[n].unit["kw"] for n in ("AC-01", "AC-02")) == 23
        return [round(stations[n].unit["kw"], 2) for n in ("DC-01", "DC-02")]

    modern = peer.protocol == "ocpp2.0.1"
    before = readings()
    profile = {
        "chargingProfileId": 17,
        "stackLevel": 100,
        "chargingProfilePurpose": "ChargePointMaxProfile",
        "chargingProfileKind": "Absolute",
        "chargingSchedule": {
            "chargingRateUnit": "W",
            "chargingSchedulePeriod": [{"startPeriod": 0, "limit": 20000}],
        },
    }
    if modern:
        profile = {
            "id": 17,
            "stackLevel": 100,
            "chargingProfilePurpose": "ChargingStationMaxProfile",
            "chargingProfileKind": "Absolute",
            "chargingSchedule": [dict(id=1, **profile["chargingSchedule"])],
        }
        data = {"evseId": 0, "chargingProfile": profile}
    else:
        data = {"connectorId": 0, "csChargingProfiles": profile}
    await peer.request("DC-01", "SetChargingProfile", data)
    await switch("Inoperative")
    assert stations["AC-03"].unit["disabled"]
    limited = readings()
    assert limited[0] == 20 and limited[1] > before[1]
    await peer.request(
        "DC-01", "ClearChargingProfile", {"chargingProfileId" if modern else "id": 17}
    )
    await switch("Operative")
    assert not stations["AC-03"].unit["disabled"]
    assert readings() == before
    print("DC kW", before, limited, readings(), flush=True)
    await runner.submit("test", "stop-script", {"type": "drain"})
    await until(lambda: len(peer.finished) == 4, 240)
    for name, readings in peer.meters.items():
        assert len(readings) > 2 and readings == sorted(readings)
        assert readings[-1] == round(stations[name].unit["wh"])
    assert runner.state["postings"] >= 4
    print("Reconciled final Wh", peer.finished, "missed", runner.missed, flush=True)


async def main(binary, protocol):
    peer = Peer(protocol)
    app = web.Application()
    app.router.add_get("/{name}", peer.handle)
    server = web.AppRunner(app)
    await server.setup()
    await web.TCPSite(server, "127.0.0.1", 0).start()
    url = f"ws://127.0.0.1:{server.addresses[0][1]}"
    with tempfile.TemporaryDirectory() as path:
        client = ClientSession()
        runner = Runner(binary, path, "hybrid", url)
        tasks = []
        try:
            await runner.start(traffic_profile="accelerated")
            await runner.step()
            stations = {name: Station(runner, name, protocol) for name in PADS}
            tasks = [asyncio.create_task(runner.drive())]
            tasks.extend(
                asyncio.create_task(s.connect(client, url)) for s in stations.values()
            )
            await exercise(runner, peer, stations)
        finally:
            for task in tasks:
                task.cancel()
            for result in await asyncio.gather(*tasks, return_exceptions=True):
                if isinstance(result, Exception):
                    print("Task failed", result, file=sys.stderr)
            await client.close()
            await runner.close()
            await server.cleanup()


if __name__ == "__main__":
    asyncio.run(
        main(
            Path(
                sys.argv[1] if len(sys.argv) > 1 else "target/release/kwt-server"
            ),
            sys.argv[2] if len(sys.argv) > 2 else "ocpp2.0.1",
        )
    )
