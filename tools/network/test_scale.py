"""Run against the release host with KWT_SCALE_SITES=250 for a full wave."""

import base64
import json
import os
import subprocess
import tempfile
import zlib
from pathlib import Path
from unittest import TestCase

BINARY = Path(os.environ.get("KWT_BINARY", "target/debug/kwt-server")).resolve()


class NativeNetwork(TestCase):
    def pump(self, lines, timeout=30):
        run = subprocess.run(
            [BINARY, "pump"],
            input="".join(json.dumps(row) + "\n" for row in lines),
            capture_output=True,
            text=True,
            timeout=timeout,
        )
        self.assertEqual(run.returncode, 0, run.stderr)
        replies = run.stdout.splitlines()
        self.assertLess(max(map(len, replies)), 1024 * 1024)
        return map(json.loads, replies)

    def test_map_loading_and_revision_use_the_same_native_sources(self):
        config = [dict(site=1, layout="Express", seed=42, supervised=False,
                       start=0, traffic_profile="accelerated", arrivals_until=1)]
        step = {"from": 0, "to": 720, "commands": [], "checkpoint": True}
        _, reply = self.pump([config, step])
        restore = {"restore": reply["checkpoint"]}
        assets = Path(__file__).resolve().parents[2] / "assets"
        with tempfile.TemporaryDirectory() as root:
            maps = Path(root) / "maps"
            tilesets = Path(root) / "tilesets"
            maps.mkdir()
            tilesets.mkdir()
            tmx = maps / "02_quick_charge_express.tmx"
            tsx = tilesets / "kilowatt_tiles.tsx"

            def start(request, error=None, *, context="site 1"):
                result = subprocess.run(
                    [BINARY, "pump"], input=json.dumps(request) + "\n",
                    env={**os.environ, "KWT_MAPS": str(maps)}, text=True,
                    capture_output=True, timeout=30,
                )
                if error:
                    self.assertEqual(result.returncode, 2, result.stderr)
                    self.assertIn(error, result.stderr)
                    self.assertIn(context, result.stderr)
                else:
                    self.assertEqual(result.returncode, 0, result.stderr)
                    return json.loads(result.stdout)

            start(config, tmx.name)
            tmx.write_text("<broken>")
            start(config, tmx.name)
            original = (assets / "maps" / tmx.name).read_bytes()
            tmx.write_bytes(original)
            start(config, tsx.name)
            tsx.write_text("<broken>")
            start(config, tsx.name)
            start(restore, tsx.name)
            tiles = (assets / "tilesets" / tsx.name).read_bytes()
            tsx.write_bytes(tiles)
            tmx.write_bytes(original.replace(b"94,94,", b"", 1))
            start(config, "wrong CSV tile count")
            tmx.write_bytes(original)
            self.assertEqual(start(restore)["restored"], reply["state"])

            saved = json.loads(zlib.decompress(base64.b64decode(restore["restore"])))

            def modified(station):
                saved["sites"][0]["station"] = station
                encoded = zlib.compress(json.dumps(saved).encode())
                return {"restore": base64.b64encode(encoded).decode()}

            # Only a complete payload reaches the station's version check.
            station = saved["sites"][0]["station"]
            start(modified({**station, "version": 1}), "incompatible station checkpoint version 1")
            missing = station.copy()
            del missing["layout_revision"]
            start(modified(missing), "missing field `layout_revision`", context="invalid checkpoint:")

            # Even changes invisible to the old grid shape comparison matter.
            tsx.write_bytes(tiles + b"\n<!-- changed tileset -->")
            start(restore, "incompatible layout revision")
            tsx.write_bytes(tiles)
            tmx.write_bytes(original + b"\n<!-- changed map -->")
            start(restore, "incompatible layout revision")

    def test_explicit_mixed_sites_with_sparse_ids(self):
        defaults = dict(seed=42, supervised=False, start=0, arrivals_until=0)
        config = [
            dict(defaults, site=201, layout="FirstStreet"),
            dict(defaults, site=5, layout="Edison"),
            dict(defaults, site=902, layout="EightBay"),
        ]
        meta, reply = self.pump([
            {"sites": config, "watch": [201, 5]},
            {"from": 0, "to": 1, "commands": []},
        ])
        self.assertEqual(meta["watch"], [5, 201])
        self.assertEqual(len(meta["maps"]), 2)
        self.assertEqual(reply["totals"]["chargers"], 13)
        viewed = [(s["id"], len(s["outlets"])) for s in reply["state"]["sites"]]
        self.assertEqual(viewed, [(5, 2), (201, 3)])

    def test_scale_cli_counts_every_interval(self):
        output = subprocess.check_output(
            [BINARY, "scale", "2", "2", "--unpaced"], timeout=30, text=True
        )
        startup, first, last = map(json.loads, output.splitlines())
        self.assertEqual([startup["tick"], first["tick"], last["tick"]], [1, 30, 60])
        self.assertEqual(last["totals"]["chargers"], 16)

    def test_subscription_does_not_gate_physics_or_control(self):
        count = int(os.environ.get("KWT_SCALE_SITES", 3))
        self.assertGreaterEqual(count, 2)
        limit = {
            "type": "site",
            "site": 1,
            "input": {"kind": "limit", "outlet": 0, "kw": 3.0, "until": 2130},
        }
        lines = [
            {"eight_bay_sites": count, "watch": [count]},
            {"from": 0, "to": 2100, "commands": []},
            {"from": 2100, "to": 2101, "commands": [limit]},
            {"from": 2101, "to": 2129, "commands": [], "watch": [1]},
            {"from": 2129, "to": 2131, "commands": []},
            {"from": 2131, "to": 8100, "commands": [], "watch": []},
        ]
        meta, full, changed, selected, expired, end = self.pump(lines, timeout=60 + 2 * count)
        self.assertEqual(meta["watch"], [count])
        self.assertEqual(len(meta["maps"]), 1)
        self.assertEqual(full["totals"]["powered"], count * 8)
        self.assertEqual(changed["results"], [None])
        self.assertEqual([s["id"] for s in changed["state"]["sites"]], [count])
        self.assertEqual(selected["watch"], [1])
        self.assertEqual(len(selected["maps"]), 1)
        (site,) = selected["state"]["sites"]
        self.assertEqual(site["id"], 1)
        self.assertEqual(site["outlets"][0]["limit"], 3.0)
        self.assertLessEqual(site["outlets"][0]["kw"], 3.0)
        self.assertEqual(site["driver_tokens"]["visit-00000"], "000100000001")
        self.assertIsNone(expired["state"]["sites"][0]["outlets"][0]["limit"])
        self.assertEqual(end["maps"], [])
        self.assertEqual(end["state"]["sites"], [])
        self.assertEqual(end["state"]["postings"], count * 8)
        for key in ("chargers", "arrivals", "receipts", "exits"):
            self.assertEqual(end["totals"][key], count * 8)
        self.assertAlmostEqual(end["totals"]["kwh"], count * 8 * 1.5, places=3)
