#!/usr/bin/env python3
"""Offline evidence/branch-source tests; NOT NSIS compilation or Windows execution."""
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts/packaging/audit_windows_identity.py"
spec = importlib.util.spec_from_file_location("audit_windows_identity", SCRIPT)
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class WindowsIdentityAuditTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.evidence = json.loads((ROOT / "docs/migration/evidence/p6c/identity-audit.json").read_text())
        cls.config = module.git_object(module.PROJECT + "/src-tauri/tauri.conf.json")
        cls.hooks = module.git_object(module.PROJECT + "/src-tauri/nsis-hooks.nsh")
        cls.lock = module.git_object(module.PROJECT + "/bun.lock")
        cls.package = json.dumps({"name": "@tauri-apps/cli-darwin-arm64", "version": "2.12.6"}).encode()
        # Explicit synthetic binary built from captured fragments: tests extraction
        # and guard behavior, NOT authenticity of the installed/distributed CLI.
        cls.binary = b"\x00".join(f["text"].encode() for f in cls.evidence["embedded_fragments"].values())

    def audit(self, **overrides):
        values = dict(config_bytes=self.config, hooks_bytes=self.hooks,
                      lock_bytes=self.lock, package_bytes=self.package, binary=self.binary)
        values.update(overrides)
        return module.audit(**values)

    def test_normal_extraction_remains_open_not_installer_pass(self):
        report = self.audit()
        self.assertEqual(report["status"], "OPEN_NOT_INSTALLER_ACCEPTANCE")
        self.assertEqual(report["windows_installer_runtime"], "NOT_RUN")
        self.assertIn("${MANUFACTURER}", report["conditional_generator_derivation"]["saved_directory_key"])
        self.assertEqual(len(report["missing_evidence"]), 3)

    def test_wrong_product_identifier_and_binary_rejected(self):
        for key in ("productName", "identifier", "mainBinaryName"):
            config = json.loads(self.config)
            config[key] = "unrelated"
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "identity mismatch"):
                self.audit(config_bytes=json.dumps(config).encode())

    def test_wrong_install_mode_rejected(self):
        config = json.loads(self.config)
        config["bundle"]["windows"]["nsis"]["installMode"] = "currentUser"
        with self.assertRaisesRegex(ValueError, "mode/hooks mismatch"):
            self.audit(config_bytes=json.dumps(config).encode())

    def test_wrong_local_cli_and_lock_rejected(self):
        for changes in ({"package_bytes": self.package.replace(b"2.12.6", b"2.12.7")},
                        {"lock_bytes": self.lock.replace(b"@2.12.6", b"@2.12.7")}):
            with self.subTest(changes=list(changes)), self.assertRaisesRegex(ValueError, "mismatch"):
                self.audit(**changes)

    def test_missing_template_or_changed_uninstall_rule_rejected(self):
        for binary in (b"", self.binary.replace(b"Uninstall\\${PRODUCTNAME}", b"Uninstall\\different")):
            with self.subTest(size=len(binary)), self.assertRaisesRegex(ValueError, "missing|mismatch"):
                self.audit(binary=binary)

    def test_data_destructive_hook_rejected(self):
        with self.assertRaisesRegex(ValueError, "data-destructive"):
            self.audit(hooks_bytes=self.hooks + b"\n; --with-data\n")

    def test_missing_git_tool_fails_explicitly(self):
        with tempfile.TemporaryDirectory() as empty:
            result = subprocess.run([sys.executable, str(SCRIPT), "--dependency-dir", empty], cwd=empty,
                                    env={**os.environ, "PATH": empty}, capture_output=True, text=True)
        self.assertEqual(result.returncode, 2)
        self.assertIn("required tool missing: git", result.stderr)
        self.assertEqual(result.stdout, "")

    def test_missing_local_dependency_fails_explicitly(self):
        with tempfile.TemporaryDirectory() as empty:
            result = subprocess.run([sys.executable, str(SCRIPT), "--dependency-dir", empty],
                                    capture_output=True, text=True)
        self.assertEqual(result.returncode, 2)
        self.assertIn("package.json", result.stderr)
        self.assertEqual(result.stdout, "")

    def test_captured_upgrade_checks_old_uninstall_failure_before_proceeding(self):
        text = self.evidence["embedded_fragments"]["upgrade"]["text"]
        self.assertLess(text.index('ReadRegStr $R1 SHCTX "${UNINSTKEY}" "UninstallString"'),
                        text.index("ExecWait '$R1' $0", text.index("${MANUPRODUCTKEY}")))
        self.assertIn('"$R1 /UPDATE"', text)
        self.assertIn('"$R1 _?=$4"', text)
        self.assertIn("${If} $0 <> 0", text)
        self.assertIn('${OrIf} ${FileExists} "$INSTDIR\\${MAINBINARYNAME}.exe"', text)
        self.assertIn("Abort", text)

    def test_captured_uninstall_service_hook_precedes_file_and_registry_removal(self):
        text = self.evidence["embedded_fragments"]["uninstall"]["text"]
        self.assertLess(text.index("!insertmacro NSIS_HOOK_PREUNINSTALL"),
                        text.index('Delete "$INSTDIR\\${MAINBINARYNAME}.exe"'))
        self.assertLess(text.index('Delete "$INSTDIR\\${MAINBINARYNAME}.exe"'),
                        text.index('DeleteRegKey SHCTX "${UNINSTKEY}"'))
        observations = self.audit()["hook_source_observations"]
        self.assertTrue(observations["preuninstall_failure_aborts"])
        self.assertTrue(observations["postinstall_failure_aborts"])
        # Existing legacy gap is evidence, not silently repaired in the old hook.
        self.assertFalse(observations["preinstall_removal_exit_checked"])
        self.assertIn("RmDir /r", text)
        self.assertIn('"$APPDATA\\${BUNDLEID}"', text)

    def test_nsis_default_stays_closed_without_legacy_fallback(self):
        text = (ROOT / "scripts/package-windows.ps1").read_text()
        self.assertLess(text.index("if ($Format -eq 'nsis')"), text.index("cargo metadata"))
        self.assertIn("GPUI NSIS migration OPEN", text)
        wrapper = (ROOT / ".github/scripts/bundle-windows.ps1").read_text()
        self.assertIn("$env:WEATHER_RENDERER -ne 'gpui'", wrapper)
        self.assertIn("./scripts/package-windows.ps1 -Format nsis", wrapper)
        self.assertNotIn("bun run", wrapper)
        self.assertEqual((ROOT / "packaging/windows/nsis-hooks.nsh").read_bytes(), self.hooks)


if __name__ == "__main__":
    unittest.main(verbosity=2)
