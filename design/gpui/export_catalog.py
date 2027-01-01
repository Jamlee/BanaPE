"""Export the 87-leaf component catalog from the retired Vue app into assets/components.json.

The GPUI rewrite drops App.vue, but the component tree, presets and per-component
feature bullets only exist there. This script reads the v14 working tree read-only
and writes one JSON file next to the other design assets.

Usage:

    python export_catalog.py [path/to/App.vue] [path/to/out.json]
"""

import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
DEFAULT_SRC = Path("A:/code/BanaPE/src/App.vue")
DEFAULT_OUT = HERE / "assets" / "components.json"


def block(text: str, start_marker: str, end_marker: str) -> str:
    start = text.index(start_marker) + len(start_marker)
    end = text.index(end_marker, start)
    return text[start:end]


def parse_component_data(src: str) -> list[dict]:
    body = block(src, "const componentData = reactive([", "\n])")
    row = re.compile(
        r"\{\s*id:\s*'([^']+)',\s*name:\s*'([^']*)',\s*category:\s*'([^']+)',\s*"
        r"desc:\s*'([^']*)',\s*enabled:\s*(true|false)\s*\}"
    )
    items = []
    for m in row.finditer(body):
        items.append(
            {
                "id": m.group(1),
                "source_name": m.group(2),
                "category": m.group(3),
                "source_desc": m.group(4),
                "default_enabled": m.group(5) == "true",
            }
        )
    return items


def parse_string_list(raw: str) -> list[str]:
    return re.findall(r"'([^']*)'", raw)


def parse_simple_map(src: str, name: str) -> dict[str, str]:
    body = block(src, f"const {name} = {{", "\n}")
    return dict(re.findall(r"(\w+):\s*'([^']*)'", body))


def parse_feature_map(src: str) -> dict[str, list[str]]:
    body = block(src, "const componentFeatures = {", "\n}")
    result = {}
    for m in re.finditer(r"(\w+):\s*\[([^\]]*)\]", body):
        result[m.group(1)] = re.findall(r"'((?:[^'\\]|\\.)*)'", m.group(2))
    return result


def parse_category_order(src: str) -> list[str]:
    body = block(src, "const categoryGroups = [", "\n]")
    return re.findall(r"key:\s*'([^']+)'", body)


def parse_presets(src: str, default_ids: list[str]) -> list[dict]:
    body = block(src, "const PRESET_DEFS = [", "\n]\n")
    presets = []
    for m in re.finditer(r"\{\s*id:\s*'([^']+)',(.*?)\n  \},", body, re.S):
        pid, rest = m.group(1), m.group(2)
        fields = dict(re.findall(r"(\w+):\s*'([^']*)'", rest))
        recommended = re.search(r"recommended:\s*(true|false)", rest)
        before_highlights = rest.split("highlights:")[0]
        ids_expr = before_highlights[before_highlights.index("ids:") + 4:].strip().rstrip(",").strip()
        if "DAILY_IDS" in ids_expr and "new Set" in ids_expr:
            extra = re.findall(r"'([^']+)'", ids_expr)
            ids = list(dict.fromkeys(default_ids + extra))
        elif ids_expr == "DAILY_IDS":
            ids = list(default_ids)
        else:
            ids = re.findall(r"'([^']+)'", ids_expr)
        hl = re.search(r"\n    highlights:\s*\[([^\]]*)\]", rest, re.S)
        presets.append(
            {
                "id": pid,
                "name_key": fields["nameKey"],
                "desc_key": fields["descKey"],
                "icon": fields["icon"],
                "recommended": recommended.group(1) == "true",
                "ids": ids,
                "highlights": parse_string_list(hl.group(1)) if hl else [],
            }
        )
    return presets


def subgroup_of(item: dict, order: list[str], prefix: dict[str, str]) -> str | None:
    if item["category"] != "components_system":
        return None
    for key in order:
        if key != "core" and item["id"].startswith(prefix[key]):
            return key
    return "core"


