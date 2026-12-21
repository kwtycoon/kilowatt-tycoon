"""Run the installed Wasm package in replaceable, network-isolated workerd processes."""

import argparse
import contextlib
import hashlib
import http.client
import json
import math
import os
from pathlib import Path
import platform
import shutil
import socket
import subprocess
import tempfile
import time

HERE = Path(__file__).resolve().parent
HZ = 30
SECONDS = 180
# Local regression limits agreed in spec/V2_RELEASE_PLAN.md, SDK-005.
BUDGETS = {
    "cold_ms": 5000, "restore_ms": 5000, "p95_batch_ms": 1000,
    "cpu_ms_per_batch": 500, "process_peak_mib": 512, "checkpoint_mib": 16,
}


def check(ok, message):
    if not ok:
        raise RuntimeError(message)


class Isolate:
    """Own one Linux workerd process. Its only socket is inherited on loopback."""

    def __init__(self, directory, binary):
        self.peak = 0
        self.started = time.perf_counter()
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen()
            fd = listener.fileno()
            self.http = http.client.HTTPConnection(*listener.getsockname(), timeout=30)
            self.proc = subprocess.Popen(
                [binary, "serve", "test.capnp", f"--socket-fd=http={fd}"],
                pass_fds=(fd,), cwd=directory,
            )
        self.stat = Path(f"/proc/{self.proc.pid}")
        self.ticks = os.sysconf("SC_CLK_TCK")

    def cpu(self):
        # Linux /proc/<pid>/stat fields 14 and 15 are user and system CPU ticks.
        row = (self.stat / "stat").read_text().rsplit(")", 1)[1].split()
        return (int(row[11]) + int(row[12])) / self.ticks

    def call(self, op, arg=None):
        self.http.request("POST", "/", json.dumps({"op": op, "arg": arg}))
        response = self.http.getresponse()
        body = response.read()
        check(response.status == 200, f"{op} failed: {body[:1000]!r}")
        status = (self.stat / "status").read_text()
        self.peak = max(self.peak, int(status.split("VmHWM:")[1].split()[0]) / 1024)
        return json.loads(body)

    def elapsed_ms(self):
        return (time.perf_counter() - self.started) * 1000

    def close(self):
        self.http.close()
        self.proc.terminate()
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()


