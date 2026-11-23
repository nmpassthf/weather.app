#!/usr/bin/env python3
"""Guard-only tests: fake payloads never count as old/new runtime acceptance."""
import importlib.util
from pathlib import Path
import subprocess
import tempfile
import unittest
from types import SimpleNamespace

spec = importlib.util.spec_from_file_location('cross_version', Path(__file__).with_name('verify-cross-version-macos.py'))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class CrossVersionGuards(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix='weather-p6b-guard-test-')
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)

    def source(self, name, content):
        path = self.root / name
        path.mkdir()
        subprocess.run(['git', 'init', '-q', path], check=True)
        (path / 'source.txt').write_text(content)
        subprocess.run(['git', '-C', path, 'add', 'source.txt'], check=True)
        subprocess.run(['git', '-C', path, '-c', 'user.name=Guard Test', '-c', 'user.email=guard@example.invalid',
                        '-c', 'commit.gpgsign=false', 'commit', '-qm', 'guard fixture'], check=True)
        return path

    def args(self, old_source, new_source, old_bytes=b'old', new_bytes=b'new'):
        old = self.root / 'old-payload'
        old.write_bytes(old_bytes)
        candidate = self.root / 'candidate'
        binary = candidate / 'Weather.app/Contents/MacOS/weather.app'
        binary.parent.mkdir(parents=True)
        binary.write_bytes(new_bytes)
        return SimpleNamespace(old_binary=old, old_source=old_source, new_source=new_source,
                               new_candidate=candidate, evidence=self.root / 'evidence')

    def test_rejects_same_revision_before_launch(self):
        source = self.source('source', 'same')
        with self.assertRaisesRegex(AssertionError, 'same-source reinstall'):
            module.verify(self.args(source, source))
        self.assertFalse((self.root / 'evidence').exists())

    def test_rejects_same_binary_across_different_revisions_before_launch(self):
        old = self.source('old-source', 'old')
        new = self.source('new-source', 'new')
        with self.assertRaisesRegex(AssertionError, 'same-binary reinstall'):
            module.verify(self.args(old, new, b'same binary', b'same binary'))
        self.assertFalse((self.root / 'evidence').exists())

    def test_rejects_dirty_source(self):
        source = self.source('source', 'original')
        (source / 'source.txt').write_text('dirty')
        with self.assertRaisesRegex(AssertionError, 'source must be clean'):
            module.source_revision(source)


if __name__ == '__main__':
    unittest.main()
