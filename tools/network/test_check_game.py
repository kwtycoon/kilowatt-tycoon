"""Check browser selection, release verification and CI partitioning."""

from contextlib import redirect_stdout
from io import StringIO
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from unittest import TestCase
from unittest.mock import patch
from urllib.request import urlopen

import check_game


class GameChecks(TestCase):
    def test_integration_bundle_exercises_the_installed_host_once(self):
        self.assertEqual(check_game.ci_matrix("integration")["include"], [
            {"browser": "chromium", "group": "hosts"},
        ])

    def test_branch_and_pr_have_six_jobs_including_the_integration_producer(self):
        for event in ("push", "pull_request"):
            matrix = check_game.ci_matrix(event)["include"]
            self.assertEqual(len(matrix), 6)
            self.assertCountEqual([(job["browser"], job["group"]) for job in matrix], [
                ("chromium", "hosts"), ("firefox", "charging"),
                *(("chromium", group) for group in check_game.BRANCH_MOBILE),
            ])

    def test_main_covers_each_desktop_file_and_mobile_group_once(self):
        cases = {file.name.removesuffix("-3d.mjs") for file in (check_game.ROOT / "v2/tests").glob("*-3d.mjs")}
        cases -= {"interop", "soak"}  # Separate live peers and extended trials.
        actual = []
        for job in check_game.ci_matrix("main")["include"]:
            group = job["group"]
            for case in check_game.DESKTOP_GROUPS.get(group, (group,)):
                actual.append((job["browser"], case))
        expected = [("chromium", group) for group in check_game.FULL_MOBILE]
        expected.extend((browser, case) for browser in check_game.BROWSERS for case in cases)
        self.assertCountEqual(actual, expected)

    def test_slow_desktop_scenarios_run_independently_on_main(self):
        jobs = check_game.ci_matrix("main")["include"]
        for browser in check_game.BROWSERS:
            groups = [check_game.DESKTOP_GROUPS[job["group"]] for job in jobs
                      if job["browser"] == browser and job["group"] in check_game.DESKTOP_GROUPS]
            for case in ("network", "installed-power", "service", "reboots", "field",
                         "pricing", "grid", "feedback", "stale"):
                self.assertIn((case,), groups, f"{browser} must run {case} on its own runner")

    def test_connected_runs_every_installed_page_scenario_once(self):
        installed = [
            file.name.removesuffix("-3d.mjs")
            for file in (check_game.ROOT / "v2/tests").glob("*-3d.mjs")
            if any(module in file.read_text() for module in ("./installed-host.mjs", "./installed-company.mjs"))
        ]
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory).resolve()
            (target / "kwt-web-release.json").touch()
            with (
                patch.object(sys, "argv", ["check_game", "--connected", "--browser", "chromium"]),
                patch.dict(os.environ, CARGO_TARGET_DIR=str(target)),
                patch.object(subprocess, "run") as verify,
                patch.object(check_game, "run_suite", return_value=0) as run,
            ):
                check_game.main()
            verify.assert_called_once_with(
                ["node", "tools/network/release.mjs", "verify", target], cwd=check_game.ROOT, check=True,
            )
            run.assert_called_once()
            browser, cases, output, url, soak = run.call_args.args
            self.assertEqual((browser, output, soak), ("chromium", target, None))
            self.assertTrue(url.startswith("http://127.0.0.1:"))
            self.assertCountEqual(cases, installed)
            self.assertTrue({"charging", "pricing", "service", "hud", "hud-review", "feedback"}.issubset(cases))

    def test_interleaved_mobile_tests_cover_all_projects_without_duplicates(self):
        tests = [f"[{device}] › phone.spec.ts:1:1 › test {i}" for device in ("phone", "tablet") for i in range(17)]
        listing = "Listing tests:\n  " + "\n  ".join(tests) + "\nTotal: 34 tests in 1 file\n"
        for names in (check_game.BRANCH_MOBILE, check_game.FULL_MOBILE):
            groups = [check_game.mobile_tests(listing, group) for group in names]
            self.assertCountEqual([test for group in groups for test in group], tests)
            for group in groups:
                self.assertEqual({test.split()[0] for test in group}, {"[phone]", "[tablet]"})
        for invalid in (listing.replace("34", "33"), listing.replace(tests[0] + "\n", tests[1] + "\n"), ""):
            with self.assertRaises(ValueError):
                check_game.mobile_tests(invalid, check_game.MOBILE_GROUPS[0])

    def test_repeated_device_flows_rotate_even_when_a_project_fills_whole_groups(self):
        for names in (check_game.BRANCH_MOBILE, check_game.FULL_MOBILE):
            size = len(names)
            cases = range(2 * size * size + size)
            tests = [
                f"[device {device}] › flow.spec.ts:1:1 › flow {case}"
                for device in range(size) for case in cases
            ]
            listing = "\n".join(tests) + f"\nTotal: {len(tests)} tests in 1 file\n"
            groups = [check_game.mobile_tests(listing, group) for group in names]
            self.assertCountEqual([test for group in groups for test in group], tests)
            for group in groups:
                self.assertCountEqual([int(row.split()[-1]) for row in group], cases)
            # For the first device, matching positions in consecutive blocks
            # must move between workers, then return to the original worker.
            self.assertIn(tests[0], groups[0])
            self.assertIn(tests[size * size], groups[-1])
            self.assertIn(tests[2 * size * size], groups[0])

    def test_desktop_and_mobile_share_one_browser_installation(self):
        def browser_driver(project):
            lock = check_game.ROOT / project / "package-lock.json"
            packages = json.loads(lock.read_text())["packages"]
            return packages["node_modules/playwright-core"]["version"]

        self.assertEqual(browser_driver("tests/e2e"), browser_driver("v2"))

    def test_mobile_uses_the_verified_pair_and_reports_browser_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            cli = root / "tests/e2e/node_modules/@playwright/test/cli.js"
            cli.parent.mkdir(parents=True)
            cli.touch()
            target = root / "release"
            game = target / "kwt-game-web"
            game.mkdir(parents=True)
            (target / "kwt-web-release.json").touch()
            (game / "index.html").write_bytes(b"fixture")

            def mobile(command, cwd, env, log):
                verify.assert_called_once_with(
                    ["node", "tools/network/release.mjs", "verify", target], cwd=root, check=True
                )
                self.assertEqual(command[:3], ["node", str(cli), "test"])
                self.assertIn("--fail-on-flaky-tests", command)
                self.assertIn(str(target / "browser-tests/mobile"), command)
                self.assertEqual(log, target / "browser-tests/mobile.log")
                self.assertEqual(cwd, root / "tests/e2e")
                self.assertEqual(env["CI"], "true")
                self.assertEqual(env["KW_E2E_MODE"], "swiftshader")
                self.assertRegex(env["BASE_URL"], r"^http://127\.0\.0\.1:[0-9]+$")
                with urlopen(env["BASE_URL"], timeout=5) as response:
                    self.assertEqual(response.read(), b"fixture")
                return 1

            with (
                patch.object(check_game, "ROOT", root),
                patch.object(sys, "argv", ["check_game", "--mobile"]),
                patch.dict(os.environ, CARGO_TARGET_DIR=str(target), BASE_URL="http://unused.invalid"),
                patch.object(subprocess, "run") as verify,
                patch.object(check_game, "run_logged", side_effect=mobile),
                redirect_stdout(StringIO()),
                self.assertRaisesRegex(SystemExit, "Failed mobile"),
            ):
                check_game.main()

    def test_logged_command_preserves_the_exit_status_and_both_streams(self):
        with tempfile.TemporaryDirectory() as directory, redirect_stdout(StringIO()):
            log = Path(directory) / "browser-tests" / "mobile.log"
            command = [sys.executable, "-c", "print('started', flush=True)\nraise SystemExit('failed')"]
            self.assertEqual(check_game.run_logged(command, directory, os.environ, log), 1)
            self.assertEqual(log.read_text().splitlines(), ["started", "failed"])
