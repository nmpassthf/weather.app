"""Shared source/build-input checks; no GUI, daemon, network or system changes."""
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / 'weather-renderer/gui-assets'


class SharedAssetsTests(unittest.TestCase):
    def test_original_bytes_and_single_source(self):
        manifest = json.loads((ROOT / 'docs/migration/evidence/shared-assets/asset-sha256.json').read_text())
        for entry in manifest['files']:
            with self.subTest(path=entry['new']):
                self.assertFalse((ROOT / entry['old']).exists())
                self.assertEqual(hashlib.sha256((ROOT / entry['new']).read_bytes()).hexdigest(),
                                 entry['sha256'])
        self.assertEqual({p.relative_to(ROOT).as_posix() for p in ASSETS.rglob('*')
                          if p.is_file() and p.name != 'README.md'},
                         {entry['new'] for entry in manifest['files']})

    def test_renderer_and_packaging_use_shared_source(self):
        ts = ROOT / 'weather-renderer/gui/src/assets.ts'
        imports = re.findall(r'from "([^"]+)\?url"', ts.read_text())
        self.assertEqual(len(imports), 13)
        for path in imports:
            self.assertTrue((ts.parent / path).resolve().is_relative_to(ASSETS))
            self.assertTrue((ts.parent / path).is_file())
        config_path = ROOT / 'weather-renderer/gui/src-tauri/tauri.conf.json'
        for path in json.loads(config_path.read_text())['bundle']['icon']:
            self.assertTrue((config_path.parent / path).resolve().is_relative_to(ASSETS))
            self.assertTrue((config_path.parent / path).is_file())
        for script, icon in [('package-macos.sh', 'icon.icns'),
                             ('package-linux.sh', '128x128@2x.png')]:
            self.assertIn(f'cp weather-renderer/gui-assets/bundle-icons/{icon} ',
                          (ROOT / 'scripts' / script).read_text())
        renderer = (ROOT / 'weather-renderer/gpui/src/lib.rs').read_text()
        self.assertIn('.with_assets(Assets)', renderer)
        self.assertIn('img(assets::LOGO)', renderer)

    def test_embedded_inputs_compile_outside_checkout_and_missing_fails(self):
        # Exercise the exact include paths, in a disposable mirror; never hide a
        # real checkout file. Production module is separately cargo-checked/tested.
        source = (ROOT / 'weather-renderer/gpui/src/assets.rs').read_text()
        includes = re.findall(r'include_bytes!\("([^"]+)"\)', source)
        self.assertEqual(set(includes), {
            '../../gui-assets/brand/logo.svg', '../../gui-assets/bundle-icons/128x128.png',
            '../../gui-assets/illustrations/empty-stations.svg',
            *(f'../../gui-assets/weather/{name}.svg'
              for name in ('clear', 'cloudy', 'rain', 'storm', 'snow', 'fog', 'unknown')),
        })
        self.assertEqual(len(includes), len(set(includes)))
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            shutil.copytree(ASSETS, root / 'weather-renderer/gui-assets')
            src = root / 'weather-renderer/gpui/src/embed.rs'
            src.parent.mkdir(parents=True)
            src.write_text('\n'.join(f'const _: &[u8] = include_bytes!("{p}");' for p in includes))
            command = ['rustc', '--crate-type', 'lib', str(src), '-o', str(root / 'embed.rlib')]
            result = subprocess.run(command, cwd=root, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            for include in includes:
                file = (src.parent / include).resolve()
                data = file.read_bytes()
                file.unlink()
                result = subprocess.run(command, cwd=root, capture_output=True, text=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn('couldn\'t read', result.stderr)
                file.write_bytes(data)

    def test_vite_shared_inputs_bundle_and_missing_file_fails(self):
        # Existing installed toolchain only; no package fetch, dev server or GUI.
        vite = ROOT / 'weather-renderer/gui/node_modules/vite/bin/vite.js'
        self.assertTrue(vite.is_file(), 'install existing locked frontend dependencies before this test')
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            gui = root / 'weather-renderer/gui'
            (gui / 'src').mkdir(parents=True)
            shutil.copytree(ASSETS, root / 'weather-renderer/gui-assets')
            shutil.copy2(ROOT / 'weather-renderer/gui/src/assets.ts', gui / 'src/assets.ts')
            (gui / 'index.html').write_text('<script type="module">import {assets} from "./src/assets.ts";'
                                          'globalThis.weatherAssets = assets;</script>')
            command = ['bun', str(vite), 'build', str(gui), '--logLevel', 'warn',
                       '--assetsInlineLimit', '0']
            result = subprocess.run(command, cwd=root, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue((gui / 'dist/index.html').is_file())
            emitted = list((gui / 'dist/assets').glob('logo-*.svg'))
            self.assertEqual(len(emitted), 1)
            self.assertEqual(emitted[0].read_bytes(), (ASSETS / 'brand/logo.svg').read_bytes())
            (root / 'weather-renderer/gui-assets/brand/logo.svg').unlink()
            result = subprocess.run(command, cwd=root, capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('Could not resolve', result.stderr)
            self.assertIn('logo.svg?url', result.stderr)


if __name__ == '__main__':
    unittest.main()
