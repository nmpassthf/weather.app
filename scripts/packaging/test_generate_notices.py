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

    def test_code_named_copying_does_not_satisfy_license_text(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            for relative in ('src/copying.rs', 'src/tests/copying.rs'):
                file = root / relative
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_text('fn copy() {}\n')
            package = dict(name='fixture', version='1', source='registry+example',
                           license='MIT', manifest_path=str(root / 'Cargo.toml'))
            result = notices.generate([package], root / 'out', 'aarch64-apple-darwin', 'gui-gpui')
            self.assertEqual(result['packages'][0]['texts'], [])
            self.assertEqual(result['gaps'], [
                'fixture-1: no original license/notice text in cached crate'])

    def test_conventional_documents_and_explicit_nonconventional_file(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            documents = ('LICENSE', 'COPYING', 'LICENSE-APACHE', 'COPYING.txt',
                         'LICENSE.MIT', 'NOTICE.md')
            for name in (*documents, 'terms.data', 'copying.rs'):
                (root / name).write_text('Original fixture permission text\n')
            self.assertEqual({f.name for f in notices.license_files(root)}, set(documents))
            for declared in ('terms.data', 'copying.rs'):
                with self.subTest(declared=declared):
                    self.assertEqual({f.name for f in notices.license_files(root, declared)},
                                     set(documents) | {declared})

    def test_declared_file_cannot_escape_source_directory(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / 'crate'
            source.mkdir()
            outside = root / 'terms.data'
            outside.write_text('Original fixture permission text\n')
            for declared in ('../terms.data', str(outside)):
                with self.subTest(declared=declared):
                    with self.assertRaisesRegex(ValueError, 'escapes cached crate'):
                        notices.license_files(source, declared)
            (source / 'LICENSE').symlink_to(outside)
            with self.assertRaisesRegex(ValueError, 'escapes cached crate'):
                notices.license_files(source)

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
