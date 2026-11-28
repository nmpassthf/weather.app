#!/usr/bin/env python3
"""Offline legacy NSIS evidence extraction; never authorizes an installer migration.

Reads only pinned project Git objects and the project's installed, locked CLI.
A template proves generator rules, not what an already distributed EXE installed.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
LEGACY = "3e9ba8cda3f75b67742f592d5698e4f9efabf8dc"
PROJECT = "weather-renderer/gui"
# Exact boundaries in the locked CLI's embedded NSIS sources. Reject drift rather
# than recovering vaguely matching strings from an unrelated binary.
FRAGMENTS = {
    "identity": (b'!define MANUFACTURER "{{manufacturer}}"', b'Var PassiveMode'),
    "default_directory": (b'  ${If} $INSTDIR == "${PLACEHOLDER_INSTALL_DIR}"',
                          b'  !if "${INSTALLMODE}" == "both"\n    !insertmacro MULTIUSER_INIT'),
    "context": (b'!macro SetContext\n', b'!macroend'),
    "restore_directory": (b'Function RestorePreviousInstallLocation\n', b'FunctionEnd'),
    "uninstall_init": (b'Function un.onInit\n', b'FunctionEnd'),
    "upgrade": (b'  reinst_uninstall:\n', b'FunctionEnd'),
    "install": (b'Section Install\n', b'SectionEnd'),
    "uninstall": (b'Section Uninstall\n', b'SectionEnd'),
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def git_object(path):
    result = subprocess.run(["git", "show", LEGACY + ":" + path], cwd=ROOT,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if result.returncode:
        raise ValueError("required pinned Git object unavailable: " + path)
    return result.stdout


def extract(binary):
    result = {}
    for name, (start, end) in FRAGMENTS.items():
        offset = binary.find(start)
        if offset < 0:
            raise ValueError("locked CLI fragment missing: " + name)
        stop = binary.find(end, offset + len(start))
        if stop < 0 or stop - offset > 16000:
            raise ValueError("locked CLI fragment boundary invalid: " + name)
        # Include the end marker so a reviewer can inspect branch/section closure.
        data = binary[offset:stop + len(end)]
        result[name] = {"byte_offset": offset, "sha256": digest(data),
                        "text": data.decode("utf-8", errors="strict")}
    return result


def audit(config_bytes, hooks_bytes, lock_bytes, package_bytes, binary):
    config = json.loads(config_bytes)
    expected = {"productName": "Weather", "mainBinaryName": "weather.app",
                "identifier": "dev.weather.desktop"}
    for key, value in expected.items():
        if config.get(key) != value:
            raise ValueError("legacy identity mismatch: " + key)
    nsis = config["bundle"]["windows"]["nsis"]
    if nsis != {"installMode": "perMachine", "installerHooks": "nsis-hooks.nsh"}:
        raise ValueError("legacy NSIS mode/hooks mismatch")
    package = json.loads(package_bytes)
    version = package.get("version")
    if package.get("name") != "@tauri-apps/cli-darwin-arm64" or version != "2.12.6":
        raise ValueError("local CLI package identity/version mismatch")
    lock = lock_bytes.decode()
    for name in ("cli", "cli-darwin-arm64"):
        token = '"@tauri-apps/%s": ["@tauri-apps/%s@%s"' % (name, name, version)
        if token not in lock:
            raise ValueError("pinned bun.lock CLI version mismatch: " + name)
    fragments = extract(binary)
    identity = fragments["identity"]["text"]
    if '!define UNINSTKEY "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\${PRODUCTNAME}"' not in identity:
        raise ValueError("uninstall key rule mismatch")
    hooks = hooks_bytes.decode()
    hook_bodies = {}
    for name in ("PREINSTALL", "POSTINSTALL", "PREUNINSTALL", "POSTUNINSTALL"):
        match = re.search(r"!macro NSIS_HOOK_" + name + r"\n(.*?)!macroend", hooks, re.S)
        if not match:
            raise ValueError("legacy hook missing: " + name)
        hook_bodies[name] = match.group(1)
    if "--with-data" in hooks or "--all" in hooks:
        raise ValueError("data-destructive legacy hooks need separate review")
    return {
        "status": "OPEN_NOT_INSTALLER_ACCEPTANCE",
        "legacy_revision": LEGACY,
        "sources": {
            "tauri.conf.json_sha256": digest(config_bytes),
            "nsis-hooks.nsh_sha256": digest(hooks_bytes),
            "bun.lock_sha256": digest(lock_bytes),
            "local_cli_package_sha256": digest(package_bytes),
            "local_cli_native_sha256": digest(binary),
            "local_cli_version": version,
            "authentication": "Local installed package version matches pinned lock; native bytes are NOT independently authenticated against npm integrity or an old distributed EXE.",
        },
        "project_identity": expected,
        "conditional_generator_derivation": {
            "uninstall_key": "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Weather",
            "root_and_view": "perMachine: SetShellVarContext all; x64/arm64 on RunningX64: SetRegView 64 (SHCTX resolves machine context). Not an observed registry export.",
            "default_directory": "$PROGRAMFILES64\\Weather for x64/arm64 on RunningX64 ONLY if placeholder/default path; /D and RestorePreviousInstallLocation can override. Not an actual installed path.",
            "saved_directory_key": "Software\\${MANUFACTURER}\\Weather; manufacturer unresolved, do not substitute dev.weather.desktop or guess.",
            "bundle_publisher_in_config": config["bundle"].get("publisher"),
        },
        "hook_source_observations": {
            "preinstall_removal_exit_checked": 'StrCmp $0 "0"' in hook_bodies["PREINSTALL"],
            "postinstall_failure_aborts": "Abort" in hook_bodies["POSTINSTALL"],
            "preuninstall_failure_aborts": "Abort" in hook_bodies["PREUNINSTALL"],
            "remove_with_bin_not_data": "--with-bin" in hook_bodies["PREUNINSTALL"],
            "legacy_template_user_data_removal": "Uninstall template has an optional user-data removal branch under $APPDATA/$LOCALAPPDATA. Do not invoke old uninstall blindly as a migration strategy; /UPDATE and selection behavior need rendered-source/Windows verification.",
            "text": hooks,
        },
        "embedded_fragments": fragments,
        "missing_evidence": [
            "Authenticated old Windows installer EXE (0.1.4), SHA256 and build provenance linking it to the pinned source/CLI, or equivalently attributable generated installer.nsi plus its rendered definitions.",
            "Rendered MANUFACTURER/MANUPRODUCTKEY, actual Windows architecture/registry view, default and overridden InstallLocation; HKLM uninstall Weather and saved-directory key export including UninstallString/MainBinaryName/DisplayVersion/Publisher.",
            "Windows controlled fresh install/upgrade/rollback/uninstall/service-failure and occupied-file tests with config/cache preservation; this macOS extraction executes no installer or SCM operation.",
        ],
        "windows_installer_runtime": "NOT_RUN",
        "gpui_nsis_implementation": "OPEN: existing explicit entry still fails closed; no new installer generated",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dependency-dir", type=Path,
                        required=True, help="explicit archived legacy CLI directory; never installed by this script")
    args = parser.parse_args()
    if not shutil.which("git"):
        parser.exit(2, "identity audit: required tool missing: git\n")
    try:
        report = audit(
            git_object(PROJECT + "/src-tauri/tauri.conf.json"),
            git_object(PROJECT + "/src-tauri/nsis-hooks.nsh"),
            git_object(PROJECT + "/bun.lock"),
            (args.dependency_dir / "package.json").read_bytes(),
            (args.dependency_dir / "cli.darwin-arm64.node").read_bytes())
    except (OSError, ValueError, KeyError, UnicodeError) as error:
        parser.exit(2, "identity audit: " + str(error) + "\n")
    json.dump(report, sys.stdout, ensure_ascii=False, indent=2)
    print()


if __name__ == "__main__":
    main()
