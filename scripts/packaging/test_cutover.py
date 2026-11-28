"""Inspect actual Cargo selections and packaging entrypoints; never launch Weather."""
import json
from pathlib import Path
import re
import subprocess
import unittest

ROOT = Path(__file__).resolve().parents[2]


def cargo(*args):
    return subprocess.check_output(['cargo', *args, '--locked', '--offline'], cwd=ROOT, text=True)


class CutoverTests(unittest.TestCase):
    def test_production_and_headless_selected_closures(self):
        host = next(line.split(': ', 1)[1] for line in subprocess.check_output(
            ['rustc', '-vV'], text=True).splitlines() if line.startswith('host: '))
        for features in ['daemon', 'tui', 'gui', 'desktop']:
            with self.subTest(features=features):
                tree = cargo('tree', '-p', 'weather-app', '--no-default-features',
                             '--features', features, '--target', host,
                             '--edges', 'normal,build', '--prefix', 'none', '--format', '{p}')
                packages = {m.group(1): m.group(2) for line in tree.splitlines()
                            if (m := re.match(r'^(\S+) v(\S+)', line))}
                self.assertIn('weather-app', packages)
                self.assertNotIn('tauri', packages)
                self.assertFalse(any(name.startswith(('tauri-runtime', 'tauri-build', 'tauri-macros',
                                                      'wry', 'webkit', 'webview', 'gpui-fast'))
                                     for name in packages))
                if features in ['daemon', 'tui']:
                    self.assertFalse(any(name.startswith(('gpui', 'weather-gpui', 'weather-gui-core'))
                                         for name in packages))
                else:
                    self.assertEqual(packages['gpui-kit'], '0.10.0')
                    self.assertEqual(packages['gpui-pre'], '0.3.12')

    def test_feature_and_launcher_identity(self):
        metadata = json.loads(cargo('metadata', '--no-deps', '--format-version', '1'))
        app = next(p for p in metadata['packages'] if p['name'] == 'weather-app')
        self.assertEqual(Path(app['manifest_path']), ROOT / 'weather-app/Cargo.toml')
        self.assertEqual(app['features']['default'], ['daemon'])
        self.assertEqual(app['features']['gui'], ['dep:weather-gpui'])
        self.assertEqual(app['features']['desktop'], ['daemon', 'tui', 'gui'])
        self.assertNotIn('gui-tauri', app['features'])
        self.assertNotIn('gui-gpui', app['features'])
        self.assertNotIn('gui-fixtures', app['features']['desktop'])
        self.assertEqual([(t['name'], t['kind']) for t in app['targets']], [('weather-app', ['bin'])])
        self.assertEqual({p['version'] for p in metadata['packages'] if p['source'] is None
                          and p['name'] == 'weather-app'}, {metadata['packages'][0]['version']})

    def test_default_make_paths_and_ci_have_no_frontend_toolchain(self):
        for target in ['bundle', 'bundle-gpui', 'native-all', 'native-gui', 'native-tui', 'musl-tui']:
            result = subprocess.check_output(['make', '-n', target], cwd=ROOT, text=True)
            self.assertNotRegex(result, r'\b(bun|npm|vite)\b|tauri build|frontend-assets')
        for file in [*ROOT.glob('.github/workflows/*.yml'),
                     *ROOT.glob('.github/scripts/bundle-*')]:
            self.assertNotRegex(file.read_text(), r'\bbun\b|\bnpm\b|webkit2gtk|src-tauri')
        for file in subprocess.check_output(['git', 'ls-files', 'weather-renderer/gui'], cwd=ROOT,
                                            text=True).splitlines():
            self.assertFalse((ROOT / file).is_file(), file)
        self.assertTrue((ROOT / 'packaging/windows/nsis-hooks.nsh').is_file())


if __name__ == '__main__':
    unittest.main()
