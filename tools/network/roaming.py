"""OCPI 2.3.0 read models for a pre-provisioned test eMSP.

The pilot uses the game's simulated vehicle identity across protocols.
A CSMS-supplied remote token takes precedence for that attempt only.
"""

from datetime import datetime

from runtime import HZ

OWNER = {"country_code": "US", "party_id": "KWT"}
PARTNER = {"country_code": "US", "party_id": "SIM"}


def tariff(key, price, now):
    component = {"type": "ENERGY", "price": price, "step_size": 1}
    return dict(
        **OWNER,
        id=key,
        currency="USD",
        tax_included="N/A",
        elements=[{"price_components": [component]}],
        last_updated=now,
    )


def price_at(runner, site, unit):
    for visit, data in site["visits"].items():
        if data["outlet"] is not None and site["outlets"][data["outlet"]] is unit:
            booking = runner.state["fleet"].get(visit.removeprefix("fleet-"))
            if visit.startswith("fleet-") and booking:
                return booking["price"]
    return site["price"]


def project(runner, loc, evse, site, unit, now):
    uid = evse["uid"]
    key = "active/" + uid
    current = runner.get(key)
    if not current:
        if not unit["charging"]:
            return
        identifier = f"{uid}-{unit['attempt']}"
        visit = next(
            vid
            for vid, v in site["visits"].items()
            if v["outlet"] is not None
            and site["outlets"][v["outlet"]] is unit
            and v["stage"] == "seated"
        )
        vehicle = site["driver_tokens"][visit]
        tx = runner.get("transaction/" + uid, {})
        remote = (
            tx.get("remote_requested")
            and tx.get("visit") == visit
            and tx.get("attempt") == unit["attempt"]
        )
        token = tx["token"] if remote else vehicle
        ticket = dict(
            **PARTNER, uid=token, type="OTHER", contract_id="US-SIM-" + vehicle
        )
        session = dict(
            **OWNER,
            id=identifier,
            cdr_token=ticket,
            auth_method="COMMAND" if remote else "WHITELIST",
            start_date_time=now,
            location_id=loc["id"],
            evse_uid=uid,
            connector_id=str(unit["engaged"] + 1),
            currency="USD",
            status="ACTIVE",
            kwh=0.0,
            charging_periods=[],
        )
        current = {"session": session, "opening": unit["opening_wh"], "tariffs": []}
        runner.event(
            "ocpi",
            action="Session started",
            station=uid,
            site=site["id"],
            transaction=identifier,
            object_type="Session",
            driver_token=token,
            visit=visit,
            payload={**session, "charging_periods": []},
        )
    session = current["session"]
    identifier = session["id"]
    measured = max(0.0, (unit["wh"] - current["opening"]) / 1000)
    price = price_at(runner, site, unit)
    if price != current.get("rate"):
        code = f"{uid}-{unit['attempt']}-{len(current['tariffs'])}"
        current["tariffs"].append(tariff(code, price, now))
        session["charging_periods"].append(
            {
                "start_date_time": now,
                "tariff_id": code,
                "dimensions": [{"type": "ENERGY", "volume": 0.0}],
            }
        )
        current.update(rate=price, baseline=session["kwh"])
    session["charging_periods"][-1]["dimensions"][0]["volume"] = (
        measured - current["baseline"]
    )
    session.update(kwh=measured, last_updated=now)
    if unit["charging"] and runner.tick % (5 * HZ) == 0:
        runner.event(
            "ocpi",
            action="Session update",
            station=uid,
            site=site["id"],
            transaction=identifier,
            object_type="Session",
            driver_token=session["cdr_token"]["uid"],
            payload=session,
        )
    if not unit["charging"]:
        session.update(status="COMPLETED", end_date_time=now)
        if unit["sale"] is not None:
            # Only a customer settlement can create a priced CDR.
            session["total_cost"] = {"before_taxes": round(unit["sale"], 2)}
            connector = next(
                c for c in evse["connectors"] if c["id"] == session["connector_id"]
            )
            location = {
                k: loc[k] for k in ("id", "address", "city", "country", "coordinates")
            }
            location.update(
                evse_uid=uid,
                evse_id=evse["evse_id"],
                connector_id=connector["id"],
                connector_standard=connector["standard"],
                connector_format=connector["format"],
                connector_power_type=connector["power_type"],
            )
            start = datetime.fromisoformat(session["start_date_time"])
            hours = (datetime.fromisoformat(now) - start).total_seconds() / 3600
            cdr = {
                k: session[k]
                for k in (
                    "id",
                    "start_date_time",
                    "end_date_time",
                    "cdr_token",
                    "auth_method",
                    "currency",
                    "charging_periods",
                    "total_cost",
                    "last_updated",
                )
            }
            cdr.update(
                OWNER,
                session_id=identifier,
                cdr_location=location,
                tariffs=current["tariffs"],
                total_energy=measured,
                total_time=max(0.0, hours),
            )
            runner.put("cdrs/" + identifier, cdr)
            runner.event(
                "ocpi",
                action="CDR",
                station=uid,
                site=site["id"],
                transaction=identifier,
                object_type="CDR",
                payload=cdr,
                driver_token=session["cdr_token"]["uid"],
            )
        current = None
    runner.put(key, current)
    runner.put("sessions/" + identifier, session)
