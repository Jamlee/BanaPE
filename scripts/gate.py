#!/usr/bin/env python3
"""Single gate entry point for the BanaPE GPUI workspace.

Every check below is one bullet of `docs/gate-baseline.md`; this script adds no
checks of its own. The workspace root holds `Cargo.toml`, `Cargo.lock` and
`rust-toolchain.toml`; `app/` and the root package are its members. The engine
crate and the design sources live beside this repository and are optional (their
checks degrade to a note, never to a silent pass).

Usage:
    python scripts/gate.py --level pre-commit
    python scripts/gate.py --level pre-push
    python scripts/gate.py --level pre-release

Exit codes:
    0  every check passed
    1  at least one check failed
    2  no failures, but at least one check was skipped

A SKIP never counts as a pass. `--fail-on-skip` collapses 2 into 1; the pipeline
always passes it, so nothing can turn green by not being checked.

English-only comments and messages: this file is code, not UI copy.
"""

from __future__ import annotations

import argparse
import ast
import hashlib
import json
import os
import re
import shlex
import shutil
import struct
import subprocess
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path

PASS = "PASS"
FAIL = "FAIL"
SKIP = "SKIP"

LEVELS = ("pre-commit", "pre-push", "pre-release")

# The workspace root is the crate: it owns the manifest, the lockfile and the
# toolchain file. Members are the shipped binaries, so every source root and every
# asset root below is scanned; a check that only looked at one of them would call
# an empty half a pass.
SRC_ROOTS = ("app/src",)
# One asset tree: `app/` is the only member, so its copy is the only copy. The root
# `assets/` tree was byte-identical duplication until it was removed on 2027-01-01; a
# second tree reappearing fails `check_assets`, because two copies drift (M13, M18).
ASSET_ROOT = "app/assets"
ASSET_ROOTS = (ASSET_ROOT,)
# The workspace members are read from the root manifest: the retired `banape-gpui` package
# left the tree on 2027-01-01 and `app/` is the only member, so a hardcoded pair would pin
# the gate to a shape that no longer exists.
MEMBER_MANIFESTS = ("Cargo.toml", "app/Cargo.toml")
# Members come from the root manifest's `members` list, so retiring a package does not leave
# the gate reading a path that no longer exists. The root manifest counts only when it still
# declares a `[package]` of its own.
WORKSPACE_MEMBERS = re.compile(r'^\s*members\s*=\s*\[([^\]]*)\]', re.M)


def member_manifests(ctx: Ctx) -> list[str]:
    """Every workspace member manifest, root first when the root is a package too."""
    root = ctx.repo / "Cargo.toml"
    names: list[str] = []
    text = root.read_text(encoding="utf-8", errors="replace") if root.is_file() else ""
    if re.search(r'^\[package\]', text, re.M):
        names.append("Cargo.toml")
    match = WORKSPACE_MEMBERS.search(text)
    if match:
        for entry in re.findall(r'"([^"]+)"', match.group(1)):
            names.append(f"{entry.strip('/')}/Cargo.toml")
    found = [name for name in names if (ctx.repo / name).is_file()]
    return found or [name for name in MEMBER_MANIFESTS if (ctx.repo / name).is_file()]

# Baseline 2.3: ids are stable so `docs/acceptance.md` can be checked by machine.
MANUAL_ITEMS = (
    ("window-drag", "drag a real window and move it between monitors"),
    ("min-max-close", "minimise / maximise / close on the real shell"),
    ("snap-edge", "snap to screen edge"),
    ("scaling-125-150", "125% and 150% display scaling"),
    ("ime-zh", "Chinese IME composition inside inputs"),
    ("narrator", "screen reader (Narrator) reads the status changes"),
    ("clean-windows", "clean Windows without Noto installed"),
    ("disabled-prompts", "disabled-state prompts and three-state step captions"),
    ("locale-pill", "the language pill opens its menu and the chosen language survives a restart"),
)

MANUAL_ACCEPTANCE = tuple(text for _, text in MANUAL_ITEMS)
SIGNOFF_FILE = Path("docs") / "acceptance.md"
SIGNOFF_LINE_RE = re.compile(r"^\s*-\s*\[(?P<mark>[ xX])\]\s*(?P<id>[a-z0-9-]+)\b")

# Baseline 2.2: the bundled subsets miss these code points, so shipped text must
# never contain them. Status is drawn from `level`, never from a character.
FORBIDDEN_GLYPHS = "\u2705\u274c\u2717\u2212\u2304"

# Baseline 2.1: root Markdown whitelist.
DOC_WHITELIST = {"README.md", "README.zh-CN.md", "AGENTS.md", "AGENTS.local.md", "CHANGELOG.md"}

# Baseline 2.1: documents allowed to talk about the removed stack. Everything
# else must describe the code that exists now. `docs/gate-baseline.md` and
# `design/gate-baseline.md` are the rulebooks: they have to be able to name the
# references they forbid. `design/decisions.md` is the ledger, whose job is to
# write down what was deleted (`docs/mistakes.md` is exempt for the same reason).
HISTORY_DOCS = {"CHANGELOG.md", "docs/mistakes.md", "design/decisions.md"}
EXEMPT_DOCS = HISTORY_DOCS | {"docs/gate-baseline.md", "design/gate-baseline.md"}

# Baseline 2.1: references that only make sense for the deleted Vue/Tauri build.
DEAD_REFS = ("src-tauri/", "src-tauri\\", "npm run", "cargo tauri", "node_modules/", "vite.config", "package.json")

# Baseline 2.1: dependency guard.
DEP_DENY = ("tauri", "webkit", "webview", "wry")

# Baseline 2.2: data files whose strings reach the screen verbatim. Names are
# relative to an asset root, so both `assets/` and `app/assets/` are covered.
GLYPH_DATA_FILES = (
    "i18n/en.json",
    "i18n/zh-CN.json",
    "i18n/ja.json",
    "i18n/ko.json",
    "i18n/ru.json",
    "icons.json",
    "build-steps-three-state.json",
)


@dataclass
class Result:
    """One baseline bullet and what the gate observed for it."""

    name: str
    baseline: str
    status: str = PASS
    detail: list[str] = field(default_factory=list)

    def fail(self, line: str) -> "Result":
        self.status = FAIL
        self.detail.append(line)
        return self

    def skip(self, line: str) -> "Result":
        if self.status != FAIL:
            self.status = SKIP
        self.detail.append(line)
        return self

    def note(self, line: str) -> "Result":
        self.detail.append(line)
        return self


@dataclass
class Ctx:
    """Paths and knobs shared by every check."""

    repo: Path
    crate: Path
    engine: Path
    design: Path
    baseline_text: str
    target_dir: Path
    timeout_scale: float = 1.0
    version: str = ""

    def timeout(self, seconds: int) -> int:
        return max(5, int(seconds * self.timeout_scale))


# ---------------------------------------------------------------------------
# Process helpers
# ---------------------------------------------------------------------------


def cargo_env(ctx: Ctx) -> dict:
    env = dict(os.environ)
    env["CARGO_TARGET_DIR"] = str(ctx.target_dir)
    env["CARGO_TERM_COLOR"] = "never"
    return env


def run(cmd: list[str], cwd: Path, timeout: int, env: dict | None = None):
    """Run a command and return (returncode, combined output).

    A missing executable returns (None, reason) so the caller can report SKIP
    instead of pretending the code failed. A timeout returns (-9, reason):
    hanging for minutes is not a result.
    """
    try:
        proc = subprocess.run(
            cmd,
            cwd=str(cwd),
            env=env,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
        )
    except FileNotFoundError:
        return None, f"{cmd[0]} not found on PATH"
    except subprocess.TimeoutExpired:
        return -9, f"timed out after {timeout}s: {' '.join(cmd)}"
    except OSError as exc:
        return None, f"cannot run {cmd[0]}: {exc}"
    return proc.returncode, (proc.stdout or "") + (proc.stderr or "")


def tail(text: str, lines: int = 25) -> list[str]:
    rows = [row.rstrip() for row in text.strip().splitlines() if row.strip()]
    if not rows:
        return ["(no output)"]
    if len(rows) <= lines:
        return rows
    return [f"... {len(rows) - lines} earlier lines omitted ..."] + rows[-lines:]


def cargo(ctx: Ctx, args: list[str], timeout: int) -> tuple[int | None, str]:
    return run(["cargo", *args], ctx.crate, ctx.timeout(timeout), cargo_env(ctx))


def git(ctx: Ctx, args: list[str]) -> tuple[int | None, str]:
    return run(["git", *args], ctx.repo, ctx.timeout(60))


# ---------------------------------------------------------------------------
# Source and asset scanning
# ---------------------------------------------------------------------------


def rs_files(root: Path) -> list[Path]:
    if not root.is_dir():
        return []
    return sorted(p for p in root.rglob("*.rs") if p.is_file())


def src_roots(ctx: Ctx) -> list[Path]:
    """Every member's source root that exists."""
    return [ctx.repo / rel for rel in SRC_ROOTS if (ctx.repo / rel).is_dir()]


def asset_roots(ctx: Ctx) -> list[Path]:
    """Every asset root that exists; the loader crates keep their own copy."""
    return [ctx.repo / rel for rel in ASSET_ROOTS if (ctx.repo / rel).is_dir()]


def rel(ctx: Ctx, path: Path) -> str:
    return path.relative_to(ctx.repo).as_posix()


def strip_comments(text: str) -> str:
    """Blank out `//` and `/* */` comments, keeping line numbers and strings.

    String literals survive because a colour inside a string is still a
    hard-coded colour; only comments are noise.
    """
    out: list[str] = []
    i, n = 0, len(text)
    in_line = in_block = in_str = False
    while i < n:
        ch = text[i]
        nxt = text[i + 1] if i + 1 < n else ""
        if in_line:
            out.append(ch if ch == "\n" else " ")
            in_line = ch != "\n"
            i += 1
            continue
        if in_block:
            if ch == "*" and nxt == "/":
                in_block = False
                i += 2
                continue
            out.append("\n" if ch == "\n" else " ")
            i += 1
            continue
        if in_str:
            out.append(ch)
            if ch == "\\" and i + 1 < n:
                out.append(text[i + 1])
                i += 2
                continue
            if ch == '"':
                in_str = False
            i += 1
            continue
        if ch == "/" and nxt == "/":
            in_line = True
            i += 2
            continue
        if ch == "/" and nxt == "*":
            in_block = True
            i += 2
            continue
        if ch == '"':
            in_str = True
        out.append(ch)
        i += 1
    return "".join(out)


STRING_RE = re.compile(r'"((?:[^"\\]|\\.)*)"')
RAW_STRING_RE = re.compile(r'r(#*)"(.*?)"\1', re.S)


def string_literals(path: Path) -> list[tuple[int, str]]:
    """Return (line number, literal body) for every string literal in a file."""
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return []
    cooked = strip_comments(text)
    found: list[tuple[int, str]] = []
    raw_spans = [(m.start(), m.end()) for m in RAW_STRING_RE.finditer(cooked)]
    for match in RAW_STRING_RE.finditer(cooked):
        found.append((match.start(), match.group(2)))
    for match in STRING_RE.finditer(cooked):
        if any(start <= match.start() < end for start, end in raw_spans):
            continue
        found.append((match.start(), match.group(1)))
    found.sort()
    return [(cooked.count("\n", 0, offset) + 1, body) for offset, body in found]


# ---------------------------------------------------------------------------
# TrueType: name table (family resolution) and cmap (glyph coverage)
# ---------------------------------------------------------------------------


def sfnt_tables(data: bytes) -> dict[str, tuple[int, int]]:
    if len(data) < 12:
        raise ValueError("file too short for an sfnt header")
    num = struct.unpack(">H", data[4:6])[0]
    tables: dict[str, tuple[int, int]] = {}
    for index in range(num):
        base = 12 + 16 * index
        if base + 16 > len(data):
            break
        tag = data[base : base + 4].decode("latin-1")
        offset, length = struct.unpack(">II", data[base + 8 : base + 16])
        tables[tag] = (offset, length)
    return tables


def font_families(data: bytes) -> dict[str, set[int]]:
    """Map family name -> set of name IDs that declared it (1 or 16)."""
    tables = sfnt_tables(data)
    if "name" not in tables:
        raise ValueError("no name table")
    offset, _ = tables["name"]
    _, count, string_offset = struct.unpack(">HHH", data[offset : offset + 6])
    families: dict[str, set[int]] = {}
    for index in range(count):
        record = offset + 6 + 12 * index
        if record + 12 > len(data):
            break
        platform, _encoding, _language, name_id, length, start = struct.unpack(
            ">HHHHHH", data[record : record + 12]
        )
        if name_id not in (1, 16):
            continue
        blob = data[offset + string_offset + start : offset + string_offset + start + length]
        try:
            if platform == 3:
                value = blob.decode("utf-16-be")
            elif platform == 1:
                value = blob.decode("latin-1")
            else:
                continue
        except UnicodeDecodeError:
            continue
        value = value.strip()
        if value:
            families.setdefault(value, set()).add(name_id)
    return families


def font_weight(data: bytes) -> int:
    """usWeightClass from the OS/2 table, 400 when the table is missing."""
    tables = sfnt_tables(data)
    if "OS/2" not in tables:
        return 400
    offset, _ = tables["OS/2"]
    if offset + 6 > len(data):
        return 400
    return struct.unpack(">H", data[offset + 4 : offset + 6])[0]


def font_codepoints(data: bytes) -> set[int]:
    """Every code point the font's cmap maps, across all Unicode subtables."""
    tables = sfnt_tables(data)
    if "cmap" not in tables:
        raise ValueError("no cmap table")
    base, _ = tables["cmap"]
    _, count = struct.unpack(">HH", data[base : base + 4])
    points: set[int] = set()
    seen: set[int] = set()
    for index in range(count):
        record = base + 4 + 8 * index
        platform, _encoding, offset = struct.unpack(">HHI", data[record : record + 8])
        sub = base + offset
        if sub in seen:
            continue
        seen.add(sub)
        if not (platform == 3 or platform == 0):
            continue
        points |= _cmap_subtable(data, sub)
    return points


