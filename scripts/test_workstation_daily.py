"""Exercise the Windows daily supervisor's native-stderr failure path."""

import argparse
import datetime as dt
import json
from pathlib import Path
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]


class SupervisorTests(unittest.TestCase):
    binary: Path

    def test_native_stderr_does_not_abort_supervisor(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            nvrtc = root / "nvrtc"
            nvrtc.mkdir()
            (nvrtc / "nvrtc64_120_0.dll").touch()
            (nvrtc / "nvrtc-builtins64_120_0.dll").touch()
            config = root / "invalid.json"
            config.write_text("{}", encoding="utf-8")
            result = subprocess.run(
                [
                    "powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
                    "-File", str(ROOT / "scripts/workstation-daily.ps1"),
                    "-Binary", str(self.binary), "-Config", str(config),
                    "-NvrtcBin", str(nvrtc), "-AffinityMask", "1", "-Once",
                ],
                capture_output=True, text=True, timeout=30, check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            log = (root / "runner-supervisor.log").read_text(encoding="utf-8-sig")
            self.assertIn("daily runner exited 1", log)
            self.assertNotIn("exception:", log)
            self.assertIn("missing field", (root / "runner.stderr.log").read_text(encoding="utf-8-sig"))

    def test_invalid_affinity_fails_before_launch(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            nvrtc = root / "nvrtc"
            nvrtc.mkdir()
            (nvrtc / "nvrtc64_120_0.dll").touch()
            (nvrtc / "nvrtc-builtins64_120_0.dll").touch()
            config = root / "invalid.json"
            config.write_text("{}", encoding="utf-8")
            result = subprocess.run(
                ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
                 "-File", str(ROOT / "scripts/workstation-daily.ps1"), "-Binary", str(self.binary),
                 "-Config", str(config), "-NvrtcBin", str(nvrtc), "-AffinityMask", "-1", "-Once"],
                capture_output=True, text=True, timeout=30, check=False,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("AffinityMask must be nonnegative", result.stderr)
            self.assertFalse((root / "runner-supervisor.log").exists())

    def test_ss128_preloader_and_installer_plan_preserve_affinity(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            config = root / "daily.json"
            setup = subprocess.run(
                [str(self.binary), "daily", "init", "--handle", "offline_test", "--out", str(config),
                 "--backend", "auto", "--curves", "ss-128", "--threads", "16"],
                capture_output=True, text=True, timeout=30, check=False,
            )
            self.assertEqual(setup.returncode, 0, setup.stderr)
            logs = root / "logs"
            cache = root / "cache"
            logs.mkdir()
            cache.mkdir()
            settings = json.loads(config.read_text(encoding="utf-8"))
            settings["field_logs"] = {"ss-128": {"logs": str(logs), "descent_directory": str(cache),
                                                  "trials": 10000000, "attempt_seconds": 3600}}
            config.write_text(json.dumps(settings), encoding="utf-8")
            # Tomorrow's 23:45 UTC preload is already past during the final
            # 15 minutes of the current UTC day. Use a safely future round.
            date = (dt.datetime.now(dt.timezone.utc) + dt.timedelta(days=2)).date().isoformat()
            preloader = ROOT / "scripts/workstation-ss128-preload.ps1"
            common = ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass"]
            planned = subprocess.run(
                [*common, "-File", str(preloader), "-Binary", str(self.binary), "-Config", str(config),
                 "-Date", date, "-AffinityMask", "1", "-PlanOnly"],
                capture_output=True, text=True, timeout=30, check=False,
            )
            self.assertEqual(planned.returncode, 0, planned.stderr)
            plan = json.loads(planned.stdout)
            self.assertEqual(plan["affinity_mask"], 1)
            installer = subprocess.run(
                [*common, "-File", str(ROOT / "scripts/install-workstation-ss128-preload.ps1"),
                 "-Script", str(preloader), "-Binary", str(self.binary), "-Config", str(config),
                 "-Date", date, "-AffinityMask", "1", "-PlanOnly"],
                capture_output=True, text=True, timeout=30, check=False,
            )
            self.assertEqual(installer.returncode, 0, installer.stderr)
            self.assertEqual(json.loads(installer.stdout)["affinity_mask"], 1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    options, unittest_args = parser.parse_known_args()
    SupervisorTests.binary = options.binary.resolve()
    unittest.main(argv=[__file__, *unittest_args])