def digest(data):
    return hashlib.sha256(json.dumps(data, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def checkpoint_bytes(saved):
    # The same JSON encoding that Isolate.call sends to the replacement.
    return len(json.dumps(saved).encode())


def run(directory, binary, manifest, version, replace, report):
    # A real three-second late wake, a backward reading, and two catch-up
    # wakes at the same wall time all precede the first vehicle's admission.
    wakes = [3000, 0, 3000, 3000] + [i * 1000 for i in range(4, SECONDS + 1)]
    events = []
    elapsed = []
    cpu = 0
    saved_tick = None
    restore_ms = 0
    tick = 1
    peak = 0
    origin = time.perf_counter()
    with contextlib.ExitStack() as stack:
        isolate = Isolate(directory, binary)
        stack.callback(isolate.close)
        info = isolate.call("start", version)
        cold = isolate.elapsed_ms()
        check(info["manifest"] == manifest, "compiled module and installed manifest differ")
        check(info["layouts"] == manifest["layout_revisions"], "four layouts did not load")
        workload = {
            "seconds": SECONDS, "tick_hz": HZ, "epoch_ms": info["epoch"], "sites": info["sites"],
            "sha256": digest([wakes, info["layouts"], (HERE / "probe.mjs").read_text(),
                              (HERE / "test.capnp").read_text()]),
        }
        check(report.setdefault("workload", workload) == workload, "workload changed between runs")
        sizes = {"start": checkpoint_bytes(isolate.call("checkpoint"))}
        for now in wakes:
            before = time.perf_counter()
            used = isolate.cpu()
            frame = isolate.call("wake", now)
            cpu += isolate.cpu() - used
            elapsed.append((time.perf_counter() - before) * 1000)
            tick += max(0, min(HZ, now * HZ // 1000 - tick))
            check(frame["clock"]["tick"] == tick, f"wrong tick at {now} ms")
            events.append(digest(frame))
            if saved_tick is None and frame["meter"]["wh"] > 0 and frame["meter"]["kw"] > 0:
                check(frame["starts"] == 1, "charge has no OCPP start")
                saved_tick = tick
                saved = isolate.call("save")
                sizes["live"] = checkpoint_bytes(saved)
                if replace:
                    peak = isolate.peak
                    stack.pop_all().close()
                    isolate = Isolate(directory, binary)
                    stack.callback(isolate.close)
                resumed = isolate.call("resume", saved if replace else None)
                if replace:
                    restore_ms = isolate.elapsed_ms()
                check(resumed == frame["clock"], "restart advanced the clock")
        check(saved_tick is not None, "no live transaction to resume")
        final = isolate.call("finish")
        sizes["end"] = checkpoint_bytes(isolate.call("checkpoint"))
        metrics = {
            "cold_ms": cold, "restore_ms": restore_ms,
            "p95_batch_ms": sorted(elapsed)[math.ceil(0.95 * len(elapsed)) - 1],
            "cpu_ms_per_batch": cpu * 1000 / len(elapsed),
            "process_peak_mib": max(peak, isolate.peak),
            "checkpoint_mib": max(sizes.values()) / (1024 * 1024),
            "wall_s": time.perf_counter() - origin,
        }
        over = [k for k, limit in BUDGETS.items() if metrics[k] > limit]
        sample = {
            "ocpp": version, "restart": replace, "tick": tick,
            "checkpoint_bytes": sizes, "over_budget": over,
            "checkpoint_tick": saved_tick, "midnight_wh": final["log"]["midnightWh"],
            "events": final["log"]["after"], "receipts": final["receipts"],
            **{k: round(v, 3) for k, v in metrics.items()},
        }
        print(json.dumps(sample), flush=True)
        report["runs"].append(sample)
        check(not over, "over budget: " + ", ".join(over))
        return events, final


def exercise(args, report):
    path = shutil.which(args.binary)
    check(path, "set WORKERD to the native Linux workerd binary")
    binary = Path(path).resolve()
    with binary.open("rb") as f:
        check(f.read(4) == b"\x7fELF", "pass the native Linux workerd executable, not a wrapper")
    runtime = subprocess.check_output([binary, "--version"], stderr=subprocess.STDOUT, text=True)
    print(runtime.strip())
    report["runtime"] = runtime.splitlines()
    report["machine"] = {
        "system": platform.system(), "arch": platform.machine(),
        "cpu": next((s.split(":", 1)[1].strip() for s in Path("/proc/cpuinfo").read_text().splitlines()
                     if s.startswith("model name") and ":" in s), None),
        "logical_cpus": len(os.sched_getaffinity(0)),
    }
    with args.archive.open("rb") as archive:
        report["host_sha256"] = hashlib.file_digest(archive, "sha256").hexdigest()
    print("Host archive SHA-256", report["host_sha256"])
    print(f"{SECONDS}s at {HZ}Hz, four sites, UTC rollover, one in-flight host request", flush=True)
    with tempfile.TemporaryDirectory(prefix="kwt-workerd-") as root:
        directory = Path(root)
        (directory / "package.json").write_text('{"private":true}')
        subprocess.run(["npm", "install", "--offline", "--ignore-scripts", "--no-audit",
                        "--no-fund", "--no-save", args.archive.resolve()], cwd=root, check=True)
        for filename in ("test.capnp", "probe.mjs"):
            shutil.copyfile(HERE / filename, directory / filename)
        host = directory / "node_modules/@kwt/host"
        manifest = json.loads((host / "manifest.json").read_text())
        manifest.pop("bindings")
        report["revision"] = json.loads((host / "package.json").read_text()).get("gitHead")
        report["ocpi"] = manifest["protocols"]["ocpi"]
        check(manifest["tick_hz"] == HZ, "unexpected host tick rate")
        for version in ["ocpp1.6", "ocpp2.0.1"]:
            left, expected = run(directory, binary, manifest, version, False, report)
            right, actual = run(directory, binary, manifest, version, True, report)
            for i, (a, b) in enumerate(zip(left, right, strict=True)):
                check(a == b, f"clock, event, contact or meter divergence at batch {i + 1}")
            check(actual == expected, "transaction, CDR or settlement divergence")
            report["restored"].append(version)
            print(f"{version} restored exactly, OCPI {manifest['protocols']['ocpi']}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=os.environ.get("WORKERD", "workerd"),
                        help="native workerd binary (the npm wrapper does not pass socket descriptors)")
    parser.add_argument("--archive", type=Path,
                        default=Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "kwt-host.tar.gz")
    parser.add_argument("--report", type=Path, help="save metrics and verified restores as JSON")
    args = parser.parse_args()
    if args.report and args.report.resolve() == args.archive.resolve():
        parser.error("--report must be separate from --archive")
    report = {"format": 1, "passed": False, "budgets": BUDGETS, "runs": [], "restored": []}
    try:
        exercise(args, report)
        report["passed"] = True
    finally:
        # Keep completed measurements on failure. Never publish a checkpoint
        # or a host reply, including when the runtime returned an error.
        if args.report:
            args.report.parent.mkdir(parents=True, exist_ok=True)
            with tempfile.TemporaryDirectory(dir=args.report.parent) as temp:
                data = Path(temp) / "report.json"
                data.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
                data.replace(args.report)


if __name__ == "__main__":
    main()
