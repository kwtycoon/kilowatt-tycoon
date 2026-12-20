"""Run mobile tests against only the explicitly verified release."""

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
