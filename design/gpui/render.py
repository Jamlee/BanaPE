"""Render the shipped design frames from the shells in `templates/`.

A shell carries `@@<key>@@` where a value belongs. Copy comes from `assets/i18n/<locale>.json`
(dot path, array items use `[i]`); things that have no translations are data and come from their
own fixtures: `assets/engine-log.json` (`engineLog.<id>`), `assets/languages.json`
(`language.autonym`), `assets/build-steps-source.json` (`buildStep.<i>.<state>`) and
`assets/components.json` (`components.<id>.feature.<n>`). `templates/manifest.json` says which
shell, locale and viewport produce each frame, so a frame can be rebuilt from the repo alone.

Two things the placeholder scanning must keep doing: match non-greedily (a greedy run swallows
the next `@@` and turns two placeholders into one long string), and never let a path-like value
eat the placeholder that follows it — `输出到 E:\\sources\\BanaPE_Out` once lost `@@wizard.x@@` to
the `{path}` hole that way, and the only thing that caught it was comparing the refilled line
with the original word for word.

    python gpui/render.py --check            # verify manifest hashes, render all, compare with gpui/v15-*.png
    python gpui/render.py --only v15-c03-plans-ja.png --out A:\\tmp\\out

Exit codes, the same three the app gate uses (`scripts/gate.py`) — one project, one set of numbers:
`0` every check ran and passed and every frame matches; `1` anything that must not pass: a frame
differs from the shipped PNG, the renderer produced no PNG, an input or a ledger is wrong, or the run
was told to fail on a skip; `2` a check could not run at all (SKIP is not a pass, so it never returns 0).
Which kind of failure it was is read from the printed line, not from the code. `1` wins over `2`: a run
that both skipped a check and produced a red frame returns 1, and the skipped names still print.
`--computed` follows the same three numbers: its geometry and H1-H8 assertions return 2 when one of
them could not run at all (`not measurable`, an undecodable probe field), 1 when one fired, and 0 only
when every assertion actually ran and passed. A title whose drawing the code cannot see is not a pass.
The check functions do not share a return convention — `token_drift`, `detail_title_drift` and
`manifest_shape` return a list of problems, `font_drift` returns `None` or a 3-tuple,
`input_drift` returns `(digest_bad 5-tuple | None, cross list)`, `manifest_drift` returns a list of
tuples — so read them per function rather than assuming an empty result means "all good".
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from urllib.parse import unquote

from PIL import Image, ImageChops

HERE = os.path.dirname(os.path.abspath(__file__))
TPL = os.path.join(HERE, "templates")
I18N = os.path.join(HERE, "assets", "i18n")
FONT_DIR = os.path.join(HERE, "assets", "fonts")
FONT_LEDGER = os.path.join(TPL, "fonts.json")
INPUT_LEDGER = os.path.join(TPL, "inputs.json")
# The shipped application tree, which owns the originals these design-side copies mirror.
APP_ASSETS = os.path.join(os.path.dirname(os.path.dirname(HERE)), "app", "assets")
LOG_FIXTURE = os.path.join(HERE, "assets", "engine-log.json")
# The design-side token mirror and the product table it must agree with, name by name.
TOKENS_RS = os.path.join(HERE, "tokens.rs")
THEME_RS = os.path.join(os.path.dirname(os.path.dirname(HERE)), "app", "src", "theme.rs")
# Constants the shipped table carries and the design mirror deliberately does not. Each entry is a
# decision, not a default: an unlisted asymmetry is a failure. The three colour aliases are derived
# from ON_ACCENT inside the GPUI views and SPEC 1 keeps them on the implementation side; they sit in
# `theme.rs` under a "GPUI-only additions, kept after every sync from tokens.rs" heading, so copying
# them into the design table would define each one twice on the next sync.
TOKEN_WHITELIST = {
    "ON_ACCENT_20": "derived alias, implementation side only (SPEC 1)",
    "ON_ACCENT_28": "derived alias, implementation side only (SPEC 1)",
    "TRANSPARENT": "derived alias, implementation side only (SPEC 1)",
}
CONST_DECL = re.compile(r"pub const ([A-Z][A-Z0-9_]*)\s*:\s*([^=]+?)\s*=\s*")
LITERAL = re.compile(r'"(?:[^"\\]|\\.)*"')
# The detail title size lives in the shells as a written number, so it is the one place a token can
# drift without any table noticing. Each row is (shell, recorded line, token); the `.dhead h2` rules
# of that shell are matched to rows in file order. `21px` appears 58 times across the 45 shells —
# `.drop h2` (empty-state drop title) and `.plan-head h3` (plan name) among them — so the match is
# pinned to the selector and the rule block, never to "the page contains 21px". The recorded line is
# only where the rule sat when the row was written: it is printed for humans, never compared, because
# any edit above it shifts the line and a shifted line is not a wrong number.
DETAIL_TITLE_LITERALS = [
    ("a06-custom.html", 154, "DETAIL_TITLE_SIZE"),
    ("a07-tree.html", 154, "DETAIL_TITLE_SIZE"),
    ("b02-tree.html", 154, "DETAIL_TITLE_SIZE"),
    ("b02-tree.html", 222, "DETAIL_TITLE_SIZE_NARROW"),
    ("c06-tree-en.html", 154, "DETAIL_TITLE_SIZE"),
    ("c07-tree-zh-CN.html", 154, "DETAIL_TITLE_SIZE"),
    ("c08-tree-ja.html", 154, "DETAIL_TITLE_SIZE"),
    ("c09-tree-ko.html", 154, "DETAIL_TITLE_SIZE"),
    ("c10-tree-ru.html", 154, "DETAIL_TITLE_SIZE"),
]
# Comments are blanked before any matching: a commented-out `.dhead h2{font-size:21px;}` must never
# stand in for the real rule (that is the worst kind of wrong — the fake rule displaces the true one
# and every following rule is then "not in the table"). Line breaks are kept, so recorded lines stay
# meaningful in the messages.
COMMENT_CSS = re.compile(r"/\*.*?\*/", re.S)
COMMENT_HTML = re.compile(r"<!--.*?-->", re.S)
DETAIL_HEAD_SELECTOR = re.compile(r"\.dhead\s+h2\s*\{")
# A declaration, tolerant of what CSS allows: `font-size`, `FONT-SIZE`, `font-size : 21px`,
# `font-size:21.0px`. Whitespace between the number and `px` is deliberately NOT tolerated: `21 px`
# is not a `<dimension>` token, the declaration is dropped, and the title falls back to its inherited
# size. Measured on the `.dhead h2` rule of `a06-custom.html`: `21 px` moves 12,215 pixels in the
# detail column, while `font-size : 21px` moves none. The digits are kept as written, because the
# pinned form is the token's own spelling — `21.0` is the same value as `21`, not the form the table
# holds.
FONT_SIZE_DECL = re.compile(r"font-size\s*:\s*([\d.]+)px", re.I)
CHROME = os.environ.get("CHROME", r"C:\Program Files\Google\Chrome\Application\chrome.exe")
TOKEN = re.compile(r"@@([A-Za-z0-9_.\[\]-]+)((?:\|[^|]*?)*)(\?(br|join))?@@")
PLACE = re.compile(r"\{([A-Za-z0-9_]+)\}")


def flatten(node, prefix=""):
    out = {}
    if isinstance(node, dict):
        for k, v in node.items():
            out.update(flatten(v, (prefix + "." + k) if prefix else k))
    elif isinstance(node, list):
        for i, v in enumerate(node):
            out.update(flatten(v, "%s[%d]" % (prefix, i)))
    else:
        out[prefix] = node
    return out


def locale_values(loc, cache={}):
    if loc not in cache:
        with open(os.path.join(I18N, loc + ".json"), encoding="utf-8") as fh:
            cache[loc] = flatten(json.load(fh))
    return cache[loc]


def log_fixture(cache={}):
    """Engine log lines as printed in the frames: a screenshot fixture, never UI copy."""
    if "lines" not in cache:
        with open(LOG_FIXTURE, encoding="utf-8") as fh:
            lines = json.load(fh)["lines"]
        cache["lines"] = {"engineLog." + k: v for k, v in lines.items()}
    return cache["lines"]


def values_for(loc):
    merged = dict(locale_values(loc))
    merged["language.autonym"] = language_autonym(loc)
    merged.update(build_step_states(loc))
    merged.update(component_features())
    merged.update(log_fixture())
    return merged


def component_features(cache={}):
    """`features_zh` is Chinese only, so it can never be an i18n key: it is data from
    `assets/components.json`, the one place component copy lives."""
    if not cache:
        with open(os.path.join(HERE, "assets", "components.json"), encoding="utf-8") as fh:
            entries = json.load(fh)["components"]
        for entry in entries:
            for i, text in enumerate(entry.get("features_zh") or []):
                cache["components.%s.feature.%d" % (entry["id"], i)] = text
    return cache


def build_step_states(loc, cache={}):
    """The eleven step sentences come from `assets/build-steps-source.json`, the same fixture
    `build_steps.py` regenerates i18n from; the shells only name the state they draw."""
    if not cache:
        with open(os.path.join(HERE, "assets", "build-steps-source.json"), encoding="utf-8") as fh:
            steps = json.load(fh)["steps"]
        for i, step in enumerate(steps):
            copy = step["copy"]
            for language, four in copy.items():
                cache.setdefault(language, {})["buildStep.%d.pending" % i] = four[1]
                cache[language]["buildStep.%d.active" % i] = four[2]
                cache[language]["buildStep.%d.done" % i] = four[3]
                cache[language]["buildStep.%d.name" % i] = four[0]
    if loc not in cache:
        raise SystemExit("no build step copy for locale %s" % loc)
    return cache[loc]


def language_autonym(loc, cache={}):
    """A language names itself the same way in every locale, so this is data, not copy."""
    if not cache:
        with open(os.path.join(HERE, "assets", "languages.json"), encoding="utf-8") as fh:
            cache.update(json.load(fh)["autonyms"])
    if loc not in cache:
        raise SystemExit("no autonym for locale %s in assets/languages.json" % loc)
    return cache[loc]


def expand(text, values, shell):
    """Fill placeholders; a value with a line break must say how the part breaks.

    Args are positional: `@@key|6|11@@` fills the holes a format string carries from left to
    right. The arg count must match the hole count — a silent drop would be the shell writing
    its own copy again — and args are literals only; a placeholder inside an arg would turn
    this into a template language. A value carrying `\n` is only accepted with `?br` (break
    here) or `?join` (no whitespace at all): HTML folds a bare newline into a space, which once
    put a false gap in the middle of a title (C08).
    """
    def fill(key, arg_text):
        if key not in values:
            raise SystemExit("%s: no value for %s" % (shell, key))
        value = values[key]
        holes = PLACE.findall(value)
        args = arg_text.split("|")[1:] if arg_text else []
        if len(args) != len(holes):
            raise SystemExit("%s: %s takes %d arg(s) %s, got %d"
                             % (shell, key, len(holes), holes, len(args)))
        for arg in args:
            if "@@" in arg or "|" in arg:
                raise SystemExit("%s: %s: arg %r is not a literal" % (shell, key, arg))
        rebuilt, idx = [], 0
        parts = PLACE.split(value)
        for i, part in enumerate(parts):
            if i % 2 == 0:
                rebuilt.append(part)
            else:
                rebuilt.append(args[idx])
                idx += 1
        return "".join(rebuilt)

    def sub(m):
        key, arg_text, mode = m.group(1), m.group(2), m.group(4)
        value = fill(key, arg_text)
        if "\n" not in value:
            if mode:
                raise SystemExit("%s: %s carries no line break, drop the ?%s" % (shell, key, mode))
            return value
        if mode == "br":
            return "<br>".join(part.strip() for part in value.split("\n"))
        if mode == "join":
            return re.sub(r"\s*\n\s*", "", value)
        raise SystemExit("%s: %s carries a line break; write @@%s?br@@ or @@%s?join@@"
                         % (shell, key, key, key))

    return TOKEN.sub(sub, text)


def shoot(html_path, png_path, width, height):
    subprocess.run([CHROME, "--headless", "--disable-gpu", "--hide-scrollbars",
                    "--force-device-scale-factor=1",
                    "--window-size=%d,%d" % (width, height),
                    "--screenshot=" + png_path,
                    "file:///" + html_path.replace("\\", "/")],
                   check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                   timeout=180)


def shell_digest(path):
    with open(path, "rb") as fh:
        return hashlib.sha256(fh.read()).hexdigest()[:12]


def manifest_drift(manifest):
    """The manifest is the ledger saying which shell version produced each frame. A shell edited
    without refreshing `shell_sha256_12` makes that ledger false, and a pixel diff cannot see it:
    the render and the PNG can agree while both are older than the shell."""
    drift = []
    for entry in manifest:
        now = shell_digest(os.path.join(TPL, entry["shell"]))
        if now != entry["shell_sha256_12"]:
            drift.append((entry["shell"], entry["png"], entry["shell_sha256_12"], now))
    return drift


def font_files():
    """Every TTF the frames can be built from, keyed by its path relative to `assets/fonts/`
    with forward slashes, sorted ASCII case-sensitively. The four variable fonts come first
    (`B` 0x42 < `s` 0x73); the twelve instances follow under `static/`."""
    rels = []
    for root, _dirs, files in os.walk(FONT_DIR):
        for name in files:
            if not name.lower().endswith(".ttf"):
                continue
            rel = os.path.relpath(os.path.join(root, name), FONT_DIR).replace("\\", "/")
            rels.append(rel)
    return sorted(rels)


def font_digest():
    """One digest for the whole font set, same five-part definition as the shell digest: every
    file in scope, `rel/path SPACE sha256[:12] UPPER` per line, `\\n` joined, no trailing newline,
    then sha256[:12] UPPER of that text. A frame's provenance is only half pinned by the shell
    hash: the same shell under a different subset renders the same pixels until a glyph changes
    width, and then the frame cannot say which font set produced it."""
    lines = []
    for rel in font_files():
        with open(os.path.join(FONT_DIR, rel), "rb") as fh:
            lines.append("%s %s" % (rel, hashlib.sha256(fh.read()).hexdigest()[:12].upper()))
    text = "\n".join(lines)
    return len(lines), hashlib.sha256(text.encode("utf-8")).hexdigest()[:12].upper(), text


def font_drift():
    """`templates/fonts.json` is the ledger saying which font set produced the shipped frames.
    Re-subsetting without updating it makes that ledger false in a way no pixel diff can see:
    a wider glyph changes line breaks, an identical-contour subset changes nothing on screen and
    still means the recorded set is no longer the one on disk."""
    if not os.path.exists(FONT_LEDGER):
        return None
    # `utf-8-sig`: a ledger rewritten by PowerShell would otherwise carry a BOM and fail as a
    # JSON decode error, which reads like a broken script instead of a moved font set.
    recorded = json.load(open(FONT_LEDGER, encoding="utf-8-sig"))
    count, now, _text = font_digest()
    if recorded.get("count") != count or recorded.get("sha256_12") != now:
        return recorded, count, now
    return None


def input_files():
    """Every file the renderer reads that is data or copy, keyed by its path relative to `gpui/`.
    Ledgers are excluded (manifest.json, fonts.json, inputs.json): they describe the frames, they
    are not inputs to filling a shell. Nothing here is inside `assets/fonts/`, which has its own
    digest."""
    rels = []
    for root, _dirs, files in os.walk(os.path.join(HERE, "assets")):
        for name in files:
            if not name.lower().endswith(".json"):
                continue
            rel = os.path.relpath(os.path.join(root, name), HERE).replace("\\", "/")
            if rel.startswith("assets/fonts/"):
                continue
            rels.append(rel)
    rels.extend(["templates/placeholders.json", "tokens.json"])
    return sorted(rels)


def input_digest():
    """One digest for the whole input set, same five-part definition as the font and shell
    digests: every file in scope, `rel/path SPACE sha256[:12] UPPER` per line, `\\n` joined, no
    trailing newline, then sha256[:12] UPPER of that text. Also returns the per-file map so a
    mismatch can name the file that moved instead of only reporting two digests."""
    per_file = {}
    for rel in input_files():
        with open(os.path.join(HERE, rel), "rb") as fh:
            per_file[rel] = hashlib.sha256(fh.read()).hexdigest()[:12].upper()
    text = "\n".join("%s %s" % (rel, per_file[rel]) for rel in sorted(per_file))
    return len(per_file), hashlib.sha256(text.encode("utf-8")).hexdigest()[:12].upper(), per_file


def input_pairs():
    """The design-side copies that mirror a file in the shipped app tree, as (rel, design, app).
    A copy drifting from its original is invisible in a pixel diff when both are equally old:
    the frames match the copies, the copies match nothing shipped."""
    pairs = []
    for rel in input_files():
        if not rel.startswith("assets/"):
            continue
        app_path = os.path.join(APP_ASSETS, rel[len("assets/"):])
        pairs.append((rel, os.path.join(HERE, rel), app_path))
    return pairs


def input_drift():
    """(ledger mismatch, cross-tree mismatch) — either one makes the ledger or the copies false."""
    recorded = None
    if os.path.exists(INPUT_LEDGER):
        recorded = json.load(open(INPUT_LEDGER, encoding="utf-8-sig"))
    count, now, per_file = input_digest()
    digest_bad = None
    if recorded:
        old = recorded.get("files") or {}
        changed = sorted(rel for rel in set(old) | set(per_file) if old.get(rel) != per_file.get(rel))
        if recorded.get("count") != count or recorded.get("sha256_12") != now or changed:
            digest_bad = (recorded, count, now, changed, per_file)

    cross_bad = []
    for rel, design_path, app_path in input_pairs():
        if not os.path.exists(app_path):
            continue
        with open(design_path, "rb") as fh:
            a = fh.read()
        with open(app_path, "rb") as fh:
            b = fh.read()
        if a != b:
            cross_bad.append((rel, hashlib.sha256(a).hexdigest()[:12].upper(),
                              hashlib.sha256(b).hexdigest()[:12].upper(),
                              time.strftime("%H:%M:%S", time.localtime(os.path.getmtime(design_path))),
                              time.strftime("%H:%M:%S", time.localtime(os.path.getmtime(app_path)))))
    return digest_bad, cross_bad


def const_value(raw):
    """One `pub const` initialiser, stripped of formatting only.

    The two tables are formatted by hand and by rustfmt respectively, so `&[a, b, ]` versus
    `&[a, b]`, a trailing comma in a struct literal and plain whitespace are noise. Rustfmt's
    trailing commas alone produced 28 apparent differences on the first pass and would have
    hidden a real one, so the comparison runs on a whitespace-free body with `,]` / `,}`
    collapsed; string literals are stashed first so their spaces survive.
    """
    shells = []

    def stash(match):
        shells.append(match.group(0))
        return "\x00%d\x00" % (len(shells) - 1)

    body = LITERAL.sub(stash, raw)
    body = re.sub(r"\s+", "", body)
    body = body.replace(",]", "]").replace(",}", "}")
    return re.sub(r"\x00(\d+)\x00", lambda m: shells[int(m.group(1))], body)


def token_table(path):
    """`{NAME: (type, value)}` plus declaration order, from one `pub const` table.

    The initialiser runs to the first `;` at bracket depth zero, which lets a struct literal or a
    slice span lines. Only `pub const` is read: helper fns such as `detail_title_size(bp)` are not
    values to compare.
    """
    text = open(path, encoding="utf-8").read()
    table, order = {}, []
    for match in CONST_DECL.finditer(text):
        name, type_ = match.group(1), match.group(2).strip()
        i, depth = match.end(), 0
        while i < len(text):
            ch = text[i]
            if ch in "([{":
                depth += 1
            elif ch in ")]}":
                depth -= 1
            elif ch == ";" and depth == 0:
                break
            i += 1
        table[name] = (type_, const_value(text[match.end():i]))
        order.append(name)
    return table, order


def pin_number(table, name):
    """The number a pin row judges for one token name.

    A token is either a plain `f32` (`SPREAD_TITLE_SIZE = 40.0`) or a type role
    (`TEXT_13: Role { size: 13.0, … }`). The input rows read roles, so the size field is the number
    a shell writes; anything else is an error in the table rather than a silent zero.
    """
    type_, raw = table[name]
    if type_ == "f32":
        return float(raw)
    found = re.search(r"size:([\d.]+)", raw)
    if not found:
        raise SystemExit("pin row names %s (%s) but no number is readable from it" % (name, type_))
    return float(found.group(1))


def token_drift():
    """Name-by-name comparison of `tokens.rs` against `app/src/theme.rs`.

    The mirror can agree today by luck: the shells hard-write `21px` for the detail title while the
    product table says `DETAIL_TITLE_SIZE = 21.0`, and nothing but this check keeps those two facts
    together. A name whose value or type moved is reported with both values; a name the product
    table has and the mirror lacks is a constant the mirror has not caught up with, so it fails too
    unless `TOKEN_WHITELIST` records why it should not be there.
    """
    if not os.path.exists(THEME_RS):
        print("warning: app/src/theme.rs not found at %s; token comparison skipped, tokens.rs is "
              "unchecked" % THEME_RS)
        return []
    design, dorder = token_table(TOKENS_RS)
    app, aorder = token_table(THEME_RS)
    problems = []
    for name in dorder:
        if name not in app:
            if name not in TOKEN_WHITELIST:
                problems.append("%-26s design %s, missing from app/src/theme.rs"
                                % (name, design[name][1]))
            continue
        if design[name] != app[name]:
            problems.append("%-26s design %s %s / app %s %s"
                            % (name, design[name][0], design[name][1], app[name][0], app[name][1]))
    for name in aorder:
        if name in design or name in TOKEN_WHITELIST:
            continue
        problems.append("%-26s missing from gpui/tokens.rs, app %s %s"
                        % (name, app[name][0], app[name][1]))
    return problems


def strip_comments(text):
    """Blank `/* … */` and `<!-- … -->` while keeping every line break.

    Blanking (rather than deleting) keeps the recorded line numbers pointing at the same places, and
    it means a commented-out rule cannot be mistaken for a live one.
    """
    def blank(match):
        return "".join("\n" if ch == "\n" else " " for ch in match.group(0))
    return COMMENT_HTML.sub(blank, COMMENT_CSS.sub(blank, text))


def rule_blocks(text, selector):
    """`(line, body)` for every rule the selector opens, read to its closing brace.

    Matching by block rather than by physical line is what lets a rule be wrapped across lines, and
    what lets `21 px` / `FONT-SIZE` / `.dhead  h2 {` all count as the same declaration.
    """
    blocks = []
    for match in selector.finditer(text):
        index, depth = match.end(), 1
        while index < len(text) and depth:
            if text[index] == "{":
                depth += 1
            elif text[index] == "}":
                depth -= 1
            index += 1
        blocks.append((text.count("\n", 0, match.start()) + 1, text[match.end():index - 1]))
    return blocks


def detail_title_drift():
    """Hold the written detail-title sizes in the shells to `DETAIL_TITLE_SIZE{,_NARROW}`.

    A token can be right in both tables and still not be what the frames draw; the shells are the
    drawn side, and this is the only check that reads them. Rows and `.dhead h2` rule blocks are
    paired in file order, so the count is the reverse direction: a shell that gains a rule the table
    does not name, or a row whose rule disappeared, is red. The number is read the way CSS reads it —
    comments stripped first, the last `font-size` in the rule wins — because `font-size:21px;font-size:
    17px` draws 17.
    """
    table, _order = token_table(TOKENS_RS)
    problems = []
    title_media_skipped = []
    rows_by_shell = {}
    total_rules = 0
    for shell, line_no, token in DETAIL_TITLE_LITERALS:
        rows_by_shell.setdefault(shell, []).append((line_no, token))

    for shell in sorted(f for f in os.listdir(TPL) if f.endswith(".html")):
        text, media_blanked = blank_media(
            strip_comments(open(os.path.join(TPL, shell), encoding="utf-8").read()))
        if media_blanked:
            title_media_skipped.append((shell, media_blanked))
        blocks = rule_blocks(text, DETAIL_HEAD_SELECTOR)
        total_rules += len(blocks)
        rows = sorted(rows_by_shell.get(shell, []))
        if len(blocks) != len(rows):
            problems.append("%-34s %d `.dhead h2` rule(s) at %s, the table records %d row(s)"
                            % (shell, len(blocks), [line for line, _body in blocks], len(rows)))
            continue
        for (line_no, token), (rule_line, body) in zip(rows, blocks):
            sizes = FONT_SIZE_DECL.findall(body)
            if not sizes:
                problems.append("%s:%d (rule at %d) has no `font-size` declaration (a space between "
                                "the number and `px` makes it invalid: the browser drops it and the "
                                "title falls back)" % (shell, line_no, rule_line))
                continue
            if len(sizes) > 1:
                print("%s:%d writes %d `font-size` declarations; CSS takes the last one, %spx"
                      % (shell, rule_line, len(sizes), sizes[-1]))
            written = re.sub(r"\s+", "", sizes[-1])
            wanted = float(table[token][1])
            canonical = "%g" % wanted
            if float(written) != wanted:
                problems.append("%s:%d (rule at %d) shell %spx / %s %g"
                                % (shell, line_no, rule_line, written, token, wanted))
            elif written != canonical:
                problems.append("%s:%d (rule at %d) shell writes %spx / %s is %spx (same value, "
                                "not the pinned form)"
                                % (shell, line_no, rule_line, written, token, canonical))
    # The closure is printed on every run, green or red: a check that only speaks when it fails
    # cannot be told apart from one that is not looking.
    print("title literals rows %d / rules %d" % (len(DETAIL_TITLE_LITERALS), total_rules))
    if title_media_skipped:
        print("title literals: @media blanked %d block(s) in %s — rules inside a breakpoint are not "
              "paired with the literal ledger and are not judged; a skip is not a pass"
              % (sum(n for _s, n in title_media_skipped),
                 " ".join("%s(%d)" % (s, n) for s, n in sorted(title_media_skipped))))
    return problems


# Geometry and type facts the shells draw from numbers written in their own CSS: the rail width, the
# command-bar height, the caption-bar height, the window-button width, the build-step cell height, the
# plan-name size, the input row in both tiers and the page title in both tiers. Each row is
# (selector, property, wide token, narrow token, rules expected, shells expected). The shells are the
# drawn side, so the pin is written as `selector -> token`, never as "the page contains 92" — `.rail`
# also appears as `.rail-step` and `.winbtn` as `.winbtns`, and those are different boxes, and 44 shows
# up in ten selectors of which only `.btn` is a button.
# Two counts, not one, and they are not interchangeable: a shell that drops the rule or a sixth page
# that copies it moves the shell count, while a shell that writes the same rule twice with the same
# value moves only the rule count. Counting shells alone made that second attack invisible — a frozen
# copy passed `--check` with `exit 0` after a duplicate `.plan-head h3{font-size:21px}` was appended.
# So every row declares both numbers, and a shell that legitimately writes the selector twice (the
# narrow override) makes its row's rule count one per narrow shell: `.rail` is 49 rules in 44 shells.
# `.inp` is pinned in two rows because height and font-size are two properties: 38 / 32 in 10 rules
# across 9 shells (`b05-settings.html` writes 38 first and 32 in its narrow block, the one shell where
# both tier values are legal), and 13 / 12 in the same 10 / 9. The font-size row names the roles the
# app reads (`TEXT_13` / `TEXT_12`), not a second f32 constant: the box's text size already has an
# owner, and two names for one number is how a table starts lying. `.inp.mono` is 12.5 in 9 shells.
# A shell rendered at 800 px must carry the narrow value; a shell rendered only at 1120 px must not.
# A box that is drawn at the same value in both tiers names its token in **both** columns: `None` means
# "the 800 px shells have no such box", never "the narrow side is not judged". `.titlebar`, `.sbtn`,
# `.sel`, `.btn`, `.rail-step.current::before` and `.name` are each written once, at one value, in both
# tiers (b05/b04 carry the same rule as the wide shells), so their narrow column repeats the token and
# the narrow shells are actually checked. `None` now means only one thing, and two rows use it: the
# `.plan-head h3` plan name (6 wide-only shells) and `.plan-no` (same 6) are drawn nowhere at 800 px,
# so no narrow value exists to pin and none is invented for either.
# A row whose wide token is `None` is narrow-only: the wide shells are not judged at all. No row uses
# that today (the page title got its own 40 px token), and it stays because inventing a wide token to
# satisfy a narrow-only pin would be the worse fix.
# A selector matches only at a rule boundary, so the `h1` row means `h1{…}` and never `.page-head h1{…}`:
# both are rules for one box (`b02-tree.html:279-283` and `a07-tree.html:217-221` are the same
# `eyebrow + h1 + page-chapter`), and the wrapper only raises specificity. The value judged is the
# last one written for that selector in that shell — what the browser uses when the same selector is
# declared twice, which is how the narrow shells write their override under the wide base rule.
# One row can also carry several allowed values, each with the shells that draw it: `PIN_VALUE_GROUPS`
# below holds the page title's 40 / 26 / 24 and is checked against the drawn table.
SELECTOR_PINS = [
    (".rail", "width", "NAV_W", "NAV_W_NARROW", 49, 44),
    (".cmdbar", "height", "CMD_H", "CMD_H_NARROW", 49, 44),
    (".titlebar", "height", "CAPTION_H", "CAPTION_H", 44, 44),
    (".winbtn", "width", "CAPTION_BTN_W", "CAPTION_BTN_W_NARROW", 49, 44),
    (".cell", "height", "BUILD_STEP_CELL_HEIGHT", "BUILD_STEP_CELL_HEIGHT_NARROW", 14, 14),
    (".plan-head h3", "font-size", "PLAN_NAME_SIZE", None, 6, 6),
    (".sbtn", "height", "INPUT_H", "INPUT_H", 9, 9),
    (".sel", "height", "SELECT_H", "SELECT_H", 9, 9),
    (".btn", "height", "BUTTON_H", "BUTTON_H", 44, 44),
    (".rail-step.current::before", "width", "NAV_CURRENT_BAR", "NAV_CURRENT_BAR", 44, 44),
    (".plan-no", "font-size", "PLAN_NO_SIZE", None, 6, 6),
    (".name", "font-size", "BUILD_STEP_NAME_SIZE", "BUILD_STEP_NAME_SIZE", 15, 15),
    (".inp", "height", "INPUT_H", "INPUT_H_NARROW", 10, 9),
    (".inp", "font-size", "TEXT_13", "TEXT_12", 10, 9),
    (".inp.mono", "font-size", "TEXT_12_5", "TEXT_12_5", 9, 9),
    ("h1", "font-size", "SPREAD_TITLE_SIZE", "SPREAD_TITLE_SIZE_NARROW", 49, 44),
]


def media_masks(text):
    """Per 1-based line number, the column ranges of text wrapped in `@media … { … }`.

    A rule inside `@media` applies at a width this table does not model, so it is neither counted nor
    judged. It is reported instead, with the count and the reason: a skip that is not printed reads
    as a pass, and this table has no business guessing what an unmodelled breakpoint does.

    Comments are blanked before the structure is read. A commented-out `@media` block is not a
    rule, but its brace would otherwise pair with a live rule later in the file and hide it, and
    a `}` inside a comment would close a live block early. Blanking keeps line and column, so the
    spans below still index the raw text the callers pass to `blank_media`.
    """
    text = strip_comments(text)
    masks = {}
    if "@media" not in text:
        return masks
    lines = text.split("\n")
    spans = []
    for match in re.finditer(r"@media[^{]*\{", text):
        depth, index = 1, match.end()
        while index < len(text) and depth:
            if text[index] == "{":
                depth += 1
            elif text[index] == "}":
                depth -= 1
            index += 1
        spans.append((match.start(), index))
    for begin, end in spans:
        cursor = 0
        for number, line in enumerate(lines, 1):
            line_begin, line_end = cursor, cursor + len(line)
            cursor = line_end + 1
            if line_end < begin or line_begin >= end:
                continue
            masks.setdefault(number, []).append(
                (max(begin, line_begin) - line_begin, min(end, line_end) - line_begin))
    return masks


def media_masked(masks, line_no, column):
    """Is this column on this line inside an `@media` block?"""
    for begin, end in masks.get(line_no, ()):
        if begin <= column < end:
            return True
    return False


def media_report(skipped, where):
    """Print what was skipped, or nothing when nothing was."""
    if not skipped:
        return
    per_shell = {}
    for shell, line_no, selector in skipped:
        per_shell.setdefault(shell, []).append("%s@%d" % (selector, line_no))
    print("%s: @media skipped %d rule(s) in %d shell(s) — those rules apply at a width this table does "
          "not model, so they are not counted and not judged; a skip is not a pass: %s"
          % (where, len(skipped), len(per_shell),
             " ".join("%s(%s)" % (shell, ",".join(items)) for shell, items in sorted(per_shell.items()))))


def blank_media(text):
    """Blank every `@media … { … }` block, keeping line breaks, and say how many were blanked.

    The detail-title check pairs rules with a literal ledger in file order, so a rule that sits inside a
    breakpoint would look like an extra rule the ledger never recorded. Blanking keeps the line numbers
    of everything else intact, the same way comment-stripping does.
    """
    masks = media_masks(text)
    if not masks:
        return text, 0
    lines = text.split("\n")
    blanked = 0
    for line_no, spans in masks.items():
        line = lines[line_no - 1]
        for begin, end in spans:
            line = line[:begin] + " " * (end - begin) + line[end:]
            blanked += 1
        lines[line_no - 1] = line
    return "\n".join(lines), blanked


def selector_pin_drift(manifest):
    """Hold every pinned shell rule to its token, in both directions.

    A written number in the shells is the one copy of a token that no table holds, so a token can
    change and the frames keep drawing the old value, or a shell can be re-typed and the token keep
    claiming something the frames no longer draw. Both are reported here.

    The narrow side comes from the manifest, not from the file name: a shell is narrow because a
    frame renders it at 800 px. That keeps `b04-building.html` (`.cell{height:40px}`, 800 only) and
    `b01-empty.html` (`.rail{width:92px}` plus a `.rail{width:76px}` override, 800) correct without
    any naming rule. `build-steps.html` is a fragment with no canvas and none of these rules, so a
    selector simply not appearing somewhere is not an error by itself — the shell count is.
    """
    table, _order = token_table(TOKENS_RS)
    widths = {}
    for entry in manifest:
        widths.setdefault(entry["shell"], set()).add(entry["viewport"][0])
    problems = []
    carrier_counts = []
    rule_counts = []
    media_skipped = []
    for selector, prop, wide_name, narrow_name, expected_rules, expected in SELECTOR_PINS:
        wide = pin_number(table, wide_name) if wide_name else None
        narrow = pin_number(table, narrow_name) if narrow_name else None
        rule = re.compile(r"(?:^|[{};])\s*" + re.escape(selector) + r"\s*\{([^}]*)\}")
        allowed = ({wide} if wide is not None else set()) | ({narrow} if narrow is not None else set())
        carriers = []
        seen_rules = 0
        per_shell = {}
        for shell in sorted(f for f in os.listdir(TPL) if f.endswith(".html")):
            narrow_shell = 800 in widths.get(shell, set())
            if wide is None and not narrow_shell:
                continue
            text = strip_comments(open(os.path.join(TPL, shell), encoding="utf-8").read())
            masks = media_masks(text)
            seen = []
            for line_no, line in enumerate(text.split("\n"), 1):
                for body in rule.finditer(line):
                    if media_masked(masks, line_no, body.start()):
                        media_skipped.append((shell, line_no, selector))
                        continue
                    found = re.search(prop + r":\s*([\d.]+)px", body.group(1))
                    if found:
                        seen.append((line_no, float(found.group(1))))
            if not seen:
                continue
            carriers.append(shell)
            seen_rules += len(seen)
            per_shell[shell] = [line_no for line_no, _v in seen]
            last_no, last = seen[-1]
            if narrow_shell and narrow is not None and last != narrow:
                problems.append("%-34s:%d renders at 800 but its last `%s{%s}` is %gpx (%s %g)"
                                % (shell, last_no, selector, prop, last, narrow_name, narrow))
            if (not narrow_shell and narrow is not None and wide is not None and narrow == wide):
                # Same number in both tiers: "a wide-only shell must not write the narrow value" has
                # nothing to tell apart, and would fire on every wide shell. The tier checks above
                # still run, so a narrow shell drawing a different number is still red.
                pass
            elif not narrow_shell and narrow is not None and any(v == narrow for _n, v in seen):
                problems.append("%-34s renders only at 1120 but writes `%s{%s:%gpx}` (%s)"
                                % (shell, selector, prop, narrow, narrow_name))
            if wide is not None and not narrow_shell and last != wide:
                problems.append("%-34s:%d renders only at 1120 but its last `%s{%s}` is %gpx (%s %g)"
                                % (shell, last_no, selector, prop, last, wide_name, wide))
            if wide is not None:
                for line_no, value in seen:
                    if value not in allowed:
                        problems.append("%s:%d %s{%s:%gpx} / %s %g"
                                        % (shell, line_no, selector, prop, value, wide_name, wide))
        if seen_rules != expected_rules:
            doubled = ["%s:%s" % (s, ",".join(str(n) for n in lines)) for s, lines in per_shell.items()
                       if len(lines) > 1]
            problems.append("%-40s has %d `%s` rule(s); the table records %d%s"
                            % (selector, seen_rules, prop, expected_rules,
                               (" (a shell writing it twice: " + " ".join(doubled) + ")") if doubled else ""))
        if len(carriers) != expected:
            problems.append("%-40s carries `%s{%s:%gpx}`; the table records %d shell(s), found %d: %s"
                            % (selector, selector, prop, wide, expected, len(carriers),
                               " ".join(carriers)))
        carrier_counts.append("%d/%d" % (len(carriers), expected))
        rule_counts.append("%d/%d" % (seen_rules, expected_rules))
    print("selector pins rows %d / %s (shells/rules)"
          % (len(SELECTOR_PINS), ",".join("%s(%s)" % (c, r) for c, r in zip(carrier_counts, rule_counts))))
    media_report(media_skipped, "selector pins")
    return problems


# A row with one allowed value per tier cannot say what a wrapped box draws: `b02-tree.html` writes
# `h1{26px}` and `.page-head h1{24px}`, and the browser draws 24. Three values, each with the shells
# that draw it, is the honest shape. The shells are modelled from their own rules here (a descendant
# rule wins over the plain one), and the model must agree with `h1_computed.json` — which is measured
# in a browser by `--computed`, the only authority on what is actually painted.
PIN_VALUE_GROUPS = [
    ("h1", "font-size", 44, [
        (40.0, "SPREAD_TITLE_SIZE", None, "the base rule in the 39 wide shells"),
        (26.0, "SPREAD_TITLE_SIZE_NARROW",
         ["b01-empty.html", "b03-review.html", "b04-building.html", "b05-settings.html"],
         "narrow override; `b05-settings.html:180` writes `.page-short h1` with the same 26"),
        (24.0, None, ["b02-tree.html"],
         "`.page-head h1{font-size:24px}` in a narrow block: one line beside CHAPTER, `nowrap`"),
    ]),
]


def pin_value_group_drift(manifest):
    """Check a multi-value row: every value's shell list, the total, and the drawn table.

    The row is not a claim that 40 is the page title size; it is a claim about which shells draw
    which value, so the facts that can rot are the lists and the counts, and both are recomputed from
    the shells on every run. `h1_computed.json` is a second, independently measured copy of the same
    fact, so the two are compared: a list that drifts away from what the browser paints fails here.
    """
    table, _order = token_table(TOKENS_RS)
    shells = sorted(f for f in os.listdir(TPL) if f.endswith(".html"))
    problems = []
    media_skipped = []
    drawn_table = {}
    if os.path.exists(H1_COMPUTED):
        drawn_table = {row[0]: row[1] for row in
                       json.load(open(H1_COMPUTED, encoding="utf-8"))["shells"]}
    for selector, prop, expected_total, values in PIN_VALUE_GROUPS:
        rule = re.compile(r"(?:^|[{};])\s*((?:[.#][\w-]+\s+)*%s)\s*\{([^}]*)\}"
                          % re.escape(selector))
        declared = {}
        for value, token_name, names, _why in values:
            if token_name:
                want = pin_number(table, token_name)
                if want != value:
                    problems.append("%s is %g but the row declares %g (%s)"
                                    % (token_name, want, value, token_name))
            declared[value] = list(names) if names else []
        modelled = {}
        for shell in shells:
            base, wrapper = None, None
            text = strip_comments(open(os.path.join(TPL, shell), encoding="utf-8").read())
            masks = media_masks(text)
            for line_no, line in enumerate(text.split("\n"), 1):
                for found in rule.finditer(line):
                    if media_masked(masks, line_no, found.start()):
                        media_skipped.append((shell, line_no, selector))
                        continue
                    body = re.search(prop + r":\s*([\d.]+)px", found.group(2))
                    if not body:
                        continue
                    selector_text = found.group(1).strip()
                    value = float(body.group(1))
                    if selector_text == selector:
                        base = (line_no, value)
                    else:
                        wrapper = (line_no, value)
                    if value not in declared:
                        problems.append("%s:%d writes %s{%s:%gpx}, which the row does not allow"
                                        % (shell, line_no, selector_text, prop, value))
            if base is None and wrapper is None:
                continue
            adopted = wrapper if wrapper else base
            modelled[shell] = (adopted[1], adopted[0], wrapper is not None,
                               None if base is None else base[1])
        carriers = sorted(modelled)
        if len(carriers) != expected_total:
            problems.append("%s{%s} carries %d shell(s); the table records %d: %s"
                            % (selector, prop, len(carriers), expected_total, " ".join(carriers)))
        # "No separate list" means "the rest of the shells", never "not judged": the rest is computed
        # from the lists the other values do name, so a value that loses a shell here is caught the
        # same way a listed one is. Skipping this group was a hole the review walked straight through:
        # delete `b02`'s 24px rule and drop `b02` from the 24 list, and every list still agrees.
        listed = set()
        for value, token_name, names, _why in values:
            if names is not None:
                listed |= set(names)
        remainder = [s for s in carriers if s not in listed]
        for value, token_name, names, _why in values:
            got = sorted(s for s in carriers if modelled[s][0] == value)
            if names is None:
                want = sorted(s for s in remainder if modelled[s][0] == value)
                if len(got) != len(want) or got != want:
                    problems.append("%s: %gpx is the value with no list of its own, so its shells are "
                                    "the %d the other lists do not name; the shells draw it in %s"
                                    % (selector, value, len(want), " ".join(got) or "no shell"))
                continue
            want = sorted(names)
            if got != want:
                problems.append("%s: the row lists %s for %gpx, the shells draw it in %s"
                                % (selector, " ".join(want) or "no shell", value,
                                   " ".join(got) or "no shell"))
        # Every carrier is compared with the painted table, not just the ones a list happens to name:
        # a value that no list names would otherwise never be checked against the browser.
        for shell in carriers:
            value = modelled[shell][0]
            painted = drawn_table.get(shell)
            if painted is None:
                problems.append("%s is not in the computed table; run --computed --update" % shell)
            elif painted != value:
                problems.append("%s is declared at %gpx but the browser paints %gpx"
                                % (shell, value, painted))
        rest = [s for s in carriers if modelled[s][0] in declared and not declared[modelled[s][0]]]
        # A shell with no list of its own is counted from the shells, never subtracted from the total:
        # the total is only a closure, and a shell that loses its override would keep it intact.
        for shell in rest:
            value, line_no, via_wrapper, base_value = modelled[shell]
            if via_wrapper and base_value != value:
                problems.append("%s draws %gpx through a wrapper rule at :%d over a base of %gpx; the row "
                                "has no shell list for that value" % (shell, value, line_no, base_value))
        groups = []
        for value in sorted(declared, reverse=True):
            names = sorted(s for s in carriers if modelled[s][0] == value)
            groups.append("%gpx x%d (%s)" % (value, len(names), " ".join(names) or "none"))
        print("%s three-value: %s over %d shells" % (selector, ", ".join(groups), len(carriers)))
    return problems


def manifest_shape(full_manifest):
    """Three structural facts the hash check cannot see: every shell the manifest names exists, every
    shell file is named by exactly one entry (no orphan, no two frames on one shell), and the
    placeholder ledger covers exactly the shells the manifest names."""
    problems = []
    on_disk = sorted(f for f in os.listdir(TPL) if f.endswith(".html"))
    named = [entry["shell"] for entry in full_manifest]

    for shell in named:
        if not os.path.exists(os.path.join(TPL, shell)):
            problems.append("manifest names %s but the file is missing" % shell)

    counts = {}
    for shell in named:
        counts[shell] = counts.get(shell, 0) + 1
    for shell, n in sorted(counts.items()):
        if n > 1:
            problems.append("%s is named by %d entries" % (shell, n))
    orphan = [f for f in on_disk if f not in counts]
    for shell in orphan:
        problems.append("%s is in templates/ but no entry names it" % shell)

    ledger_path = os.path.join(TPL, "placeholders.json")
    if os.path.exists(ledger_path):
        ledger = json.load(open(ledger_path, encoding="utf-8"))
        ledger_keys = set(ledger.get("shells", {}))
        missing = sorted(set(named) - ledger_keys)
        extra = sorted(ledger_keys - set(named))
        for shell in missing:
            problems.append("manifest names %s but placeholders.json has no row for it" % shell)
        for shell in extra:
            problems.append("placeholders.json lists %s but no entry names it" % shell)
    return problems


H1_COMPUTED = os.path.join(TPL, "h1_computed.json")

# The probe asks for the box that carries the text, not for `h1`: `h1` can be a shell whose only child
# is a `<span>` with its own size, and then `getComputedStyle(h1)` is a number nothing paints. It also
# reads transform, zoom and the two rectangles, because those are how a size gets drawn at another size.
# One call also answers H1-H8: pseudo-element sizes, generated content, the carrier's visibility and
# fill, every visible text node in the subtree, text-shadow, font-size-adjust,
# -webkit-text-size-adjust, and the ancestors' transform / zoom.
# The answer stays one `K=V|K=V` line. Anything that can hold `|`, `=` or a comma travels as
# `encodeURIComponent(JSON)`; `parse_probe` decodes it with `probe_json` / `probe_text`.
H1_PROBE = """<script>(function(){
var h=document.querySelector('h1');
if(!h){document.title='H1=none';return;}
function num(v){var f=parseFloat(v);return isFinite(f)?Math.round(f*100)/100:null;}
function alpha(c){
  if(!c){return 1;}
  if(c==='transparent'){return 0;}
  var m=/rgba?\\(([^)]+)\\)/.exec(c);
  if(!m){return 1;}
  var p=m[1].split(',');
  return p.length>3?parseFloat(p[3]):1;
}
function chain(el){
  var vis='visible',op=1;
  for(var n=el;n&&n.nodeType===1;n=n.parentElement){
    var s=getComputedStyle(n);
    if(vis==='visible'&&s.visibility&&s.visibility!=='visible'){vis=s.visibility;}
    var o=parseFloat(s.opacity||'1');
    if(isFinite(o)){op=op*o;}
  }
  return {vis:vis,op:Math.round(op*1000)/1000};
}
function pseudo(el,which){
  try{
    var s=getComputedStyle(el,which);
    return {c:s.content,n:num(s.fontSize),w:num(s.width),h:num(s.height)};
  }catch(e){return null;}
}
function pseudoBlock(el){
  return {fl:num(getComputedStyle(el,'::first-letter').fontSize),
          fln:num(getComputedStyle(el,'::first-line').fontSize),
          b:pseudo(el,'::before'),a:pseudo(el,'::after')};
}
var carrier=null;
(function walk(n){for(var c=n.firstChild;c;c=c.nextSibling){
  if(c.nodeType===3){if(c.textContent.trim()){carrier=n;return true;}}
  else if(c.nodeType===1){if(walk(c))return true;}}return false;})(h);
if(!carrier)carrier=h;
var cs=getComputedStyle(carrier),hs=getComputedStyle(h);
var r=carrier.getBoundingClientRect(),hr=h.getBoundingClientRect();
var ch=chain(carrier);
var nodes=[];
(function collect(n){
  for(var c=n.firstChild;c;c=c.nextSibling){
    if(c.nodeType===3){
      if(c.textContent.trim()){
        var p=n,s=getComputedStyle(p),st=chain(p);
        var fill=s.webkitTextFillColor||s.color;
        var shown=st.vis==='visible'&&st.op>0&&alpha(fill)>0;
        nodes.push({t:p.tagName.toLowerCase()+'/'+(p.className||'-'),s:num(s.fontSize),
                    v:shown?1:0,
                    fl:num(getComputedStyle(p,'::first-letter').fontSize),
                    fln:num(getComputedStyle(p,'::first-line').fontSize)});
      }
    } else if(c.nodeType===1){ collect(c); }
  }
})(h);
var anc=[];
for(var up=carrier.parentElement;up&&up.nodeType===1;up=up.parentElement){
  var us=getComputedStyle(up),tf=us.transform,zm=us.zoom;
  var scaled=(tf&&tf!=='none')||(zm&&zm!=='1'&&zm!=='1.0'&&zm!=='1.00');
  if(scaled){anc.push(up.tagName.toLowerCase()+' '+(tf||'-')+' '+(zm||'-'));}
}
var wts=[];
var holders=[document.documentElement,document.body,h,carrier];
for(var i=0;i<holders.length;i++){
  if(!holders[i]){continue;}
  var w=getComputedStyle(holders[i]).webkitTextSizeAdjust||'';
  if(wts.indexOf(w)<0){wts.push(w);}
}
document.title='H1PX='+cs.fontSize+'|HPX='+hs.fontSize+'|TF='+(cs.transform||'none')
 +'|ZM='+(cs.zoom||'1')+'|DP='+cs.display+'|LH='+cs.lineHeight+'|CH='+r.height.toFixed(2)
 +'|CW='+r.width.toFixed(2)+'|HH='+hr.height.toFixed(2)
 +'|CN='+carrier.tagName.toLowerCase()+'.'+(carrier.className||'-')
 +'|VIS='+ch.vis+'|OP='+ch.op+'|CF='+num(alpha(cs.webkitTextFillColor||cs.color))
 +'|TS='+encodeURIComponent(cs.textShadow||'none')
 +'|FSA='+encodeURIComponent(cs.fontSizeAdjust===undefined?'UNDEF':cs.fontSizeAdjust)
 +'|WTS='+encodeURIComponent(wts.join(','))
 +'|ANC='+encodeURIComponent(JSON.stringify(anc))
 +'|NODES='+encodeURIComponent(JSON.stringify(nodes))
 +'|PSE='+encodeURIComponent(JSON.stringify({h:pseudoBlock(h),c:pseudoBlock(carrier)}));
})();</script>"""

# A transform or a zoom that is not the identity means the drawn size is the CSS size times something,
# so the number in the table and the pixels on the frame would no longer be the same fact.
# The line-box test needs a block-level box: an inline carrier is as tall as its font, not as lines.
BLOCK_DISPLAYS = ("block", "flex", "grid", "list-item", "flow-root", "table")
IDENTITY_TRANSFORMS = ("none", "matrix(1, 0, 0, 1, 0, 0)",
                       "matrix3d(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1)")


def parse_probe(dom):
    """The probe's title string as a dict, or None when the shell has no `h1` at all.

    The 400-character cap that used to sit on `H1PX=[^<]{0,400}` was a cap on the whole probe string,
    not on one field, so H1/H2/H4 adding fields would have truncated the answer and `record.get` would
    have fallen back to `none` / `1` / `block` — the loosest value of every switch, which is a pass.
    `<title>` cannot contain `<` anyway, so the run is unbounded now.
    """
    if "<title>H1=none</title>" in dom:
        return None
    found = re.search(r"<title>(H1PX=[^<]+)</title>", dom)
    if not found:
        return {}
    record = {}
    for pair in found.group(1).split("|"):
        key, _, value = pair.partition("=")
        record[key] = value
    return record


def probe_text(record, key, default=""):
    """A probe field that travelled as `encodeURIComponent`, decoded; `default` when it is absent."""
    raw = record.get(key)
    return default if raw is None else unquote(raw)


def probe_json(record, key):
    """A probe field that travelled as `encodeURIComponent(JSON)`; None when absent or undecodable."""
    raw = record.get(key)
    if raw is None:
        return None
    try:
        return json.loads(unquote(raw))
    except ValueError:
        return None


def computed_title_map(manifest):
    """Ask Chrome, per shell, which box carries the title text and how it is drawn.

    The shells are the drawn side, so the only honest way to know what a page title *renders* is to
    render it: a rule can be overridden by specificity (`.page-head h1{24px}` beats `h1{26px}`), and
    reading the CSS cannot see that. Slow on purpose, and kept out of `--check`.
    """
    records = {}
    for entry in manifest:
        shell = entry["shell"]
        width, height = entry["viewport"]
        src = open(os.path.join(TPL, shell), encoding="utf-8").read()
        tmp = os.path.join(tempfile.gettempdir(), "h1-" + shell)
        open(tmp, "w", encoding="utf-8", newline="\n").write(
            src.replace("</body>", H1_PROBE + "</body>"))
        out = subprocess.run([CHROME, "--headless=new", "--disable-gpu", "--no-sandbox",
                              "--window-size=%d,%d" % (width, height),
                              "--virtual-time-budget=1200", "--dump-dom", tmp],
                             capture_output=True, text=True, timeout=120)
        records[shell] = parse_probe(out.stdout)
    return records


def title_geometry_problems(shell, record, unmeasured):
    """The three ways the drawn size can stop being the CSS size, judged per shell."""
    problems = []
    if record.get("TF", "none") not in IDENTITY_TRANSFORMS:
        problems.append("%s draws the title through transform %s; the table records a CSS size, so a "
                        "transform here means the frame draws something else"
                        % (shell, record.get("TF")))
    zoom = record.get("ZM", "1")
    if zoom not in ("1", "1.0", "1.00", ""):
        problems.append("%s draws the title at zoom %s; the drawn size is the CSS size times the zoom"
                        % (shell, zoom))
    try:
        height = float(record.get("CH", "0"))
        carrier = float(record.get("H1PX", "0")[:-2])
    except ValueError:
        return problems + ["%s: the probe answer %r has no readable size" % (shell, record)]
    if carrier <= 0 or height <= 0:
        problems.append("%s: the title's text box is %gx%gpx, so nothing is drawn to measure"
                        % (shell, float(record.get("CW", "0")), height))
        return problems
    display = record.get("DP", "block")
    line_height = record.get("LH", "normal")
    if display not in BLOCK_DISPLAYS:
        # An inline box is as tall as its font's ascent and descent, not as whole line boxes, so the
        # line-box test cannot speak about it. Reported, not passed.
        unmeasured.append("%s (inline carrier: %s)" % (shell, display))
    elif line_height.endswith("px"):
        line = float(line_height[:-2])
        lines = height / line
        whole = round(lines)
        if whole < 1 or abs(height - whole * line) > 1.5:
            problems.append("%s: the title's text box is %.2fpx tall on a %.2fpx line box, which is not a "
                            "whole number of lines — the text is being scaled somewhere"
                            % (shell, height, line))
    else:
        # `line-height: normal` has no number to divide by, so this shell cannot be measured this way.
        # Reported as unmeasured rather than passed: the assertion did not run.
        unmeasured.append(shell)
    return problems


TITLE_ASSERTIONS = ("pseudo_text_font_size", "pseudo_generated_content_visible",
                    "carrier_visibility_and_fill", "all_visible_text_nodes_font_size",
                    "text_shadow_title", "font_size_adjust_none",
                    "webkit_text_size_adjust", "ancestor_transform_zoom")

# A shell whose title is really drawn through one of these rules belongs here: shell name -> the
# assertion names it is allowed to fail. Empty is the honest state today — nothing is registered, so
# nothing is exempt. Registering here is the only way to pass a rule that fired; the rules above never
# carry a silent exception.
TITLE_ALLOW = {}


def computed_exit_code(problems, unmeasured):
    """The `--computed` exit code: 1 when an assertion fired, 2 when one could not run, 0 otherwise.

    `1` wins over `2`, the same order the `--check` path uses: a run that both skipped an assertion and
    produced a red one is a red run. 0 is only reachable when every assertion actually ran and passed.
    """
    if problems:
        return 1
    if unmeasured:
        return 2
    return 0


def title_text_problems(shell, record, table_size, unmeasured):
    """H1-H8: every way the drawn title can stop naming the size the table records.

    Each assertion either passes, appends a problem, or appends to `unmeasured` — and `unmeasured` is
    what turns the run into exit 2, because an assertion that did not run is not a pass. The choice
    between problem and unmeasured is deliberate: a rule that saw the drawing is a problem, a rule
    that could not see it is unmeasured, and no rule is allowed to fall back to the loosest reading.

    `table_size` is the size the table records for this shell; when the shell has no row yet (which
    `computed_title_drift` already reports), the drawn size stands in so these rules do not fire on
    top of it.
    """
    problems = []
    allow = TITLE_ALLOW.get(shell, ())

    def problem(name, message):
        if name not in allow:
            problems.append("%s: %s: %s" % (shell, name, message))

    def skip(name, message):
        unmeasured.append("%s %s: %s" % (shell, name, message))

    if table_size is None:
        table_size = None
        try:
            table_size = float(record.get("H1PX", "")[:-2])
        except ValueError:
            table_size = None

    pseudo = probe_json(record, "PSE")
    nodes = probe_json(record, "NODES")

    # H1 pseudo_text_font_size — a `::first-letter` / `::first-line` size is a size the table does not
    # hold, so every one that can be read must equal the recorded size.
    names = {"fl": "::first-letter", "fln": "::first-line"}
    if not isinstance(pseudo, dict):
        skip("H1 pseudo_text_font_size", "the pseudo-element block did not decode")
    else:
        # The carrier is usually the `h1` itself, so the same rule arrives twice; one message per
        # distinct (pseudo, size) pair is one cause. Node-level sizes are H4's job, not H1's.
        seen = {}
        for who in ("h", "c"):
            block = pseudo.get(who) if isinstance(pseudo.get(who), dict) else {}
            for key in ("fl", "fln"):
                if block.get(key) is not None:
                    seen.setdefault((key, round(block[key], 2)), (who, block[key]))
        if not seen:
            skip("H1 pseudo_text_font_size", "no pseudo-element size was readable")
        elif table_size is None:
            skip("H1 pseudo_text_font_size", "no recorded size to compare the pseudo sizes with")
        else:
            for (key, _rounded), (who, value) in sorted(seen.items()):
                if abs(value - table_size) > 0.01:
                    problem("pseudo_text_font_size",
                            "the table records %gpx but `%s` on %s is %gpx — the pseudo-element "
                            "draws the title at a size no table holds"
                            % (table_size, names[key], who, value))

    # H2 pseudo_generated_content_visible — `content` that draws characters is title text the probe
    # never reads, unless the box it draws into is empty.
    if not isinstance(pseudo, dict):
        skip("H2 pseudo_generated_content_visible", "the pseudo-element block did not decode")
    else:
        for who in ("h", "c"):
            block = pseudo.get(who) if isinstance(pseudo.get(who), dict) else {}
            for side, key in (("::before", "b"), ("::after", "a")):
                box = block.get(key)
                if not isinstance(box, dict):
                    skip("H2 pseudo_generated_content_visible", "%s %s has no readable box" % (who, side))
                    continue
                content = (box.get("c") or "").strip()
                if content in ("none", "normal", ""):
                    continue
                text = content.strip("'\"")
                width, height = box.get("w") or 0, box.get("h") or 0
                if text and width * height > 0:
                    problem("pseudo_generated_content_visible",
                            "`%s%s{content:%s}` draws %gx%gpx of text the probe never reads"
                            % (who, side, content, width, height))

    # H3 carrier_visibility_and_fill — a carrier that is hidden, transparent or behind a zero opacity
    # is a title nothing paints, whatever its computed size says.
    vis = record.get("VIS")
    op = record.get("OP")
    fill = record.get("CF")
    if vis is None or op is None or fill is None:
        skip("H3 carrier_visibility_and_fill", "the carrier's visibility / opacity / fill did not decode")
    else:
        if vis != "visible":
            problem("carrier_visibility_and_fill",
                    "the carrier's effective `visibility` is %s, so the title text is not painted" % vis)
        else:
            try:
                opacity = float(op)
            except ValueError:
                opacity = None
            if opacity is None:
                skip("H3 carrier_visibility_and_fill", "the carrier's opacity is not a number")
            elif opacity <= 0:
                problem("carrier_visibility_and_fill",
                        "the carrier's effective opacity is %g, so the title text is not painted" % opacity)
            else:
                try:
                    alpha = float(fill)
                except ValueError:
                    alpha = None
                if alpha is None:
                    skip("H3 carrier_visibility_and_fill", "the carrier's fill alpha is not a number")
                elif alpha <= 0:
                    problem("carrier_visibility_and_fill",
                            "the carrier's text fill is fully transparent (alpha 0); a title drawn that "
                            "way needs a `TITLE_ALLOW` entry naming the shell and the rule")

    # H4 all_visible_text_nodes_font_size — the probe names one carrier, but the subtitle-size decoy
    # trick lives in the nodes it did not name.
    if nodes is None:
        skip("H4 all_visible_text_nodes_font_size", "the node list did not decode")
    elif table_size is None:
        skip("H4 all_visible_text_nodes_font_size", "no recorded size to compare the nodes with")
    else:
        shown = [n for n in nodes if isinstance(n, dict) and n.get("v")]
        if not shown:
            problem("all_visible_text_nodes_font_size",
                    "no visible text node is left in the `h1` subtree, so the title draws nothing")
        else:
            odd = [n for n in shown if n.get("s") is None or abs(n["s"] - table_size) > 0.01]
            if odd:
                problem("all_visible_text_nodes_font_size",
                        "%d of %d visible text node(s) draw at %s while the table records %gpx: %s"
                        % (len(odd), len(shown),
                           " ".join(str(n.get("s")) for n in odd), table_size,
                           " ".join("%s@%s" % (n.get("t"), n.get("s")) for n in odd)))

    # H5 text_shadow_title — transparent fill plus a shadow paints the title with the shadow, which no
    # table holds. A shadow over an opaque fill is not a red, but it is not verified either.
    shadow = probe_text(record, "TS", "none")
    fill_alpha = None
    try:
        fill_alpha = float(fill)
    except (TypeError, ValueError):
        fill_alpha = None
    if shadow == "none":
        pass
    elif fill_alpha is None:
        skip("H5 text_shadow_title", "the title uses `text-shadow` but its fill alpha is unknown")
    elif fill_alpha <= 0:
        problem("text_shadow_title",
                "the title fill is transparent and `text-shadow` is %s — the visible glyph is the "
                "shadow at a size and weight no table records" % shadow)
    else:
        skip("H5 text_shadow_title", "`text-shadow` %s over an opaque fill is not verified" % shadow)

    # H6 font_size_adjust_none / H7 webkit_text_size_adjust — two properties that change the drawn
    # glyph without changing `font-size`.
    adjust = probe_text(record, "FSA", "UNDEF")
    if adjust in ("", "UNDEF"):
        skip("H6 font_size_adjust_none", "`font-size-adjust` is not readable in this Chrome")
    elif adjust != "none":
        problem("font_size_adjust_none",
                "`font-size-adjust` is %s, so the x-height differs from the size the table records"
                % adjust)

    sizes = probe_text(record, "WTS", "")
    holders = [value for value in sizes.split(",") if value != ""]
    if not holders:
        skip("H7 webkit_text_size_adjust", "`-webkit-text-size-adjust` is not readable in this Chrome")
    else:
        odd = [value for value in holders if value not in ("auto", "100%")]
        if odd:
            problem("webkit_text_size_adjust",
                    "`-webkit-text-size-adjust` is %s; the drawn size goes through the text-autosizing "
                    "path" % " ".join(sorted(set(odd))))

    # H8 ancestor_transform_zoom — the existing TF / ZM fields read the carrier only, so a scaled
    # ancestor above it is invisible to them.
    ancestors = probe_json(record, "ANC")
    if ancestors is None:
        skip("H8 ancestor_transform_zoom", "the ancestor scan did not decode")
    elif ancestors:
        problem("ancestor_transform_zoom",
                "%d ancestor(s) scale the title: %s" % (len(ancestors), " | ".join(ancestors)))

    return problems


def computed_title_drift(manifest, update=False, only=None):
    """Compare the drawn sizes with the table, or write the table when it is asked to.

    `only` narrows the measurement to a set of shell files: the full run measures 45 shells and costs
    about 2.7 minutes, which is too slow for pre-push, so that layer passes the shells a change touched
    and pre-release runs the whole set. A subset update merges into the table instead of rewriting it.
    """
    measured = [m for m in manifest if only is None or m["shell"] in only]
    records = computed_title_map(measured)
    none = [s for s, v in records.items() if v is None]
    sizes = {s: (float(v["H1PX"][:-2]) if v.get("H1PX", "").endswith("px") else None)
             for s, v in records.items() if v is not None}
    if update:
        merged = {}
        if only is not None and os.path.exists(H1_COMPUTED):
            merged = {row[0]: row[1] for row in
                      json.load(open(H1_COMPUTED, encoding="utf-8"))["shells"]}
        for shell in records:
            merged[shell] = sizes.get(shell)
        rows = [[s, merged[s]] for s in sorted(merged)]
        text = json.dumps(
            {"method": "chrome: the deepest element inside `h1` that carries text, its computed "
                       "font-size; transform / zoom / line-box are asserted live and never stored",
             "shells": rows}, indent=1) + "\n"
        open(H1_COMPUTED, "w", encoding="utf-8", newline="\n").write(text)
        print("computed title table written: %d shells%s"
              % (len(rows), " (merged a %d-shell subset)" % len(records) if only is not None else ""))
        return [], []
    if not os.path.exists(H1_COMPUTED):
        return ["%s is missing; run --computed --update to write it" % os.path.basename(H1_COMPUTED)], []
    table = {row[0]: row[1] for row in json.load(open(H1_COMPUTED, encoding="utf-8"))["shells"]}

    problems = []
    unmeasured = []
    for shell in sorted(records):
        record = records[shell]
        if record is None:
            if table.get(shell) is not None:
                problems.append("%s is recorded at %gpx but the shell has no `h1` to draw it"
                                % (shell, table[shell]))
            continue
        got = sizes.get(shell)
        if shell not in table:
            problems.append("%s is not in the computed table" % shell)
        elif got != table[shell]:
            problems.append("%s paints the title text at %spx; the table records %spx"
                            % (shell, got, table[shell]))
        problems.extend(title_geometry_problems(shell, record, unmeasured))
        problems.extend(title_text_problems(shell, record, table.get(shell), unmeasured))
    counts = {}
    for value in sizes.values():
        counts[value] = counts.get(value, 0) + 1
    carriers = sorted({v.get("CN") for v in records.values() if v})
    print("computed title: %s over %d shells%s"
          % (", ".join("%gpx x%d" % (v, counts[v]) for v in sorted(
              (k for k in counts if k is not None), reverse=True)), len(records),
          "" if not none else " (no h1: " + " ".join(none) + ")"))
    print("computed geometry: %d shell(s) checked for transform / zoom / whole-line text box, carrier %s%s"
          % (len([s for s, v in records.items() if v]), " ".join(carriers) or "-",
             "" if not unmeasured else "; not measurable: " + " ".join(unmeasured)))
    print("computed assertions: %d shell(s) judged by H1-H8, %d could not run"
          % (len([s for s, v in records.items() if v]), len(unmeasured)))


    return problems, unmeasured


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true", help="compare with the shipped frames")
    ap.add_argument("--only", nargs="*", default=None, help="frame names to render")
    ap.add_argument("--out", default=None, help="output directory (default: a temp dir)")
    ap.add_argument("--computed", action="store_true",
                    help="recompute the drawn h1 size per shell (slow; never part of --check)")
    ap.add_argument("--update", action="store_true", help="with --computed: rewrite the table")
    args = ap.parse_args()

    manifest = json.load(open(os.path.join(TPL, "manifest.json"), encoding="utf-8"))
    if args.computed:
        only = None
        if args.only:
            wanted = set(args.only)
            picked = [m for m in manifest if m["png"] in wanted]
            if len(picked) != len(wanted):
                raise SystemExit("unknown frame in --only")
            only = {m["shell"] for m in picked}
            print("computed subset: %d shell(s) %s"
                  % (len(only), " ".join(sorted(only))))
        bad, unmeasured = computed_title_drift(manifest, update=args.update, only=only)
        for line in bad:
            print(line)
        code = computed_exit_code(bad, unmeasured)
        if unmeasured:
            # The same rule the --check path states for a skipped check: an assertion that could not
            # run is not a pass. 2 and not 1, because an absent assertion and a fired assertion are
            # different failures — neither of them is green, and 1 wins when both happen.
            print("%d title assertion(s) could not run: %s"
                  % (len(unmeasured), " | ".join(unmeasured)))
        return code
    started = time.time()
    # Checks that could not run at all. A skipped check is not a pass (it must never be reported as
    # one), so it turns the exit code into 2 even when every check that did run is green.
    skipped = []
    if args.check:
        if not os.path.exists(THEME_RS):
            skipped.append("tokens")
        token_bad = token_drift()
        if token_bad:
            for line in token_bad:
                print(line)
            print("%d constant(s) disagree between gpui/tokens.rs and app/src/theme.rs; "
                  "make the tables agree before comparing pixels" % len(token_bad))
            return 1
        literal_bad = detail_title_drift()
        if literal_bad:
            for line in literal_bad:
                print(line)
            print("%d detail-title problem(s); each `.dhead h2` rule in the shells must carry its "
                  "token's written size, last declaration winning" % len(literal_bad))
            return 1
        pin_bad = selector_pin_drift(manifest)
        if pin_bad:
            for line in pin_bad:
                print(line)
            print("%d pinned-selector problem(s): the shells and the pinned tokens must "
                  "write the same numbers" % len(pin_bad))
            return 1
        group_bad = pin_value_group_drift(manifest)
        if group_bad:
            for line in group_bad:
                print(line)
            print("%d multi-value row problem(s): every value in the row names its shells, and the "
                  "shells must draw exactly those" % len(group_bad))
            return 1
        font_record = font_drift()
        if font_record:
            recorded, count, now = font_record
            print("fonts.json records %s file(s) / %s, assets/fonts holds %d file(s) / %s"
                  % (recorded.get("count"), recorded.get("sha256_12"), count, now))
            print("the font set changed since the frames were rendered; re-subset, re-render the "
                  "frames and update `templates/fonts.json`")
            return 1
        digest_bad, cross_bad = input_drift()
        if not os.path.isdir(APP_ASSETS):
            # Loud, never silent: without the app tree the copies cannot be compared, and a silent
            # skip would report green on a check that did not run. The warning stays for humans, but
            # the exit code is what a gate reads, so the skip is recorded in `skipped` as well.
            print("warning: app tree not found at %s; cross-tree comparison skipped, inputs.json "
                  "only proves the copies are unchanged" % APP_ASSETS)
            skipped.append("cross-tree")
        if digest_bad:
            recorded, count, now, changed, per_file = digest_bad
            old = recorded.get("files") or {}
            for rel in changed:
                print("%-34s recorded %s, now %s" % (rel, old.get(rel, "absent"), per_file.get(rel, "absent")))
            print("inputs.json records %s file(s) / %s, gpui/ holds %d file(s) / %s"
                  % (recorded.get("count"), recorded.get("sha256_12"), count, now))
            print("an input changed without refreshing `templates/inputs.json`")
            return 1
        if cross_bad:
            for rel, design_sha, app_sha, design_mt, app_mt in cross_bad:
                print("%-34s design %s (%s)  app %s (%s)" % (rel, design_sha, design_mt, app_sha, app_mt))
            print("%d design-side copy(ies) differ from the shipped app tree; copy the app file over "
                  "or regenerate it, then re-render the frames" % len(cross_bad))
            return 1
        shape = manifest_shape(manifest)
        for problem in shape:
            print(problem)
        if shape:
            print("%d structural problem(s) in templates/; fix the shells, manifest.json and "
                  "placeholders.json before comparing pixels" % len(shape))
            return 1
    if args.only:
        wanted = set(args.only)
        manifest = [m for m in manifest if m["png"] in wanted]
        if len(manifest) != len(wanted):
            raise SystemExit("unknown frame in --only")
    out = args.out or tempfile.mkdtemp(prefix="banape-frames-", dir=r"A:\tmp")
    os.makedirs(out, exist_ok=True)

    if args.check:
        drift = manifest_drift(manifest)
        for shell, png, recorded, now in drift:
            print("%-28s %-26s recorded %s, shell is %s" % (png, shell, recorded, now))
        if drift:
            print("%d shell(s) changed but manifest.json was not refreshed; "
                  "re-render those frames and update `shell_sha256_12`" % len(drift))
            return 1
    check_seconds = time.time() - started

    bad = 0
    render_started = time.time()
    for entry in manifest:
        shell = entry["shell"]
        loc = entry["locale"]
        w, h = entry["viewport"]
        src = open(os.path.join(TPL, shell), encoding="utf-8").read()
        filled = expand(src, values_for(loc), shell)
        tmp_html = os.path.join(out, shell.replace(".html", "-filled.html"))
        with open(tmp_html, "w", encoding="utf-8", newline="\n") as fh:
            fh.write(filled)
        png = os.path.join(out, entry["png"])
        if os.path.exists(png):
            os.remove(png)
        shoot(tmp_html, png, w, h)
        if not os.path.exists(png):
            print("%-28s render failed" % entry["png"])
            bad += 1
            continue
        if args.check:
            ship = os.path.join(HERE, entry["png"])
            a = Image.open(ship).convert("RGB")
            b = Image.open(png).convert("RGB")
            if a.size != b.size:
                print("%-28s size %s vs %s" % (entry["png"], a.size, b.size))
                bad += 1
                continue
            d = ImageChops.difference(a, b)
            n = sum(1 for p in d.convert("L").tobytes() if p)
            if n:
                print("%-28s diff %d bbox %s" % (entry["png"], n, d.getbbox()))
                bad += 1
            else:
                print("%-28s diff 0" % entry["png"])
    render_seconds = time.time() - render_started
    note = (", %s SKIPPED" % " + ".join(skipped)) if skipped else ""
    print("%d frame(s), %d problem(s)%s, out %s" % (len(manifest), bad, note, out))
    if args.check:
        print("check %.1f s (tokens, title literals, selector pins, value groups, font, inputs, "
              "cross-tree, manifest) / render %.1f s (%d frame)"
              % (check_seconds, render_seconds, len(manifest)))
    if bad:
        return 1
    if skipped:
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
