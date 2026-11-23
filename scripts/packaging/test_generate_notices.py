"""Offline notice delivery tests; fixture licenses are not release notices."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('notices', Path(__file__).with_name('generate_notices.py'))
notices = importlib.util.module_from_spec(spec)
spec.loader.exec_module(notices)


class NoticesTests(unittest.TestCase):
    def test_original_text_determinism_and_missing_diagnostic(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / 'source'
            source.mkdir()
            body = b'Original fixture permission text\n'
            (source / 'LICENSE').write_bytes(body)
            package = dict(name='fixture', version='1.2.3', source='registry+https://example.test/index',
                           repository='https://example.test/upstream', license='MIT',
                           license_file=None, manifest_path=str(source / 'Cargo.toml'))
            for name in ('a', 'b'):
                result = notices.generate([package], root / name, 'aarch64-apple-darwin', 'gui-gpui')
                self.assertEqual(result['gaps'], [])
                self.assertEqual((root / name / 'texts/fixture-1.2.3/LICENSE').read_bytes(), body)
            self.assertEqual((root / 'a/manifest.json').read_bytes(), (root / 'b/manifest.json').read_bytes())
            self.assertNotIn(str(root), (root / 'a/manifest.json').read_text())
            (source / 'LICENSE').unlink()
            result = notices.generate([package], root / 'missing', 'aarch64-apple-darwin', 'gui-gpui')
            self.assertIn('fixture-1.2.3: no original', result['gaps'][0])

    def test_private_paths_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'LICENSE').write_text(str(Path.home()))
            package = dict(name='fixture', version='1', source='registry+example',
                           manifest_path=str(root / 'Cargo.toml'))
            with self.assertRaisesRegex(ValueError, 'private path'):
                notices.generate([package], root / 'out', 'aarch64-apple-darwin', 'gui-gpui')


if __name__ == '__main__':
    unittest.main()
