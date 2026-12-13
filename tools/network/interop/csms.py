"""Local controller for EVerest's unmodified central systems.

The pipe launches management calls. Every OCPP frame, including the response
to a management call, travels over the station's negotiated WebSocket.
"""

import asyncio
from dataclasses import asdict
from importlib.metadata import version
import json
import logging
import sys
from pathlib import Path
import subprocess

from ocpp import v16, v201
from ocpp.charge_point import camel_to_snake_case
from websockets.exceptions import ConnectionClosed
from websockets.legacy.server import serve

checkout = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(checkout))

from central_systems.central_system_v16 import ChargePoint16
from central_systems.central_system_v201 import ChargePoint201

implementations = {
    "ocpp1.6": (ChargePoint16, v16.call),
    "ocpp2.0.1": (ChargePoint201, v201.call),
}


def answer(result):
    print(json.dumps(result), flush=True)


async def main():
    logging.disable(logging.INFO)
    stations = {}

    async def connect(socket):
        endpoint = socket.path.removeprefix("/")
        cls, actions = implementations[socket.subprotocol]
        station = cls(endpoint, socket, iso15118_certs=None)
        stations[endpoint] = (station, actions)
        try:
            await station.start()
        except ConnectionClosed:
            pass
        finally:
            if stations.get(endpoint, (None,))[0] is station:
                del stations[endpoint]

    async with serve(connect, "127.0.0.1", 0, subprotocols=list(implementations)) as server:
        revision = subprocess.check_output(
            ["git", "-C", checkout, "rev-parse", "HEAD"], text=True
        ).strip()
        answer({"port": server.sockets[0].getsockname()[1], "revision": revision, "ocpp": version("ocpp")})
        while line := await asyncio.to_thread(sys.stdin.readline):
            request = json.loads(line)
            station, actions = stations[request["endpoint"]]
            action = getattr(actions, request["action"])
            payload = action(**camel_to_snake_case(request["payload"]))
            result = await asyncio.wait_for(station.call(payload, suppress=False), timeout=10)
            answer(asdict(result))


if __name__ == "__main__":
    asyncio.run(main())
