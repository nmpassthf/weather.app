#!/usr/bin/env python3
"""Check the extraction preserves production bodies, locked packages and isolation."""
import hashlib
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[4]
BASELINE = "5c138814d2be4c405bf861c01e574c41b19c2e12"


def original(path):
    return subprocess.check_output(["git", "show", f"{BASELINE}:{path}"], cwd=ROOT).decode()


for module in ("config", "cache"):
    old = original(f"weather-renderer/gui/src-tauri/src/gui_{module}.rs")
    new = (ROOT / f"weather-renderer/gui-core/src/{module}.rs").read_text()
    old_body = old.split("#[cfg(test)]\nmod tests")[0].replace("pub(crate)", "pub")
    new_body = new.split("#[cfg(test)]\nmod tests")[0]
    formatted_old = subprocess.check_output(
        ["rustfmt", "--emit", "stdout", "--edition", "2024"], input=old_body.encode()
    ).decode()
    assert formatted_old.rstrip() == new_body.rstrip(), module
    print(f"{module}: production source identical after visibility and rustfmt normalization")


def external(lock):
    return [p for p in lock.split("[[package]]") if not re.search(r'\nname = "weather-(?:app|gui-core)"\n', p)]


assert external(original("Cargo.lock")) == external((ROOT / "Cargo.lock").read_text())
print("Cargo.lock: all packages except weather-app and added weather-gui-core are exactly unchanged")
for name in ("core-tree", "daemon-tui-tree"):
    tree = (ROOT / f"docs/migration/evidence/p1b/{name}.log").read_text()
    assert not re.search(r"(?:^|[ ├└│─])(?:tauri(?:-\S+)?|gpui(?:-\S+)?|wry) v", tree, re.M), name
    if name == "daemon-tui-tree":
        assert "weather-gui-core v" not in tree
    print(f"{name}: forbidden UI packages absent" + ("; gui-core absent" if name == "daemon-tui-tree" else ""))
plan_hash = hashlib.sha256((ROOT / "PLAN.md").read_bytes()).hexdigest()
assert plan_hash == "33b432a82fa1b6377d90653f40c3de29b7e061aa3db7e57c2cbefdc54859b171"
print("PLAN.md hash unchanged:", plan_hash)
print("baseline:", BASELINE)
