"""Measure count fit for whole station records. See evidence.md for the three CSV inputs."""

import csv
import hashlib
import sys
from collections import Counter, defaultdict
from pathlib import Path


def rows(path):
    with path.open("rb") as data:
        digest = hashlib.sha256()
        for chunk in iter(lambda: data.read(1024 * 1024), b""):
            digest.update(chunk)
    print(path.name, digest.hexdigest())
    with path.open(newline="", encoding="utf-8-sig") as data:
        yield from csv.DictReader(data)


def report(label, sizes):
    hist = Counter(sizes)
    n = sum(hist.values())
    ports = sum(k * v for k, v in hist.items())
    if not n or min(hist) <= 0:
        raise ValueError(f"Empty or invalid counts for {label}")
    print(f"{label}: {n:,} records, {ports:,} ports")
    for limit in (1, 2, 4, 8, 12, 16, 24, 32, 64, 128):
        fit = sum(v for k, v in hist.items() if k <= limit)
        covered = sum(k * v for k, v in hist.items() if k <= limit)
        print(f" <= {limit:3}  {fit:6} ({fit / n:6.2%})   {covered:7} ({covered / ports:6.2%})")


def afdc(folder, country):
    fields = ("EV Level1 EVSE Num", "EV Level2 EVSE Num", "EV DC Fast Count")
    stations, addresses, stats = {}, Counter(), Counter()
    for r in rows(folder / f"{country}.csv"):
        if (r["Country"], r["Fuel Type Code"], r["Status Code"], r["Access Code"]) != (
            country, "ELEC", "E", "public"
        ):
            continue
        sid = r["ID"]
        if not sid or sid in stations:
            raise ValueError("Missing or repeated AFDC station ID")
        l1, l2, dc = (int(r[f] or 0) for f in fields)
        n = l1 + l2 + dc
        if not n:
            stats["no numeric ports"] += 1
            continue
        stations[sid] = n
        # Sensitivity check only. One address may have multiple distinct operations.
        key = tuple(r[k].strip().casefold() for k in ("State", "City", "Street Address"))
        addresses[key if all(key) else sid] += n
        stats["L1 ports"] += l1
        stats["L2 ports"] += l2
        stats["DC ports"] += dc
        stats["mixed" if dc and l1 + l2 else "DC only" if dc else "AC only"] += 1
        stats["AC only over 8"] += not dc and n > 8
        stats["over 8"] += n > 8
        stats["CHAdeMO listed"] += "CHADEMO" in r["EV Connector Types"].split()
        stats["blank facility"] += not r["Facility Type"].strip()
        stats["restricted"] += r["Restricted Access"] == "true"
    print(dict(stats))
    report(country, stations.values())
    report(f"{country} address sensitivity", addresses.values())


def irve(folder):
    # Require agreement between the declared count and distinct roaming point IDs.
    points, totals = defaultdict(set), defaultdict(set)
    rejected, settings = set(), defaultdict(set)
    owners = {}
    raw = 0
    for r in rows(folder / "FR.csv"):
        raw += 1
        sid, pid = (r[k].strip().upper() for k in ("id_station_itinerance", "id_pdc_itinerance"))
        if not sid or sid.startswith("NON CONC"):
            continue
        if not pid or pid.startswith("NON CONC") or not r["condition_acces"].endswith(" libre"):
            rejected.add(sid)
            continue
        if owners.setdefault(pid, sid) != sid:
            rejected.update((sid, owners[pid]))
        points[sid].add(pid)
        totals[sid].add(int(r["nbre_pdc"] or 0))
        settings[sid].add(r["implantation_station"].split()[0])
    sample = {s: len(p) for s, p in points.items() if s not in rejected and totals[s] == {len(p)}}
    print(raw, "raw rows")
    print(Counter(next(iter(settings[s])) if len(settings[s]) == 1 else "mixed" for s in sample))
    report("FR consistent public subset", sample.values())


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("Usage: python3 measure.py DIRECTORY_WITH_CA_US_FR_CSV")
    folder = Path(sys.argv[1])
    for country in ("CA", "US"):
        afdc(folder, country)
    irve(folder)
