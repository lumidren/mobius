"""Write a self-contained copy of docs/openapi.json for submission.

    py tools/bundle_openapi.py          writes docs/submission/Team_Mobius_OpenAPI.json

docs/openapi.json points at the JSON Schemas the API validates with (mobius/core/schemas). That keeps one
source of truth in the repository, but a copy uploaded on its own would have dangling references. This
script inlines the four schemas under components/schemas and rewrites the few JSON Schema forms that
OpenAPI 3.0 spells differently: a type list with "null" becomes nullable, const becomes a one-value enum,
and $id is dropped.
"""
from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SPEC = ROOT / "docs" / "openapi.json"
SCHEMAS = ROOT / "mobius" / "core" / "schemas"
OUT = ROOT / "docs" / "submission" / "Team_Mobius_OpenAPI.json"
NAMES = {"asset_profile": "AssetProfile", "finding": "Finding", "incident": "Incident", "event": "TelemetryEvent"}


def to_openapi30(node):
    if isinstance(node, list):
        return [to_openapi30(x) for x in node]
    if not isinstance(node, dict):
        return node
    out = {}
    for key, value in node.items():
        if key in ("$id", "$schema"):
            continue
        if key == "type" and isinstance(value, list):
            kinds = [k for k in value if k != "null"]
            out["type"] = kinds[0] if len(kinds) == 1 else kinds
            if "null" in value:
                out["nullable"] = True
            continue
        if key == "const":
            out["enum"] = [value]
            continue
        out[key] = to_openapi30(value)
    return out


def bundle() -> dict:
    spec = json.loads(SPEC.read_text(encoding="utf-8"))
    components = spec.setdefault("components", {}).setdefault("schemas", {})
    refs = {}
    for stem, name in NAMES.items():
        components[name] = to_openapi30(json.loads((SCHEMAS / f"{stem}.schema.json").read_text(encoding="utf-8")))
        refs[f"../mobius/core/schemas/{stem}.schema.json"] = f"#/components/schemas/{name}"

    def relink(node):
        if isinstance(node, dict):
            return {k: (refs.get(v, v) if k == "$ref" else relink(v)) for k, v in node.items()}
        if isinstance(node, list):
            return [relink(x) for x in node]
        return node

    spec = relink(spec)
    spec.setdefault("info", {})["description"] = (spec["info"].get("description", "") +
        "\n\nSelf-contained copy for submission: the JSON Schemas from mobius/core/schemas are inlined under components/schemas.").strip()
    return spec


def render() -> str:
    return json.dumps(bundle(), indent=2, ensure_ascii=False) + "\n"


if __name__ == "__main__":
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(render(), encoding="utf-8")
    print("wrote", OUT.relative_to(ROOT))
