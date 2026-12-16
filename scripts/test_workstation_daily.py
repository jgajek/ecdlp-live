"""Exercise the Windows daily supervisor's native-stderr failure path."""

import argparse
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
                    "-NvrtcBin", str(nvrtc), "-Once",
                ],
                capture_output=True, text=True, timeout=30, check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            log = (root / "runner-supervisor.log").read_text(encoding="utf-8-sig")
            self.assertIn("daily runner exited 1", log)
            self.assertNotIn("exception:", log)
            self.assertIn("missing field", (root / "runner.stderr.log").read_text(encoding="utf-8-sig"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    options, unittest_args = parser.parse_known_args()
    SupervisorTests.binary = options.binary.resolve()
    unittest.main(argv=[__file__, *unittest_args])
