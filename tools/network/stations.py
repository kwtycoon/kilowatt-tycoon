"""Shared station lifecycle and OCPP 1.6J. Only the adapter sees physical socket and CSMS IDs."""

import asyncio
import json
import math
import time
import uuid
from datetime import datetime

from aiohttp import WSMsgType
from ocpp.routing import on
from ocpp.v16 import ChargePoint, call, call_result
from ocpp.v16.enums import Action
from ocpp201 import Client201
from runtime import HZ, PADS, stamp


def ceiling(profile, connector, now):
    """Support one station-wide, single-period limit in watts."""
    schedule = profile["charging_schedule"]
    periods = schedule["charging_schedule_period"]
    if (
        connector != 0
        or profile["charging_profile_purpose"] != "ChargePointMaxProfile"
        or profile["charging_profile_kind"] != "Absolute"
        or profile["stack_level"] != 0
        or "transaction_id" in profile
        or "recurrency_kind" in profile
        or schedule["charging_rate_unit"] != "W"
        or len(periods) != 1
        or periods[0]["start_period"] != 0
        or "min_charging_rate" in schedule
    ):
        raise ValueError("unsupported profile")

    def utc(value):
        dt = datetime.fromisoformat(value)
        if dt.tzinfo is None:
            raise ValueError("missing zone")
        return dt.timestamp()

    start = utc(schedule["start_schedule"]) if "start_schedule" in schedule else now
    if start > now or ("valid_from" in profile and utc(profile["valid_from"]) > now):
        raise ValueError("future schedule")
    end = utc(profile["valid_to"]) if "valid_to" in profile else math.inf
    if "duration" in schedule:
        end = min(end, start + schedule["duration"])
    watts = periods[0]["limit"]
    if not math.isfinite(watts) or watts < 0 or end <= now:
        raise ValueError("invalid limit")
    return watts / 1000, None if end == math.inf else end


# Keep simulated driver tokens, including remote-start IDs. Never expose
# security configuration, credentials or arbitrary peer extensions.
VISIBLE = frozenset(
    [
        "idTag",
        "idToken",
        "idTokenInfo",
        "idTagInfo",
        "status",
        "currentTime",
        "interval",
        "timestamp",
        "connectorId",
        "connectorStatus",
        "evseId",
        "evse",
        "id",
        "chargePointModel",
        "chargePointVendor",
        "chargingStation",
        "model",
        "vendorName",
        "reason",
        "errorCode",
        "transactionId",
        "transactionInfo",
        "eventType",
        "seqNo",
        "triggerReason",
        "stoppedReason",
        "remoteStartId",
        "chargingState",
        "meterStart",
        "meterStop",
        "meterValue",
        "sampledValue",
        "measurand",
        "unitOfMeasure",
        "unit",
        "context",
        "value",
        "chargingProfile",
        "csChargingProfiles",
        "chargingProfileId",
        "chargingProfilePurpose",
        "chargingProfileKind",
        "chargingSchedule",
        "chargingRateUnit",
        "chargingSchedulePeriod",
        "stackLevel",
        "startPeriod",
        "startSchedule",
        "duration",
        "limit",
        "operationalStatus",
        "type",
        "validFrom",
        "validTo",
    ]
)


def visible_frame(frame):
    def fields(item):
        if isinstance(item, dict):
            return {k: fields(v) for k, v in item.items() if k in VISIBLE}
        if isinstance(item, list):
            return [fields(v) for v in item[:32]]
        return item

    if frame[0] == 4:
        return [4, frame[1], frame[2], "", {}]
    prefix = 3 if frame[0] == 2 else 2
    return [*frame[:prefix], fields(frame[prefix])]


class Socket:
    def __init__(self, ws, station):
        self.ws, self.station = ws, station

    def log(self, text, direction):
        frame = json.loads(text)
        # Only OCPP fields enter the feed. No WebSocket headers.
        station = self.station
        station.runner.event(
            "ocpp",
            station=station.name,
            site=station.site,
            direction=direction,
            call=frame[1],
            payload=visible_frame(frame),
            driver_token=station.tx.get("token"),
            attempt=station.tx.get("attempt"),
            action=frame[2]
            if frame[0] == 2
            else ("Result" if frame[0] == 3 else "Error"),
            transaction=station.tx.get("transaction"),
            visit=station.tx.get("visit"),
        )

    async def recv(self):
        msg = await self.ws.receive()
        if msg.type != WSMsgType.TEXT:
            raise ConnectionError("socket closed")
        self.log(msg.data, "in")
        return msg.data

    async def send(self, text):
        self.log(text, "out")
        await self.ws.send_str(text)


