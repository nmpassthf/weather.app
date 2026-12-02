"""Verify Cargo feature boundaries, workspace licenses, and toolchain hygiene."""
import json
from pathlib import Path
import re
import subprocess
import unittest

ROOT = Path(__file__).resolve().parents[2]


def cargo(*args):
    return subprocess.check_output(['cargo', *args, '--locked'], cwd=ROOT, text=True)


class WorkspaceBoundaryTests(unittest.TestCase):
    def test_production_and_headless_dependency_closures(self):
        host = next(
            line.split(': ', 1)[1]
            for line in subprocess.check_output(['rustc', '-vV'], text=True).splitlines()
            if line.startswith('host: ')
        )
        for features in ['daemon', 'tui', 'gui', 'desktop']:
            with self.subTest(features=features):
                tree = cargo(
                    'tree', '-p', 'weather-app', '--no-default-features',
                    '--features', features, '--target', host,
                    '--edges', 'normal,build', '--prefix', 'none', '--format', '{p}',
                )
                packages = {
                    m.group(1): m.group(2)
                    for line in tree.splitlines()
                    if (m := re.match(r'^(\S+) v(\S+)', line))
                }
                self.assertIn('weather-app', packages)
                self.assertFalse(any(
                    name.startswith(('tauri', 'wry', 'webkit', 'webview', 'gpui-fast'))
                    for name in packages
                ))
                if features in ['daemon', 'tui']:
                    self.assertFalse(any(
                        name.startswith(('gpui', 'weather-gpui', 'weather-gui-core'))
                        for name in packages
                    ))
                else:
                    self.assertEqual(packages['gpui-kit'], '0.10.0')
                    self.assertEqual(packages['gpui-pre'], '0.3.12')

    def test_all_workspace_packages_declare_license_and_clean_features(self):
        metadata = json.loads(cargo('metadata', '--no-deps', '--format-version', '1'))
        for pkg in metadata['packages']:
            self.assertEqual(pkg['license'], 'WTFPL', pkg['name'])
        app = next(p for p in metadata['packages'] if p['name'] == 'weather-app')
        self.assertEqual(
            set(app['features'].keys()),
            {'default', 'daemon', 'tui', 'gui', 'desktop'},
        )
        self.assertEqual(app['features']['default'], ['daemon'])
        self.assertEqual(app['features']['desktop'], ['daemon', 'tui', 'gui'])

    def test_make_and_ci_have_no_legacy_frontend_toolchain(self):
        for target in ['bundle', 'native-all', 'native-gui', 'native-tui', 'musl-tui']:
            result = subprocess.check_output(['make', '-n', target], cwd=ROOT, text=True)
            self.assertNotRegex(result, r'\b(bun|npm|vite)\b|tauri build|frontend-assets')
        for file in [*ROOT.glob('.github/workflows/*.yml'), *ROOT.glob('.github/scripts/bundle-*')]:
            self.assertNotRegex(file.read_text(), r'\bbun\b|\bnpm\b|webkit2gtk|src-tauri')
        self.assertTrue((ROOT / 'scripts/packaging/windows/installer.nsi').is_file())
        self.assertTrue((ROOT / 'scripts/packaging/windows/nsis-hooks.nsh').is_file())

    def test_layered_open_source_inventories_exist_and_stay_scoped(self):
        self.assertFalse((ROOT / '3rdparty').exists())
        self.assertFalse((ROOT / 'assets').exists())
        self.assertTrue((ROOT / 'weather-core/THIRD_PARTY_NOTICES.md').is_file())

        # External crate inventories are generated at compile time into OUT_DIR by build.rs;
        # no pre-generated Rust data files or Python generator scripts should live in the tree.
        self.assertFalse((ROOT / 'weather-schema/src/opensource_data.rs').exists())
        self.assertFalse((ROOT / 'weather-renderer/tui/src/about_data.rs').exists())
        self.assertFalse((ROOT / 'weather-renderer/gpui/src/licenses_data.rs').exists())
        self.assertFalse((ROOT / 'scripts/packaging/generate_license_inventories.py').exists())

        self.assertIn(
            'emit_core_inventory',
            (ROOT / 'weather-schema/build.rs').read_text(),
        )
        self.assertIn(
            'include!(concat!(env!("OUT_DIR"), "/opensource_data.rs"))',
            (ROOT / 'weather-schema/src/opensource.rs').read_text(),
        )
        self.assertIn(
            'emit_tui_inventory',
            (ROOT / 'weather-renderer/tui/build.rs').read_text(),
        )
        self.assertIn(
            'include!(concat!(env!("OUT_DIR"), "/about_data.rs"))',
            (ROOT / 'weather-renderer/tui/src/about.rs').read_text(),
        )
        self.assertIn(
            'emit_gpui_inventory',
            (ROOT / 'weather-renderer/gpui/build.rs').read_text(),
        )
        self.assertIn(
            'include!(concat!(env!("OUT_DIR"), "/licenses_data.rs"))',
            (ROOT / 'weather-renderer/gpui/src/license_view.rs').read_text(),
        )


if __name__ == '__main__':
    unittest.main()