def _cmap_subtable(data: bytes, sub: int) -> set[int]:
    fmt = struct.unpack(">H", data[sub : sub + 2])[0]
    points: set[int] = set()
    if fmt == 4:
        seg_x2 = struct.unpack(">H", data[sub + 6 : sub + 8])[0]
        segs = seg_x2 // 2
        ends = sub + 14
        starts = ends + seg_x2 + 2
        deltas = starts + seg_x2
        ranges = deltas + seg_x2
        for seg in range(segs):
            end = struct.unpack(">H", data[ends + 2 * seg : ends + 2 * seg + 2])[0]
            start = struct.unpack(">H", data[starts + 2 * seg : starts + 2 * seg + 2])[0]
            delta = struct.unpack(">h", data[deltas + 2 * seg : deltas + 2 * seg + 2])[0]
            range_pos = ranges + 2 * seg
            range_offset = struct.unpack(">H", data[range_pos : range_pos + 2])[0]
            if start == 0xFFFF:
                continue
            for code in range(start, end + 1):
                if range_offset == 0:
                    glyph = (code + delta) & 0xFFFF
                else:
                    glyph_pos = range_pos + range_offset + 2 * (code - start)
                    if glyph_pos + 2 > len(data):
                        continue
                    glyph = struct.unpack(">H", data[glyph_pos : glyph_pos + 2])[0]
                    if glyph:
                        glyph = (glyph + delta) & 0xFFFF
                if glyph:
                    points.add(code)
    elif fmt == 12:
        n_groups = struct.unpack(">I", data[sub + 12 : sub + 16])[0]
        for group in range(n_groups):
            pos = sub + 16 + 12 * group
            start, end, _ = struct.unpack(">III", data[pos : pos + 12])
            points.update(range(start, min(end, 0x10FFFF) + 1))
    elif fmt == 6:
        first, count = struct.unpack(">HH", data[sub + 6 : sub + 10])
        for index in range(count):
            glyph = struct.unpack(">H", data[sub + 10 + 2 * index : sub + 12 + 2 * index])[0]
            if glyph:
                points.add(first + index)
    elif fmt == 0:
        for code in range(256):
            if data[sub + 6 + code]:
                points.add(code)
    return points


def json_strings(path: Path) -> list[tuple[str, str]]:
    """(dotted location, string) for every string value in a JSON document."""
    rows: list[tuple[str, str]] = []

    def walk(node, where: str) -> None:
        if isinstance(node, dict):
            for key, value in node.items():
                walk(value, f"{where}.{key}" if where else str(key))
        elif isinstance(node, list):
            for index, value in enumerate(node):
                walk(value, f"{where}[{index}]")
        elif isinstance(node, str):
            rows.append((where or "(root)", node))

    try:
        walk(json.loads(path.read_text(encoding="utf-8")), "")
    except (OSError, json.JSONDecodeError):
        return rows
    return rows


def glyph_problem(char: str, coverage: set[int]) -> str | None:
    """Why this character cannot be shown, or None when some bundled font has it."""
    code = ord(char)
    if code < 0x80:
        return None
    if char in FORBIDDEN_GLYPHS:
        return f"forbidden glyph {char!r} (U+{code:04X})"
    if code not in coverage:
        return f"U+{code:04X} {char!r} not in any bundled font"
    return None


def flat_keys(node, prefix: str = "") -> dict[str, object]:
    """Flatten a locale tree to dotted paths; array elements get [index] suffixes."""
    if isinstance(node, dict):
        out: dict[str, object] = {}
        for key, value in node.items():
            out.update(flat_keys(value, f"{prefix}.{key}" if prefix else str(key)))
        return out
    if isinstance(node, list):
        out = {}
        for index, value in enumerate(node):
            out.update(flat_keys(value, f"{prefix}[{index}]"))
        return out
    return {prefix: node}


PLACEHOLDER_RE = re.compile(r"\{[A-Za-z0-9_]+\}")


# ---------------------------------------------------------------------------
# pre-commit
# ---------------------------------------------------------------------------


def check_toolchain(ctx: Ctx) -> Result:
    """2.1: the channel is a date-pinned nightly, and cargo resolves to it."""
    result = Result("toolchain pinned", "1 / 2.1")
    manifest = ctx.crate / "rust-toolchain.toml"
    if not manifest.is_file():
        return result.fail("missing rust-toolchain.toml in the crate")
    text = manifest.read_text(encoding="utf-8", errors="replace")
    match = re.search(r'channel\s*=\s*"([^"]+)"', text)
    if not match:
        return result.fail("rust-toolchain.toml has no channel entry")
    channel = match.group(1)
    if not re.fullmatch(r"nightly-\d{4}-\d{2}-\d{2}", channel):
        return result.fail(f"channel is {channel!r}, not a date-pinned nightly-YYYY-MM-DD")
    code, output = run(["rustup", "show", "active-toolchain"], ctx.crate, ctx.timeout(120))
    if code is None:
        return result.skip(f"rustup unavailable: {output}")
    if code != 0:
        return result.fail("`rustup show active-toolchain` failed: " + " / ".join(tail(output, 5)))
    active = output.strip().splitlines()[0] if output.strip() else ""
    if not active.startswith(channel):
        return result.fail(f"active toolchain is {active!r}, manifest pins {channel!r}")
    # One pinned channel wins over every member: a member that ships its own
    # rust-toolchain.toml overrides the pin for everything under it, and a floating
    # `nightly` there is exactly how a build changes without a commit.
    strays = sorted(
        p for p in ctx.repo.rglob("rust-toolchain.toml")
        if p.resolve() != manifest.resolve() and "target" not in p.parts
    )
    for stray in strays:
        match = re.search(r'channel\s*=\s*"([^"]+)"', stray.read_text(encoding="utf-8", errors="replace"))
        found = match.group(1) if match else "(no channel)"
        if found != channel:
            return result.fail(f"{rel(ctx, stray)} pins channel {found!r}, the workspace pins {channel!r}")
    result.note(f"active toolchain: {active}; {len(strays)} member toolchain file(s) agree")
    return result


def check_fmt(ctx: Ctx) -> Result:
    result = Result("cargo fmt --check", "2.1")
    # Scoped by package on purpose: `--all` also reaches path dependencies that live
    # outside this repository, and their formatting is not this gate's business.
    packages: list[str] = []
    for name in member_manifests(ctx):
        match = re.search(r'^name\s*=\s*"([^"]+)"', (ctx.repo / name).read_text(encoding="utf-8", errors="replace"), re.M)
        if match:
            packages.extend(["-p", match.group(1)])
    code, output = cargo(ctx, ["fmt", *packages, "--", "--check"], 180)
    if code is None:
        return result.skip(output)
    if code != 0 and "rustfmt" in output and "not installed" in output:
        return result.skip(f"rustfmt is not available for the pinned toolchain: {output.strip()[:200]}")
    if code == 0:
        return result
    return result.fail("formatting drift:\n" + "\n".join(tail(output, 40)))


def check_check(ctx: Ctx) -> Result:
    result = Result("cargo check --locked", "2.1")
    code, output = cargo(ctx, ["check", "--workspace", "--locked", "--message-format", "short"], 1200)
    if code is None:
        return result.skip(output)
    if code == 0:
        return result
    if "cannot update the lock file" in output or ("the lock file" in output and "needs to be updated" in output):
        return result.fail("Cargo.lock is out of date, --locked refuses to update it")
    return result.fail("check failed:\n" + "\n".join(tail(output, 30)))


def check_deps(ctx: Ctx) -> Result:
    """2.1: cargo tree must not contain the removed webview stack."""
    result = Result("dependency guard", "2.1")
    code, output = cargo(ctx, ["tree", "--workspace", "--locked", "-e", "all"], 300)
    if code is None:
        return result.skip(output)
    if code != 0:
        return result.fail("cargo tree failed:\n" + "\n".join(tail(output, 15)))
    hits = []
    for line in output.splitlines():
        lowered = line.lower()
        for denied in DEP_DENY:
            if denied in lowered:
                hits.append(f"{denied}: {line.strip()}")
                break
    if hits:
        return result.fail("denied dependencies present:\n" + "\n".join(hits[:20]))
    result.note(f"cargo tree scanned, none of {', '.join(DEP_DENY)} present")
    return result


HEX_COLOR_RE = re.compile(r"#[0-9a-fA-F]{3,8}\b")
RGB_CALL_RE = re.compile(r"\b(?:rgb|rgba|hsla?|hsl)\s*\(")
# A bare `Rgba` is a type in a signature; only a struct literal is a built value.
RGBA_LITERAL_RE = re.compile(r"\bRgba\s*\{")


def check_tokens(ctx: Ctx) -> Result:
    """2.1: literal colours live only in the theme modules."""
    result = Result("token guard", "2.1")
    roots = src_roots(ctx)
    if not roots:
        return result.fail("no source root found (looked for " + ", ".join(SRC_ROOTS) + ")")
    theme_files = {p.resolve() for root in roots for p in root.rglob("theme*.rs")}
    if not theme_files:
        return result.skip("no theme*.rs module to hold the tokens")
    offenders: list[str] = []
    files = [path for root in roots for path in rs_files(root)]
    for path in files:
        if path.resolve() in theme_files:
            continue
        cooked = strip_comments(path.read_text(encoding="utf-8", errors="replace"))
        for number, line in enumerate(cooked.splitlines(), start=1):
            for pattern, label in (
                (HEX_COLOR_RE, "hex colour"),
                (RGB_CALL_RE, "colour function"),
                (RGBA_LITERAL_RE, "Rgba literal"),
            ):
                if pattern.search(line):
                    offenders.append(f"{rel(ctx, path)}:{number}: {label}: {line.strip()}")
    if offenders:
        return result.fail("literal colours outside the theme module:\n" + "\n".join(offenders[:20]))
    result.note(f"scanned {len(files)} Rust files across {len(roots)} source roots, theme modules excluded")
    return result


# `BANAPE_BUILD_STAMP` is injected only when set explicitly. A build script that synthesizes a
# stamp from the local clock makes identical sources produce different binaries in different
# minutes, so no clock API may reappear in `app/build.rs`.
BUILD_SCRIPT = Path("app") / "build.rs"
BUILD_SCRIPT_CLOCK_RE = re.compile(
    r"\b(?:GetLocalTime|GetSystemTime|GetSystemTimeAsFileTime|GetSystemTimePreciseAsFileTime)\b"
    r"|\b(?:SystemTime|Instant|Utc|Local|OffsetDateTime)::now(?:_utc|_local)?\b"
    r"|\bstd::time\b"
)
BUILD_SCRIPT_REQUIRED = (
    "cargo:rerun-if-changed=build.rs",
    "cargo:rerun-if-env-changed=BANAPE_BUILD_STAMP",
    "cargo:rustc-env=BANAPE_BUILD_STAMP=",
)


def check_build_stamp(ctx: Ctx) -> Result:
    """2.1: the build script injects only an explicit stamp and never reads the clock."""
    result = Result("build stamp guard", "2.1")
    script = ctx.repo / BUILD_SCRIPT
    if not script.is_file():
        return result.fail(
            f"{BUILD_SCRIPT.as_posix()} is missing, so an explicit BANAPE_BUILD_STAMP cannot be injected"
        )
    raw = script.read_text(encoding="utf-8", errors="replace")
    missing = [needle for needle in BUILD_SCRIPT_REQUIRED if needle not in raw]
    if missing:
        return result.fail(
            f"{BUILD_SCRIPT.as_posix()} no longer carries the explicit stamp injection:\n"
            + "\n".join(f"missing `{needle}`" for needle in missing)
        )
    hits: list[str] = []
    for number, line in enumerate(strip_comments(raw).splitlines(), start=1):
        match = BUILD_SCRIPT_CLOCK_RE.search(line)
        if match:
            hits.append(
                f"{rel(ctx, script)}:{number}: reads the clock via `{match.group(0)}`: {line.strip()}"
            )
    if hits:
        return result.fail(
            "app/build.rs must not read the clock; the version stamp is injected only when "
            "BANAPE_BUILD_STAMP is set explicitly:\n" + "\n".join(hits[:10])
        )
    failure = run_selftest(ctx, result, "test_build_stamp_guard.py")
    if failure is not None:
        return failure
    result.note(
        "app/build.rs injects only an explicit BANAPE_BUILD_STAMP; no clock API present"
    )
    return result


def check_i18n(ctx: Ctx) -> Result:
    """2.1: five locales, equal key sets, equal placeholders, no empty values."""
    result = Result("i18n guard", "2.1")
    folders = [root / "i18n" for root in asset_roots(ctx) if (root / "i18n").is_dir()]
    if not folders:
        return result.fail("no assets/i18n directory in any asset root")
    # The member under app/ is the shipped UI, so its copy is the reference and the
    # loader crates' copies are held to it byte for byte.
    folders.sort(key=lambda p: (p.parts[-3] != "app", str(p)))
    folder = folders[0]
    files = sorted(folder.glob("*.json"))
    if len(files) != 5:
        return result.fail(f"expected 5 locale files in {rel(ctx, folder)}, found {len(files)}")
    locales: dict[str, dict[str, object]] = {}
    for path in files:
        try:
            locales[path.stem] = flat_keys(json.loads(path.read_text(encoding="utf-8")))
        except (OSError, json.JSONDecodeError) as exc:
            return result.fail(f"{path.name}: unreadable JSON ({exc})")
    reference = "zh-CN" if "zh-CN" in locales else files[0].stem
    base = locales[reference]
    union: set[str] = set()
    for table in locales.values():
        union |= set(table)
    problems: list[str] = []
    for name, table in sorted(locales.items()):
        missing = sorted(union - set(table))
        if missing:
            problems.append(f"{name}: {len(missing)} keys missing, e.g. {', '.join(missing[:5])}")
        for key, value in sorted(table.items()):
            if not isinstance(value, str):
                problems.append(f"{name}.{key}: value is {type(value).__name__}, not a string")
                continue
            if not value.strip():
                problems.append(f"{name}.{key}: empty value")
                continue
            if key in base and isinstance(base[key], str):
                here = sorted(PLACEHOLDER_RE.findall(value))
                there = sorted(PLACEHOLDER_RE.findall(base[key]))
                if here != there:
                    problems.append(f"{name}.{key}: placeholders {here} differ from {reference} {there}")
    if problems:
        return result.fail("i18n contract broken:\n" + "\n".join(problems[:25]))
    drift: list[str] = []
    for other in folders[1:]:
        for path in sorted(other.glob("*.json")):
            twin = folder / path.name
            if not twin.is_file():
                drift.append(f"{rel(ctx, path)}: no counterpart in {rel(ctx, folder)}")
            elif hashlib.sha256(path.read_bytes()).digest() != hashlib.sha256(twin.read_bytes()).digest():
                drift.append(f"{rel(ctx, path)} differs from {rel(ctx, twin)}")
    if drift:
        return result.fail("locale copies disagree:\n" + "\n".join(drift[:20]))
    # The design tree is the source, the shipped copy may add keys of its own: a key both
    # sides carry must hold the same value, and a key only design carries means the shipped
    # copy is behind. App-only keys are legal but listed, so their count cannot change unseen.
    source_dir = ctx.design / "gpui" / "assets" / "i18n"
    if not source_dir.is_dir():
        source_dir = ctx.design / "gpui" / "i18n"
    extra: list[str] = []
    if source_dir.is_dir():
        for path in sorted(folder.glob("*.json")):
            twin = source_dir / path.name
            if not twin.is_file():
                drift.append(f"{rel(ctx, path)}: no design counterpart in {twin}")
                continue
            try:
                shipped = flat_keys(json.loads(path.read_text(encoding="utf-8")))
                source = flat_keys(json.loads(twin.read_text(encoding="utf-8")))
            except (OSError, json.JSONDecodeError) as exc:
                return result.fail(f"{path.name}: unreadable JSON ({exc})")
            behind = sorted(set(source) - set(shipped))
            if behind:
                drift.append(
                    f"{rel(ctx, path)}: {len(behind)} keys of the design source are missing, "
                    f"e.g. {', '.join(behind[:5])}"
                )
            for key in sorted(set(source) & set(shipped)):
                if source[key] != shipped[key]:
                    drift.append(
                        f"{rel(ctx, path)}.{key}: {shipped[key]!r} but the design source says "
                        f"{source[key]!r}"
                    )
            extra.extend(f"{path.stem}.{key}" for key in sorted(set(shipped) - set(source)))
    if drift:
        return result.fail("shipped copy disagrees with the design source:\n" + "\n".join(drift[:25]))
    result.note(
        f"{rel(ctx, folder)}: {len(files)} locales, {len(base)} leaves each, placeholders consistent"
    )
    if extra:
        result.note(
            f"{len(extra)} app-only keys are not in the design source (legal, listed): "
            + ", ".join(extra[:25])
            + (" …" if len(extra) > 25 else "")
        )
    return result


