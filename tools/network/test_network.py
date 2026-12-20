"""Integration tests with the real native host and disposable local peers."""

import asyncio
import os
import tempfile
import time
from datetime import UTC, datetime
from pathlib import Path
from unittest import IsolatedAsyncioTestCase, TestCase
from unittest.mock import patch

import inventory
import work
from aiohttp import ClientSession, web
from aiohttp.test_utils import TestClient, TestServer
from loopback import Peer, until
from runtime import CHECKPOINT_INTERVAL, HZ, Runner, configs, stamp
from server import application, credentials
from stations import Station, ceiling

import openadr

BINARY = Path(os.environ.get("KWT_BINARY", "target/debug/kwt-server")).resolve()
SHIFT_NOON = int(datetime(2026, 1, 1, 12, tzinfo=UTC).timestamp())


def action(kind, site=1, **params):
    return {"type": "site", "site": site, "input": dict(kind=kind, **params)}


def drive_from_current_tick(r):
    """Pace the next tick from the replay boundary, regardless of wall-clock UTC."""
    base_ms = r.clock["next_tick_ms"] - time.monotonic_ns() // 1_000_000
    return r.drive(now_ms=lambda: base_ms + time.monotonic_ns() // 1_000_000)


class Network(IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name)
        self.r = None

    async def asyncTearDown(self):
        if self.r:
            await self.r.close()

    async def boot(self, mode="local", initial=None, epoch=None):
        if self.r:
            await self.r.close()
        self.r = Runner(BINARY, self.path, mode)
        await self.r.start(initial, traffic_profile="accelerated", epoch=epoch)
        return self.r

    async def test_dispatch_eta_round_trips_at_subsecond_tick_boundaries(self):
        r = await self.boot()
        for tick in (0, 1, 2, 3, 29, 30, 31, 86_400 * HZ + 1):
            eta = work.instant(r, tick)
            command = work.normalize(r, {"type": "dispatch", "window_utc": [eta, eta]})
            self.assertEqual(command["window"], [tick, tick])
        with self.assertRaises(ValueError):
            before = work.instant(r, -1)
            work.normalize(r, {"type": "dispatch", "window_utc": [before, before]})

    async def test_live_clock_catchup_and_repeated_local_hour(self):
        epoch = int(datetime(2026, 11, 1, 5, 59, 59, tzinfo=UTC).timestamp())
        r = await self.boot(epoch=epoch)
        self.assertEqual(r.utc, "2026-11-01T05:59:59Z")
        await r.drive(lambda: r.tick == HZ, now_ms=lambda: (epoch + 1) * 1000)
        self.assertEqual(r.utc, "2026-11-01T06:00:00Z")
        self.assertEqual(r.state["sites"][0]["utc_offset_seconds"], -5 * 3600)
        self.assertEqual(r.state["sites"][0]["local_seconds"], 3600)
        self.assertEqual(r.feed[-1]["utc"], r.utc)
        self.assertEqual(r.state["sites"][1]["utc_offset_seconds"], -7 * 3600)
        r = await self.boot()
        self.assertEqual(r.epoch, epoch)
        self.assertEqual(r.tick, HZ)
        # Move backwards, hold time, then deliver a late wake.
        times = iter([epoch * 1000, (epoch + 1) * 1000])
        async def wait(_):
            self.assertEqual(r.tick, HZ)
        with patch("runtime.asyncio.sleep", wait):
            await r.drive(lambda: r.tick == HZ + 1,
                          now_ms=lambda: next(times, (epoch + 2) * 1000))
        self.assertEqual(r.utc, "2026-11-01T06:00:00.033Z")
        east, west = r.state["sites"]
        self.assertAlmostEqual(east["local_seconds"], 3600 + 1 / HZ)
        self.assertAlmostEqual(west["local_seconds"], 23 * 3600 + 1 / HZ)
        self.assertEqual(east["utc_offset_seconds"], -5 * 3600)
        self.assertEqual(r.clock["next_tick_ms"], (epoch + 1) * 1000 + 67)
        resumed = await self.boot()
        self.assertEqual(resumed.state, r.state)

    async def test_replay_ownership_and_input_identity(self):
        epoch = int(time.time())
        conf = configs("local", epoch, "accelerated")
        conf[0]["utc_offset_seconds"] = 86400 - 24 - epoch % 86400
        r = await self.boot(initial=conf, epoch=epoch)
        with self.assertRaises(RuntimeError):
            Runner(BINARY, self.path)
        cost = action("price", price=0.48)
        command = r.submit("operator", "one", cost)
        self.assertIs(command, r.submit("operator", "one", cost))
        with self.assertRaises(ValueError):
            r.submit("operator", "one", action("price", price=0.22))
        await r.step()
        reply = await command
        phases = []
        for seconds in (4, 17, 28):
            await r.replay(seconds * HZ, [])
            await r.step()
            expected = r.state
            phases.append(expected["sites"][0]["visits"]["visit-00000"]["stage"])
            r = await self.boot()
            self.assertEqual(r.state, expected)
            self.assertEqual(await r.submit("operator", "one", cost), reply)
        self.assertEqual(phases[0], "drive")
        self.assertIn(
            phases[1], ("carry", "open_cover", "insert", "check", "lift", "approach")
        )
        self.assertEqual(phases[2], "seated")
        self.assertEqual(r.state["sites"][0]["period"], 1)
        self.assertGreater(r.state["sites"][0]["outlets"][0]["wh"], 0)
        with self.assertRaisesRegex(RuntimeError, "incompatible"):
            await self.boot("hybrid")
        self.assertEqual((await self.boot()).state, expected)

    async def test_snapshot_then_only_the_committed_tail(self):
        r = await self.boot(initial=configs("local", 0, "accelerated"))
        r.submit("operator", "before", action("price", price=0.49))
        await r.step()
        await r.replay(42 * HZ, [])
        await r.step()
        anchor = r.tick
        self.assertEqual(r.get("checkpoint")["anchor"]["tick"], anchor)
        r.submit("operator", "after", action("limit", outlet=0, kw=11, until=anchor + 90))
        await r.step()
        await r.step()
        expected = r.state
        calls = []
        replay = Runner.replay

        async def record(owner, end, commands):
            calls.append((owner.tick, end, len(commands)))
            await replay(owner, end, commands)

        with patch.object(Runner, "replay", record):
            r = await self.boot()
        self.assertEqual(r.state, expected)
        self.assertTrue(all(start >= anchor for start, _, _ in calls))
        self.assertEqual(sum(count for _, _, count in calls), 1)
        retry = await r.submit("operator", "before", action("price", price=0.49))
        self.assertEqual(retry["tick"], 1)

    async def test_recovery_requires_a_complete_current_checkpoint(self):
        r = await self.boot(epoch=SHIFT_NOON)
        command = action("price", price=0.58)
        pending = r.submit("operator", "one", command)
        await r.step()
        reply = await pending
        committed = r.get("checkpoint")
        blob = r.get("native_checkpoint")
        old = dict(committed)
        old.pop("anchor")
        stale = dict(committed, tick=committed["tick"] + CHECKPOINT_INTERVAL)
        incomplete = dict(committed, anchor=dict(committed["anchor"]))
        incomplete["anchor"].pop("fingerprint")
        for case, metadata, image, error in [
            ("old journal", old, None, "invalid native checkpoint"),
            ("no image", committed, None, "invalid native checkpoint"),
            ("truncated", committed, blob[:-8], "invalid native checkpoint digest"),
            ("stale", stale, blob, "invalid native checkpoint"),
            ("missing fingerprint", incomplete, blob, "invalid native checkpoint"),
            ("image only", None, blob, "missing network checkpoint"),
            ("commands only", None, None, "missing network checkpoint"),
        ]:
            with self.subTest(case=case):
                with self.r.db:
                    self.r.db.execute("DELETE FROM data")
                    if metadata is not None:
                        self.r.put("checkpoint", metadata)
                    if image is not None:
                        self.r.put("native_checkpoint", image)
                with self.assertRaisesRegex(RuntimeError, error):
                    await self.boot()
                self.assertIsNone(self.r.process)
                self.assertEqual(self.r.get("checkpoint"), metadata)
                self.assertEqual(self.r.get("native_checkpoint"), image)
        with self.r.db:
            self.r.put("checkpoint", committed)
            self.r.put("native_checkpoint", blob)
        resumed = await self.boot()
        self.assertEqual(resumed.state, r.state)
        self.assertEqual(await resumed.submit("operator", "one", command), reply)

    async def test_longest_checkpoint_tail_restores_then_rotates(self):
        r = await self.boot(epoch=SHIFT_NOON)
        await r.step()
        first = r.tick
        await r.replay(first + CHECKPOINT_INTERVAL - 2, [])
        r.submit("operator", "tail", action("price", price=0.58))
        await r.step()
        self.assertEqual(r.anchor["tick"], first)
        resumed = await self.boot()
        self.assertEqual(resumed.state, r.state)
        await resumed.step()
        self.assertEqual(resumed.anchor["tick"], first + CHECKPOINT_INTERVAL)
        self.assertEqual((await self.boot()).state, resumed.state)

    async def test_long_replay_bounds_batches_and_commands_only_the_target_tick(self):
        r = await self.boot(epoch=SHIFT_NOON)
        calls = []
        exchange = r.exchange

        async def record(request):
            calls.append((request["from"], request["to"], request["commands"]))
            return await exchange(request)

        interval = CHECKPOINT_INTERVAL
        target = 2 * interval + 9
        commands = [action("price", price=0.58)]
        with patch.object(r, "exchange", record):
            await r.replay(target, commands)
        self.assertEqual(calls, [
            (0, interval, []),
            (interval, 2 * interval, []),
            (2 * interval, target - 1, []),
            (target - 1, target, commands),
        ])
        self.assertEqual(r.state["tick"], target)
        with self.assertRaises(ValueError):
            await r.replay(target, commands)

    async def test_observers_permissions_and_dispatch(self):
        r = await self.boot(epoch=SHIFT_NOON)
        await r.step()
        keys = credentials(self.path)
        app = application(r, keys, {})
        async with TestClient(TestServer(app)) as client:
            self.assertEqual((await client.get("/api/maps")).status, 401)
            url = "/api/command"
            body = {
                "op": "fault",
                "revision": 1,
                "command": action("fault", 2, outlet=2),
            }

            def auth(role):
                return {"Authorization": "Bearer " + keys[role]}

            for role in ("viewer", "dispatcher"):
                self.assertEqual(
                    (await client.post(url, headers=auth(role), json=body)).status, 403
                )
            task = asyncio.create_task(drive_from_current_tick(r))

            async def send(payload, role="dispatcher"):
                response = await client.post(url, headers=auth(role), json=payload)
                self.assertEqual(response.status, 200, await response.text())
                return await response.json()

            try:
                original = await send(body, "operator")
                self.assertEqual(original, await send(body, "operator"))
                incident = r.state["sites"][1]["incidents"][2]
                self.assertIsNotNone(incident)
                order = {
                    "type": "order",
                    "id": "external-1",
                    "site": 2,
                    "outlet": 2,
                    "incident": incident,
                    "priority": 5,
                }
                await send({"op": "job", "revision": 1, "command": order})
                dispatch = {
                    "type": "dispatch",
                    "id": "external-1",
                    "revision": 1,
                    "window": [0, 80000],
                }
                await send({"op": "dispatch", "revision": 1, "command": dispatch})
                self.assertEqual(r.state["calendar"]["active"], "external-1")
            finally:
                task.cancel()
                await asyncio.gather(task, return_exceptions=True)
            # Reading snapshots cannot influence the simulation.
            current = r.fingerprint()
            for role in ("operator", "viewer"):
                info = await (
                    await client.get("/api/snapshot?after=0", headers=auth(role))
                ).json()
                self.assertEqual(info["role"], role)
                self.assertTrue(info["feed"])
                self.assertEqual(current, r.fingerprint())
        self.assertEqual((await self.boot()).fingerprint(), current)

    async def managed(self, protocol, accept):
        r = await self.boot("managed")
        await r.replay(40 * HZ, [])
        s = Station(r, "DC-01", protocol, remote_only=True)
        r.listeners.append(inventory.project)
        await r.step()
        self.assertEqual(
            s.tx["token"], "VID:" + s.location["driver_tokens"][s.tx["visit"]]
        )
        self.assertEqual(s.unit["wh"], 0)
        peer = Peer(protocol)
        peer.authorized = accept
        app = web.Application()
        app.router.add_get("/{name}", peer.handle)
        async with TestServer(app) as backend, ClientSession() as client:
            url = str(backend.make_url("/").with_scheme("ws"))
            tasks = [
                asyncio.create_task(s.connect(client, url)),
                asyncio.create_task(drive_from_current_tick(r)),
            ]
            try:
                await until(
                    lambda: (
                        s.online and ("DC-01", "StatusNotification") in peer.actions
                    ),
                    5,
                )
                self.assertFalse(peer.active)
                if protocol == "ocpp2.0.1":
                    await peer.request(
                        s.name,
                        "RequestStartTransaction",
                        {
                            "idToken": {"idToken": "fleet", "type": "Local"},
                            "evseId": 1,
                            "remoteStartId": 123,
                        },
                    )
                else:
                    await peer.request(
                        s.name,
                        "RemoteStartTransaction",
                        {"idTag": "fleet", "connectorId": 1},
                    )
                await until(lambda: (s.name, "Authorize") in peer.actions, 5)
                if not accept:
                    await until(lambda: s.contact() is None, 5)
                    self.assertEqual(s.unit["wh"], 0)
                    self.assertFalse(peer.active)
                    self.assertEqual(s.unit["receipts"], 0)
                    return
                await until(
                    lambda: s.tx.get("state") == "active" and s.unit["wh"] > 0, 5
                )
                self.assertEqual(peer.tokens[s.name], "fleet")
                start = next(
                    e
                    for e in r.feed
                    if e.get("action") in {"TransactionEvent", "StartTransaction"}
                )
                self.assertEqual(start["driver_token"], "fleet")
                details = start["payload"][3]
                self.assertEqual(
                    details["idToken"]["idToken"]
                    if protocol == "ocpp2.0.1"
                    else details["idTag"],
                    "fleet",
                )
                transaction = peer.active[s.name]
                await peer.request(
                    s.name,
                    "RequestStopTransaction"
                    if protocol == "ocpp2.0.1"
                    else "RemoteStopTransaction",
                    {"transactionId": transaction},
                )
                await until(lambda: s.name in peer.finished, 5)
                self.assertEqual(s.unit["receipts"], 1)
                (record,) = r.items("cdrs/")
                self.assertEqual(record["cdr_token"]["uid"], "fleet")
                self.assertEqual(record["auth_method"], "COMMAND")
                self.assertEqual(peer.finished[s.name], round(s.unit["wh"]))
                self.assertFalse(await s.remote_stop(transaction, "late"))
            finally:
                for task in tasks:
                    task.cancel()
                await asyncio.gather(*tasks, return_exceptions=True)

    async def test_managed_remote_start_and_stop(self):
        await self.managed("ocpp2.0.1", True)

    async def test_managed_denied(self):
        await self.managed("ocpp2.0.1", False)

    async def test_legacy_remote_start_and_stop(self):
        await self.managed("ocpp1.6", True)

    async def test_managed_start_unknown_and_old_stop(self):
        r = await self.boot("managed")
        await r.replay(40 * HZ, [])
        s = Station(r, "DC-01")
        await r.step()
        self.assertEqual(s.tx["state"], "waiting")
        self.assertEqual(s.unit["wh"], 0)
        s.tx.update(state="starting", start_call="call", transaction="call")
        s.save()
        r = await self.boot("managed")
        s = Station(r, "DC-01")
        self.assertEqual(s.tx["state"], "uncertain")
        with self.assertRaises(ValueError):
            s.reconcile("stale", "call")
        s.reconcile("call", "call")

        class LostStop:
            def __init__(self):
                self.calls = []

            async def end(self, tx):
                self.calls.append(tx.copy())
                if len(self.calls) == 1:
                    raise ConnectionError()

        peer = LostStop()
        with self.assertRaises(ConnectionError):
            await s.transaction(peer)
        await r.step()
        r = await self.boot("managed")
        s = Station(r, "DC-01")
        await s.transaction(peer)
        self.assertEqual(peer.calls[0], peer.calls[1])
        self.assertEqual(peer.calls[0]["final"], 0)
        self.assertFalse(await s.remote_stop("call", "late"))
        for _ in range(4):
            await r.step()
        self.assertEqual(s.unit["wh"], 0)
        self.assertEqual(s.unit["receipts"], 0)

    async def dispatch_repair(self, epoch):
        config = configs("local", epoch, "accelerated")
        for c in config:
            c["arrivals_until"] = 0
            c["utc_offset_seconds"] = 0
        r = await self.boot(initial=config, epoch=epoch)
        r.listeners.append(work.project)
        await r.step()
        r.submit("operator", "fault", action("fault", 2, outlet=2))
        await r.step()
        incident = r.state["sites"][1]["incidents"][2]
        order = {
            "type": "order",
            "id": "shop",
            "site": 2,
            "outlet": 2,
            "incident": incident,
            "priority": 5,
        }
        r.submit("dispatcher", "one", order)
        await r.step()
        dispatch = work.normalize(
            r,
            {
                "type": "dispatch",
                "id": "shop",
                "revision": 1,
                "window_utc": [work.instant(r, 0), work.instant(r, 3000 * HZ)],
            },
        )
        result = r.submit("dispatcher", "two", dispatch)
        await r.step()
        initial = await result
        self.assertIsNone(initial["reason"])
        return r, dispatch, initial

    async def test_dispatch_at_shift_end_requires_a_new_window(self):
        # One second before UTC midnight, the ETA fits the requested window
        # but travel and repair cannot finish within the current shift.
        r, dispatch, _ = await self.dispatch_repair(SHIFT_NOON + 12 * 3600 - 1)
        job = r.state["calendar"]["orders"]["shop"]
        self.assertLessEqual(job["eta"], job["latest"])
        self.assertEqual(work.changes(r, 0)[-1]["phase"], "Reschedule")
        self.assertIsNone(r.state["calendar"]["active"])
        self.assertEqual(job["attempt"], 0)
        await r.replay(HZ, [])
        await r.step()
        self.assertIsNone(r.state["calendar"]["active"])
        retry = dict(dispatch, revision=job["revision"], window=[r.tick, r.tick + 3000 * HZ])
        result = r.submit("dispatcher", "next-shift", retry)
        await r.step()
        self.assertIsNone((await result)["reason"])
        self.assertEqual(work.changes(r, 0)[-1]["phase"], "Travelling")
        self.assertEqual(r.state["calendar"]["orders"]["shop"]["attempt"], 1)

    async def test_technician_travel_repair_and_release_replay(self):
        r, dispatch, initial = await self.dispatch_repair(SHIFT_NOON)
        for seconds, phase in [
            (900, "Travelling"),
            (1900, "Repairing"),
            (2800, "NeedsRetry"),
        ]:
            await r.replay(seconds * HZ, [])
            await r.step()
            self.assertEqual(work.changes(r, 0)[-1]["phase"], phase)
            before = r.fingerprint()
            r = await self.boot()
            r.listeners.append(work.project)
            self.assertEqual(r.fingerprint(), before)
            self.assertEqual(await r.submit("dispatcher", "two", dispatch), initial)
        self.assertIsNone(r.state["calendar"]["active"])
        self.assertEqual(r.state["postings"], 1)
        self.assertLess(r.state["cash_cents"], 100_000_000)
        first_cost = 100_000_000 - r.state["cash_cents"]
        for attempt in range(2, 6):
            job = r.state["calendar"]["orders"]["shop"]
            self.assertEqual(job["status"], "NeedsRetry")
            retry = dict(
                dispatch, revision=job["revision"], window=[r.tick, r.tick + 3000 * HZ]
            )
            result = r.submit("dispatcher", "retry-" + str(attempt), retry)
            await r.step()
            self.assertIsNone((await result)["reason"])
            await r.replay(r.tick + 1000 * HZ, [])
            await r.step()
            job = r.state["calendar"]["orders"]["shop"]
            self.assertEqual(job["attempt"], attempt)
            self.assertEqual(r.state["postings"], attempt)
            self.assertLessEqual(
                100_000_000 - r.state["cash_cents"], first_cost * attempt
            )
            if job["status"] == "Resolved":
                break
        self.assertIsNone(r.state["sites"][1]["incidents"][2])
        self.assertEqual(
            len([ev for ev in work.changes(r, 0) if ev["phase"] == "Resolved"]), 1
        )

    async def test_profile_priority_is_restored_after_expiry_and_restart(self):
        r = await self.boot("managed")
        await r.step()
        s = Station(r, "DC-01")
        s.online = True

        async def commit(operation):
            pending = asyncio.create_task(operation)
            await asyncio.sleep(0)
            await r.step()
            self.assertTrue(await pending)

        await commit(s.limit("priority", 11, r.epoch + 1, 1, 200))
        await commit(s.limit("normal", 30, None, 2, 100))
        self.assertEqual(s.unit["limit"], 11)
        self.assertFalse(await s.limit("over", 0, None, 3, 201))
        self.assertFalse(await s.clear_limit("wrong", None, 99))
        r = await self.boot("managed")
        s = Station(r, "DC-01")
        s.online = True
        while r.tick < HZ:
            await r.step()
        self.assertEqual(s.unit["limit"], 11)
        await r.step()
        self.assertEqual(s.unit["limit"], 30)
        await commit(s.clear_limit("matching", None, 100))
        self.assertIsNone(s.unit["limit"])
        self.assertIsNone(r.get("limit/DC-01"))

    async def check_remote_power_cycle(self, protocol):
        modern = protocol == "ocpp2.0.1"
        r = await self.boot("managed", epoch=SHIFT_NOON)
        await r.replay(40 * HZ, [])
        s = Station(r, "DC-01", protocol)
        await r.step()
        peer = Peer(protocol)
        app = web.Application()
        app.router.add_get("/{name}", peer.handle)
        async with TestServer(app) as backend, ClientSession() as client:
            url = str(backend.make_url("/").with_scheme("ws"))
            tasks = [
                asyncio.create_task(s.connect(client, url)),
                asyncio.create_task(drive_from_current_tick(r)),
            ]
            try:
                await until(lambda: s.online and s.unit["wh"] > 0, 8)
                schedule = {
                    "chargingRateUnit": "W",
                    "chargingSchedulePeriod": [{"startPeriod": 0, "limit": 10000}],
                }
                profile = {"stackLevel": 100, "chargingProfileKind": "Absolute"}
                if modern:
                    result = await peer.exchange(s.name, "GetVariables", {
                        "getVariableData": [{
                            "component": {"name": "SmartChargingCtrlr"},
                            "variable": {"name": "ProfileStackLevel"},
                        }]
                    })
                    self.assertEqual(result["getVariableResult"][0]["attributeValue"], "200")
                    profile.update(id=1, chargingProfilePurpose="ChargingStationMaxProfile",
                                   chargingSchedule=[dict(id=1, **schedule)])
                    data = {"evseId": 0, "chargingProfile": profile}
                    clear = {"chargingProfileCriteria": {"stackLevel": 100}}
                    mode = "Immediate"
                else:
                    result = await peer.exchange(s.name, "GetConfiguration", {
                        "key": ["ChargeProfileMaxStackLevel"]
                    })
                    self.assertEqual(result["configurationKey"][0]["value"], "200")
                    profile.update(chargingProfileId=1, chargingProfilePurpose="ChargePointMaxProfile",
                                   chargingSchedule=schedule)
                    data = {"connectorId": 0, "csChargingProfiles": profile}
                    clear = {"stackLevel": 100}
                    mode = "Hard"
                await peer.request(s.name, "SetChargingProfile", data)
                self.assertGreater(s.unit["kw"], 0)
                self.assertLessEqual(s.unit["kw"], 10)
                profile["stackLevel"] = 201
                self.assertEqual(await peer.exchange(s.name, "SetChargingProfile", data), {"status": "Rejected"})
                await peer.request(s.name, "ClearChargingProfile", clear)
                self.assertIsNone(s.unit["limit"])
                await peer.request(s.name, "Reset", {"type": mode})
                self.assertTrue(s.unit["isolated"])
                self.assertEqual(s.unit["kw"], 0)
                await until(lambda: s.online and s.name in peer.finished
                            and peer.actions.count((s.name, "BootNotification")) == 2, 8)
                self.assertEqual(s.unit["receipts"], 1)
                self.assertEqual(peer.finished[s.name], round(s.unit["wh"]))
                frames = [event["payload"] for event in r.feed if event.get("direction") == "out"]
                stop = next(f[3] for f in frames if f[0] == 2 and
                            (f[2] == "StopTransaction" or f[3].get("eventType") == "Ended"))
                reason = stop["transactionInfo"]["stoppedReason"] if modern else stop["reason"]
                self.assertEqual(reason, mode + "Reset")
                if modern:
                    boots = [f[3]["reason"] for f in frames if f[0] == 2 and f[2] == "BootNotification"]
                    self.assertEqual(boots, ["PowerUp", "RemoteReset"])
                # The local disconnect is independent of CSMS availability.
                for open_ in (True, False):
                    reply = await r.submit("operator", f"breaker-{open_}",
                                           action("breaker", outlet=0, open=open_))
                    self.assertIsNone(reply["reason"])
                    self.assertEqual(s.unit["isolated"], open_)
                    if open_:
                        await until(lambda: s.name not in peer.connections, 4)
                await until(lambda: s.online and peer.actions.count((s.name, "BootNotification")) == 3, 8)
            finally:
                for task in tasks:
                    task.cancel()
                await asyncio.gather(*tasks, return_exceptions=True)

    async def check_lost_link(self, protocol):
        class Unlinked(Station):
            """The pilot's chargers have a good signal. Cut it here."""

            lost = False

            @property
            def unit(self):
                return dict(super().unit, offline=self.lost)

        r = await self.boot("managed", epoch=SHIFT_NOON)
        await r.replay(40 * HZ, [])
        s = Unlinked(r, "DC-01", protocol)
        await r.step()
        peer = Peer(protocol)
        peer.unanswered = ("StartTransaction", "TransactionEvent")
        app = web.Application()
        app.router.add_get("/{name}", peer.handle)
        async with TestServer(app) as backend, ClientSession() as client:
            url = str(backend.make_url("/").with_scheme("ws"))
            tasks = [
                asyncio.create_task(s.connect(client, url)),
                asyncio.create_task(drive_from_current_tick(r)),
            ]
            try:
                # The first cut comes before the start was answered.
                await until(lambda: s.name in peer.active, 8)
                s.lost = True
                await until(lambda: s.name not in peer.connections, 4)
                self.assertEqual(s.tx["state"], "starting")
                peer.unanswered = ()
                s.lost = False
                await until(lambda: s.online and s.unit["wh"] > 0, 8)
                s.lost = True
                await until(lambda: s.name not in peer.connections, 4)
                before, wh = peer.actions.copy(), s.unit["wh"]
                attempt, taken = s.tx["attempt"], r.tick
                # Two readings while nobody can receive them.
                for _ in range(2):
                    count = len(s.tx["samples"])
                    s.tx["next_sample"] = r.tick
                    await until(lambda: len(s.tx["samples"]) > count, 4)
                self.assertFalse(s.online)
                self.assertGreater(s.unit["wh"], wh)
                self.assertEqual((s.tx["state"], s.tx["attempt"]), ("active", attempt))
                self.assertNotIn("reason", s.tx)
                # The visit ends as well before anyone hears of it.
                reply = await r.submit("operator", "stop-offline", action("stop", outlet=s.index, attempt=attempt))
                self.assertIsNone(reply["reason"])
                await until(lambda: s.unit["receipts"] == 1, 4)
                self.assertEqual(peer.actions, before)
                s.lost = False
                status = (s.name, "StatusNotification")
                await until(lambda: status in peer.actions[len(before):], 8)
                after = [a for name, a in peer.actions[len(before):]]
                self.assertNotIn("BootNotification", after)
                # The stored messages come before the current status.
                stored = after[:after.index("StatusNotification")]
                self.assertGreaterEqual(len(stored), 3)
                self.assertEqual(peer.finished[s.name], round(s.unit["wh"]))
                self.assertEqual(s.unit["receipts"], 1)
                frames = [event["payload"] for event in r.feed
                          if event.get("direction") == "out" and event["payload"][0] == 2]
                calls = [f[3] for f in frames]
                starts = [f for f in frames if f[2] == "StartTransaction"
                          or f[3].get("eventType") == "Started"]
                self.assertEqual(len(starts), 2)
                self.assertEqual(starts[0][1], starts[1][1])
                self.assertEqual(starts[0][3]["timestamp"], starts[1][3]["timestamp"])
                late = [c["eventType"] for c in calls if c.get("offline")]
                if protocol == "ocpp2.0.1":
                    self.assertEqual(set(stored), {"TransactionEvent"})
                    self.assertEqual((late[0], late[-1]), ("Started", "Ended"))
                    self.assertEqual(set(late[1:-1]), {"Updated"})
                    self.assertEqual(len(late), len(stored) + 1)
                else:
                    self.assertEqual(set(stored[:-1]), {"MeterValues"})
                    self.assertEqual(stored[-1], "StopTransaction")
                    self.assertEqual(late, [])
                stop = next(c for c in calls if "meterStop" in c or c.get("eventType") == "Ended")
                reason = stop.get("reason") or stop["transactionInfo"]["stoppedReason"]
                self.assertEqual(reason, "Local")
                self.assertGreater(r.tick, taken)
            finally:
                for task in tasks:
                    task.cancel()
                await asyncio.gather(*tasks, return_exceptions=True)

    async def test_managed_lost_link(self):
        await self.check_lost_link("ocpp2.0.1")

    async def test_legacy_lost_link(self):
        await self.check_lost_link("ocpp1.6")

    async def test_managed_power_cycle_and_stack_level(self):
        await self.check_remote_power_cycle("ocpp2.0.1")

    async def test_legacy_power_cycle_and_stack_level(self):
        await self.check_remote_power_cycle("ocpp1.6")

    async def test_profile_validity_across_restart(self):
        r = await self.boot("hybrid")
        await r.step()
        s = Station(r, "DC-01")
        s.online = True
        pending = asyncio.create_task(s.limit("profile", 0, r.epoch + 2, 20))
        await asyncio.sleep(0)
        await r.step()
        self.assertTrue(await pending)
        self.assertEqual(s.unit["limit"], 0)
        r = await self.boot("hybrid")
        s = Station(r, "DC-01")
        self.assertEqual(s.unit["limit_until"], 2 * HZ)
        # Even after a delayed wake, charge each missing interval against
        # its original constraint, then expire exactly at the UTC deadline.
        await r.drive(lambda: r.tick >= 2 * HZ, now_ms=lambda: (r.epoch + 120) * 1000)
        self.assertEqual(s.unit["limit"], 0)
        await r.step()
        self.assertIsNone(s.unit["limit"])
        self.assertIsNone(r.get("limit/DC-01"))

    async def test_utility_does_not_clear_an_operator_only_import_limit(self):
        r = await self.boot()
        await r.step()
        result = r.submit(
            "operator",
            "reduce-peak",
            {
                "type": "operate",
                "network_id": r.state["network_id"],
                "operation": {"kind": "operator_import", "location": 1, "kw": 25},
            },
        )
        await r.step()
        self.assertIsNone((await result)["reason"])
        # No active utility event. Polling after a reconnect must leave the
        # player's cap alone and avoid issuing spurious cancellations.
        ven = openadr.Ven(r, "http://localhost", "pilot", "p")
        ven.prepare(r)
        self.assertFalse(r.pending)
        site = r.state["sites"][0]
        self.assertEqual(site["import_limit_kw"], 25)
        self.assertIsNone(site["import_limits"]["utility"])
        self.assertEqual(site["import_limits"]["operator"]["kw"], 25)

    async def test_utility_registration_report_and_cancellation(self):
        r = await self.boot()
        await r.replay(45 * HZ, [])
        vtn = web.Application()
        posted = {}
        events = [
            {
                "programID": "p",
                "id": "e",
                "targets": ["express"],
                "payloadDescriptors": [
                    {
                        "objectType": "EVENT_PAYLOAD_DESCRIPTOR",
                        "payloadType": openadr.LIMIT,
                        "units": "W",
                    }
                ],
                "intervalPeriod": {"start": stamp(), "duration": "PT3M"},
                "intervals": [
                    {"id": 0, "payloads": [{"type": openadr.LIMIT, "values": [50000]}]}
                ],
            }
        ]

        async def peer(request):
            self.assertEqual(request.headers["Authorization"], "Bearer pilot")
            if request.method == "POST":
                body = await request.json()
                posted.setdefault(request.path, []).append(body)
                return web.json_response(dict(body, id="v1"), status=201)
            if request.path in ("/programs", "/events"):
                self.assertEqual(
                    request.query.getall("targets"), list(openadr.RESOURCES)
                )
                return web.json_response(
                    events if request.path == "/events" else [{"id": "p"}]
                )
            return web.json_response([])

        vtn.router.add_route("*", "/{path}", peer)
        async with (
            TestServer(vtn) as server,
            ClientSession(headers={"Authorization": "Bearer pilot"}) as client,
        ):
            ven = openadr.Ven(r, str(server.make_url("/")), "pilot", "p")
            await ven.register(client)
            await ven.poll(client)
            r.submit(
                "csms/DC-01", "limit", action("limit", outlet=0, kw=20, until=None)
            )
            imports = []
            for _ in range(HZ):
                await r.step()
                a, b = r.state["sites"]
                imports.append(a["grid"]["current_kw"])
                self.assertLessEqual(imports[-1], 50.001)
                self.assertAlmostEqual(a["outlets"][0]["kw"], 20)
                self.assertAlmostEqual(sum(u["kw"] for u in b["outlets"]), 23)
            events.clear()
            await ven.poll(client)
            await r.step()
            self.assertGreater(r.state["sites"][0]["grid"]["current_kw"], 100)
            self.assertEqual(r.state["sites"][0]["outlets"][0]["kw"], 20)
            report = ven.outbox.get_nowait()
            await ven.request(client, "POST", "/reports", json=report)
            self.assertEqual(len(posted["/resources"]), 2)
            self.assertEqual(posted["/vens"][0]["objectType"], "VEN_VEN_REQUEST")
            data = posted["/reports"][0]["resources"][0]["intervals"][0]["payloads"]
            self.assertAlmostEqual(data[0]["values"][0], sum(imports) / HZ)
            self.assertAlmostEqual(data[1]["values"][0], sum(imports) / (HZ * 3600))
            if schema := os.getenv("KWT_OPENADR_SCHEMA"):
                import yaml
                from jsonschema import Draft4Validator

                components = yaml.safe_load(Path(schema).read_text())["components"]
                for path, kind in [
                    ("/vens", "venRequest"),
                    ("/resources", "resourceRequest"),
                    ("/reports", "reportRequest"),
                ]:
                    validator = Draft4Validator(
                        {
                            "components": components,
                            "$ref": "#/components/schemas/" + kind,
                        }
                    )
                    for payload in posted[path]:
                        validator.validate(payload)

    async def test_inventory_paging_and_merge(self):
        r = await self.boot()
        r.listeners.append(inventory.project)
        await r.step()
        partner = "ocpi-test"
        app = application(r, credentials(self.path), {}, partner)
        auth = {"Authorization": inventory.authorization(partner)}
        async with TestServer(app) as server, ClientSession() as client:
            url = str(server.make_url("/ocpi/2.3.0/locations?limit=1"))
            self.assertEqual((await client.get(url)).status, 401)
            async with client.get(url, headers=auth) as response:
                self.assertEqual(response.headers["X-Total-Count"], "2")
                self.assertIn("next", response.links)
            await r.step()
            catalog = await inventory.pull(r, client, url, partner)
            self.assertEqual(len(catalog["rows"]), 7)
            self.assertTrue(all(row["model"] for row in catalog["rows"].values()))
            self.assertEqual(len({key.rsplit("/", 1)[0] for key in catalog["rows"]}), 5)
            r.submit(
                "operator", "test", action("availability", 2, outlet=2, enabled=False)
            )
            await r.step()
            # date_to is exclusive to the millisecond.
            await r.step()
            catalog = await inventory.pull(r, client, url, partner)
            self.assertEqual(len(catalog["rows"]), 7)
            self.assertEqual(
                catalog["rows"]["US/KWT/FIRST-STREET/AC-03/1"]["status"], "INOPERATIVE"
            )
            response = await client.get(
                url.split("?")[0] + "/express/DC-01/2", headers=auth
            )
            self.assertEqual((await response.json())["data"]["standard"], "SAE_J3400")

    async def test_version_tariff_and_paid_records(self):
        r = await self.boot()
        r.listeners.append(inventory.project)
        await r.step()
        app = application(r, credentials(self.path), {}, "partner")
        auth = {"Authorization": inventory.authorization("partner")}
        async with TestClient(TestServer(app), headers=auth) as api:
            versions = (await (await api.get("/ocpi/versions")).json())["data"]
            self.assertEqual(versions[0]["version"], "2.3.0")

            async def get(module):
                response = await api.get("/ocpi/2.3.0" + module)
                self.assertEqual(response.status, 200)
                return (await response.json())["data"]

            self.assertEqual(len((await get(""))["endpoints"]), 5)
            self.assertEqual((await get("/credentials"))["roles"][0]["role"], "CPO")
            self.assertEqual(len(await get("/tariffs")), 2)
            response = await api.get(
                "/ocpi/2.3.0/cdrs", headers={"OCPI-from-party-id": "BAD"}
            )
            self.assertEqual(response.status, 403)
            await r.replay(15 * HZ, [])
            # Skip uneventful intervals in the harness only. Observe each
            # transaction boundary, crossing the price change and a restart.
            for _ in range(20 * HZ):
                await r.step()
            sessions = await get("/sessions")
            self.assertEqual(len(sessions), 4)
            self.assertTrue(all(x["status"] == "ACTIVE" for x in sessions))
            tokens = {x["id"]: x["cdr_token"]["uid"] for x in sessions}
            expected = {
                token
                for site in r.state["sites"]
                for token in site["driver_tokens"].values()
            }
            self.assertEqual(len(expected), 4)
            self.assertEqual(set(tokens.values()), expected)
            r.submit("operator", "cost", action("price", price=1.01))
            await r.step()
            self.assertEqual(
                (await get("/tariffs/express"))["elements"][0]["price_components"][0][
                    "price"
                ],
                1.01,
            )
            await r.replay(145 * HZ, [])
            for _ in range(145 * HZ):
                await r.step()
                if (
                    all(
                        site["exits"] + len(site["visits"]) == 2
                        for site in r.state["sites"]
                    )
                    and sum(
                        u["receipts"]
                        for site in r.state["sites"]
                        for u in site["outlets"]
                    )
                    == 4
                ):
                    break
            cdrs = await get("/cdrs")
            self.assertEqual(len(cdrs), 4)
            self.assertEqual(len({x["session_id"] for x in cdrs}), 4)
            self.assertEqual(sum(x["total_energy"] for x in cdrs), 11)
            self.assertTrue(
                all(x["status"] == "COMPLETED" for x in await get("/sessions"))
            )
            for cdr in cdrs:
                self.assertEqual(cdr["cdr_token"]["uid"], tokens[cdr["session_id"]])
                site, index = inventory.PADS[cdr["cdr_location"]["evse_uid"]]
                sale = r.state["sites"][site - 1]["outlets"][index]["revenue"]
                self.assertEqual(cdr["total_cost"]["before_taxes"], round(sale, 2))
                self.assertAlmostEqual(
                    cdr["total_energy"],
                    sum(p["dimensions"][0]["volume"] for p in cdr["charging_periods"]),
                )
            self.assertEqual(await get("/cdrs"), cdrs)
        r = await self.boot()
        self.assertEqual(list(r.items("cdrs/")), cdrs)

    async def test_resume_partial_page_and_keep_local_assumptions(self):
        r = await self.boot()
        await r.step()
        inventory.project(r)
        locations = r.get("locations")
        counts = [0, 0]

        async def page(request):
            index = int(request.query.get("offset", 0))
            counts[index] += 1
            if index == 1 and counts[index] == 1:
                raise web.HTTPServiceUnavailable()
            headers = {} if index else {"Link": '<?offset=1>; rel="next"'}
            return inventory.envelope(
                request, [locations[["express", "first-street"][index]]], **headers
            )

        partner = web.Application()
        partner[inventory.RUNNER] = r
        partner.router.add_get("/locations", page)
        async with TestServer(partner) as peer, ClientSession() as client:
            url = str(peer.make_url("/locations"))
            with self.assertRaises(ValueError):
                await inventory.pull(r, client, url, "partner")
            self.assertIsNone(r.get("import/" + url)["cursor"])
            r = await self.boot()
            catalog = await inventory.pull(r, client, url, "partner")
            self.assertEqual(counts, [1, 2])
            rows = catalog["rows"]
            self.assertEqual(len(rows), 7)
            key = "US/KWT/EXPRESS/DC-01/1"
            rows[key]["assumptions"]["transformer"] = 500
            locations["express"]["evses"][0]["connectors"][0]["standard"] = "CUSTOM"
            inventory.stage(rows, [locations["express"]])
            inventory.stage(rows, [locations["express"]])
            self.assertTrue(rows[key]["conflict"])
            self.assertIsNone(rows[key]["model"])
            self.assertEqual(rows[key]["assumptions"]["transformer"], 500)


class Policies(TestCase):
    def test_units_scope_and_expiry(self):
        now = time.time()
        schedule = {
            "charging_rate_unit": "W",
            "charging_schedule_period": [{"start_period": 0, "limit": 0}],
        }
        p = {
            "charging_profile_purpose": "ChargePointMaxProfile",
            "charging_profile_kind": "Absolute",
            "stack_level": 0,
            "charging_schedule": schedule,
        }
        for level in (0, 1, 100, 200):
            self.assertEqual(ceiling(dict(p, stack_level=level), 0, now), (0, None))
        for level in (-1, 201, 100.5, True, "100"):
            with self.assertRaises(ValueError):
                ceiling(dict(p, stack_level=level), 0, now)
        with self.assertRaises(ValueError):
            ceiling(p, 1, now)
        with self.assertRaises(ValueError):
            ceiling(
                dict(p, valid_to=datetime.fromtimestamp(now - 1, UTC).isoformat()),
                0,
                now,
            )
        schedule["charging_rate_unit"] = "A"
        with self.assertRaises(ValueError):
            ceiling(p, 0, now)