class Client(ChargePoint):
    def __init__(self, link, socket):
        self.link = link
        super().__init__(link.name, socket, response_timeout=10)

    async def boot(self):
        return await self.call(
            call.BootNotification("KWT virtual", "Kilowatt Tycoon"), suppress=False
        )

    async def heartbeat(self):
        return await self.call(call.Heartbeat(), suppress=False)

    async def status(self, lead, status):
        await self.call(
            call.StatusNotification(
                lead,
                "OtherError" if self.link.unit["fault"] else "NoError",
                status,
                timestamp=stamp(),
            ),
            suppress=False,
        )

    async def authorize(self, tx):
        auth = await self.call(call.Authorize(tx["token"]), suppress=False)
        return auth.id_tag_info["status"] == "Accepted"

    async def begin(self, tx):
        accepted = await self.call(
            call.StartTransaction(tx["lead"], tx["token"], tx["opening"], stamp()),
            unique_id=tx["start_call"],
            suppress=False,
        )
        return accepted.id_tag_info["status"] == "Accepted", accepted.transaction_id

    async def reading(self, tx, sample, uid):
        await self.call(
            call.MeterValues(tx["lead"], [sample], tx["transaction"]),
            unique_id=uid,
            suppress=False,
        )

    async def end(self, tx):
        await self.call(
            call.StopTransaction(
                tx["final"],
                tx["ended"],
                tx["transaction"],
                reason=tx.get("reason", "Local"),
            ),
            unique_id=tx["stop_call"],
            suppress=False,
        )

    @on(Action.set_charging_profile)
    async def profile(self, connector_id, cs_charging_profiles, call_unique_id):
        s = self.link
        try:
            kw, expiry = ceiling(cs_charging_profiles, connector_id, time.time())
            ok = await s.limit(
                call_unique_id, kw, expiry, cs_charging_profiles["charging_profile_id"]
            )
        except (KeyError, IndexError, TypeError, ValueError):
            ok = False
        return call_result.SetChargingProfile("Accepted" if ok else "Rejected")

    @on(Action.clear_charging_profile)
    async def clear(
        self,
        call_unique_id,
        id=None,
        connector_id=None,
        charging_profile_purpose=None,
        stack_level=None,
    ):
        s = self.link
        current = s.runner.get("limit/" + s.name)
        match = (
            current
            and id in (None, current["id"])
            and connector_id in (None, 0)
            and charging_profile_purpose in (None, "ChargePointMaxProfile")
            and stack_level in (None, 0)
        )
        ok = match and await s.limit(call_unique_id, None, None, None)
        return call_result.ClearChargingProfile("Accepted" if ok else "Unknown")

    @on(Action.change_availability)
    async def availability(self, connector_id, type, call_unique_id):
        s = self.link
        enabled = type == "Operative"
        if connector_id != 0 or not s.delegated:
            return call_result.ChangeAvailability("Rejected")
        busy = s.unit["engaged"] is not None
        ok = await s.control(call_unique_id, kind="availability", enabled=enabled)
        status = "Scheduled" if busy and not enabled else "Accepted"
        return call_result.ChangeAvailability(status if ok else "Rejected")

    @on(Action.remote_stop_transaction)
    async def stop(self, transaction_id, call_unique_id):
        ok = await self.link.remote_stop(transaction_id, call_unique_id)
        return call_result.RemoteStopTransaction("Accepted" if ok else "Rejected")

    @on(Action.remote_start_transaction)
    async def start_request(
        self, id_tag, call_unique_id, connector_id=None, charging_profile=None
    ):
        s = self.link
        tx = s.tx
        ready = (
            s.awaiting_request()
            and connector_id in (None, tx["lead"])
            and charging_profile is None
        )
        if ready:
            tx.update(token=id_tag, remote_requested=True)
            s.save()
        return call_result.RemoteStartTransaction("Accepted" if ready else "Rejected")

    @on(Action.reset)
    async def reset(self, type, call_unique_id):
        s = self.link
        # A soft reboot is a transport operation. Never bypass a held lead.
        if (
            s.runner.mode != "managed"
            or s.unit["engaged"] is not None
            or type != "Soft"
        ):
            return call_result.Reset("Rejected")
        s.reboot = True
        return call_result.Reset("Accepted")