# Baseline 2.1: these six characters sit in `EXTRA_CHARS` of the subset script, but no Noto
# face carries a glyph for any of them, so the subset keeps an empty slot and the UI draws a
# box. Icons are paths in `icons.json`; copy never spells a symbol.
FORBIDDEN_SYMBOLS = "✔✕✖►◄∙"


def check_symbols(ctx: Ctx) -> Result:
    """2.1: shipped copy does not spell a symbol the bundled families cannot draw."""
    result = Result("symbol guard", "2.1")
    offenders: list[str] = []
    for root in src_roots(ctx):
        for path in rs_files(root):
            for number, body in string_literals(path):
                for char in body:
                    if char in FORBIDDEN_SYMBOLS:
                        offenders.append(f"{rel(ctx, path)}:{number}: U+{ord(char):04X} {char!r}")
    scanned = 0
    for root in asset_roots(ctx):
        json_paths = sorted(root.glob("*.json")) + sorted((root / "i18n").glob("*.json"))
        for path in json_paths:
            scanned += 1
            for where, body in json_strings(path):
                for char in body:
                    if char in FORBIDDEN_SYMBOLS:
                        offenders.append(f"{rel(ctx, path)} {where}: U+{ord(char):04X} {char!r}")
    if offenders:
        return result.fail(
            "copy spells a symbol with no glyph in the bundled families "
            f"({FORBIDDEN_SYMBOLS}); draw them as paths from icons.json instead:\n"
            + "\n".join(offenders[:20])
        )
    result.note(f"no {FORBIDDEN_SYMBOLS} in Rust literals or in {scanned} json files")
    return result


# Baseline 2.2: a font size spelled as a literal detaches the screen from SPEC 3.3, so a
# specimen change never reaches the UI. Every size comes from a `Role` in the theme module.
BARE_TEXT_SIZE = re.compile(r"text_size\(\s*px\(\s*[0-9][0-9.]*\s*\)\s*\)")


def check_type_scale(ctx: Ctx) -> Result:
    """2.2: no font size is a bare literal, and every Role has a consumer."""
    result = Result("type scale", "2.2")
    offenders: list[str] = []
    calls = 0
    files: list[Path] = []
    for root in src_roots(ctx):
        files.extend(rs_files(root))
    bodies = {path: path.read_text(encoding="utf-8", errors="replace") for path in files}
    for path, text in bodies.items():
        calls += len(re.findall(r"text_size\(", text))
        for match in BARE_TEXT_SIZE.finditer(text):
            line = text.count("\n", 0, match.start()) + 1
            offenders.append(f"{rel(ctx, path)}:{line}: {match.group(0)}")
    # A ladder step nothing reads is a rule that only exists on paper: the specimen says 40px
    # for the title and the view spells 28 by hand, so neither side ever contradicts the other.
    theme_text = ""
    for path, text in bodies.items():
        if path.name == "theme.rs":
            theme_text += text
    roles = re.findall(r"^pub const ([A-Z0-9_]+): Role", theme_text, re.M)
    other_text = [text for path, text in bodies.items() if path.name != "theme.rs"]
    orphan: list[str] = []
    referenced = 0
    for name in roles:
        count = sum(len(re.findall(rf"\b{name}\b", text)) for text in other_text)
        if count:
            referenced += 1
        else:
            orphan.append(name)
    if offenders or orphan:
        lines: list[str] = []
        if offenders:
            lines.append(
                f"{len(offenders)} font size literals in {calls} text_size calls; take the size from a "
                "`Role` constant instead (icons keep their own argument and are not counted):"
            )
            lines.extend(offenders[:20])
        if orphan:
            lines.append(
                f"{len(orphan)} of {len(roles)} `Role` constants are consumed by nothing, so those "
                "steps of the ladder only exist on paper:"
            )
            lines.extend(f"  {name}: 0 references" for name in orphan[:20])
        return result.fail("\n".join(lines))
    result.note(
        f"no bare font size in {calls} text_size calls; {referenced} of {len(roles)} `Role` "
        "constants are consumed"
    )
    return result


def markdown_files(repo: Path) -> list[Path]:
    skip = {".git", "target", "node_modules", "assets"}
    rows: list[Path] = []
    for path in repo.rglob("*.md"):
        if any(part in skip for part in path.parts):
            continue
        rows.append(path)
    return sorted(rows)


def check_docs(ctx: Ctx) -> Result:
    """2.1: root whitelist, and no live document points at deleted tooling."""
    result = Result("docs guard", "2.1")
    root_docs = sorted(p.name for p in ctx.repo.glob("*.md") if p.is_file())
    missing = sorted({"README.md", "AGENTS.md"} - set(root_docs))
    if missing:
        return result.fail("root Markdown missing: " + ", ".join(missing))
    extra = [name for name in root_docs if name not in DOC_WHITELIST]
    if extra:
        return result.fail("root Markdown outside the whitelist: " + ", ".join(extra))
    offenders: list[str] = []
    for path in markdown_files(ctx.repo):
        rel = path.relative_to(ctx.repo).as_posix()
        if rel in EXEMPT_DOCS:
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        for number, line in enumerate(text.splitlines(), start=1):
            for ref in DEAD_REFS:
                if ref in line:
                    offenders.append(f"{rel}:{number}: references removed tooling ({ref}): {line.strip()[:110]}")
                    break
    if offenders:
        return result.fail(
            "documents still describe the deleted stack:\n" + "\n".join(offenders[:20])
        )
    result.note(f"root Markdown: {', '.join(root_docs)}; {len(markdown_files(ctx.repo))} files scanned")
    return result


def tree_files(root: Path) -> dict[str, Path]:
    """Every file under `root`, keyed by its POSIX path relative to the root."""
    if not root.is_dir():
        return {}
    return {
        path.relative_to(root).as_posix(): path
        for path in root.rglob("*")
        if path.is_file()
    }


def check_assets(ctx: Ctx) -> Result:
    """2.1: exactly one asset tree, `app/assets` (AGENTS.md section 1)."""
    result = Result("asset root", "2.1")
    root = ctx.repo / ASSET_ROOT
    files = tree_files(root)
    if not files:
        return result.fail(f"{ASSET_ROOT} holds no files, so nothing is embedded")
    # A second tree is the defect M13 and M18 were about: two copies of the same data,
    # compared or not, drift apart. Any other directory named `assets` counts, not only one
    # that carries an `i18n` subtree: a partial copy (fonts only) is the same drift, and a
    # script that regenerates the old root tree writes it before anyone notices.
    #
    # The scan is scoped to the workspace members, not the whole checkout: `include_str!`
    # resolves next to the Rust source, so a copy outside every member is invisible to the
    # binary and cannot drift from what is embedded. `design/gpui/assets` is the rendering
    # scripts' fixture — no Rust code reads it — and counting it as a second tree would have
    # this rule police a directory it has no way to reach.
    member_dirs = {Path(name).parent for name in member_manifests(ctx)}
    seen: dict[str, Path] = {}
    for directory in member_dirs:
        for path in (ctx.repo / directory).rglob("assets"):
            if (
                path.is_dir()
                and path != root
                and not ({"target", ".git"} & set(path.relative_to(ctx.repo).parts))
            ):
                seen[rel(ctx, path)] = path
    duplicates = sorted(seen)
    if duplicates:
        return result.fail(
            "a second asset tree exists inside a workspace member; `include_str!` resolves "
            "next to the source, so one of the two is dead weight that will drift (M13, M18):\n"
            + "\n".join(duplicates[:10])
        )
    buckets: dict[str, int] = {}
    for name in files:
        bucket = name.split("/")[0] if "/" in name else name.rsplit(".", 1)[-1]
        buckets[bucket] = buckets.get(bucket, 0) + 1
    shape = ", ".join(f"{bucket} {count}" for bucket, count in sorted(buckets.items()))
    result.note(f"{ASSET_ROOT}: {len(files)} files, no second tree under a member ({shape})")
    return result


DROP_TOKEN = "SURFACE_DROP"
# The one warm card face in v14: `1-empty.png` sits on #FCFBF8 while the other five
# cards are #FFFFFF, so the empty drop card gets its own token instead of bending
# SURFACE. Both spellings are accepted because theme modules write `rgb(0x...)`.
DROP_TOKEN_VALUES = ("0xfcfbf8", "#fcfbf8")


def check_drop_surface(ctx: Ctx) -> Result:
    """2.1: one drop-card token, one consumer; a second consumer fails."""
    result = Result("drop surface guard", "2.1")
    files = [path for root in src_roots(ctx) for path in root.rglob("*.rs")]
    definition = re.compile(rf"pub const {DROP_TOKEN}\b[^;]*=\s*([^;]+);")
    defines: list[tuple[Path, str]] = []
    for path in files:
        text = path.read_text(encoding="utf-8", errors="replace")
        found = definition.search(text)
        if found:
            defines.append((path, found.group(1).strip()))
    if not defines:
        return result.fail(
            f"{DROP_TOKEN} is not defined in any theme module; SPEC needs it for the "
            "empty drop card (#FCFBF8)"
        )
    wrong = [
        (path, value)
        for path, value in defines
        if not any(candidate in value.lower() for candidate in DROP_TOKEN_VALUES)
    ]
    if wrong:
        return result.fail(
            "token value is not #FCFBF8:\n"
            + "\n".join(f"{rel(ctx, path)}: {value}" for path, value in wrong)
        )
    owners = {path for path, _ in defines}
    consumers: list[str] = []
    for path in files:
        if path in owners:
            continue
        for number, line in enumerate(
            path.read_text(encoding="utf-8", errors="replace").splitlines(), start=1
        ):
            if DROP_TOKEN in line and not line.strip().startswith("//"):
                consumers.append(f"{rel(ctx, path)}:{number}")
    if not consumers:
        return result.fail(
            f"{DROP_TOKEN} has no consumer; the empty drop card is the only place it may be used"
        )
    if len(consumers) > 1:
        return result.fail(
            f"{DROP_TOKEN} has {len(consumers)} consumers, the empty drop card is the only one "
            "allowed:\n" + "\n".join(consumers[:10])
        )
    result.note(
        f"{DROP_TOKEN} = #FCFBF8 defined in "
        f"{', '.join(rel(ctx, path) for path in sorted(owners))}; single consumer {consumers[0]}"
    )
    return result


def run_selftest(ctx: Ctx, result: Result, script: str) -> "Result | None":
    """Run a guard's own cases; a guard that never fails is worth as much as no guard.

    Returns the failure to hand back, or None when the cases pass or the file is absent.
    """
    selftest = ctx.repo / "scripts" / script
    if not selftest.is_file():
        return None
    try:
        proof = subprocess.run(
            [sys.executable, str(selftest)],
            cwd=str(ctx.repo),
            capture_output=True,
            text=True,
            timeout=ctx.timeout(180),
        )
    except subprocess.TimeoutExpired:
        return result.fail(
            f"`{rel(ctx, selftest)}` did not finish in time, so this guard is unproven right now"
        )
    if proof.returncode != 0:
        tail = (proof.stderr or proof.stdout or "").strip().splitlines()[-6:]
        return result.fail(
            f"`{rel(ctx, selftest)}` failed, so the rules above do not all fire:\n" + "\n".join(tail)
        )
    return None


# Shadows come from four warm-token layers in the theme module. The built-in presets are
# neutral black with a positive spread, which is why the tray edge went grey on warm paper.
SHADOW_TOKENS = ("SHADOW_DOCK", "SHADOW_CARD", "SHADOW_RAISE", "SHADOW_BTN")
BUILTIN_SHADOW_RE = re.compile(r"\bshadow_(?:2xl|xl|lg|md|sm|xs)\s*\(")
# v14 fades exactly one whole control: `.nav-step.locked { opacity: .5 }`. Any `opacity(` fades
# the label as well as the fill, so the rule is about the place, not the number: that one line
# carries the marker `// baseline: nav-step-locked` next to the call, and every other `opacity(`
# fails. The marker only counts inside the builder chain it documents — a `nav-step-` id above it
# and the `!reachable` guard on the same line — so a marker pasted onto a button grants nothing.
OPACITY_RE = re.compile(r"\bopacity\s*\(")
NAV_STEP_MARKER = "// baseline: nav-step-locked"
NAV_STEP_ID_RE = re.compile(r'\.id\([^)]*"nav-step')
NAV_STEP_GUARD_RE = re.compile(r"\.when\(\s*!reachable\b")
NAV_STEP_LOOKBACK = 60


