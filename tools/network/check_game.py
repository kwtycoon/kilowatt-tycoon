"""Run the production game and installed host together on loopback."""

import argparse
import json
import os
import re
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import socket
import subprocess
import sys
from threading import Thread


ROOT = Path(__file__).resolve().parents[2]
BROWSERS = ("chromium", "firefox")
# Queue the slowest two-tab scenarios first when runners are scarce.
DESKTOP_GROUPS = {
    "network": ("network",),
    "reboots": ("reboots",),
    "pricing": ("pricing",),
    "manage": ("manage",),
    "service": ("service",),
    "catalog": ("catalog",),
    "hud": ("hud",),
    "hud-review": ("hud-review",),
    "feedback": ("feedback",),
    "field": ("field",),
    "grid": ("grid",),
    "installed-power": ("installed-power",),
    "stale": ("stale",),
    "readings": ("readings", "inspection"),
    "repairs": ("repairs",),
    "hosts": ("solo", "embedded"),
    "explore": ("explore", "frostpeak"),
    "charging": ("charging",),
    "placement": ("placement",),
    "upgrades": ("upgrades",),
    "entry": ("entry",),
}
# One local release check for the installed package and embedding page.
# Keep the focused bridge tests and the time-based soak separate.
CONNECTED_CASES = (
    "entry", "embedded", "installed-power", "charging", "pricing", "grid", "service", "reboots", "field",
    "hud", "manage", "placement", "catalog", "upgrades", "feedback", "stale", "readings", "inspection",
    "repairs", "hud-review",
)
FULL_MOBILE = tuple(f"mobile-{i}" for i in range(1, 8))
BRANCH_MOBILE = tuple(f"mobile-branch-{i}" for i in range(1, 5))
MOBILE_GROUPS = FULL_MOBILE + BRANCH_MOBILE
SUITES = ("push", "pull_request", "main", "integration")


def ci_matrix(event):
    if event == "main":
        jobs = [(browser, group) for group in DESKTOP_GROUPS for browser in reversed(BROWSERS)]
        jobs.extend(("chromium", group) for group in FULL_MOBILE)
    elif event in ("push", "pull_request"):
        # Keep one install and handoff check, a second browser on the
        # connected charge path, and every mobile case in four partitions.
        jobs = [("chromium", "hosts"), ("firefox", "charging")]
        jobs.extend(("chromium", group) for group in BRANCH_MOBILE)
    elif event == "integration":
        jobs = [("chromium", "hosts")]
    else:
        raise ValueError(f"Unknown browser suite: {event}")
    return {"include": [{"browser": browser, "group": group} for browser, group in jobs]}


def mobile_tests(listing, group):
    rows = [line.strip() for line in listing.splitlines() if line.lstrip().startswith("[")]
    total = re.search(r"^Total: (\d+) tests? in ", listing, re.MULTILINE)
    groups = BRANCH_MOBILE if group in BRANCH_MOBILE else FULL_MOBILE
    if not total or int(total[1]) != len(rows) or len(set(rows)) != len(rows) or len(rows) < len(groups):
        raise ValueError("Incomplete or duplicate Playwright test list")
    # Rotate the starting runner for each device. When the number of cases
    # per device divides evenly, a single global stride puts every copy of
    # the same slow scenario on one runner.
    projects = {}
    for row in rows:
        projects.setdefault(row.partition("]")[0], []).append(row)
    runner = groups.index(group)
    selected = []
    size = len(groups)
    # Reverse the order after each runner has taken a full round of cases.
    # A fixed stride put the long station tour, garage and end-of-day flows
    # together. Keep identical scenarios on different runners across devices.
    block = size * size
    for offset, tests in enumerate(projects.values()):
        lane = (runner + offset) % size
        for first in range(0, len(tests), block):
            selected.extend(tests[first + lane:first + block:size])
            lane = size - 1 - lane
    return selected


class GameServer(ThreadingHTTPServer):
    # Chromium requests many assets together on reload. The default backlog
    # of five can reset connections before the test server accepts them.
    request_queue_size = socket.SOMAXCONN

    def handle_error(self, request, client_address):
        # Reloads deliberately cancel outstanding model downloads.
        if not isinstance(sys.exc_info()[1], (BrokenPipeError, ConnectionResetError)):
            super().handle_error(request, client_address)


class GameFiles(SimpleHTTPRequestHandler):
    def log_request(self, code="-", size="-"):
        if int(code) >= 400:
            super().log_request(code, size)


def run_suite(browser, cases, target, url, soak_minutes=None):
    artifacts = target / "browser-tests"
    output = artifacts / browser
    env = dict(
        os.environ,
        KWT_GAME_URL=url,
        FROSTPEAK_URL=url,
        KWT_GAME_DIST=str(target / "kwt-game-web"),
        KWT_HOST_ARCHIVE=str(target / "kwt-host.tar.gz"),
        KWT_BROWSER_ARTIFACTS=str(artifacts),
        KWT_HUD_CAPTURES=str(output / "hud"),
        KWT_BROWSER=browser,
    )
    if soak_minutes:
        # Screenshots for every frame of a two-hour trace would swamp the
        # memory measurement. Retain failure PNGs and a minute-by-minute log.
        env.pop("KWT_BROWSER_ARTIFACTS")
        env["KWT_SOAK_MINUTES"] = str(soak_minutes)
        env["KWT_SOAK_REPORT"] = str(output / "soak.jsonl")
        env["KWT_HUD_CAPTURES"] = str(output)
    command = ["node", "--test", "--test-concurrency=1"]
    command += [f"v2/tests/{case}-3d.mjs" for case in cases]
    if sys.platform.startswith("linux") and not env.get("DISPLAY"):
        env.setdefault("LIBGL_ALWAYS_SOFTWARE", "1")
        env.setdefault("LP_NUM_THREADS", "3")
        command = ["xvfb-run", "-a", *command]
    print(f"Running {browser} at {url} with {target}", flush=True)
    return run_logged(command, ROOT, env, output / ("soak.log" if soak_minutes else "browser.log"))


