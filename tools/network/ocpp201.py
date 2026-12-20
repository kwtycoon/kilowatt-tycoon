"""OCPP 2.0.1. Each cabinet has EVSE 1 and its installed connector numbers."""

from ocpp.routing import on
from ocpp.v201 import ChargePoint, call, call_result
from ocpp.v201.enums import Action


class Client201(ChargePoint):
    def __init__(self, link, socket):
        self.link = link
        super().__init__(link.name, socket, response_timeout=10)

    async def boot(self):
        return await self.call(
            call.BootNotification(
                charging_station={
                    "model": "KWT virtual",
                    "vendor_name": "Kilowatt Tycoon",
                },
                reason=self.link.boot_reason,
            ),
            suppress=False,
        )

    async def heartbeat(self):
        return await self.call(call.Heartbeat(), suppress=False)

    async def status(self, lead, value):
        if value in ("Preparing", "Finishing", "Charging", "SuspendedEVSE"):
            value = "Occupied"
        await self.call(
            call.StatusNotification(self.link.runner.utc, value, 1, lead), suppress=False
        )

    async def authorize(self, tx):
        response = await self.call(call.Authorize(self.token(tx)), suppress=False)
        return response.id_token_info["status"] == "Accepted"

    @staticmethod
    def token(tx):
        return {"id_token": tx["token"], "type": tx.get("token_type", "Local")}

    async def event(self, tx, phase, reason, sample, uid):
        info = {"transaction_id": tx["transaction"]}
        if phase == "Started" and "remote_id" in tx:
            info["remote_start_id"] = tx["remote_id"]
            reason = "RemoteStart"
        if phase == "Ended":
            info["stopped_reason"] = tx.get("reason", "Local")
        meter = {
            "timestamp": sample["timestamp"],
            "sampled_value": [
                {
                    "value": float(s["value"]),
                    "measurand": s["measurand"],
                    "unit_of_measure": {"unit": s["unit"]},
                    "context": {
                        "Started": "Transaction.Begin",
                        "Updated": "Sample.Periodic",
                        "Ended": "Transaction.End",
                    }[phase],
                }
                for s in sample["sampled_value"]
            ],
        }
        request = call.TransactionEvent(
            phase,
            sample["timestamp"],
            reason,
            tx["sequence"],
            info,
            evse={"id": 1, "connector_id": tx["lead"]},
            meter_value=[meter],
            id_token=self.token(tx) if phase == "Started" else None,
            offline=sample.get("offline") or None,
        )
        response = await self.call(request, unique_id=uid, suppress=False)
        tx["sequence"] += 1
        return response

    async def begin(self, tx):
        # Station-originated ID persists even if the response is lost.
        tx.update(transaction=tx["start_call"], sequence=0)
        self.link.save()
        sample = {
            "timestamp": tx["started"],
            "offline": tx.get("offline"),
            "sampled_value": [
                {
                    "value": tx["opening"],
                    "measurand": "Energy.Active.Import.Register",
                    "unit": "Wh",
                }
            ],
        }
        result = await self.event(tx, "Started", "Authorized", sample, tx["start_call"])
        accepted = (
            not result.id_token_info or result.id_token_info["status"] == "Accepted"
        )
        return accepted, tx["transaction"]

    async def reading(self, tx, sample, uid):
        await self.event(tx, "Updated", "MeterValuePeriodic", sample, uid)

    async def end(self, tx):
        sample = {
            "timestamp": tx["ended"],
            "offline": tx.get("offline"),
            "sampled_value": [
                {
                    "value": tx["final"],
                    "measurand": "Energy.Active.Import.Register",
                    "unit": "Wh",
                }
            ],
        }
        reason = {
            "Remote": "RemoteStop",
            "DeAuthorized": "Deauthorized",
            "ImmediateReset": "ResetCommand",
            "PowerLoss": "AbnormalCondition",
        }.get(tx.get("reason"), "EnergyLimitReached")
        await self.event(tx, "Ended", reason, sample, tx["stop_call"])

    @on(Action.get_variables)
    async def settings(self, get_variable_data, **extra):
        from stations import MAX_PROFILES, MAX_STACK_LEVEL

        values = {
            "ProfileStackLevel": str(MAX_STACK_LEVEL),
            "MaxChargingProfilesInstalled": str(MAX_PROFILES),
            "ChargingScheduleMaxPeriods": "1",
        }
        results = []
        for item in get_variable_data:
            component, variable = item["component"], item["variable"]
            result = {"component": component, "variable": variable}
            if component["name"] != "SmartChargingCtrlr" or "evse" in component or "instance" in component:
                status = "UnknownComponent"
            elif variable["name"] not in values or "instance" in variable:
                status = "UnknownVariable"
            elif item.get("attribute_type", "Actual") != "Actual":
                status = "NotSupportedAttributeType"
            else:
                status = "Accepted"
                result["attribute_value"] = values[variable["name"]]
            result["attribute_status"] = status
            results.append(result)
        return call_result.GetVariables(results)

    @on(Action.set_charging_profile)
    async def profile(self, evse_id, charging_profile, call_unique_id, **extra):
        from stations import ceiling

        try:
            if (
                evse_id != 0
                or charging_profile["charging_profile_purpose"]
                != "ChargingStationMaxProfile"
                or len(charging_profile["charging_schedule"]) != 1
            ):
                raise ValueError("only a station limit is supported")
            profile = dict(
                charging_profile,
                charging_profile_purpose="ChargePointMaxProfile",
                charging_schedule=charging_profile["charging_schedule"][0],
            )
            kw, expiry = ceiling(profile, 0, self.link.runner.instant)
            ok = await self.link.limit(
                call_unique_id, kw, expiry, charging_profile["id"], charging_profile["stack_level"]
            )
        except (KeyError, IndexError, TypeError, ValueError):
            ok = False
        return call_result.SetChargingProfile("Accepted" if ok else "Rejected")

    @on(Action.clear_charging_profile)
    async def clear(
        self,
        call_unique_id,
        charging_profile_id=None,
        charging_profile_criteria=None,
        **extra,
    ):
        c = charging_profile_criteria or {}
        ok = (
            c.get("evse_id", 0) == 0
            and c.get("charging_profile_purpose", "ChargingStationMaxProfile") == "ChargingStationMaxProfile"
            and await self.link.clear_limit(call_unique_id, charging_profile_id, c.get("stack_level"))
        )
        return call_result.ClearChargingProfile("Accepted" if ok else "Unknown")

    @on(Action.change_availability)
    async def availability(
        self, operational_status, call_unique_id, evse=None, **extra
    ):
        s = self.link
        if not s.delegated or (evse and (evse["id"] != 1 or "connector_id" in evse)):
            return call_result.ChangeAvailability("Rejected")
        enabled = operational_status == "Operative"
        busy = s.unit["engaged"] is not None
        ok = await s.control(call_unique_id, kind="availability", enabled=enabled)
        return call_result.ChangeAvailability(
            ("Scheduled" if busy and not enabled else "Accepted") if ok else "Rejected"
        )

    @on(Action.request_stop_transaction)
    async def stop(self, transaction_id, call_unique_id, **extra):
        ok = await self.link.remote_stop(transaction_id, call_unique_id)
        return call_result.RequestStopTransaction("Accepted" if ok else "Rejected")

    @on(Action.request_start_transaction)
    async def start_request(
        self,
        id_token,
        remote_start_id,
        call_unique_id,
        evse_id=None,
        charging_profile=None,
        **extra,
    ):
        s = self.link
        ready = (
            s.awaiting_request() and evse_id in (None, 1) and charging_profile is None
        )
        if ready:
            s.tx.update(
                token=id_token["id_token"],
                token_type=id_token["type"],
                remote_id=remote_start_id,
                remote_requested=True,
            )
            s.save()
        return call_result.RequestStartTransaction("Accepted" if ready else "Rejected")

    @on(Action.reset)
    async def reset(self, type, call_unique_id, evse_id=None, **extra):
        return call_result.Reset(await self.link.reset(call_unique_id, type, evse_id))
