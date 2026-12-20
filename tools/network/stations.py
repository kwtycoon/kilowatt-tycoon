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
from runtime import HZ, PADS

MAX_STACK_LEVEL = 200
MAX_PROFILES = 64


def ceiling(profile, connector, now):
    """Normalize one currently active station-wide period in watts."""
    schedule = profile["charging_schedule"]
    periods = schedule["charging_schedule_period"]
    if (
        connector != 0
        or profile["charging_profile_purpose"] != "ChargePointMaxProfile"
        or profile["charging_profile_kind"] != "Absolute"
        or type(profile["stack_level"]) is not int
        or not 0 <= profile["stack_level"] <= MAX_STACK_LEVEL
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
        "offline",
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
        if self.station.reboot_after:
            frame = json.loads(text)
            if frame[:2] == [3, self.station.reboot_after]:
                self.station.reboot_after = None
                self.station.reboot = True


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
                "OtherError" if self.link.unit["active_fault"] else "NoError",
                status,
                timestamp=self.link.runner.utc,
            ),
            suppress=False,
        )

    async def authorize(self, tx):
        auth = await self.call(call.Authorize(tx["token"]), suppress=False)
        return auth.id_tag_info["status"] == "Accepted"

    async def begin(self, tx):
        accepted = await self.call(
            call.StartTransaction(tx["lead"], tx["token"], tx["opening"], tx["started"]),
            unique_id=tx["start_call"],
            suppress=False,
        )
        return accepted.id_tag_info["status"] == "Accepted", accepted.transaction_id

    async def reading(self, tx, sample, uid):
        # Only 2.0.1 can say that a reading was taken offline.
        sample = {k: v for k, v in sample.items() if k != "offline"}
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

    @on(Action.get_configuration)
    async def settings(self, key=None, **extra):
        config = {
            "ChargeProfileMaxStackLevel": str(MAX_STACK_LEVEL),
            "MaxChargingProfilesInstalled": str(MAX_PROFILES),
            "ChargingScheduleAllowedChargingRateUnit": "Power",
            "ChargingScheduleMaxPeriods": "1",
        }
        return call_result.GetConfiguration(
            configuration_key=[
                {"key": k, "readonly": True, "value": v}
                for k, v in config.items() if not key or k in key
            ] or None,
            unknown_key=[k for k in key or [] if k not in config] or None,
        )

    @on(Action.set_charging_profile)
    async def profile(self, connector_id, cs_charging_profiles, call_unique_id):
        s = self.link
        try:
            kw, expiry = ceiling(cs_charging_profiles, connector_id, self.link.runner.instant)
            ok = await s.limit(
                call_unique_id, kw, expiry, cs_charging_profiles["charging_profile_id"],
                cs_charging_profiles["stack_level"],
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
        ok = (
            connector_id in (None, 0)
            and charging_profile_purpose in (None, "ChargePointMaxProfile")
            and await s.clear_limit(call_unique_id, id, stack_level)
        )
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
        return call_result.Reset(await self.link.reset(call_unique_id, type))


class Station:
    def __init__(self, runner, name, protocol="ocpp2.0.1", remote_only=False):
        self.remote_only = remote_only
        self.protocol = protocol
        self.runner, self.name = runner, name
        self.site, self.index = PADS[name]
        self.online = self.reboot = False
        # Heartbeat interval from the accepted boot. Without one, the next
        # connection has to register.
        self.interval = None
        self.tasks = []
        self.reboot_after = None
        self.boot_reason = runner.get("boot/" + name) or "PowerUp"
        self.waiting_reset = False
        self.delegated = runner.mode == "managed" or name == "AC-03"
        self.tx = runner.get("transaction/" + name, {})
        if self.tx.get("state") == "starting":
            self.tx["state"] = "uncertain"
            self.save()
        self.profile_lock = asyncio.Lock()
        self.profiles = runner.get("limit/" + name) or []
        runner.before.append(self.expire_limits)
        runner.listeners.append(self.observe)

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
            self.finish(tx["opening"], transaction=transaction, reason="DeAuthorized")
        self.save()
        self.runner.event(
            "recovery", station=self.name, action="Reconciled start", call=start_call
        )

    def save(self):
        with self.runner.db:
            self.runner.put("transaction/" + self.name, self.tx)

    def finish(self, final, **fields):
        """The visit is over. The CSMS hears of it once it is connected."""
        self.tx.update(
            state="stopping",
            final=final,
            ended=self.runner.utc,
            offline=not self.online,
            **fields,
        )

    def disconnected(self):
        """OCPP 2.0.1 also marks what still had to go out as offline."""
        self.online = False
        events = list(self.tx.get("samples", ()))
        if self.tx.get("state") in ("starting", "stopping"):
            events.append(self.tx)
        for event in events:
            event["offline"] = True
        if events:
            self.save()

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
            and self.runner.instant < self.tx["deadline"]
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

    def power_off(self):
        restart = self.unit["restart"] or {}
        mode = restart.get("cycling", {}).get("mode", "")
        return self.unit["isolated"] and not mode.startswith("evse_")

    def reachable(self):
        return not self.power_off() and not self.unit["offline"]

    async def reset(self, op, kind, evse=None):
        if self.runner.mode != "managed" or evse not in (None, 1):
            return "Rejected"
        mode = {"Hard": "immediate", "Soft": "soft", "Immediate": "immediate", "OnIdle": "on_idle"}[kind]
        if evse is not None:
            mode = "evse_" + mode
        scheduled = False

        def accepted():
            nonlocal scheduled
            scheduled = "waiting" in (self.unit["restart"] or {})
            if not scheduled and self.tx.get("state") in ("active", "confirmed"):
                self.tx["reason"] = kind + "Reset"
                self.runner.put("transaction/" + self.name, self.tx)
            if evse is None:
                if scheduled:
                    self.waiting_reset = True
                else:
                    # Send the response on the original connection before restarting.
                    self.reboot_after = op
                    self.interval = None
                    self.boot_reason = "RemoteReset"
                    self.runner.put("boot/" + self.name, self.boot_reason)

        if not await self.control(op, kind="power_cycle", mode=mode, on_accept=accepted):
            return "Rejected"
        return "Scheduled" if scheduled else "Accepted"

    def active_profiles(self):
        return [p for p in self.profiles if p["until"] is None or p["until"] > self.runner.tick]

    def publish_limit(self, op, profiles):
        # Only the highest priority contributes to the named station limit.
        # Save every matching profile atomically with the accepted command.
        profiles.sort(key=lambda p: p["level"], reverse=True)
        top = profiles[0] if profiles else {}

        def commit():
            self.profiles = profiles
            self.runner.put("limit/" + self.name, profiles or None)

        return self.runner.submit(
            "csms/" + self.name, op,
            {
                "type": "operate",
                "network_id": self.runner.state["network_id"],
                "operation": {
                    "kind": "constraint", "charger": self.unit["charger_id"],
                    "source": "ocpp", "kw": top.get("kw"), "until": top.get("until"),
                },
            },
            on_accept=commit,
        )

    def expire_limits(self, runner):
        # A queued edit already accounts for expired entries at this tick.
        # Select the fallback before the first interval after expiry.
        if self.profiles and not self.profile_lock.locked():
            active = self.active_profiles()
            if len(active) != len(self.profiles):
                self.publish_limit(f"expire-{runner.tick}", active)

    async def apply_profiles(self, op, profiles):
        if not self.online or len(profiles) > MAX_PROFILES:
            return False
        try:
            result = await asyncio.shield(self.publish_limit(op, profiles))
        except ValueError:
            return False
        return not result["reason"]

    async def limit(self, op, kw, expiry, identifier, level=0):
        if type(level) is not int or not 0 <= level <= MAX_STACK_LEVEL:
            return False
        async with self.profile_lock:
            until = None if expiry is None else self.runner.tick_at(expiry)
            if until is not None and until <= self.runner.tick:
                return False
            profiles = [
                p for p in self.active_profiles()
                if p["id"] != identifier and p["level"] != level
            ]
            profiles.append({"id": identifier, "level": level, "kw": kw, "until": until})
            return await self.apply_profiles(op, profiles)

    async def clear_limit(self, op, identifier, level):
        async with self.profile_lock:
            current = self.active_profiles()
            remaining = [
                p for p in current
                if identifier not in (None, p["id"]) or level not in (None, p["level"])
            ]
            return len(remaining) != len(current) and await self.apply_profiles(op, remaining)

    def observe(self, runner):
        """Called inside the host's completed-interval database transaction."""
        tx, unit = self.tx, self.unit
        state = tx.get("state")
        visit = self.contact()
        changed = False
        if unit["breaker_open"] or self.location["main_breaker_open"]:
            if self.boot_reason != "PowerUp":
                self.boot_reason = "PowerUp"
                runner.put("boot/" + self.name, self.boot_reason)
            self.reboot = True
            self.interval = None
            self.waiting_reset = False
            self.online = False
            if state in ("active", "confirmed"):
                tx["reason"] = "PowerLoss"
                changed = True
        elif self.waiting_reset and unit["restart"] is None:
            self.waiting_reset = False
            self.boot_reason = "RemoteReset"
            runner.put("boot/" + self.name, self.boot_reason)
            self.reboot = True
            self.interval = None
        elif (unit["restart"] or {}).get("waiting", {}).get("mode") == "on_idle":
            self.waiting_reset = True
        if unit["offline"]:
            # The connection goes down with the radio link. The visit goes on.
            self.online = False
            for task in self.tasks:
                task.cancel()
        if visit and not tx and not unit["isolated"]:
            self.tx = tx = {
                "state": "waiting",
                "visit": visit,
                "attempt": unit["attempt"],
                "lead": unit["engaged"] + 1,
                "token": "VID:" + self.location["driver_tokens"][visit],
                "samples": [],
                "deadline": self.runner.instant + 30,
                "opening": round(unit["opening_wh"]),
            }
            changed = True
        pending = state in ("waiting", "authorizing", "starting", "uncertain", "denied")
        blocked = state == "stopping" and unit["attempt"] != tx["attempt"]
        if (
            visit
            and (pending or blocked)
            and (state == "denied" or self.runner.instant >= tx["deadline"])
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
                elif self.runner.instant >= tx["deadline"] or unit["active_fault"] or unit["disabled"]:
                    self.finish(tx["opening"], reason="DeAuthorized")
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
                self.finish(round(unit["wh"]))
            changed = True
        if state == "active":
            if tx.get("thinned") and not tx["samples"]:
                # Everything has gone out. Back to the usual interval.
                tx.update(thinned=0, next_sample=runner.tick)
            if not unit["charging"] or tx["attempt"] != unit["attempt"]:
                self.finish(round(unit["wh"]))
                changed = True
            elif runner.tick >= tx["next_sample"]:
                if len(tx["samples"]) >= 32:
                    # Drop every other reading and take half as many until
                    # they have all gone out. A long outage stays evenly
                    # covered. The first can be in flight and keeps its id.
                    gap = len(tx["samples"][1::2])
                    del tx["samples"][1::2]
                    tx["thinned"] = tx.get("thinned", 0) + 1
                    runner.event(
                        "ocpp",
                        station=self.name,
                        action="Sampling gap",
                        transaction=tx["transaction"],
                    )
                    tx["gaps"] = tx.get("gaps", 0) + gap
                tx["next_sample"] += 15 * HZ << tx.get("thinned", 0)
                tx["samples"].append(
                    {
                        "timestamp": self.runner.utc,
                        "offline": not self.online,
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
            and self.runner.instant < tx["deadline"]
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
            if self.contact() != tx["visit"] or self.runner.instant >= tx["deadline"]:
                return
            tx.update(
                state="starting",
                start_call=str(uuid.uuid4()),
                started=self.runner.utc,
            )
            self.save()
        if tx.get("state") == "starting":
            # Repeated with the same ID and time if the radio link was lost
            # before the answer arrived.
            accepted, transaction = await cp.begin(tx)
            if (
                accepted
                and self.runner.instant < tx["deadline"]
                and self.contact() == tx["visit"]
            ):
                tx.update(state="confirmed", transaction=transaction)
            elif accepted or self.protocol == "ocpp2.0.1":
                self.finish(tx["opening"], transaction=transaction, reason="DeAuthorized")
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
        if self.interval is None:
            boot = await cp.boot()
            if boot.status != "Accepted":
                raise ConnectionError("registration declined")
            self.interval = max(1, boot.interval)
            if self.boot_reason != "PowerUp":
                self.boot_reason = "PowerUp"
                with self.runner.db:
                    self.runner.put("boot/" + self.name, None)
        self.online = True
        interval = self.interval
        due = time.monotonic() + interval
        prior = {}
        # What was stored goes first, then the current status.
        while not self.reboot and (
            self.tx.get("samples") or self.tx.get("state") in ("starting", "stopping")
        ):
            await self.transaction(cp)
        while not self.reboot:
            if self.reboot_after:
                await asyncio.sleep(0.01)
                continue
            if time.monotonic() >= due:
                await cp.heartbeat()
                due = time.monotonic() + interval
            unit = self.unit
            for i in range(len(unit["leads"])):
                if unit["active_fault"]:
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
        # A soft or immediate reset can still report its final register on
        # this connection. Hard resets and physical outages report after boot.
        while self.tx.get("state") == "stopping" and self.tx.get("reason") in ("SoftReset", "ImmediateReset"):
            await self.transaction(cp)

    async def connect(self, client, base):
        delay = 1
        while True:
            if self.runner.state is None or not self.reachable():
                await asyncio.sleep(0.1)
                continue
            try:
                self.reboot = False
                self.reboot_after = None
                async with client.ws_connect(
                    base.rstrip("/") + "/" + self.name,
                    protocols=(self.protocol,),
                    max_msg_size=65536,
                ) as ws:
                    if ws.protocol != self.protocol:
                        raise ConnectionError("unexpected OCPP version")
                    if not self.reachable():
                        continue
                    cp = (Client201 if self.protocol == "ocpp2.0.1" else Client)(
                        self, Socket(ws, self)
                    )
                    self.tasks = [
                        asyncio.create_task(f) for f in (cp.start(), self.session(cp))
                    ]
                    done, _ = await asyncio.wait(
                        self.tasks, return_when=asyncio.FIRST_COMPLETED
                    )
                    for completed in done:
                        # Only a lost radio link cancels them. The station
                        # stays registered, reconnects without a boot and
                        # repeats what got no answer.
                        if completed.cancelled():
                            continue
                        self.interval = None
                        if self.tx.get("state") == "starting":
                            self.tx["state"] = "uncertain"
                            self.save()
                        if error := completed.exception():
                            self.runner.event(
                                "connection",
                                station=self.name,
                                error=type(error).__name__,
                            )
                    delay = 1 if self.online or self.interval else min(30, delay * 2)
            except Exception as exc:  # noqa: BLE001 -- isolate transport failures per station
                self.runner.event(
                    "connection", station=self.name, error=type(exc).__name__
                )
            finally:
                for task in self.tasks:
                    task.cancel()
                await asyncio.gather(*self.tasks, return_exceptions=True)
                self.tasks = []
                self.disconnected()
            await asyncio.sleep(delay)
            delay = min(30, delay * 2)