def check_shadow(ctx: Ctx) -> Result:
    """2.1: shadows come from the theme tokens, the tokens are used, only the nav step fades."""
    result = Result("shadow guard", "2.1")
    roots = src_roots(ctx)
    if not roots:
        return result.fail("no source root found (looked for " + ", ".join(SRC_ROOTS) + ")")
    files = [path for root in roots for path in rs_files(root)]
    theme_files = {path.resolve() for path in files if path.name.startswith("theme")}
    if not theme_files:
        return result.fail("no theme*.rs module to hold the shadow tokens")
    builtin: list[str] = []
    faded: dict[str, int] = {}
    markers: list[tuple[Path, int, str]] = []
    nav_step: list[str] = []
    uses = dict.fromkeys(SHADOW_TOKENS, 0)
    for path in files:
        is_theme = path.resolve() in theme_files
        raw = path.read_text(encoding="utf-8", errors="replace")
        cooked = strip_comments(raw)
        lines = cooked.splitlines()
        raw_lines = raw.splitlines()
        for number, line in enumerate(lines, start=1):
            match = BUILTIN_SHADOW_RE.search(line)
            if match and not is_theme:
                builtin.append(f"{rel(ctx, path)}:{number}: {match.group(0)}… {line.strip()[:70]}")
            raw_line = raw_lines[number - 1] if number <= len(raw_lines) else ""
            if NAV_STEP_MARKER in raw_line:
                markers.append((path, number, line))
            if OPACITY_RE.search(line):
                guarded = bool(NAV_STEP_GUARD_RE.search(line))
                anchored = any(
                    NAV_STEP_ID_RE.search(above)
                    for above in lines[max(0, number - 1 - NAV_STEP_LOOKBACK) : number - 1]
                )
                marked = NAV_STEP_MARKER in raw_line
                calls = OPACITY_RE.findall(line)
                for _ in calls:
                    place = f"{rel(ctx, path)}:{number}: {line.strip()[:70]}"
                    if guarded and anchored and marked and len(calls) == 1:
                        nav_step.append((rel(ctx, path), number, place))
                    else:
                        faded[place] = faded.get(place, 0) + 1
            if not is_theme:
                for token in SHADOW_TOKENS:
                    uses[token] += line.count(token)
    dead = [token for token, count in uses.items() if count == 0]
    problems: list[str] = []
    if builtin:
        problems.append(
            f"the built-in shadow presets are used {len(builtin)} time(s); they are neutral black "
            "and spread in every direction, which greys warm paper:\n" + "\n".join(builtin[:12])
        )
    if dead:
        problems.append(
            f"defined in the theme module but never used: {', '.join(dead)}. A token nothing "
            "consumes is a rule that only exists on paper:\n"
            + "\n".join(f"  {token}: 0 reference(s) outside the theme module" for token in dead)
        )
    if faded:
        listed = [
            f"{place} ×{count}" if count > 1 else place for place, count in faded.items()
        ]
        problems.append(
            f"a whole control is faded {sum(faded.values())} time(s). A disabled control lowers the "
            "fill's alpha and keeps the label at ON_ACCENT, or the label melts into the fill; the "
            "locked nav step is the only whole-control fade v14 has:\n" + "\n".join(listed[:12])
        )
    if len(nav_step) > 1:
        problems.append(
            f"{len(nav_step)} places claim to be the locked nav step, but v14 has exactly one "
            "whole-control fade:\n" + "\n".join(place for _f, _n, place in nav_step[:12])
        )
    if len(markers) > 1:
        problems.append(
            f"the marker `{NAV_STEP_MARKER}` is written {len(markers)} time(s); it labels one line, "
            "so a second copy is a claim nobody checked:\n"
            + "\n".join(f"{rel(ctx, path)}:{number}" for path, number, _line in markers[:12])
        )
    elif markers and not nav_step:
        idle_path, idle_number, _line = markers[0]
        problems.append(
            f"the marker `{NAV_STEP_MARKER}` sits at {rel(ctx, idle_path)}:{idle_number}, on a line "
            "that does not fade the locked nav step. It documents a chain that renders `nav-step-*` "
            "and guards on `!reachable`; anywhere else it grants nothing"
        )
    if problems:
        return result.fail("\n".join(problems))
    failure = run_selftest(ctx, result, "test_shadow_guard.py")
    if failure is not None:
        return failure
    fade = (
        f"{len(nav_step)} `opacity(` call in the tree, on the marked locked nav step"
        if nav_step
        else "no `opacity(` call anywhere in the tree"
    )
    result.note(
        f"no built-in shadow outside the theme module; {fade}; "
        + ", ".join(f"{token}×{count}" for token, count in uses.items())
        + "; the guard's own cases all fire"
    )
    return result


IGNORE_REQUIRED = ("target", "bin/x64", "config.json", "AGENTS.local.md")


def gitignore_patterns(repo: Path) -> list[str]:
    """`.gitignore` patterns as bare path prefixes; negations and comments dropped."""
    path = repo / ".gitignore"
    if not path.is_file():
        return []
    patterns: list[str] = []
    for raw in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw.strip()
        if not line or line.startswith("#") or line.startswith("!"):
            continue
        patterns.append(line.lstrip("/").rstrip("/").replace("\\", "/"))
    return patterns


def ignored_by(patterns: list[str], target: str) -> bool:
    """True when a pattern covers `target` itself, a parent of it, or its file name."""
    name = target.rsplit("/", 1)[-1]
    for pattern in patterns:
        if pattern in ("*", "**"):
            return True
        if pattern.startswith("*") and name.endswith(pattern[1:]):
            return True
        if target == pattern or target.startswith(pattern + "/"):
            return True
    return False


def check_target_dir(ctx: Ctx) -> Result:
    """1: build output and machine state stay out of version control, judged from files."""
    result = Result("build output ignored", "1")
    patterns = gitignore_patterns(ctx.repo)
    missing = [name for name in IGNORE_REQUIRED if not ignored_by(patterns, name)]
    if missing:
        return result.fail(
            ".gitignore does not cover " + ", ".join(missing) + "; patterns on disk: "
            + (", ".join(patterns) if patterns else "none")
        )
    # Artifacts may sit on disk after a local build; the rule is that every one of them
    # is covered by a pattern. A stray they are not covered by is what reaches a commit.
    found: list[str] = []
    for current, dirs, files in os.walk(ctx.repo):
        current_path = Path(current)
        if current_path == ctx.repo:
            prefix = ""
        else:
            prefix = current_path.relative_to(ctx.repo).as_posix() + "/"
        for name in list(dirs):
            if name in (".git", "node_modules"):
                dirs.remove(name)
                continue
            if name == "target":
                found.append(prefix + name + "/")
                dirs.remove(name)  # never walk 8 GB of object files to prove one pattern
                continue
            elif name == "x64" and (prefix + "bin").endswith("bin"):
                found.append(prefix + name + "/")
        for name in files:
            if name.lower().endswith(".exe"):
                found.append(prefix + name)
    unignored = [
        item
        for item in found
        if not ignored_by(patterns, item.rstrip("/"))
    ]
    if unignored:
        return result.fail(
            "artifacts on disk that .gitignore does not cover:\n"
            + "\n".join(sorted(unignored)[:15])
        )
    result.note(
        ".gitignore covers " + ", ".join(IGNORE_REQUIRED) + f"; {len(found)} artifact(s) on disk, "
        f"all ignored; CARGO_TARGET_DIR={ctx.target_dir}"
    )
    return result


def check_lock_tracked(ctx: Ctx) -> Result:
    """2.1: the lockfile is present and not ignored; tracked only when a work tree exists."""
    result = Result("lockfile present and not ignored", "2.1")
    if not (ctx.repo / "Cargo.lock").is_file():
        return result.fail("Cargo.lock is not in the workspace root")
    if ignored_by(gitignore_patterns(ctx.repo), "Cargo.lock"):
        return result.fail(
            "Cargo.lock is git-ignored, so no build in this tree is reproducible from a clone"
        )
    code, output = git(ctx, ["rev-parse", "--is-inside-work-tree"])
    if code is None or code != 0:
        result.note("Cargo.lock is present and not ignored; no work tree to ask about tracking")
        return result
    code, output = git(ctx, ["ls-files", "--error-unmatch", "Cargo.lock"])
    if code != 0:
        return result.fail("Cargo.lock sits inside a work tree but git does not track it")
    result.note("Cargo.lock is present, not ignored and tracked")
    return result


# ---------------------------------------------------------------------------
# pre-push
# ---------------------------------------------------------------------------


def check_build(ctx: Ctx) -> Result:
    result = Result("cargo build --locked", "2.2")
    code, output = cargo(ctx, ["build", "--workspace", "--locked", "--message-format", "short"], 2400)
    if code is None:
        return result.skip(output)
    if code == 0:
        return result
    return result.fail("build failed:\n" + "\n".join(tail(output, 30)))


def check_clippy(ctx: Ctx) -> Result:
    result = Result("cargo clippy -D warnings", "2.2")
    code, output = cargo(ctx, ["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"], 2400)
    if code is None:
        return result.skip(output)
    if code != 0 and "not installed" in output:
        return result.skip("clippy component missing from the pinned toolchain")
    if code == 0:
        return result
    return result.fail("clippy findings:\n" + "\n".join(tail(output, 30)))


def check_test(ctx: Ctx) -> Result:
    result = Result("cargo test --locked", "2.2")
    code, output = cargo(ctx, ["test", "--workspace", "--all-targets", "--locked"], 2400)
    if code is None:
        return result.skip(output)
    if code == 0:
        passed = re.findall(r"test result: ok\. (\d+) passed", output)
        result.note("test result lines: " + (", ".join(passed) if passed else "none reported"))
        return result
    return result.fail("tests failed:\n" + "\n".join(tail(output, 35)))


INCLUDE_RE = re.compile(r'include_bytes!\(\s*[rb]?"([^"]+)"\s*\)')


def bundled_fonts(ctx: Ctx) -> tuple[list[Path], dict[tuple[str, str, int], list[str]], set[int], list[str]]:
    """Every include_bytes! font: paths, (root, family, weight) -> files, cmap, notes.

    The root is part of the key on purpose: two crates that each register their own
    copy never meet in one process, so identical bytes under two asset roots are a
    duplication note, not an ambiguity. Inside one root, two files claiming the same
    family and weight is the defect.
    """
    paths: list[Path] = []
    families: dict[tuple[str, str, int], list[str]] = {}
    coverage: set[int] = set()
    seen: set[Path] = set()
    for root in src_roots(ctx):
        for path in rs_files(root):
            text = path.read_text(encoding="utf-8", errors="replace")
            for match in INCLUDE_RE.finditer(text):
                target = (path.parent / match.group(1)).resolve()
                paths.append(target)
                if not target.is_file() or target in seen:
                    continue
                seen.add(target)
                data = target.read_bytes()
                try:
                    weight = font_weight(data)
                    for name in font_families(data):
                        families.setdefault((rel(ctx, root), name, weight), []).append(str(target))
                    coverage |= font_codepoints(data)
                except (ValueError, struct.error):
                    continue
    shared = sorted({(name, weight) for _root, name, weight in families
                     if sum(1 for r, n, w in families if (n, w) == (name, weight)) > 1})
    notes = [
        f"family {name!r} weight {weight} is bundled under more than one source root; "
        "identical copies, so fold the asset tree when convenient"
        for name, weight in shared
    ]
    return paths, families, coverage, notes


def check_fonts(ctx: Ctx) -> Result:
    """2.2: bundled fonts exist, register as TTF/OTF, and resolve to a family."""
    result = Result("font guard", "2.2")
    paths, families, _, notes = bundled_fonts(ctx)
    if not paths:
        return result.skip("no include_bytes! font in src")
    problems: list[str] = []
    unique = sorted({p for p in paths})
    for path in unique:
        if not path.is_file():
            problems.append(f"missing file: {path}")
            continue
        if path.suffix.lower() not in (".ttf", ".otf"):
            problems.append(f"{path.name}: {path.suffix} is not a GPUI-registrable font")
            continue
        try:
            if not font_families(path.read_bytes()):
                problems.append(f"{path.name}: name table has no family (nameID 1 or 16)")
        except (ValueError, struct.error) as exc:
            problems.append(f"{path.name}: name table unreadable ({exc})")
    # A family+weight declared by more than one bundled file in the same crate is
    # picked arbitrarily by DirectWrite, so the weight you ask for may not be the
    # weight you get. Different weights of one family are the normal case.
    for (root, name, weight), files in sorted(families.items()):
        if len(files) > 1:
            problems.append(
                f"{root}: family {name!r} weight {weight} is declared by {len(files)} files "
                f"({', '.join(sorted(set(files)))}); keep one file per family and weight"
            )
    if problems:
        return result.fail("bundled fonts:\n" + "\n".join(problems[:20]))
    by_family: dict[str, list[int]] = {}
    for _root, name, weight in families:
        by_family.setdefault(name, []).append(weight)
    table = "; ".join(f"{name}: {', '.join(str(w) for w in sorted(set(by_family[name])))}" for name in sorted(by_family))
    result.note(f"{len(unique)} bundled fonts, families and weights -> {table}")
    for note in notes:
        result.note(note)
    return result


FONT_SUBSET_SCRIPT = Path("scripts") / "subset_fonts.py"
FONT_SUBSET_TEMP = "font-subset"
# The subset bytes depend on fonttools, not only on the text: a version bump rewrites every
# file. Recorded in AGENTS.local.md; a mismatch is a skip that names both versions.
FONTTOOLS_VERSION = "4.69.1"


