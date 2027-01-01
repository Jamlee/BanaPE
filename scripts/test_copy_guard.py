"""Self-test for the `copy guard`: a design script that spells copy fails, a script that reads
i18n passes. The guard has no cap since 2027-01-01; any spelled run fails.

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
    "# The copy comes from the i18n table, never from this file.\n"
    "from pathlib import Path\n"
    "import json\n"
    "COPY = json.loads(Path('assets/i18n/zh-CN.json').read_text(encoding='utf-8'))\n"
    "def label() -> str:\n"
    "    return COPY['pages.component.enabled']\n"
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


class CopyGuard(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.gate = load_gate()
        TEMP_ROOT.mkdir(parents=True, exist_ok=True)
        tempfile.tempdir = str(TEMP_ROOT)

    def tree(self, script: str = GOOD_SCRIPT) -> Path:
        root = Path(tempfile.mkdtemp(prefix="copy-", dir=str(TEMP_ROOT)))
        write(root / "design" / "gpui" / "render.py", script)
        (root / "app").mkdir(parents=True, exist_ok=True)
        return root

    def template_tree(self, relative: str, text: str) -> Path:
        root = self.tree()
        write(root / "design" / "gpui" / relative, text)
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
        return self.gate.check_copy(ctx)

    def test_a_script_that_reads_i18n_passes(self) -> None:
        result = self.run_check(self.tree())
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_a_spelled_label_fails(self) -> None:
        # Premise: one spelled label next to code that reads i18n.
        # Expect: fail, since the guard has no cap any more.
        # Failure would mean a single spelled run slips through.
        script = GOOD_SCRIPT + "\nBUTTON = '选择文件夹...'\n"
        result = self.run_check(self.tree(script))
        self.assertEqual(result.status, self.gate.FAIL, result.detail)
        self.assertIn("spell copy themselves", "\n".join(result.detail))

    def test_the_i18n_value_itself_still_fails(self) -> None:
        # Same bytes as the shipped value: a literal is the defect, not the mismatch.
        script = GOOD_SCRIPT + "\nBUTTON = '选择文件夹…'\n"
        result = self.run_check(self.tree(script))
        self.assertEqual(result.status, self.gate.FAIL, result.detail)

    def test_chinese_in_a_comment_passes(self) -> None:
        script = GOOD_SCRIPT + "\n# 这一行是注释，解释为什么文案来自 i18n\n"
        result = self.run_check(self.tree(script))
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_a_docstring_is_not_copy(self) -> None:
        # A docstring explains the code to a reader and is never drawn on screen; copy words
        # inside a module or function docstring are notes, not spelled labels.
        script = (
            '"""Renders the source page; the label 输出到 comes from i18n."""\n'
            + GOOD_SCRIPT
            + '\n\ndef describe() -> str:\n'
            '    """说明：已检测到： 这句只写在文档里。"""\n'
            '    return "ok"\n'
        )
        result = self.run_check(self.tree(script))
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_a_string_literal_beside_a_docstring_is_still_copy(self) -> None:
        # Blanking docstrings must not swallow real literals next to them: a spelled label
        # in code still counts and still fails the guard.
        script = (
            '"""Renders the source page; the label 输出到 comes from i18n."""\n'
            + GOOD_SCRIPT
            + "\nBUTTON = '选择文件夹...'\n"
        )
        result = self.run_check(self.tree(script))
        self.assertEqual(result.status, self.gate.FAIL, result.detail)
        self.assertIn("spell copy themselves", "\n".join(result.detail))

    def test_cyrillic_copy_fails(self) -> None:
        script = GOOD_SCRIPT + "\nBUTTON = 'Открыть папку'\n"
        result = self.run_check(self.tree(script))
        self.assertEqual(result.status, self.gate.FAIL, result.detail)

    def test_a_locale_tag_is_not_copy(self) -> None:
        script = GOOD_SCRIPT + "\nLOCALE = 'zh-CN'\n"
        result = self.run_check(self.tree(script))
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_a_spelled_label_in_an_html_template_fails(self) -> None:
        # Premise: a non-Python template spells a label, not a .py script. Each template
        # suffix has its own case so dropping any one from COPY_SCRIPT_SUFFIXES turns red.
        # Expect: fail with the template named in the detail.
        # Failure would mean the template branch of the guard is not actually exercised.
        for suffix in (".html", ".svg", ".j2", ".tmpl"):
            with self.subTest(suffix=suffix):
                name = f"templates/page{suffix}"
                root = self.template_tree(name, "<button>选择文件夹</button>\n")
                result = self.run_check(root)
                detail = "\n".join(result.detail)
                self.assertEqual(result.status, self.gate.FAIL, detail)
                self.assertIn("spell copy themselves", detail)
                self.assertIn(name, detail)

    def test_chinese_in_an_html_comment_passes(self) -> None:
        # Premise: a template comment explains a label in Chinese, while the real markup
        # carries no copy of its own.
        # Expect: pass, because an HTML comment is never painted on screen.
        # Failure would mean a harmless source comment turns the guard red.
        html = (
            "<!-- 说明文字：这里解释按钮文案来自 i18n -->\n"
            "<!--\n"
            "  多行注释里的中文也不该计数\n"
            "-->\n"
            '<button data-key="wizard.startBuild"></button>\n'
        )
        result = self.run_check(self.template_tree("templates/page.html", html))
        self.assertEqual(result.status, self.gate.PASS, result.detail)

    def test_a_real_tag_beside_an_html_comment_still_fails(self) -> None:
        # Premise: one HTML comment holds Chinese, and a real element next to it spells
        # a label. Blanking comments must not swallow the surrounding markup.
        # Expect: fail on the real tag's text.
        # Failure would mean comment stripping eats more than the comment itself.
        html = (
            "<!-- 说明文字：注释里的中文不计数 -->\n"
            "<button>开始构建</button>\n"
        )
        result = self.run_check(self.template_tree("templates/page.html", html))
        detail = "\n".join(result.detail)
        self.assertEqual(result.status, self.gate.FAIL, detail)
        self.assertIn("开始构建", detail)


if __name__ == "__main__":
    unittest.main()