def main() -> int:
    src_path = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_SRC
    out_path = Path(sys.argv[2]) if len(sys.argv) > 2 else DEFAULT_OUT
    src = src_path.read_text(encoding="utf-8")

    components = parse_component_data(src)
    cat_icons = parse_simple_map(src, "CATEGORY_ICONS")
    comp_icons = parse_simple_map(src, "COMPONENT_ICONS")
    features = parse_feature_map(src)
    category_order = parse_category_order(src)
    subgroup_order = re.search(r"const SUBGROUP_ORDER = \[([^\]]*)\]", src).group(1)
    subgroup_order = parse_string_list(subgroup_order)
    subgroup_prefix = dict(
        re.findall(r"(\w+):\s*'([^']*)'", re.search(r"const SUBGROUP_PREFIX = \{([^}]*)\}", src).group(1))
    )
    wim_source = parse_simple_map(src, "getWimSource") if False else None
    wim_block = re.search(r"function getWimSource\(category\) \{\s*const map = \{([^}]*)\}", src).group(1)
    category_source = dict(re.findall(r"(\w+):\s*'([^']*)'", wim_block))

    default_ids = [c["id"] for c in components if c["default_enabled"]]
    presets = parse_presets(src, default_ids)

    for c in components:
        sub = subgroup_of(c, subgroup_order, subgroup_prefix)
        c["subgroup"] = sub
        c["icon"] = comp_icons.get(c["id"], cat_icons.get(c["category"], "box"))
        c["features_zh"] = features.get(c["id"], [])

    out = {
        "source": "A:/code/BanaPE/src/App.vue (v14 working tree, read-only export)",
        "counts": {"components": len(components), "categories": len(category_order)},
        "category_order": category_order,
        "category_icons": cat_icons,
        "category_source": category_source,
        "subgroups": {"order": subgroup_order, "prefix": subgroup_prefix, "category": "components_system"},
        "default_enabled_ids": default_ids,
        "presets": presets,
        "components": components,
    }
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(out, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    # Validation against the exported i18n tables.
    i18n_dir = HERE / "assets" / "i18n"
    ids = [c["id"] for c in components]
    print(f"components={len(components)} unique={len(set(ids))} categories={len(category_order)} "
          f"default_enabled={len(default_ids)} presets={len(presets)}")
    problems = 0
    for preset in presets:
        missing = [i for i in preset["ids"] if i not in ids]
        print(f"preset {preset['id']}: {len(preset['ids'])} ids, highlights={preset['highlights']}, unknown={missing}")
        problems += len(missing)
    for locale_file in sorted(i18n_dir.glob("*.json")):
        data = json.loads(locale_file.read_text(encoding="utf-8"))
        comps = data.get("components", {})
        no_key = [i for i in ids if i not in comps]
        empty = [i for i in ids if i in comps and not (comps[i].get("name") and comps[i].get("desc"))]
        src_diff = [c["id"] for c in components if locale_file.stem == "en" and (
            comps.get(c["id"], {}).get("name") != c["source_name"]
            or comps.get(c["id"], {}).get("desc") != c["source_desc"])]
        extra = [k for k in comps if k not in ids]
        print(f"i18n {locale_file.stem}: missing={len(no_key)} empty={len(empty)} extra={extra} diff_vs_appvue={src_diff}")
        problems += len(no_key) + len(empty) + len(extra)
    cats = {c["category"] for c in components}
    print("categories not in order:", sorted(cats - set(category_order)),
          "order entries without leaves:", sorted(set(category_order) - cats))
    no_features = [c["id"] for c in components if not c["features_zh"]]
    print("components without features_zh:", no_features)
    by_cat = {k: sum(1 for c in components if c["category"] == k) for k in category_order}
    print("leaves per category:", by_cat)
    by_sub = {k: sum(1 for c in components if c["subgroup"] == k) for k in subgroup_order}
    print("leaves per subgroup:", by_sub)
    return 1 if problems else 0


if __name__ == "__main__":
    raise SystemExit(main())
