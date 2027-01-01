"""Self-test for the `--computed` title probe: the parse cap, H1-H8, and the exit-code order.

No Chrome, no templates: every case is a synthetic probe record shaped exactly like the one `H1_PROBE`
writes, so a rule can be exercised without rendering a frame. Run it from the repository root:

    python scripts/test_title_probe.py

The rules live in `design/gpui/render.py`, which is the only copy of them and is imported from there;
this file carries cases, never a second keyword. It finishes in under a second, starts no browser and
reads no network, so it belongs to the pre-commit tier.

Exit 0 when every case holds, 1 when one does not. Each assertion is exercised twice: once on a
record that must pass, once on a record it must catch — and when a rule cannot see the drawing it
must land in `unmeasured`, never in the passing side.
"""
import json
import sys
from pathlib import Path
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "design" / "gpui"))

import render  # noqa: E402  (the path has to be set before the only copy of the rules is imported)


def enc(value):
    """A probe field the way H1_PROBE writes it: JSON, then URL-encoded."""
    return quote(json.dumps(value), safe="")


def base_record():
    """A clean drawn title: `h1` carries the text, at the recorded size, with nothing hidden."""
    def pseudo():
        box = {"c": "none", "n": 40, "w": None, "h": None}
        return {"fl": 40, "fln": 40, "b": dict(box), "a": dict(box)}

    return {
        "H1PX": "40px", "HPX": "40px", "TF": "none", "ZM": "1", "DP": "block",
        "LH": "48.8px", "CH": "48.80", "CW": "300.00", "HH": "48.80", "CN": "h1.-",
        "VIS": "visible", "OP": "1", "CF": "1", "TS": "none", "FSA": "none",
        "WTS": "auto", "ANC": enc([]),
        "NODES": enc([{"t": "h1/-", "s": 40, "v": 1, "fl": 40, "fln": 40}]),
        "PSE": enc({"h": pseudo(), "c": pseudo()}),
    }


def judge(record, table_size=40):
    unmeasured = []
    problems = render.title_text_problems("a02-hover.html", record, table_size, unmeasured)
    return problems, unmeasured


def mutated(**changes):
    record = base_record()
    record.update(changes)
    return record


def pseudo_with(**changes):
    """The `PSE` field with parts replaced, keeping the rest of a clean title."""
    record = base_record()
    block = render.probe_json(record, "PSE")
    for key, value in changes.items():
        if key in ("fl", "fln"):
            block["h"][key] = value
            block["c"][key] = value
        else:
            block["h"][key] = value
    return mutated(PSE=enc(block))


CASES = [
    # name, record, expected assertion names in problems, expected assertion names in unmeasured
    ("clean title passes", base_record(), [], []),
    ("H1 first-letter at 30px", pseudo_with(fl=30), ["pseudo_text_font_size"], []),
    ("H1 first-line at 30px", pseudo_with(fln=30), ["pseudo_text_font_size"], []),
    ("H1 undecodable block", mutated(PSE="not-json"), [], ["pseudo_text_font_size",
                                                            "pseudo_generated_content_visible"]),
    ("H2 generated content draws text",
     pseudo_with(b={"c": '"BanaPE"', "n": 30, "w": 50, "h": 40}),
     ["pseudo_generated_content_visible"], []),
    ("H2 generated box unreadable", pseudo_with(b=None), [],
     ["pseudo_generated_content_visible"]),
    ("H3 carrier hidden", mutated(VIS="hidden"), ["carrier_visibility_and_fill"], []),
    ("H3 carrier opacity zero", mutated(OP="0"), ["carrier_visibility_and_fill"], []),
    ("H3 carrier fill transparent", mutated(CF="0"), ["carrier_visibility_and_fill"], []),
    ("H3 opacity not a number", mutated(OP="x"), [],
     ["carrier_visibility_and_fill"]),
    ("H4 later visible node at 30px",
     mutated(NODES=enc([{"t": "span/decoy", "s": 40, "v": 0},
                        {"t": "span/real", "s": 30, "v": 1}])),
     ["all_visible_text_nodes_font_size"], []),
    ("H4 no visible node at all",
     mutated(NODES=enc([{"t": "span/decoy", "s": 40, "v": 0}])),
     ["all_visible_text_nodes_font_size"], []),
    ("H4 node list undecodable", mutated(NODES="{}broken"), [],
     ["all_visible_text_nodes_font_size"]),
    ("H5 shadow over transparent fill",
     mutated(TS="rgba(0, 0, 0, 0.2) 0px 0px 0px", CF="0"),
     ["text_shadow_title", "carrier_visibility_and_fill"], []),
    ("H5 shadow over opaque fill is unmeasured",
     mutated(TS="rgba(0, 0, 0, 0.2) 0px 0px 0px"), [], ["text_shadow_title"]),
    ("H6 font-size-adjust 0.5", mutated(FSA="0.5"), ["font_size_adjust_none"], []),
    ("H6 font-size-adjust unreadable", mutated(FSA="UNDEF"), [], ["font_size_adjust_none"]),
    ("H7 text-size-adjust 120%", mutated(WTS="auto,120%"), ["webkit_text_size_adjust"], []),
    ("H7 text-size-adjust unreadable", mutated(WTS=""), [], ["webkit_text_size_adjust"]),
    ("H8 ancestor scaled",
     mutated(ANC=enc(["main matrix(1.1, 0, 0, 1.1, 0, 0) -"])),
     ["ancestor_transform_zoom"], []),
    ("H8 ancestor scan undecodable", mutated(ANC="[]]"), [], ["ancestor_transform_zoom"]),
    ("no recorded size falls back to the drawn size", base_record(), [], []),
]


