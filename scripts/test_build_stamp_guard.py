"""Self-test for the `build stamp guard`: explicit injection passes, a clock read fails.

Run: python -m unittest discover -s scripts -p "test_*.py"
"""

from __future__ import annotations

import importlib.util
import sys
import tempfile
import unittest
from pathlib import Path

GATE_PATH = Path(__file__).resolve().with_name("gate.py")
TEMP_ROOT = Path("A:/tmp/banape-gate-selftest")

GOOD_SCRIPT = (
    "fn main() {\n"
    "    println!(\"cargo:rerun-if-changed=build.rs\");\n"
    "    println!(\"cargo:rerun-if-env-changed=BANAPE_BUILD_STAMP\");\n"
    "    if let Ok(value) = std::env::var(\"BANAPE_BUILD_STAMP\") {\n"
    "        let stamp = value.trim();\n"
    "        if !stamp.is_empty() {\n"
    "            println!(\"cargo:rustc-env=BANAPE_BUILD_STAMP={stamp}\");\n"
    "        }\n"
    "    }\n"
    "}\n"
)


def load_gate():
    spec = importlib.util.spec_from_file_location("banape_gate", GATE_PATH)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


class BuildStampGuard(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.gate = load_gate()
        TEMP_ROOT.mkdir(parents=True, exist_ok=True)
        tempfile.tempdir = str(TEMP_ROOT)

    def tree(self, script: str = GOOD_SCRIPT) -> Path:
        root = Path(tempfile.mkdtemp(prefix="build-stamp-", dir=str(TEMP_ROOT)))
        write(root / "app" / "build.rs", script)
        return root

    def run_check(self, root: Path):
        ctx = self.gate.Ctx(
            repo=root,
            crate=root,
            engine=root,
            design=root / "design",
            baseline_text="",
            target_dir=root / "target",
        )
        return self.gate.check_build_stamp(ctx)

    def assert_fails(self, root: Path, words: str) -> None:
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.FAIL, result.detail)
        self.assertIn(words, "\n".join(result.detail))

    def test_the_good_script_passes(self) -> None:
        result = self.run_check(self.tree())
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_GetLocalTime_fails(self) -> None:
        root = self.tree(GOOD_SCRIPT + "extern \"system\" { fn GetLocalTime(); }\n")
        self.assert_fails(root, "GetLocalTime")

    def test_SystemTime_now_fails(self) -> None:
        root = self.tree(GOOD_SCRIPT + "fn read_clock() { let _ = SystemTime::now(); }\n")
        self.assert_fails(root, "SystemTime::now")

    def test_Utc_now_fails(self) -> None:
        root = self.tree(GOOD_SCRIPT + "fn read_clock() { let _ = Utc::now(); }\n")
        self.assert_fails(root, "Utc::now")

    def test_std_time_import_fails(self) -> None:
        root = self.tree(GOOD_SCRIPT + "use std::time::SystemTime;\n")
        self.assert_fails(root, "std::time")

    def test_a_comment_is_not_an_api_call(self) -> None:
        root = self.tree(GOOD_SCRIPT + "// Do not call SystemTime::now() here.\n")
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_missing_script_fails(self) -> None:
        root = self.tree()
        (root / "app" / "build.rs").unlink()
        self.assert_fails(root, "missing")

    def test_removed_injection_fails(self) -> None:
        root = self.tree(GOOD_SCRIPT.replace("cargo:rerun-if-env-changed=BANAPE_BUILD_STAMP", ""))
        self.assert_fails(root, "missing `cargo:rerun-if-env-changed=BANAPE_BUILD_STAMP`")


if __name__ == "__main__":
    unittest.main()