def run_mobile(target, url, group=None):
    directory = ROOT / "tests/e2e"
    cli = directory / "node_modules/@playwright/test/cli.js"
    if not cli.is_file():
        sys.exit("Install the mobile suite with npm ci --prefix tests/e2e")
    artifacts = target / "browser-tests"
    env = dict(os.environ, CI="true", BASE_URL=url.rstrip("/"), KW_E2E_MODE="swiftshader")
    name = group or "mobile"
    command = ["node", str(cli), "test"]
    if group:
        listing = subprocess.check_output(
            [*command, "--list", "--reporter=list"], cwd=directory, env=dict(env, FORCE_COLOR="0"), text=True
        )
        selection = artifacts / f"{name}.list"
        selection.parent.mkdir(parents=True, exist_ok=True)
        selection.write_text("\n".join(mobile_tests(listing, group)) + "\n", encoding="utf-8")
        command.extend(["--test-list", str(selection)])
    command.extend(["--fail-on-flaky-tests", "--output", str(artifacts / name)])
    if not env.get("GITHUB_ACTIONS"):
        command.append("--reporter=list")
    print(f"Running mobile Chromium at {url} with {target}", flush=True)
    return run_logged(command, directory, env, artifacts / f"{name}.log")


def run_logged(command, directory, env, path):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as log:
        with subprocess.Popen(
            command, cwd=directory, env=env, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT
        ) as proc:
            for line in proc.stdout:
                print(line, end="", flush=True)
                log.write(line)
                log.flush()
    return proc.returncode


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", choices=(*BROWSERS, "both"), help="desktop browser (default both)")
    parser.add_argument("--native-host", type=Path, metavar="FILE",
                        help="also run the loopback test against a compiled Rust game_host")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--matrix", choices=SUITES, help="print the CI job matrix and exit")
    mode.add_argument("--group", choices=(*DESKTOP_GROUPS, *MOBILE_GROUPS), help="one CI browser group")
    mode.add_argument("--mobile", action="store_true", help="only the CI phone and tablet projects")
    mode.add_argument("--smoke", action="store_true", help="only solo and installed two-tab Manage")
    mode.add_argument("--connected", action="store_true", help="all installed HTTP host and HUD checks")
    mode.add_argument(
        "--soak", type=int, nargs="?", const=120, metavar="MINUTES", choices=range(5, 121, 5),
        help="sustain repairs and charging for 5 to 120 minutes per browser, default 120",
    )
    args = parser.parse_args()
    if args.matrix:
        print(json.dumps(ci_matrix(args.matrix)))
        return
    if args.group in MOBILE_GROUPS and (args.native_host or args.browser != "chromium"):
        parser.error("mobile groups require --browser chromium without a native host")
    if args.mobile and (args.native_host or args.browser):
        parser.error("--mobile runs its own Chromium projects without a native host")
    if args.native_host:
        if args.soak:
            parser.error("--native-host is for the regular loopback tests")
        if not args.native_host.is_file() or not os.access(args.native_host, os.X_OK):
            parser.error("build the game_host executable with cargo build --locked -p kwt-company --example game_host")
        os.environ["KWT_NATIVE_HOST"] = str(args.native_host.resolve())
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    if not (target / "kwt-web-release.json").is_file():
        parser.error(f"missing game and host under {target}. Build both with make web")
    subprocess.run(["node", "tools/network/release.mjs", "verify", target], cwd=ROOT, check=True)
    cases = [case for group in DESKTOP_GROUPS.values() for case in group]
    if args.soak:
        cases = ["soak"]
    elif args.connected:
        cases = CONNECTED_CASES
    elif args.smoke or args.group in DESKTOP_GROUPS:
        cases = DESKTOP_GROUPS[args.group or "hosts"]
    browsers = BROWSERS if args.browser in (None, "both") else (args.browser,)
    handler = partial(GameFiles, directory=target / "kwt-game-web")
    failed = []
    with GameServer(("127.0.0.1", 0), handler) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            url = f"http://127.0.0.1:{server.server_port}/"
            if args.mobile or args.group in MOBILE_GROUPS:
                if run_mobile(target, url, args.group):
                    failed.append("mobile")
            else:
                for browser in browsers:
                    if run_suite(browser, cases, target, url, args.soak):
                        failed.append(browser)
        finally:
            server.shutdown()
            thread.join()
    if failed:
        sys.exit(f"Failed {', '.join(failed)}. See {target / 'browser-tests'}")


if __name__ == "__main__":
    main()