def run_cases():
    failures = []
    for name, record, want_problems, want_unmeasured in CASES:
        table_size = None if name.startswith("no recorded size") else 40
        problems, unmeasured = judge(record, table_size)
        names = " ".join(problems)
        skipped = " ".join(unmeasured)
        for want in want_problems:
            if want not in names:
                failures.append("%s: expected a `%s` problem, printed: %s" % (name, want, names or "-"))
        for want in want_unmeasured:
            if want not in skipped:
                failures.append("%s: expected `%s` to be unmeasured, printed: %s"
                                % (name, want, skipped or "-"))
        if not want_problems and not want_unmeasured and (problems or unmeasured):
            failures.append("%s: expected a clean pass, printed: %s %s"
                            % (name, names, skipped))
        print("%-46s problems=%d unmeasured=%d" % (name, len(problems), len(unmeasured)))
    return failures


def run_comment_media():
    """A commented-out `@media` block is not a rule: the mask is read after comments are blanked."""
    failures = []
    block = "@media (max-width:900px){\n.sel{height:36px}\n}"
    live = "<style>\n" + block + "\n.sel{height:38px}\n</style>"
    dead = [
        "<style>\n<!-- " + block + " -->\n.sel{height:38px}\n</style>",
        "<style>\n/* " + block + " */\n.sel{height:38px}\n</style>",
        # An unbalanced `{` inside a comment once paired with the live rule after it and hid it.
        "<style>\n/* @media (max-width:900px){ */\n.sel{height:36px}\n</style>",
    ]
    for text in dead:
        masks = render.media_masks(text)
        if masks:
            failures.append("commented media: a mask survived a comment: %r" % (masks,))
    print("%-46s %s" % ("commented `@media` masks nothing",
                        "ok" if not failures else "FAILED"))

    masks = render.media_masks(live)
    if not masks:
        failures.append("live media: no mask was produced, so this pair proves nothing")
    else:
        body = live.split("\n").index(".sel{height:36px}") + 1
        after = live.split("\n").index(".sel{height:38px}") + 1
        if not render.media_masked(masks, body, 0):
            failures.append("live media: the rule inside the breakpoint is not masked")
        if render.media_masked(masks, after, 0):
            failures.append("live media: the rule after the breakpoint was masked")
    print("%-46s %s" % ("live `@media` still masks",
                        "ok" if not failures else "FAILED"))
    return failures


def run_parse_cap():
    """The 400-character cap is gone: a long probe must arrive whole, field for field."""
    failures = []
    long_tail = "A" * 900
    dom = "<title>H1PX=40px|NODES=%s|TAIL=%s</title>" % (enc([{"t": "h1/-", "s": 40, "v": 1}]), long_tail)
    record = render.parse_probe(dom)
    if record is None or "TAIL" not in record:
        failures.append("parse cap: the long probe did not parse")
    elif len(record["TAIL"]) != len(long_tail):
        failures.append("parse cap: TAIL came back %d characters, not %d"
                        % (len(record["TAIL"]), len(long_tail)))
    if record and render.probe_json(record, "NODES") != [{"t": "h1/-", "s": 40, "v": 1}]:
        failures.append("parse cap: the JSON field after a 900-character field did not survive")
    if len(dom) <= 400:
        failures.append("parse cap: the test string is not longer than the old cap")
    if render.parse_probe("<title>H1=none</title>") is not None:
        failures.append("parse cap: `H1=none` must read as a shell with no `h1`")
    if render.parse_probe("<title>something else</title>") != {}:
        failures.append("parse cap: a page with no probe title must read as an empty record")
    print("%-46s %s" % ("parse cap on a %d-character probe" % len(dom),
                        "ok" if not failures else "FAILED"))
    return failures


def run_exit_codes():
    failures = []
    for problems, unmeasured, want in ((["p"], [], 1), ([], ["u"], 2), ([], [], 0),
                                       (["p"], ["u"], 1)):
        got = render.computed_exit_code(problems, unmeasured)
        if got != want:
            failures.append("exit code for problems=%r unmeasured=%r: got %d want %d"
                            % (problems, unmeasured, got, want))
    print("%-46s %s" % ("exit code 1 > 2 > 0", "ok" if not failures else "FAILED"))
    return failures


def main():
    failures = run_cases() + run_comment_media() + run_parse_cap() + run_exit_codes()
    print()
    if failures:
        for line in failures:
            print("FAIL " + line)
        print("%d failure(s)" % len(failures))
        return 1
    print("all title-probe cases passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