def load_font_subset_module(path: Path):
    """Import the design script without running it: its work is guarded by `__name__`."""
    import importlib.util

    spec = importlib.util.spec_from_file_location("banape_subset_fonts", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def check_font_subset(ctx: Ctx) -> Result:
    """2.2: the bundled fonts equal what subset_fonts.py cuts from today's text.

    Text can be edited without re-cutting, and nothing else notices: the cmap still covers
    the old strings, so glyphs for new copy go missing only when that screen is drawn. The
    gate re-cuts into the target directory and compares sha256, which is the only way to see
    the drift before a user does.
    """
    result = Result("font subset sha", "2.2")
    try:
        import fontTools
    except ImportError:
        return result.skip("fonttools is not installed, so the subset cannot be reproduced")
    installed = getattr(fontTools, "version", "unknown")
    if installed != FONTTOOLS_VERSION:
        return result.skip(
            f"fonttools {installed} is installed and the byte baseline was cut with "
            f"{FONTTOOLS_VERSION}; a different version rewrites every file, so no sha can be "
            "compared until the pinned version is used"
        )
    script = ctx.repo / FONT_SUBSET_SCRIPT
    if not script.is_file():
        return result.skip(
            f"{FONT_SUBSET_SCRIPT.as_posix()} is not in the repository, so the subset cannot be recomputed"
        )
    try:
        module = load_font_subset_module(script)
    except Exception as exc:  # fonttools absent is the usual cause
        return result.skip(f"cannot import {FONT_SUBSET_SCRIPT.name}: {exc}")
    # The script lives in this repository and reads its defaults from the repository layout;
    # pin every directory explicitly so a moved checkout or another cwd cannot change the cut.
    module.ASSETS_DIR = ctx.repo / "app" / "assets"
    module.I18N_DIR = module.ASSETS_DIR / "i18n"
    module.OUT_DIR = ctx.target_dir / FONT_SUBSET_TEMP
    module.CORE_DIR = ctx.engine
    text = module.collect_chars()
    out_dir = ctx.target_dir / FONT_SUBSET_TEMP
    problems: list[str] = []
    shas: list[str] = []
    for role, name in module.OUTPUT_NAMES.items():
        source = module.DEFAULTS[role]
        if not source.is_file():
            return result.skip(f"source font for {role} is missing: {source}")
        cut = out_dir / name
        try:
            module.subset_font(source, cut, text)
        except Exception as exc:
            problems.append(f"{name}: subsetting failed ({exc})")
            continue
        shipped = ctx.repo / "app" / "assets" / "fonts" / name
        if not shipped.is_file():
            problems.append(f"{name}: not bundled under app/assets/fonts")
            continue
        cut_sha = sha256_file(cut)[:12]
        shipped_sha = sha256_file(shipped)[:12]
        if cut_sha != shipped_sha:
            problems.append(
                f"{name}: shipped {shipped_sha} but {FONT_SUBSET_SCRIPT.name} cuts {cut_sha}; "
                "re-cut the subset after the copy is final"
            )
        else:
            shas.append(f"{name}: {shipped_sha}")
    if problems:
        return result.fail("font subset drift:\n" + "\n".join(problems))
    result.note(f"charset {len(text)} characters; " + "; ".join(shas))
    return result


def check_glyphs(ctx: Ctx) -> Result:
    """2.2: every shipped string stays inside the bundled cmap union."""
    result = Result("glyph guard", "2.2")
    _, _, coverage, _ = bundled_fonts(ctx)
    if not coverage:
        return result.skip("no bundled font cmap available to check against")
    roots = src_roots(ctx)
    if ctx.engine.is_dir():
        roots.append(ctx.engine / "src")
    else:
        result.note(f"engine crate not found at {ctx.engine}; UI strings only")
    offenders: list[str] = []
    for root in roots:
        for path in rs_files(root):
            for number, body in string_literals(path):
                for char in body:
                    problem = glyph_problem(char, coverage)
                    if problem:
                        offenders.append(f"{path.name}:{number}: {problem}")
    scanned = 0
    data_files = [(root / name) for root in asset_roots(ctx) for name in GLYPH_DATA_FILES]
    for path in data_files:
        if not path.is_file():
            result.note(f"{rel(ctx, path)}: not present, nothing to check")
            continue
        scanned += 1
        for where, body in json_strings(path):
            for char in body:
                problem = glyph_problem(char, coverage)
                if problem:
                    offenders.append(f"{rel(ctx, path)}:{where}: {problem}")
    if offenders:
        seen: set[str] = set()
        unique = [item for item in offenders if not (item in seen or seen.add(item))]
        return result.fail("text outside the bundled glyph set:\n" + "\n".join(unique[:25]))
    result.note(
        f"coverage checked against {len(coverage)} code points in Rust literals "
        f"and {scanned}/{len(data_files)} data files"
    )
    return result


def check_gpui_pin(ctx: Ctx) -> Result:
    """2.2: gpui is pinned exactly wherever a member uses it, and the lockfile is present."""
    result = Result("gpui pinned", "2.2")
    manifests = member_manifests(ctx)
    # The UI member must carry both lines, asserted before the loop so deleting a dependency
    # line can never pass the pin check by having nothing left to compare.
    ui = ctx.repo / "app" / "Cargo.toml"
    ui_text = ui.read_text(encoding="utf-8", errors="replace") if ui.is_file() else ""
    for crate in ("gpui", "gpui_platform"):
        if not re.search(rf'^{crate}\s*=', ui_text, re.M):
            return result.fail(
                f"app/Cargo.toml has no {crate} dependency line; the UI member must pin both"
            )
    users = 0
    for name in manifests:
        manifest = ctx.repo / name
        if not manifest.is_file():
            return result.fail(f"missing {name}")
        text = manifest.read_text(encoding="utf-8", errors="replace")
        uses = False
        for crate in ("gpui", "gpui_platform"):
            match = re.search(rf'^{crate}\s*=\s*"([^"]+)"', text, re.M)
            # A member with no line does not use the window stack. Demanding a line anyway
            # would add a fake dependency edge and drag the whole toolkit into a library that
            # has no window (`core`); the pin belongs where gpui is really used.
            if not match:
                continue
            uses = True
            if match.group(1) != "=0.3.0":
                return result.fail(f"{name}: {crate} is {match.group(1)!r}, the baseline requires '=0.3.0'")
        if uses:
            users += 1
    if not (ctx.repo / "Cargo.lock").is_file():
        return result.fail("Cargo.lock is not in the repository")
    result.note(
        f"{users} of {len(manifests)} members use gpui, all pinned =0.3.0; app carries both lines; Cargo.lock present"
    )
    return result


# `render.py` draws the design frames and measures the detail titles; `CHROME` is the only browser
# path it will use (`render.py` reads the same variable first), so the gate reports that path instead
# of hunting for another install.
RENDER_PY = ("design", "gpui", "render.py")
RENDER_CHROME = os.environ.get("CHROME", r"C:\Program Files\Google\Chrome\Application\chrome.exe")
# One `--check` run and one `--computed` run: 63 s and 71 s measured on 2027-01-02, so 300 s each
# leaves room for a cold disk without letting a hang become the result.
RENDER_TIMEOUT = 300


def check_title_computed(ctx: Ctx) -> Result:
    """2.2: the token comparison and the H1-H8 title rules actually run, and `unmeasured` is not green."""
    result = Result("title computed", "2.2")
    render = ctx.design / "gpui" / "render.py"
    if not render.is_file():
        return result.skip(f"`{'/'.join(RENDER_PY)}` is missing, so nothing measures the titles")
    if not Path(RENDER_CHROME).is_file():
        return result.skip(
            f"CHROME is {RENDER_CHROME!r}, which is not a file; `render.py` cannot draw a frame "
            "without it (install it or point CHROME at one, the gate never guesses)"
        )
    for flag, label in (
        ("--check", "token comparison and the 45 frames"),
        ("--computed", "the H1-H8 title rules and geometry"),
    ):
        code, output = run([sys.executable, str(render), flag], ctx.repo, ctx.timeout(RENDER_TIMEOUT))
        if code is None:
            return result.skip(output)
        if code == -9:
            return result.fail(
                f"`python {'/'.join(RENDER_PY)} {flag}` did not finish in {ctx.timeout(RENDER_TIMEOUT)}s, "
                f"so {label} were never checked"
            )
        if code == 0:
            result.note(f"`{flag}`: exit 0, {label}")
            continue
        if code == 2:
            return result.fail(
                f"`python {'/'.join(RENDER_PY)} {flag}` exited 2: an assertion never ran (unmeasured or "
                f"skip), so {label} are not proven and this is not a pass:\n" + "\n".join(tail(output, 20))
            )
        return result.fail(
            f"`python {'/'.join(RENDER_PY)} {flag}` exited {code}:\n" + "\n".join(tail(output, 20))
        )
    result.note("both runs exited 0, so a skippable check cannot hide behind a green summary")
    return result


# ---------------------------------------------------------------------------
# pre-release
# ---------------------------------------------------------------------------


def check_release_build(ctx: Ctx) -> Result:
    result = Result("cargo build --release", "2.3")
    code, output = cargo(ctx, ["build", "--workspace", "--release", "--locked", "--message-format", "short"], 4800)
    if code is None:
        return result.skip(output)
    if code == 0:
        return result
    return result.fail("release build failed:\n" + "\n".join(tail(output, 30)))


def check_release_test(ctx: Ctx) -> Result:
    result = Result("cargo test --release", "2.3")
    code, output = cargo(ctx, ["test", "--workspace", "--release", "--locked"], 4800)
    if code is None:
        return result.skip(output)
    if code == 0:
        return result
    return result.fail("release tests failed:\n" + "\n".join(tail(output, 35)))


# ---------------------------------------------------------------------------
# Baseline 2.3: the screenshot list, owned by the design tree
# ---------------------------------------------------------------------------

# `gpui/screenshot-baseline.md` is the only list of shots; elsewhere an entry is
# quoted as `baseline:A05` and `docs/acceptance.md` never repeats the rows
# (section 10: "本清单是唯一来源"). Keeping the list in one file is also why this
# script parses it instead of enumerating `assets/v14/*.png`: the v14 PNGs are
# references, not shots.
SHOT_DOC = Path("gpui") / "screenshot-baseline.md"
SHOT_ROW = re.compile(r"^\|\s*([ABCDR]\d{2})\s*\|\s*`([^`]+\.png)`\s*\|(.*)$")
SHOT_REF = re.compile(r"`(assets/v14/[^`]+\.png)`")
SHOT_NAME = re.compile(
    r"^(?:ref|(?P<tier>wide|narrow)(?:@(?P<dpi>125|150))?)_[a-z0-9-]+_"
    r"(?:zh-CN|en|ja|ko|ru)\.png$"
)
# Section 4: 14 + 5 + 5 + 4 + 3 = 31 shots, 28 compared and 3 archived.
SHOT_GROUP_SIZE = {"A": 14, "B": 5, "C": 5, "D": 4, "R": 3}
SHOT_TOTAL = 31
# Section 1: the wide baseline is 1120x740 even though SPEC section 1 puts the
# default window at 1100x720. Section 8 lists the physical size per scale.
SHOT_LOGICAL = {"A": (1120, 740), "B": (800, 600), "C": (1120, 740), "R": (1120, 740)}
SHOT_SCALE = {"125": 1.25, "150": 1.5}
# Section 3.1: an off-by-more-than-two-pixel element edge is a failure, so a shot
# pixel passes when a reference pixel sits within 2 px of it and the other way
# round; `-fuzz 2%` covers the per-channel antialiasing allowance.
SHOT_POSITION_SLACK = 2
SHOT_FUZZ = "2%"
# Section 2: a shot taken in the wrong state fails before any comparison, so every
# failure line repeats the conditions a reviewer has to rule out first.
SHOT_PRECONDITIONS = (
    "pointer outside the window, window focused, system animations off, "
    "one monitor at an unchanged scale"
)
# Section 3.4: a failure is reported by layer, never as bare pixel noise.
SHOT_LAYER_HINT = "section 3.4: start at {layer} and stop there"
# Section 5 (A09 / A10 / A11) and section 6 (B04): the 11-cell step area is
# E-level against `assets/build-steps-three-state.json`, because v14's 4x2 grid is
# the old Tauri 8-step draft. Full-frame AE would report that difference forever,
# so the rows needing a full-frame comparison take a mask that hides the step area;
# the rest of the frame stays P + T.
SHOT_STEP_AREA_ROWS = ("A09", "A10", "A11")
SHOT_MASK_DIR = Path("assets") / "baseline" / "masks"
# The E-level shape reference for the step area. It is a drawing, not a pixel
# baseline: never fed to the comparator, only checked for presence and size, so a
# reviewer reads it beside the captured shot.
SHOT_STEP_REFERENCE = Path("gpui") / "v15-build-steps.png"
# A09 / A10 / A11 / B04 quote the drawing as an E-level shape reference, never as a pixel
# baseline, so its export scale is free: only the card proportion (840x650) is fixed, keeping
# the grid readable at whatever scale design draws it in.
SHOT_STEP_SHAPE_RATIO = 840 / 650
SHOT_STEP_MIN_WIDTH = 480
SHOT_STEP_SHAPE = (
    "four marker shapes (todo = 1px HAIRLINE ring + index, running = spinner track LINE_SOFT "
    "arc in ACCENT, done = white fill with SUCCESS_BORDER edge + SUCCESS check, failed = "
    "ERROR_BG fill, ERROR_BORDER edge, ERROR cross), cell width 199, row gap 14, no right "
    "edge on a row's last cell, row 3 cell 4 left empty; the legend under the image is "
    "style only and never compared"
)


@dataclass
class Shot:
    """One row of the screenshot list and how far a machine can take it."""

    id: str
    name: str
    refs: list[str]
    comparable: bool
    reason: str
    body: str = ""
    layer: str = ""
    spec: str = ""
    kind: str = ""


def classify_shot(sid: str, refs: list[str], kind: str) -> tuple[bool, str]:
    """Whether this row can be compared pixel by pixel, and why not when it cannot.

    Only rows whose reference covers the exact state, language and size become
    full-frame comparisons; everything else is quoted in section 3.2 terms and
    needs a reviewer or a measurement source.
    """
    group = sid[0]
    if group == "R":
        return False, "section 9: archived for reference, not compared"
    if group == "D":
        return False, "section 8: no v14 reference; needs a measurement source for the 12 sizes"
    if kind == "spec":
        return False, "sections 5.2 / 5.4: SPEC self-proof, not a missing baseline"
    if kind == "skeleton":
        return False, "section 6: skeleton only against narrow-800; the seven numbers need a measurement source"
    if kind == "none":
        if group == "C":
            return False, "section 7: no v14 reference, judged at text level by section 3.2"
        return False, "section 5: the row names no reference, so nothing to compare against"
    if group == "C" and len(refs) > 1:
        return False, "section 7: title bar and plan rows only; the region coordinates are not in the list"
    return True, ""


def parse_shots(text: str) -> list[Shot]:
    """Every `| id | file | ... |` row, with the reference it is compared against.

    Two passes: rows may point at another row ("同 A05") instead of at a PNG, so
    the explicit references are collected before anything is classified.
    """
    rows: list[tuple[str, str, str]] = []
    for line in text.splitlines():
        match = SHOT_ROW.match(line.strip())
        if match:
            rows.append((match.group(1), match.group(2), match.group(3)))
    explicit = {sid: SHOT_REF.findall(body) for sid, _, body in rows}
    shots: list[Shot] = []
    for sid, name, body in rows:
        refs = explicit[sid]
        kind = "explicit"
        layer = re.search(r"\bL([1-8])\b", body)
        spec = re.search(r"§\s*(\d+(?:\.\d+)?)", body)
        if not refs:
            if "同上骨架" in body:
                kind = "skeleton"
                refs = explicit.get(f"{sid[0]}01", [])
            elif "自证" in body:
                # Sections 5.2 / 5.4: nothing to compare against by design.
                kind = "spec"
            else:
                other = re.search(r"\b([ABCDR]\d{2})\b", body)
                if other and explicit.get(other.group(1)):
                    kind = "cross"
                    refs = explicit[other.group(1)]
                else:
                    kind = "none"
        comparable, reason = classify_shot(sid, refs, kind)
        shots.append(
            Shot(
                sid,
                name,
                refs,
                comparable,
                reason,
                body,
                f"L{layer.group(1)}" if layer else "",
                f"§{spec.group(1)}" if spec else "",
                kind,
            )
        )
    return shots


def shot_inventory_problems(ctx: Ctx, shots: list[Shot]) -> list[str]:
    """Static defects: counts, naming, tier, and every reference file existing."""
    from collections import Counter

    problems: list[str] = []
    if len(shots) != SHOT_TOTAL:
        problems.append(f"{len(shots)} rows listed, section 4 says {SHOT_TOTAL}")
    for group, expected in sorted(SHOT_GROUP_SIZE.items()):
        actual = sum(1 for shot in shots if shot.id.startswith(group))
        if actual != expected:
            problems.append(f"group {group}: {actual} rows, section 4 says {expected}")
    for sid, count in sorted(Counter(shot.id for shot in shots).items()):
        if count > 1:
            problems.append(f"{sid}: listed {count} times")
    for shot in shots:
        group = shot.id[0]
        match = SHOT_NAME.match(shot.name)
        if not match:
            problems.append(f"{shot.id}: {shot.name} does not follow section 10 naming")
            continue
        tier, dpi = match.group("tier"), match.group("dpi")
        if group == "B" and tier != "narrow":
            problems.append(f"{shot.id}: {shot.name} is not a narrow shot")
        if group in ("A", "C") and tier != "wide":
            problems.append(f"{shot.id}: {shot.name} is not a wide shot")
        if group == "D" and not dpi:
            problems.append(f"{shot.id}: {shot.name} has no @125 / @150 scale tag")
        if group in ("A", "B", "C", "R") and dpi:
            problems.append(f"{shot.id}: {shot.name} carries a scale tag outside group D")
        for ref in shot.refs:
            if not (ctx.design / ref).is_file():
                problems.append(f"{shot.id}: reference {ref} is missing")
    # Section 8: the physical size is the logical size times the scale, 1 px slack.
    for shot in shots:
        if shot.id[0] != "D":
            continue
        dpi = re.search(r"@(125|150)", shot.name)
        scale = SHOT_SCALE[dpi.group(1)] if dpi else None
        pairs = [(int(w), int(h)) for w, h in re.findall(r"(\d+)×(\d+)", shot.body)]
        if scale is None or len(pairs) != 2:
            problems.append(f"{shot.id}: section 8 row must state a scale and both sizes")
            continue
        logical, physical = pairs
        if logical not in ((1120, 740), (800, 600)):
            problems.append(f"{shot.id}: logical size {logical[0]}x{logical[1]} is not a baseline viewport")
        expected = (round(logical[0] * scale), round(logical[1] * scale))
        if abs(physical[0] - expected[0]) > 1 or abs(physical[1] - expected[1]) > 1:
            problems.append(
                f"{shot.id}: physical {physical[0]}x{physical[1]} is not {logical[0]}x{logical[1]} "
                f"at {int(scale * 100)}% ({expected[0]}x{expected[1]})"
            )
    # Section 5: the step area's E-level shape reference must exist and keep the card shape.
    step_ref = ctx.design / SHOT_STEP_REFERENCE
    if not step_ref.is_file():
        problems.append(
            f"{SHOT_STEP_REFERENCE.as_posix()} is missing; A09 / A10 / A11 / B04 quote it "
            "as the shape reference for the step area"
        )
    else:
        size = png_size(step_ref)
        if not size:
            problems.append(f"{SHOT_STEP_REFERENCE.as_posix()}: not a readable PNG")
        else:
            width, height = size
            ratio = width / height if height else 0.0
            if width < SHOT_STEP_MIN_WIDTH:
                problems.append(
                    f"{SHOT_STEP_REFERENCE.as_posix()}: {width}x{height} is too small to read "
                    f"the grid; at least {SHOT_STEP_MIN_WIDTH}px wide"
                )
            elif abs(ratio - SHOT_STEP_SHAPE_RATIO) > SHOT_STEP_SHAPE_RATIO * 0.01:
                problems.append(
                    f"{SHOT_STEP_REFERENCE.as_posix()}: {width}x{height} is not the 840x650 "
                    f"card shape (ratio {ratio:.3f}, want {SHOT_STEP_SHAPE_RATIO:.3f})"
                )
    return problems


def is_imagemagick(tool: str) -> bool:
    """True only for ImageMagick: Windows ships an unrelated `compare.exe` and `convert.exe`."""
    code, output = run([tool, "-version"], Path.cwd(), 30)
    return code == 0 and "ImageMagick" in output


def find_comparator() -> tuple[list[str], list[str]] | None:
    """ImageMagick 7 (`magick compare`) or 6 (`compare` + `convert`), else None."""
    magick = shutil.which("magick")
    if magick and is_imagemagick(magick):
        return [magick, "compare"], [magick]
    compare = shutil.which("compare")
    convert = shutil.which("convert")
    if compare and convert and is_imagemagick(compare) and is_imagemagick(convert):
        return [compare], [convert]
    return None


def png_size(path: Path) -> tuple[int, int] | None:
    """Pixel dimensions from the IHDR chunk, without an image library."""
    try:
        with path.open("rb") as handle:
            head = handle.read(24)
    except OSError:
        return None
    if len(head) < 24 or head[:8] != b"\x89PNG\r\n\x1a\n":
        return None
    return int.from_bytes(head[16:20], "big"), int.from_bytes(head[20:24], "big")


def layer_of(shot: Shot) -> str:
    """Section 3.4: the layer to suspect, as the row states it or its group implies."""
    if shot.layer:
        return shot.layer
    # Groups without a layer column carry the answer in their failure meaning:
    # section 6 names `Breakpoint::for_width`, section 7 the locale family,
    # section 8 a px/physical mix, and an A-row without a hint starts at tokens.
    return {"A": "L2", "B": "L1", "C": "L3", "D": "L1"}.get(shot.id[0], "")


def expected_size(shot: Shot) -> tuple[int, int]:
    """Logical content size for the shot, per sections 1 and 8."""
    logical = SHOT_LOGICAL.get("B" if shot.id[0] == "B" else "C", (1120, 740))
    dpi = re.search(r"@(125|150)", shot.name)
    if shot.id[0] == "D" and dpi:
        scale = SHOT_SCALE[dpi.group(1)]
        return round(logical[0] * scale), round(logical[1] * scale)
    return logical


def apply_mask(
    ctx: Ctx, source: Path, mask: Path, target: Path, convert_cmd: list[str], workdir: Path
) -> str:
    """Write `source` with `mask` as its alpha channel; empty means it worked."""
    code, output = run(
        [*convert_cmd, str(source), str(mask), "-alpha", "off", "-compose", "CopyOpacity",
         "-composite", str(target)],
        workdir,
        ctx.timeout(120),
    )
    return "" if code == 0 else output.strip()[:160]


def compare_one(
    ctx: Ctx,
    shot: Shot,
    ref: Path,
    produced: Path,
    workdir: Path,
    compare_cmd: list[str],
    convert_cmd: list[str],
) -> str:
    """Return a one-line verdict for one shot; empty means the pair matched."""
    layer = layer_of(shot)
    size = png_size(produced)
    want = expected_size(shot)
    if size is None:
        return f"{shot.id}（{layer}）: not a readable PNG ({produced.name}); {SHOT_PRECONDITIONS}"
    if size != want:
        # Section 3.1: the breakpoint decides the frame, so a wrong size is a
        # skeleton failure and stops here instead of being read as pixel noise.
        return (
            f"{shot.id}（L1 骨架）: captured {size[0]}x{size[1]}, baseline needs "
            f"{want[0]}x{want[1]} (section 3.1: 1120x740 is Wide, 800x600 is Narrow); "
            f"check {SHOT_PRECONDITIONS}"
        )
    ref_dilated = workdir / f"{shot.id}-ref-dilated.png"
    shot_dilated = workdir / f"{shot.id}-shot-dilated.png"
    diff = produced.with_suffix(".diff.png")
    for source, target in ((ref, ref_dilated), (produced, shot_dilated)):
        code, output = run(
            [*convert_cmd, str(source), "-morphology", f"Dilate Disk:{SHOT_POSITION_SLACK}",
             str(target)],
            workdir,
            ctx.timeout(120),
        )
        if code != 0:
            return f"{shot.id}（{layer}）: dilation failed ({output.strip()[:160]})"
    counts: list[float] = []
    for first, second in ((ref_dilated, produced), (shot_dilated, ref)):
        code, output = run(
            [*compare_cmd, "-metric", "AE", "-fuzz", SHOT_FUZZ, str(first), str(second), "null:"],
            workdir,
            ctx.timeout(180),
        )
        if code is None or code < 0:
            return f"{shot.id}（{layer}）: comparator unavailable ({output.strip()[:160]})"
        number = re.search(r"([0-9]+(?:\.[0-9]+)?)", output)
        counts.append(float(number.group(1)) if number else float("nan"))
    run(
        [*compare_cmd, "-metric", "AE", "-fuzz", SHOT_FUZZ, str(ref), str(produced), str(diff)],
        workdir,
        ctx.timeout(180),
    )
    # Section 10: every shot keeps its diff image and one line of numbers.
    produced.with_suffix(".ae.txt").write_text(
        f"AE={counts[0]:.0f} ref_dilated={counts[1]:.0f} fuzz={SHOT_FUZZ} "
        f"slack={SHOT_POSITION_SLACK}px\n",
        encoding="utf-8",
    )
    if any(value != 0 for value in counts):
        return (
            f"{shot.id}（{layer}）vs {rel_design(ctx, ref)}: AE {counts[0]:.0f} / {counts[1]:.0f} "
            f"beyond {SHOT_POSITION_SLACK}px slack; diff {diff.name}; "
            f"{SHOT_LAYER_HINT.format(layer=layer)}; check {SHOT_PRECONDITIONS}"
        )
    return ""


def rel_design(ctx: Ctx, path: Path) -> str:
    try:
        return path.relative_to(ctx.design).as_posix()
    except ValueError:
        return path.as_posix()


def check_pixels(ctx: Ctx) -> Result:
    """2.3: the 31 shots of the screenshot list, compared where a reference exists."""
    result = Result("pixel baseline", "2.3")
    doc = ctx.design / SHOT_DOC
    if not doc.is_file():
        return result.skip(f"{doc} is missing; the screenshot list is the only source for the shots")
    shots = parse_shots(doc.read_text(encoding="utf-8", errors="replace"))
    if not shots:
        return result.fail(f"{doc}: no shot row found")
    problems = shot_inventory_problems(ctx, shots)
    if problems:
        return result.fail("screenshot list defects:\n" + "\n".join(problems[:25]))
    comparable = [shot for shot in shots if shot.comparable]
    spec_rows = [shot for shot in shots if shot.kind == "spec"]
    others = [shot for shot in shots if not shot.comparable and shot.kind != "spec"]
    for shot in spec_rows:
        # Sections 5.2 / 5.4: no v14 reference exists on purpose, so this is a
        # self-proof against SPEC, not a shot with a missing baseline.
        result.note(
            f"{shot.id}: SPEC self-proof against {shot.spec or 'SPEC'} ({layer_of(shot)}), "
            "shapes and colours by the entry, no v14 comparison"
        )
    for shot in others[:20]:
        result.note(f"{shot.id}: {shot.reason}")
    if len(others) > 20:
        result.note(f"... {len(others) - 20} more rows need a reviewer or a measurement source")
    # Section 5 / 6: the step area is E-level, so its four marker shapes and its
    # geometry are read against the v15 drawing, not against a v14 frame.
    for shot in shots:
        if shot.id in ("A09", "A10", "A11", "B04"):
            result.note(
                f"{shot.id}: step area is E-level, shapes and geometry against "
                f"{SHOT_STEP_REFERENCE.as_posix()}: {SHOT_STEP_SHAPE}"
            )
    # Section 5: A09 / A10 compare everything except the step area, so they need a
    # mask; without one they are unverified, not failed.
    unmasked = [
        shot
        for shot in comparable
        if shot.id in SHOT_STEP_AREA_ROWS
        and not (ctx.design / SHOT_MASK_DIR / f"{shot.id}.png").is_file()
    ]
    for shot in unmasked:
        result.note(
            f"{shot.id}: step area is E-level (section 5), so the comparison needs a mask at "
            f"{SHOT_MASK_DIR.as_posix()}/{shot.id}.png; without it this row stays unverified"
        )
    # Section 3.2: a line break only has to fall on the same phrase boundary, with
    # one CJK glyph of drift, because the bundled metrics differ from v14 by a glyph.
    result.note(
        "T-level (list section 3.2, SPEC section 9): line count, family, size and folded "
        "weight must match; the break must fall on the same phrase boundary, one CJK glyph "
        "of drift allowed; one glyph width within 1px, a whole line within 2%"
    )
    # Section 3.3 / SPEC section 3.3: the chapter number is a rule value, not ink to trace.
    result.note(
        "chapter number: rule value from SPEC section 3.3 (185px at 1120), rendered ink "
        "within 8px; never judged by its position in a v14 frame"
    )
    # Section 5.1 / 5.2: the empty drop card is 1px dashed ACCENT_SOFT_BORDER in both states;
    # hover changes the fill only, so a thicker border is a token mistake, not a hover state.
    result.note(
        "A01 / A02 empty drop card: border 1px dashed ACCENT_SOFT_BORDER (#c3cff5), 3 on / 1 off; "
        "A02 changes the fill to ACCENT_SOFT and leaves the border at 1px"
    )
    summary = (
        f"{len(shots)} shots: {len(comparable)} pixel, {len(spec_rows)} SPEC self-proof, "
        f"{len(others)} reviewer or measurement"
    )
    if not comparable:
        return result.skip(f"{summary}; nothing in the list is a full-frame comparison")

    harness = os.environ.get("BANAPE_PIXEL_HARNESS", "").strip()
    if not harness:
        return result.skip(
            f"{summary}; no BANAPE_PIXEL_HARNESS set and section 2 says a GPUI shot only "
            "comes from a real window (SetWindowPos plus a capture), there is no offscreen renderer"
        )
    comparator = find_comparator()
    if comparator is None:
        return result.skip(
            f"{summary}; section 3.1 requires an existing comparator and neither "
            "`magick compare` nor `compare`/`convert` is on PATH"
        )
    compare_cmd, convert_cmd = comparator

    workdir = ctx.target_dir.parent / "banape-shots"
    workdir.mkdir(parents=True, exist_ok=True)
    failures: list[str] = []
    pending: list[str] = []
    produced_count = 0
    for shot in comparable:
        mask: Path | None = None
        if shot.id in SHOT_STEP_AREA_ROWS:
            mask = ctx.design / SHOT_MASK_DIR / f"{shot.id}.png"
            if not mask.is_file():
                pending.append(shot.id)
                continue
        size = SHOT_LOGICAL["B"] if shot.id[0] == "B" else SHOT_LOGICAL["C"]
        out = (
            ctx.design
            / "assets"
            / "baseline"
            / shot.id[0].lower()
            / shot.name
        )
        out.parent.mkdir(parents=True, exist_ok=True)
        code, output = run(
            [*shlex.split(harness), shot.id, f"{size[0]}x{size[1]}", str(out)],
            ctx.repo,
            ctx.timeout(1800),
            cargo_env(ctx),
        )
        if code is None:
            return result.skip(f"harness missing: {output.strip()[:200]}")
        if code != 0 or not out.is_file():
            failures.append(f"{shot.id}: harness produced no shot ({output.strip()[:160]})")
            continue
        produced_count += 1
        ref = ctx.design / shot.refs[0]
        if mask is not None:
            masked_ref = workdir / f"{shot.id}-ref-masked.png"
            masked_shot = workdir / f"{shot.id}-shot-masked.png"
            problem = ""
            for source, target in ((ref, masked_ref), (out, masked_shot)):
                problem = apply_mask(ctx, source, mask, target, convert_cmd, workdir)
                if problem:
                    break
            if problem:
                failures.append(f"{shot.id}: masking failed ({problem})")
                continue
            ref, out = masked_ref, masked_shot
        verdict = compare_one(ctx, shot, ref, out, workdir, compare_cmd, convert_cmd)
        if verdict:
            failures.append(verdict)
    result.note(f"{summary}; {produced_count} shots captured into assets/baseline")
    if failures:
        return result.fail("pixel diff:\n" + "\n".join(failures[:25]))
    if pending:
        return result.skip(
            f"{len(pending)} of {len(comparable)} comparisons wait on a step-area mask (section 5)"
        )
    return result


def check_manual(ctx: Ctx) -> Result:
    """2.3: list what a person must witness; the sign-off is the proof."""
    result = Result("manual acceptance", "2.3")
    result.note(f"{len(MANUAL_ITEMS)} items need a person at a real window: {SIGNOFF_FILE}")
    for item, text in MANUAL_ITEMS:
        result.note(f"{item}: {text}")
    return result.skip("no machine can witness these; the sign-off in docs/acceptance.md is the proof")


def signoff_section(text: str, version: str) -> list[str] | None:
    """Lines under `## <version>`, or None when the release has no section."""
    rows = text.splitlines()
    start = None
    for index, line in enumerate(rows):
        if line.strip().startswith("## ") and line.strip()[3:].strip() == version:
            start = index + 1
            break
    if start is None:
        return None
    body: list[str] = []
    for line in rows[start:]:
        if line.strip().startswith("## "):
            break
        body.append(line)
    return body


def check_acceptance(ctx: Ctx) -> Result:
    """2.3: a person signs each manual item; absence is not a pass."""
    result = Result("manual acceptance signed", "2.3")
    path = ctx.repo / SIGNOFF_FILE
    if not path.is_file():
        return result.fail(f"{SIGNOFF_FILE} is missing; no manual item has a sign-off")
    if not ctx.version:
        return result.skip("no version to sign off (Cargo.toml has no version)")
    body = signoff_section(path.read_text(encoding="utf-8", errors="replace"), ctx.version)
    if body is None:
        return result.fail(f"{SIGNOFF_FILE} has no `## {ctx.version}` section")
    seen: dict[str, bool] = {}
    for line in body:
        match = SIGNOFF_LINE_RE.match(line)
        if match:
            seen[match.group("id")] = match.group("mark").lower() == "x"
    missing = [item for item, _ in MANUAL_ITEMS if not seen.get(item)]
    if missing:
        return result.fail(f"{ctx.version}: unchecked manual items: " + ", ".join(missing))
    result.note(f"{ctx.version}: {len(MANUAL_ITEMS)} manual items signed in {SIGNOFF_FILE}")
    return result


# ---------------------------------------------------------------------------
# pre-release: install media
# ---------------------------------------------------------------------------

# A real build starts from Windows install media. The gate never downloads it and
# never mounts an ISO (mounting an image needs elevation, and a gate that asks for
# a password is not a gate), so the media is named by environment variable and its
# absence is a SKIP with a reason, never a pass.
FIXTURE_ENV = "BANAPE_TEST_ISO"
FIXTURE_SHA_ENV = "BANAPE_TEST_BOOT_WIM_SHA256"


def wim_header(path: Path) -> dict[str, int] | None:
    """Read the fixed 208-byte WIM header with no external tool and no elevation."""
    with path.open("rb") as handle:
        head = handle.read(208)
    if len(head) < 208 or head[:8] != b"MSWIM\x00\x00\x00":
        return None
    return {
        "version": struct.unpack("<I", head[12:16])[0],
        "part": struct.unpack("<H", head[40:42])[0],
        "parts": struct.unpack("<H", head[42:44])[0],
        "images": struct.unpack("<I", head[44:48])[0],
    }


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest().upper()


def check_fixture(ctx: Ctx) -> Result:
    """2.3: the install media a real build needs, verified without mounting it."""
    result = Result("test media", "2.3")
    raw = os.environ.get(FIXTURE_ENV, "").strip()
    if not raw:
        return result.skip(
            f"{FIXTURE_ENV} is not set, so no real build runs in this job; "
            "name the extracted media folder to turn this into a check"
        )
    source = Path(raw)
    if not source.exists():
        return result.fail(f"{FIXTURE_ENV}={raw} does not exist")
    if source.suffix.lower() == ".iso":
        return result.skip(
            f"{raw} is an ISO; mounting an image needs elevation, so point {FIXTURE_ENV} "
            "at the extracted media folder instead"
        )
    boot_wim = source / "sources" / "boot.wim" if source.is_dir() else source
    if not boot_wim.is_file():
        return result.fail(f"{boot_wim} is missing; install media carries sources\\boot.wim")
    header = wim_header(boot_wim)
    if header is None:
        return result.fail(f"{boot_wim} carries no MSWIM header")
    if header["images"] < 1:
        return result.fail(f"{boot_wim} declares no image")
    digest = sha256_file(boot_wim)
    expected = os.environ.get(FIXTURE_SHA_ENV, "").strip().upper()
    if expected and digest != expected:
        return result.fail(f"boot.wim sha256 {digest} differs from {FIXTURE_SHA_ENV}={expected}")
    result.note(
        f"{boot_wim} | {boot_wim.stat().st_size:,} bytes | wim version {header['version']:#x} "
        f"| part {header['part']}/{header['parts']} | images {header['images']} | sha256 {digest}"
    )
    if header["images"] == 1:
        result.note(
            "single image: retail install media carries two (Windows PE and Windows Setup), "
            "so this file has already been processed and cannot stand in for retail media"
        )
    return result


DECISION_SKILL = Path(".agents") / "skills" / "banape-decisions" / "SKILL.md"
DECISION_LESSONS = Path(".agents") / "skills" / "banape-decisions" / "lessons.md"
DECISION_LEDGER = Path("decisions.md")
DECISION_SECTIONS = ("## Ledger", "## Lesson after it lands")
LESSON_START = re.compile(r"^-\s*(\d{4}-\d{2}-\d{2})\s*·\s*([^·]{1,40}?)\s*·\s*(\S.{10,})$")
# A heading that owns decisions or lessons; a table under it means a second ledger grew back.
DECISION_HEADING = re.compile(r"(?i)\b(decid|decision|lessons?|ledger)")
LEDGER_ENTRY = re.compile(r"^##\s+(\d+)\.")
# A renumbered entry keeps its old number in one shape only: `〔原编号 27…〕`.
RENUMBERED_MARK = re.compile(r"〔原编号\s*\d+")
# The reverse assertion (a lesson must name an entry that exists) was the only half the guard
# ever checked, so decisions could pile up with no lesson at all and the gate stayed green.
# Entry 152 ruled the forward half in, with the cutline at the ruling itself: entries written
# from then on leave a lesson, or say in their own body why there is none. Back-filling what
# came before would be archaeology — a lesson written hours later from memory records what
# happened, not the rule the next agent needs.
LEDGER_LESSON_CUTLINE = 152
# The escape hatch is a line in the entry, not a second file: `Lessons: none · <reason>`.
LESSONS_NONE = re.compile(r"^Lessons:\s*none\s*·\s*\S")
# The count of entries with no lesson row may only fall. Re-measured when this landed; the
# number is lowered by hand when entries are back-filled, never raised by a new entry.
ORPHAN_BASELINE = 111


def check_decision_ledger(ctx: Ctx) -> Result:
    """2.1: the decision skill, its lesson ledger and the decision ledger are all present."""
    result = Result("decision ledger", "2.1")
    skill = ctx.repo / DECISION_SKILL
    if not skill.is_file():
        return result.fail(
            f"{DECISION_SKILL.as_posix()} is missing; the decision procedure has to live in the "
            "repository, not in a prompt"
        )
    text = skill.read_text(encoding="utf-8", errors="replace")
    absent = [heading for heading in DECISION_SECTIONS if heading not in text]
    if absent:
        return result.fail(
            f"{DECISION_SKILL.as_posix()} lost " + ", ".join(f"`{heading}`" for heading in absent)
            + "; a decision and its lesson would have nowhere to land"
        )
    lessons = ctx.repo / DECISION_LESSONS
    if not lessons.is_file():
        return result.fail(
            f"{DECISION_LESSONS.as_posix()} is missing, so no lesson is recorded after a decision"
            " lands"
        )
    rows: list[str] = []
    malformed: list[str] = []
    for line in lessons.read_text(encoding="utf-8", errors="replace").splitlines():
        stripped = line.strip()
        if not stripped.startswith("- "):
            continue
        # Four segments, all required: date, entry, what happened, and the rule now in force.
        # Accepting "an arrow or three separators" let a row name a decision without ever
        # stating the rule that was supposed to change.
        head, arrow, rule = stripped[2:].partition("→")
        fields = [field.strip() for field in head.split("·")]
        if (
            LESSON_START.match(stripped)
            and arrow
            and rule.strip()
            and len([field for field in fields if field]) >= 3
        ):
            rows.append(stripped)
        else:
            malformed.append(stripped[:110])
    if malformed:
        return result.fail(
            "lesson lines must read `- date · entry · what happened → rule now in force`:\n"
            + "\n".join(malformed[:10])
        )
    if not rows:
        return result.fail(
            "no dated lesson recorded. Every decision that lands leaves one line here; that line is "
            "the only thing the next agent can learn from"
        )
    seen: dict[str, str] = {}
    for row in rows:
        key = re.sub(r"\s+", "", row)
        if key in seen:
            return result.fail(
                f"the same lesson is written twice in {DECISION_LESSONS.as_posix()}:\n{seen[key]}\n"
                f"{row[:110]}"
            )
        seen[key] = row
    # One home for lessons: a row of this shape in any other skill is the second ledger that
    # M13 and M25 were about. A skill that wants a rule keeps the rule; the row stays here.
    strays: list[str] = []
    for path in sorted((ctx.repo / ".agents" / "skills").glob("*/SKILL.md")):
        if path == skill:
            continue
        for number, line in enumerate(
            path.read_text(encoding="utf-8", errors="replace").splitlines(), start=1
        ):
            if LESSON_START.match(line.strip()) and ("→" in line or line.count("·") >= 3):
                strays.append(f"{rel(ctx, path)}:{number}")
    if strays:
        return result.fail(
            f"lesson rows belong only in {DECISION_LESSONS.as_posix()}; found rows elsewhere:\n"
            + "\n".join(strays[:10])
        )
    # Reverse assertion: the design skill keeps the design rules and one pointer, never a second
    # table of decisions or lessons. Without this, deleting the pointer section silently brings
    # the copy back and nothing notices.
    design_skill = ctx.repo / ".agents" / "skills" / "design-principles" / "SKILL.md"
    if design_skill.is_file():
        heading = ""
        for number, line in enumerate(
            design_skill.read_text(encoding="utf-8", errors="replace").splitlines(), start=1
        ):
            if line.startswith("#"):
                heading = line.strip()
                continue
            if DECISION_HEADING.search(heading) and line.strip().startswith("|"):
                return result.fail(
                    f"{rel(ctx, design_skill)}:{number} is a table row under `{heading}`; decisions "
                    f"and lessons live in {DECISION_SKILL.as_posix()} and "
                    f"{DECISION_LESSONS.as_posix()}, and a second table is how the copies started"
                )
    ledger = ctx.design / DECISION_LEDGER
    if not ledger.is_file():
        return result.fail(
            f"{ledger.as_posix()} is missing; {DECISION_SKILL.as_posix()} names it as the one ledger"
            " for decisions"
        )
    # One number, one entry: the same number twice makes every "entry N" reference ambiguous.
    ledger_lines = ledger.read_text(encoding="utf-8", errors="replace").splitlines()
    numbers: dict[int, int] = {}
    bodies: dict[int, list[str]] = {}
    current = 0
    for number, line in enumerate(ledger_lines, start=1):
        match = LEDGER_ENTRY.match(line)
        if match:
            index = int(match.group(1))
            if index in numbers:
                return result.fail(
                    f"{ledger.name} has entry {index} twice (lines {numbers[index]} and {number}); "
                    "every reference to that number is ambiguous until one of them is renumbered"
                )
            numbers[index] = number
            bodies[index] = []
            current = index
            continue
        if current:
            bodies[current].append(line)
    # A number that changed has to say so, in one shape, in the heading. Numbers are stable
    # identifiers here and never get reordered, so the only trace of a change is the old number
    # kept in the title. Prose inside an entry may quote the shape, so only headings are judged.
    renumbered = 0
    for number, line in enumerate(ledger_lines, start=1):
        if not LEDGER_ENTRY.match(line):
            continue
        if "原编号" in line:
            if not RENUMBERED_MARK.search(line):
                return result.fail(
                    f"{ledger.name}:{number} mentions the old number without the shape "
                    "`〔原编号 N…〕`, so a reader cannot tell which number it used to be:\n"
                    f"{line.strip()[:110]}"
                )
            renumbered += 1
    # A lesson is bound to an entry, so the entry has to exist. A row naming a number the ledger
    # does not have is uncitable, and after a renumbering pass it is silently pointing nowhere.
    unbound: list[str] = []
    unnumbered = 0
    bound: set[int] = set()
    for row in rows:
        head = row[2:].partition("→")[0]
        fields = [field.strip() for field in head.split("·")]
        reference = fields[1] if len(fields) > 1 else ""
        if reference == "无":
            unnumbered += 1
            continue
        match = re.search(r"(\d+)", reference)
        if not match or int(match.group(1)) not in numbers:
            unbound.append(row[:110])
        else:
            bound.add(int(match.group(1)))
    if unbound:
        return result.fail(
            "these lessons name an entry that `decisions.md` does not have, so nobody can look the "
            "decision up:\n" + "\n".join(unbound[:10])
        )
    # Forward assertion: an entry written after the cutline leaves a lesson, or states in its own
    # body that it deliberately leaves none. Without this half, decisions pile up and the only
    # thing checked is that the few lessons that exist point somewhere real.
    gated: list[str] = []
    for index in sorted(numbers):
        if index <= LEDGER_LESSON_CUTLINE or index in bound:
            continue
        if any(LESSONS_NONE.match(line.strip()) for line in bodies.get(index, [])):
            continue
        heading = ledger_lines[numbers[index] - 1].strip()
        gated.append(f"entry {index}: {heading[:90]}")
    if gated:
        return result.fail(
            f"entries after {LEDGER_LESSON_CUTLINE} must leave a lesson, and these have no lesson "
            f"row and no `Lessons: none · <reason>` line in the entry itself:\n"
            + "\n".join(gated[:10])
        )
    # An entry that says in its own body that it leaves no lesson is compliant, so it is not
    # drift: counting it as an orphan would make the ratchet climb every time someone used the
    # exit the ruling put there, which is the opposite of a ratchet.
    declared_none = {
        index
        for index in numbers
        if any(LESSONS_NONE.match(line.strip()) for line in bodies.get(index, []))
    }
    # The ratchet: entries with neither a lesson row nor a `Lessons: none` line may only fall, so
    # nobody is asked to invent 100 lessons tonight while a new entry cannot make the number worse.
    orphans = sorted(index for index in numbers if index not in bound and index not in declared_none)
    if len(orphans) > ORPHAN_BASELINE:
        return result.fail(
            f"{ledger.name} has {len(orphans)} entries with no lesson row and no `Lessons: none` "
            f"line, above the ratchet of {ORPHAN_BASELINE}. A new entry leaves a lesson or says why "
            "it leaves none; back-filling may only lower this number:\n"
            + ", ".join(str(index) for index in orphans[:20])
        )
    agents = ctx.repo / "AGENTS.md"
    if not agents.is_file() or "banape-decisions" not in agents.read_text(
        encoding="utf-8", errors="replace"
    ):
        return result.fail(
            "AGENTS.md does not name `.agents/skills/banape-decisions`, so a new agent would never "
            "read the decision procedure"
        )
    # The guard proves itself: a check that never fails has the same value as no check, so its
    # own cases run here. Each case breaks one rule in a throwaway tree.
    failure = run_selftest(ctx, result, "test_decision_ledger.py")
    if failure is not None:
        return failure
    note = (
        f"{len(rows)} dated lessons in {DECISION_LESSONS.as_posix()} "
        f"({unnumbered} marked 无, the rest bound to an entry that exists); "
        f"{ledger.name}: {len(numbers)} entries, numbers unique"
        + (f", {renumbered} carrying 〔原编号 N〕" if renumbered else "")
        + f"; {len(orphans)} without a lesson row (ratchet {ORPHAN_BASELINE}, lower it by hand)"
        + (f"; {len(declared_none)} declaring `Lessons: none`" if declared_none else "")
        + f"; entries after {LEDGER_LESSON_CUTLINE} need a lesson or `Lessons: none`"
        + "; the design skill carries no decision table"
        + ("; the guard's own cases all fire" if (ctx.repo / "scripts" / "test_decision_ledger.py").is_file() else "")
    )
    result.note(note)
    return result



# The design-side rendering scripts carry their own copy today, which is how `选择文件夹...`
# (three dots) in a template and `选择文件夹…` (ellipsis) in the shipped values became two separate
# facts: change the copy and the picture never follows, and no guard sees the gap because the
# picture never reads i18n. A script that draws text reads `gpui/assets/i18n/*.json` instead.
COPY_SCRIPT_SUFFIXES = (".py", ".svg", ".html", ".j2", ".tmpl")
COPY_SKIP_DIRS = {"assets", "out", "__pycache__", "node_modules", ".git"}
# A run of two or more CJK/Kana/Hangul/Cyrillic characters counts as spelled copy. A single
# character such as `是` is deliberately exempt: one isolated glyph has no multi-character
# label shape and is indistinguishable from a lone value or symbol, so flagging it would turn
# every one-glyph fixture into a failure. The `{2,}` threshold trades that narrow blind spot
# for no single-glyph false positives; do not tighten it without adding a whitelist decision.
COPY_TEXT_RUN_RE = re.compile(r"[\u4e00-\u9fff\u3040-\u30ff\uac00-\ud7af\u0400-\u04ff]{2,}")
# Each exemption is (pattern, reason). The reason sits in the code so the next reader learns why
# the match is legal; an exemption nobody can explain is how the `...` / `…` drift got in. Font
# family names and locale tags are naming tokens, not copy, and they carry no CJK to begin with.
COPY_WHITELIST: tuple[tuple[re.Pattern[str], str], ...] = tuple(
    (re.compile(pattern), reason)
    for pattern, reason in (
        (r"Noto (?:Sans|Serif) (?:SC|KR|JP|TC)", "font family name, not copy"),
        (r"^(?:zh-CN|zh|ja|ko|ru)(?:-|$)", "locale tag, not copy"),
    )
)
# The copy guard's ratchet (TEMPLATE_COPY_CAP, TEMPLATE_COPY_SLACK) was deleted on 2027-01-01,
# the day the design shell cleared its last three spelled runs to zero: the migration is done,
# the only remaining path is reading from i18n. Any spelled run fails now; the check itself never
# goes away, because a shell that spells copy again must turn red. docs/gate-baseline.md records
# the date and the reason.


def _docstring_spans(text: str) -> list[tuple[int, int]]:
    """Character offsets of every bare string expression (module and class/function docstrings)."""
    try:
        tree = ast.parse(text)
    except SyntaxError:
        return []
    lines = text.splitlines(keepends=True)
    starts = [0]
    for line in lines:
        starts.append(starts[-1] + len(line))

    def char_offset(lineno: int, byte_col: int) -> int:
        # AST columns count UTF-8 bytes, not characters.
        line = lines[lineno - 1]
        return starts[lineno - 1] + len(line.encode("utf-8")[:byte_col].decode("utf-8"))

    spans: list[tuple[int, int]] = []
    for node in ast.walk(tree):
        if (
            isinstance(node, ast.Expr)
            and isinstance(node.value, ast.Constant)
            and isinstance(node.value.value, str)
        ):
            spans.append(
                (
                    char_offset(node.lineno, node.col_offset),
                    char_offset(node.end_lineno, node.end_col_offset),
                )
            )
    return spans


def strip_python_comments(text: str) -> str:
    """Blank out `#` comments and docstrings, keeping line numbers and real string literals.

    A docstring explains the code to a reader and is never shown on screen, so it counts as a
    comment; it is blanked in place so line numbers survive. A string literal survives, because
    copy inside a literal is exactly what this guard hunts.
    """
    spans = _docstring_spans(text)
    if spans:
        chars = list(text)
        for start, end in spans:
            for k in range(start, end):
                if chars[k] != "\n":
                    chars[k] = " "
        text = "".join(chars)
    out: list[str] = []
    i, n = 0, len(text)
    quote = ""
    while i < n:
        if quote:
            if text.startswith(quote, i):
                out.append(text[i : i + len(quote)])
                i += len(quote)
                quote = ""
                continue
            ch = text[i]
            if ch == "\\" and i + 1 < n:
                out.append(text[i : i + 2])
                i += 2
                continue
            out.append(ch)
            i += 1
            continue
        ch = text[i]
        if ch in "'\"":
            quote = ch * 3 if text.startswith(ch * 3, i) else ch
            out.append(text[i : i + len(quote)])
            i += len(quote)
            continue
        if ch == "#":
            while i < n and text[i] != "\n":
                out.append(" ")
                i += 1
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def strip_html_comments(text: str) -> str:
    """Blank out `<!-- ... -->` comments in HTML/SVG/template files, keeping line numbers."""
    out = list(text)
    i, n = 0, len(text)
    while i < n:
        start = text.find("<!--", i)
        if start == -1:
            break
        end = text.find("-->", start + 4)
        stop = n if end == -1 else end + 3
        for k in range(start, stop):
            if out[k] != "\n":
                out[k] = " "
        i = stop
    return "".join(out)


def check_copy(ctx: Ctx) -> Result:
    """2.1: design scripts and templates read copy from i18n, they never spell it themselves."""
    result = Result("copy guard", "2.1")
    gpui = ctx.design / "gpui"
    if not gpui.is_dir():
        return result.skip(
            f"{rel_design(ctx, gpui)} is not on this machine, so the rendering scripts cannot be read"
        )
    files = sorted(
        path
        for path in gpui.rglob("*")
        if path.is_file()
        and path.suffix in COPY_SCRIPT_SUFFIXES
        and not COPY_SKIP_DIRS.intersection(path.parts)
    )
    if not files:
        return result.skip(
            f"no rendering script or template under {rel_design(ctx, gpui)} "
            f"({', '.join(COPY_SCRIPT_SUFFIXES)}), so there is nothing to read"
        )
    spelled: list[str] = []
    hits = 0
    for path in files:
        raw = path.read_text(encoding="utf-8", errors="replace")
        code = strip_python_comments(raw) if path.suffix == ".py" else strip_html_comments(raw)
        for number, line in enumerate(code.splitlines(), start=1):
            runs = [
                match.group(0)
                for match in COPY_TEXT_RUN_RE.finditer(line)
                if not any(pattern.search(match.group(0)) for pattern, _reason in COPY_WHITELIST)
            ]
            if not runs:
                continue
            hits += len(runs)
            spelled.append(f"{rel_design(ctx, path)}:{number}: {runs[0]} · {line.strip()[:60]}")
    if hits != 0:
        return result.fail(
            f"the design scripts spell copy themselves ({hits} run(s) on {len(spelled)} line(s)). "
            "The picture then stops following the copy, because it never reads i18n; today that shows as "
            "`...` in a template against `…` in the values. Read `gpui/assets/i18n/*.json` instead:\n"
            + "\n".join(spelled[:12])
        )
    failure = run_selftest(ctx, result, "test_copy_guard.py")
    if failure is not None:
        return failure
    result.note(
        f"{len(files)} script(s)/template(s) under {rel_design(ctx, gpui)} spell no copy; "
        "every value comes from `gpui/assets/i18n`; the guard's own cases all fire"
    )
    return result


def check_title_probe(ctx: Ctx) -> Result:
    """2.1: the title probe's own cases fire without Chrome, a template or a network."""
    result = Result("title probe", "2.1")
    started = time.monotonic()
    failure = run_selftest(ctx, result, "test_title_probe.py")
    elapsed = time.monotonic() - started
    if failure is not None:
        return failure
    result.note(
        f"`scripts/test_title_probe.py`: 22 probe cases over H1-H8, the parse cap and the 1>2>0 exit "
        f"order ran in {elapsed:.1f}s; no Chrome, no template, no network"
    )
    return result


# ---------------------------------------------------------------------------
# Tiers: cumulative, exactly as the baseline lists them
# ---------------------------------------------------------------------------
PRE_COMMIT = (
    check_toolchain,
    check_fmt,
    check_check,
    check_deps,
    check_tokens,
    check_build_stamp,
    check_i18n,
    check_assets,
    check_shadow,
    check_drop_surface,
    check_symbols,
    check_copy,
    check_docs,
    check_decision_ledger,
    check_target_dir,
    check_lock_tracked,
    check_title_probe,
)

PRE_PUSH = PRE_COMMIT + (
    check_build,
    check_clippy,
    check_test,
    check_fonts,
    check_font_subset,
    check_type_scale,
    check_glyphs,
    check_gpui_pin,
    check_title_computed,
)

PRE_RELEASE = PRE_PUSH + (
    check_release_build,
    check_release_test,
    check_fixture,
    check_pixels,
    check_manual,
    check_acceptance,
)

TIERS = {"pre-commit": PRE_COMMIT, "pre-push": PRE_PUSH, "pre-release": PRE_RELEASE}


def package_version(crate: Path) -> str:
    """Version of the shipped package: the root manifest, else its first member's manifest.

    The root is a virtual manifest with no `[package]`, so reading only the root would answer
    '' and the release tier would skip its sign-off check.
    """
    manifests = [crate / "Cargo.toml"]
    root = manifests[0]
    if root.is_file():
        text = root.read_text(encoding="utf-8", errors="replace")
        match = WORKSPACE_MEMBERS.search(text)
        if match:
            for entry in match.group(1).split(","):
                name = entry.strip().strip('"').strip()
                if name:
                    manifests.append(crate / name / "Cargo.toml")
    for manifest in manifests:
        if not manifest.is_file():
            continue
        text = manifest.read_text(encoding="utf-8", errors="replace")
        if "[package]" not in text:
            continue
        match = re.search(r'^version\s*=\s*"([^"]+)"', text, re.M)
        if match:
            return match.group(1)
    return ""


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="BanaPE GPUI gate: pre-commit, pre-push, pre-release.",
        epilog="Exit codes: 0 pass, 1 fail, 2 pass with SKIP.",
    )
    parser.add_argument("--level", required=True, choices=LEVELS, help="which tier to run")
    parser.add_argument("--repo", type=Path, default=None, help="repository root (default: parent of scripts/)")
    parser.add_argument("--engine", type=Path, default=None, help="banape-core root (default: <repo>/core)")
    parser.add_argument("--design", type=Path, default=None, help="design sources (default: <repo>/design)")
    parser.add_argument(
        "--target-dir",
        type=Path,
        default=None,
        help="CARGO_TARGET_DIR (default: BANAPE_CARGO_TARGET_DIR or the crate's own target/)",
    )
    parser.add_argument("--timeout-scale", type=float, default=1.0, help="multiply every timeout")
    parser.add_argument(
        "--fail-on-skip",
        action="store_true",
        help="treat every SKIP as a failure; CI uses this so a skip can never be green",
    )
    parser.add_argument("--version", default="", help="version to look up in docs/acceptance.md")
    parser.add_argument("--json-out", type=Path, default=None, help="write machine readable results here")
    parser.add_argument("--only", action="append", default=None, help="run only these checks (repeatable)")
    args = parser.parse_args(argv)

    repo = (args.repo or Path(__file__).resolve().parent.parent).resolve()
    crate = repo
    engine = (args.engine or (repo / "core")).resolve()
    design = (args.design or (repo / "design")).resolve()
    target_dir = args.target_dir or Path(
        os.environ.get("BANAPE_CARGO_TARGET_DIR", r"A:\tmp\banape-gpui-target")
    )
    baseline = repo / "docs" / "gate-baseline.md"
    baseline_text = baseline.read_text(encoding="utf-8", errors="replace") if baseline.is_file() else ""
    if not baseline_text:
        print(f"warning: {baseline} is missing, the pinned toolchain is unchecked", file=sys.stderr)

    ctx = Ctx(
        repo=repo,
        crate=crate,
        engine=engine,
        design=design,
        baseline_text=baseline_text,
        target_dir=target_dir.resolve(),
        timeout_scale=args.timeout_scale,
        version=args.version or package_version(crate),
    )

    checks = TIERS[args.level]
    if args.only:
        # Comma separated and repeatable both work. A misspelt name is a failure,
        # never an empty run that exits 0: that would let a typo look like a pass.
        raw = {part.strip() for value in args.only for part in value.split(",") if part.strip()}
        wanted = {name[6:] if name.startswith("check_") else name for name in raw}
        known = {check.__name__[6:] for check in checks}
        unknown = wanted - known
        if unknown:
            print("unknown --only name(s): " + ", ".join(sorted(unknown)), file=sys.stderr)
            print(f"known at --level {args.level}: " + ", ".join(sorted(known)), file=sys.stderr)
            return 1
        checks = tuple(check for check in checks if check.__name__[6:] in wanted)

    print(f"gate level: {args.level}   repo: {repo}")
    print(f"crate: {crate}")
    print(f"CARGO_TARGET_DIR: {ctx.target_dir}")
    print(f"version: {ctx.version}")
    print("")

    results: list[Result] = []
    for check in checks:
        result = check(ctx)
        results.append(result)
        print(f"[{result.status:4}] {result.name}  ({result.baseline})")
        for line in result.detail:
            for row in line.splitlines():
                print(f"        {row}")
    print("")

    failed = [r for r in results if r.status == FAIL]
    skipped = [r for r in results if r.status == SKIP]
    passed = [r for r in results if r.status == PASS]
    print(f"summary: {len(passed)} passed, {len(failed)} failed, {len(skipped)} skipped")
    if failed:
        print("failed: " + ", ".join(r.name for r in failed))
    if skipped:
        print("skipped (not a pass): " + ", ".join(r.name for r in skipped))

    if args.json_out:
        payload = {
            "level": args.level,
            "repo": str(repo),
            "crate": str(crate),
            "target_dir": str(ctx.target_dir),
            "version": ctx.version,
            "results": [
                {"name": r.name, "baseline": r.baseline, "status": r.status, "detail": r.detail}
                for r in results
            ],
        }
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
        print(f"json: {args.json_out}")

    if failed:
        return 1
    if skipped:
        if args.fail_on_skip:
            print("SKIP is not a pass (--fail-on-skip): " + ", ".join(r.name for r in skipped))
            return 1
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
