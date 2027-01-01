"""Self-test for the `shadow guard`: each rule has to fire when broken.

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

THEME = (
    "pub const SHADOW_DOCK: ShadowLayer = ShadowLayer { y: 18.0, blur: 36.0, spread: -20.0 };\n"
    "pub const SHADOW_CARD: ShadowLayer = ShadowLayer { y: 6.0, blur: 12.0, spread: -4.0 };\n"
    "pub const SHADOW_RAISE: ShadowLayer = ShadowLayer { y: 10.0, blur: 22.0, spread: -8.0 };\n"
    "pub const SHADOW_BTN: ShadowLayer = ShadowLayer { y: 2.0, blur: 6.0, spread: -2.0 };\n"
)
# One consumer per token, no preset, no whole-control fade.
VIEW = (
    "fn tray() { div().shadow(SHADOW_DOCK.shadow()); }\n"
    "fn card() { div().shadow(SHADOW_CARD.shadow()); }\n"
    "fn pop() { div().shadow(SHADOW_RAISE.shadow()); }\n"
    "fn btn() { div().shadow(SHADOW_BTN.shadow()); }\n"
)


MARKER = "// baseline: nav-step-locked"
# The one line v14 allows to fade a whole control: a `nav-step-*` row, guarded on `!reachable`,
# carrying the marker that says why it is exempt.
NAV_STEP_SITE = (
    "fn nav_step() {\n"
    '    row().id("nav-step-1")\n'
    f"        .when(!reachable, |el| el.opacity(0.5)) {MARKER}\n"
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


class ShadowGuard(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.gate = load_gate()
        TEMP_ROOT.mkdir(parents=True, exist_ok=True)
        tempfile.tempdir = str(TEMP_ROOT)

    def tree(self, theme: str = THEME, view: str = VIEW) -> Path:
        root = Path(tempfile.mkdtemp(prefix="shadow-", dir=str(TEMP_ROOT)))
        write(root / "app" / "src" / "theme.rs", theme)
        write(root / "app" / "src" / "view.rs", view)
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
        return self.gate.check_shadow(ctx)

    def assert_fails(self, root: Path, words: str) -> None:
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.FAIL, result.detail)
        self.assertIn(words, "\n".join(result.detail))

    def test_the_good_tree_passes(self) -> None:
        result = self.run_check(self.tree())
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_a_builtin_preset_fails(self) -> None:
        root = self.tree(view=VIEW + "fn tray2() { div().shadow_lg(); }\n")
        self.assert_fails(root, "built-in shadow presets")

    def test_a_token_with_no_consumer_fails(self) -> None:
        root = self.tree(view="fn tray() { div().shadow(SHADOW_DOCK.shadow()); }\n")
        self.assert_fails(root, "never used")

    def test_a_whole_control_fade_fails(self) -> None:
        root = self.tree(
            view=VIEW + "fn disabled_btn() { primary_btn().opacity(0.45); }\n"
        )
        self.assert_fails(root, "whole control is faded")

    def test_the_same_fade_at_another_value_still_fails(self) -> None:
        # The rule is about the place: changing the number is not a way out.
        root = self.tree(view=VIEW + "fn disabled_btn() { primary_btn().opacity(0.5); }\n")
        self.assert_fails(root, "whole control is faded")

    def test_the_marked_nav_step_passes(self) -> None:
        # `.nav-step.locked { opacity: .5 }` is the one whole-control fade the baseline has.
        root = self.tree(view=VIEW + NAV_STEP_SITE)
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_the_nav_step_without_the_marker_fails(self) -> None:
        root = self.tree(view=VIEW + NAV_STEP_SITE.replace(MARKER, ""))
        self.assert_fails(root, "whole control is faded")

    def test_the_marker_moved_onto_a_button_fails(self) -> None:
        root = self.tree(
            view=VIEW
            + NAV_STEP_SITE.replace(MARKER, "")
            + 'fn disabled_btn() { primary_btn().opacity(0.5); } ' + MARKER + "\n"
        )
        self.assert_fails(root, "grants nothing")

    def test_two_markers_fail(self) -> None:
        root = self.tree(view=VIEW + NAV_STEP_SITE + NAV_STEP_SITE.replace('"nav-step-1"', '"nav-step-2"'))
        self.assert_fails(root, "is written 2 time(s)")

    def test_the_marker_on_a_line_without_the_guard_fails(self) -> None:
        root = self.tree(
            view=VIEW + 'fn nav_step() { row().id("nav-step-1").when(!can_reach, |el| el.opacity(0.5)); ' + MARKER + " }\n"
        )
        self.assert_fails(root, "grants nothing")

    def test_the_marker_past_the_lookback_window_fails(self) -> None:
        # The chain anchor is a lookback window: a marker line further than that from its
        # `nav-step` id has lost the chain it documents, so the exemption does not reach it.
        filler = "".join(f'    .child(div().text("{i}"))\n' for i in range(61))
        root = self.tree(
            view=VIEW
            + "fn nav_step() {\n"
            + '    row().id("nav-step-1")\n'
            + filler
            + f"        .when(!reachable, |el| el.opacity(0.5)) {MARKER}\n"
            + "}\n"
        )
        self.assert_fails(root, "whole control is faded")

    def test_a_second_nav_step_in_the_same_window_fails(self) -> None:
        # Two adjacent chains share the lookback window: the first chain's id must not authorise
        # the second chain's fade, or the exemption would drift off the line that documents it.
        root = self.tree(
            view=VIEW
            + "fn nav_step() {\n"
            + '    row().id("nav-step-1")\n'
            + f"        .when(!reachable, |el| el.opacity(0.5)) {MARKER}\n"
            + '    row().id("nav-step-2")\n'
            + "        .when(!reachable, |el| el.opacity(0.5))\n"
            + "}\n"
        )
        self.assert_fails(root, "whole control is faded")

    def test_a_missing_theme_module_fails(self) -> None:
        root = self.tree()
        (root / "app" / "src" / "theme.rs").unlink()
        self.assert_fails(root, "no theme")


if __name__ == "__main__":
    unittest.main()
