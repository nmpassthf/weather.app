#!/usr/bin/env python3
"""Audit the recorded active dependency tree, not metadata's optional superset."""
import csv
import hashlib
import json
import pathlib
import re
import subprocess

root = pathlib.Path(__file__).resolve().parents[3]
evidence = root / "docs/migration/evidence/p0"
metadata = json.loads((evidence / "candidate-metadata.log").read_text())
active = set(re.findall(r"([A-Za-z0-9_-]+) v([0-9][A-Za-z0-9_.+-]*)", (evidence / "candidate-runtime-tree.log").read_text()))
packages = [p for p in metadata["packages"] if (p["name"], p["version"]) in active]
with (evidence / "dependency-licenses.csv").open("w") as output:
    writer = csv.writer(output)
    writer.writerow(["package", "version", "license", "declared_rust_version", "repository"])
    writer.writerows([p["name"], p["version"], p["license"], p["rust_version"], p["repository"]]
                     for p in sorted(packages, key=lambda p: p["name"]))
notices = []
missing = []
for package in packages:
    if not package["name"].startswith("gpui"):
        continue
    found = False
    for source in sorted(pathlib.Path(package["manifest_path"]).parent.iterdir()):
        if source.is_file() and source.name.upper().startswith(("LICENSE", "NOTICE", "COPYING")):
            found = True
            destination = evidence / "licenses" / package["name"] / source.name
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes(source.read_bytes())
            notices.append({"package": package["name"], "file": str(destination.relative_to(evidence)),
                            "sha256": hashlib.sha256(source.read_bytes()).hexdigest()})
    if not found:
        missing.append(package["name"])
root_metadata = json.loads(subprocess.check_output([
    "cargo", "metadata", "--locked", "--filter-platform", "aarch64-apple-darwin", "--format-version", "1"
], cwd=root, text=True))
root_versions = {}
for package in root_metadata["packages"]:
    root_versions.setdefault(package["name"], set()).add(package["version"])
differences = [{"name": p["name"], "experiment": p["version"], "root_lock": sorted(root_versions[p["name"]])}
               for p in packages if p["name"] in root_versions and p["version"] not in root_versions[p["name"]]]
maximum = max((p["rust_version"] for p in packages if p["rust_version"]),
              key=lambda value: tuple(map(int, value.split("."))))
audit = {
    "basis": "candidate-runtime-tree.log normal/build edges for current platform; metadata alone includes inactive optional packages and is not evidence of compilation",
    "active_runtime_build_packages": len(packages),
    "gpui_family": [{k: p[k] for k in ["name", "version", "license", "rust_version"]}
                    for p in packages if p["name"].startswith("gpui")],
    "highest_declared_dependency_rust_version": maximum,
    "unknown_msrv_count": sum(p["rust_version"] is None for p in packages),
    "compiled_rustc": "1.99.1", "measured_minimum_rustc": None,
    "notices": notices, "gpui_packages_missing_notice_in_published_archive": missing,
    "notice_follow_up": "gpui-kit archive has Apache-2.0 metadata but no license file; pinned repository LICENSE fetch returned HTTP404; resolve complete notice attribution before distribution",
    "experiment_vs_root_shared_version_differences": differences,
    "no_runtime_webview": not any(p["name"] in ["wry", "tauri", "webkit2gtk", "gpui-fast", "webview2-com"] for p in packages),
}
(evidence / "dependency-audit.json").write_text(json.dumps(audit, indent=2) + "\n")
print(f"Audited {len(packages)} normal/build packages; declared MSRV max {maximum}; minimum not empirically tested; {len(differences)} shared version differences")
