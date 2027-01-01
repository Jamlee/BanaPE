"""Mirror the app tree's authored assets into the design tree, byte for byte.

Scope is exactly the files the design tree has no generator for:

  assets/i18n/{en,zh-CN,ja,ko,ru}.json
  assets/components.json   (exported from the Vue v14 working tree, read-only)
  assets/icons.json

`build-steps-three-state.json` is excluded on purpose: `build_steps.py` generates it, and one
file may only have one writer. The app tree is the authority for the files above — it ships to
the user, so the copy the design frames read must be the copy the application shows.

    python gpui/sync_app_assets.py            # copy, report each file
    python gpui/sync_app_assets.py --check    # report only, exit 2 when anything differs
"""

from __future__ import annotations

import argparse
import hashlib
import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
APP_ASSETS = os.path.join(os.path.dirname(os.path.dirname(HERE)), "app", "assets")

MIRRORED = [
    "i18n/en.json",
    "i18n/zh-CN.json",
    "i18n/ja.json",
    "i18n/ko.json",
    "i18n/ru.json",
    "components.json",
    "icons.json",
]


def digest(path: str) -> str:
    with open(path, "rb") as fh:
        return hashlib.sha256(fh.read()).hexdigest()[:12].upper()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true", help="report differences, change nothing")
    args = ap.parse_args()

    if not os.path.isdir(APP_ASSETS):
        print("app tree not found at %s; nothing to mirror" % APP_ASSETS)
        return 2

    differs = 0
    for rel in MIRRORED:
        src = os.path.join(APP_ASSETS, rel)
        dst = os.path.join(HERE, "assets", rel)
        if not os.path.exists(src):
            print("%-24s missing in the app tree" % rel)
            return 2
        if os.path.exists(dst) and digest(dst) == digest(src):
            print("%-24s up to date  %s" % (rel, digest(src)))
            continue
        differs += 1
        if args.check:
            now = digest(dst) if os.path.exists(dst) else "absent"
            print("%-24s differs     app %s, design %s" % (rel, digest(src), now))
            continue
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.copyfile(src, dst)
        print("%-24s copied      %s  %d B" % (rel, digest(src), os.path.getsize(dst)))

    if args.check and differs:
        print("%d file(s) would change; run without --check to mirror them" % differs)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
