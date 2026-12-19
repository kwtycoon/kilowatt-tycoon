"""Run the production game and installed host together on loopback."""

import argparse
import os
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import subprocess
import sys
from threading import Thread


ROOT = Path(__file__).resolve().parents[2]
BROWSERS = ("chromium", "firefox")


class GameFiles(SimpleHTTPRequestHandler):
    def log_request(self, code="-", size="-"):
        if int(code) >= 400:
            super().log_request(code, size)


def run_suite(browser, cases, target, url, soak_minutes=None):
    artifacts = target / "browser-tests"
    output = artifacts / browser
    output.mkdir(parents=True, exist_ok=True)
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
    with (output / ("soak.log" if soak_minutes else "browser.log")).open("w", encoding="utf-8") as log:
        with subprocess.Popen(
            command, cwd=ROOT, env=env, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT
        ) as proc:
            for line in proc.stdout:
                print(line, end="", flush=True)
                log.write(line)
                log.flush()
    return proc.returncode


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--browser", choices=(*BROWSERS, "both"), default="both")
    parser.add_argument("--native-host", type=Path, metavar="FILE",
                        help="also run the loopback test against a compiled Rust game_host")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--smoke", action="store_true", help="only solo and installed two-tab Manage")
    mode.add_argument(
        "--soak", type=int, nargs="?", const=120, metavar="MINUTES", choices=range(5, 121, 5),
        help="sustain repairs and charging for 5 to 120 minutes per browser, default 120",
    )
    args = parser.parse_args()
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
    cases = ["solo", "embedded"]
    if args.soak:
        cases = ["soak"]
    elif not args.smoke:
        cases.extend(["charging", "explore", "frostpeak", "network", "pricing", "service"])
    browsers = BROWSERS if args.browser == "both" else (args.browser,)
    handler = partial(GameFiles, directory=target / "kwt-game-web")
    failed = []
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            url = f"http://127.0.0.1:{server.server_port}/"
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
