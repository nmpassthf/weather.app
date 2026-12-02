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
                          if p.is_file() and p.name not in {'README.md', '.DS_Store'} and not p.name.startswith('._')},
                         {entry['new'] for entry in manifest['files']})

    def test_renderer_and_packaging_use_shared_source(self):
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
        self.assertNotIn('<svg', source, 'SVG markup must live in asset directories, not inline Rust strings')
        includes = re.findall(r'include_bytes!\("([^"]+)"\)', source)
        self.assertEqual(set(includes), {
            '../../gui-assets/brand/logo.svg', '../../gui-assets/bundle-icons/128x128.png',
            '../../gui-assets/illustrations/empty-stations.svg',
            *(f'../../gui-assets/weather/{name}.svg'
              for name in ('clear', 'cloudy', 'rain', 'storm', 'snow', 'fog', 'unknown')),
            *(f'../../../assets/ui/{name}.svg'
              for name in ('theme', 'more', 'plus', 'refresh', 'warning', 'comfort', 'air')),
        })
        self.assertEqual(len(includes), len(set(includes)))
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            ignore = shutil.ignore_patterns('.DS_Store', '._*')
            shutil.copytree(ASSETS, root / 'weather-renderer/gui-assets', ignore=ignore)
            shutil.copytree(ROOT / 'assets', root / 'assets', ignore=ignore)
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



if __name__ == '__main__':
    unittest.main()