class Station:
    def __init__(self, runner, name, protocol="ocpp2.0.1", remote_only=False):
        self.remote_only = remote_only
        self.protocol = protocol
        self.runner, self.name = runner, name
        self.site, self.index = PADS[name]
        self.online = self.reboot = False
        self.delegated = runner.mode == "managed" or name == "AC-03"
        self.tx = runner.get("transaction/" + name, {})
        if self.tx.get("state") == "starting":
            self.tx["state"] = "uncertain"
            self.save()
        self.recovered = runner.get("limit/" + name)
        runner.before.append(self.expire)
        runner.listeners.append(self.observe)

    def expire(self, runner):
        limit = self.recovered
        self.recovered = None
        if limit and limit["expiry"] is not None:
            # Downtime consumes wall-clock validity even while Bevy is stopped.
            remaining = limit["expiry"] - time.time()
            self.submit(
                f"resume-{runner.tick}",
                kind="limit",
                kw=limit["kw"] if remaining > 0 else None,
                until=runner.tick + math.ceil(remaining * HZ)
                if remaining > 0
                else None,
                on_accept=lambda: runner.put(
                    "limit/" + self.name, limit if remaining > 0 else None
                ),
            )

    def reconcile(self, start_call, transaction):
        """Resolve a lost response only after an operator checked the peer."""
        tx = self.tx
        if tx.get("state") != "uncertain" or tx["start_call"] != start_call:
            raise ValueError("unknown or resolved start")
        if transaction is None:
            tx.update(state="denied")
        else:
            if self.protocol == "ocpp2.0.1":
                if transaction != tx.get("transaction") or not isinstance(
                    transaction, str
                ):
                    raise ValueError("wrong station transaction")
                tx["sequence"] = 1
            elif type(transaction) is not int:
                raise ValueError("expected CSMS transaction number")
            tx.update(
                state="stopping",
                transaction=transaction,
                reason="DeAuthorized",
                final=tx["opening"],
                ended=stamp(),
            )
        self.save()
        self.runner.event(
            "recovery", station=self.name, action="Reconciled start", call=start_call
        )

    def save(self):
        with self.runner.db:
            self.runner.put("transaction/" + self.name, self.tx)

    @property
    def location(self):
        return self.runner.state["sites"][self.site - 1]

    @property
    def unit(self):
        return self.location["outlets"][self.index]

    def awaiting_request(self):
        return (
            self.online
            and self.tx.get("state") == "waiting"
            and not self.tx.get("remote_requested")
            and self.contact() == self.tx["visit"]
            and time.time() < self.tx["deadline"]
        )

    def contact(self):
        return next(
            (
                visit
                for visit, d in self.location["visits"].items()
                if d["outlet"] == self.index and d["stage"] == "seated"
            ),
            None,
        )

    def submit(self, op, on_accept=None, **action):
        return self.runner.submit(
            "csms/" + self.name,
            op,
            {
                "type": "site",
                "site": self.site,
                "input": dict(outlet=self.index, **action),
            },
            on_accept=on_accept,
        )

    async def remote_stop(self, transaction, op):
        tx = self.tx
        if tx.get("transaction") != transaction or tx.get("state") != "active":
            return False

        def stopped():
            tx["reason"] = "Remote"
            self.runner.put("transaction/" + self.name, tx)

        return await self.control(
            op, kind="stop", attempt=tx["attempt"], on_accept=stopped
        )

    async def control(self, op, **action):
        if not self.online:
            return False
        try:
            result = await asyncio.shield(self.submit(op, **action))
        except ValueError:
            return False
        return not result["reason"]

    async def limit(self, op, kw, expiry, identifier):
        until = (
            None
            if expiry is None
            else self.runner.tick + math.ceil((expiry - time.time()) * HZ)
        )
        profile = (
            None
            if kw is None
            else {"id": identifier, "expiry": expiry, "kw": kw, "until": until}
        )
        return await self.control(
            op,
            kind="limit",
            kw=kw,
            until=until,
            on_accept=lambda: self.runner.put("limit/" + self.name, profile),
        )

    def observe(self, runner):
        """Called inside the host's completed-interval database transaction."""
        tx, unit = self.tx, self.unit
        state = tx.get("state")
        visit = self.contact()
        changed = False
        profile = runner.get("limit/" + self.name)
        if profile and unit["limit"] is None:
            runner.put("limit/" + self.name, None)
        if visit and not tx:
            self.tx = tx = {
                "state": "waiting",
                "visit": visit,
                "attempt": unit["attempt"],
                "lead": unit["engaged"] + 1,
                "token": "VID:" + self.location["driver_tokens"][visit],
                "samples": [],
                "deadline": time.time() + 30,
                "opening": round(unit["opening_wh"]),
            }
            changed = True
        pending = state in ("waiting", "authorizing", "starting", "uncertain", "denied")
        blocked = state == "stopping" and unit["attempt"] != tx["attempt"]
        if (
            visit
            and (pending or blocked)
            and (state == "denied" or time.time() >= tx["deadline"])
        ):
            self.submit(
                f"deny-{unit['attempt']}",
                kind="admission",
                visit=visit,
                attempt=unit["attempt"],
                allow=False,
            )
        if state == "confirmed":
            if visit == tx["visit"] and unit["attempt"] == tx["attempt"]:
                if unit["charging"]:
                    tx.update(state="active", next_sample=runner.tick)
                elif time.time() >= tx["deadline"] or unit["fault"] or unit["disabled"]:
                    tx.update(
                        state="stopping",
                        reason="DeAuthorized",
                        final=tx["opening"],
                        ended=stamp(),
                    )
                    self.submit(
                        f"deny-{tx['attempt']}",
                        kind="admission",
                        visit=visit,
                        attempt=tx["attempt"],
                        allow=False,
                    )
                else:
                    self.submit(
                        f"admit-{tx['attempt']}",
                        kind="admission",
                        visit=visit,
                        attempt=tx["attempt"],
                        allow=True,
                    )
            else:
                tx.update(state="stopping", final=round(unit["wh"]), ended=stamp())
            changed = True
        if state == "active":
            if not unit["charging"] or tx["attempt"] != unit["attempt"]:
                tx.update(state="stopping", final=round(unit["wh"]), ended=stamp())
                changed = True
            elif runner.tick >= tx["next_sample"]:
                tx["next_sample"] += 15 * HZ
                if len(tx["samples"]) >= 32:
                    # Preserve the in-flight sample and id for retransmission.
                    tx["samples"].pop(1 if "meter_call" in tx else 0)
                    runner.event(
                        "ocpp",
                        station=self.name,
                        action="Sampling gap",
                        transaction=tx["transaction"],
                    )
                    tx["gaps"] = tx.get("gaps", 0) + 1
                tx["samples"].append(
                    {
                        "timestamp": stamp(),
                        "sampled_value": [
                            {
                                "value": str(round(unit["wh"])),
                                "measurand": "Energy.Active.Import.Register",
                                "unit": "Wh",
                            },
                            {
                                "value": str(round(unit["kw"] * 1000)),
                                "measurand": "Power.Active.Import",
                                "unit": "W",
                            },
                        ],
                    }
                )
                changed = True
        if state in ("waiting", "denied", "authorizing") and not visit:
            self.tx = {}
            changed = True
        if changed:
            runner.put("transaction/" + self.name, self.tx)

    async def transaction(self, cp):
        tx = self.tx
        state = tx.get("state")
        if state == "waiting" and self.remote_only and not tx.get("remote_requested"):
            return
        if (
            state in ("waiting", "authorizing")
            and self.contact() == tx["visit"]
            and time.time() < tx["deadline"]
        ):
            if self.runner.mode == "managed":
                tx.update(state="authorizing")
                self.save()
                authorized = await cp.authorize(tx)
                if self.tx is not tx:
                    return
                if not authorized:
                    tx["state"] = "denied"
                    self.save()
                    return
            if self.contact() != tx["visit"] or time.time() >= tx["deadline"]:
                return
            tx.update(state="starting", start_call=str(uuid.uuid4()))
            self.save()
            accepted, transaction = await cp.begin(tx)
            if (
                accepted
                and time.time() < tx["deadline"]
                and self.contact() == tx["visit"]
            ):
                tx.update(state="confirmed", transaction=transaction)
            elif accepted or self.protocol == "ocpp2.0.1":
                tx.update(
                    state="stopping",
                    transaction=transaction,
                    reason="DeAuthorized",
                    final=tx["opening"],
                    ended=stamp(),
                )
                self.submit(
                    f"deny-{tx['attempt']}",
                    kind="admission",
                    visit=tx["visit"],
                    attempt=tx["attempt"],
                    allow=False,
                )
            else:
                tx["state"] = "denied"
            self.save()
        elif state in ("active", "stopping") and tx["samples"]:
            sample = tx["samples"][0]
            tx.setdefault("meter_call", str(uuid.uuid4()))
            self.save()
            await cp.reading(tx, sample, tx["meter_call"])
            del tx["meter_call"]
            if tx["samples"] and tx["samples"][0] is sample:
                tx["samples"].pop(0)
            self.save()
        elif state == "stopping":
            tx.setdefault("stop_call", str(uuid.uuid4()))
            self.save()
            await cp.end(tx)
            if self.contact() == tx["visit"] and self.unit["attempt"] == tx["attempt"]:
                self.tx = {
                    "state": "denied",
                    "visit": tx["visit"],
                    "attempt": tx["attempt"],
                    "deadline": 0,
                }
            else:
                self.tx = {}
            self.save()

    async def session(self, cp):
        boot = await cp.boot()
        if boot.status != "Accepted":
            raise ConnectionError("registration declined")
        self.online = True
        interval = max(1, boot.interval)
        due = time.monotonic() + interval
        prior = {}
        while not self.reboot:
            if time.monotonic() >= due:
                await cp.heartbeat()
                due = time.monotonic() + interval
            unit = self.unit
            for i in range(len(unit["leads"])):
                if unit["fault"]:
                    status = "Faulted"
                elif unit["disabled"] or unit["engaged"] not in (None, i):
                    status = "Unavailable"
                elif unit["charging"]:
                    status = "Charging" if unit["kw"] > 0 else "SuspendedEVSE"
                elif unit["engaged"] is not None:
                    status = "Preparing" if self.contact() else "Finishing"
                else:
                    status = "Available"
                if prior.get(i) != status:
                    await cp.status(i + 1, status)
                    prior[i] = status
            await self.transaction(cp)
            await asyncio.sleep(0.1)

    async def connect(self, client, base):
        delay = 1
        while True:
            tasks = []
            try:
                self.reboot = False
                async with client.ws_connect(
                    base.rstrip("/") + "/" + self.name,
                    protocols=(self.protocol,),
                    max_msg_size=65536,
                ) as ws:
                    if ws.protocol != self.protocol:
                        raise ConnectionError("unexpected OCPP version")
                    cp = (Client201 if self.protocol == "ocpp2.0.1" else Client)(
                        self, Socket(ws, self)
                    )
                    tasks = [
                        asyncio.create_task(f) for f in (cp.start(), self.session(cp))
                    ]
                    done, _ = await asyncio.wait(
                        tasks, return_when=asyncio.FIRST_COMPLETED
                    )
                    for completed in done:
                        if not completed.cancelled() and (
                            error := completed.exception()
                        ):
                            self.runner.event(
                                "connection",
                                station=self.name,
                                error=type(error).__name__,
                            )
                    delay = 1 if self.online else min(30, delay * 2)
            except Exception as exc:  # noqa: BLE001 -- isolate transport failures per station
                self.runner.event(
                    "connection", station=self.name, error=type(exc).__name__
                )
            finally:
                self.online = False
                for task in tasks:
                    task.cancel()
                await asyncio.gather(*tasks, return_exceptions=True)
                if self.tx.get("state") == "starting":
                    self.tx["state"] = "uncertain"
                    self.save()
            await asyncio.sleep(delay)
            delay = min(30, delay * 2)
