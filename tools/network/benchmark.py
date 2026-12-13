"""Compare isolated processes. Run against the kwt-server binary from the repo root."""

import argparse
import hashlib
import json
import os
import platform
import statistics
import subprocess
import time
from pathlib import Path


def read(*cmd):
    return subprocess.check_output(cmd, text=True).strip()


def trial(args, size, index):
    trace = args.out / f"trace-{size}-{index}.json"
    cmd = [args.binary, "bench", str(size), str(args.seconds), str(args.warmup)]
    start = time.monotonic()
    proc = subprocess.Popen(
        cmd, env=dict(os.environ, KW_TRACE=str(trace)), stdout=subprocess.PIPE
    )
    sampled = 0.0
    rss = []
    while True:
        pid, status, usage = os.wait4(proc.pid, os.WNOHANG)
        if pid:
            proc.returncode = os.waitstatus_to_exitcode(status)
            break
        if not rss or time.monotonic() - sampled >= 1:
            sampled = time.monotonic()
            sample = subprocess.run(
                ["ps", "-o", "rss=", "-p", str(proc.pid)],
                capture_output=True,
                text=True,
                check=False,
            )
            if sample.stdout.strip():
                rss.append(int(sample.stdout))
        time.sleep(0.05)
    data, _ = proc.communicate()
    if proc.returncode:
        raise SystemExit(proc.returncode)
    run = json.loads(data)
    run["cpu_cores"] = (usage.ru_utime + usage.ru_stime) / (time.monotonic() - start)
    run["peak_kib"] = usage.ru_maxrss / (1024 if platform.system() == "Darwin" else 1)
    steady = rss[args.warmup :] or rss
    run.update(
        peak_sample_kib=max(rss),
        median_kib=statistics.median(steady),
        growth_kib=steady[-1] - steady[0],
    )
    result = json.loads(trace.read_bytes())
    by_stage = {}
    last = {}
    for event in result["trace"]:
        prev = last.get(event["visit"])
        if prev:
            by_stage.setdefault(prev["stage"], []).append(event["tick"] - prev["tick"])
        last[event["visit"]] = event
    run["mean_s_per_stage"] = {
        key: statistics.mean(d) / 30 for key, d in by_stage.items()
    }
    return run


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument(
        "--binary", type=Path, default=Path("target/release/kwt-server")
    )
    parser.add_argument("--repeats", type=int, default=3)
    parser.add_argument("--warmup", type=int, default=60)
    parser.add_argument("--seconds", type=int, default=600)
    args = parser.parse_args()
    args.out.mkdir(exist_ok=True, parents=True)
    host = {
        "os": platform.platform(),
        "cpu": platform.processor(),
        "revision": read("git", "rev-parse", "HEAD"),
        "sha256": hashlib.sha256(args.binary.read_bytes()).hexdigest(),
        "features": "kwt-server (default)",
    }
    if platform.system() == "Darwin":
        host.update(
            cpu=read("sysctl", "-n", "machdep.cpu.brand_string"),
            ram=int(read("sysctl", "-n", "hw.memsize")),
        )
    (args.out / "host.json").write_text(json.dumps(host, indent=2))
    baseline = None
    for index in range(1, args.repeats + 1):
        for size in (1, 10):
            run = trial(args, size, index)
            (args.out / f"run-{size}-{index}.json").write_text(
                json.dumps(run, indent=2)
            )
            normalized = {k: v for k, v in run.items() if k.startswith("per_site")}
            if baseline is None:
                baseline = normalized
            if baseline != normalized:
                raise RuntimeError("Per-site trace or energy mismatch")
            print(
                index,
                size,
                run["p99_ms"],
                run["steps_at_mark"],
                run["missed"],
                flush=True,
            )


if __name__ == "__main__":
    main()
