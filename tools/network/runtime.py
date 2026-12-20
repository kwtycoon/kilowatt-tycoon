"""Local owner of a fixed-step Bevy process and its input journal."""

import asyncio
import fcntl
import hashlib
import json
import sqlite3
import time
from collections import deque
from datetime import UTC, datetime, timedelta
from pathlib import Path
from zoneinfo import ZoneInfo

HZ = 30
CHECKPOINT_INTERVAL = 30 * HZ
ZONES = ["America/New_York", "America/Los_Angeles"]
PADS = {
    "DC-01": (1, 0),
    "DC-02": (1, 1),
    "AC-01": (2, 0),
    "AC-02": (2, 1),
    "AC-03": (2, 2),
}


def host_millis():
    return time.time_ns() // 1_000_000


def stamp():
    return datetime.now(UTC).isoformat(timespec="milliseconds").replace("+00:00", "Z")


def encode(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def configs(mode, epoch, traffic_profile="realistic"):
    def offset(zone):
        return int(datetime.fromtimestamp(epoch, ZoneInfo(zone)).utcoffset().total_seconds())

    return [
        {
            "site": i + 1,
            "layout": layout,
            "seed": 42,
            "utc_offset_seconds": offset(ZONES[i]),
            "traffic_profile": traffic_profile,
            "supervised": mode != "local",
        }
        for i, layout in enumerate(("Edison", "FirstStreet"))
    ]


class Runner:
    """Restore a committed native world and replay its tail with adapters detached."""

    def __init__(self, binary, directory, mode="local", backend=None):
        directory = Path(directory)
        directory.mkdir(parents=True, exist_ok=True)
        self.lock = (directory / "owner.lock").open("a")
        try:
            fcntl.flock(self.lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            self.lock.close()
            raise RuntimeError("another runner owns this network") from None
        self.binary, self.mode = binary, mode
        self.identity = [
            4,
            mode,
            hashlib.sha256((backend or "local").encode()).hexdigest(),
        ]
        self.db = sqlite3.connect(directory / "pilot.sqlite")
        self.db.executescript("""
            PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS data(key TEXT PRIMARY KEY,value TEXT);
            CREATE TABLE IF NOT EXISTS work_log(sequence INTEGER PRIMARY KEY,data TEXT);
            CREATE TABLE IF NOT EXISTS commands(
              sender TEXT, op TEXT, body TEXT, tick INTEGER, reason TEXT, PRIMARY KEY(sender,op));
            CREATE INDEX IF NOT EXISTS accepted_ticks ON commands(tick) WHERE reason IS NULL;
        """)
        self.tick = self.seq = 0
        self.anchor = None
        self.feed = deque(maxlen=512)
        self.pending = {}
        self.state = None
        self.process = None
        self.last = 0
        self.lag = self.missed = 0
        self.listeners = []
        self.before = []
        self.on_accept = {}

    def get(self, key, default=None):
        found = self.db.execute("SELECT value FROM data WHERE key=?", (key,)).fetchone()
        return json.loads(found[0]) if found else default

    def put(self, key, value):
        self.db.execute("INSERT OR REPLACE INTO data VALUES(?,?)", (key, encode(value)))

    def items(self, prefix):
        for (value,) in self.db.execute(
            "SELECT value FROM data WHERE key GLOB ? ORDER BY key", (prefix + "*",)
        ):
            yield json.loads(value)

    def event(self, source, **details):
        self.seq += 1
        self.feed.append(
            dict(
                sequence=self.seq, utc=self.utc, tick=self.tick, source=source, **details
            )
        )

    async def exchange(self, value):
        self.process.stdin.write((encode(value) + "\n").encode())
        await self.process.stdin.drain()
        line = await asyncio.wait_for(self.process.stdout.readline(), 30)
        if not line:
            raise RuntimeError(f"simulation stopped after tick {self.tick}")
        return json.loads(line)

    @property
    def clock(self):
        return (self.state if self.state is not None else self.meta)["clock"]

    @property
    def utc(self):
        return self.clock["utc"]

    @property
    def instant(self):
        return self.epoch + self.tick / HZ

    def timestamp(self, tick):
        origin = datetime.fromtimestamp(self.epoch, UTC)
        instant = origin + timedelta(milliseconds=tick * 1000 // HZ)
        return instant.isoformat(timespec="milliseconds").replace("+00:00", "Z")

    def tick_at(self, timestamp, *, inclusive_end=False):
        # Round a deadline up to its first eligible tick. For an inclusive
        # window end compare the published millisecond labels, so that an
        # ETA of 00:00:00.033Z can be booked through tick 1.
        micros = round(timestamp * 1_000_000) - self.epoch * 1_000_000
        if inclusive_end:
            return ((micros // 1000 + 1) * HZ - 1) // 1000
        return max(0, (micros * HZ + 999_999) // 1_000_000)

    def _load_checkpoint(self):
        """Only an empty database may start a new simulation."""
        saved = self.get("checkpoint")
        if saved is None:
            # Old inputs and adapter records cannot belong to a new network.
            if self.db.execute(
                "SELECT 1 FROM data UNION ALL SELECT 1 FROM commands "
                "UNION ALL SELECT 1 FROM work_log LIMIT 1"
            ).fetchone():
                raise RuntimeError("missing network checkpoint, database retained")
            return None, None
        if not isinstance(saved, dict) or saved.get("identity") != self.identity:
            raise RuntimeError("incompatible checkpoint or backend binding")
        anchor = saved.get("anchor")
        blob = self.get("native_checkpoint")
        if (
            not isinstance(anchor, dict)
            or type(anchor.get("tick")) is not int
            or type(saved.get("tick")) is not int
            or not 0 < anchor["tick"] <= saved["tick"]
            or saved["tick"] - anchor["tick"] >= CHECKPOINT_INTERVAL
            or not isinstance(blob, str)
            or not isinstance(anchor.get("fingerprint"), str)
            or not {"config", "epoch", "seq", "time", "fingerprint"} <= saved.keys()
        ):
            raise RuntimeError("invalid native checkpoint, database retained")
        self.epoch = saved["epoch"]
        self.config = saved["config"]
        if self.checksum(blob) != anchor.get("sha256"):
            raise RuntimeError("invalid native checkpoint digest, database retained")
        self.anchor = anchor
        return saved, blob

    async def start(self, initial=None, *, traffic_profile="realistic", epoch=None):
        saved, blob = self._load_checkpoint()
        if saved is None:
            self.epoch = int(time.time()) if epoch is None else epoch
            self.config = initial or configs(self.mode, self.epoch, traffic_profile)
            start = {"sites": self.config, "epoch": self.timestamp(0)}
        else:
            start = {"restore": blob}
        self.process = await asyncio.create_subprocess_exec(
            str(self.binary),
            "pump",
            stdin=asyncio.subprocess.PIPE,
            stdout=asyncio.subprocess.PIPE,
            limit=16 * 2**20,
        )
        self.meta = await self.exchange(start)
        if self.meta["version"] != self.identity[0] or self.meta["hz"] != HZ:
            raise RuntimeError("incompatible simulation host")
        if datetime.fromisoformat(self.meta["clock"]["epoch"]).timestamp() != self.epoch:
            raise RuntimeError("inconsistent network epoch, database retained")
        if saved is not None:
            self.state = self.meta.pop("restored")
            self.tick = self.state["tick"]
            if (
                self.tick != self.anchor["tick"]
                or self.fingerprint() != self.anchor["fingerprint"]
            ):
                raise RuntimeError("restored world diverged, database retained")
            # Replay just the accepted tail. Retain earlier command IDs for retries.
            rows = self.db.execute(
                "SELECT tick,body FROM commands WHERE reason IS NULL "
                "AND tick > ? AND tick <= ? ORDER BY tick,rowid",
                (self.tick, saved["tick"]),
            )
            from itertools import groupby

            for tick, group in groupby(rows, key=lambda r: r[0]):
                await self.replay(tick, [json.loads(r[1]) for r in group])
            await self.replay(saved["tick"], [])
            if self.fingerprint() != saved["fingerprint"]:
                raise RuntimeError("replay diverged, previous checkpoint retained")
            self.seq = saved["seq"]
            self.event("recovery", downtime_s=round(time.time() - saved["time"], 3))
        self.last = time.monotonic()

    async def replay(self, target, commands):
        """Replay empty intervals, then apply journaled inputs at their own tick."""
        last_empty = target - 1 if commands else target
        if last_empty < self.tick:
            raise ValueError("replay crosses an already completed tick")
        # Bound work per reply to the same interval as normal recovery.
        while self.tick < last_empty:
            await self._replay_batch(min(last_empty, self.tick + CHECKPOINT_INTERVAL), [])
        if commands:
            await self._replay_batch(target, commands)

    async def _replay_batch(self, end, commands):
        reply = await self.exchange(
            {"from": self.tick, "to": end, "commands": commands, "zones_at_end": True}
        )
        if any(reply["results"]):
            raise RuntimeError("replay rejected a recorded input")
        if reply["state"]["tick"] != end:
            raise RuntimeError("incomplete replay interval")
        self.state, self.tick = reply["state"], end

    def checksum(self, blob):
        # Bind opaque bytes to the scenario and owner, including endpoint mode.
        context = encode([self.identity, self.epoch, self.config])
        return hashlib.sha256((context + blob).encode()).hexdigest()

    def fingerprint(self):
        return hashlib.sha256(encode(self.state).encode()).hexdigest()

    def submit(self, sender, op, command, on_accept=None):
        if not isinstance(op, str) or not 1 <= len(op) <= 96:
            raise ValueError("missing or invalid operation id")
        key = sender, op
        body = encode(command)
        if key in self.pending:
            prior, future = self.pending[key]
            if body != prior:
                raise ValueError("operation id conflict")
            return future
        future = asyncio.get_running_loop().create_future()
        prior = self.db.execute(
            "SELECT body,tick,reason FROM commands WHERE sender=? AND op=?", key
        ).fetchone()
        if prior:
            if prior[0] != body:
                raise ValueError("operation id conflict")
            future.set_result({"op": op, "tick": prior[1], "reason": prior[2]})
        elif len(self.pending) >= 128 and sender in ("operator", "admin", "dispatcher"):
            raise ValueError("command queue full")
        else:
            self.pending[key] = body, future
            if on_accept:
                self.on_accept[key] = on_accept
        return future

    def transition(self):
        # Use elapsed UTC instants, including both occurrences of a folded
        # local hour. A transition is a journaled command during recovery.
        if (self.tick + 1) % HZ:
            return
        instant = self.epoch + (self.tick + 1) // HZ
        for site, zone in enumerate(ZONES[: len(self.config)], 1):
            tz = ZoneInfo(zone)
            delta = (
                datetime.fromtimestamp(instant, tz).utcoffset()
                - datetime.fromtimestamp(instant - 1, tz).utcoffset()
            )
            if delta:
                self.submit(
                    "clock",
                    f"{site}-{instant}",
                    {
                        "type": "site",
                        "site": site,
                        "input": {
                            "kind": "zone_change",
                            "seconds": int(delta.total_seconds()),
                        },
                    },
                )

    async def step(self):
        self.transition()
        for prepare in self.before:
            prepare(self)
        # Keep the batch reserved while Bevy runs. New commands wait one interval.
        batch = list(self.pending.items())
        capture = (
            self.anchor is None
            or self.tick + 1 - self.anchor["tick"] >= CHECKPOINT_INTERVAL
        )
        result = await self.exchange(
            {
                "from": self.tick,
                "to": self.tick + 1,
                "commands": [json.loads(v[0]) for _, v in batch],
                "checkpoint": capture,
                "zones_at_end": True,
            }
        )
        state = result["state"]
        if (
            state["tick"] != self.tick + 1
            or state["clock"]["tick"] != state["tick"]
            or state["clock"]["epoch"] != self.meta["clock"]["epoch"]
            or any(s["tick"] != state["tick"] for s in state["sites"])
        ):
            raise RuntimeError("incomplete network interval")
        self.tick, self.state = state["tick"], state
        with self.db:
            for ((sender, op), (body, _)), reason in zip(
                batch, result["results"], strict=True
            ):
                self.db.execute(
                    "INSERT INTO commands VALUES (?,?,?,?,?)",
                    (sender, op, body, self.tick, reason),
                )
                commit = self.on_accept.pop((sender, op), None)
                if commit and not reason:
                    commit()
                self.event("command", sender=sender, op=op, reason=reason)
            for site in state["sites"]:
                for visit in site["events"]:
                    self.event(
                        "simulation",
                        site=site["id"],
                        visit=visit["visit"],
                        stage=visit["stage"],
                    )
            for observe in self.listeners:
                observe(self)
            fingerprint = self.fingerprint()
            anchor = self.anchor
            if capture:
                blob = result["checkpoint"]
                anchor = {
                    "tick": self.tick,
                    "sha256": self.checksum(blob),
                    "fingerprint": fingerprint,
                }
                self.put("native_checkpoint", blob)
            self.put(
                "checkpoint",
                {
                    "anchor": anchor,
                    "identity": self.identity,
                    "epoch": self.epoch,
                    "config": self.config,
                    "tick": self.tick,
                    "seq": self.seq,
                    "fingerprint": fingerprint,
                    "time": time.time(),
                },
            )
        self.anchor = anchor
        self.last = time.monotonic()
        for (key, (_, future)), reason in zip(batch, result["results"], strict=True):
            self.pending.pop(key)
            if not future.done():
                future.set_result({"op": key[1], "tick": self.tick, "reason": reason})

    async def drive(self, finished=None, *, now_ms=host_millis):
        """Follow the saved UTC timeline. A test may supply a paced replay clock."""
        while True:
            # Recheck UTC after a wake, including after a backward correction.
            delay = (self.clock["next_tick_ms"] - now_ms()) / 1000
            if delay > 0:
                await asyncio.sleep(min(delay, 1.0))
                continue
            for _ in range(4):
                if now_ms() < self.clock["next_tick_ms"]:
                    break
                await self.step()
                self.lag = max(0.0, (now_ms() - self.clock["next_tick_ms"]) / 1000)
                self.missed += int(self.lag > 0)
                if finished and finished():
                    return
            await asyncio.sleep(0)

    async def close(self):
        if self.process:
            self.process.stdin.close()
            # There may still be one outstanding reply if drive was cancelled.
            await self.process.communicate()
        self.db.close()
        self.lock.close()
