"""Verify GPUI-scoped asset and third-party license layout, standalone SVGs, and packaging bindings."""
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
GPUI = ROOT / 'weather-renderer/gpui'
ASSETS = GPUI / 'assets'


class SharedAssetsTests(unittest.TestCase):
    def test_gpui_assets_and_licenses_are_scoped_under_gpui_not_repo_root(self):
        self.assertFalse((ROOT / 'assets').exists())
        self.assertFalse((ROOT / '3rdparty').exists())
        self.assertFalse((ROOT / 'weather-renderer/gui-assets').exists())
        self.assertFalse((ROOT / 'weather-renderer/gui').exists())
        self.assertTrue((GPUI / '3rdparty/THIRD_PARTY_NOTICES.txt').is_file())
        files = {
            p.relative_to(ROOT).as_posix()
            for p in ASSETS.rglob('*')
            if p.is_file()
            and p.name not in {'README.md', '.DS_Store'}
            and not p.name.startswith('._')
        }
        expected = {
            'weather-renderer/gpui/assets/brand/app-icon.svg',
            'weather-renderer/gpui/assets/brand/logo.svg',
            'weather-renderer/gpui/assets/illustrations/empty-stations.svg',
            *(f'weather-renderer/gpui/assets/weather/{name}.svg' for name in (
                'clear', 'cloudy', 'rain', 'storm', 'snow', 'fog', 'unknown'
            )),
            'weather-renderer/gpui/assets/bundle-icons/32x32.png',
            'weather-renderer/gpui/assets/bundle-icons/128x128.png',
            'weather-renderer/gpui/assets/bundle-icons/128x128@2x.png',
            'weather-renderer/gpui/assets/bundle-icons/icon.icns',
            'weather-renderer/gpui/assets/bundle-icons/icon.ico',
        }
        self.assertEqual(files, expected)

    def test_renderer_and_packaging_use_gpui_scoped_assets_and_notices(self):
        self.assertIn(
            'cp weather-renderer/gpui/assets/bundle-icons/icon.icns ',
            (ROOT / 'scripts/package-macos.sh').read_text(),
        )
        self.assertIn(
            'cp weather-renderer/gpui/assets/bundle-icons/128x128@2x.png ',
            (ROOT / 'scripts/package-linux.sh').read_text(),
        )
        self.assertIn(
            'weather-renderer/gpui/assets/bundle-icons/icon.ico',
            (ROOT / 'scripts/package-windows.ps1').read_text(),
        )
        for script in ('package-macos.sh', 'package-linux.sh', 'package-windows.ps1'):
            text = (ROOT / 'scripts' / script).read_text()
            self.assertIn('LICENSE', text, script)
            self.assertIn('weather-renderer/gpui/3rdparty/THIRD_PARTY_NOTICES.txt', text, script)

    def test_embedded_inputs_are_external_files_and_compile_cleanly(self):
        source = (GPUI / 'src/assets.rs').read_text()
        self.assertNotIn('<svg', source, 'SVG markup must live in weather-renderer/gpui/assets/, not inline Rust strings')
        includes = re.findall(r'include_bytes!\("([^"]+)"\)', source)
        self.assertEqual(set(includes), {
            '../assets/brand/logo.svg',
            '../assets/illustrations/empty-stations.svg',
            *(f'../assets/weather/{name}.svg'
              for name in ('clear', 'cloudy', 'rain', 'storm', 'snow', 'fog', 'unknown')),
        })
        self.assertEqual(len(includes), len(set(includes)))
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            ignore = shutil.ignore_patterns('.DS_Store', '._*')
            shutil.copytree(ASSETS, root / 'weather-renderer/gpui/assets', ignore=ignore)
            src = root / 'weather-renderer/gpui/src/embed.rs'
            src.parent.mkdir(parents=True)
            src.write_text('\n'.join(f'const _: &[u8] = include_bytes!("{p}");' for p in includes))
            command = ['rustc', '--crate-type', 'lib', str(src), '-o', str(root / 'embed.rlib')]
            result = subprocess.run(command, cwd=root, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == '__main__':
    unittest.main()
