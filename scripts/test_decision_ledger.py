"""Self-test for the `decision ledger` guard: every rule it claims has to fire when broken.

A guard that only ever passes is indistinguishable from no guard, so each case below breaks
exactly one rule in a throwaway tree and expects a failure.

Run: python -m unittest discover -s scripts -p "test_*.py"
"""

from __future__ import annotations

import importlib.util
import sys
import tempfile
import unittest
from pathlib import Path

GATE_PATH = Path(__file__).resolve().with_name("gate.py")
# Working files stay on A: (never the system drive).
TEMP_ROOT = Path("A:/tmp/banape-gate-selftest")

SKILL = "# banape-decisions\n\n## Ledger\n\nOne ledger.\n\n## Lesson after it lands\n\nAdd a row.\n"
LESSON = "- 2027-01-01 · 第 1 条 · a rule was broken and nobody noticed → the rule now has a check.\n"
DESIGN_SKILL = "# design-principles\n\n## Never\n\n| Rule | Why |\n|-|-|\n| no gradients | paper |\n"


def load_gate():
    spec = importlib.util.spec_from_file_location("banape_gate", GATE_PATH)
    module = importlib.util.module_from_spec(spec)
    # dataclasses resolve their own module by name, so it has to be registered first.
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


class DecisionLedgerGuard(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.gate = load_gate()
        TEMP_ROOT.mkdir(parents=True, exist_ok=True)
        tempfile.tempdir = str(TEMP_ROOT)

    def tree(self, **overrides: str) -> Path:
        """A tree that passes, with individual files replaced by `overrides`."""
        root = Path(tempfile.mkdtemp(prefix="tree-", dir=str(TEMP_ROOT)))
        files = {
            ".agents/skills/banape-decisions/SKILL.md": SKILL,
            ".agents/skills/banape-decisions/lessons.md": LESSON,
            ".agents/skills/design-principles/SKILL.md": DESIGN_SKILL,
            "AGENTS.md": "# repo\n\nRead `.agents/skills/banape-decisions` before deciding.\n",
        }
        for relative, text in files.items():
            write(root / relative, overrides.get(relative, text))
        write(
            root / "design" / "decisions.md",
            overrides.get("design/decisions.md", "## 1. 2027-01-01 12:00 · first（SET）\n"),
        )
        return root

    def run_check(self, root: Path):
        ctx = self.gate.Ctx(
            repo=root,
            crate=root / "app",
            engine=root / "core",
            design=root / "design",
            baseline_text="",
            target_dir=root / "target",
        )
        return self.gate.check_decision_ledger(ctx)

    def assert_fails(self, root: Path, words: str) -> None:
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.FAIL, result.detail)
        self.assertIn(words, "\n".join(result.detail))

    def test_the_good_tree_passes(self) -> None:
        result = self.run_check(self.tree())
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_a_lesson_without_a_rule_fails(self) -> None:
        # Three separators but no arrow: the row names a decision and never states the rule.
        root = self.tree(**{".agents/skills/banape-decisions/lessons.md": "- 2027-01-01 · 第 1 条 · it went wrong · nothing changed\n"})
        self.assert_fails(root, "must read")

    def test_the_same_lesson_twice_fails(self) -> None:
        root = self.tree(**{".agents/skills/banape-decisions/lessons.md": LESSON + LESSON})
        self.assert_fails(root, "written twice")

    def test_a_lesson_row_in_another_skill_fails(self) -> None:
        root = self.tree(
            **{".agents/skills/design-principles/SKILL.md": DESIGN_SKILL + "\n" + LESSON}
        )
        self.assert_fails(root, "belong only in")

    def test_a_decision_table_under_a_decision_heading_fails(self) -> None:
        root = self.tree(
            **{
                ".agents/skills/design-principles/SKILL.md": DESIGN_SKILL
                + "\n## Decisions and lessons\n\n| Date | What | Rule |\n|-|-|-|\n| 1 | x | y |\n"
            }
        )
        self.assert_fails(root, "a table row under")

    def test_a_missing_skill_section_fails(self) -> None:
        root = self.tree(**{".agents/skills/banape-decisions/SKILL.md": "# banape-decisions\n"})
        self.assert_fails(root, "lost")

    def test_a_missing_ledger_fails(self) -> None:
        root = self.tree()
        (root / "design" / "decisions.md").unlink()
        self.assert_fails(root, "is missing")

    def test_two_entries_with_one_number_fail(self) -> None:
        root = self.tree(
            **{
                "design/decisions.md": "## 26. 2027-01-01 12:53 · a（设计）\n"
                "## 26. 2027-01-01 12:51 · b（评审）\n"
            }
        )
        self.assert_fails(root, "twice")

    def test_a_design_table_under_a_design_heading_passes(self) -> None:
        # The design skill owns design tables; only a table under a decision or lesson heading is
        # the second ledger this guard is looking for.
        root = self.tree()
        write(
            root / ".agents/skills/design-principles/SKILL.md",
            "# design-principles\n\n## Never\n\n| Rule | Why |\n|-|-|\n| no gradients | paper |\n",
        )
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_the_design_skill_may_be_absent(self) -> None:
        # The source of truth is `banape-decisions`; a passing gate must not depend on another
        # skill being on disk.
        root = self.tree()
        (root / ".agents/skills/design-principles/SKILL.md").unlink()
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_a_lesson_bound_to_a_missing_entry_fails(self) -> None:
        # The row names entry 9 while the ledger only has entry 1: nobody can look the decision up.
        root = self.tree(
            **{
                ".agents/skills/banape-decisions/lessons.md": "- 2027-01-01 · 第 9 条 · a rule was "
                "broken and nobody noticed → the rule now has a check.\n"
            }
        )
        self.assert_fails(root, "name an entry")

    def test_a_lesson_without_an_entry_passes(self) -> None:
        # Lessons that predate the ledger are marked 无; they still carry a rule.
        root = self.tree(
            **{
                ".agents/skills/banape-decisions/lessons.md": "- 2027-01-01 · 无 · a rule was "
                "broken and nobody noticed → the rule now has a check.\n"
            }
        )
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_a_renumbered_heading_keeps_the_old_number_in_one_shape(self) -> None:
        root = self.tree(
            **{
                "design/decisions.md": "## 1. 2027-01-01 12:00 · first（SET）\n"
                "## 43. 2027-01-01 16:35 · something（秘书）〔原编号 27〕\n"
            }
        )
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_a_renumbered_heading_without_the_shape_fails(self) -> None:
        # "原编号 27" without the brackets: a reader cannot tell which number it used to be.
        root = self.tree(
            **{
                "design/decisions.md": "## 1. 2027-01-01 12:00 · first（SET）\n"
                "## 43. 2027-01-01 · something · 原编号 27\n"
            }
        )
        self.assert_fails(root, "without the shape")

    def test_prose_quoting_the_shape_inside_an_entry_passes(self) -> None:
        # Entries explain the rule in their body; only headings are judged.
        root = self.tree(
            **{
                "design/decisions.md": "## 1. 2027-01-01 12:00 · first（SET）\n"
                "2. renumbering keeps the old number in the title as `〔原编号 N〕`.\n"
            }
        )
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_agents_md_must_point_at_the_skill(self) -> None:
        root = self.tree(**{"AGENTS.md": "# repo\n\nNo pointers here.\n"})
        self.assert_fails(root, "AGENTS.md")

    def test_a_gated_entry_without_a_lesson_fails(self) -> None:
        # An entry after the cutline with no lesson row and no `Lessons: none` line: the decision
        # landed and the next agent learns nothing from it.
        cutline = self.gate.LEDGER_LESSON_CUTLINE
        root = self.tree(
            **{
                "design/decisions.md": "## 1. 2027-01-01 12:00 · first（SET）\n"
                f"## {cutline + 1}. 2027-01-01 18:20 · a decision（SET）\n"
            }
        )
        self.assert_fails(root, "no lesson row and no")

    def test_a_gated_entry_stating_why_it_leaves_none_passes(self) -> None:
        # The deliberate exit: the entry itself says it leaves no lesson, and why.
        cutline = self.gate.LEDGER_LESSON_CUTLINE
        root = self.tree(
            **{
                "design/decisions.md": "## 1. 2027-01-01 12:00 · first（SET）\n"
                f"## {cutline + 1}. 2027-01-01 18:20 · a decision（SET）\n\n"
                "1. Nothing changed: the document was reflowed and no rule moved.\n"
                "Lessons: none · no rule moved, so there is nothing the next agent must do.\n"
            }
        )
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_an_entry_before_the_cutline_needs_no_lesson(self) -> None:
        # Back-filling the entries written before the ruling would be archaeology; the guard
        # never asks for it.
        cutline = self.gate.LEDGER_LESSON_CUTLINE
        root = self.tree(
            **{
                "design/decisions.md": "## 1. 2027-01-01 12:00 · first（SET）\n"
                f"## {cutline}. 2027-01-01 18:06 · the ruling（评审）\n",
                ".agents/skills/banape-decisions/lessons.md": "- 2027-01-01 · 无 · a rule was "
                "broken and nobody noticed → the rule now has a check.\n",
            }
        )
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_more_orphans_than_the_ratchet_fails(self) -> None:
        # One entry over the ratchet: the count may only fall, so a new decision cannot add to it.
        baseline = self.gate.ORPHAN_BASELINE
        entries = "".join(
            f"## {index}. 2027-01-01 12:00 · entry {index}（SET）\n" for index in range(1, baseline + 2)
        )
        root = self.tree(
            **{
                "design/decisions.md": entries,
                # No entry is bound by a lesson row, so every entry counts as an orphan.
                ".agents/skills/banape-decisions/lessons.md": "- 2027-01-01 · 无 · a rule was "
                "broken and nobody noticed → the rule now has a check.\n",
            }
        )
        self.assert_fails(root, "above the ratchet")
    def test_an_entry_declaring_no_lesson_is_not_an_orphan(self) -> None:
        # The exit the ruling put in place must not feed the ratchet: an entry that says why it
        # leaves no lesson is compliant, not drift, so it never counts toward the ceiling.
        root = self.tree(
            **{
                "design/decisions.md": "## 1. 2027-01-01 12:00 · first（SET）\n"
                "Lessons: none · a reading, no rule moved.\n",
                ".agents/skills/banape-decisions/lessons.md": "- 2027-01-01 · 无 · a rule was "
                "broken and nobody noticed → the rule now has a check.\n",
            }
        )
        result = self.run_check(root)
        self.assertEqual(result.status, self.gate.PASS, result.detail)
        self.assertIn("1 declaring", "\n".join(result.detail))


if __name__ == "__main__":
    unittest.main()
