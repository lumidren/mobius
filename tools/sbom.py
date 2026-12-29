"""Write a CycloneDX 1.5 software bill of materials for Mobius.

    py -3.12 tools/sbom.py            writes docs/sbom.cdx.json
    py -3.12 tools/sbom.py --check    exits 1 if the committed file is out of date

The bill is short on purpose: the Python platform uses the standard library
only and the Rust core has no crates, so the only components are Mobius'
own two parts and the two toolchains. The check fails if a dependency is
ever added to core/Cargo.lock without this file being regenerated.
"""
from __future__ import annotations

import json
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs" / "sbom.cdx.json"


def build() -> dict:
    cargo = tomllib.loads((ROOT / "core" / "Cargo.toml").read_text(encoding="utf-8"))["package"]
    lock = tomllib.loads((ROOT / "core" / "Cargo.lock").read_text(encoding="utf-8"))
    crates = [p for p in lock.get("package", []) if p["name"] != cargo["name"]]
    version = re.search(r'"version": "([^"]+)"', (ROOT / "mobius" / "api" / "routes_core.py").read_text(encoding="utf-8"))
    components = [
        {"type": "application", "bom-ref": "mobius", "name": "mobius", "version": version.group(1) if version else "1.0.0",
         "description": "Red, Blue and GRC platform (Python 3.12, standard library only)"},
        {"type": "application", "bom-ref": "mobius-core", "name": cargo["name"], "version": cargo["version"],
         "description": cargo["description"], "licenses": [{"license": {"id": cargo.get("license", "MIT")}}]},
        {"type": "platform", "bom-ref": "cpython", "name": "CPython", "version": "3.12"},
        {"type": "platform", "bom-ref": "rust", "name": "Rust toolchain", "version": f">= {cargo.get('rust-version', '1.88')}"},
    ]
    for c in crates:   # empty today; listed automatically if one is ever added
        components.append({"type": "library", "bom-ref": f"crate:{c['name']}", "name": c["name"], "version": c["version"],
                           "purl": f"pkg:cargo/{c['name']}@{c['version']}"})
    return {
        "bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
        "metadata": {"component": {"type": "application", "name": "mobius", "bom-ref": "mobius"}},
        "components": components,
        "dependencies": [
            {"ref": "mobius", "dependsOn": ["cpython", "mobius-core"]},
            {"ref": "mobius-core", "dependsOn": ["rust"] + [f"crate:{c['name']}" for c in crates]},
        ],
    }


def main() -> None:
    text = json.dumps(build(), indent=2) + "\n"
    if "--check" in sys.argv:
        current = OUT.read_text(encoding="utf-8") if OUT.exists() else ""
        if current != text:
            sys.exit("docs/sbom.cdx.json is out of date: run py -3.12 tools/sbom.py")
        print("SBOM up to date:", len(build()["components"]), "components, third-party:",
              sum(c["type"] == "library" for c in build()["components"]))
        return
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print("wrote", OUT)


if __name__ == "__main__":
    main()
